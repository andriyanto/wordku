//! The Canvas tab, shown while a canvas (Insert › Canvas) is selected: shapes, lines and text
//! boxes drawn on it, its millimetre paper (shown, snapping, step) and its height.

use super::common::{mi_icon, stack};
use super::language::mi_check;
use super::{Ui, WordApp, group, json, menu_button, small};

/// Whether a canvas (one on millimetre paper) is selected, or a member of one.
pub(crate) fn canvas_selected(s: &wordcraft_engine::Session) -> bool {
    wordcraft_engine::cmd::canvas::selected_paper(s).is_some()
}

/// Steps the paper offers, millimetres.
const STEPS: [f32; 5] = [0.5, 1.0, 2.0, 5.0, 10.0];
/// Snap points it offers, millimetres apart.
const SNAP_STEPS: [f32; 3] = [1.0, 5.0, 10.0];

pub(super) fn canvas(app: &mut WordApp, ui: &mut Ui) {
    let Some((_, obj, grid)) = wordcraft_engine::cmd::canvas::selected_paper(&app.session) else { return };
    let height_mm = obj.frame().map_or(0.0, |(_, h, _)| h * 25.4 / 72.0);
    group(ui, "Shapes", None, app, |ui, app| {
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("shapes", Some("Shapes"), "Shapes", true, "insert.shape"), |ui, app| {
            super::insert::shape_gallery(ui, app);
        });
        menu_button(
            ui,
            app,
            crate::widgets::MenuButtonOptions::new("shape.straightConnector", Some("Lines"), "Lines", true, "insert.shape"),
            |ui, app| {
                for (l, k, arrow) in [
                    ("Line", "line", "none"),
                    ("Arrow", "line", "end"),
                    ("Double Arrow", "line", "both"),
                    ("Elbow Connector", "elbowConnector", "none"),
                    ("Elbow Arrow Connector", "elbowConnector", "end"),
                    ("Curved Connector", "curvedConnector", "none"),
                ] {
                    let icon = match (k, arrow) {
                        ("line", "none") => "shape.straightConnector".to_string(),
                        ("line", _) => "shape.straightArrowConnector".to_string(),
                        (k, "end") => format!("shape.{}", k.replace("Connector", "ArrowConnector")),
                        (k, _) => format!("shape.{k}"),
                    };
                    mi_icon(ui, app, &icon, l, "ui.drawShape", json!({"kind": k, "arrow": arrow}));
                }
            },
        );
        small(ui, app, "textBox", Some("Text Box"), "Text Box", crate::widgets::ButtonAction::new("insert.textBox", json!({}), false));
    });
    group(ui, "Grid", None, app, |ui, app| {
        let (step, snap) = (grid.step_mm(), grid.snap_mm());
        stack(ui, |ui| {
            let show = crate::widgets::ButtonAction::new("canvas.grid", json!({"show": !grid.show}), grid.show);
            small(ui, app, "gridlines", Some("Show Grid"), "Show Grid", show);
            let menu = crate::widgets::MenuButtonOptions::new("gridStep", Some("Grid Step"), "Grid Step", false, "canvas.grid");
            menu_button(ui, app, menu, |ui, app| {
                for s in STEPS {
                    mi_check(ui, app, &format!("{s} mm"), (step - s).abs() < 1e-3, "canvas.grid", json!({"step": s}));
                }
            });
        });
        stack(ui, |ui| {
            let toggle = crate::widgets::ButtonAction::new("canvas.grid", json!({"snap": !grid.snap}), grid.snap);
            small(ui, app, "snapGrid", Some("Snap to Grid"), "Snap to Grid", toggle);
            // Where it snaps: every 1, 5 or 10 mm, shown as dots on the paper.
            let menu = crate::widgets::MenuButtonOptions::new("snapGrid", Some("Snap Every"), "Snap Every", false, "canvas.grid");
            menu_button(ui, app, menu, |ui, app| {
                for s in SNAP_STEPS {
                    mi_check(ui, app, &format!("{s} mm"), grid.snap && (snap - s).abs() < 1e-3, "canvas.grid", json!({"snapStep": s}));
                }
            });
        });
    });
    group(ui, "Dimension", None, app, |ui, app| {
        // A dimension line drawn on the canvas, its measure typed in Label; picked, its ends change.
        let picked = wordcraft_engine::cmd::canvas::picked_dimension(&app.session);
        let menu = crate::widgets::MenuButtonOptions::new("dimension", Some("Dimension"), "Dimension", true, "canvas.dimension");
        menu_button(ui, app, menu, |ui, app| {
            for (end, label) in [("arrow", "Arrow Ends"), ("tick", "Tick Ends"), ("dot", "Dot Ends")] {
                match picked {
                    Some(now) => mi_check(ui, app, label, now.name() == end, "canvas.dimension", json!({"ends": end})),
                    None => super::common::mi(ui, app, label, "ui.drawShape", json!({"kind": crate::shape_pen::DIMENSION, "arrow": end})),
                }
            }
        });
    });
    group(ui, "Label", None, app, label_group);
    group(ui, "Arrange", None, app, arrange_group);
    group(ui, "Size", None, app, |ui, app| {
        ui.horizontal(|ui| {
            ui.label(crate::tl!("Height:"));
            let mut mm = (height_mm * 10.0).round() / 10.0;
            let resp = ui.add(egui::DragValue::new(&mut mm).range(5.0..=1000.0).speed(1.0).suffix(" mm").max_decimals(1));
            if resp.changed() {
                let _ = app.run("picture.size", json!({"height": mm * 72.0 / 25.4, "lockAspect": false}));
            }
        });
    });
}

/// Where a label can sit, and its name in the menu.
const POSITIONS: [(&str, &str); 5] = [("center", "On the Shape"), ("top", "Above"), ("bottom", "Below"), ("left", "Left"), ("right", "Right")];

/// Label: the picked shape's label text (Enter or leaving the box sets it; empty takes it away)
/// and where it sits.
fn label_group(ui: &mut Ui, app: &mut WordApp) {
    let enabled = crate::widgets::enabled(app, "canvas.label");
    let current = wordcraft_engine::cmd::canvas::picked_label(&app.session);
    let (text, pos) = current.clone().map_or((String::new(), None), |(t, p)| (t, Some(p.name())));
    stack(ui, |ui| {
        ui.add_enabled_ui(enabled, |ui| {
            // What is being typed lives here until it is set.
            let id = egui::Id::unique("canvas_label_text");
            let mut buf = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| text.clone());
            let resp = ui.add(egui::TextEdit::singleline(&mut buf).desired_width(130.0).hint_text(crate::tl!("Label text")));
            if resp.has_focus() {
                ui.data_mut(|d| d.insert_temp(id, buf.clone()));
            }
            if resp.lost_focus() {
                ui.data_mut(|d| d.remove_temp::<String>(id));
                if buf != text {
                    let _ = app.run("canvas.label", json!({"text": buf}));
                }
            }
        });
        let menu = crate::widgets::MenuButtonOptions::new("alignText", Some("Position"), "Label Position", false, "canvas.label");
        menu_button(ui, app, menu, |ui, app| {
            for (name, label) in POSITIONS {
                mi_check(ui, app, label, pos == Some(name), "canvas.label", json!({"position": name}));
            }
        });
    });
}

/// Arrange: the shapes picked in the canvas (Shift+click picks more) lined up, spaced out and
/// stacked.
fn arrange_group(ui: &mut Ui, app: &mut WordApp) {
    stack(ui, |ui| {
        let menu = crate::widgets::MenuButtonOptions::new("align", Some("Align"), "Align (Shift+click picks more shapes)", false, "canvas.align");
        menu_button(ui, app, menu, |ui, app| {
            for (to, label) in [
                ("left", "Align Left"),
                ("center", "Align Center"),
                ("right", "Align Right"),
                ("top", "Align Top"),
                ("middle", "Align Middle"),
                ("bottom", "Align Bottom"),
            ] {
                super::common::mi(ui, app, label, "canvas.align", json!({"to": to}));
            }
            ui.separator();
            super::common::mi(ui, app, "Distribute Horizontally", "canvas.distribute", json!({"axis": "horizontal"}));
            super::common::mi(ui, app, "Distribute Vertically", "canvas.distribute", json!({"axis": "vertical"}));
        });
        let fwd = crate::widgets::MenuButtonOptions::new("bringForward", Some("Bring Forward"), "Bring Forward", false, "canvas.order");
        menu_button(ui, app, fwd, |ui, app| {
            super::common::mi(ui, app, "Bring Forward", "canvas.order", json!({"to": "forward"}));
            super::common::mi(ui, app, "Bring to Front", "canvas.order", json!({"to": "front"}));
        });
        let back = crate::widgets::MenuButtonOptions::new("sendBackward", Some("Send Backward"), "Send Backward", false, "canvas.order");
        menu_button(ui, app, back, |ui, app| {
            super::common::mi(ui, app, "Send Backward", "canvas.order", json!({"to": "backward"}));
            super::common::mi(ui, app, "Send to Back", "canvas.order", json!({"to": "back"}));
        });
    });
}
