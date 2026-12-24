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
    group(ui, "Civil Engineering", None, app, |ui, app| {
        let menu = crate::widgets::MenuButtonOptions::new("support", Some("Symbols"), "Civil Engineering Symbols", true, "canvas.symbol");
        menu_button(ui, app, menu, symbol_gallery);
        stack(ui, |ui| {
            let right = crate::widgets::ButtonAction::new("arrange.rotate", json!({"direction": "right"}), false);
            small(ui, app, "rotate", Some("Rotate 90°"), "Rotate the picked shape 90°", right);
            let flip = crate::widgets::ButtonAction::new("arrange.rotate", json!({"direction": "flipH"}), false);
            small(ui, app, "flipH", Some("Flip"), "Flip the picked shape left to right", flip);
        });
    });
    // The circuit and installation symbols: placed, snapped, turned and labelled as the civil ones.
    group(ui, "Electrical Engineering", None, app, |ui, app| {
        let menu = crate::widgets::MenuButtonOptions::new("elecSymbols", Some("Symbols"), "Electrical Engineering Symbols", true, "canvas.symbol");
        menu_button(ui, app, menu, electrical_gallery);
    });
    if let Some((kind, sizes)) = wordcraft_engine::cmd::canvas::picked_section(&app.session) {
        let name = if wordcraft_engine::cmd::canvas::is_channel(kind) { "Channel" } else { "Section" };
        group(ui, name, None, app, |ui, app| section_group(ui, app, kind, sizes));
    }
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

/// The symbols by group, as `docs/canvas-symbols.md` lists them.
pub(crate) const SYMBOL_GROUPS: [(&str, &[(&str, &str)]); 7] = [
    (
        "Supports",
        &[
            ("support.pin", "Pin"),
            ("support.roller", "Roller"),
            ("support.fixed", "Fixed"),
            ("support.hinge", "Internal Hinge"),
            ("support.spring", "Spring"),
        ],
    ),
    ("Members", &[("member.beam", "Beam"), ("member.column", "Column"), ("member.truss", "Truss")]),
    (
        "Loads",
        &[
            ("load.point", "Point Load"),
            ("load.uniform", "Uniform Load"),
            ("load.triangular", "Triangular Load"),
            ("load.trapezoidal", "Trapezoidal Load"),
            ("load.moment", "Moment"),
        ],
    ),
    ("Hatching", &[("hatch.ground", "Ground"), ("hatch.soil", "Soil")]),
    ("Axes", &[("axis.grid", "Grid Axis"), ("axis.center", "Centre Line")]),
    (
        "Sections",
        &[
            ("section.rect", "Rectangle"),
            ("section.i", "I / WF"),
            ("section.channel", "Channel"),
            ("section.angle", "Angle"),
            ("section.pipe", "Pipe"),
            ("section.rebar", "Reinforced"),
            ("section.bar", "Bar"),
            ("section.stirrup", "Stirrup"),
        ],
    ),
    (
        "Open Channels",
        &[
            ("channel.rect", "Rectangular Channel"),
            ("channel.trapezoid", "Trapezoidal Channel"),
            ("channel.triangle", "Triangular Channel"),
            ("channel.compound", "Compound Channel"),
            ("channel.parabolic", "Parabolic Channel"),
            ("channel.culvert", "Culvert"),
            ("water.level", "Water Level"),
        ],
    ),
];

/// Electrical Engineering › Symbols: the groups and their symbols, by code, with the names shown.
pub(crate) const ELECTRICAL_GROUPS: [(&str, &[(&str, &str)]); 7] = [
    (
        "Sources",
        &[
            ("elec.cell", "Cell"),
            ("elec.battery", "Battery"),
            ("elec.dcSource", "DC Source"),
            ("elec.acSource", "AC Source"),
            ("elec.currentSource", "Current Source"),
            ("elec.ground", "Earth"),
            ("elec.chassis", "Chassis Ground"),
        ],
    ),
    (
        "Passive Components",
        &[
            ("elec.resistor", "Resistor"),
            ("elec.resistorZigzag", "Resistor (Zigzag)"),
            ("elec.variableResistor", "Variable Resistor"),
            ("elec.potentiometer", "Potentiometer"),
            ("elec.capacitor", "Capacitor"),
            ("elec.capacitorPolar", "Polarized Capacitor"),
            ("elec.inductor", "Inductor"),
            ("elec.transformer", "Transformer"),
            ("elec.fuse", "Fuse"),
            ("elec.lamp", "Lamp"),
        ],
    ),
    (
        "Switches and Protection",
        &[
            ("elec.switch", "Switch (Open)"),
            ("elec.switchClosed", "Switch (Closed)"),
            ("elec.switchTwoWay", "Two-Way Switch"),
            ("elec.pushButton", "Push Button"),
            ("elec.contactNo", "Contact (Normally Open)"),
            ("elec.contactNc", "Contact (Normally Closed)"),
            ("elec.relayCoil", "Relay Coil"),
            ("elec.breaker", "Circuit Breaker"),
            ("elec.isolator", "Isolator"),
        ],
    ),
    (
        "Semiconductors",
        &[
            ("elec.diode", "Diode"),
            ("elec.led", "LED"),
            ("elec.zener", "Zener Diode"),
            ("elec.thyristor", "Thyristor"),
            ("elec.npn", "NPN Transistor"),
            ("elec.pnp", "PNP Transistor"),
            ("elec.opamp", "Operational Amplifier"),
        ],
    ),
    (
        "Machines and Meters",
        &[
            ("elec.motor", "Motor"),
            ("elec.generator", "Generator"),
            ("elec.voltmeter", "Voltmeter"),
            ("elec.ammeter", "Ammeter"),
            ("elec.wattmeter", "Wattmeter"),
        ],
    ),
    (
        "Installation",
        &[
            ("elec.socket", "Socket Outlet"),
            ("elec.wallSwitch", "Wall Switch"),
            ("elec.distributionBoard", "Distribution Board"),
            ("elec.antenna", "Antenna"),
        ],
    ),
    ("Wiring", &[("elec.wire", "Wire"), ("elec.junction", "Junction"), ("elec.crossing", "Crossing (No Connection)"), ("elec.terminal", "Terminal")]),
];

/// Civil Engineering › Symbols: the symbols as tiles drawn from their own geometry; a click picks
/// one up to be placed on the canvas.
fn symbol_gallery(ui: &mut Ui, app: &mut WordApp) {
    gallery_of(ui, app, &SYMBOL_GROUPS);
}

/// Electrical Engineering › Symbols: the circuit and installation symbols, as tiles.
fn electrical_gallery(ui: &mut Ui, app: &mut WordApp) {
    gallery_of(ui, app, &ELECTRICAL_GROUPS);
}

/// A gallery of symbols in groups: each a tile drawn from its own geometry; a click picks it up
/// to be placed on the canvas.
fn gallery_of(ui: &mut Ui, app: &mut WordApp, groups: &[(&str, &[(&str, &str)])]) {
    use egui::{Rect, Sense, vec2};
    let t = crate::theme::Tokens::get(ui.ctx());
    ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
    for (group, symbols) in groups {
        ui.label(egui::RichText::new(crate::tl!(group)).small().color(t.text_dim));
        ui.horizontal_wrapped(|ui| {
            for (code, name) in symbols.iter() {
                let Some(kind) = wordcraft_doc::connector::SymbolKind::parse(code) else { continue };
                let (r, resp) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
                let name = crate::tl!(name);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), name));
                crate::widgets::bg(ui, r, &resp, false, &t);
                if ui.is_rect_visible(r) {
                    paint_symbol(ui.painter(), Rect::from_center_size(r.center(), vec2(30.0, 30.0)), kind, t.icon);
                }
                if resp.on_hover_text(name).clicked() {
                    crate::widgets::run_from_ribbon(app, "ui.drawShape", json!({"kind": format!("{}{code}", crate::shape_pen::SYMBOL)}));
                    ui.close();
                }
            }
        });
    }
}

/// Symbol `kind` drawn in `r` from its geometry at its usual size, kept in proportion.
fn paint_symbol(painter: &egui::Painter, r: egui::Rect, kind: wordcraft_doc::connector::SymbolKind, color: egui::Color32) {
    let (wmm, hmm) = wordcraft_engine::cmd::canvas::symbol_size(kind);
    let pt = 72.0 / 25.4;
    let (w, h) = (wmm * pt, hmm * pt);
    let g = wordcraft_engine::cmd::canvas::symbol_geometry(kind, w, h, &Default::default());
    let mut k = (r.width() / w.max(1.0)).min(r.height() / h.max(1.0));
    if kind.is_electrical() {
        // A junction or a terminal is a small dot beside the components, as on the canvas.
        k = k.min(r.width() / (7.0 * pt));
    }
    let origin = r.center() - egui::vec2(w * k / 2.0, h * k / 2.0);
    let at = |p: &[f32; 2]| origin + egui::vec2(p[0] * k, p[1] * k);
    for path in &g.paths {
        let pts: Vec<egui::Pos2> = path.pts.iter().map(at).collect();
        if path.closed {
            painter.add(egui::Shape::convex_polygon(pts, color, egui::Stroke::NONE));
        } else {
            painter.add(egui::Shape::line(pts, egui::Stroke::new(1.0, color)));
        }
    }
}

/// Section: the picked section's sizes on the page (its width and height are its frame's).
fn section_group(ui: &mut Ui, app: &mut WordApp, kind: wordcraft_doc::connector::SymbolKind, p: wordcraft_doc::connector::SymbolParams) {
    use wordcraft_doc::connector::SymbolKind::*;
    let size = |ui: &mut Ui, app: &mut WordApp, label: &str, key: &str, now: Option<f32>| {
        ui.horizontal(|ui| {
            ui.label(crate::tl!(label));
            let mut v = now.unwrap_or(1.0);
            if ui.add(egui::DragValue::new(&mut v).range(0.1..=100.0).speed(0.1).suffix(" mm").max_decimals(1)).changed() {
                let _ = app.run("canvas.section", json!({key: v}));
            }
        });
    };
    stack(ui, |ui| match kind {
        SectionI | SectionChannel => {
            size(ui, app, "Web:", "web", p.t1);
            size(ui, app, "Flange:", "flange", p.t2);
        }
        SectionAngle | SectionPipe => size(ui, app, "Wall:", "wall", p.t1),
        k if wordcraft_engine::cmd::canvas::is_channel(k) => {
            // How full, and how steep its banks are.
            ui.horizontal(|ui| {
                ui.label(crate::tl!("Water depth:"));
                let mut w = p.water.unwrap_or(60.0);
                if ui.add(egui::DragValue::new(&mut w).range(0.0..=100.0).speed(1.0).suffix(" %").max_decimals(0)).changed() {
                    let _ = app.run("canvas.section", json!({"water": w}));
                }
            });
            if matches!(k, ChannelTrapezoid | ChannelCompound) {
                ui.horizontal(|ui| {
                    ui.label(crate::tl!("Side slope 1 :"));
                    let mut m = p.slope.unwrap_or(1.0);
                    let max = wordcraft_doc::connector::SymbolParams::MAX_SLOPE;
                    if ui.add(egui::DragValue::new(&mut m).range(0.0..=max).speed(0.05).max_decimals(2)).changed() {
                        let _ = app.run("canvas.section", json!({"slope": m}));
                    }
                });
            }
        }
        _ => {
            size(ui, app, "Cover:", "cover", p.cover);
            size(ui, app, "Bar:", "bar", p.bar);
            ui.horizontal(|ui| {
                for (label, key, now) in [("Top:", "top", p.top), ("Bottom:", "bottom", p.bottom)] {
                    ui.label(crate::tl!(label));
                    let mut n = now.unwrap_or(0);
                    if ui.add(egui::DragValue::new(&mut n).range(0..=wordcraft_doc::connector::SymbolParams::MAX_BARS)).changed() {
                        let _ = app.run("canvas.section", json!({key: n}));
                    }
                }
            });
        }
    });
}
