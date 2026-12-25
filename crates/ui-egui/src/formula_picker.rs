//! The picker beside the formula being edited (Insert › Formula), in two tabs. **Functions**: the
//! functions, constants and structures formulas calculate, by category (categories on the left,
//! their entries on the right); a click inserts the entry at the caret with empty slots to fill in
//! (`equation.insertStructure`), hovering shows an example. **Units**: the units formulas know, by
//! category (`formula.insertUnit`), and, for a formula that shows a result with a unit, the units
//! its result can be shown in (`formula.resultUnit`); with the caret in the result, the picker
//! opens there. **Result**: how many decimals and which notation the formula being edited
//! writes its result with (`formula.format`), or the document's (Formula pane › Settings). It shows while the caret is in a formula block, beside the line being edited, and
//! ✕ puts it away until the caret leaves the block.

use egui::{Align, Area, CornerRadius, Id, Layout, Order, Rect, Sense, Stroke, Vec2, pos2, vec2};
use serde_json::json;
use wordcraft_engine::cmd::equation::formula::{PICKER, PICKER_CATEGORIES, PICKER_UNITS, picker_template};

use crate::WordApp;
use crate::i18n::fmt;
use crate::theme::{Tokens, regular, semibold};
use wordcraft_doc::math::Notation;

/// The picker's size, in points.
const SIZE: Vec2 = vec2(380.0, 352.0);
/// The width of the category list.
const CATEGORIES_W: f32 = 150.0;
/// Room between the formula and the picker.
const GAP: f32 = 14.0;

fn category_id(app: &WordApp) -> Id {
    app.window_id("formula_picker_category")
}

fn tab_id(app: &WordApp) -> Id {
    app.window_id("formula_picker_tab")
}

/// The Units tab's category for the result's unit, listed first when the formula shows a result
/// with a unit.
const RESULT_UNIT: &str = "Result Unit";

/// What a click in the picker does.
enum Pick {
    Structure(String),
    Unit(String),
    ResultUnit(String),
    Format(serde_json::Value),
}

/// The tabs' categories: the Functions tab's, or the Units tab's (with "Result Unit" first when
/// the formula shows a result with a unit).
/// The tabs: Functions, Units, Result.
const FUNCTIONS: u8 = 0;
const UNITS: u8 = 1;
const RESULT: u8 = 2;

/// The Result tab's categories.
const RESULT_CATEGORIES: [&str; 2] = ["Decimals", "Notation"];

fn categories(app: &WordApp, tab: u8) -> Vec<&'static str> {
    match tab {
        FUNCTIONS => return PICKER_CATEGORIES.to_vec(),
        RESULT => return RESULT_CATEGORIES.to_vec(),
        _ => {}
    }
    let mut out: Vec<&'static str> = Vec::new();
    if app.session.formula_result_units().is_some() {
        out.push(RESULT_UNIT);
    }
    out.extend(PICKER_UNITS.iter().map(|(c, _)| *c));
    out
}

/// Where the window remembers the block its picker was put away for. It is the window's own:
/// kept once for all windows, a window whose caret is outside a formula forgot it on every frame,
/// so with a second document open the picker came back as soon as it was closed.
fn dismissed_id(app: &WordApp) -> Id {
    app.window_id("formula_picker_dismissed")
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
    // The agent is writing the formulas: the picker is for a person's hand.
    if crate::agent::working_here(app) {
        return;
    }
    let block = app.session.formula_block();
    let Some(first) = block.first().cloned() else {
        // Out of a block: the next block shows the picker again.
        ctx.data_mut(|d| d.remove::<wordcraft_doc::Pos>(dismissed_id(app)));
        return;
    };
    if ctx.data(|d| d.get_temp::<wordcraft_doc::Pos>(dismissed_id(app))).as_ref() == Some(&first) {
        return;
    }
    if !line.is_positive() {
        return;
    }
    let Some(rect) = placement(line, viewport) else { return };
    let t = Tokens::get(ctx);
    // With the caret in a result with a unit, the picker offers the result's units.
    let in_result = app.session.formula_caret_in_result() && app.session.formula_result_units().is_some();
    let was_in_result = ctx.data(|d| d.get_temp::<bool>(app.window_id("formula_picker_in_result"))).unwrap_or(false);
    let (mut tab, mut category) =
        ctx.data(|d| (d.get_temp::<u8>(tab_id(app)).unwrap_or(FUNCTIONS).min(RESULT), d.get_temp::<String>(category_id(app))));
    if in_result && !was_in_result {
        tab = UNITS;
        category = Some(RESULT_UNIT.to_string());
    }
    ctx.data_mut(|d| d.insert_temp(app.window_id("formula_picker_in_result"), in_result));
    let cats = categories(app, tab);
    let mut current = category.as_deref().and_then(|c| cats.iter().position(|x| *x == c)).unwrap_or(0);
    let mut pick: Option<Pick> = None;
    let mut close = false;
    // Above the document, below menus and tooltips, like the mini toolbar.
    Area::new(Id::unique("formula_picker")).order(Order::Middle).interactable(true).fixed_pos(rect.min).show(ctx, |ui| {
        let painter = ui.painter();
        painter.rect_filled(rect.translate(vec2(0.0, 2.0)), CornerRadius::same(6), t.page_shadow);
        painter.rect_filled(rect, CornerRadius::same(6), t.menu);
        painter.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, t.border_strong), egui::StrokeKind::Inside);
        // The tabs and ✕.
        let title = Rect::from_min_size(rect.min, vec2(rect.width(), 28.0));
        let mut x0 = title.min.x + 6.0;
        for (k, label) in [tl!("Functions"), tl!("Units"), tl!("Result")].into_iter().enumerate() {
            let k = k as u8;
            let w = ui.painter().layout_no_wrap(label.to_string(), semibold(12.0), t.text).size().x + 16.0;
            let r = Rect::from_min_size(pos2(x0, title.min.y + 4.0), vec2(w, 20.0));
            let resp = ui.interact(r, Id::unique(("formula_picker_tab", k)), Sense::click());
            let on = tab == k;
            if on || resp.hovered() {
                ui.painter().rect_filled(r, 3.0, if on { t.selection } else { t.hover });
            }
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, label, semibold(12.0), t.text);
            if resp.clicked() && !on {
                tab = k;
                current = 0;
            }
            x0 = r.max.x + 4.0;
        }
        let x = Rect::from_center_size(pos2(title.max.x - 14.0, title.center().y), vec2(18.0, 18.0));
        let xr = ui.interact(x, Id::unique("formula_picker_close"), Sense::click());
        if xr.hovered() {
            ui.painter().rect_filled(x, 3.0, t.hover);
        }
        crate::icons::paint(ui.painter(), x.shrink(4.0), "close", t.icon, t.icon);
        if xr.on_hover_text(tl!("Hide until the caret leaves this block")).clicked() {
            close = true;
        }
        let cats = categories(app, tab);
        let body = Rect::from_min_max(pos2(rect.min.x, title.max.y), rect.max).shrink(6.0);
        let list = Rect::from_min_max(body.min, pos2(body.min.x + CATEGORIES_W, body.max.y));
        ui.painter().line_segment([pos2(list.max.x + 3.0, list.min.y), pos2(list.max.x + 3.0, list.max.y)], Stroke::new(1.0, t.border));
        // Categories.
        let row = (list.height() / cats.len().max(1) as f32).min(21.0);
        current = current.min(cats.len().saturating_sub(1));
        for (i, name) in cats.iter().enumerate() {
            let r = Rect::from_min_size(pos2(list.min.x, list.min.y + i as f32 * row), vec2(list.width(), row));
            let resp = ui.interact(r, Id::unique(("formula_picker_cat", tab, i)), Sense::click());
            let on = i == current;
            if on || resp.hovered() {
                ui.painter().rect_filled(r, 3.0, if on { t.selection } else { t.hover });
            }
            ui.painter().text(pos2(r.min.x + 6.0, r.center().y), egui::Align2::LEFT_CENTER, tl!(name), regular(11.5), t.text);
            if resp.clicked() {
                current = i;
            }
        }
        // Its entries.
        let category = cats.get(current).copied().unwrap_or_default();
        let items = Rect::from_min_max(pos2(list.max.x + 8.0, body.min.y), body.max);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(items).layout(Layout::top_down(Align::Min)));
        egui::ScrollArea::vertical().id_salt(("formula_picker_items", tab)).max_height(items.height()).show(&mut child, |ui| {
            ui.set_width(items.width() - 8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for (label, action, tip, on) in tab_entries(app, tab, category) {
                    let b = ui.add(egui::Button::new(egui::RichText::new(&label).font(regular(12.5))).selected(on).min_size(vec2(44.0, 24.0)));
                    let b = if tip.is_empty() { b } else { b.on_hover_text(tip) };
                    if b.clicked() {
                        pick = Some(action);
                    }
                }
            });
        });
        ctx.data_mut(|d| d.insert_temp(category_id(app), category.to_string()));
    });
    ctx.data_mut(|d| d.insert_temp(tab_id(app), tab));
    if close {
        ctx.data_mut(|d| d.insert_temp(dismissed_id(app), first));
    }
    if let Some(pick) = pick {
        let _ = match pick {
            Pick::Structure(linear) => app.run("equation.insertStructure", json!({"linear": linear})),
            Pick::Unit(unit) => app.run("formula.insertUnit", json!({"unit": unit})),
            Pick::ResultUnit(unit) => app.run("formula.resultUnit", json!({"unit": unit})),
            Pick::Format(params) => app.run("formula.format", params),
        };
        app.canvas.want_focus = true;
    }
}

/// A tab's entries in `category`: (label, what a click does, tooltip, shown as chosen).
fn tab_entries(app: &WordApp, tab: u8, category: &str) -> Vec<(String, Pick, String, bool)> {
    if tab == RESULT {
        return result_entries(app, category);
    }
    if tab == FUNCTIONS {
        return entries(app, category).into_iter().map(|(label, template, tip)| (label, Pick::Structure(template), tip, false)).collect();
    }
    if category == RESULT_UNIT {
        let Some((shown, chosen, choices)) = app.session.formula_result_units() else { return Vec::new() };
        let mut out =
            vec![(tl!("Automatic").to_string(), Pick::ResultUnit("auto".into()), tl!("The unit the formula works out").to_string(), !chosen)];
        out.extend(choices.into_iter().map(|u| {
            let on = chosen && u == shown;
            (u.clone(), Pick::ResultUnit(u), String::new(), on)
        }));
        return out;
    }
    PICKER_UNITS
        .iter()
        .filter(|(c, _)| *c == category)
        .flat_map(|(_, units)| units.iter())
        .map(|u| ((*u).to_string(), Pick::Unit((*u).to_string()), String::new(), false))
        .collect()
}

/// The Result tab's entries: the document's setting, then the formula's own choices.
fn result_entries(app: &WordApp, category: &str) -> Vec<(String, Pick, String, bool)> {
    let doc = app.session.formula_settings();
    let own = app.session.formula_format().unwrap_or_default();
    let follow = tl!("Follow the document's formula settings (Formula pane › Settings)").to_string();
    if category == "Decimals" {
        let mut out = vec![(
            fmt(tl!("Document ({n})"), &[("n", &doc.digits.to_string())]),
            Pick::Format(json!({"digits": null})),
            follow,
            own.digits.is_none(),
        )];
        out.extend((0u8..=6).chain([8, 10, 15]).map(|d| (d.to_string(), Pick::Format(json!({"digits": d})), String::new(), own.digits == Some(d))));
        return out;
    }
    let name = |n: Notation| match n {
        Notation::Auto => tl!("Automatic"),
        Notation::Scientific => tl!("Scientific"),
        Notation::Engineering => tl!("Engineering"),
    };
    let tip = |n: Notation| match n {
        Notation::Auto => "12500 · 1,5·10⁻⁴",
        Notation::Scientific => "1,25·10⁴",
        Notation::Engineering => "12,5·10³",
    };
    let mut out =
        vec![(fmt(tl!("Document ({n})"), &[("n", name(doc.notation))]), Pick::Format(json!({"notation": null})), follow, own.notation.is_none())];
    for (n, key) in [(Notation::Auto, "auto"), (Notation::Scientific, "scientific"), (Notation::Engineering, "engineering")] {
        out.push((name(n).to_string(), Pick::Format(json!({"notation": key})), tip(n).to_string(), own.notation == Some(n)));
    }
    out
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

/// For tests: put the picker away for the block the caret is in, as its close button does, and
/// say for which block the window being shown has it put away.
#[cfg(test)]
pub(crate) fn put_away_for_tests(app: &mut WordApp, ctx: &egui::Context) -> Option<wordcraft_doc::Pos> {
    let first = app.session.formula_block().first().cloned()?;
    ctx.data_mut(|d| d.insert_temp(dismissed_id(app), first.clone()));
    Some(first)
}

#[cfg(test)]
pub(crate) fn put_away_in_tests(app: &WordApp, ctx: &egui::Context) -> Option<wordcraft_doc::Pos> {
    ctx.data(|d| d.get_temp::<wordcraft_doc::Pos>(dismissed_id(app)))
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
