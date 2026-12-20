//! The function picker beside the formula being edited (Insert › Formula): the functions,
//! constants and structures formulas calculate, by category (categories on the left, their entries
//! on the right). A click inserts the entry at the caret with empty slots to fill in
//! (`equation.insertStructure`); hovering shows what it does and an example. It shows while the
//! caret is in a formula block, beside the line being edited, and ✕ puts it away until the caret
//! leaves the block.

use egui::{Align, Area, CornerRadius, Id, Layout, Order, Rect, Sense, Stroke, Vec2, pos2, vec2};
use serde_json::json;
use wordcraft_engine::cmd::equation::formula::{PICKER, PICKER_CATEGORIES, picker_template};

use crate::WordApp;
use crate::theme::{Tokens, regular, semibold};

/// The picker's size, in points.
const SIZE: Vec2 = vec2(370.0, 236.0);
/// The width of the category list.
const CATEGORIES_W: f32 = 150.0;
/// Room between the formula and the picker.
const GAP: f32 = 14.0;

fn category_id() -> Id {
    Id::unique("formula_picker_category")
}

fn dismissed_id() -> Id {
    Id::unique("formula_picker_dismissed")
}

/// Where the picker goes: to the right of the line being edited (`line`, on screen), moved left
/// and up as needed to stay inside `viewport`. `None` when the viewport is too small for it.
pub(crate) fn placement(line: Rect, viewport: Rect) -> Option<Rect> {
    if viewport.width() < SIZE.x || viewport.height() < SIZE.y {
        return None;
    }
    let x = (line.max.x + GAP).min(viewport.max.x - SIZE.x).max(viewport.min.x);
    let y = line.min.y.min(viewport.max.y - SIZE.y).max(viewport.min.y);
    Some(Rect::from_min_size(pos2(x, y), SIZE))
}

/// Shows the picker beside `line` (the frame of the formula line being edited) while the caret is
/// in a formula block and it hasn't been put away for this block.
pub fn show(app: &mut WordApp, ctx: &egui::Context, line: Rect, viewport: Rect) {
    let block = app.session.formula_block();
    let Some(first) = block.first().cloned() else {
        // Out of a block: the next block shows the picker again.
        ctx.data_mut(|d| d.remove::<wordcraft_doc::Pos>(dismissed_id()));
        return;
    };
    if ctx.data(|d| d.get_temp::<wordcraft_doc::Pos>(dismissed_id())).as_ref() == Some(&first) {
        return;
    }
    if !line.is_positive() {
        return;
    }
    let Some(rect) = placement(line, viewport) else { return };
    let t = Tokens::get(ctx);
    let mut category = ctx.data(|d| d.get_temp::<usize>(category_id())).unwrap_or(0).min(PICKER_CATEGORIES.len().saturating_sub(1));
    let mut insert: Option<String> = None;
    let mut close = false;
    // Above the document, below menus and tooltips, like the mini toolbar.
    Area::new(Id::unique("formula_picker")).order(Order::Middle).interactable(true).fixed_pos(rect.min).show(ctx, |ui| {
        let painter = ui.painter();
        painter.rect_filled(rect.translate(vec2(0.0, 2.0)), CornerRadius::same(6), t.page_shadow);
        painter.rect_filled(rect, CornerRadius::same(6), t.menu);
        painter.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, t.border_strong), egui::StrokeKind::Inside);
        // Title and ✕.
        let title = Rect::from_min_size(rect.min, vec2(rect.width(), 26.0));
        painter.text(pos2(title.min.x + 10.0, title.center().y), egui::Align2::LEFT_CENTER, tl!("Functions"), semibold(12.0), t.text);
        let x = Rect::from_center_size(pos2(title.max.x - 14.0, title.center().y), vec2(18.0, 18.0));
        let xr = ui.interact(x, Id::unique("formula_picker_close"), Sense::click());
        if xr.hovered() {
            ui.painter().rect_filled(x, 3.0, t.hover);
        }
        crate::icons::paint(ui.painter(), x.shrink(4.0), "close", t.icon, t.icon);
        if xr.on_hover_text(tl!("Hide until the caret leaves this block")).clicked() {
            close = true;
        }
        let body = Rect::from_min_max(pos2(rect.min.x, title.max.y), rect.max).shrink(6.0);
        let cats = Rect::from_min_max(body.min, pos2(body.min.x + CATEGORIES_W, body.max.y));
        ui.painter().line_segment([pos2(cats.max.x + 3.0, cats.min.y), pos2(cats.max.x + 3.0, cats.max.y)], Stroke::new(1.0, t.border));
        // Categories.
        let row = (cats.height() / PICKER_CATEGORIES.len() as f32).min(21.0);
        for (i, name) in PICKER_CATEGORIES.iter().enumerate() {
            let r = Rect::from_min_size(pos2(cats.min.x, cats.min.y + i as f32 * row), vec2(cats.width(), row));
            let resp = ui.interact(r, Id::unique(("formula_picker_cat", i)), Sense::click());
            let on = i == category;
            if on || resp.hovered() {
                ui.painter().rect_filled(r, 3.0, if on { t.selection } else { t.hover });
            }
            ui.painter().text(pos2(r.min.x + 6.0, r.center().y), egui::Align2::LEFT_CENTER, tl!(name), regular(11.5), t.text);
            if resp.clicked() {
                category = i;
            }
        }
        // Its entries.
        let items = Rect::from_min_max(pos2(cats.max.x + 8.0, body.min.y), body.max);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(items).layout(Layout::top_down(Align::Min)));
        egui::ScrollArea::vertical().id_salt("formula_picker_items").max_height(items.height()).show(&mut child, |ui| {
            ui.set_width(items.width() - 8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for (label, template, tip) in entries(app, PICKER_CATEGORIES.get(category).copied().unwrap_or_default()) {
                    let b = ui.add(egui::Button::new(egui::RichText::new(&label).font(regular(12.5))).min_size(vec2(44.0, 24.0)));
                    if b.on_hover_text(tip).clicked() {
                        insert = Some(template);
                    }
                }
            });
        });
    });
    ctx.data_mut(|d| d.insert_temp(category_id(), category));
    if close {
        ctx.data_mut(|d| d.insert_temp(dismissed_id(), first));
    }
    if let Some(linear) = insert {
        let _ = app.run("equation.insertStructure", json!({"linear": linear}));
        app.canvas.want_focus = true;
    }
}

/// A category's entries: (what the button shows, the linear text it inserts, its tooltip). "Your
/// Functions" lists the document's functions after its template.
pub(crate) fn entries(app: &WordApp, category: &str) -> Vec<(String, String, String)> {
    let s = &app.session;
    // With a decimal comma arguments are split by `;`; with a decimal point, by `,`.
    let comma = picker_template(s, ";") == ";";
    let example = |e: &str| if comma { e.replace('.', ",") } else { e.replace(';', ",") };
    let mut out: Vec<(String, String, String)> =
        PICKER.iter().filter(|i| i.category == category).map(|i| (i.label.to_string(), picker_template(s, i.template), example(i.example))).collect();
    if category == "Your Functions" {
        let sep = if comma { "; " } else { ", " };
        for (name, params) in s.formula_functions() {
            let slots = vec!["⬚"; params.len()].join(sep.trim());
            out.push((format!("{name}({})", params.join(sep)), format!("{name}({slots})"), tl!("Defined in this document").to_string()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picker_stands_right_of_the_line_and_inside_the_view() {
        let view = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 700.0));
        let line = Rect::from_min_size(pos2(100.0, 200.0), vec2(80.0, 20.0));
        let r = placement(line, view).unwrap();
        assert_eq!(r.min, pos2(180.0 + GAP, 200.0));
        // Near the right and bottom edges it moves in.
        let late = Rect::from_min_size(pos2(900.0, 650.0), vec2(80.0, 20.0));
        assert!(view.contains_rect(placement(late, view).unwrap()));
        assert!(placement(line, Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 100.0))).is_none());
    }

    #[test]
    fn every_category_offers_entries_and_your_functions_lists_the_documents() {
        let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), crate::Services::default());
        for c in PICKER_CATEGORIES.iter().filter(|c| **c != "Your Functions") {
            assert!(!entries(&app, c).is_empty(), "{c}");
        }
        app.run("insert.formula", serde_json::json!({})).unwrap();
        app.run("equation.type", serde_json::json!({"text": "f(x):=2x"})).unwrap();
        app.run("equation.enter", serde_json::json!({})).unwrap();
        let mine = entries(&app, "Your Functions");
        assert!(mine.iter().any(|(label, template, _)| label == "f(x)" && template == "f(⬚)"), "{mine:?}");
    }
}
