//! Labels of shapes in a canvas (Canvas › Label): a text box of its own, a member of the same
//! canvas, that names its shape ([`ShapeExtra::label_of`]) and where it sits by it
//! ([`ShapeExtra::label_pos`]): on it, or above, below, left or right of it. Every change to the
//! canvas's members puts each label back by its shape ([`place_labels`]), so a label follows its
//! shape when the shape is moved or resized, and goes when the shape is deleted. In a file the box
//! is an ordinary text box named "Shape Label <id> <position>": Word shows it where it was.

use serde_json::{Value, json};
use wordcraft_doc::connector::{LabelPos, ShapeExtra};
use wordcraft_doc::para::{Float, GroupChild, InlineObject, MAX_GROUP_CHILDREN, ShapeKind};
use wordcraft_doc::props::Align;
use wordcraft_doc::{PartKind, Pos, StoryRef};

use super::{edit_canvas, selected_member};
use crate::{CmdError, CmdResult, Session, p};

/// The gap between a shape and a label beside it, points (1 mm).
const GAP: f32 = 72.0 / 25.4;
/// A label's height (one line of text), points (6 mm).
const LABEL_H: f32 = 6.0 * 72.0 / 25.4;
/// A label's least width, and the width of one left or right of its shape, points (30 mm).
const LABEL_W: f32 = 30.0 * 72.0 / 25.4;

/// The text of a label: its paragraph's alignment for where it sits (toward its shape beside
/// it, centred above, below or on it).
fn align_for(pos: LabelPos) -> Align {
    match pos {
        LabelPos::Left => Align::Right,
        LabelPos::Right => Align::Left,
        _ => Align::Center,
    }
}

/// Where a label of size `lw` × `lh` goes by a shape at (`x`, `y`) of size `w` × `h`.
fn place(pos: LabelPos, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
    let (lw, lh) = match pos {
        LabelPos::Left | LabelPos::Right => (LABEL_W, LABEL_H),
        _ => (w.max(LABEL_W), LABEL_H),
    };
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (lx, ly) = match pos {
        LabelPos::Center => (cx - lw / 2.0, cy - lh / 2.0),
        LabelPos::Top => (cx - lw / 2.0, y - GAP - lh),
        LabelPos::Bottom => (cx - lw / 2.0, y + h + GAP),
        LabelPos::Left => (x - GAP - lw, cy - lh / 2.0),
        LabelPos::Right => (x + w + GAP, cy - lh / 2.0),
    };
    [lx, ly, lw, lh]
}

/// Point (`px`, `py`) of a `w` × `h` frame at (`x`, `y`), mirrored and turned with it, in the canvas.
fn on_page(x: f32, y: f32, w: f32, h: f32, f: &Float, (px, py): (f32, f32)) -> (f32, f32) {
    let px = if f.flip_h { w - px } else { px };
    let py = if f.flip_v { h - py } else { py };
    let (dx, dy) = (px - w / 2.0, py - h / 2.0);
    let a = f.rot.to_radians();
    let (sin, cos) = a.sin_cos();
    (x + w / 2.0 + dx * cos - dy * sin, y + h / 2.0 + dx * sin + dy * cos)
}

/// Whether `c` is a shape's label (not a connector's).
pub fn is_label(c: &GroupChild) -> Option<(u32, LabelPos)> {
    match &c.obj {
        InlineObject::Shape { extra: ShapeExtra { label_of: Some(id), label_pos: Some(pos), .. }, .. } => Some((*id, *pos)),
        _ => None,
    }
}

fn shape_id(c: &GroupChild) -> u32 {
    match &c.obj {
        InlineObject::Shape { extra, .. } => extra.id,
        _ => 0,
    }
}

/// Put each label by its shape, and take out the labels whose shape is gone. Returns the text
/// box stories of the labels taken out.
pub(super) fn place_labels(children: &mut Vec<GroupChild>) -> Vec<u32> {
    // Each shape's frame, and where a label on it is centred when that isn't the frame's middle
    // (a grid axis's bubble).
    let shapes: Vec<(u32, [f32; 4], Option<(f32, f32)>)> = children
        .iter()
        .filter(|c| is_label(c).is_none())
        .filter_map(|c| {
            let id = shape_id(c);
            let (w, h, f) = c.obj.frame()?;
            let centre = match super::symbol::symbol_of(&c.obj) {
                Some(wordcraft_doc::connector::SymbolKind::AxisGrid) => Some(on_page(c.x, c.y, w, h, f, super::symbol::bubble(w))),
                _ => None,
            };
            (id != 0).then_some((id, [c.x, c.y, w, h], centre))
        })
        .collect();
    let mut gone = Vec::new();
    children.retain(|c| match is_label(c) {
        Some((id, _)) if !shapes.iter().any(|(s, ..)| *s == id) => {
            if let InlineObject::Shape { story: Some(story), .. } = &c.obj {
                gone.push(*story);
            }
            false
        }
        _ => true,
    });
    for c in children.iter_mut() {
        let Some((id, pos)) = is_label(c) else { continue };
        let Some((_, frame, centre)) = shapes.iter().find(|(s, ..)| *s == id) else { continue };
        let [x, y, w, h] = match (pos, centre) {
            (LabelPos::Center, Some((cx, cy))) => [cx - LABEL_W / 2.0, cy - LABEL_H / 2.0, LABEL_W, LABEL_H],
            _ => place(pos, *frame),
        };
        (c.x, c.y) = (x, y);
        c.obj.set_size(w, h);
    }
    gone
}

/// The picked member's label: its index in the canvas and its text box story.
fn label_of_picked(s: &Session) -> Option<(usize, u32, LabelPos)> {
    let (_, _, obj) = selected_member(s)?;
    let InlineObject::Shape { extra, .. } = obj else { return None };
    if extra.id == 0 || extra.label_of.is_some() {
        return None;
    }
    let (_, canvas) = super::selected_canvas(s)?;
    let InlineObject::Group { children, .. } = canvas else { return None };
    children.iter().enumerate().find_map(|(i, c)| match (is_label(c), &c.obj) {
        (Some((id, pos)), InlineObject::Shape { story: Some(story), .. }) if id == extra.id => Some((i, *story, pos)),
        _ => None,
    })
}

/// The picked member's label: its text and where it sits (`null` text when it has none).
pub fn picked_label(s: &Session) -> Option<(String, LabelPos)> {
    let (_, story, pos) = label_of_picked(s)?;
    Some((s.doc.plain_text(StoryRef::Part(story)).trim_end_matches('\n').to_string(), pos))
}

pub(super) fn no_shape_picked(s: &Session) -> Option<&'static str> {
    match selected_member(s) {
        Some((_, _, InlineObject::Shape { extra, .. })) if extra.label_of.is_none() => None,
        _ => Some("pick a shape in the canvas first"),
    }
}

/// `canvas.label`: the picked shape's label: its text (empty: no label) and where it sits.
pub(super) fn label(s: &mut Session, v: &Value) -> CmdResult {
    if let Some(why) = no_shape_picked(s) {
        return Err(CmdError::Disabled(why.into()));
    }
    let text = p::str(v, "text").map(|t| t.chars().filter(|c| !c.is_control()).take(500).collect::<String>());
    let pos = match p::str(v, "position") {
        Some(name) => Some(LabelPos::parse(name).ok_or_else(|| CmdError::Params("`position`: center, top, bottom, left or right".into()))?),
        None => None,
    };
    let current = label_of_picked(s);
    if text.is_none() && pos.is_none() {
        return Ok(answer(s));
    }
    let (canvas_pos, index, _) = selected_member(s).ok_or_else(|| CmdError::Disabled("pick a shape in the canvas first".into()))?;
    match (current, text.as_deref()) {
        // No text: the label goes.
        (Some((i, story, _)), Some("")) => {
            edit_canvas(s, &canvas_pos, |_, _, children| {
                if i < children.len() {
                    children.remove(i);
                }
            })?;
            s.doc.parts.remove(&story);
        }
        (None, Some("")) => {}
        (Some((i, story, was)), _) => {
            if let Some(t) = &text {
                set_text(s, story, t, pos.unwrap_or(was))?;
            } else if let Some(p) = pos {
                let now = s.doc.plain_text(StoryRef::Part(story)).trim_end_matches('\n').to_string();
                set_text(s, story, &now, p)?;
            }
            if let Some(p) = pos {
                edit_canvas(s, &canvas_pos, |_, _, children| {
                    if let Some(InlineObject::Shape { extra, .. }) = children.get_mut(i).map(|c| &mut c.obj) {
                        extra.label_pos = Some(p);
                    }
                })?;
            }
        }
        (None, _) => {
            // A dimension line's measure above it (or left of an upright one); others on the shape.
            let default = match selected_member(s) {
                Some((_, _, obj)) if super::dimension::is_dimension(obj) => super::dimension::label_side(obj),
                _ => LabelPos::Center,
            };
            let pos = pos.unwrap_or(default);
            new_label(s, &canvas_pos, index, text.as_deref().unwrap_or(""), pos)?;
        }
    }
    Ok(answer(s))
}

fn answer(s: &Session) -> Value {
    match picked_label(s) {
        Some((text, pos)) => json!({"text": text, "position": pos.name()}),
        None => json!({"text": Value::Null}),
    }
}

/// The label's text, one paragraph aligned for where it sits.
fn set_text(s: &mut Session, story: u32, text: &str, pos: LabelPos) -> Result<(), CmdError> {
    let mut para = wordcraft_doc::Paragraph::with_text(text, Default::default());
    para.props.align = Some(align_for(pos));
    para.props.space_after = Some(0.0);
    para.props.space_before = Some(0.0);
    s.doc.set_story(StoryRef::Part(story), vec![wordcraft_doc::para_block(para)])?;
    Ok(())
}

/// A new label for member `index` of the canvas at `canvas_pos`: its shape gets a drawing id
/// if it has none, and the label goes after the other members, by its shape.
fn new_label(s: &mut Session, canvas_pos: &Pos, index: usize, text: &str, pos: LabelPos) -> Result<(), CmdError> {
    let full = matches!(s.doc.para_at(canvas_pos).and_then(|p| p.object_at(canvas_pos.off)), Some(InlineObject::Group { children, .. }) if children.len() >= MAX_GROUP_CHILDREN);
    if full {
        return Err(CmdError::Failed("the canvas is full".into()));
    }
    let next = s.doc.next_shape_id();
    let story = s.doc.try_add_part(PartKind::TextBox, vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::new())])?;
    if let Some(part) = s.doc.parts.get_mut(&story) {
        part.body.anchor = wordcraft_doc::props::VAlign::Center;
        part.body.inset = Some([0; 4]);
    }
    set_text(s, story, text, pos)?;
    edit_canvas(s, canvas_pos, |_, _, children| {
        let Some(shape) = children.get_mut(index) else { return };
        let InlineObject::Shape { extra, .. } = &mut shape.obj else { return };
        if extra.id == 0 {
            extra.id = next;
        }
        let id = extra.id;
        let label = InlineObject::Shape {
            kind: ShapeKind::TextBox,
            w: LABEL_W,
            h: LABEL_H,
            fill: None,
            stroke: None,
            stroke_width: 0.0,
            float: Float::default(),
            story: Some(story),
            freeform: None,
            effects: Default::default(),
            extra: ShapeExtra { label_of: Some(id), label_pos: Some(pos), ..Default::default() },
        };
        children.push(GroupChild { x: 0.0, y: 0.0, obj: label });
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const MM: f32 = 72.0 / 25.4;

    /// A canvas with a 40 × 20 mm rectangle at (20, 10) mm, picked.
    fn picked() -> Session {
        let mut s = Session::new(wordcraft_doc::Document::new());
        s.run("insert.canvasBlock", &json!({})).unwrap();
        let (pos, _, _) = crate::cmd::canvas::selected_paper(&s).unwrap();
        let f = s.layout().object(&pos, 0).unwrap().rect;
        s.run(
            "insert.shape",
            &json!({"kind": "rectangle", "x": f.x + 20.0 * MM, "y": f.y + 10.0 * MM, "width": 40.0 * MM, "height": 20.0 * MM, "page": 0}),
        )
        .unwrap();
        s.run("select.member", &json!({"index": 0})).unwrap();
        s
    }

    fn members(s: &Session) -> Vec<GroupChild> {
        let (_, c, _) = crate::cmd::canvas::selected_paper(s).unwrap();
        let InlineObject::Group { children, .. } = c else { panic!() };
        children.clone()
    }

    fn near(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
    }

    fn frame(c: &GroupChild) -> [f32; 4] {
        let (w, h, _) = c.obj.frame().unwrap();
        [c.x, c.y, w, h]
    }

    /// Canvas › Label: a text box by the shape, on each side; its text aligned toward the shape.
    #[test]
    fn a_label_sits_by_its_shape() {
        let mut s = picked();
        let r = s.run("canvas.label", &json!({"text": "Balok B1", "position": "bottom"})).unwrap();
        assert_eq!(r, json!({"text": "Balok B1", "position": "bottom"}));
        let m = members(&s);
        assert_eq!(m.len(), 2);
        let InlineObject::Shape { kind, story: Some(story), extra, fill, stroke, .. } = &m[1].obj else { panic!("{:?}", m[1]) };
        assert_eq!((*kind, fill.is_none(), stroke.is_none()), (ShapeKind::TextBox, true, true));
        let InlineObject::Shape { extra: shape, .. } = &m[0].obj else { panic!() };
        assert!(shape.id != 0 && extra.label_of == Some(shape.id));
        assert_eq!(s.doc.plain_text(StoryRef::Part(*story)).trim_end(), "Balok B1");
        let want = |pos: &str| match pos {
            "bottom" => [20.0 * MM, 31.0 * MM, 40.0 * MM, LABEL_H],
            "top" => [20.0 * MM, 10.0 * MM - GAP - LABEL_H, 40.0 * MM, LABEL_H],
            "center" => [20.0 * MM, 20.0 * MM - LABEL_H / 2.0, 40.0 * MM, LABEL_H],
            "left" => [20.0 * MM - GAP - LABEL_W, 20.0 * MM - LABEL_H / 2.0, LABEL_W, LABEL_H],
            _ => [61.0 * MM, 20.0 * MM - LABEL_H / 2.0, LABEL_W, LABEL_H],
        };
        assert!(near(frame(&m[1]), want("bottom")), "{:?}", frame(&m[1]));
        for (pos, align) in [("top", Align::Center), ("center", Align::Center), ("left", Align::Right), ("right", Align::Left)] {
            s.run("canvas.label", &json!({"position": pos})).unwrap();
            let m = members(&s);
            assert!(near(frame(&m[1]), want(pos)), "{pos}: {:?}", frame(&m[1]));
            let InlineObject::Shape { story: Some(story), .. } = &m[1].obj else { panic!() };
            let para = s.doc.para(StoryRef::Part(*story), &wordcraft_doc::Path::top(0)).unwrap();
            assert_eq!((para.text.as_str(), para.props.align), ("Balok B1", Some(align)), "{pos}");
        }
        assert_eq!(s.run("canvas.label", &json!({})).unwrap(), json!({"text": "Balok B1", "position": "right"}));
    }

    /// The label follows its shape when the shape is moved or resized, and goes when it is deleted;
    /// an empty text takes it away.
    #[test]
    fn a_label_follows_its_shape_and_goes_with_it() {
        let mut s = picked();
        s.run("canvas.label", &json!({"text": "q = 10 kN/m", "position": "top"})).unwrap();
        let (pos, _, _) = crate::cmd::canvas::selected_paper(&s).unwrap();
        let f = s.layout().object(&pos, 0).unwrap().rect;
        s.run("arrange.bounds", &json!({"page": 0, "x": f.x + 50.0 * MM, "y": f.y + 30.0 * MM, "width": 60.0 * MM, "height": 10.0 * MM})).unwrap();
        let m = members(&s);
        assert!(near(frame(&m[0]), [50.0 * MM, 30.0 * MM, 60.0 * MM, 10.0 * MM]), "{:?}", frame(&m[0]));
        assert!(near(frame(&m[1]), [50.0 * MM, 30.0 * MM - GAP - LABEL_H, 60.0 * MM, LABEL_H]), "{:?}", frame(&m[1]));
        s.run("canvas.member", &json!({"index": 0, "delete": true})).unwrap();
        assert!(members(&s).is_empty(), "the label goes with its shape");
        let labels = s.doc.parts.values().filter(|p| p.kind == PartKind::TextBox).count();
        assert_eq!(labels, 0, "and its text");
        // An empty text: no label.
        let mut s = picked();
        s.run("canvas.label", &json!({"text": "A"})).unwrap();
        assert_eq!(members(&s).len(), 2);
        assert_eq!(s.run("canvas.label", &json!({"text": ""})).unwrap(), json!({"text": null}));
        assert_eq!(members(&s).len(), 1);
        assert!(s.run("canvas.label", &json!({"position": "middle"})).is_err());
    }

    /// Saved as DOCX, the label is a text box named after its shape ("Shape Label <id> <side>"),
    /// which reading makes a label again, its shape keeping its drawing id.
    #[test]
    fn a_label_round_trips_through_docx() {
        let mut s = picked();
        s.run("canvas.label", &json!({"text": "Kolom K1", "position": "left"})).unwrap();
        let bytes = wordcraft_docx::write(&s.doc).unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
        let mut xml = String::new();
        std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut xml).unwrap();
        let id = match &members(&s)[0].obj {
            InlineObject::Shape { extra, .. } => extra.id,
            _ => panic!(),
        };
        assert!(xml.contains(&format!(r#"name="Shape Label {id} left""#)), "{xml}");
        let doc = wordcraft_docx::read(&bytes).unwrap();
        let canvas = doc.para(StoryRef::Body, &wordcraft_doc::Path::top(0)).and_then(|p| p.objects.first().cloned()).unwrap();
        let InlineObject::Group { children, .. } = canvas else { panic!("{canvas:?}") };
        let (shape, label) = (&children[0].obj, &children[1].obj);
        let (InlineObject::Shape { extra: se, .. }, InlineObject::Shape { extra: le, story: Some(story), .. }) = (shape, label) else { panic!() };
        assert_eq!((se.id, le.label_of, le.label_pos), (id, Some(id), Some(LabelPos::Left)));
        assert_eq!(doc.plain_text(StoryRef::Part(*story)).trim_end(), "Kolom K1");
    }

    /// Nothing picked, or a label picked: no label to set.
    #[test]
    fn a_label_needs_a_shape_picked() {
        let mut s = picked();
        s.run("canvas.label", &json!({"text": "A"})).unwrap();
        s.run("select.member", &json!({"index": 1})).unwrap();
        assert!(s.run("canvas.label", &json!({"text": "B"})).is_err(), "a label has no label");
        s.run("select.member", &json!({"index": null})).unwrap();
        assert!(s.run("canvas.label", &json!({"text": "B"})).is_err());
    }
}
