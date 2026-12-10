//! Commands backing the drawing tools (pencil, curvature, anchor tools, scissors, knife, eraser,
//! blob brush, smooth, path eraser, join).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use kurbo::{ParamCurve, ParamCurveNearest};
use serde_json::{Value, json};
use vectorcraft_color::{Color, Paint};
use vectorcraft_doc::{Appearance, Document, Node, NodeId, NodeKind, Selection};
use vectorcraft_geom::hit::fill_contains;
use vectorcraft_geom::{Anchor, AnchorKind, BezPath, FillRule, PathData, Point, Rect, SubPath, Vec2};
use vectorcraft_pathops as po;
use vectorcraft_pathops::{BoolOp, Cap, Join, SimplifyOptions};

use super::create::{add_look, add_node};
use super::*;
use crate::EngineError;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "path.freehand",
            "Pencil",
            [],
            None,
            "{points: [[x,y]…], fidelity?: pt (1.5), closed?, style?: \"pencil\"|\"brush\", fill?: bool, extend?: {id, end: \"start\"|\"end\"}} fit a freehand stroke → {id}",
            has_doc,
            freehand
        ),
        cmd!(
            "path.curvature",
            "Curvature",
            [],
            None,
            "{points: [{x, y, corner?}], closed?, id?} create (or with id: replace) a path curving through the points → {id}",
            has_doc,
            curvature
        ),
        cmd!(
            "path.removeAnchor",
            "Delete Anchor Point",
            [],
            None,
            "{id, subpath, anchor} remove one anchor, re-fitting the curve",
            has_doc,
            remove_anchor
        ),
        cmd!(
            "path.removeAnchors",
            "Remove Anchor Points",
            ["Object", "Path"],
            None,
            "{} remove the direct-selected anchors without opening their paths, refitting the curve round each → {removedObjects}",
            has_anchors,
            remove_anchors
        ),
        cmd!(
            "path.convertAnchor",
            "Convert Anchor Point",
            [],
            None,
            "{id, subpath, anchor, to: \"corner\"|\"smooth\", x?, y?} (smooth with x/y: out handle there, in handle mirrored)",
            has_doc,
            convert_anchor
        ),
        cmd!(
            "path.reshapeSegment",
            "Reshape Segment",
            [],
            None,
            "{id, subpath, segment, t, dx, dy} bend a segment so the point at t moves by (dx, dy)",
            has_doc,
            reshape_segment
        ),
        cmd!(
            "path.split",
            "Split Path",
            [],
            None,
            "{id, subpath, segment, t} or {id, subpath, anchor}: closed paths open there, open paths become two → {ids}",
            has_doc,
            split
        ),
        cmd!(
            "path.knife",
            "Knife",
            [],
            None,
            "{points: [[x,y]…]} cut closed shapes (selected, or all when nothing is selected) along the polyline → {ids}",
            has_doc,
            knife
        ),
        cmd!(
            "path.eraseRegion",
            "Eraser",
            [],
            None,
            "{points: [[x,y]…], size?: pt (10)} erase a round-brush stroke from paths (selected, or all) → {ids}",
            has_doc,
            erase_region
        ),
        cmd!(
            "path.eraseSegments",
            "Path Eraser",
            [],
            None,
            "{points: [[x,y]…], width?: pt (8)} erase the parts of selected paths under the drag → {ids}",
            has_selection,
            erase_segments
        ),
        cmd!(
            "path.smoothRegion",
            "Smooth",
            [],
            None,
            "{points: [[x,y]…], radius?: pt (12), fidelity?: pt (2.5)} smooth selected paths near the drag → {ids, before, after}",
            has_selection,
            smooth_region
        ),
        cmd!(
            "path.smoothSelection",
            "Smooth",
            [],
            None,
            "{amount: 0..1, round?: bool} smooth selected editable vector outlines without deleting anchors → {ids}",
            has_selection,
            smooth_selection
        ),
        cmd!(
            "path.joinScrub",
            "Join",
            [],
            None,
            "{points: [[x,y]…], tolerance?: pt (12)} join the open-path endpoints scrubbed over → {id}",
            has_doc,
            join_scrub
        ),
        cmd!(
            "path.blob",
            "Blob Brush",
            [],
            None,
            "{points: [[x,y]…], size?: pt (10), merge?: true} filled brush shape, merged with touching same-colour blobs → {id}",
            has_doc,
            blob
        ),
    ]
}

// ---------- helpers ----------

/// `[[x,y]…]` or `[{x,y}…]`; non-finite points are dropped.
fn points_param(p: &Value, key: &str, cmd: &str) -> Result<Vec<Point>> {
    let a = p.get(key).and_then(Value::as_array).ok_or_else(|| bad(cmd, format!("missing array `{key}`")))?;
    let pts: Vec<Point> = a
        .iter()
        .filter_map(|v| match v {
            Value::Array(xy) => Some(Point::new(xy.first()?.as_f64()?, xy.get(1)?.as_f64()?)),
            Value::Object(_) => Some(Point::new(v.get("x")?.as_f64()?, v.get("y")?.as_f64()?)),
            _ => None,
        })
        .filter(|p| p.x.is_finite() && p.y.is_finite())
        .collect();
    if pts.is_empty() {
        return Err(bad(cmd, "need at least one point"));
    }
    Ok(pts)
}

fn usize_req(p: &Value, key: &str, cmd: &str) -> Result<usize> {
    p.get(key).and_then(Value::as_u64).map(|v| v as usize).ok_or_else(|| bad(cmd, format!("missing integer `{key}`")))
}

fn path_mut(d: &mut Document, id: NodeId) -> Result<&mut PathData> {
    let n = d.node_mut(id).ok_or(EngineError::NoNode(id))?;
    match &mut n.kind {
        NodeKind::Path { path, live, .. } => {
            *live = None;
            Ok(path)
        }
        _ => Err(EngineError::Other(format!("object {id} is not a path"))),
    }
}

fn path_of(d: &Document, id: NodeId) -> Result<(PathData, FillRule)> {
    match d.node(id).map(|n| &n.kind) {
        Some(NodeKind::Path { path, rule, .. }) => Ok((path.clone(), *rule)),
        Some(_) => Err(EngineError::Other(format!("object {id} is not a path"))),
        None => Err(EngineError::NoNode(id)),
    }
}

fn dist_to_polyline(pts: &[Point], q: Point) -> f64 {
    if pts.len() == 1 {
        return pts[0].distance(q);
    }
    pts.windows(2)
        .map(|w| {
            let (a, b) = (w[0], w[1]);
            let ab = b - a;
            let l2 = ab.hypot2();
            let t = if l2 < 1e-18 { 0.0 } else { ((q - a).dot(ab) / l2).clamp(0.0, 1.0) };
            (a + ab * t).distance(q)
        })
        .fold(f64::INFINITY, f64::min)
}

fn poly_bounds(pts: &[Point], pad: f64) -> Rect {
    let r = pts.iter().fold(Rect::from_points(pts[0], pts[0]), |r, p| r.union_pt(*p));
    r.inflate(pad, pad)
}

/// The filled area painted by a round brush of diameter `size` along `pts`.
fn brush_region(pts: &[Point], size: f64) -> PathData {
    let mut pts = pts.to_vec();
    if pts.len() == 1 {
        pts.push(pts[0] + Vec2::new(0.01, 0.0));
    }
    po::outline_stroke(&PathData::single(SubPath::polyline(&pts, false)), size, Cap::Round, Join::Round, 4.0)
}

/// Path leaves the area tools act on: under the selected objects, or every path when nothing is
/// selected. Only editable, non-guide paths whose bounds meet `area`.
fn target_paths(doc: &Document, sel: &Selection, area: Rect) -> Vec<NodeId> {
    let mut out = vec![];
    let mut push = |n: &Node| {
        if let NodeKind::Path { guide: false, path, .. } = &n.kind
            && path.control_bounds().is_some_and(|b| b.inflate(0.5, 0.5).intersect(area).area() > 0.0 || b.width() == 0.0 || b.height() == 0.0)
            && !out.contains(&n.id)
        {
            out.push(n.id);
        }
    };
    if sel.is_empty() {
        doc.walk(&mut push);
    } else {
        for id in &sel.objects {
            if let Some(n) = doc.node(*id) {
                n.walk(&mut |c: &Node| push(c));
            }
        }
    }
    out.retain(|id| doc.is_editable(*id));
    out
}

/// The members of a compound path with geometry `pd`: one path per subpath, with fresh ids.
fn compound_members(d: &mut Document, pd: PathData) -> Vec<Arc<Node>> {
    pd.subpaths.into_iter().map(|sp| Arc::new(Node::path(d.alloc_id(), PathData::single(sp), Appearance::default()))).collect()
}

/// Give path or compound path `id` the geometry `pd` (dropping a live shape; a compound's members
/// are rebuilt, one per subpath).
pub(super) fn set_geometry(d: &mut Document, id: NodeId, pd: PathData) -> Result<()> {
    if matches!(d.node(id).map(|n| &n.kind), Some(NodeKind::Compound { .. })) {
        let members = compound_members(d, pd);
        if let Some(NodeKind::Compound { children, .. }) = d.node_mut(id).map(|n| &mut n.kind) {
            *children = members;
        }
        return Ok(());
    }
    *path_mut(d, id)? = pd;
    Ok(())
}

/// A copy of path or compound path node `id` (fresh ids, no live shape) with geometry `pd`.
fn sibling_with(d: &mut Document, id: NodeId, pd: PathData) -> Result<Node> {
    let mut n = d.node(id).ok_or(EngineError::NoNode(id))?.clone();
    n.id = d.alloc_id();
    match &mut n.kind {
        NodeKind::Path { path, live, .. } => {
            *path = pd;
            *live = None;
        }
        NodeKind::Compound { children, .. } => *children = compound_members(d, pd),
        _ => {}
    }
    Ok(n)
}

/// Replace path or compound path `id` with `pieces` (first keeps the id, the rest go right above
/// it; none removes it). Returns ids.
pub(super) fn replace_with_pieces(d: &mut Document, id: NodeId, pieces: Vec<PathData>) -> Result<Vec<NodeId>> {
    let mut it = pieces.into_iter();
    let Some(first) = it.next() else {
        d.remove(id)?;
        return Ok(vec![]);
    };
    let (parent, idx, _) = d.position(id).ok_or(EngineError::NoNode(id))?;
    let mut ids = vec![id];
    for (k, pd) in it.enumerate() {
        let n = sibling_with(d, id, pd)?;
        ids.push(d.insert(parent, idx + 1 + k, n)?);
    }
    set_geometry(d, id, first)?;
    Ok(ids)
}

pub(super) fn ids_json(ids: &[NodeId]) -> Value {
    json!({ "ids": ids.iter().map(|i| i.0).collect::<Vec<_>>() })
}

/// Split a filled path into connected pieces (each outer contour with its holes).
pub(super) fn components(pd: &PathData) -> Vec<PathData> {
    let subs: Vec<&SubPath> = pd.subpaths.iter().filter(|s| s.closed && s.anchors.len() >= 2).collect();
    if subs.len() <= 1 {
        return if pd.is_empty() { vec![] } else { vec![pd.clone()] };
    }
    let bps: Vec<BezPath> = subs
        .iter()
        .map(|s| {
            let mut b = BezPath::new();
            s.to_bezpath_into(&mut b);
            b
        })
        .collect();
    let samples: Vec<Point> = subs.iter().map(|s| s.segment(0).eval(0.5)).collect();
    let n = subs.len();
    let inside = |j: usize, i: usize| fill_contains(&bps[j], FillRule::NonZero, samples[i]);
    let depth: Vec<usize> = (0..n).map(|i| (0..n).filter(|&j| j != i && inside(j, i)).count()).collect();
    let areas: Vec<f64> = subs.iter().map(|s| s.area().abs()).collect();
    let outers: Vec<usize> = (0..n).filter(|&i| depth[i].is_multiple_of(2)).collect();
    let mut groups: Vec<Vec<SubPath>> = outers.iter().map(|&o| vec![subs[o].clone()]).collect();
    for h in (0..n).filter(|&i| !depth[i].is_multiple_of(2)) {
        let best = outers
            .iter()
            .enumerate()
            .filter(|(_, o)| depth[**o] + 1 == depth[h] && inside(**o, h))
            .min_by(|a, b| areas[*a.1].total_cmp(&areas[*b.1]));
        if let Some((k, _)) = best {
            groups[k].push(subs[h].clone());
        }
    }
    groups.into_iter().map(PathData::new).collect()
}

/// The pieces of `sp` where `remove(point)` is false. `None` when nothing is removed.
fn cut_subpath(sp: &SubPath, remove: &dyn Fn(Point) -> bool) -> Option<Vec<SubPath>> {
    let nseg = sp.segment_count();
    if nseg == 0 {
        return sp.anchors.first().filter(|a| remove(a.p)).map(|_| vec![]);
    }
    const K: usize = 24;
    let mut runs: Vec<Vec<(usize, f64, f64)>> = vec![];
    let mut cur: Vec<(usize, f64, f64)> = vec![];
    let mut any = false;
    for i in 0..nseg {
        let c = sp.segment(i);
        let mut prev_t = 0.0;
        let mut prev_rm = remove(c.eval(0.0));
        let mut start = if prev_rm { None } else { Some(0.0) };
        if prev_rm {
            any = true;
            if !cur.is_empty() {
                runs.push(std::mem::take(&mut cur));
            }
        }
        for k in 1..=K {
            let t = k as f64 / K as f64;
            let rm = remove(c.eval(t));
            if rm != prev_rm {
                let (mut lo, mut hi) = (prev_t, t);
                for _ in 0..30 {
                    let m = 0.5 * (lo + hi);
                    if remove(c.eval(m)) == prev_rm { lo = m } else { hi = m }
                }
                let b = 0.5 * (lo + hi);
                if prev_rm {
                    start = Some(b);
                } else {
                    any = true;
                    if let Some(s) = start.take() {
                        cur.push((i, s, b));
                    }
                    runs.push(std::mem::take(&mut cur));
                }
            }
            prev_t = t;
            prev_rm = rm;
        }
        if let Some(s) = start {
            cur.push((i, s, 1.0));
        }
    }
    if !cur.is_empty() {
        runs.push(cur);
    }
    runs.retain(|r| !r.is_empty());
    if !any {
        return None;
    }
    // A closed path's last and first runs meet at anchor 0.
    if sp.closed && runs.len() >= 2 {
        let first_starts = runs.first().and_then(|r| r.first()).is_some_and(|s| s.0 == 0 && s.1 == 0.0);
        let last_ends = runs.last().and_then(|r| r.last()).is_some_and(|s| s.0 + 1 == nseg && s.2 == 1.0);
        if first_starts && last_ends {
            let first = runs.remove(0);
            if let Some(last) = runs.last_mut() {
                last.extend(first);
            }
        }
    }
    let out = runs
        .iter()
        .filter(|r| r.len() > 1 || r[0].2 - r[0].1 > 1e-4)
        .map(|r| {
            let mut anchors: Vec<Anchor> = vec![];
            for &(i, t0, t1) in r {
                let c = sp.segment(i).subsegment(t0..t1);
                let (h1, h2) = if sp.segment_is_line(i) { (c.p0, c.p3) } else { (c.p1, c.p2) };
                match anchors.last_mut() {
                    Some(a) => a.h_out = h1,
                    None => anchors.push(Anchor { h_out: h1, ..Anchor::corner(c.p0) }),
                }
                anchors.push(Anchor { p: c.p3, h_in: h2, h_out: c.p3, kind: AnchorKind::Corner });
            }
            for a in &mut anchors {
                *a = Anchor::with_handles(a.p, a.h_in, a.h_out);
            }
            SubPath::new(anchors, false)
        })
        .filter(|s| s.anchors.len() >= 2)
        .collect();
    Some(out)
}

/// Erase from an outline path (open or closed) where `remove` holds. Returns the new geometry per
/// output object (one object per piece when the path had a single subpath), or None if unchanged.
pub(super) fn erase_outline(pd: &PathData, remove: &dyn Fn(Point) -> bool) -> Option<Vec<PathData>> {
    let mut changed = false;
    let mut subs = vec![];
    for sp in &pd.subpaths {
        match cut_subpath(sp, remove) {
            Some(pieces) => {
                changed = true;
                subs.extend(pieces);
            }
            None => subs.push(sp.clone()),
        }
    }
    if !changed {
        return None;
    }
    Some(if pd.subpaths.len() == 1 {
        subs.into_iter().map(PathData::single).collect()
    } else if subs.is_empty() {
        vec![]
    } else {
        vec![PathData::new(subs)]
    })
}

fn stroke_paint(s: &Session) -> Paint {
    if s.paint.stroke.is_none() { Paint::solid(Color::BLACK) } else { s.paint.stroke.clone() }
}

fn path_kind(path: PathData) -> NodeKind {
    NodeKind::Path { path, rule: FillRule::NonZero, live: None, clipping: false, guide: false }
}

// ---------- Pencil / Paintbrush ----------

/// Fit a freehand polyline: drop jitter, build a spline through the samples (sharp turns stay
/// corners) and simplify it to `tol`.
fn fit_freehand(pts: &[Point], tol: f64, closed: bool) -> SubPath {
    let min = (tol * 0.3).max(0.05);
    let (Some(&p0), Some(&pn)) = (pts.first(), pts.last()) else { return SubPath::new(vec![], closed) };
    let mut kept: Vec<Point> = vec![p0];
    for &p in pts.iter().skip(1) {
        if kept.last().is_none_or(|k| k.distance(p) >= min) {
            kept.push(p);
        }
    }
    // The last sample always ends the stroke.
    if kept.len() > 1 {
        if let Some(k) = kept.last_mut() {
            *k = pn;
        }
    } else if pts.len() > 1 {
        kept.push(pn);
    }
    let n = kept.len();
    let marked: Vec<(Point, bool)> = (0..n)
        .map(|i| {
            let corner = if i == 0 || i + 1 == n {
                false
            } else {
                let (a, b) = (kept[i] - kept[i - 1], kept[i + 1] - kept[i]);
                a.dot(b) / (a.hypot() * b.hypot()).max(1e-12) < -0.2 // turn > ~100°
            };
            (kept[i], corner)
        })
        .collect();
    let sp = vectorcraft_tools::draw2::catmull_rom(&marked, closed);
    if sp.anchors.len() < 3 {
        return sp;
    }
    let fitted = po::simplify_with(&PathData::single(sp.clone()), &SimplifyOptions { tolerance: tol, corner_angle_deg: 60.0, straight_lines: false });
    fitted.subpaths.into_iter().next().filter(|s| s.anchors.len() >= 2).unwrap_or(sp)
}

fn freehand(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "path.freehand";
    let mut pts = points_param(p, "points", C)?;
    let tol = f64_or(p, "fidelity", 1.5).clamp(0.05, 100.0);
    let closed = bool_or(p, "closed", false);
    let brush = str_param(p, "style") == Some("brush");
    if let Some(ext) = p.get("extend").filter(|v| !v.is_null()) {
        let id = id_param(ext, "id").ok_or_else(|| bad(C, "extend needs id"))?;
        let at_start = str_param(ext, "end") == Some("start");
        let (pd, _) = path_of(&s.doc()?.doc, id)?;
        let si = pd.subpaths.iter().rposition(|s| !s.closed && !s.anchors.is_empty()).ok_or_else(|| bad(C, "path has no open end"))?;
        let mut sp = pd.subpaths[si].clone();
        if at_start {
            sp.reverse();
        }
        let (Some(first), Some(end)) = (sp.anchors.first().map(|a| a.p), sp.anchors.last().map(|a| a.p)) else {
            return Err(bad(C, "path has no open end"));
        };
        let Some(p0) = pts.first_mut() else { return Err(bad(C, "needs points")) };
        *p0 = end;
        if pts.len() < 2 {
            return Ok(json!({ "id": id.0 }));
        }
        let close_tol = (tol * 4.0).max(6.0);
        let closing = sp.anchors.len() >= 2 && pts.last().is_some_and(|p| p.distance(first) <= close_tol);
        if closing && let Some(l) = pts.last_mut() {
            *l = first;
        }
        let fit = fit_freehand(&pts, tol, false);
        let mut add = fit.anchors;
        if let (Some(last), Some(a0)) = (sp.anchors.last_mut(), add.first()) {
            last.h_out = a0.h_out;
        }
        if !add.is_empty() {
            add.remove(0);
        }
        sp.anchors.extend(add);
        if closing
            && sp.anchors.len() > 2
            && let Some(l) = sp.anchors.pop()
            && let Some(a0) = sp.anchors.first_mut()
        {
            a0.h_in = l.h_in;
            sp.closed = true;
        }
        for a in &mut sp.anchors {
            *a = Anchor::with_handles(a.p, a.h_in, a.h_out);
        }
        s.edit(if brush { "Paintbrush" } else { "Pencil" }, |d, sel| {
            let path = path_mut(d, id)?;
            if at_start && !sp.closed {
                sp.reverse();
            }
            path.subpaths[si] = sp;
            sel.set([id]);
            Ok(())
        })?;
        return Ok(json!({ "id": id.0 }));
    }
    if pts.len() < 2 {
        return Err(bad(C, "need at least two points"));
    }
    let sp = fit_freehand(&pts, tol, closed);
    let fill = if bool_or(p, "fill", false) { s.paint.fill.clone() } else { Paint::None };
    let look = s.new_art_look(fill, stroke_paint(s), s.paint.stroke_width.max(0.1));
    add_look(s, if brush { "Paintbrush" } else { "Pencil" }, path_kind(PathData::single(sp)), look, None)
}

// ---------- Curvature ----------

fn curvature(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "path.curvature";
    let arr = p.get("points").and_then(Value::as_array).ok_or_else(|| bad(C, "missing points"))?;
    let pts: Vec<(Point, bool)> = arr
        .iter()
        .filter_map(|v| {
            let pt = match v {
                Value::Array(xy) => Point::new(xy.first()?.as_f64()?, xy.get(1)?.as_f64()?),
                _ => Point::new(v.get("x")?.as_f64()?, v.get("y")?.as_f64()?),
            };
            (pt.x.is_finite() && pt.y.is_finite()).then(|| (pt, v.get("corner").and_then(Value::as_bool).unwrap_or(false)))
        })
        .collect();
    if pts.is_empty() {
        return Err(bad(C, "need at least one point"));
    }
    let sp = vectorcraft_tools::draw2::catmull_rom(&pts, bool_or(p, "closed", false));
    if let Some(id) = id_param(p, "id") {
        s.edit("Curvature", |d, sel| {
            *path_mut(d, id)? = PathData::single(sp);
            sel.set([id]);
            Ok(())
        })?;
        return Ok(json!({ "id": id.0 }));
    }
    let mut look = s.new_art_look(s.paint.fill.clone(), s.paint.stroke.clone(), s.paint.stroke_width);
    let ap = &mut look.appearance;
    if ap.stroke_paint().is_none() && ap.fill_paint().is_none() {
        ap.set_stroke(Paint::solid(Color::BLACK));
    }
    add_look(s, "Curvature", path_kind(PathData::single(sp)), look, None)
}

// ---------- anchor tools ----------

fn remove_anchor(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "path.removeAnchor";
    let id = id_param(p, "id").ok_or_else(|| bad(C, "missing id"))?;
    let si = p.get("subpath").and_then(Value::as_u64).unwrap_or(0) as usize;
    let ai = usize_req(p, "anchor", C)?;
    let removed = s.edit("Delete Anchor Point", |d, sel| {
        let sp = path_mut(d, id)?.subpaths.get(si).ok_or_else(|| EngineError::Other("no such subpath".into()))?;
        if ai >= sp.anchors.len() {
            return Err(EngineError::Other("no such anchor".into()));
        }
        remove_anchors_of(d, sel, id, [(si, ai)])
    })?;
    Ok(json!({ "removedObject": removed }))
}

fn remove_anchors(s: &mut Session, _: &Value) -> Result<Value> {
    let st = s.doc()?;
    let jobs: Vec<(NodeId, Vec<(usize, usize)>)> = st
        .selection
        .anchors
        .iter()
        .filter(|(id, set)| !set.is_empty() && st.doc.node(**id).is_some_and(|n| matches!(n.kind, NodeKind::Path { .. })))
        .map(|(id, set)| (*id, set.iter().copied().collect()))
        .collect();
    if jobs.is_empty() {
        return Err(bad("path.removeAnchors", "direct-select anchor points of a path"));
    }
    let removed = s.edit("Remove Anchor Points", |d, sel| {
        let mut removed = 0;
        for (id, anchors) in jobs {
            removed += usize::from(remove_anchors_of(d, sel, id, anchors)?);
        }
        Ok(removed)
    })?;
    Ok(json!({ "removedObjects": removed }))
}

/// Remove `anchors` (subpath, anchor) of path `id` without opening it, refitting the curve round
/// each one; a subpath left with one anchor goes, and the path with its last subpath. True when
/// the path went.
fn remove_anchors_of(d: &mut Document, sel: &mut Selection, id: NodeId, anchors: impl IntoIterator<Item = (usize, usize)>) -> Result<bool> {
    let mut anchors: Vec<(usize, usize)> = anchors.into_iter().collect();
    // The last first, so the indexes still to come stay valid.
    anchors.sort_unstable_by(|a, b| b.cmp(a));
    anchors.dedup();
    let path = path_mut(d, id)?;
    for (si, ai) in anchors {
        if let Some(sp) = path.subpaths.get_mut(si) {
            po::remove_anchor(sp, ai);
        }
    }
    path.subpaths.retain(|sp| sp.anchors.len() >= 2);
    let gone = path.is_empty();
    if gone {
        d.remove(id)?;
        sel.remove(id);
    } else {
        sel.anchors.remove(&id);
    }
    Ok(gone)
}

fn convert_anchor(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "path.convertAnchor";
    let id = id_param(p, "id").ok_or_else(|| bad(C, "missing id"))?;
    let si = p.get("subpath").and_then(Value::as_u64).unwrap_or(0) as usize;
    let ai = usize_req(p, "anchor", C)?;
    let smooth = str_param(p, "to") == Some("smooth");
    let target = match (p.get("x").and_then(Value::as_f64), p.get("y").and_then(Value::as_f64)) {
        (Some(x), Some(y)) => Some(Point::new(x, y)),
        _ => None,
    };
    s.edit("Convert Anchor Point", |d, _| {
        let path = path_mut(d, id)?;
        let sp = path.subpaths.get_mut(si).ok_or_else(|| EngineError::Other("no such subpath".into()))?;
        let a = sp.anchors.get_mut(ai).ok_or_else(|| EngineError::Other("no such anchor".into()))?;
        match target {
            _ if !smooth => a.retract(),
            Some(t) if t.distance(a.p) > 1e-9 => *a = Anchor::smooth(a.p, t),
            Some(_) => a.retract(),
            None => {
                sp.smooth_anchor(ai);
            }
        }
        Ok(())
    })?;
    ok()
}

fn reshape_segment(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "path.reshapeSegment";
    let id = id_param(p, "id").ok_or_else(|| bad(C, "missing id"))?;
    let si = p.get("subpath").and_then(Value::as_u64).unwrap_or(0) as usize;
    let seg = usize_req(p, "segment", C)?;
    let t = f64_or(p, "t", 0.5).clamp(0.05, 0.95);
    let dv = Vec2::new(f64_or(p, "dx", 0.0), f64_or(p, "dy", 0.0));
    if !(dv.x.is_finite() && dv.y.is_finite()) {
        return Err(bad(C, "invalid delta"));
    }
    s.edit("Reshape", |d, _| {
        let path = path_mut(d, id)?;
        let sp = path.subpaths.get_mut(si).ok_or_else(|| EngineError::Other("no such subpath".into()))?;
        if seg >= sp.segment_count() {
            return Err(EngineError::Other("no such segment".into()));
        }
        let n = sp.anchors.len();
        // Moving both inner control points by v moves B(t) by 3t(1-t)·v. A smooth anchor stays
        // smooth: its other handle turns with the moved one.
        let v = dv / (3.0 * t * (1.0 - t));
        let (i0, i1) = (seg % n, (seg + 1) % n);
        if let Some(a) = sp.anchors.get_mut(i0) {
            a.set_handle(true, a.h_out + v, false);
        }
        if let Some(b) = sp.anchors.get_mut(i1) {
            b.set_handle(false, b.h_in + v, false);
        }
        Ok(())
    })?;
    ok()
}

// ---------- Scissors ----------

fn split(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "path.split";
    let id = id_param(p, "id").ok_or_else(|| bad(C, "missing id"))?;
    let si = p.get("subpath").and_then(Value::as_u64).unwrap_or(0) as usize;
    let anchor = p.get("anchor").and_then(Value::as_u64).map(|v| v as usize);
    let seg = p.get("segment").and_then(Value::as_u64).map(|v| v as usize);
    if anchor.is_none() && seg.is_none() {
        return Err(bad(C, "need `anchor` or `segment` + `t`"));
    }
    let t = f64_or(p, "t", 0.5);
    if !t.is_finite() || p.get("t").is_some_and(|v| !v.is_f64() && !v.is_i64() && !v.is_u64()) {
        return Err(bad(C, "invalid t"));
    }
    let ids = s.edit("Split Path", |d, sel| {
        let path = path_mut(d, id)?;
        let mut sp = path.subpaths.get(si).cloned().ok_or_else(|| EngineError::Other("no such subpath".into()))?;
        let n = sp.anchors.len();
        let k = match (anchor, seg) {
            (Some(a), _) if a < n => a,
            (Some(_), _) => return Err(EngineError::Other("no such anchor".into())),
            (None, Some(g)) if g < sp.segment_count() => {
                if t <= 1e-6 {
                    g
                } else if t >= 1.0 - 1e-6 {
                    (g + 1) % n
                } else {
                    sp.insert_anchor(g, t)
                }
            }
            _ => return Err(EngineError::Other("no such segment".into())),
        };
        let mut pieces = sp.cut_at(&std::collections::BTreeSet::from([k]));
        if sp.closed {
            path.subpaths[si] = pieces.pop().ok_or_else(|| EngineError::Other("no such anchor".into()))?;
            sel.set([id]);
            return Ok(vec![id]);
        }
        let [left, right] = <[SubPath; 2]>::try_from(pieces).map_err(|_| EngineError::Other("cannot split an open path at its end point".into()))?;
        if path.subpaths.len() == 1 {
            path.subpaths[0] = left;
            let node = sibling_with(d, id, PathData::single(right))?;
            let (parent, idx, _) = d.position(id).ok_or(EngineError::NoNode(id))?;
            let nid = d.insert(parent, idx + 1, node)?;
            sel.set([id, nid]);
            Ok(vec![id, nid])
        } else {
            path.subpaths[si] = left;
            path.subpaths.insert(si + 1, right);
            sel.set([id]);
            Ok(vec![id])
        }
    })?;
    Ok(ids_json(&ids))
}

// ---------- Knife / Eraser ----------

/// Width of the slit the knife leaves between pieces.
const KNIFE_GAP: f64 = 0.05;

fn knife(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "path.knife";
    let pts = points_param(p, "points", C)?;
    if pts.len() < 2 {
        return Err(bad(C, "need at least two points"));
    }
    let st = s.doc()?;
    let strip = po::outline_stroke(&PathData::single(SubPath::polyline(&pts, false)), KNIFE_GAP, Cap::Butt, Join::Round, 4.0);
    let mut plan: Vec<(NodeId, Vec<PathData>)> = vec![];
    for id in target_paths(&st.doc, &st.selection, poly_bounds(&pts, 1.0)) {
        let (pd, rule) = path_of(&st.doc, id)?;
        if !pd.is_closed() {
            continue;
        }
        let pieces = components(&po::boolean(&pd, rule, &strip, FillRule::NonZero, BoolOp::Difference));
        if pieces.len() >= 2 {
            plan.push((id, pieces));
        }
    }
    if plan.is_empty() {
        return Ok(json!({ "ids": [] }));
    }
    let ids = s.edit("Knife", |d, sel| {
        let mut all = vec![];
        for (id, pieces) in plan {
            all.extend(replace_with_pieces(d, id, pieces)?);
        }
        sel.set(all.iter().copied());
        Ok(all)
    })?;
    Ok(ids_json(&ids))
}

fn erase_region(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "path.eraseRegion";
    let pts = points_param(p, "points", C)?;
    let size = f64_or(p, "size", 10.0);
    if !(size.is_finite() && size > 0.0) {
        return Err(bad(C, "size must be positive"));
    }
    let r = size / 2.0;
    let st = s.doc()?;
    let region = brush_region(&pts, size);
    let mut plan: Vec<(NodeId, Vec<PathData>)> = vec![];
    for id in target_paths(&st.doc, &st.selection, poly_bounds(&pts, r)) {
        let (pd, rule) = path_of(&st.doc, id)?;
        if pd.is_closed() {
            if po::area(&po::boolean(&pd, rule, &region, FillRule::NonZero, BoolOp::Intersect), FillRule::NonZero) <= 1e-6 {
                continue;
            }
            plan.push((id, components(&po::boolean(&pd, rule, &region, FillRule::NonZero, BoolOp::Difference))));
        } else if let Some(pieces) = erase_outline(&pd, &|q| dist_to_polyline(&pts, q) <= r) {
            plan.push((id, pieces));
        }
    }
    apply_plan(s, "Eraser", plan)
}

fn apply_plan(s: &mut Session, label: &str, plan: Vec<(NodeId, Vec<PathData>)>) -> Result<Value> {
    if plan.is_empty() {
        return Ok(json!({ "ids": [] }));
    }
    let ids = s.edit(label, |d, sel| {
        let mut all = vec![];
        for (id, pieces) in plan {
            all.extend(replace_with_pieces(d, id, pieces)?);
        }
        sel.set(all.iter().copied());
        Ok(all)
    })?;
    Ok(ids_json(&ids))
}

fn erase_segments(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "path.eraseSegments";
    let pts = points_param(p, "points", C)?;
    let w = f64_or(p, "width", 8.0);
    if !(w.is_finite() && w > 0.0) {
        return Err(bad(C, "width must be positive"));
    }
    let st = s.doc()?;
    let mut plan = vec![];
    for id in target_paths(&st.doc, &st.selection, poly_bounds(&pts, w)) {
        let (pd, _) = path_of(&st.doc, id)?;
        if let Some(pieces) = erase_outline(&pd, &|q| dist_to_polyline(&pts, q) <= w / 2.0) {
            plan.push((id, pieces));
        }
    }
    apply_plan(s, "Path Eraser", plan)
}

// ---------- Smooth ----------

/// Refit the anchors of an open run `a[lo..=hi]` keeping its end points and outer handles.
fn refit_run(anchors: &[Anchor], tol: f64) -> Vec<Anchor> {
    let piece = PathData::single(SubPath::new(anchors.to_vec(), false));
    let fitted = po::simplify_with(&piece, &SimplifyOptions { tolerance: tol, corner_angle_deg: 179.0, straight_lines: false });
    let Some(mut out) = fitted.subpaths.into_iter().next().map(|s| s.anchors).filter(|a| a.len() >= 2) else { return anchors.to_vec() };
    let (f, l) = (anchors[0], anchors[anchors.len() - 1]);
    let last = out.len() - 1;
    out[0].p = f.p;
    out[0].h_in = f.h_in;
    out[last].p = l.p;
    out[last].h_out = l.h_out;
    for a in &mut out {
        *a = Anchor::with_handles(a.p, a.h_in, a.h_out);
    }
    out
}

/// Test the curve, not just its anchors: a brush can cross a long segment between distant ends.
fn smooth_marks(sp: &SubPath, pts: &[Point], radius: f64) -> Vec<bool> {
    let mut marked: Vec<bool> = sp.anchors.iter().map(|a| dist_to_polyline(pts, a.p) <= radius).collect();
    let area = poly_bounds(pts, radius + 0.01);
    let brush: Vec<_> =
        if pts.len() == 1 { vec![kurbo::Line::new(pts[0], pts[0])] } else { pts.windows(2).map(|w| kurbo::Line::new(w[0], w[1])).collect() };
    for i in 0..sp.segment_count() {
        let c = sp.segment(i);
        let bounds = Rect::from_points(c.p0, c.p3).union_pt(c.p1).union_pt(c.p2);
        if marked[i] && marked[(i + 1) % marked.len()] {
            continue;
        }
        if bounds.inflate(radius + 0.01, radius + 0.01).intersect(area).is_zero_area() {
            continue;
        }
        let mut curve = BezPath::new();
        curve.move_to(c.p0);
        curve.curve_to(c.p1, c.p2, c.p3);
        let tolerance = (radius * 0.1).clamp(0.01, 0.5);
        let mut last = c.p0;
        let mut hit = false;
        kurbo::flatten(curve, tolerance, |el| {
            if let kurbo::PathEl::LineTo(q) = el {
                if !hit {
                    let line = kurbo::Line::new(last, q);
                    hit = brush.iter().any(|b| {
                        let distance = line
                            .nearest(b.p0, 1e-6)
                            .distance_sq
                            .min(line.nearest(b.p1, 1e-6).distance_sq)
                            .min(b.nearest(last, 1e-6).distance_sq)
                            .min(b.nearest(q, 1e-6).distance_sq);
                        distance <= (radius + tolerance).powi(2) || !kurbo::PathSeg::Line(line).intersect_line(*b).is_empty()
                    });
                }
                last = q;
            }
        });
        if hit {
            let next = (i + 1) % marked.len();
            marked[i] = true;
            marked[next] = true;
        }
    }
    marked
}

fn smooth_subpath(sp: &SubPath, pts: &[Point], radius: f64, tol: f64) -> Option<SubPath> {
    let n = sp.anchors.len();
    if n < 3 {
        return None;
    }
    let marked = smooth_marks(sp, pts, radius);
    if !marked.iter().any(|m| *m) {
        return None;
    }
    if sp.closed {
        let Some(k) = marked.iter().position(|m| !m) else {
            // Everything is in range: smooth the whole closed path.
            let f =
                po::simplify_with(&PathData::single(sp.clone()), &SimplifyOptions { tolerance: tol, corner_angle_deg: 179.0, straight_lines: false });
            return f.subpaths.into_iter().next();
        };
        // Rotate so an untouched anchor comes first, duplicate it at the end and treat as open.
        let mut open = sp.clone();
        open.anchors.rotate_left(k);
        let mut m = marked.clone();
        m.rotate_left(k);
        open.anchors.push(open.anchors[0]);
        m.push(false);
        open.closed = false;
        let mut res = smooth_open(&open.anchors, &m, tol);
        let l = res.pop()?;
        if let Some(r0) = res.first_mut() {
            r0.h_in = l.h_in;
        }
        return Some(SubPath::new(res, true));
    }
    Some(SubPath::new(smooth_open(&sp.anchors, &marked, tol), false))
}

fn smooth_open(anchors: &[Anchor], marked: &[bool], tol: f64) -> Vec<Anchor> {
    let n = anchors.len();
    let mut runs = vec![];
    let mut i = 0;
    while i < n {
        if marked[i] {
            let a = i;
            while i + 1 < n && marked[i + 1] {
                i += 1;
            }
            runs.push((a, i));
        }
        i += 1;
    }
    let mut out = anchors.to_vec();
    for (a, b) in runs.into_iter().rev() {
        let lo = a.saturating_sub(1);
        let hi = (b + 1).min(n - 1);
        if hi - lo < 2 {
            continue;
        }
        let new = refit_run(&out[lo..=hi], tol);
        out.splice(lo..=hi, new);
    }
    out
}

fn smooth_region(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "path.smoothRegion";
    let pts = points_param(p, "points", C)?;
    let radius = f64_or(p, "radius", 12.0);
    let tol = f64_or(p, "fidelity", 2.5);
    if !radius.is_finite() || radius < 0.0 || !tol.is_finite() || tol <= 0.0 {
        return Err(bad(C, "radius must be non-negative and fidelity positive, both finite"));
    }
    let tol = tol.clamp(0.05, 100.0);
    let st = s.doc()?;
    let mut plan = vec![];
    let (mut before, mut after) = (0, 0);
    for id in target_paths(&st.doc, &st.selection, poly_bounds(&pts, radius)) {
        let (pd, _) = path_of(&st.doc, id)?;
        let mut changed = false;
        let subs: Vec<SubPath> = pd
            .subpaths
            .iter()
            .map(|sp| match smooth_subpath(sp, &pts, radius, tol) {
                Some(n) if n != *sp && n.anchors.len() >= 2 => {
                    changed = true;
                    n
                }
                _ => sp.clone(),
            })
            .collect();
        if changed {
            let np = PathData::new(subs);
            before += pd.anchor_count();
            after += np.anchor_count();
            plan.push((id, np));
        }
    }
    if plan.is_empty() {
        return Ok(json!({ "ids": [], "before": 0, "after": 0 }));
    }
    let ids: Vec<NodeId> = plan.iter().map(|(id, _)| *id).collect();
    s.edit("Smooth", |d, _| {
        for (id, np) in plan {
            *path_mut(d, id)? = np;
        }
        Ok(())
    })?;
    let mut v = ids_json(&ids);
    v["before"] = json!(before);
    v["after"] = json!(after);
    Ok(v)
}

type SmoothPointKey = (u64, u64);
fn smooth_key(p: Point) -> SmoothPointKey {
    ((p.x + 0.0).to_bits(), (p.y + 0.0).to_bits())
}

struct RoundVertex {
    original: Point,
    proposed: Vec2,
    neighbours: Option<(SmoothPointKey, SmoothPointKey)>,
}

/// Use a distance-weighted filter over the traced outline, then refit as a periodic cubic spline.
/// Working in contour distance avoids weighting dense pixels more than long edges. The bounded
/// walk protects interactive cost, even when a contour contains runs of zero-length edges.
fn rounded_vertices(sp: &SubPath) -> Vec<RoundVertex> {
    let n = sp.anchors.len();
    let Some(first) = sp.anchors.first() else { return Vec::new() };
    let bounds = sp.anchors.iter().fold(Rect::from_points(first.p, first.p), |r, a| r.union_pt(a.p));
    let minor = bounds.width().min(bounds.height());
    let radius = (minor * 0.24).min(35.0);
    let sample = |i: usize, back: bool, mut d: f64| {
        let mut j = i;
        for _ in 0..24.min(n.saturating_sub(1)) {
            if !sp.closed && ((back && j == 0) || (!back && j + 1 == n)) {
                break;
            }
            let k = if back { (j + n - 1) % n } else { (j + 1) % n };
            let (a, b) = (sp.anchors[j].p, sp.anchors[k].p);
            let len = a.distance(b);
            if len >= d && len > 1e-9 {
                return a.lerp(b, d / len);
            }
            d -= len;
            j = k;
        }
        sp.anchors[j].p
    };
    sp.anchors
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let endpoint = n < 3 || (!sp.closed && (i == 0 || i + 1 == n));
            let p = a.p;
            if endpoint {
                return RoundVertex { original: p, proposed: Vec2::ZERO, neighbours: None };
            }
            let left = smooth_key(sp.anchors[(i + n - 1) % n].p);
            let right = smooth_key(sp.anchors[(i + 1) % n].p);
            let neighbours = Some((left.min(right), left.max(right)));
            let mut move_by = Vec2::ZERO;
            if radius > 0.01 {
                for (at, w) in [(radius * 0.33, 0.38), (radius * 0.64, 0.34), (radius, 0.28)] {
                    move_by += ((sample(i, true, at) - p) + (sample(i, false, at) - p)) * (w * 0.5);
                }
                let max_move = (minor * 0.17).min(11.0);
                move_by *= (max_move / move_by.hypot().max(max_move)).min(1.0);
            }
            RoundVertex { original: p, proposed: move_by, neighbours }
        })
        .collect()
}

fn round_selection(s: &mut Session, ids: &[NodeId], plan: HashMap<NodeId, PathData>) -> Result<Value> {
    if !ids.is_empty() {
        let mut plan = plan;
        s.edit("Smooth", |doc, _| {
            doc.for_each_root_mut(ids, |node| {
                if let (Some(path), NodeKind::Path { path: current, .. }) = (plan.remove(&node.id), &mut node.kind) {
                    *current = path;
                }
            });
            Ok(())
        })?;
    }
    Ok(ids_json(ids))
}

/// At a colour seam, normalise the neighbours as an unordered pair. Matching contours get the
/// same solved position and mirrored tangents. A branch with different neighbours is held at its
/// original vertex and uses edge-aligned controls, so matching edges do not develop gaps.
fn round_plan(paths: &[(NodeId, &PathData)], amount: f64) -> (Vec<NodeId>, HashMap<NodeId, PathData>) {
    type Consensus = (Option<(SmoothPointKey, SmoothPointKey)>, bool, Vec2, u32);
    let mut vertices = HashMap::<SmoothPointKey, Consensus>::new();
    let samples: Vec<Vec<Vec<RoundVertex>>> = paths.iter().map(|(_, p)| p.subpaths.iter().map(rounded_vertices).collect()).collect();
    for v in samples.iter().flatten().flatten() {
        let record = vertices.entry(smooth_key(v.original)).or_insert((v.neighbours, false, Vec2::ZERO, 0));
        record.1 |= record.0 != v.neighbours || v.neighbours.is_none();
        record.2 += v.proposed;
        record.3 += 1;
    }
    let strength = amount.powf(1.4);
    let coord = |p: Point| {
        let e = &vertices.get(&smooth_key(p));
        e.filter(|e| !e.1).map_or(p, |e| p + e.2 * (1.0 / f64::from(e.3)))
    };
    let is_junction = |p: Point| vertices.get(&smooth_key(p)).is_some_and(|r| r.1);
    let unit = |d: Vec2| (d.hypot() > 1e-9).then(|| d / d.hypot());
    let mut ids = Vec::new();
    let mut plan = HashMap::new();
    for &(id, p) in paths {
        let mut next = p.clone();
        for (before, after) in p.subpaths.iter().zip(&mut next.subpaths) {
            let n = before.anchors.len();
            if n < 3 {
                continue;
            }
            let pts: Vec<_> = before.anchors.iter().map(|a| coord(a.p)).collect();
            for (i, old) in before.anchors.iter().enumerate() {
                let q = pts[i];
                let (left, right) = (pts[(i + n - 1) % n], pts[(i + 1) % n]);
                let (v, w) = (q - left, right - q);
                let tangent = match (unit(v), unit(w)) {
                    (Some(v), Some(w)) => unit(v + w), // geometric bisector, independent of pixel spacing
                    (v, w) => v.or(w),
                };
                let t = if is_junction(old.p) { None } else { tangent };
                let mut hin = q - t.unwrap_or_else(|| unit(v).unwrap_or(Vec2::ZERO)) * (v.hypot() / 3.0);
                let mut hout = q + t.unwrap_or_else(|| unit(w).unwrap_or(Vec2::ZERO)) * (w.hypot() / 3.0);
                if !before.closed {
                    if i == 0 {
                        hin = old.h_in;
                    }
                    if i + 1 == n {
                        hout = old.h_out;
                    }
                }
                after.anchors[i] = Anchor::with_handles(old.p.lerp(q, strength), old.h_in.lerp(hin, strength), old.h_out.lerp(hout, strength));
            }
        }
        if next != *p {
            ids.push(id);
            plan.insert(id, next);
        }
    }
    (ids, plan)
}

// A separate operation from brush refitting: keep the topology and constrain the maximum motion
// of each cubic control point. Previewing at 0 restores the interaction snapshot exactly.
fn smooth_selection(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "path.smoothSelection";
    const MAX_ANCHORS: usize = 65_536;
    let amount = f64_or(p, "amount", 0.0);
    if !(0.0..=1.0).contains(&amount) {
        return Err(bad(C, "amount must be within 0..1"));
    }
    let st = s.doc()?;
    if amount == 0.0 || st.selection.is_empty() {
        return Ok(ids_json(&[]));
    }
    let selected: HashSet<_> = st.selection.objects.iter().copied().collect();
    let mut paths = Vec::new();
    let mut count = 0usize;
    fn gather<'a>(node: &'a Node, selected: &HashSet<NodeId>, inherited: bool, paths: &mut Vec<(NodeId, &'a PathData)>, count: &mut usize) {
        if !node.visible || node.locked || node.is_template() || *count > MAX_ANCHORS {
            return;
        }
        let active = inherited || selected.contains(&node.id);
        if active && let NodeKind::Path { path, guide: false, clipping: false, live: None, .. } = &node.kind {
            *count = count.saturating_add(path.anchor_count());
            paths.push((node.id, path));
        }
        for child in node.children().into_iter().flatten() {
            gather(child, selected, active, paths, count);
        }
    }
    for layer in &st.doc.layers {
        gather(layer, &selected, false, &mut paths, &mut count);
    }
    if count > MAX_ANCHORS {
        return Err(EngineError::Other("Too many anchors for live smoothing. Select fewer paths.".into()));
    }

    if bool_or(p, "round", false) {
        let (ids, plan) = round_plan(&paths, amount);
        return round_selection(s, &ids, plan);
    }

    // Independently filled contours that share a vertex cannot move independently. Move only a
    // confirmed pair in the same direction, with the exact same translation for every copy.
    fn key(p: Point) -> (u64, u64) {
        ((p.x + 0.0).to_bits(), (p.y + 0.0).to_bits())
    }
    let mut vertices = HashMap::new();
    let mut shared = HashSet::new();
    let mut incidence = HashMap::<_, usize>::new();
    for (id, pd) in &paths {
        for (i, sp) in pd.subpaths.iter().enumerate() {
            for a in &sp.anchors {
                let k = key(a.p);
                *incidence.entry(k).or_default() += 1;
                if *vertices.entry(k).or_insert((*id, i)) != (*id, i) {
                    shared.insert(k);
                }
            }
        }
    }
    let mut proposals = HashMap::<_, (Vec2, f64, u32)>::new();
    let mut plan = HashMap::new();
    let mut ids = Vec::new();
    for &(id, pd) in &paths {
        let mut next = pd.clone();
        for (old, new) in pd.subpaths.iter().zip(&mut next.subpaths) {
            let n = old.anchors.len();
            if n < 3 {
                continue;
            }
            // Traced artwork often contains pairs of opposite near-right turns joined by
            // a single short edge. Relax those quantisation steps, not isolated corners.
            let bounds = old.anchors.iter().fold(Rect::from_points(old.anchors[0].p, old.anchors[0].p), |r, a| r.union_pt(a.p));
            let step_limit = (bounds.width().min(bounds.height()) * 0.1).min(9.0);
            let turn_at = |i: usize| {
                if !old.closed && (i == 0 || i + 1 == n) {
                    return 0.0;
                }
                let a = old.anchors[i].p - old.anchors[(i + n - 1) % n].p;
                let b = old.anchors[(i + 1) % n].p - old.anchors[i].p;
                a.cross(b).atan2(a.dot(b)).to_degrees()
            };
            for (i, a) in old.anchors.iter().enumerate() {
                if !old.closed && (i == 0 || i + 1 == n) {
                    continue;
                }
                let k = key(a.p);
                let coincident = shared.contains(&k);
                let prev = old.anchors[(i + n - 1) % n].p;
                let following = old.anchors[(i + 1) % n].p;
                let (u, v) = (a.p - prev, following - a.p);
                let (lu, lv) = (u.hypot(), v.hypot());
                let chord = following - prev;
                let length = chord.hypot();
                if !length.is_finite() || length <= 0.01 || lu.min(lv) <= 0.05 {
                    continue;
                }
                let angle = turn_at(i);
                let turn = angle.abs();
                let opposite = |neighbor: usize| {
                    let other = turn_at(neighbor);
                    (50.0..=108.0).contains(&other.abs()) && other.signum() != angle.signum()
                };
                let stair = (50.0..=108.0).contains(&turn)
                    && (lu.max(lv) <= step_limit * 3.0)
                    && ((lu <= step_limit && opposite((i + n - 1) % n)) || (lv <= step_limit && opposite((i + 1) % n)));
                let weight = amount * if stair { 1.0 } else { ((70.0 - turn) / 45.0).clamp(0.0, 1.0) };
                if weight <= 0.0 {
                    continue;
                }
                // Fit a tangent across several pixels of a traced staircase, not just its
                // immediate neighbours. This attenuates the alternating sawtooth instead of
                // following it. Long-scale corners and individually drawn curves stay on the
                // conservative path.
                let step_sample = |back: bool, distance: f64| {
                    let mut left = distance;
                    let mut j = i;
                    for _ in 0..8 {
                        if !old.closed && ((back && j == 0) || (!back && j + 1 == n)) {
                            break;
                        }
                        let k = if back { (j + n - 1) % n } else { (j + 1) % n };
                        let (p, q) = (old.anchors[j].p, old.anchors[k].p);
                        let len = p.distance(q);
                        if len >= left {
                            return p.lerp(q, left / len.max(1e-9));
                        }
                        left -= len;
                        j = k;
                    }
                    old.anchors[j].p
                };
                let mut tangent = chord / length;
                let mut target = a.p + (prev + tangent * u.dot(tangent).clamp(0.0, length) - a.p) * 0.7;
                let mut limit = (lu.min(lv) * 0.22).min(1.75);
                let mut de_stair = false;
                if stair && !a.has_in() && !a.has_out() {
                    let radius = (step_limit * 3.0).clamp(9.0, 25.0);
                    let (l, r) = (step_sample(true, radius), step_sample(false, radius));
                    let (to, from) = (a.p - l, r - a.p);
                    let wide = r - l;
                    let len = wide.hypot();
                    // Sharp features must stay sharp at the scale of the whole feature.
                    if len > 0.01 && to.cross(from).atan2(to.dot(from)).abs().to_degrees() < 58.0 {
                        tangent = wide / len;
                        target = l + tangent * to.dot(tangent).clamp(0.0, len);
                        limit = (lu.min(lv) * 0.72).min(5.5);
                        de_stair = true;
                    }
                }
                let bounded = |delta: Vec2, cap: f64| delta * (cap / delta.hypot().max(cap)).min(1.0);
                let motion = bounded(target - a.p, limit) * weight;
                if coincident {
                    // At a simple two-colour seam both contours must agree on the direction.
                    // Defer the translation so the exact same movement reaches both copies.
                    if de_stair && incidence.get(&k) == Some(&2) {
                        let entry = proposals.entry(k).or_insert((Vec2::ZERO, 0.0, 0));
                        entry.0 += motion;
                        entry.1 += motion.hypot();
                        entry.2 += 1;
                    }
                    continue;
                }
                let position = a.p + motion;
                let h_in = target - tangent * (lu / 3.0);
                let h_out = target + tangent * (lv / 3.0);
                // Create short Bézier tangents, but don't drag existing handles far enough to
                // erase a detail. The bound applies to each point of the rendered cubic too.
                new.anchors[i] = Anchor::with_handles(
                    position,
                    a.h_in + bounded(h_in - a.h_in, limit) * weight,
                    a.h_out + bounded(h_out - a.h_out, limit) * weight,
                );
            }
        }
        if next != *pd {
            ids.push(id);
            plan.insert(id, next);
        }
    }
    if !proposals.is_empty() {
        let mut motions = HashMap::new();
        for (k, (sum, lengths, count)) in proposals {
            if count == 2 && sum.hypot() >= 0.8 * lengths && sum.hypot() > 0.02 {
                motions.insert(k, sum * 0.5);
            }
        }
        for &(id, pd) in &paths {
            if !pd.subpaths.iter().flat_map(|sub| &sub.anchors).any(|a| motions.contains_key(&key(a.p))) {
                continue;
            }
            let next = plan.entry(id).or_insert_with(|| {
                ids.push(id);
                pd.clone()
            });
            for a in next.subpaths.iter_mut().flat_map(|sub| &mut sub.anchors) {
                if let Some(motion) = motions.get(&key(a.p)) {
                    a.translate(*motion);
                }
            }
        }
    }
    if !ids.is_empty() {
        s.edit("Smooth", |doc, _| {
            doc.for_each_root_mut(&ids, |node| {
                if let (Some(next), NodeKind::Path { path, .. }) = (plan.remove(&node.id), &mut node.kind) {
                    *path = next;
                }
            });
            Ok(())
        })?;
    }
    Ok(ids_json(&ids))
}

// ---------- Join tool ----------

fn join_scrub(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "path.joinScrub";
    let pts = points_param(p, "points", C)?;
    let tol = f64_or(p, "tolerance", 12.0).max(0.0);
    let st = s.doc()?;
    // Open endpoints near the scrub, ordered along it: (order, id, subpath, at_start).
    let poly = {
        let mut bp = BezPath::new();
        bp.move_to(pts[0]);
        for q in &pts[1..] {
            bp.line_to(*q);
        }
        bp
    };
    let order = |q: Point| -> f64 {
        poly.segments()
            .enumerate()
            .map(|(i, sg)| (i as f64 + sg.nearest(q, 1e-6).t, sg.nearest(q, 1e-6).distance_sq))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(0.0, |x| x.0)
    };
    let mut ends: Vec<(f64, NodeId, usize, bool, Point)> = vec![];
    for id in target_paths(&st.doc, &st.selection, poly_bounds(&pts, tol)) {
        let (pd, _) = path_of(&st.doc, id)?;
        for (si, sp) in pd.subpaths.iter().enumerate() {
            if sp.closed || sp.anchors.len() < 2 {
                continue;
            }
            for (start, a) in [(true, sp.anchors[0].p), (false, sp.anchors[sp.anchors.len() - 1].p)] {
                if dist_to_polyline(&pts, a) <= tol {
                    ends.push((order(a), id, si, start, a));
                }
            }
        }
    }
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    if ends.len() < 2 {
        return Ok(json!({ "id": null }));
    }
    let (_, ida, sa, starta, pa) = ends[0];
    let (_, idb, sb, startb, pb) = ends[1];
    let mid = pa.midpoint(pb);
    let merge = pa.distance(pb) <= tol;
    s.edit("Join", |d, sel| {
        if ida == idb && sa == sb {
            let path = path_mut(d, ida)?;
            let sp = &mut path.subpaths[sa];
            if merge
                && sp.anchors.len() > 2
                && let Some(l) = sp.anchors.pop()
            {
                let d0 = mid - sp.anchors[0].p;
                sp.anchors[0].translate(d0);
                sp.anchors[0].h_in = l.h_in + (mid - l.p);
            }
            sp.closed = true;
            sel.set([ida]);
            return Ok(());
        }
        let (pdb, _) = path_of(d, idb)?;
        let mut x = path_of(d, ida)?.0.subpaths[sa].clone();
        let mut y = pdb.subpaths[sb].clone();
        if starta {
            x.reverse();
        }
        if !startb {
            y.reverse();
        }
        if merge
            && !y.anchors.is_empty()
            && let Some(last) = x.anchors.last_mut()
        {
            let yf = y.anchors.remove(0);
            let lp = last.p;
            last.translate(mid - lp);
            last.h_out = yf.h_out + (mid - yf.p);
            *last = Anchor::with_handles(last.p, last.h_in, last.h_out);
        }
        x.anchors.extend(y.anchors);
        if ida == idb {
            let path = path_mut(d, ida)?;
            path.subpaths[sa] = x;
            path.subpaths.remove(sb);
        } else {
            path_mut(d, ida)?.subpaths[sa] = x;
            let pbm = path_mut(d, idb)?;
            pbm.subpaths.remove(sb);
            if pbm.is_empty() {
                d.remove(idb)?;
            }
        }
        sel.set([ida]);
        Ok(())
    })?;
    Ok(json!({ "id": ida.0 }))
}

// ---------- Blob Brush ----------

fn blob(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "path.blob";
    let pts = points_param(p, "points", C)?;
    let size = f64_or(p, "size", 10.0);
    if !(size.is_finite() && size > 0.0) {
        return Err(bad(C, "size must be positive"));
    }
    let region = brush_region(&pts, size);
    if region.is_empty() {
        return Err(EngineError::Other("empty brush stroke".into()));
    }
    let paint = if !s.paint.stroke.is_none() {
        s.paint.stroke.clone()
    } else if !s.paint.fill.is_none() {
        s.paint.fill.clone()
    } else {
        Paint::solid(Color::BLACK)
    };
    let st = s.doc()?;
    let mut merge_ids = vec![];
    if bool_or(p, "merge", true) {
        let all = Selection::default();
        for id in target_paths(&st.doc, &all, poly_bounds(&pts, size)) {
            let Some(n) = st.doc.node(id) else { continue };
            if n.appearance.fill_paint() != paint || !n.appearance.stroke_paint().is_none() {
                continue;
            }
            let (pd, rule) = path_of(&st.doc, id)?;
            if pd.is_closed() && po::area(&po::boolean(&pd, rule, &region, FillRule::NonZero, BoolOp::Intersect), FillRule::NonZero) > 1e-6 {
                merge_ids.push((id, pd, rule));
            }
        }
    }
    let ap = Appearance::basic(paint, Paint::None, 1.0);
    if merge_ids.is_empty() {
        return add_node(s, "Blob Brush", path_kind(region), ap, None);
    }
    let mut inputs: Vec<(&PathData, FillRule)> = vec![(&region, FillRule::NonZero)];
    inputs.extend(merge_ids.iter().map(|(_, pd, r)| (pd, *r)));
    let merged = po::unite_all(&inputs);
    let Some(((keep, _, _), rest)) = merge_ids.split_last() else { return add_node(s, "Blob Brush", path_kind(region), ap, None) };
    let keep = *keep;
    let others: Vec<NodeId> = rest.iter().map(|m| m.0).collect();
    s.edit("Blob Brush", |d, sel| {
        *path_mut(d, keep)? = merged;
        for id in others {
            d.remove(id)?;
        }
        sel.set([keep]);
        Ok(())
    })?;
    Ok(json!({ "id": keep.0 }))
}
