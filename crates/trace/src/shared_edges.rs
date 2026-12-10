//! Shape-preserving fit of an abutting colour partition. Split each pixel-crack contour where
//! its two colours change, and fit every chain in a canonical direction. Both neighbours use
//! exactly the same samples and controls, even when one sees the chain as a hole in reverse.
use vectorcraft_geom::{Anchor, CubicBez, Point, SubPath, Vec2};

use crate::{TRANSPARENT, contour::Loop, control, fit};

type Grid = (i32, i32);
const MAX_RING_STEPS: usize = 600_000;

pub(crate) struct Edges<'a> {
    pub labels: &'a [u16],
    pub width: usize,
    pub height: usize,
    pub amount: f64,
}

impl Edges<'_> {
    fn color(&self, x: i32, y: i32) -> u16 {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return TRANSPARENT;
        }
        self.labels[y as usize * self.width + x as usize]
    }
    fn junction(&self, (x, y): Grid) -> bool {
        let a = self.color(x - 1, y - 1);
        let b = self.color(x, y - 1);
        let c = self.color(x - 1, y);
        let d = self.color(x, y);
        if a == d && b == c && a != b {
            return true; // checkerboard saddle: keep the original 4-connected turn
        }
        let other = [b, c, d].into_iter().find(|&k| k != a);
        other.is_some_and(|k| [b, c, d].into_iter().any(|l| l != a && l != k))
    }

    pub fn outline(&self, outline: &Loop, opts: &fit::FitOptions) -> Result<Option<SubPath>, ()> {
        let src = &outline.pts;
        if src.len() < 3 {
            return Ok(None);
        }
        // trace_mask stores turn vertices only. A T-junction may be in the middle of a long
        // straight segment on one side, so walk the intervening lattice vertices too.
        let mut ring = Vec::new();
        let mut breaks = Vec::new();
        for (&(x, y), &(tx, ty)) in src.iter().zip(src.iter().cycle().skip(1)) {
            let dx = (tx - x).signum();
            let dy = (ty - y).signum();
            let steps = (tx - x).unsigned_abs().max((ty - y).unsigned_abs()) as usize;
            if ring.len().saturating_add(steps) > MAX_RING_STEPS || !control::checkpoint(steps as u64) {
                return Err(());
            }
            for k in 0..steps as i32 {
                let v = (x + dx * k, y + dy * k);
                if self.junction(v) {
                    breaks.push(ring.len());
                }
                ring.push(v);
            }
        }
        if ring.len() < 3 {
            return Ok(None);
        }
        let mut segments = Vec::new();
        if breaks.is_empty() {
            segments = chain(&ring, true, opts, self.amount)?;
        } else {
            // The last junction wraps to the first. Keep exact shared endpoints at every join.
            let n = ring.len();
            ring.extend_from_within(..=breaks[0]);
            for (a, b) in breaks.iter().copied().zip(breaks.iter().copied().skip(1).chain(std::iter::once(n + breaks[0]))) {
                if let Some(run) = ring.get(a..=b) {
                    segments.extend(chain(run, false, opts, self.amount)?);
                }
            }
        }
        let n = segments.len();
        if n < 2 {
            return Ok(None);
        }
        let mut anchors = Vec::with_capacity(n);
        for (i, c) in segments.iter().enumerate() {
            let prev = segments[(i + n - 1) % n];
            anchors.push(Anchor::with_handles(c.p0, prev.p2, c.p1));
        }
        let fitted = SubPath::new(anchors, true);
        if fitted.signed_area().signum() == (outline.area2 as f64).signum() {
            Ok(Some(fitted))
        } else {
            // A seam must never fall back on just one side. Refuse pathological partitions
            // atomically rather than mix a smoothed contour with its unsmoothed neighbour.
            Err(())
        }
    }
}

fn chain(src: &[Grid], closed: bool, opts: &fit::FitOptions, amount: f64) -> Result<Vec<CubicBez>, ()> {
    if src.len() < 2 || !control::checkpoint(src.len() as u64) {
        return Err(());
    }
    let n = src.len();
    // Do not eat tiny islands or counters. Both directions make the same decision.
    if n < if closed { 14 } else { 6 } {
        return Ok(src
            .iter()
            .zip(src.iter().cycle().skip(1))
            .take(n - usize::from(!closed))
            .map(|(&(x, y), &(u, v))| {
                let a = Point::new(x as f64, y as f64);
                let b = Point::new(u as f64, v as f64);
                CubicBez::new(a, a, b, b)
            })
            .collect());
    }
    let (start, backwards) = if closed {
        let p = src.iter().enumerate().min_by_key(|&(_, q)| q).map_or(0, |(i, _)| i);
        (p, src[(p + n - 1) % n] < src[(p + 1) % n])
    } else {
        // A loop touching the remaining partition at just one vertex has coincident endpoints.
        // The neighbours of that vertex break the tie consistently in the reversed contour.
        let reverse = src[n - 1] < src[0] || (src[n - 1] == src[0] && src[n - 2] < src[1]);
        (if reverse { n - 1 } else { 0 }, reverse)
    };
    let raw: Vec<Point> = (0..n)
        .map(|i| {
            let j = if backwards { (start + n - i) % n } else { (start + i) % n };
            Point::new(src[j].0 as f64, src[j].1 as f64)
        })
        .collect();
    let max_shift = 2.5 * amount;
    let stencil = |i: usize| {
        let base = raw[i];
        // Filter distances in lattice steps; preserve thin short shapes and taper into a junction.
        let available = if closed { (n / 5).min(9) } else { i.min(n - 1 - i).min(9) };
        if available < 2 {
            return base;
        }
        let mut shift = Vec2::ZERO;
        for (d, w) in [((available / 3).max(1), 0.42), ((2 * available / 3).max(1), 0.37), (available, 0.21)] {
            shift += ((raw[(i + n - d) % n] - base) + (raw[(i + d) % n] - base)) * (w * 0.5);
        }
        let cap = max_shift.min(available as f64 * 0.4);
        base + shift * (cap / shift.hypot().max(cap)).min(1.0) * amount
    };
    let filtered: Vec<Point> = (0..n).map(stencil).collect();
    // At high Smooth, the alternating 90° crack turns are not design corners. Tight fitting
    // preserves near-vertical/near-horizontal boundaries; true T-shaped joins are fixed above.
    let settings = fit::FitOptions {
        polygon_tol: opts.polygon_tol.min(0.78) + 0.30 * amount,
        fit_tol: (opts.fit_tol.min(0.7) + 0.35 * amount).max(0.23),
        corner_angle: opts.corner_angle + (125.0 - opts.corner_angle).max(0.0) * amount,
        snap_lines: opts.snap_lines,
    };
    let mut curves = match fit::fit_polyline(&filtered, closed, &settings) {
        Some(sp) => (0..sp.segment_count()).map(|i| sp.segment(i)).collect::<Vec<_>>(),
        None => {
            if !control::checkpoint(0) {
                return Err(());
            }
            let samples = raw.iter().zip(raw.iter().cycle().skip(1)).take(n - usize::from(!closed));
            samples.map(|(&a, &b)| CubicBez::new(a, a, b, b)).collect()
        }
    };
    if backwards {
        curves.reverse();
        for c in &mut curves {
            *c = CubicBez::new(c.p3, c.p2, c.p1, c.p0);
        }
    }
    Ok(curves)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Raster, TraceParams, trace_within};

    fn same(a: CubicBez, b: CubicBez) -> bool {
        a.p0 == b.p3 && a.p1 == b.p2 && a.p2 == b.p1 && a.p3 == b.p0
    }

    #[test]
    fn many_colour_trace_shares_the_actual_reversed_cubics() {
        let w = 112;
        let h = 90;
        let mut rgba = vec![0; w * h * 4];
        let colors = [[220, 40, 41], [30, 100, 230], [240, 185, 24], [30, 175, 85], [175, 40, 175], [60, 210, 200]];
        for y in 0..h {
            for x in 0..w {
                let t = (x + (y / 3)) / 24;
                let c = colors[t.min(colors.len() - 1)];
                rgba[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        let im = Raster { width: w as u32, height: h as u32, rgba };
        let p = TraceParams { mode: crate::Mode::Color, colors: 6, noise: 0, smoothing: 100.0, ..TraceParams::default() };
        let r = trace_within(&im, &p, 100_000).unwrap();
        assert_eq!(r.palette.len(), 6);
        let all: Vec<_> =
            r.paths.iter().map(|p| p.path.subpaths.iter().flat_map(|s| (0..s.segment_count()).map(|i| s.segment(i))).collect::<Vec<_>>()).collect();
        let paired = all
            .iter()
            .enumerate()
            .filter(|(i, segs)| segs.iter().any(|&a| all.iter().enumerate().any(|(j, s)| *i != j && s.iter().any(|&b| same(a, b)))))
            .count();
        assert_eq!(paired, 6, "every colour has at least one exact smooth matching seam");
        assert!(r.paths.iter().flat_map(|p| &p.path.subpaths).all(|s| s.closed && s.signed_area() > 0.0));
    }

    #[test]
    fn a_checkerboard_saddle_does_not_join_diagonal_components() {
        let src = Raster { width: 2, height: 2, rgba: vec![0, 0, 0, 255, 230, 0, 0, 255, 230, 0, 0, 255, 0, 0, 0, 255] };
        let p = TraceParams { mode: crate::Mode::Color, colors: 2, noise: 0, smoothing: 100.0, ..TraceParams::default() };
        let res = trace_within(&src, &p, 1000).unwrap();
        assert_eq!(res.paths.len(), 4);
        assert!(res.paths.iter().all(|p| p.path.subpaths[0].signed_area() > 0.35));
    }
}
