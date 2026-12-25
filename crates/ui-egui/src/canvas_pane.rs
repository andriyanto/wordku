//! The Canvas pane (View › Show › Canvas Pane): the document's canvases by their captions
//! ("Gambar 2 – Denah"), the shapes on the selected one, and its paper. It opens while a canvas
//! (or a shape on one) is selected and closes when the selection leaves it; View › Show › Canvas
//! Pane keeps it open. Closing it while it opened by itself hides it until another canvas is
//! selected.

use egui::{RichText, Ui};
use serde_json::json;
use wordcraft_doc::Pos;
use wordcraft_doc::connector::{LabelPos, ShapeExtra};
use wordcraft_doc::para::{GroupChild, InlineObject, ShapeKind};
use wordcraft_engine::cmd::canvas::{canvases, is_label, picked_members, selected_paper};

use crate::WordApp;
use crate::i18n::fmt;
use crate::theme::{Tokens, regular, semibold};

/// The pane's tabs.
const TABS: [&str; 3] = ["Canvases", "Shapes", "Grid"];

fn tab_id() -> egui::Id {
    egui::Id::unique("canvas_pane_tab")
}

/// The selected canvas, if one is.
fn selected(app: &WordApp) -> Option<Pos> {
    selected_paper(&app.session).map(|(p, _, _)| p)
}

/// Whether the pane shows: kept open, or opened by the selected canvas and not closed for it.
/// A canvas the agent is drawing in does not open it (`agent::working_here`).
pub(crate) fn shown(app: &WordApp) -> bool {
    app.session.view.canvas_pane
        || (!crate::agent::working_here(app) && selected(app).is_some_and(|c| app.canvas.canvas_pane_closed_for.as_ref() != Some(&c)))
}

/// Forgets the canvas the pane was closed for once it is no longer selected. Called every frame.
pub(crate) fn track(app: &mut WordApp) {
    if app.canvas.canvas_pane_closed_for.is_some() && selected(app) != app.canvas.canvas_pane_closed_for {
        app.canvas.canvas_pane_closed_for = None;
    }
}

/// The pane's ✕: no longer kept open, and hidden until another canvas is selected.
pub(crate) fn close(app: &mut WordApp) {
    let _ = app.run("view.canvasPane", json!({"value": false}));
    app.canvas.canvas_pane_closed_for = selected(app);
}

pub fn body(app: &mut WordApp, ui: &mut Ui) {
    let mut tab = ui.data(|d| d.get_temp::<usize>(tab_id())).unwrap_or(0).min(TABS.len() - 1);
    ui.horizontal(|ui| {
        for (i, label) in TABS.iter().enumerate() {
            if ui.selectable_label(tab == i, tl!(label)).clicked() {
                tab = i;
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(tab_id(), tab));
    ui.separator();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width());
        match tab {
            0 => list(app, ui),
            1 => shapes(app, ui),
            _ => grid(app, ui),
        }
    });
}

/// Canvases: each by its caption and the page it is on; a click selects it.
fn list(app: &mut WordApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let all = canvases(&app.session);
    if all.is_empty() {
        ui.label(RichText::new(tl!("This document has no canvases yet. Insert › Canvas adds one.")).weak());
        return;
    }
    let here = selected(app);
    let mut goto = None;
    for (i, c) in all.iter().enumerate() {
        let layout = app.session.layout();
        let page = layout.page_of(&c.at).and_then(|p| layout.pages.get(p)).map(|p| p.number.to_string());
        let name = if c.name.is_empty() { fmt(tl!("Canvas {n}"), &[("n", &(i + 1).to_string())]) } else { c.name.clone() };
        let frame = egui::Frame::new()
            .fill(if here.as_ref() == Some(&c.at) { t.selection } else { egui::Color32::TRANSPARENT })
            .corner_radius(4)
            .inner_margin(egui::Margin::symmetric(6, 4));
        let r = frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(name).font(semibold(12.5)).color(t.text));
                if let Some(page) = page {
                    ui.label(RichText::new(fmt(tl!("Page {page}"), &[("page", &page)])).font(regular(11.5)).color(t.text_dim));
                }
            })
            .response
            .interact(egui::Sense::click());
        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            goto = Some(i);
        }
    }
    if let Some(i) = goto {
        let _ = app.run("canvas.goto", json!({"index": i}));
    }
}

/// What a member of a canvas is called in the list.
fn member_name(c: &GroupChild) -> String {
    let InlineObject::Shape { kind, extra, .. } = &c.obj else {
        return tl!("Picture").into();
    };
    let ShapeExtra { symbol, dimension, .. } = extra;
    if let Some(code) = symbol.map(|k| k.code()) {
        let name = crate::ribbon::canvas::SYMBOL_GROUPS
            .iter()
            .chain(crate::ribbon::canvas::ELECTRICAL_GROUPS.iter())
            .flat_map(|(_, list)| list.iter())
            .find(|(c, _)| *c == code)
            .map(|(_, n)| *n);
        return tl!(name.unwrap_or("Symbol")).into();
    }
    if dimension.is_some() {
        return tl!("Dimension").into();
    }
    tl!(match kind {
        ShapeKind::TextBox => "Text Box",
        ShapeKind::Line | ShapeKind::StraightConnector => "Line",
        ShapeKind::ElbowConnector | ShapeKind::CurvedConnector => "Connector",
        ShapeKind::Rectangle | ShapeKind::RoundedRectangle => "Rectangle",
        ShapeKind::Ellipse => "Oval",
        ShapeKind::Triangle | ShapeKind::RightTriangle => "Triangle",
        ShapeKind::Diamond => "Diamond",
        ShapeKind::Arrow | ShapeKind::ArrowLeft | ShapeKind::ArrowUp | ShapeKind::ArrowDown => "Block Arrow",
        ShapeKind::Freeform => "Freeform",
        _ => "Shape",
    })
    .into()
}

/// Shapes: the members of the selected canvas (not labels), each with its label; a click picks
/// it, Shift+click picks it too.
fn shapes(app: &mut WordApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let Some((_, InlineObject::Group { children, .. }, _)) = selected_paper(&app.session) else {
        ui.label(RichText::new(tl!("Select a canvas to see its shapes.")).weak());
        return;
    };
    let children = children.clone();
    if children.is_empty() {
        ui.label(RichText::new(tl!("No shapes on this canvas yet. Draw them from the Canvas tab.")).weak());
        return;
    }
    // Each shape's label text.
    let labels: Vec<(u32, String, LabelPos)> = children
        .iter()
        .filter_map(|c| {
            let (id, pos) = is_label(c)?;
            let InlineObject::Shape { story: Some(story), .. } = &c.obj else { return None };
            let text = app.session.doc.plain_text(wordcraft_doc::StoryRef::Part(*story)).trim().to_string();
            Some((id, text, pos))
        })
        .collect();
    let picked = picked_members(&app.session);
    let mut pick = None;
    for (i, c) in children.iter().enumerate() {
        if is_label(c).is_some() {
            continue;
        }
        let id = match &c.obj {
            InlineObject::Shape { extra, .. } => extra.id,
            _ => 0,
        };
        let label = labels.iter().find(|(l, ..)| id != 0 && *l == id).map(|(_, text, _)| text.clone()).filter(|t| !t.is_empty());
        let frame = egui::Frame::new()
            .fill(if picked.contains(&i) { t.selection } else { egui::Color32::TRANSPARENT })
            .corner_radius(4)
            .inner_margin(egui::Margin::symmetric(6, 3));
        let r = frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(member_name(c)).font(regular(12.5)).color(t.text));
                    if let Some(label) = label {
                        ui.label(RichText::new(format!("“{label}”")).font(regular(12.0)).color(t.text_dim));
                    }
                });
            })
            .response
            .interact(egui::Sense::click());
        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            pick = Some((i, ui.input(|i| i.modifiers.shift)));
        }
    }
    if let Some((i, add)) = pick {
        let _ = app.run("select.member", json!({"index": i, "add": add && !picked.is_empty()}));
    }
    ui.add_space(6.0);
    ui.label(RichText::new(tl!("Shift+click picks more shapes for Canvas › Arrange.")).weak());
}

/// Grid: the selected canvas's paper and snap points.
fn grid(app: &mut WordApp, ui: &mut Ui) {
    let Some((_, _, g)) = selected_paper(&app.session) else {
        ui.label(RichText::new(tl!("Select a canvas to set its paper.")).weak());
        return;
    };
    let mut change = None;
    egui::Grid::new("canvas_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
        ui.label(tl!("Paper"));
        let mut show = g.show;
        if ui.checkbox(&mut show, tl!("Show millimetre paper")).changed() {
            change = Some(json!({"show": show}));
        }
        ui.end_row();
        ui.label(tl!("Grid step"));
        craft_ui::ComboBox::from_id_salt("canvas_grid_step").selected_text(format!("{} mm", g.step_mm())).show_ui(ui, |ui| {
            for s in [0.5f32, 1.0, 2.0, 5.0, 10.0] {
                if ui.selectable_label((g.step_mm() - s).abs() < 1e-3, format!("{s} mm")).clicked() {
                    change = Some(json!({"step": s}));
                }
            }
        });
        ui.end_row();
        ui.label(tl!("Snap"));
        let mut snap = g.snap;
        if ui.checkbox(&mut snap, tl!("Snap to the points")).changed() {
            change = Some(json!({"snap": snap}));
        }
        ui.end_row();
        ui.label(tl!("Snap every"));
        craft_ui::ComboBox::from_id_salt("canvas_snap_step").selected_text(format!("{} mm", g.snap_mm())).show_ui(ui, |ui| {
            for s in [1.0f32, 5.0, 10.0] {
                if ui.selectable_label((g.snap_mm() - s).abs() < 1e-3, format!("{s} mm")).clicked() {
                    change = Some(json!({"snapStep": s}));
                }
            }
        });
        ui.end_row();
    });
    ui.add_space(8.0);
    ui.label(
        RichText::new(tl!(
            "The paper and the snap points show on screen only: printed, exported or opened in Word, the canvas shows just the drawing."
        ))
        .weak(),
    );
    if let Some(change) = change {
        let _ = app.run("canvas.grid", change);
    }
}
