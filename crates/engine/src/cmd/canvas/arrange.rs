//! Canvas › Arrange: line up, space out and stack the shapes picked in a canvas (the first
//! picked by a click, more by Shift+click). Labels are never arranged themselves: they follow
//! their shapes ([`super::label`]) and stay in front of the drawing.

use serde_json::{Value, json};
use wordcraft_doc::para::GroupChild;

use super::label::is_label;
use super::{CanvasMember, MAX_SIDE, edit_canvas, picked_members, selected_canvas};
use crate::{CmdError, CmdResult, Session, p};

pub(super) fn no_pick(s: &Session) -> Option<&'static str> {
    if picked_members(s).is_empty() { Some("pick a shape in the canvas first (Shift+click picks more)") } else { None }
}

/// The picked members that are arranged: not labels.
fn targets(s: &Session) -> Result<Vec<usize>, CmdError> {
    let Some((_, wordcraft_doc::para::InlineObject::Group { children, .. })) = selected_canvas(s) else {
        return Err(CmdError::Disabled("select a canvas first".into()));
    };
    let out: Vec<usize> = picked_members(s).into_iter().filter(|i| children.get(*i).is_some_and(|c| is_label(c).is_none())).collect();
    if out.is_empty() {
        return Err(CmdError::Disabled("pick a shape in the canvas first (Shift+click picks more)".into()));
    }
    Ok(out)
}

fn frame(c: &GroupChild) -> Option<[f32; 4]> {
    let (w, h, _) = c.obj.frame()?;
    Some([c.x, c.y, w, h])
}

/// `canvas.align`: the picked shapes lined up along the box around them (one shape: along the
/// canvas).
pub(super) fn align(s: &mut Session, v: &Value) -> CmdResult {
    let to = p::str(v, "to").unwrap_or("");
    if !matches!(to, "left" | "center" | "right" | "top" | "middle" | "bottom") {
        return Err(CmdError::Params("`to`: left, center, right, top, middle or bottom".into()));
    }
    let picked = targets(s)?;
    let (pos, _) = selected_canvas(s).ok_or_else(|| CmdError::Disabled("select a canvas first".into()))?;
    edit_canvas(s, &pos, |cw, ch, children| {
        let frames: Vec<(usize, [f32; 4])> = picked.iter().filter_map(|i| Some((*i, frame(children.get(*i)?)?))).collect();
        // The box they line up in.
        let [x0, y0, x1, y1] = if frames.len() == 1 {
            [0.0, 0.0, *cw, *ch]
        } else {
            frames
                .iter()
                .fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, (_, [x, y, w, h])| [b[0].min(*x), b[1].min(*y), b[2].max(x + w), b[3].max(y + h)])
        };
        for (i, [_, _, w, h]) in frames {
            let Some(c) = children.get_mut(i) else { continue };
            match to {
                "left" => c.x = x0,
                "center" => c.x = (x0 + x1 - w) / 2.0,
                "right" => c.x = x1 - w,
                "top" => c.y = y0,
                "middle" => c.y = (y0 + y1 - h) / 2.0,
                _ => c.y = y1 - h,
            }
            (c.x, c.y) = (c.x.clamp(-MAX_SIDE, MAX_SIDE), c.y.clamp(-MAX_SIDE, MAX_SIDE));
        }
    })?;
    Ok(json!({"aligned": picked.len(), "to": to}))
}

/// `canvas.distribute`: three or more picked shapes spaced evenly between the outermost two.
pub(super) fn distribute(s: &mut Session, v: &Value) -> CmdResult {
    let horizontal = match p::str(v, "axis") {
        Some("horizontal") => true,
        Some("vertical") => false,
        _ => return Err(CmdError::Params("`axis`: horizontal or vertical".into())),
    };
    let picked = targets(s)?;
    if picked.len() < 3 {
        return Err(CmdError::Disabled("pick three or more shapes to distribute".into()));
    }
    let (pos, _) = selected_canvas(s).ok_or_else(|| CmdError::Disabled("select a canvas first".into()))?;
    edit_canvas(s, &pos, |_, _, children| {
        let mut frames: Vec<(usize, [f32; 4])> = picked.iter().filter_map(|i| Some((*i, frame(children.get(*i)?)?))).collect();
        let (at, size) = if horizontal { (0, 2) } else { (1, 3) };
        frames.sort_by(|a, b| a.1[at].total_cmp(&b.1[at]));
        let (Some(first), Some(last)) = (frames.first(), frames.last()) else { return };
        let (start, end) = (first.1[at], last.1[at] + last.1[size]);
        let total: f32 = frames.iter().map(|(_, f)| f[size]).sum();
        let gap = (end - start - total) / (frames.len() as f32 - 1.0);
        let mut next = start;
        for (i, f) in frames {
            if let Some(c) = children.get_mut(i) {
                let v = next.clamp(-MAX_SIDE, MAX_SIDE);
                if horizontal { c.x = v } else { c.y = v }
            }
            next += f[size] + gap;
        }
    })?;
    Ok(json!({"distributed": picked.len()}))
}

/// `canvas.order`: the picked shapes in front of the others or behind them, all the way or one
/// step. Labels stay in front of every shape; the picked shapes stay picked.
pub(super) fn order(s: &mut Session, v: &Value) -> CmdResult {
    let to = p::str(v, "to").unwrap_or("");
    if !matches!(to, "front" | "back" | "forward" | "backward") {
        return Err(CmdError::Params("`to`: front, back, forward or backward".into()));
    }
    let picked = targets(s)?;
    let (pos, _) = selected_canvas(s).ok_or_else(|| CmdError::Disabled("select a canvas first".into()))?;
    let mut new_index: Vec<usize> = Vec::new();
    edit_canvas(s, &pos, |_, _, children| {
        // Each member with where it was.
        let mut all: Vec<(usize, GroupChild)> = std::mem::take(children).into_iter().enumerate().collect();
        let is_picked = |i: &usize| picked.contains(i);
        match to {
            "front" => all.sort_by_key(|(i, _)| is_picked(i)),
            "back" => all.sort_by_key(|(i, _)| !is_picked(i)),
            "forward" => {
                // Each picked one past the next one that isn't, from the top down.
                for k in (0..all.len()).rev() {
                    if all.get(k).is_some_and(|(i, _)| is_picked(i)) && all.get(k + 1).is_some_and(|(i, _)| !is_picked(i)) {
                        all.swap(k, k + 1);
                    }
                }
            }
            _ => {
                for k in 0..all.len() {
                    if k > 0 && all.get(k).is_some_and(|(i, _)| is_picked(i)) && all.get(k - 1).is_some_and(|(i, _)| !is_picked(i)) {
                        all.swap(k, k - 1);
                    }
                }
            }
        }
        // Labels in front of the drawing, in their order.
        all.sort_by_key(|(_, c)| is_label(c).is_some());
        new_index = vec![0; all.len()];
        for (now, (was, _)) in all.iter().enumerate() {
            if let Some(slot) = new_index.get_mut(*was) {
                *slot = now;
            }
        }
        *children = all.into_iter().map(|(_, c)| c).collect();
    })?;
    // The same shapes stay picked, where they are now.
    if let Some(m) = s.member.as_mut() {
        let moved = |i: usize| new_index.get(i).copied().unwrap_or(i);
        *m = CanvasMember { sel: m.sel.clone(), index: moved(m.index), also: m.also.iter().map(|i| moved(*i)).collect() };
    }
    Ok(json!({"order": to, "picked": picked_members(s)}))
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use wordcraft_doc::para::InlineObject;

    use crate::Session;

    const MM: f32 = 72.0 / 25.4;

    /// A canvas with rectangles at (x, y, w, h) mm; the first picked, the others added.
    fn canvas(shapes: &[[f32; 4]]) -> Session {
        let mut s = Session::new(wordcraft_doc::Document::new());
        s.run("insert.canvasBlock", &json!({"height": 100})).unwrap();
        let (pos, _, _) = crate::cmd::canvas::selected_paper(&s).unwrap();
        let f = s.layout().object(&pos, 0).unwrap().rect;
        for [x, y, w, h] in shapes {
            s.run("insert.shape", &json!({"kind": "rectangle", "x": f.x + x * MM, "y": f.y + y * MM, "width": w * MM, "height": h * MM, "page": 0}))
                .unwrap();
        }
        s.run("select.member", &json!({"index": 0})).unwrap();
        for i in 1..shapes.len() {
            s.run("select.member", &json!({"index": i, "add": true})).unwrap();
        }
        s
    }

    /// Each member's frame in mm, rounded to 0.01.
    fn frames(s: &Session) -> Vec<[f32; 4]> {
        let (_, c, _) = crate::cmd::canvas::selected_paper(s).unwrap();
        let InlineObject::Group { children, .. } = c else { panic!() };
        children
            .iter()
            .map(|c| {
                let (w, h, _) = c.obj.frame().unwrap();
                [c.x, c.y, w, h].map(|v| (v / MM * 100.0).round() / 100.0)
            })
            .collect()
    }

    /// Align: along the box around the picked shapes; one shape alone, along the canvas.
    #[test]
    fn picked_shapes_line_up() {
        let mut s = canvas(&[[10.0, 10.0, 20.0, 10.0], [40.0, 30.0, 10.0, 20.0], [60.0, 5.0, 30.0, 10.0]]);
        assert_eq!(crate::cmd::canvas::picked_members(&s), [0, 1, 2]);
        s.run("canvas.align", &json!({"to": "left"})).unwrap();
        assert_eq!(frames(&s).iter().map(|f| f[0]).collect::<Vec<_>>(), [10.0, 10.0, 10.0]);
        s.run("canvas.align", &json!({"to": "bottom"})).unwrap();
        assert_eq!(frames(&s).iter().map(|f| f[1] + f[3]).collect::<Vec<_>>(), [50.0, 50.0, 50.0]);
        s.run("canvas.align", &json!({"to": "center"})).unwrap();
        // The box is 10..40 mm wide now (the 30 mm one is the widest): centres at 25 mm.
        assert_eq!(frames(&s).iter().map(|f| f[0] + f[2] / 2.0).collect::<Vec<_>>(), [25.0, 25.0, 25.0]);
        // Shift+click on a picked one takes it out.
        s.run("select.member", &json!({"index": 2, "add": true})).unwrap();
        s.run("select.member", &json!({"index": 1, "add": true})).unwrap();
        assert_eq!(crate::cmd::canvas::picked_members(&s), [0]);
        s.run("canvas.align", &json!({"to": "right"})).unwrap();
        let canvas_w = {
            let (_, c, _) = crate::cmd::canvas::selected_paper(&s).unwrap();
            c.frame().unwrap().0 / MM
        };
        let f = frames(&s)[0];
        assert!((f[0] + f[2] - canvas_w).abs() < 0.01, "one shape: to the canvas's right edge");
        assert!(s.run("canvas.align", &json!({"to": "diagonal"})).is_err());
    }

    /// Distribute: equal gaps between the outermost two; fewer than three can't be.
    #[test]
    fn picked_shapes_space_out_evenly() {
        let mut s = canvas(&[[10.0, 10.0, 10.0, 10.0], [25.0, 10.0, 20.0, 10.0], [90.0, 10.0, 10.0, 10.0]]);
        s.run("canvas.distribute", &json!({"axis": "horizontal"})).unwrap();
        // 10..100 mm holds 40 mm of shapes: two gaps of 25 mm.
        assert_eq!(frames(&s).iter().map(|f| f[0]).collect::<Vec<_>>(), [10.0, 45.0, 90.0]);
        let mut s = canvas(&[[10.0, 10.0, 10.0, 10.0], [25.0, 10.0, 20.0, 10.0]]);
        assert!(s.run("canvas.distribute", &json!({"axis": "horizontal"})).is_err());
    }

    /// Order: the picked shape goes in front or behind, all the way or a step, and stays picked;
    /// labels stay in front.
    #[test]
    fn picked_shapes_go_in_front_or_behind() {
        let mut s = canvas(&[[10.0, 10.0, 10.0, 10.0], [20.0, 10.0, 10.0, 10.0], [30.0, 10.0, 10.0, 10.0]]);
        s.run("select.member", &json!({"index": 0})).unwrap();
        s.run("canvas.label", &json!({"text": "A", "position": "top"})).unwrap();
        let xs = |s: &Session| frames(s).iter().take(3).map(|f| f[0]).collect::<Vec<_>>();
        s.run("canvas.order", &json!({"to": "front"})).unwrap();
        assert_eq!(xs(&s), [20.0, 30.0, 10.0]);
        assert_eq!(crate::cmd::canvas::picked_members(&s), [2], "still picked where it is now");
        assert_eq!(frames(&s).len(), 4, "the label last, in front");
        s.run("canvas.order", &json!({"to": "backward"})).unwrap();
        assert_eq!(xs(&s), [20.0, 10.0, 30.0]);
        s.run("canvas.order", &json!({"to": "back"})).unwrap();
        assert_eq!(xs(&s), [10.0, 20.0, 30.0]);
        s.run("canvas.order", &json!({"to": "forward"})).unwrap();
        assert_eq!(xs(&s), [20.0, 10.0, 30.0]);
        assert_eq!(crate::cmd::canvas::picked_members(&s), [1]);
        // The label still follows its shape.
        let f = frames(&s);
        assert!((f[3][1] + f[3][3] - (10.0 - 1.0)).abs() < 0.01, "{f:?}");
    }
}
