//! WordKu canvas (Insert › Canvas): a Drawing Canvas as wide as the text, on millimetre paper,
//! with a numbered caption below it ("Gambar 1"). The paper ([`CanvasGrid`]) is drawn on screen
//! only: printed, exported and in Word the canvas is an ordinary Drawing Canvas, and the caption
//! an ordinary caption (`SEQ`), so Table of Figures and cross-references find it.
//!
//! Shapes drawn on the paper go where they are drawn, on the grid when it snaps.

use serde_json::{Value, json};
use wordcraft_doc::para::{CanvasGrid, CanvasStyle, Float, GroupChild, InlineObject, MAX_GROUP_CHILDREN};
use wordcraft_doc::{Pos, StoryRef};

use super::{MAX_SIDE, MIN_SIDE, edit_canvas, selected_canvas};
use crate::cmd::{delete_selection, sel_result, split_para};
use crate::{CmdError, CmdResult, Selection, Session, p};

/// A new canvas's height, millimetres.
const DEFAULT_HEIGHT_MM: f32 = 60.0;

pub(crate) fn mm(v: f32) -> f32 {
    v * 72.0 / 25.4
}

/// The selected WordKu canvas (or the one whose member is picked): its position, the canvas and
/// its paper.
pub fn selected_paper(s: &Session) -> Option<(Pos, &InlineObject, CanvasGrid)> {
    let (pos, o) = selected_canvas(s)?;
    let g = *o.canvas_grid()?;
    Some((pos, o, g))
}

pub(super) fn no_paper(s: &Session) -> Option<&'static str> {
    if selected_paper(s).is_some() { None } else { Some("select a canvas first (Insert › Canvas)") }
}

/// Where a canvas can go: not in a text box, a header or a footer.
pub(super) fn insertable(s: &Session) -> Option<&'static str> {
    match s.sel.focus.story {
        StoryRef::Body if s.sel.focus.path.cell().is_some() => Some("a canvas goes in the text, not in a table"),
        StoryRef::Body => crate::cmd::insert::front_page_off(s),
        StoryRef::Part(_) => Some("a canvas goes in the body of the document"),
    }
}

/// The caption label: "Gambar" where the region is Indonesian, else "Figure".
fn default_label(s: &Session) -> &'static str {
    if s.region().language == "id" { "Gambar" } else { "Figure" }
}

/// `insert.canvasBlock`: a canvas as wide as the text at the caret, alone in its paragraph, with
/// its caption below it; the canvas is selected, ready for shapes.
pub(super) fn insert(s: &mut Session, v: &Value) -> CmdResult {
    if let Some(why) = insertable(s) {
        return Err(CmdError::Disabled(why.into()));
    }
    let height = p::f32(v, "height").map_or(mm(DEFAULT_HEIGHT_MM), mm).clamp(MIN_SIDE, MAX_SIDE);
    let label = p::str(v, "label").map(str::to_string).unwrap_or_else(|| default_label(s).to_string());
    s.math = None;
    let props = s.typing_props();
    let mut at = delete_selection(s)?;
    // Alone in its paragraph, as a formula is: text before the caret stays above, text after it
    // goes below.
    if at.off > 0 {
        at = split_para(s, &at)?;
    }
    if s.doc.para_at(&at).is_some_and(|p| !p.text.is_empty()) {
        split_para(s, &at)?;
    }
    // As wide as the section's text.
    let section = s.doc.section_index_of(at.path.0.first().copied().unwrap_or(0) as usize);
    let width = s.doc.sections().get(section).map_or(468.0, |(_, sp)| sp.text_width()).clamp(MIN_SIDE, MAX_SIDE);
    let para = s.doc.para_mut(at.story, &at.path)?;
    para.props.align = None;
    para.touch();
    let style = CanvasStyle { fill: None, stroke: None, stroke_width: 0.0, grid: Some(CanvasGrid::default()) };
    let obj =
        InlineObject::Group { w: width, h: height, float: Float::default(), ch_w: width, ch_h: height, children: Vec::new(), canvas: Some(style) };
    let end = s.doc.insert_object(&at, obj, &props)?;
    // Its name below it, centred: the label and its number, which update as canvases come and go.
    s.sel = Selection { anchor: at.clone(), focus: end.clone() };
    crate::cmd::references::caption(s, &json!({"label": label}))?;
    let cap = s.sel.focus.clone();
    if let Ok(para) = s.doc.para_mut(cap.story, &cap.path) {
        para.props.align = Some(wordcraft_doc::props::Align::Center);
        para.touch();
    }
    // At the end of the document, a plain paragraph after the caption to go on writing in.
    let last = cap.path.0.first().is_some_and(|i| *i as usize + 1 >= s.doc.body.len());
    if last && let Some(end) = s.doc.para(cap.story, &cap.path).map(|p| Pos { off: p.len(), ..cap.clone() }) {
        let next = split_para(s, &end)?;
        if let Ok(para) = s.doc.para_mut(next.story, &next.path) {
            para.props = Default::default();
            para.touch();
        }
    }
    s.sel = Selection { anchor: at, focus: end };
    sel_result(s)
}

/// `canvas.grid`: the selected canvas's paper: shown or not, snapping or not, and its step.
pub(super) fn grid(s: &mut Session, v: &Value) -> CmdResult {
    let (pos, _, mut g) = selected_paper(s).ok_or_else(|| CmdError::Disabled("select a canvas first (Insert › Canvas)".into()))?;
    if let Some(b) = p::bool(v, "show") {
        g.show = b;
    }
    if let Some(b) = p::bool(v, "snap") {
        g.snap = b;
    }
    if let Some(step) = p::f32(v, "step") {
        if !step.is_finite() {
            return Err(CmdError::Params("`step`: millimetres, 0.5 to 10".into()));
        }
        g.step = step.clamp(CanvasGrid::STEPS.0, CanvasGrid::STEPS.1);
    }
    if let Some(step) = p::f32(v, "snapStep") {
        if !step.is_finite() {
            return Err(CmdError::Params("`snapStep`: millimetres, 0.5 to 50".into()));
        }
        g.snap_step = step.clamp(CanvasGrid::SNAP_STEPS.0, CanvasGrid::SNAP_STEPS.1);
        // Choosing where to snap turns snapping on.
        g.snap = true;
    }
    let para = s.doc.para_mut(pos.story, &pos.path)?;
    if let Some(InlineObject::Group { canvas: Some(c), .. }) = para.object_at_mut(pos.off) {
        c.grid = Some(g);
        para.touch();
    }
    Ok(json!({"show": g.show, "snap": g.snap, "step": g.step_mm(), "snapStep": g.snap_mm()}))
}

/// `v` on the paper's snap points when it snaps.
pub(super) fn snap(g: &CanvasGrid, v: f32) -> f32 {
    if !g.snap {
        return v;
    }
    let step = g.snap_pt();
    (v / step).round() * step
}

/// A member's frame (`x`, `y`, `w`, `h` in the canvas) moved or resized from `old` to `new`, on
/// the snap points: moved, its top-left corner goes to the nearest point and it keeps its size;
/// resized, each edge that moved goes to the nearest point (never smaller than `min`).
pub fn snap_frame(g: &CanvasGrid, old: [f32; 4], new: [f32; 4], min: f32) -> [f32; 4] {
    if !g.snap {
        return new;
    }
    let [ox, oy, ow, oh] = old;
    let [x, y, w, h] = new;
    let same = |a: f32, b: f32| (a - b).abs() < 0.01;
    if same(w, ow) && same(h, oh) {
        return [snap(g, x), snap(g, y), w, h];
    }
    let edge = |now: f32, was: f32| if same(now, was) { now } else { snap(g, now) };
    let (l, t) = (edge(x, ox), edge(y, oy));
    let (r, b) = (edge(x + w, ox + ow), edge(y + h, oy + oh));
    // A line keeps no width (or height) of its own.
    let least = |was: f32| if was == 0.0 { 0.0 } else { min };
    [l, t, (r - l).max(least(ow)), (b - t).max(least(oh))]
}

/// With a WordKu canvas selected, put `obj` (already sized as drawn) where it was drawn: at page
/// point (`x`, `y`) on `page`, on the grid when it snaps. `None` when no such canvas is selected
/// or the point isn't on it (insert as usual).
pub fn add_member_at(s: &mut Session, obj: &InlineObject, page: usize, x: f32, y: f32) -> Result<Option<usize>, CmdError> {
    let Some((pos, canvas, g)) = selected_paper(s) else { return Ok(None) };
    let InlineObject::Group { children, .. } = canvas else { return Ok(None) };
    if children.len() >= MAX_GROUP_CHILDREN {
        return Err(CmdError::Failed("the canvas is full".into()));
    }
    let n = children.len();
    let Some(hit) = s.layout().object(&pos, page).filter(|h| h.page == page) else { return Ok(None) };
    let r = hit.rect;
    let (cx, cy) = (x - r.x, y - r.y);
    let on = (-0.5..=r.w + 0.5).contains(&cx) && (-0.5..=r.h + 0.5).contains(&cy);
    if !on {
        return Ok(None);
    }
    let mut obj = obj.clone();
    let (ow, oh, _) = obj.frame().ok_or_else(|| CmdError::Params("not a picture or shape".into()))?;
    let (x0, y0) = (snap(&g, cx).clamp(0.0, r.w), snap(&g, cy).clamp(0.0, r.h));
    let (x1, y1) = (snap(&g, cx + ow).clamp(0.0, r.w), snap(&g, cy + oh).clamp(0.0, r.h));
    // A line keeps no height (or width) of its own; any other shape at least one step.
    let least = if obj.frame().is_some_and(|(w, h, _)| w == 0.0 || h == 0.0) { 0.0 } else { g.snap_pt().min(ow).min(oh).max(1.0) };
    obj.set_size((x1 - x0).max(least.min(ow)), (y1 - y0).max(least.min(oh)));
    if let Some(f) = obj.float_mut() {
        let (flip_h, flip_v) = (f.flip_h, f.flip_v);
        *f = Float { flip_h, flip_v, ..Float::default() };
    }
    edit_canvas(s, &pos, |_, _, children| children.push(GroupChild { x: x0, y: y0, obj }))?;
    Ok(Some(n))
}

/// A canvas in the document (the Canvas pane): where it is and its name, the caption below it
/// with its number ("Gambar 2 – Denah"), or empty if it has none.
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasEntry {
    pub at: Pos,
    pub name: String,
}

/// The text of paragraph `p` as it shows: its fields' results in place of the fields.
fn shown_text(p: &wordcraft_doc::Paragraph) -> String {
    let mut out = String::new();
    let mut objects = p.objects_with_offsets().peekable();
    for (i, c) in p.text.char_indices() {
        if c == wordcraft_doc::para::OBJ {
            if let Some((_, InlineObject::Field { result, .. })) = objects.find(|(o, _)| *o == i) {
                out.push_str(result);
            }
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}

/// The canvases on millimetre paper in the body of the document, in order, with their names.
pub fn canvases(s: &Session) -> Vec<CanvasEntry> {
    let body = &s.doc.body;
    let mut out = Vec::new();
    for (i, block) in body.iter().enumerate() {
        let wordcraft_doc::Block::Para(p) = &**block else { continue };
        for (off, o) in p.objects_with_offsets() {
            if o.canvas_grid().is_none() {
                continue;
            }
            let caption = body.get(i + 1).and_then(|b| match &**b {
                wordcraft_doc::Block::Para(c) if c.props.style.as_deref() == Some("Caption") => Some(shown_text(c)),
                _ => None,
            });
            out.push(CanvasEntry { at: Pos { story: StoryRef::Body, path: wordcraft_doc::Path::top(i), off }, name: caption.unwrap_or_default() });
        }
    }
    out
}

/// `canvas.goto`: select canvas `index` (from 0, in document order, as the Canvas pane lists them).
pub(super) fn goto(s: &mut Session, v: &Value) -> CmdResult {
    let n = p::u64(v, "index").ok_or_else(|| CmdError::Params("`index`: the canvas's number, from 0".into()))?;
    let list = canvases(s);
    let at = usize::try_from(n).ok().and_then(|n| list.get(n)).map(|e| e.at.clone()).ok_or_else(|| CmdError::Params(format!("no canvas {n}")))?;
    s.math = None;
    s.member = None;
    let end = Pos { off: at.off + wordcraft_doc::para::OBJ.len_utf8(), ..at.clone() };
    s.sel = Selection { anchor: at, focus: end };
    sel_result(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wordcraft_doc::{Block, Path};

    fn session() -> Session {
        let mut s = Session::new(wordcraft_doc::Document::new());
        s.run("file.options", &json!({"region": "id-ID"})).unwrap();
        s
    }

    /// The caption paragraph's text with its fields' results.
    fn shown(s: &Session, path: &Path) -> String {
        let p = s.doc.para(StoryRef::Body, path).unwrap();
        let mut out = String::new();
        let mut objects = p.objects_with_offsets().peekable();
        for (i, c) in p.text.char_indices() {
            if c == wordcraft_doc::para::OBJ {
                if let Some((_, InlineObject::Field { result, .. })) = objects.find(|(o, _)| *o == i) {
                    out.push_str(result);
                }
            } else {
                out.push(c);
            }
        }
        out
    }

    /// Insert › Canvas: a canvas on millimetre paper as wide as the text, alone in its paragraph
    /// between the text before and after the caret, with "Gambar n" centred below it, numbered
    /// in document order.
    #[test]
    fn a_canvas_is_as_wide_as_the_text_and_named_below() {
        let mut s = session();
        s.run("text.insert", &json!({"text": "Before after"})).unwrap();
        s.run("select.text", &json!({"text": "after"})).unwrap();
        let caret = s.sel.ordered().0;
        s.sel = Selection::caret(caret);
        s.run("insert.canvasBlock", &json!({})).unwrap();
        let (pos, canvas, grid) = selected_paper(&s).map(|(p, o, g)| (p, o.clone(), g)).unwrap();
        assert_eq!(grid, CanvasGrid::default());
        let text_w = s.doc.sections()[0].1.text_width();
        let (w, h, f) = canvas.frame().unwrap();
        assert_eq!((w, h, f.wrap), (text_w, mm(60.0), wordcraft_doc::para::Wrap::Inline));
        assert_eq!(pos.path, Path::top(1), "alone in its paragraph, after the text before the caret");
        assert_eq!(s.doc.para(StoryRef::Body, &Path::top(0)).unwrap().text, "Before ");
        let caption = s.doc.para(StoryRef::Body, &Path::top(2)).unwrap();
        assert_eq!(caption.props.style.as_deref(), Some("Caption"));
        assert_eq!(caption.props.align, Some(wordcraft_doc::props::Align::Center));
        assert_eq!(shown(&s, &Path::top(2)), "Gambar 1");
        assert_eq!(s.doc.para(StoryRef::Body, &Path::top(3)).unwrap().text, "after");
        // One more before it: the numbers follow the document's order.
        s.sel = Selection::caret(Pos { story: StoryRef::Body, path: Path::top(0), off: 0 });
        s.run("insert.canvasBlock", &json!({})).unwrap();
        let captions: Vec<String> = (0..s.doc.body.len())
            .filter(|i| s.doc.body.get(*i).is_some_and(|b| matches!(&**b, Block::Para(p) if p.props.style.as_deref() == Some("Caption"))))
            .map(|i| shown(&s, &Path::top(i)))
            .collect();
        assert_eq!(captions, ["Gambar 1", "Gambar 2"]);
    }

    /// The Canvas pane's list: each canvas with its caption as it shows; Go to selects it.
    #[test]
    fn canvases_are_listed_by_their_captions() {
        let mut s = session();
        s.run("insert.canvasBlock", &json!({})).unwrap();
        // At the end of the document: some text, then another canvas.
        let last = s.doc.body.len() - 1;
        s.sel = Selection::caret(Pos::body(last, s.doc.para(StoryRef::Body, &Path::top(last)).unwrap().len()));
        s.run("text.insert", &json!({"text": "Teks"})).unwrap();
        s.run("insert.canvasBlock", &json!({})).unwrap();
        // A description after the second number.
        let list = canvases(&s);
        let cap = Pos {
            off: s.doc.para(StoryRef::Body, &Path::top(list[1].at.path.0[0] as usize + 1)).unwrap().len(),
            ..Pos::body(list[1].at.path.0[0] as usize + 1, 0)
        };
        s.sel = Selection::caret(cap);
        s.run("text.insert", &json!({"text": " – Denah"})).unwrap();
        let names: Vec<String> = canvases(&s).into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["Gambar 1", "Gambar 2 – Denah"]);
        s.run("canvas.goto", &json!({"index": 0})).unwrap();
        assert_eq!(selected_paper(&s).map(|(p, _, _)| p), Some(canvases(&s)[0].at.clone()));
        assert!(s.run("canvas.goto", &json!({"index": 5})).is_err());
    }

    /// Elsewhere than Indonesia the label is Figure.
    #[test]
    fn the_label_follows_the_region() {
        let mut s = Session::new(wordcraft_doc::Document::new());
        s.run("file.options", &json!({"region": "en-US"})).unwrap();
        s.run("insert.canvasBlock", &json!({})).unwrap();
        let cap = (0..s.doc.body.len())
            .find(|i| s.doc.body.get(*i).is_some_and(|b| matches!(&**b, Block::Para(p) if p.props.style.as_deref() == Some("Caption"))));
        assert_eq!(shown(&s, &Path::top(cap.unwrap())), "Figure 1");
    }

    /// A shape drawn on the paper goes where it was drawn, its corners on the millimetre lines;
    /// with snapping off, exactly there.
    #[test]
    fn a_shape_drawn_on_the_paper_goes_where_it_was_drawn() {
        let mut s = session();
        s.run("insert.canvasBlock", &json!({})).unwrap();
        let (pos, _, _) = selected_paper(&s).unwrap();
        let r = s.layout().object(&pos, 0).unwrap().rect;
        s.run(
            "insert.shape",
            &json!({"kind": "rectangle", "x": r.x + mm(10.3), "y": r.y + mm(5.6), "width": mm(20.2), "height": mm(9.8), "page": 0}),
        )
        .unwrap();
        let (_, canvas, _) = selected_paper(&s).unwrap();
        let InlineObject::Group { children, .. } = canvas else { panic!() };
        let c = &children[0];
        let (w, h, _) = c.obj.frame().unwrap();
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        assert!(near(c.x, mm(10.0)) && near(c.y, mm(6.0)) && near(w, mm(21.0)) && near(h, mm(9.0)), "{} {} {w} {h}", c.x, c.y);
        s.run("canvas.grid", &json!({"snap": false})).unwrap();
        s.run("insert.shape", &json!({"kind": "ellipse", "x": r.x + 30.5, "y": r.y + 20.25, "width": 40, "height": 20, "page": 0})).unwrap();
        let (_, canvas, _) = selected_paper(&s).unwrap();
        let InlineObject::Group { children, .. } = canvas else { panic!() };
        let c = &children[1];
        assert_eq!((c.x, c.y, c.obj.frame().map(|f| (f.0, f.1))), (30.5, 20.25, Some((40.0, 20.0))));
    }

    /// Its height changes (Canvas › Size, or its bottom handle: `picture.size`) and its members
    /// keep their place and size.
    #[test]
    fn a_canvas_gets_taller_without_scaling_its_drawing() {
        let mut s = session();
        s.run("insert.canvasBlock", &json!({})).unwrap();
        s.run("insert.shape", &json!({"kind": "rectangle", "width": 50, "height": 30})).unwrap();
        let before = selected_paper(&s).unwrap().1.clone();
        let InlineObject::Group { w, children, .. } = &before else { panic!() };
        let (w, member) = (*w, children[0].clone());
        s.run("picture.size", &json!({"height": mm(90.0), "lockAspect": false})).unwrap();
        let (_, after, grid) = selected_paper(&s).unwrap();
        let InlineObject::Group { w: w2, h: h2, children, .. } = after else { panic!() };
        assert_eq!((*w2, *h2), (w, mm(90.0)));
        assert_eq!(children[0], member);
        assert_eq!(grid, CanvasGrid::default());
    }

    /// Snap every 5 mm: a shape drawn, moved or resized on the paper lands on the 5 mm points.
    /// Moved, it keeps its size; resized, the edges that moved go to the points.
    #[test]
    fn shapes_snap_to_the_chosen_step_when_drawn_moved_and_resized() {
        let mut s = session();
        s.run("insert.canvasBlock", &json!({})).unwrap();
        let r = s.run("canvas.grid", &json!({"snap": false, "snapStep": 5})).unwrap();
        assert_eq!((r["snap"].clone(), r["snapStep"].clone()), (json!(true), json!(5.0)), "choosing a step turns snapping on");
        let (pos, _, _) = selected_paper(&s).unwrap();
        let f = s.layout().object(&pos, 0).unwrap().rect;
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        let member = |s: &Session| {
            let (_, c, _) = selected_paper(s).unwrap();
            let InlineObject::Group { children, .. } = c else { panic!() };
            let (w, h, _) = children[0].obj.frame().unwrap();
            [children[0].x, children[0].y, w, h]
        };
        s.run(
            "insert.shape",
            &json!({"kind": "rectangle", "x": f.x + mm(12.0), "y": f.y + mm(3.0), "width": mm(21.0), "height": mm(8.0), "page": 0}),
        )
        .unwrap();
        let [x, y, w, h] = member(&s);
        assert!(near(x, mm(10.0)) && near(y, mm(5.0)) && near(w, mm(25.0)) && near(h, mm(5.0)), "{:?}", [x, y, w, h].map(|v| v / mm(1.0)));
        // Moved: its corner to the nearest point, its size kept.
        s.run("select.member", &json!({"index": 0})).unwrap();
        s.run("arrange.bounds", &json!({"page": 0, "x": f.x + mm(33.0), "y": f.y + mm(18.0)})).unwrap();
        let [x, y, w2, h2] = member(&s);
        assert!(near(x, mm(35.0)) && near(y, mm(20.0)) && near(w2, w) && near(h2, h), "{:?}", [x, y, w2, h2].map(|v| v / mm(1.0)));
        // Resized from its right edge: that edge to a point, the left one stays.
        s.run("arrange.bounds", &json!({"page": 0, "x": f.x + x, "y": f.y + y, "width": mm(31.0), "height": h})).unwrap();
        let [x2, _, w3, h3] = member(&s);
        assert!(near(x2, x) && near(w3, mm(30.0)) && near(h3, h), "{:?}", [x2, w3, h3].map(|v| v / mm(1.0)));
        // Snapping off: exactly where it is put.
        s.run("canvas.grid", &json!({"snap": false})).unwrap();
        s.run("select.member", &json!({"index": 0})).unwrap();
        s.run("arrange.bounds", &json!({"page": 0, "x": f.x + 40.5, "y": f.y + 20.25})).unwrap();
        let [x, y, ..] = member(&s);
        assert!(near(x, 40.5) && near(y, 20.25));
    }

    /// Canvas › Grid: show, snap and step, kept on the canvas; an ordinary Drawing Canvas has no paper.
    #[test]
    fn the_grid_is_set_on_the_selected_canvas() {
        let mut s = session();
        s.run("insert.canvas", &json!({})).unwrap();
        assert!(s.run("canvas.grid", &json!({"show": false})).is_err(), "a Drawing Canvas has no paper");
        s.run("insert.canvasBlock", &json!({})).unwrap();
        let r = s.run("canvas.grid", &json!({"show": false, "step": 5})).unwrap();
        assert_eq!(r, json!({"show": false, "snap": true, "step": 5.0, "snapStep": 1.0}));
        assert_eq!(selected_paper(&s).unwrap().2, CanvasGrid { step: 5.0, show: false, snap: true, snap_step: 1.0 });
        s.run("canvas.grid", &json!({"step": 1000})).unwrap();
        assert_eq!(selected_paper(&s).unwrap().2.step, 10.0);
    }
}
