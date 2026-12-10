//! Image Trace's shape-preserving corner fillets (all measurements in source pixels).
//! Only a short neighbourhood of a corner is replaced; the rest of each original cubic is an
//! exact subsegment. Shared colour seams round only if both contours have the same incident edges.

use std::collections::HashMap;

use vectorcraft_geom::{Anchor, CubicBez, ParamCurve, Point, Rect, SubPath, Vec2};

use crate::{TRANSPARENT, TraceControl, TraceError, TraceResult};

const MAX_INPUT: usize = 500_000;
const MAX_RADIUS: f64 = 2.0;
type Key = (u64, u64);
type Edge = [Key; 4];
type Pair = (Edge, Edge);

fn key(p: Point) -> Key {
    ((p.x + 0.0).to_bits(), (p.y + 0.0).to_bits())
}

fn reversed(c: CubicBez) -> CubicBez {
    CubicBez::new(c.p3, c.p2, c.p1, c.p0)
}

fn edge(c: CubicBez) -> Edge {
    let forward = [key(c.p0), key(c.p1), key(c.p2), key(c.p3)];
    let backward = [forward[3], forward[2], forward[1], forward[0]];
    forward.min(backward)
}

fn actual_curve(sp: &SubPath, i: usize) -> CubicBez {
    let c = sp.segment(i);
    // A straight segment is geometrically a line even when both stored handles are retracted.
    // Canonicalise its parameterisation so cutting an end is stable in either direction.
    if sp.segment_is_line(i) { CubicBez::new(c.p0, c.p0.lerp(c.p3, 1.0 / 3.0), c.p3.lerp(c.p0, 1.0 / 3.0), c.p3) } else { c }
}

fn incident(sp: &SubPath, i: usize) -> Option<(CubicBez, CubicBez)> {
    let n = sp.anchors.len();
    if n < 3 || (!sp.closed && (i == 0 || i + 1 == n)) {
        return None;
    }
    Some((actual_curve(sp, (i + n - 1) % n), actual_curve(sp, i)))
}

fn pair(sp: &SubPath, i: usize) -> Option<Pair> {
    incident(sp, i).map(|(l, r)| {
        let (l, r) = (edge(l), edge(r));
        (l.min(r), l.max(r))
    })
}

/// At a non-matching interior seam, retain the old geometry instead of opening a gap. Exterior
/// edges (ink against transparent) may round, and exactly matching shared seams may round as one.
#[derive(Clone, Copy)]
pub(crate) struct Labels<'a> {
    pub labels: &'a [u16],
    pub width: usize,
    pub height: usize,
}

impl Labels<'_> {
    fn interior_seam(&self, p: Point) -> bool {
        let x = p.x.floor() as isize;
        let y = p.y.floor() as isize;
        let mut first = None;
        for j in (y - 3).max(0)..(y + 3).min(self.height as isize) {
            for i in (x - 3).max(0)..(x + 3).min(self.width as isize) {
                if let Some(&k) = self.labels.get(j as usize * self.width + i as usize).filter(|&&k| k != TRANSPARENT)
                    && *first.get_or_insert(k) != k
                {
                    return true;
                }
            }
        }
        false
    }
}

#[derive(Clone, Copy, Default)]
struct Cut {
    /// Portion removed from the end of the preceding segment.
    before: f64,
    /// Portion removed from the beginning of the following segment.
    after: f64,
    arc: Option<CubicBez>,
}

fn tangent(v: Vec2, fallback: Vec2) -> Option<Vec2> {
    let d = if v.hypot2() > 1e-16 { v } else { fallback };
    let len = d.hypot();
    (len > 1e-8 && len.is_finite()).then(|| d / len)
}

/// Find the split whose entire removed cubic is within `distance` of the corner. This controls
/// the bound even for a near-cusp segment with very non-uniform parameter speed.
fn near_start(c: CubicBez, distance: f64) -> f64 {
    let (mut low, mut high) = (0.0, 0.30);
    for _ in 0..12 {
        let t = (low + high) * 0.5;
        let prefix = c.subsegment(0.0..t);
        let radius = c.p0.distance(prefix.p1).max(c.p0.distance(prefix.p2)).max(c.p0.distance(prefix.p3));
        if radius <= distance {
            low = t;
        } else {
            high = t;
        }
    }
    low
}

fn fillet(left: CubicBez, right: CubicBez, radius: f64) -> Option<Cut> {
    let corner = right.p0;
    let l = tangent(left.p3 - left.p2, left.p3 - left.p0)?;
    let r = tangent(right.p1 - right.p0, right.p3 - right.p0)?;
    let angle = l.dot(r).clamp(-1.0, 1.0).acos();
    // Leave existing smooth control points, straight lines and fragile backtracking tips.
    if !(8.0..=150.0).contains(&angle.to_degrees()) {
        return None;
    }
    let cut = radius.min(left.p0.distance(corner) * 0.27).min(right.p3.distance(corner) * 0.27);
    if cut < 0.025 {
        return None;
    }
    let before = near_start(reversed(left), cut);
    let after = near_start(right, cut);
    let a = left.subsegment(0.0..1.0 - before);
    let b = right.subsegment(after..1.0);
    let t0 = tangent(a.p3 - a.p2, l)?;
    let t1 = tangent(b.p1 - b.p0, r)?;
    let ratio = (4.0 / 3.0) * (angle * 0.25).tan() / (angle * 0.5).tan();
    let h = a.p3.distance(corner).min(b.p0.distance(corner)) * ratio;
    if h < 0.004 {
        return None;
    }
    let arc = CubicBez::new(a.p3, a.p3 + t0 * h, b.p0 - t1 * h, b.p0);
    if [arc.p0, arc.p1, arc.p2, arc.p3].into_iter().any(|p| p.distance(corner) > radius + 1e-8) {
        return None;
    }
    Some(Cut { before, after, arc: Some(arc) })
}

fn refit(sp: &SubPath, cuts: &[Cut]) -> SubPath {
    if !cuts.iter().any(|c| c.arc.is_some()) {
        return sp.clone();
    }
    let n = sp.anchors.len();
    let mut curves = Vec::with_capacity(n + cuts.iter().filter(|c| c.arc.is_some()).count());
    for i in 0..sp.segment_count() {
        let next = (i + 1) % n;
        let start = cuts[i].after;
        let end = 1.0 - cuts[next].before;
        let c = if start == 0.0 && end == 1.0 { sp.segment(i) } else { actual_curve(sp, i).subsegment(start..end) };
        curves.push(c);
        if let Some(arc) = cuts[next].arc {
            curves.push(arc);
        }
    }
    let mut anchors = Vec::with_capacity(curves.len() + usize::from(!sp.closed));
    for (i, c) in curves.iter().enumerate() {
        let h_in = if i == 0 && !sp.closed { c.p0 } else { curves[(i + curves.len() - 1) % curves.len()].p2 };
        anchors.push(Anchor::with_handles(c.p0, h_in, c.p1));
    }
    if !sp.closed
        && let Some(last) = curves.last()
    {
        anchors.push(Anchor::with_handles(last.p3, last.p2, last.p3));
    }
    SubPath::new(anchors, sp.closed)
}

#[derive(Clone, Copy)]
struct Vertex {
    incident: Option<Pair>,
    conflicting: bool,
    count: usize,
}

// Remove a trace's repeated opposite short turns without blunting isolated corners. When two
// fills share an exact edge, their corner positions must move by the same amount.
fn soften_steps(
    result: &mut TraceResult,
    table: &HashMap<Key, Vertex>,
    labels: Option<Labels<'_>>,
    strength: f64,
    control: &TraceControl,
) -> Result<(), TraceError> {
    let mut proposals = HashMap::<Key, (Vec2, f64, usize)>::new();
    for sp in result.paths.iter().flat_map(|p| &p.path.subpaths) {
        let n = sp.anchors.len();
        if n < 5 {
            continue;
        }
        control.check(n as u64)?;
        let x = |i: usize| sp.anchors[i].p;
        let prev = |i: usize| (i + n - 1) % n;
        let next = |i: usize| (i + 1) % n;
        let term = |i: usize| !sp.closed && (i == 0 || i + 1 == n);
        let bounds = (1..n).fold(Rect::from_points(x(0), x(0)), |r, i| r.union_pt(x(i)));
        let minor = bounds.width().min(bounds.height());
        if minor < 7.0 {
            continue;
        }
        let turn = |i: usize| {
            if term(i) {
                return 0.0;
            }
            let a = x(i) - x(prev(i));
            let b = x(next(i)) - x(i);
            a.cross(b).atan2(a.dot(b)).to_degrees()
        };
        let point_at = |i: usize, back: bool, mut d: f64| {
            let mut j = i;
            for _ in 0..n.saturating_sub(1).min(16) {
                if !sp.closed && ((back && j == 0) || (!back && j + 1 == n)) {
                    break;
                }
                let k = if back { prev(j) } else { next(j) };
                let len = x(j).distance(x(k));
                if len >= d && len > 1e-8 {
                    return x(j).lerp(x(k), d / len);
                }
                d -= len;
                j = k;
            }
            x(j)
        };
        for (i, a) in sp.anchors.iter().enumerate() {
            let k = key(a.p);
            let Some(v) = table.get(&k) else {
                continue;
            };
            if v.conflicting || v.count > 2 || term(i) || (v.count == 1 && labels.is_some_and(|q| q.interior_seam(a.p))) {
                continue;
            }
            let t = turn(i);
            let paired = |j: usize| {
                let q = turn(j);
                (34.0..=115.0).contains(&q.abs()) && t.signum() != q.signum() && a.p.distance(x(j)) <= 8.0
            };
            if !(34.0..=115.0).contains(&t.abs()) || !(paired(prev(i)) || paired(next(i))) {
                continue;
            }
            let sample = (minor * 0.26).min(18.0);
            let (a0, a1) = (point_at(i, true, sample), point_at(i, false, sample));
            let (u, v) = (a.p - a0, a1 - a.p);
            if u.cross(v).atan2(u.dot(v)).to_degrees().abs() > 65.0 {
                continue;
            }
            let len = (a1 - a0).hypot();
            if len <= 1e-6 {
                continue;
            }
            let line = (a1 - a0) / len;
            let delta = a0 + line * u.dot(line).clamp(0.0, len) - a.p;
            let max = (minor * 0.12).min(3.0);
            let delta = delta * (max / delta.hypot().max(max)).min(1.0) * strength;
            let slot = proposals.entry(k).or_insert((Vec2::ZERO, 0.0, 0));
            slot.0 += delta;
            slot.1 += delta.hypot();
            slot.2 += 1;
        }
    }
    for sp in result.paths.iter_mut().flat_map(|p| &mut p.path.subpaths) {
        control.check(sp.anchors.len() as u64)?;
        for a in &mut sp.anchors {
            let k = key(a.p);
            if let Some(&(delta, length, count)) = proposals.get(&k)
                && table.get(&k).is_some_and(|v| v.count == count)
                && delta.hypot() >= 0.80 * length
            {
                a.translate(delta * (1.0 / count as f64));
            }
        }
    }
    Ok(())
}

fn shared_vertices(result: &TraceResult, control: &TraceControl) -> Result<HashMap<Key, Vertex>, TraceError> {
    let mut table = HashMap::<Key, Vertex>::new();
    for sp in result.paths.iter().flat_map(|p| &p.path.subpaths) {
        control.check(sp.anchors.len() as u64)?;
        for (i, a) in sp.anchors.iter().enumerate() {
            let pair = pair(sp, i);
            let v = table.entry(key(a.p)).or_insert(Vertex { incident: pair, conflicting: false, count: 0 });
            v.count += 1;
            v.conflicting |= v.incident != pair;
        }
    }
    Ok(table)
}

/// Round long traced contours over several steps at once. Work in source pixels, with a bound
/// on both the displacement of an anchor and each cubic's normal deviation. Single-pixel
/// details still use only the small fillet. Exactly shared endpoints keep one tangent on both
/// copies of an edge; an unmatched interior colour boundary keeps the original controls.
fn soften_contours(result: &mut TraceResult, labels: Option<Labels<'_>>, strength: f64, control: &TraceControl) -> Result<(), TraceError> {
    let table = shared_vertices(result, control)?;
    let mut targets = HashMap::<Key, (Vec2, usize)>::new();
    let influence = strength.powf(1.35);
    for sp in result.paths.iter().flat_map(|p| &p.path.subpaths) {
        let n = sp.anchors.len();
        control.check(n as u64)?;
        if n < 9 {
            continue;
        }
        let p = |i: usize| sp.anchors[i].p;
        let bounds = (1..n).fold(Rect::from_points(p(0), p(0)), |r, i| r.union_pt(p(i)));
        let minor = bounds.width().min(bounds.height());
        if minor < 13.0 {
            continue;
        }
        let d = (minor * 0.20).min(32.0);
        let sample = |i: usize, back: bool, mut remaining: f64| {
            let mut k = i;
            for _ in 0..n.saturating_sub(1).min(26) {
                if !sp.closed && ((back && k == 0) || (!back && k + 1 == n)) {
                    break;
                }
                let next = if back { (k + n - 1) % n } else { (k + 1) % n };
                let len = p(k).distance(p(next));
                if len >= remaining && len > 1e-9 {
                    return p(k).lerp(p(next), remaining / len);
                }
                remaining -= len;
                k = next;
            }
            p(k)
        };
        for i in 0..n {
            if !sp.closed && (i == 0 || i + 1 == n) {
                continue;
            }
            let point = p(i);
            let key = key(point);
            let Some(v) = table.get(&key) else {
                continue;
            };
            if v.conflicting || v.count > 2 || (v.count == 1 && labels.is_some_and(|l| l.interior_seam(point))) {
                continue;
            }
            let mut shift = Vec2::ZERO;
            for (radius, w) in [(d * 0.28, 0.38), (d * 0.60, 0.37), (d, 0.25)] {
                shift += ((sample(i, true, radius) - point) + (sample(i, false, radius) - point)) * (w * 0.5);
            }
            let cap = (minor * 0.11).min(if labels.is_some() { 2.6 } else { 4.0 });
            shift *= (cap / shift.hypot().max(cap)).min(1.0);
            let v = targets.entry(key).or_insert((Vec2::ZERO, 0));
            v.0 += shift;
            v.1 += 1;
        }
    }
    let solved =
        |p: Point| targets.get(&key(p)).filter(|(_, n)| table.get(&key(p)).is_some_and(|v| v.count == *n)).map_or(p, |(d, n)| p + *d / (*n as f64));
    let alters = |p: Point| targets.get(&key(p)).is_some_and(|(_, n)| table.get(&key(p)).is_some_and(|v| v.count == *n));
    let clamp_delta = |d: Vec2, cap: f64| d * (cap / d.hypot().max(cap)).min(1.0);
    for sp in result.paths.iter_mut().flat_map(|p| &mut p.path.subpaths) {
        let n = sp.anchors.len();
        control.check(n as u64)?;
        if n < 3 {
            continue;
        }
        let orig = sp.clone();
        let pts: Vec<_> = orig.anchors.iter().map(|a| solved(a.p)).collect();
        for (i, a) in orig.anchors.iter().enumerate() {
            if !alters(a.p) {
                continue;
            }
            let l = (i + n - 1) % n;
            let r = (i + 1) % n;
            let q = pts[i];
            let (before, after) = (q - pts[l], pts[r] - q);
            let d0 = tangent(before, Vec2::ZERO);
            let d1 = tangent(after, Vec2::ZERO);
            let bisect = d0.zip(d1).and_then(|(l, r)| tangent(l + r, Vec2::ZERO)).or(d0).or(d1).unwrap_or(Vec2::ZERO);
            let incoming = if orig.segment_is_line(l) { a.p.lerp(orig.anchors[l].p, 1.0 / 3.0) } else { a.h_in };
            let outgoing = if orig.segment_is_line(i) { a.p.lerp(orig.anchors[r].p, 1.0 / 3.0) } else { a.h_out };
            let cap = if labels.is_some() { 2.6 } else { 4.0 };
            let hin = q - bisect * (before.hypot() / 3.0);
            let hout = q + bisect * (after.hypot() / 3.0);
            sp.anchors[i] = Anchor::with_handles(
                a.p.lerp(q, influence),
                incoming + clamp_delta(hin - incoming, cap) * influence,
                outgoing + clamp_delta(hout - outgoing, cap) * influence,
            );
        }
    }
    Ok(())
}

pub(crate) fn round(
    result: &mut TraceResult,
    strength: f64,
    max_anchors: usize,
    labels: Option<Labels<'_>>,
    control: &TraceControl,
) -> Result<(), TraceError> {
    if !strength.is_finite() || strength <= 0.0 {
        return Ok(());
    }
    // The seam table needs more memory per point than the base fitter.
    let limit = max_anchors.min(MAX_INPUT);
    let mut count = result.anchor_count();
    if count > limit {
        return Err(TraceError::TooComplex { max: limit });
    }
    let strength = (strength.min(100.0) / 100.0).powf(1.3);
    let radius = strength * MAX_RADIUS;
    let prior = shared_vertices(result, control)?;
    soften_steps(result, &prior, labels, strength, control)?;
    drop(prior);
    let table = shared_vertices(result, control)?;
    for sp in result.paths.iter_mut().flat_map(|p| &mut p.path.subpaths) {
        control.check(sp.anchors.len() as u64)?;
        let Some(a) = sp.anchors.first() else { continue };
        let limits = sp.anchors.iter().fold(Rect::from_points(a.p, a.p), |r, a| r.union_pt(a.p));
        let local = radius.min(limits.width().min(limits.height()) * 0.18);
        let mut cuts = vec![Cut::default(); sp.anchors.len()];
        for (i, a) in sp.anchors.iter().enumerate() {
            let Some(v) = table.get(&key(a.p)) else { continue };
            if v.conflicting || v.count > 2 || (v.count == 1 && labels.is_some_and(|q| q.interior_seam(a.p))) {
                continue;
            }
            // Coincident pairs use the same radius (and the same two local edge lengths),
            // not bounds computed separately for each adjoining colour.
            let r = if v.count == 2 { radius } else { local };
            if let Some((l, out)) = incident(sp, i)
                && let Some(cut) = fillet(l, out, r)
            {
                cuts[i] = cut;
            }
        }
        count = count.saturating_add(cuts.iter().filter(|c| c.arc.is_some()).count());
        if count > max_anchors {
            return Err(TraceError::TooComplex { max: max_anchors });
        }
        *sp = refit(sp, &cuts);
    }
    soften_contours(result, labels, strength, control)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TracedPath;
    use vectorcraft_geom::PathData;

    fn polygon(points: &[(f64, f64)]) -> SubPath {
        SubPath::polyline(&points.iter().map(|&(x, y)| Point::new(x, y)).collect::<Vec<_>>(), true)
    }
    fn shape(outline: SubPath, holes: Vec<SubPath>) -> TracedPath {
        TracedPath { path: PathData::new(std::iter::once(outline).chain(holes).collect()), color: [0, 0, 0], pixels: 100, stroke: None }
    }

    #[test]
    fn trace_rounding_bounds_holes_and_zero() {
        let outer = polygon(&[(0., 0.), (160., 0.), (160., 120.), (0., 120.)]);
        let hole = polygon(&[(30., 30.), (30., 50.), (50., 50.), (50., 30.)]);
        let original = TraceResult { paths: vec![shape(outer, vec![hole])], palette: vec![[0, 0, 0]] };
        let mut rounded = original.clone();
        let ctl = TraceControl::default();
        round(&mut rounded, 0., 1000, None, &ctl).unwrap();
        assert_eq!(rounded, original);
        round(&mut rounded, 100., 1000, None, &ctl).unwrap();
        assert_eq!(rounded.paths.len(), 1);
        assert_eq!(rounded.palette, original.palette);
        let (a, b) = (&original.paths[0].path, &rounded.paths[0].path);
        let a_bounds = a.bounds().unwrap();
        let b_bounds = b.bounds().unwrap();
        for (p, q) in [(a_bounds.x0, b_bounds.x0), (a_bounds.y0, b_bounds.y0), (a_bounds.x1, b_bounds.x1), (a_bounds.y1, b_bounds.y1)] {
            assert!((p - q).abs() < 1e-8);
        }
        assert_eq!(b.subpaths.len(), 2);
        assert!(b.subpaths.iter().all(|sp| sp.closed && sp.anchors.len() == 8));
        assert!(b.subpaths[0].signed_area() > a.subpaths[0].signed_area() - 16.0);
        assert!(b.subpaths[1].signed_area() < 0.0);
    }

    #[test]
    fn trace_rounding_reversed_edge_and_cancellation() {
        let points = [(0., 0.), (0., 10.), (10., 10.), (10., 0.)];
        let a = polygon(&points);
        let mut b = a.clone();
        b.reverse();
        let mut result = TraceResult { paths: vec![shape(a, vec![]), shape(b, vec![])], palette: vec![[0, 0, 0]] };
        let ctl = TraceControl::default();
        round(&mut result, 100., 1000, None, &ctl).unwrap();
        let segs = |p: &TracedPath| (0..p.path.subpaths[0].segment_count()).map(|i| p.path.subpaths[0].segment(i)).collect::<Vec<_>>();
        let first = segs(&result.paths[0]);
        let second = segs(&result.paths[1]);
        for a in &first {
            assert!(
                second
                    .iter()
                    .any(|b| a.p0.distance(b.p3) < 1e-8 && a.p1.distance(b.p2) < 1e-8 && a.p2.distance(b.p1) < 1e-8 && a.p3.distance(b.p0) < 1e-8)
            );
        }
        ctl.cancel();
        assert!(matches!(round(&mut result, 100., 1000, None, &ctl), Err(TraceError::Cancelled)));
    }
}
