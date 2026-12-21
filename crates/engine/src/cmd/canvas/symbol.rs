//! Civil-engineering symbols in a canvas (Canvas › Civil Engineering, `docs/canvas-symbols.md`):
//! supports, members, loads and hatching. Each is a freeform ([`ShapeExtra::symbol`]) whose
//! geometry is the symbol drawn for its frame, made again whenever the canvas's members change
//! ([`refresh`]), so its small parts (hatching, wheels, arrowheads) keep their size when it is
//! made larger. Outlines are open paths that come back to their start (not filled); arrowheads
//! and dots are closed paths, filled with the symbol's colour. Every symbol has an anchor: the
//! point that goes where it is placed and onto the snap points (a support's joint, a load's point
//! of action). In a file it is an ordinary freeform named "Symbol <code>".

use std::f32::consts::TAU;
use std::sync::Arc;

use serde_json::{Value, json};
use wordcraft_doc::connector::{LabelPos, ShapeExtra, SymbolKind};
use wordcraft_doc::freeform::{FreePath, Freeform};
use wordcraft_doc::para::{Float, GroupChild, InlineObject, MAX_GROUP_CHILDREN, ShapeKind};
use wordcraft_doc::props::Rgb;

use super::paper::{mm, snap};
use super::{CanvasMember, MAX_SIDE, edit_canvas, selected_paper};
use crate::{CmdError, CmdResult, Session, p};

const INK: Rgb = Rgb(0x20, 0x20, 0x20);

/// A symbol's size when it is placed with a click, mm.
pub fn default_size(kind: SymbolKind) -> (f32, f32) {
    use SymbolKind::*;
    match kind {
        SupportPin | SupportRoller => (10.0, 10.0),
        SupportFixed => (3.0, 14.0),
        SupportHinge => (3.0, 3.0),
        SupportSpring => (8.0, 14.0),
        MemberBeam => (40.0, 2.0),
        MemberColumn => (2.0, 30.0),
        MemberTruss => (40.0, 12.0),
        LoadPoint => (4.0, 12.0),
        LoadUniform => (40.0, 8.0),
        LoadTriangular | LoadTrapezoidal => (40.0, 12.0),
        LoadMoment => (14.0, 14.0),
        HatchGround => (40.0, 3.0),
        HatchSoil => (40.0, 16.0),
    }
}

/// Its outline's width, points.
fn stroke_width(kind: SymbolKind) -> f32 {
    match kind {
        SymbolKind::MemberBeam | SymbolKind::MemberColumn => 2.5,
        SymbolKind::MemberTruss => 1.2,
        _ => 0.75,
    }
}

/// The point of a `w` × `h` frame that is placed and snapped: a support's joint, a member's
/// end, a load's point of action, a hatch's top-left corner.
pub fn anchor(kind: SymbolKind, w: f32, h: f32) -> (f32, f32) {
    use SymbolKind::*;
    match kind {
        SupportPin => (w / 2.0, mm(0.8)),
        SupportRoller | SupportSpring => (w / 2.0, 0.0),
        SupportFixed => (w, h / 2.0),
        SupportHinge | LoadMoment => (w / 2.0, h / 2.0),
        MemberBeam => (0.0, h / 2.0),
        MemberColumn | LoadPoint => (w / 2.0, h),
        MemberTruss | LoadUniform | LoadTriangular | LoadTrapezoidal => (0.0, h),
        HatchGround | HatchSoil => (0.0, 0.0),
    }
}

/// The label a symbol gets when it is placed, and where.
fn default_label(kind: SymbolKind) -> Option<(&'static str, LabelPos)> {
    match kind {
        SymbolKind::LoadPoint => Some(("P", LabelPos::Right)),
        SymbolKind::LoadUniform | SymbolKind::LoadTriangular | SymbolKind::LoadTrapezoidal => Some(("q", LabelPos::Top)),
        SymbolKind::LoadMoment => Some(("M", LabelPos::Top)),
        _ => None,
    }
}

/// Paths of a symbol, built up.
struct Pen(Vec<FreePath>);

impl Pen {
    fn line(&mut self, pts: &[[f32; 2]]) {
        self.0.push(FreePath { pts: pts.to_vec(), closed: false });
    }
    /// An outline, not filled: back to its start.
    fn outline(&mut self, pts: &[[f32; 2]]) {
        let mut pts = pts.to_vec();
        if let Some(first) = pts.first().copied() {
            pts.push(first);
        }
        self.0.push(FreePath { pts, closed: false });
    }
    fn filled(&mut self, pts: &[[f32; 2]]) {
        self.0.push(FreePath { pts: pts.to_vec(), closed: true });
    }
    fn ring(x: f32, y: f32, r: f32) -> Vec<[f32; 2]> {
        (0..16).map(|k| k as f32 * TAU / 16.0).map(|a| [x + r * a.cos(), y + r * a.sin()]).collect()
    }
    fn circle(&mut self, x: f32, y: f32, r: f32) {
        self.outline(&Self::ring(x, y, r));
    }
    fn dot(&mut self, x: f32, y: f32, r: f32) {
        self.filled(&Self::ring(x, y, r));
    }
    /// A line across `x0`..`x1` at `y`, hatched at 45° below it to `depth`.
    fn ground(&mut self, x0: f32, x1: f32, y: f32, depth: f32, step: f32) {
        self.line(&[[x0, y], [x1, y]]);
        let mut x = x0 + depth;
        while x <= x1 + 0.01 {
            self.line(&[[x, y], [x - depth, y + depth]]);
            x += step;
        }
    }
    /// An arrow from (`x0`, `y0`) with its filled head at (`x1`, `y1`).
    fn arrow(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.01 {
            return;
        }
        let (ux, uy) = (dx / len, dy / len);
        let (l, hw) = (mm(2.2).min(len), mm(0.7));
        self.line(&[[x0, y0], [x1 - ux * l * 0.5, y1 - uy * l * 0.5]]);
        self.filled(&[[x1, y1], [x1 - ux * l - uy * hw, y1 - uy * l + ux * hw], [x1 - ux * l + uy * hw, y1 - uy * l - ux * hw]]);
    }
}

/// The geometry of symbol `kind` in a `w` × `h` frame.
pub fn geometry(kind: SymbolKind, w: f32, h: f32) -> Freeform {
    use SymbolKind::*;
    let mut p = Pen(Vec::new());
    let (w, h) = (w.max(1.0), h.max(1.0));
    let cx = w / 2.0;
    match kind {
        SupportPin => {
            let r = mm(0.8);
            let base = (h - mm(2.2)).max(r * 2.0);
            let half = (w / 2.0).min(mm(4.0));
            p.outline(&[[cx, r], [cx - half, base], [cx + half, base]]);
            p.circle(cx, r, r);
            p.ground(0.0, w, base, mm(2.0).min(h - base), mm(2.0));
        }
        SupportRoller => {
            let wheel = mm(1.2);
            let tri = (h - mm(2.2) - 2.0 * wheel).max(mm(1.0));
            let half = (w / 2.0).min(mm(4.0));
            p.outline(&[[cx, 0.0], [cx - half, tri], [cx + half, tri]]);
            let gap = half * 0.55;
            p.circle(cx - gap, tri + wheel, wheel);
            p.circle(cx + gap, tri + wheel, wheel);
            p.ground(0.0, w, tri + 2.0 * wheel, mm(2.0).min(h - tri - 2.0 * wheel), mm(2.0));
        }
        SupportFixed => {
            p.line(&[[w, 0.0], [w, h]]);
            let mut y = 0.0;
            let d = w.min(mm(2.0));
            while y + d <= h + 0.01 {
                p.line(&[[w, y], [w - d, y + d]]);
                y += mm(2.0);
            }
        }
        SupportHinge => p.circle(cx, h / 2.0, (w.min(h) / 2.0).max(1.0)),
        SupportSpring => {
            let (top, bottom) = (mm(2.0), (h - mm(4.0)).max(mm(3.0)));
            let half = (w / 2.0 - mm(1.0)).clamp(mm(0.5), mm(1.8));
            let mut pts = vec![[cx, 0.0], [cx, top]];
            let turns = 6;
            for k in 0..turns {
                let y = top + (bottom - top) * (k as f32 + 0.5) / turns as f32;
                pts.push([if k % 2 == 0 { cx - half } else { cx + half }, y]);
            }
            pts.push([cx, bottom]);
            pts.push([cx, h - mm(2.2)]);
            p.line(&pts);
            p.ground(0.0, w, h - mm(2.2), mm(2.0), mm(2.0));
        }
        MemberBeam => p.line(&[[0.0, h / 2.0], [w, h / 2.0]]),
        MemberColumn => p.line(&[[cx, 0.0], [cx, h]]),
        MemberTruss => {
            // Pratt: verticals at the inner joints, diagonals sloping down to the middle.
            let n = ((w / mm(10.0)).round() as usize).clamp(2, 40);
            let x = |i: usize| w * i as f32 / n as f32;
            p.line(&[[0.0, h], [w, h]]);
            p.line(&[[x(1), 0.0], [x(n - 1), 0.0]]);
            p.line(&[[0.0, h], [x(1), 0.0]]);
            p.line(&[[w, h], [x(n - 1), 0.0]]);
            for i in 1..n {
                p.line(&[[x(i), 0.0], [x(i), h]]);
                let to = if 2 * i < n {
                    i + 1
                } else if 2 * i > n {
                    i - 1
                } else {
                    i
                };
                if to != i && (1..n).contains(&i) && to > 0 && to < n {
                    p.line(&[[x(i), 0.0], [x(to), h]]);
                }
            }
            let r = mm(0.7);
            for i in 0..=n {
                p.dot(x(i), h, r);
                if (1..n).contains(&i) {
                    p.dot(x(i), 0.0, r);
                }
            }
        }
        LoadPoint => p.arrow(cx, 0.0, cx, h),
        LoadUniform | LoadTriangular | LoadTrapezoidal => {
            // The top of the load at `x`: level, rising from nothing, or from 40 %.
            let top = |x: f32| match kind {
                LoadUniform => 0.0,
                LoadTriangular => h * (1.0 - x / w),
                _ => h * 0.6 * (1.0 - x / w),
            };
            p.line(&[[0.0, top(0.0)], [w, top(w)]]);
            let n = ((w / mm(5.0)).round() as usize).clamp(2, 200);
            for i in 0..=n {
                let x = w * i as f32 / n as f32;
                if h - top(x) > mm(1.0) {
                    p.arrow(x, top(x), x, h);
                }
            }
        }
        LoadMoment => {
            let (cy, r) = (h / 2.0, (w.min(h) / 2.0 - mm(1.0)).max(mm(1.0)));
            // Three quarters of a turn, clockwise on the page, its head at the end.
            let (a0, a1) = (0.75 * std::f32::consts::PI, 2.25 * std::f32::consts::PI);
            let steps = 24;
            let pts: Vec<[f32; 2]> =
                (0..=steps).map(|k| a0 + (a1 - a0) * k as f32 / steps as f32).map(|a| [cx + r * a.cos(), cy + r * a.sin()]).collect();
            p.line(&pts);
            let (ex, ey) = (cx + r * a1.cos(), cy + r * a1.sin());
            // Along the turn at its end.
            let (tx, ty) = (-a1.sin(), a1.cos());
            p.arrow(ex - tx * mm(2.2), ey - ty * mm(2.2), ex + tx * mm(0.4), ey + ty * mm(0.4));
            p.dot(cx, cy, mm(0.5));
        }
        HatchGround => p.ground(0.0, w, 0.0, h.min(mm(2.5)), mm(2.5)),
        HatchSoil => {
            p.line(&[[0.0, 0.0], [w, 0.0]]);
            let (s, l) = (mm(1.2), mm(1.5));
            let mut row = 0;
            let mut y = mm(3.0);
            while y + l <= h + 0.01 {
                let mut x = if row % 2 == 0 { mm(1.0) } else { mm(5.0) };
                while x + 2.0 * s + l <= w + 0.01 {
                    for k in 0..3 {
                        let x0 = x + k as f32 * s;
                        p.line(&[[x0, y + l], [x0 + l, y]]);
                    }
                    x += mm(8.0);
                }
                y += mm(5.0);
                row += 1;
            }
        }
    }
    Freeform { w, h, paths: p.0, ..Default::default() }.sanitized()
}

/// Draw every symbol again for its frame.
pub(super) fn refresh(children: &mut [GroupChild]) {
    for c in children {
        if let InlineObject::Shape { w, h, freeform, extra: ShapeExtra { symbol: Some(kind), .. }, .. } = &mut c.obj {
            let g = geometry(*kind, *w, *h);
            if freeform.as_deref() != Some(&g) {
                *freeform = Some(Arc::new(g));
            }
        }
    }
}

/// The symbol member `o` is, if one.
pub(super) fn symbol_of(o: &InlineObject) -> Option<SymbolKind> {
    match o {
        InlineObject::Shape { extra: ShapeExtra { symbol: Some(kind), .. }, .. } => Some(*kind),
        _ => None,
    }
}

/// A symbol moved to (`x`, `y`) in its canvas: its anchor on the nearest snap point (mirrored
/// with the symbol; a turned symbol snaps its frame as any shape does). `None`: not a symbol.
pub(super) fn snapped_move(o: &InlineObject, g: &wordcraft_doc::para::CanvasGrid, x: f32, y: f32) -> Option<(f32, f32)> {
    let kind = symbol_of(o)?;
    let (w, h, f) = o.frame()?;
    if f.rot != 0.0 || !g.snap {
        return None;
    }
    let (mut ax, mut ay) = anchor(kind, w, h);
    if f.flip_h {
        ax = w - ax;
    }
    if f.flip_v {
        ay = h - ay;
    }
    Some((snap(g, x + ax) - ax, snap(g, y + ay) - ay))
}

/// `canvas.symbol`: symbol `kind` on the selected canvas: placed with its anchor at page point
/// (`x`, `y`) at its usual size, or drawn over (`x`, `y`, `width`, `height`); then picked, with its
/// usual label (`label` to give another, empty for none).
pub(super) fn symbol(s: &mut Session, v: &Value) -> CmdResult {
    let code = p::str(v, "kind").unwrap_or("");
    let kind = SymbolKind::parse(code).ok_or_else(|| {
        let all: Vec<&str> = SymbolKind::ALL.iter().map(|k| k.code()).collect();
        CmdError::Params(format!("`kind`: one of {}", all.join(", ")))
    })?;
    let (Some(px), Some(py)) = (p::f32(v, "x").filter(|x| x.is_finite()), p::f32(v, "y").filter(|y| y.is_finite())) else {
        return Err(CmdError::Params("a symbol goes at `x`, `y` on the canvas's page".into()));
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
    let (lx, ly) = (px - r.x, py - r.y);
    let drawn = p::f32(v, "width").zip(p::f32(v, "height")).filter(|(w, h)| w.is_finite() && h.is_finite() && *w >= mm(1.0) && *h >= mm(1.0));
    let [x, y, w, h] = match drawn {
        Some((dw, dh)) => {
            let (x0, y0) = (snap(&g, lx), snap(&g, ly));
            let (x1, y1) = (snap(&g, lx + dw), snap(&g, ly + dh));
            [x0, y0, (x1 - x0).max(mm(1.0)), (y1 - y0).max(mm(1.0))]
        }
        None => {
            let (dw, dh) = default_size(kind);
            let (w, h) = (mm(dw), mm(dh));
            let (ax, ay) = anchor(kind, w, h);
            [snap(&g, lx) - ax, snap(&g, ly) - ay, w, h]
        }
    };
    let obj = InlineObject::Shape {
        kind: ShapeKind::Freeform,
        w,
        h,
        fill: Some(wordcraft_doc::fill::Fill::solid(INK)),
        stroke: Some(INK),
        stroke_width: stroke_width(kind),
        float: Float::default(),
        story: None,
        freeform: Some(Arc::new(geometry(kind, w, h))),
        effects: Default::default(),
        extra: ShapeExtra { symbol: Some(kind), ..Default::default() },
    };
    let mut index = 0;
    edit_canvas(s, &pos, |_, _, children| {
        index = children.len();
        children.push(GroupChild { x: x.clamp(-MAX_SIDE, MAX_SIDE), y: y.clamp(-MAX_SIDE, MAX_SIDE), obj });
    })?;
    s.member = Some(CanvasMember { sel: s.sel.clone(), index, also: Vec::new() });
    let label = match (p::str(v, "label"), default_label(kind)) {
        (Some(text), Some((_, pos))) => Some((text.to_string(), pos)),
        (Some(text), None) => Some((text.to_string(), LabelPos::Center)),
        (None, Some((text, pos))) => Some((text.to_string(), pos)),
        (None, None) => None,
    };
    if let Some((text, pos)) = label.filter(|(t, _)| !t.trim().is_empty()) {
        super::label::label(s, &json!({"text": text, "position": pos.name()}))?;
    }
    Ok(json!({"index": index, "kind": kind.code()}))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MM: f32 = 72.0 / 25.4;

    fn canvas() -> (Session, wordcraft_geom::Rect) {
        let mut s = Session::new(wordcraft_doc::Document::new());
        s.run("insert.canvasBlock", &json!({"height": 80})).unwrap();
        let (pos, _, _) = selected_paper(&s).unwrap();
        let f = s.layout().object(&pos, 0).unwrap().rect;
        (s, f)
    }

    fn members(s: &Session) -> Vec<GroupChild> {
        let (_, c, _) = selected_paper(s).unwrap();
        let InlineObject::Group { children, .. } = c else { panic!() };
        children.clone()
    }

    /// The anchor of member `c` in the canvas, mm.
    fn anchored(c: &GroupChild) -> (f32, f32) {
        let kind = symbol_of(&c.obj).unwrap();
        let (w, h, _) = c.obj.frame().unwrap();
        let (ax, ay) = anchor(kind, w, h);
        (((c.x + ax) / MM * 100.0).round() / 100.0, ((c.y + ay) / MM * 100.0).round() / 100.0)
    }

    /// Every symbol, placed with a click: its anchor on the nearest snap point, at its usual
    /// size, with its usual label; drawn finite, within reach of its frame.
    #[test]
    fn every_symbol_is_placed_by_its_anchor() {
        let (mut s, f) = canvas();
        for (i, kind) in SymbolKind::ALL.into_iter().enumerate() {
            let (x, y) = (10.0 + (i % 5) as f32 * 30.0, 15.0 + (i / 5) as f32 * 25.0);
            s.run("canvas.symbol", &json!({"kind": kind.code(), "x": f.x + (x + 0.3) * MM, "y": f.y + (y - 0.4) * MM, "page": 0})).unwrap();
            let m = members(&s);
            let c = m.iter().rev().find(|c| symbol_of(&c.obj) == Some(kind)).unwrap();
            assert_eq!(anchored(c), (x, y), "{}", kind.code());
            let (w, h, _) = c.obj.frame().unwrap();
            let (dw, dh) = default_size(kind);
            assert!(((w / MM) - dw).abs() < 0.01 && ((h / MM) - dh).abs() < 0.01, "{}", kind.code());
            let InlineObject::Shape { freeform: Some(ff), .. } = &c.obj else { panic!() };
            assert!(!ff.paths.is_empty(), "{}", kind.code());
            for pt in ff.paths.iter().flat_map(|p| p.pts.iter()) {
                assert!(pt[0] > -MM * 3.0 && pt[0] < w + MM * 3.0 && pt[1] > -MM * 3.0 && pt[1] < h + MM * 3.0, "{}: {pt:?}", kind.code());
            }
            let want = default_label(kind).map(|(t, p)| (t.to_string(), p));
            assert_eq!(crate::cmd::canvas::picked_label(&s), want, "{}", kind.code());
        }
        assert!(s.run("canvas.symbol", &json!({"kind": "support.wheel", "x": f.x, "y": f.y, "page": 0})).is_err());
    }

    /// Made larger, its small parts keep their size: a longer truss gets more panels, a wider
    /// uniform load more arrows; the arrowheads stay as they were.
    #[test]
    fn a_symbol_keeps_its_parts_when_stretched() {
        let (mut s, f) = canvas();
        s.run("canvas.symbol", &json!({"kind": "member.truss", "x": f.x + 10.0 * MM, "y": f.y + 30.0 * MM, "page": 0})).unwrap();
        s.run("canvas.symbol", &json!({"kind": "load.uniform", "x": f.x + 10.0 * MM, "y": f.y + 60.0 * MM, "page": 0, "label": ""})).unwrap();
        let paths = |s: &Session, i: usize| {
            let InlineObject::Shape { freeform: Some(ff), .. } = &members(s)[i].obj else { panic!() };
            ff.paths.clone()
        };
        let joints = |s: &Session| paths(s, 0).iter().filter(|p| p.closed).count();
        assert_eq!(joints(&s), 5 + 3, "4 panels: 5 joints below, 3 above");
        let head = |s: &Session| {
            let p = paths(s, 1).into_iter().find(|p| p.closed).unwrap();
            (p.pts[1][0] - p.pts[2][0]).abs()
        };
        let (heads, before) = (paths(&s, 1).iter().filter(|p| p.closed).count(), head(&s));
        for (i, wider) in [(0, 80.0), (1, 80.0)] {
            s.run("select.member", &json!({"index": i})).unwrap();
            let (_, _, o) = crate::cmd::canvas::selected_member(&s).unwrap();
            let (_, h, _) = o.frame().unwrap();
            let c = &members(&s)[i];
            s.run("arrange.bounds", &json!({"page": 0, "x": f.x + c.x, "y": f.y + c.y, "width": wider * MM, "height": h})).unwrap();
        }
        assert_eq!(joints(&s), 9 + 7, "8 panels");
        assert_eq!(paths(&s, 1).iter().filter(|p| p.closed).count(), heads * 2 - 1, "twice the arrows");
        assert!((head(&s) - before).abs() < 0.01, "the arrowheads keep their size");
    }

    /// Moved, a symbol's anchor goes to the nearest snap point.
    #[test]
    fn a_symbol_moves_by_its_anchor() {
        let (mut s, f) = canvas();
        s.run("canvas.grid", &json!({"snapStep": 5})).unwrap();
        s.run("canvas.symbol", &json!({"kind": "support.pin", "x": f.x + 20.0 * MM, "y": f.y + 20.0 * MM, "page": 0})).unwrap();
        assert_eq!(anchored(&members(&s)[0]), (20.0, 20.0));
        s.run("select.member", &json!({"index": 0})).unwrap();
        let c = &members(&s)[0];
        s.run("arrange.bounds", &json!({"page": 0, "x": f.x + c.x + 12.0 * MM, "y": f.y + c.y + 6.0 * MM})).unwrap();
        assert_eq!(anchored(&members(&s)[0]), (30.0, 25.0));
    }

    /// Canvas › Rotate 90° and Flip turn and mirror the picked symbol (a fixed support on the
    /// other side, a load from below), not the canvas.
    #[test]
    fn a_picked_symbol_turns_and_flips() {
        let (mut s, f) = canvas();
        s.run("canvas.symbol", &json!({"kind": "support.fixed", "x": f.x + 20.0 * MM, "y": f.y + 20.0 * MM, "page": 0})).unwrap();
        s.run("arrange.rotate", &json!({"direction": "right"})).unwrap();
        s.run("arrange.rotate", &json!({"direction": "flipH"})).unwrap();
        let (_, canvas, _) = selected_paper(&s).unwrap();
        assert_eq!(canvas.frame().map(|f| (f.2.rot, f.2.flip_h)), Some((0.0, false)), "the canvas stays");
        let m = members(&s);
        let (_, _, f2) = m[0].obj.frame().unwrap();
        assert_eq!((f2.rot, f2.flip_h), (270.0, true));
    }

    /// Saved as DOCX: a freeform named "Symbol <code>", read back as the same symbol.
    #[test]
    fn a_symbol_round_trips_through_docx() {
        let (mut s, f) = canvas();
        s.run("canvas.symbol", &json!({"kind": "support.roller", "x": f.x + 20.0 * MM, "y": f.y + 20.0 * MM, "page": 0})).unwrap();
        let bytes = wordcraft_docx::write(&s.doc).unwrap();
        let doc = wordcraft_docx::read(&bytes).unwrap();
        let canvas = doc.para(wordcraft_doc::StoryRef::Body, &wordcraft_doc::Path::top(0)).and_then(|p| p.objects.first().cloned()).unwrap();
        let InlineObject::Group { children, .. } = canvas else { panic!() };
        assert_eq!(symbol_of(&children[0].obj), Some(SymbolKind::SupportRoller));
    }
}
