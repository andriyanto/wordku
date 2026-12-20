//! The Header & Footer tab, shown while a header or footer is edited (Word's contextual tab):
//! Header, Footer and Page Number; Date & Time; moving between sections' headers and footers and
//! Link to Previous; Different First Page and Different Odd & Even Pages; the distances from
//! the page edges; and Close.

use super::common::stack;
use super::{Ui, WordApp, big, big_toggle, group, json, small};

/// Whether a header or footer is being edited.
pub(crate) fn editing_header_footer(s: &wordcraft_engine::Session) -> bool {
    matches!(s.sel.focus.story, wordcraft_doc::StoryRef::Part(id)
        if s.doc.parts.get(&id).is_some_and(|p| matches!(p.kind, wordcraft_doc::PartKind::Header | wordcraft_doc::PartKind::Footer)))
}

pub(super) fn header_footer(app: &mut WordApp, ui: &mut Ui) {
    super::insert::header_footer_group(app, ui);
    group(ui, "Insert", None, app, |ui, app| {
        big(ui, app, "dateTime", "Date &\nTime", "insert.dateTime", json!({}), false);
    });
    group(ui, "Navigation", None, app, |ui, app| {
        let footer = wordcraft_engine::cmd::insert::editing_footer(&app.session);
        stack(ui, |ui| {
            small(ui, app, "previous", Some("Previous"), "Previous Section", crate::widgets::ButtonAction::new("hf.previous", json!({}), false));
            small(ui, app, "next", Some("Next"), "Next Section", crate::widgets::ButtonAction::new("hf.next", json!({}), false));
        });
        // On: the section shows the previous section's header or footer. Off: its own, so
        // changing it leaves the sections before it alone.
        let linked = wordcraft_engine::cmd::insert::hf_linked(&app.session, footer).unwrap_or(false);
        big_toggle(ui, app, "link", "Link to\nPrevious", "layout.linkToPrevious", linked);
    });
    group(ui, "Options", None, app, |ui, app| {
        let sect = wordcraft_engine::cmd::page::sect(&app.session);
        stack(ui, |ui| {
            let mut first = sect.title_page;
            if ui.checkbox(&mut first, tl!("Different First Page")).changed() {
                let _ = app.run("layout.differentFirstPage", json!({"value": first}));
            }
            let mut odd = app.session.doc.settings.even_odd_headers;
            if ui.checkbox(&mut odd, tl!("Different Odd & Even Pages")).changed() {
                let _ = app.run("layout.differentOddEven", json!({"value": odd}));
            }
        });
    });
    group(ui, "Position", None, app, |ui, app| {
        let sect = wordcraft_engine::cmd::page::sect(&app.session);
        stack(ui, |ui| {
            let mut changed: Option<serde_json::Value> = None;
            for (label, key, value) in [("Header from Top:", "header", sect.header), ("Footer from Bottom:", "footer", sect.footer)] {
                ui.horizontal(|ui| {
                    ui.label(tl!(label));
                    let mut cm = (f64::from(value) / 72.0 * 2.54 * 100.0).round() / 100.0;
                    if ui.add(egui::DragValue::new(&mut cm).range(0.0..=10.0).speed(0.05).suffix(" cm").max_decimals(2)).changed() {
                        changed = Some(json!({ key: cm / 2.54 * 72.0 }));
                    }
                });
            }
            if let Some(v) = changed {
                let _ = app.run("hf.position", v);
            }
        });
    });
    group(ui, "Close", None, app, |ui, app| {
        big(ui, app, "close", "Close Header\nand Footer", "insert.closeHeader", json!({}), false);
    });
}
