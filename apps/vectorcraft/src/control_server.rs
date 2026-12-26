//! Loopback JSON-lines control server: one request per line, one reply per line.
//! This is the transport the MCP server (`vectorcraft mcp --connect`) wraps.
//!
//! After mutual authentication the server only reads requests: a line that is not a JSON object with a string `method`
//! (an HTTP request line from a browser's cross-origin `fetch`, a stray `nc`, binary junk) gets
//! one error reply and the connection is closed, so nothing after it is executed. Lines are
//! bounded ([`MAX_LINE`]) and so is the number of open connections ([`MAX_CONNECTIONS`]); junk
//! never reaches the UI thread. See `docs/control-protocol.md`.

use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use serde_json::{Value, json};
use vectorcraft_mcp::pairing::Secret;
use vectorcraft_ui_egui::ControlRequest;
use vectorcraft_ui_egui::mcp_panel::ControlStatus;

/// Longest accepted request line (bytes, without the newline). Requests are small JSON objects;
/// anything longer is refused and the connection closed.
pub const MAX_LINE: usize = 4 * 1024 * 1024;
/// Connections served at once; further ones get an error line and are closed.
pub const MAX_CONNECTIONS: usize = 16;

pub fn start(port: u16, ctx: egui::Context) -> Result<(Receiver<ControlRequest>, Arc<ControlStatus>), String> {
    start_with_key(port, ctx, Secret::from_env().map_err(|e| e.to_string())?)
}

// Manual starts get a fresh key each time. Never reuse a previous listener's credentials.
pub fn start_from_panel(port: u16, ctx: egui::Context) -> Result<(Receiver<ControlRequest>, Arc<ControlStatus>), String> {
    start_with_key(port, ctx, Secret::generate().map_err(|e| e.to_string())?)
}

fn start_with_key(port: u16, ctx: egui::Context, key: Secret) -> Result<(Receiver<ControlRequest>, Arc<ControlStatus>), String> {
    let (tx, rx) = channel::<ControlRequest>();
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("vectorcraft: control server failed to bind 127.0.0.1:{port}: {e}");
            return Err(format!("Could not start local bridge on port {port}: {e}"));
        }
    };
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let key = Arc::new(key);
    let copy_key = key.clone();
    let status = ControlStatus::new(listener.local_addr().map_err(|e| e.to_string())?.port(), Box::new(move || copy_key.to_hex()));
    let monitor = status.clone();
    eprintln!("vectorcraft: control server listening on {}", status.address);
    std::thread::spawn(move || accept_loop(listener, tx, ctx, monitor, key));
    Ok((rx, status))
}

fn accept_loop(listener: TcpListener, tx: Sender<ControlRequest>, ctx: egui::Context, status: Arc<ControlStatus>, key: Arc<Secret>) {
    let sockets = Arc::new(Mutex::new(std::collections::BTreeMap::<usize, TcpStream>::new()));
    let shutdown = sockets.clone();
    status.set_shutdown(Box::new(move || {
        for stream in shutdown.lock().unwrap_or_else(|e| e.into_inner()).values() {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
    }));
    let next = AtomicUsize::new(0);
    while status.running.load(Ordering::Relaxed) {
        let mut stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::park_timeout(Duration::from_millis(100));
                continue;
            }
            Err(_) => {
                status.running.store(false, Ordering::Relaxed);
                break;
            }
        };
        if stream.set_nonblocking(false).and_then(|()| stream.set_nodelay(true)).is_err() {
            continue;
        }
        if status.connections.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            status.connections.fetch_sub(1, Ordering::SeqCst);
            // Best effort: the connection is dropped either way, and a peer that can't read the reason loses nothing.
            let _ = writeln!(stream, "{}", json!({"ok": false, "error": "too many control connections"}));
            continue;
        }
        let tx = tx.clone();
        let ctx = ctx.clone();
        let monitor = Arc::clone(&status);
        let socket_id = next.fetch_add(1, Ordering::Relaxed);
        let copy = match stream.try_clone() {
            Ok(copy) => copy,
            Err(_) => {
                status.connections.fetch_sub(1, Ordering::SeqCst);
                continue;
            }
        };
        sockets.lock().unwrap_or_else(|e| e.into_inner()).insert(socket_id, copy);
        if !status.running.load(Ordering::Relaxed) {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
        let sockets = sockets.clone();
        let key = key.clone();
        ctx.request_repaint();
        std::thread::spawn(move || {
            if key.accept(&mut stream).is_ok() {
                serve(stream, &tx, &ctx, &monitor);
            }
            sockets.lock().unwrap_or_else(|e| e.into_inner()).remove(&socket_id);
            monitor.connections.fetch_sub(1, Ordering::SeqCst);
            ctx.request_repaint();
        });
    }
}

fn serve(stream: TcpStream, tx: &Sender<ControlRequest>, ctx: &egui::Context, status: &ControlStatus) {
    let Ok(read) = stream.try_clone() else { return };
    serve_lines(read, stream, |method, params| {
        if !status.running.load(Ordering::Relaxed) {
            return None;
        }
        if !status.accepting() {
            return Some(json!({"ok": false, "error": "Local bridge requests are paused or stopped"}));
        }
        let (req, rrx) = ControlRequest::new(method, params);
        tx.send(req).ok()?;
        ctx.request_repaint();
        Some(rrx.recv_timeout(Duration::from_secs(60)).unwrap_or_else(|_| json!({"ok": false, "error": "timeout"})))
    });
}

/// One parsed line.
enum Line {
    Request {
        id: Value,
        method: String,
        params: Value,
    },
    Blank,
    /// Not a request: reply with this error and close the connection.
    Reject(String),
}

fn parse_line(bytes: &[u8]) -> Line {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Line::Reject("not a control request (invalid UTF-8); closing the connection".into());
    };
    let text = text.trim();
    if text.is_empty() {
        return Line::Blank;
    }
    let msg = match serde_json::from_str::<Value>(text) {
        Ok(v) => v,
        Err(e) => return Line::Reject(format!("bad JSON ({e}); expected one JSON request object per line; closing the connection")),
    };
    let Some(obj) = msg.as_object() else {
        return Line::Reject("not a control request (expected a JSON object); closing the connection".into());
    };
    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        return Line::Reject("not a control request (missing string `method`); closing the connection".into());
    };
    Line::Request {
        id: obj.get("id").cloned().unwrap_or(Value::Null),
        method: method.to_string(),
        params: obj.get("params").cloned().unwrap_or(json!({})),
    }
}

/// Read one `\n`-terminated line of at most `max` bytes into `buf` (newline stripped).
/// `Ok(false)` at end of stream; `Err` when the line is too long or the read fails.
fn read_bounded_line(reader: &mut impl BufRead, buf: &mut Vec<u8>, max: usize) -> Result<bool, String> {
    buf.clear();
    // `take` bounds the bytes buffered for one line: a peer can't make us allocate more than `max`.
    let limit = u64::try_from(max).unwrap_or(u64::MAX).saturating_add(1);
    let n = reader.take(limit).read_until(b'\n', buf).map_err(|e| e.to_string())?;
    if n == 0 {
        return Ok(false);
    }
    if buf.last() == Some(&b'\n') {
        buf.pop();
        if buf.last() == Some(&b'\r') {
            buf.pop();
        }
        return Ok(true);
    }
    if buf.len() > max {
        return Err(format!("request line longer than {max} bytes; closing the connection"));
    }
    // Last line without a newline, then end of stream.
    Ok(true)
}

/// Serve requests from `read`, answering on `out`, until the peer closes, sends something that is
/// not a request, or `handle` returns `None` (app gone). `handle` gets `(method, params)` and
/// returns the reply object (the request's `id` is added here).
fn serve_lines<R: Read, W: Write>(read: R, out: W, mut handle: impl FnMut(String, Value) -> Option<Value>) {
    let mut reader = BufReader::new(read);
    // JSON Display writes individual formatting fragments. Buffer each record so a client
    // does not wait for TCP delayed ACKs before receiving its terminating newline.
    let mut out = BufWriter::new(out);
    let mut buf = Vec::new();
    loop {
        let reject = match read_bounded_line(&mut reader, &mut buf, MAX_LINE) {
            Ok(false) => return,
            Err(e) => e,
            Ok(true) => match parse_line(&buf) {
                Line::Blank => continue,
                Line::Reject(e) => e,
                Line::Request { id, method, params } => {
                    let Some(mut r) = handle(method, params) else { return };
                    if let Some(o) = r.as_object_mut() {
                        o.insert("id".into(), id);
                    }
                    if writeln!(out, "{r}").and_then(|()| out.flush()).is_err() {
                        return;
                    }
                    continue;
                }
            },
        };
        // Best effort: the connection closes either way, and a peer that can't read the reason loses nothing.
        let _ = writeln!(out, "{}", json!({"ok": false, "error": reject})).and_then(|()| out.flush());
        return;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpaired_connections_never_dispatch_and_new_sockets_require_pairing() {
        let key = Secret::generate().unwrap();
        let (rx, status) = start_with_key(0, egui::Context::default(), Secret::parse(&key.to_hex()).unwrap()).unwrap();
        let socket = || TcpStream::connect(&status.address).unwrap();
        let mut first = socket();
        key.connect(&mut first).unwrap();
        drop(first);
        let mut wrong = socket();
        assert!(Secret::generate().unwrap().connect(&mut wrong).is_err());
        drop(wrong);
        let mut unpaired = socket();
        unpaired.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        writeln!(unpaired, "{}", json!({"method": "ui.inspect"})).unwrap();
        let result = unpaired.read(&mut [0]);
        assert!(matches!(result, Ok(0)) || result.is_err_and(|e| e.kind() == std::io::ErrorKind::ConnectionReset));
        assert!(rx.try_recv().is_err());
        let mut paired = socket();
        key.connect(&mut paired).unwrap();
        writeln!(paired, "{}", json!({"method": "document.inspect"})).unwrap();
        let req = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(req.method, "document.inspect");
        req.reply.send(json!({"ok":true})).unwrap();
        status.stop();
    }

    #[test]
    fn stopping_bridge_closes_registered_connections_and_releases_the_listener() {
        let ctx = egui::Context::default();
        let key = Secret::generate().unwrap();
        let (rx, status) = start_with_key(0, ctx, Secret::parse(&key.to_hex()).unwrap()).unwrap();
        let mut client = TcpStream::connect(&status.address).unwrap();
        key.connect(&mut client).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        writeln!(client, "{}", json!({"method": "ui.inspect"})).unwrap();
        let req = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        req.reply.send(json!({"ok": true, "result": {}})).unwrap();
        let mut reader = BufReader::new(client);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert!(line.contains("true"));
        assert_eq!(status.connections.load(Ordering::SeqCst), 1);
        status.stop();
        line.clear();
        assert!(reader.read_line(&mut line).map_or(true, |n| n == 0));
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        loop {
            if TcpListener::bind(&status.address).is_ok() {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "listener was not released");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn run(input: &[u8]) -> (Vec<Value>, Vec<String>) {
        let mut out = Vec::new();
        let mut calls = Vec::new();
        serve_lines(input, &mut out, |m, _p| {
            calls.push(m);
            Some(json!({"ok": true, "result": null}))
        });
        let replies = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str::<Value>(l).unwrap()).collect();
        (replies, calls)
    }

    #[test]
    fn requests_are_answered_in_order_with_ids() {
        let (r, calls) = run(b"{\"id\":1,\"method\":\"a\"}\n\n{\"id\":2,\"method\":\"b\",\"params\":{}}\r\n{\"method\":\"c\"}");
        assert_eq!(calls, ["a", "b", "c"]);
        assert_eq!(r.len(), 3);
        assert_eq!(r[0]["id"], 1);
        assert_eq!(r[1]["id"], 2);
        assert_eq!(r[2]["id"], Value::Null);
    }

    #[test]
    fn http_request_closes_before_the_body_runs() {
        // A browser's cross-origin `fetch` POST: the request line is rejected and the
        // connection closed, so the JSON body is never executed.
        let http = b"POST / HTTP/1.1\r\nHost: 127.0.0.1:7979\r\nOrigin: https://attacker.example\r\nContent-Type: text/plain\r\n\r\n\
            {\"id\":7,\"method\":\"engine.execute\",\"params\":{\"command\":\"file.new\",\"params\":{}}}\n";
        let (r, calls) = run(http);
        assert!(calls.is_empty(), "nothing may run: {calls:?}");
        assert_eq!(r.len(), 1);
        assert_eq!(r[0]["ok"], false);
        assert!(r[0]["error"].as_str().unwrap().contains("closing the connection"));
    }

    #[test]
    fn non_request_json_closes_the_connection() {
        for junk in [
            &b"[1,2]\n{\"method\":\"a\"}\n"[..],
            b"{\"id\":1}\n{\"method\":\"a\"}\n",
            b"{\"method\":5}\n{\"method\":\"a\"}\n",
            b"\xff\xfe\n{\"method\":\"a\"}\n",
        ] {
            let (r, calls) = run(junk);
            assert!(calls.is_empty(), "{calls:?}");
            assert_eq!(r.len(), 1);
            assert_eq!(r[0]["ok"], false);
        }
    }

    #[test]
    fn a_request_before_junk_still_runs() {
        let (r, calls) = run(b"{\"method\":\"a\"}\nGET / HTTP/1.1\n{\"method\":\"b\"}\n");
        assert_eq!(calls, ["a"]);
        assert_eq!(r.len(), 2);
        assert_eq!(r[1]["ok"], false);
    }

    #[test]
    fn overlong_line_is_refused() {
        // One byte over the limit, then a valid request: neither runs.
        let mut input = vec![b'x'; MAX_LINE + 1];
        input.extend_from_slice(b"\n{\"method\":\"a\"}\n");
        let (r, calls) = run(&input);
        assert!(calls.is_empty(), "{calls:?}");
        assert_eq!(r.len(), 1);
        assert!(r[0]["error"].as_str().unwrap().contains("longer than"));
    }

    #[test]
    fn line_at_the_limit_is_accepted() {
        let mut buf = Vec::new();
        let line = vec![b'a'; 10];
        let mut input = line.clone();
        input.push(b'\n');
        assert_eq!(read_bounded_line(&mut &input[..], &mut buf, 10), Ok(true));
        assert_eq!(buf, line);
        assert!(read_bounded_line(&mut &[b'a'; 11][..], &mut buf, 10).is_err());
    }

    #[test]
    fn replies_are_flushed_as_complete_records() {
        #[derive(Clone)]
        struct Writes(std::rc::Rc<std::cell::RefCell<Vec<Vec<u8>>>>);
        impl Write for Writes {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.borrow_mut().push(bytes.to_vec());
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let writes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        serve_lines(&b"{\"id\":7,\"method\":\"echo\"}\njunk\n"[..], Writes(writes.clone()), |_, _| {
            Some(json!({"ok": true, "text": "中文\n\"quoted\"", "items": [1, 2, 3]}))
        });
        let records = writes.borrow();
        assert_eq!(records.len(), 2, "JSON formatting fragments must not become separate TCP writes");
        let replies: Vec<Value> = records
            .iter()
            .map(|bytes| {
                assert_eq!(bytes.last(), Some(&b'\n'));
                serde_json::from_slice(bytes).unwrap()
            })
            .collect();
        assert_eq!(replies[0]["id"], 7);
        assert_eq!(replies[0]["text"], "中文\n\"quoted\"");
        assert_eq!(replies[1]["ok"], false);
        assert!(replies[1]["error"].as_str().unwrap().contains("closing the connection"));
    }

    #[test]
    fn tcp_connection_is_closed_after_junk() {
        // End to end over a real loopback socket (the transport the app uses).
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (s, _) = listener.accept().unwrap();
            let read = s.try_clone().unwrap();
            serve_lines(read, s, |_, _| Some(json!({"ok": true})));
        });
        let mut c = TcpStream::connect(addr).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        c.write_all(b"{\"id\":7,\"method\":\"x\"}\nhello\n{\"method\":\"y\"}\n").unwrap();
        let mut text = String::new();
        c.read_to_string(&mut text).unwrap(); // returns at EOF: the server closed the connection
        server.join().unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "{text}");
        assert!(lines[0].contains("\"id\":7"));
        assert!(lines[1].contains("closing the connection"));
    }

    #[test]
    fn extra_connections_are_refused() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let (tx, _rx) = channel::<ControlRequest>();
        let status = ControlStatus::new(addr.port(), Box::new(String::new));
        let monitor = status.clone();
        let server = std::thread::spawn(move || accept_loop(listener, tx, egui::Context::default(), monitor, Arc::new(Secret::generate().unwrap())));
        // Idle connections are accepted in order and held open.
        let held: Vec<TcpStream> = (0..16).map(|_| TcpStream::connect(addr).unwrap()).collect();
        let mut extra = TcpStream::connect(addr).unwrap();
        extra.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut line = String::new();
        BufReader::new(&mut extra).read_line(&mut line).unwrap();
        assert!(line.contains("too many control connections"), "{line}");
        drop(held);
        status.stop();
        server.join().unwrap();
    }
}
