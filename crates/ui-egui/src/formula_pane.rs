//! The Formula pane (View › Show › Formula Pane): the document's formula blocks and the variables
//! they define. It opens while the caret is in a formula block and closes when the caret leaves;
//! View › Show › Formula Pane keeps it open. Closing it while it opened by itself hides it until
//! the caret leaves the block.

use egui::{RichText, Ui};
use serde_json::json;
use wordcraft_doc::Pos;
use wordcraft_doc::math::Notation;
use wordcraft_engine::cmd::equation::formula::{FormulaOverview, FormulaVariable, OverviewLine};

use crate::WordApp;
use crate::i18n::fmt;
use crate::theme::{Tokens, regular, semibold};

/// The pane's tabs.
const TABS: [(&str, &str); 3] = [("blocks", "Blocks"), ("variables", "Variables"), ("settings", "Settings")];

fn tab_id() -> egui::Id {
    egui::Id::unique("formula_pane_tab")
}

/// The first line of the formula block the caret is in, if it is in one.
fn block_start(app: &WordApp) -> Option<Pos> {
    app.session.formula_block().into_iter().next()
}

/// Whether the pane shows: kept open, or opened by the block the caret is in and not closed for it.
/// A block the agent is writing in does not open it (`agent::working_here`).
pub(crate) fn shown(app: &WordApp) -> bool {
    app.session.view.formula_pane
        || (!crate::agent::working_here(app) && block_start(app).is_some_and(|b| app.canvas.formula_pane_closed_for.as_ref() != Some(&b)))
}

/// Forgets the block the pane was closed for once the caret has left it, so the next block opens
/// the pane again. Called every frame.
pub(crate) fn track(app: &mut WordApp) {
    if app.canvas.formula_pane_closed_for.is_some() && block_start(app) != app.canvas.formula_pane_closed_for {
        app.canvas.formula_pane_closed_for = None;
    }
}

/// The pane's ✕: no longer kept open, and hidden until the caret leaves the block it is in.
pub(crate) fn close(app: &mut WordApp) {
    let _ = app.run("view.formulaPane", json!({"value": false}));
    app.canvas.formula_pane_closed_for = block_start(app);
}

/// The Settings tab: how the document's formulas write their results (`formula.settings`). A
/// formula can write its own way (the picker's Result tab).
fn settings(app: &mut WordApp, ui: &mut Ui) {
    let f = app.session.formula_settings();
    let mut change: Option<serde_json::Value> = None;
    egui::Grid::new("formula_settings").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
        ui.label(tl!("Decimals"));
        let mut digits = f.digits;
        if ui
            .add(egui::DragValue::new(&mut digits).range(0..=15))
            .on_hover_text(tl!("Most digits after the decimal separator; trailing zeros are dropped"))
            .changed()
        {
            change = Some(json!({"digits": digits}));
        }
        ui.end_row();
        ui.label(tl!("Large numbers"));
        let name = |n: Notation| match n {
            Notation::Auto => tl!("Automatic"),
            Notation::Scientific => tl!("Scientific"),
            Notation::Engineering => tl!("Engineering"),
        };
        craft_ui::ComboBox::from_id_salt("formula_notation").selected_text(name(f.notation)).show_ui(ui, |ui| {
            for (n, key) in [(Notation::Auto, "auto"), (Notation::Scientific, "scientific"), (Notation::Engineering, "engineering")] {
                if ui.selectable_label(f.notation == n, name(n)).clicked() && f.notation != n {
                    change = Some(json!({"notation": key}));
                }
            }
        });
        ui.end_row();
        ui.label(tl!("Thousands"));
        let mut t = f.thousands;
        if ui.checkbox(&mut t, tl!("Group thousands")).changed() {
            change = Some(json!({"thousands": t}));
        }
        ui.end_row();
    });
    ui.add_space(8.0);
    ui.label(
        RichText::new(tl!("For every formula in this document. One formula can write its result its own way from the Result tab beside it.")).weak(),
    );
    if let Some(change) = change {
        let _ = app.run("formula.settings", change);
    }
}

/// The block's heading: its number and the page it starts on.
fn block_label(app: &mut WordApp, n: usize, first: &OverviewLine) -> String {
    let layout = app.session.layout();
    let page = layout.page_of(&first.at).and_then(|i| layout.pages.get(i)).map(|p| p.number.to_string());
    match page {
        Some(page) => fmt(tl!("Block {n} · p. {page}"), &[("n", &(n + 1).to_string()), ("page", &page)]),
        None => fmt(tl!("Block {n}"), &[("n", &(n + 1).to_string())]),
    }
}

pub fn body(app: &mut WordApp, ui: &mut Ui) {
    let mut tab = ui.data(|d| d.get_temp::<usize>(tab_id())).unwrap_or(0).min(TABS.len() - 1);
    ui.horizontal(|ui| {
        for (i, (_, label)) in TABS.iter().enumerate() {
            if ui.selectable_label(tab == i, tl!(label)).clicked() {
                tab = i;
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(tab_id(), tab));
    ui.separator();
    if tab == 2 {
        settings(app, ui);
        return;
    }
    let overview = app.session.formula_overview();
    if overview.blocks.is_empty() {
        ui.label(RichText::new(tl!("This document has no formulas yet. Insert › Formula adds one.")).weak());
        return;
    }
    let mut goto: Option<usize> = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if tab == 0 {
            blocks(app, ui, &overview, &mut goto);
        } else {
            variables(app, ui, &overview, &mut goto);
        }
    });
    if let Some(line) = goto {
        let _ = app.run("formula.goto", json!({"line": line}));
        app.canvas.want_focus = true;
    }
}

fn blocks(app: &mut WordApp, ui: &mut Ui, o: &FormulaOverview, goto: &mut Option<usize>) {
    let t = Tokens::get(ui.ctx());
    let current = block_start(app);
    for (n, block) in o.blocks.iter().enumerate() {
        let Some(first) = block.first() else { continue };
        let label = block_label(app, n, first);
        let here = current.as_ref() == Some(&first.at);
        let frame = egui::Frame::new()
            .fill(if here { t.selection } else { egui::Color32::TRANSPARENT })
            .corner_radius(4)
            .inner_margin(egui::Margin::symmetric(6, 4));
        let shown = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(label).font(semibold(12.0)).color(t.text));
            for line in block {
                let (color, tip) = match &line.issue {
                    Some(i) => (if i.warning { t.orange } else { t.red }, Some(i.message.clone())),
                    None => (t.text, None),
                };
                let font = regular(12.5);
                let text = drawable(&line.text, |c| ui.fonts_mut(|f| f.has_glyph(&font, c)));
                let r = ui.add(egui::Label::new(RichText::new(text).font(font).color(color)).sense(egui::Sense::click()).truncate());
                let r = match tip {
                    Some(tip) => r.on_hover_text(tip),
                    None => r,
                };
                if r.clicked() {
                    *goto = Some(line.line);
                }
            }
        });
        let r = ui.interact(shown.response.rect, egui::Id::unique(("formula_pane_block", n)), egui::Sense::click());
        if r.clicked() && goto.is_none() {
            *goto = Some(first.line);
        }
        ui.add_space(4.0);
    }
}

/// A number and its unit (`2.5 kN/m`); the number alone without one.
fn with_unit(number: String, unit: &str) -> String {
    if unit.is_empty() { number } else { format!("{number} {unit}") }
}

/// `text` with each character the interface font can't draw shown as `?` (a formula may hold
/// math symbols the interface font lacks; a missing glyph would draw a box).
fn drawable(text: &str, mut has: impl FnMut(char) -> bool) -> String {
    text.chars().map(|c| if c.is_whitespace() || has(c) { c } else { '?' }).collect()
}

/// What to say under a variable: where it is defined, how often it is read, and what may be wrong.
fn notes(app: &mut WordApp, v: &FormulaVariable) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let several = v.definitions.len() > 1;
    for d in &v.definitions {
        let mut text = fmt(if d.solved { tl!("Solved in block {n}") } else { tl!("Defined in block {n}") }, &[("n", &(d.block + 1).to_string())]);
        if several {
            let value = d.value.map_or_else(|| tl!("error").to_string(), |x| with_unit(app.session.formula_number(x), &d.unit));
            text = format!("{text}: {value}");
        }
        out.push((text, false));
    }
    if v.uses == 0 {
        out.push((tl!("Not used").to_string(), true));
    } else {
        out.push((crate::i18n::tn(v.uses as u64, "Used in {n} line", "Used in {n} lines"), false));
    }
    if v.used_before_defined {
        out.push((tl!("Used above its definition").to_string(), true));
    }
    let values: Vec<(Option<f64>, &str)> = v.definitions.iter().map(|d| (d.value, d.unit.as_str())).collect();
    if values.windows(2).any(|w| w[0] != w[1]) {
        out.push((tl!("Defined again with another value").to_string(), true));
    }
    out
}

fn variables(app: &mut WordApp, ui: &mut Ui, o: &FormulaOverview, goto: &mut Option<usize>) {
    let t = Tokens::get(ui.ctx());
    let qid = egui::Id::unique("formula_pane_search");
    let mut q = ui.data(|d| d.get_temp::<String>(qid)).unwrap_or_default();
    if ui.add(egui::TextEdit::singleline(&mut q).hint_text(tl!("Search variables")).desired_width(f32::INFINITY)).changed() {
        ui.data_mut(|d| d.insert_temp(qid, q.clone()));
    }
    ui.add_space(4.0);
    let needle = q.trim().to_lowercase();
    let mut any = false;
    for v in o.variables.iter().filter(|v| needle.is_empty() || v.name.to_lowercase().contains(&needle)) {
        any = true;
        let value = v
            .definitions
            .last()
            .and_then(|d| d.value.map(|x| with_unit(app.session.formula_number(x), &d.unit)))
            .unwrap_or_else(|| tl!("error").to_string());
        let notes = notes(app, v);
        let frame = egui::Frame::new().inner_margin(egui::Margin::symmetric(6, 3));
        let shown = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(&v.name).font(semibold(13.0)).italics().color(t.text));
                ui.label(RichText::new(format!("= {value}")).font(regular(12.5)).color(t.text));
            });
            for (note, flag) in notes {
                ui.label(RichText::new(note).font(regular(11.5)).color(if flag { t.orange } else { t.text_dim }));
            }
        });
        let r = ui.interact(shown.response.rect, egui::Id::unique(("formula_pane_var", v.name.as_str())), egui::Sense::click());
        if r.hovered() {
            ui.painter().rect_stroke(shown.response.rect, 4.0, egui::Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
        }
        if r.on_hover_text(tl!("Go to its definition")).clicked()
            && let Some(d) = v.definitions.first()
        {
            *goto = Some(d.line);
        }
        ui.separator();
    }
    if !any {
        ui.label(RichText::new(tl!("No variables")).weak());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panes::Pane;

    fn app() -> WordApp {
        WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), crate::Services::default())
    }

    fn formula_open(app: &WordApp) -> bool {
        crate::panes::open(app).contains(&Pane::Formula)
    }

    #[test]
    fn the_pane_opens_in_a_block_and_closes_out_of_it() {
        let mut a = app();
        assert!(!formula_open(&a), "a document without formulas has no Formula pane");
        a.run("insert.formula", json!({})).unwrap();
        assert!(formula_open(&a));
        a.run("equation.type", json!({"text": "x:=1"})).unwrap();
        a.run("equation.enter", json!({})).unwrap();
        a.run("equation.enter", json!({})).unwrap();
        track(&mut a);
        assert!(!formula_open(&a), "out of the block");
    }

    #[test]
    fn closing_hides_it_until_the_caret_leaves_the_block() {
        let mut a = app();
        a.run("insert.formula", json!({})).unwrap();
        a.run("equation.type", json!({"text": "x:=1"})).unwrap();
        close(&mut a);
        track(&mut a);
        assert!(!formula_open(&a), "closed for this block");
        a.run("equation.enter", json!({})).unwrap();
        a.run("equation.enter", json!({})).unwrap();
        track(&mut a);
        a.run("formula.goto", json!({"line": 0})).unwrap();
        track(&mut a);
        assert!(formula_open(&a), "back in a block after leaving it");
    }

    #[test]
    fn characters_the_interface_font_lacks_are_not_drawn() {
        assert_eq!(drawable("∫ x dx = 2", |c| c != '∫'), "? x dx = 2");
    }

    #[test]
    fn view_formula_pane_keeps_it_open() {
        let mut a = app();
        a.run("view.formulaPane", json!({"value": true})).unwrap();
        assert!(formula_open(&a), "kept open with no formula");
        close(&mut a);
        assert!(!a.session.view.formula_pane && !formula_open(&a));
    }
}
