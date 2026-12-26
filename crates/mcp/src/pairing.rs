//! Mutual authentication for the native loopback bridge, before JSON framing.
//! Keep the handshake fixed-size and time-bounded even for a peer sending one byte at a time.
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use ring::hmac;
use ring::rand::{SecureRandom, SystemRandom};

pub const TOKEN_ENV: &str = "KALEIFORM_CONTROL_TOKEN";
const MAGIC: &[u8; 4] = b"KLF1";
const TIMEOUT: Duration = Duration::from_secs(5);
type Bytes = [u8; 32];

/// A 256-bit pairing secret. Never include it in diagnostics.
pub struct Secret(Bytes);

fn random() -> io::Result<Bytes> {
    let mut bytes = [0; 32];
    SystemRandom::new().fill(&mut bytes).map_err(|_| io::Error::other("system randomness unavailable"))?;
    Ok(bytes)
}

fn denied() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "Kaleiform control authentication failed")
}

impl Secret {
    pub fn generate() -> io::Result<Self> {
        random().map(Self)
    }

    pub fn from_env() -> io::Result<Self> {
        std::env::var(TOKEN_ENV)
            .ok()
            .and_then(|v| Self::parse(&v))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "set KALEIFORM_CONTROL_TOKEN to a fresh 64-digit hexadecimal key"))
    }

    pub fn parse(hex: &str) -> Option<Self> {
        if hex.len() != 64 || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let mut key = [0; 32];
        for (byte, pair) in key.iter_mut().zip(hex.as_bytes().as_chunks::<2>().0) {
            *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
        }
        Some(Self(key))
    }

    /// Only export on an explicit copy action in the local panel.
    pub fn to_hex(&self) -> String {
        use std::fmt::Write;
        self.0.iter().fold(String::with_capacity(64), |mut out, byte| {
            // Writing to a String is infallible.
            let _ = write!(out, "{byte:02x}");
            out
        })
    }

    pub fn accept(&self, stream: &mut TcpStream) -> io::Result<()> {
        let mut link = Handshake::new(stream)?;
        if &link.read::<4>()? != MAGIC {
            return Err(denied());
        }
        let client = link.read::<32>()?;
        let server = random()?;
        let key = hmac::Key::new(hmac::HMAC_SHA256, &self.0);
        let reply = hmac::sign(&key, &message(b"server", &client, &server));
        link.stream.write_all(&[MAGIC.as_slice(), &server, reply.as_ref()].concat())?;
        hmac::verify(&key, &message(b"client", &client, &server), &link.read::<32>()?).map_err(|_| denied())?;
        link.stream.write_all(b"OK")?;
        link.finish()
    }

    pub fn connect(&self, stream: &mut TcpStream) -> io::Result<()> {
        let mut link = Handshake::new(stream)?;
        let client = random()?;
        link.stream.write_all(&[MAGIC.as_slice(), &client].concat())?;
        if &link.read::<4>()? != MAGIC {
            return Err(denied());
        }
        let server = link.read::<32>()?;
        let key = hmac::Key::new(hmac::HMAC_SHA256, &self.0);
        hmac::verify(&key, &message(b"server", &client, &server), &link.read::<32>()?).map_err(|_| denied())?;
        link.stream.write_all(hmac::sign(&key, &message(b"client", &client, &server)).as_ref())?;
        if &link.read::<2>()? != b"OK" {
            return Err(denied());
        }
        link.finish()
    }
}

fn message(role: &[u8], client: &Bytes, server: &Bytes) -> Vec<u8> {
    [b"Kaleiform/control/v1/".as_slice(), role, client, server].concat()
}

struct Handshake<'a> {
    stream: &'a mut TcpStream,
    until: Instant,
}

impl<'a> Handshake<'a> {
    fn new(stream: &'a mut TcpStream) -> io::Result<Self> {
        stream.set_write_timeout(Some(TIMEOUT))?;
        Ok(Self { stream, until: Instant::now() + TIMEOUT })
    }

    fn read<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        let mut bytes = [0; N];
        let mut rest = bytes.as_mut_slice();
        while !rest.is_empty() {
            let remaining = self.until.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            self.stream.set_read_timeout(Some(remaining))?;
            let n = self.stream.read(rest)?;
            if n == 0 {
                return Err(denied());
            }
            rest = &mut rest[n..];
        }
        Ok(bytes)
    }

    fn finish(self) -> io::Result<()> {
        self.stream.set_write_timeout(None)?;
        self.stream.set_read_timeout(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_format_and_generation() {
        let key = Secret::generate().unwrap().to_hex();
        assert_eq!(Secret::parse(&key.to_uppercase()).unwrap().to_hex(), key);
        assert_ne!(Secret::generate().unwrap().to_hex(), key);
        for bad in ["", "abcd", &"g".repeat(64), &"中".repeat(22), &"a".repeat(65), &"+0".repeat(32)] {
            assert!(Secret::parse(bad).is_none());
        }
    }
}
