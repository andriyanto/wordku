//! Dimension lines in a canvas (Canvas › Dimension): a line between two points with a short
//! bar across each end and arrows, ticks or dots on its ends, and its measure typed as its label.
//! It is a freeform ([`ShapeExtra::dimension`] says it is one): its geometry is drawn again from
//! its frame whenever the canvas's members change ([`refresh`]), so the ends keep their size when
//! it is made longer. The line runs between two corners of its frame inset by [`MARGIN`] (room
//! for the ends): top-left to bottom-right, or the other way when the frame is flipped. In a file
//! it is an ordinary freeform named "Dimension <ends>"; Word draws it as it is.

use std::sync::Arc;

use serde_json::{Value, json};
use wordcraft_doc::connector::{DimEnd, ShapeExtra};
use wordcraft_doc::freeform::{FreePath, Freeform};
use wordcraft_doc::para::{Float, GroupChild, InlineObject, MAX_GROUP_CHILDREN, ShapeKind};
use wordcraft_doc::props::Rgb;

use super::paper::{mm, snap};
use super::{CanvasMember, MAX_SIDE, edit_canvas, selected_member, selected_paper};
use crate::{CmdError, CmdResult, Session, p};

/// Room around the line for its ends, points (2 mm).
pub(super) const MARGIN: f32 = 2.0 * 72.0 / 25.4;
/// A dimension line's colour and width.
const INK: Rgb = Rgb(0x20, 0x20, 0x20);
const WIDTH: f32 = 0.75;

/// The geometry of a dimension line in a `w` × `h` frame.
pub fn geometry(w: f32, h: f32, end: DimEnd) -> Freeform {
    let (x0, y0, x1, y1) = (MARGIN, MARGIN, (w - MARGIN).max(MARGIN), (h - MARGIN).max(MARGIN));
    let (dx, dy) = (x1 - x0, y1 - y0);
    let len = (dx * dx + dy * dy).sqrt();
    // Along the line, and across it.
    let (ux, uy) = if len > 0.01 { (dx / len, dy / len) } else { (1.0, 0.0) };
    let (nx, ny) = (-uy, ux);
    let at = |x: f32, y: f32, along: f32, across: f32| [x + ux * along + nx * across, y + uy * along + ny * across];
    let open = |pts: Vec<[f32; 2]>| FreePath { pts, closed: false };
    let closed = |pts: Vec<[f32; 2]>| FreePath { pts, closed: true };
    let mut paths = vec![open(vec![[x0, y0], [x1, y1]])];
    // A bar across each end.
    let bar = mm(1.5);
    for (x, y) in [(x0, y0), (x1, y1)] {
        paths.push(open(vec![at(x, y, 0.0, -bar), at(x, y, 0.0, bar)]));
    }
    // The ends: `dir` 1 points along the line (its far end), -1 back (its near end).
    for (x, y, dir) in [(x0, y0, -1.0f32), (x1, y1, 1.0)] {
        match end {
            DimEnd::Arrow => {
                let (l, hw) = (mm(2.5), mm(0.8));
                paths.push(closed(vec![[x, y], at(x, y, -dir * l, -hw), at(x, y, -dir * l, hw)]));
            }
            DimEnd::Tick => {
                // A short stroke at 45° through the end.
                let t = mm(1.2);
                paths.push(open(vec![at(x, y, -t, -t), at(x, y, t, t)]));
            }
            DimEnd::Dot => {
                let r = mm(0.7);
                let ring = (0..12).map(|k| {
                    let a = k as f32 * std::f32::consts::TAU / 12.0;
                    [x + r * a.cos(), y + r * a.sin()]
                });
                paths.push(closed(ring.collect()));
            }
        }
    }
    Freeform { w, h, paths, ..Default::default() }.sanitized()
}

/// Draw every dimension line again for its frame.
pub(super) fn refresh(children: &mut [GroupChild]) {
    for c in children {
        if let InlineObject::Shape { w, h, freeform, extra: ShapeExtra { dimension: Some(end), .. }, .. } = &mut c.obj {
            let g = geometry(*w, *h, *end);
            if freeform.as_deref() != Some(&g) {
                *freeform = Some(Arc::new(g));
            }
        }
    }
}

/// The ends of the dimension line picked in the canvas, if one is.
pub fn picked_dimension(s: &Session) -> Option<DimEnd> {
    match selected_member(s)?.2 {
        InlineObject::Shape { extra: ShapeExtra { dimension: Some(end), .. }, .. } => Some(*end),
        _ => None,
    }
}

/// Where a dimension line's measure sits: above it, or on the left of an upright one.
pub(super) fn label_side(obj: &InlineObject) -> wordcraft_doc::connector::LabelPos {
    match obj.frame() {
        Some((w, h, _)) if h > w => wordcraft_doc::connector::LabelPos::Left,
        _ => wordcraft_doc::connector::LabelPos::Top,
    }
}

/// Whether member `c` is a dimension line.
pub(super) fn is_dimension(c: &InlineObject) -> bool {
    matches!(c, InlineObject::Shape { extra: ShapeExtra { dimension: Some(_), .. }, .. })
}

/// A new dimension line from (`x0`, `y0`) to (`x1`, `y1`) in a canvas: its frame and flip.
fn frame_for((x0, y0): (f32, f32), (x1, y1): (f32, f32)) -> ([f32; 4], bool) {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let flip = dx != 0.0 && dy != 0.0 && (dx < 0.0) != (dy < 0.0);
    ([x0.min(x1) - MARGIN, y0.min(y1) - MARGIN, dx.abs() + 2.0 * MARGIN, dy.abs() + 2.0 * MARGIN], flip)
}

/// `canvas.dimension`: a dimension line drawn on the selected canvas from page point (`x`, `y`)
/// to (`x1`, `y1`), its ends on the snap points and straight across or down when nearly so, with
/// `text` as its label; or, with no points and a dimension line picked, its `ends` changed.
pub(super) fn dimension(s: &mut Session, v: &Value) -> CmdResult {
    let end = match p::str(v, "ends") {
        Some(name) => Some(DimEnd::parse(name).ok_or_else(|| CmdError::Params("`ends`: arrow, tick or dot".into()))?),
        None => None,
    };
    let pair = |a: &str, b: &str| p::f32(v, a).zip(p::f32(v, b)).filter(|(x, y)| x.is_finite() && y.is_finite());
    let (Some(from), Some(to)) = (pair("x", "y"), pair("x1", "y1")) else {
        // The picked dimension line's ends.
        let Some((pos, index, obj)) = selected_member(s) else {
            return Err(CmdError::Params("a dimension line goes from `x`, `y` to `x1`, `y1` on the canvas's page".into()));
        };
        if !is_dimension(obj) {
            return Err(CmdError::Disabled("pick a dimension line first".into()));
        }
        if let Some(e) = end {
            edit_canvas(s, &pos, |_, _, children| {
                if let Some(InlineObject::Shape { extra, .. }) = children.get_mut(index).map(|c| &mut c.obj) {
                    extra.dimension = Some(e);
                }
            })?;
        }
        return Ok(json!({"ends": end.map(DimEnd::name)}));
    };
    let (pos, canvas, g) = selected_paper(s).ok_or_else(|| CmdError::Disabled("select a canvas first (Insert › Canvas)".into()))?;
    if matches!(canvas, InlineObject::Group { children, .. } if children.len() >= MAX_GROUP_CHILDREN) {
        return Err(CmdError::Failed("the canvas is full".into()));
    }
    let page = p::u64(v, "page").map_or(s.page_hint, |n| usize::try_from(n).unwrap_or(usize::MAX));
    let r = s
        .layout()
        .object(&pos, page)
        .filter(|h| h.page == page)
        .map(|h| h.rect)
        .ok_or_else(|| CmdError::Failed("the canvas isn't on that page".into()))?;
    let local = |(x, y): (f32, f32)| ((x - r.x).clamp(0.0, r.w), (y - r.y).clamp(0.0, r.h));
    let (a, mut b) = (local(from), local(to));
    // Nearly straight across or down, as drawn: straight (before snapping, which could put two
    // close points on either side of a snap line).
    let near = mm(2.0);
    if (b.1 - a.1).abs() < near && (b.0 - a.0).abs() >= near {
        b.1 = a.1;
    } else if (b.0 - a.0).abs() < near && (b.1 - a.1).abs() >= near {
        b.0 = a.0;
    }
    let on = |(x, y): (f32, f32)| (snap(&g, x), snap(&g, y));
    let (a, b) = (on(a), on(b));
    if (b.0 - a.0).abs() < 0.5 && (b.1 - a.1).abs() < 0.5 {
        return Err(CmdError::Params("a dimension line needs two different points".into()));
    }
    let end = end.unwrap_or_default();
    let ([x, y, w, h], flip) = frame_for(a, b);
    let obj = InlineObject::Shape {
        kind: ShapeKind::Freeform,
        w,
        h,
        fill: Some(wordcraft_doc::fill::Fill::solid(INK)),
        stroke: Some(INK),
        stroke_width: WIDTH,
        float: Float { flip_v: flip, ..Default::default() },
        story: None,
        freeform: Some(Arc::new(geometry(w, h, end))),
        effects: Default::default(),
        extra: ShapeExtra { dimension: Some(end), ..Default::default() },
    };
    let mut index = 0;
    edit_canvas(s, &pos, |_, _, children| {
        index = children.len();
        children.push(GroupChild { x: x.clamp(-MAX_SIDE, MAX_SIDE), y: y.clamp(-MAX_SIDE, MAX_SIDE), obj });
    })?;
    // Picked, so its measure can be typed as its label: above it, or left of an upright one.
    s.member = Some(CanvasMember { sel: s.sel.clone(), index, also: Vec::new() });
    let text = p::str(v, "text").unwrap_or("").trim().to_string();
    if !text.is_empty() {
        super::label::label(s, &json!({"text": text}))?;
    }
    let length = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt() * 25.4 / 72.0;
    Ok(json!({"index": index, "ends": end.name(), "length_mm": (length * 100.0).round() / 100.0}))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MM: f32 = 72.0 / 25.4;

    fn canvas() -> (Session, wordcraft_geom::Rect) {
        let mut s = Session::new(wordcraft_doc::Document::new());
        s.run("insert.canvasBlock", &json!({})).unwrap();
        let (pos, _, _) = selected_paper(&s).unwrap();
        let f = s.layout().object(&pos, 0).unwrap().rect;
        (s, f)
    }

    fn members(s: &Session) -> Vec<GroupChild> {
        let (_, c, _) = selected_paper(s).unwrap();
        let InlineObject::Group { children, .. } = c else { panic!() };
        children.clone()
    }

    /// The line's two ends in the canvas, mm: from its frame and flip.
    fn ends(c: &GroupChild) -> [f32; 4] {
        let (w, h, f) = c.obj.frame().unwrap();
        let (l, t, r, b) = (c.x + MARGIN, c.y + MARGIN, c.x + w - MARGIN, c.y + h - MARGIN);
        let e = if f.flip_v { [l, b, r, t] } else { [l, t, r, b] };
        e.map(|v| (v / MM * 100.0).round() / 100.0)
    }

    /// Drawn nearly straight across: straight, its ends on the snap points, with its measure
    /// typed above it; down, the measure on its left; slanted, as drawn.
    #[test]
    fn a_dimension_line_is_drawn_between_two_points() {
        let (mut s, f) = canvas();
        let r = s
            .run("canvas.dimension", &json!({"x": f.x + 10.2 * MM, "y": f.y + 20.4 * MM, "x1": f.x + 59.7 * MM, "y1": f.y + 21.3 * MM, "page": 0, "ends": "tick", "text": "5000"}))
            .unwrap();
        assert_eq!((r["ends"].clone(), r["length_mm"].clone()), (json!("tick"), json!(50.0)));
        let m = members(&s);
        assert_eq!(ends(&m[0]), [10.0, 20.0, 60.0, 20.0]);
        let InlineObject::Shape { kind, freeform: Some(ff), extra, .. } = &m[0].obj else { panic!() };
        assert_eq!((*kind, extra.dimension), (ShapeKind::Freeform, Some(DimEnd::Tick)));
        // The line, two bars, two ticks.
        assert_eq!(ff.paths.len(), 5);
        assert_eq!(crate::cmd::canvas::picked_label(&s), Some(("5000".into(), wordcraft_doc::connector::LabelPos::Top)));
        // Down, with dots: its measure on the left.
        s.run("canvas.dimension", &json!({"x": f.x + 80.0 * MM, "y": f.y + 10.0 * MM, "x1": f.x + 81.0 * MM, "y1": f.y + 40.0 * MM, "page": 0, "ends": "dot", "text": "3000"}))
            .unwrap();
        let m = members(&s);
        assert_eq!(ends(&m[2]), [80.0, 10.0, 80.0, 40.0]);
        assert_eq!(crate::cmd::canvas::picked_label(&s).map(|l| l.1), Some(wordcraft_doc::connector::LabelPos::Left));
        // Slanted, up to the right: flipped.
        s.run("canvas.dimension", &json!({"x": f.x + 100.0 * MM, "y": f.y + 40.0 * MM, "x1": f.x + 130.0 * MM, "y1": f.y + 20.0 * MM, "page": 0}))
            .unwrap();
        let m = members(&s);
        assert_eq!(ends(&m[4]), [100.0, 40.0, 130.0, 20.0]);
        assert!(matches!(&m[4].obj, InlineObject::Shape { extra, .. } if extra.dimension == Some(DimEnd::Arrow)));
        assert!(s.run("canvas.dimension", &json!({"x": f.x + 5.0, "y": f.y + 5.0, "x1": f.x + 5.0, "y1": f.y + 5.0, "page": 0})).is_err());
        // Snapping every 5 mm, two points either side of a snap line, drawn nearly across: still straight.
        s.run("canvas.grid", &json!({"snapStep": 5})).unwrap();
        s.run(
            "canvas.dimension",
            &json!({"x": f.x + 10.0 * MM, "y": f.y + 47.3 * MM, "x1": f.x + 60.0 * MM, "y1": f.y + 47.7 * MM, "page": 0, "text": "x"}),
        )
        .unwrap();
        let m = members(&s);
        let last = m.iter().rposition(|c| is_dimension(&c.obj)).unwrap();
        assert_eq!(ends(&m[last]), [10.0, 45.0, 60.0, 45.0]);
        assert_eq!(crate::cmd::canvas::picked_label(&s).map(|l| l.1), Some(wordcraft_doc::connector::LabelPos::Top));
    }

    /// Made longer, its ends keep their size; its ends can be changed; its label follows it.
    #[test]
    fn a_dimension_line_keeps_its_ends_when_stretched() {
        let (mut s, f) = canvas();
        s.run(
            "canvas.dimension",
            &json!({"x": f.x + 10.0 * MM, "y": f.y + 20.0 * MM, "x1": f.x + 40.0 * MM, "y1": f.y + 20.0 * MM, "page": 0, "text": "L"}),
        )
        .unwrap();
        let arrow = |s: &Session| {
            let InlineObject::Shape { freeform: Some(ff), .. } = &members(s)[0].obj else { panic!() };
            let tip = ff.paths.iter().find(|p| p.closed).unwrap().pts.clone();
            (tip[0][0] - tip[1][0]).abs()
        };
        let before = arrow(&s);
        s.run("select.member", &json!({"index": 0})).unwrap();
        let (_, _, obj) = selected_member(&s).unwrap();
        let (w, h, _) = obj.frame().unwrap();
        s.run(
            "arrange.bounds",
            &json!({"page": 0, "x": f.x + 10.0 * MM - MARGIN, "y": f.y + 20.0 * MM - MARGIN, "width": w + 30.0 * MM, "height": h}),
        )
        .unwrap();
        let m = members(&s);
        assert_eq!(ends(&m[0]), [10.0, 20.0, 70.0, 20.0], "its far end on a snap point");
        assert!((arrow(&s) - before).abs() < 0.01, "the arrow keeps its size");
        // The label sits over the middle of the longer line.
        let (lw, _, _) = m[1].obj.frame().unwrap();
        assert!(((m[1].x + lw / 2.0) / MM - 40.0).abs() < 0.01);
        s.run("canvas.dimension", &json!({"ends": "dot"})).unwrap();
        let InlineObject::Shape { extra, freeform: Some(ff), .. } = &members(&s)[0].obj else { panic!() };
        assert_eq!(extra.dimension, Some(DimEnd::Dot));
        assert_eq!(ff.paths.iter().filter(|p| p.closed).count(), 2, "two dots");
        assert!(s.run("canvas.dimension", &json!({"ends": "star"})).is_err());
    }

    /// Saved as DOCX: a freeform named "Dimension <ends>", which reading makes a dimension line again.
    #[test]
    fn a_dimension_line_round_trips_through_docx() {
        let (mut s, f) = canvas();
        s.run(
            "canvas.dimension",
            &json!({"x": f.x + 10.0 * MM, "y": f.y + 20.0 * MM, "x1": f.x + 40.0 * MM, "y1": f.y + 20.0 * MM, "page": 0, "ends": "tick"}),
        )
        .unwrap();
        let bytes = wordcraft_docx::write(&s.doc).unwrap();
        let doc = wordcraft_docx::read(&bytes).unwrap();
        let canvas = doc.para(wordcraft_doc::StoryRef::Body, &wordcraft_doc::Path::top(0)).and_then(|p| p.objects.first().cloned()).unwrap();
        let InlineObject::Group { children, .. } = canvas else { panic!() };
        let InlineObject::Shape { kind, extra, freeform: Some(ff), .. } = &children[0].obj else { panic!("{:?}", children[0]) };
        assert_eq!((*kind, extra.dimension, ff.paths.len()), (ShapeKind::Freeform, Some(DimEnd::Tick), 5));
    }
}
