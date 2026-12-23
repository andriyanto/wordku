//! Insert › Cover Page: the cover templates in the cover folders (the ones WordKu installs and
//! the user's own), each as a thumbnail of its one page. One is picked, and Insert puts it at
//! the start of the document.

use super::dialogs_insert::buttons;
use super::{Dialog, Sense, Tokens, Ui, WordApp, json, vec2};

/// A thumbnail's size, points (an A4 page's shape).
const THUMB: egui::Vec2 = vec2(120.0, 170.0);
/// Thumbnails in a row.
const PER_ROW: usize = 4;

impl Dialog {
    /// The dialog on the cover templates found now (the folders are read each time it opens).
    pub(super) fn cover_page(app: &WordApp) -> Dialog {
        let dirs: Vec<String> = app.services.cover_dirs.iter().map(|d| d.to_string_lossy().into_owned()).collect();
        let found = wordcraft_engine::cmd::insert::list_covers(&dirs).unwrap_or_default();
        Dialog::CoverPage {
            covers: found.covers.into_iter().map(|c| (c.label, c.path, c.modified.unwrap_or(0))).collect(),
            skipped: found.skipped.len(),
            selected: None,
            message: String::new(),
        }
    }
}

/// The page of the template at `path` as a texture, rendered once and kept (by path and the
/// file's time, so a changed file is drawn again).
fn thumbnail(ui: &Ui, path: &str, modified: u64) -> Option<egui::TextureHandle> {
    let ppp = ui.ctx().pixels_per_point();
    let key = format!("cover:{path}:{modified}:{ppp}");
    let id = egui::Id::unique(&key);
    if let Some(h) = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(h);
    }
    let doc = wordcraft_engine::cmd::insert::cover_template(std::path::Path::new(path)).ok()?;
    let s = wordcraft_engine::Session::new(doc);
    let l = s.export_layout();
    let page = l.pages.first()?;
    let img = wordcraft_render::render_page(&s.doc, page, THUMB.x / page.w.max(1.0) * ppp, &crate::canvas::screen_render_options());
    let px = img.to_straight();
    let h = ui.ctx().load_texture(
        &key,
        egui::ColorImage::from_rgba_unmultiplied([img.width as usize, img.height as usize], &px),
        egui::TextureOptions::LINEAR,
    );
    ui.ctx().data_mut(|d| d.insert_temp(id, h.clone()));
    Some(h)
}

/// Returns true to close.
pub(super) fn cover_page_dialog(app: &mut WordApp, ui: &mut Ui, d: &mut Dialog) -> bool {
    let Dialog::CoverPage { covers, skipped, selected, message } = d else {
        return false;
    };
    let t = Tokens::get(ui.ctx());
    let mut insert = false;
    ui.set_min_width(PER_ROW as f32 * (THUMB.x + 16.0));
    if covers.is_empty() {
        ui.label(tl!("No cover templates were found."));
    } else {
        egui::ScrollArea::vertical().max_height(2.0 * (THUMB.y + 44.0)).show(ui, |ui| {
            for (row, chunk) in covers.chunks(PER_ROW).enumerate() {
                ui.horizontal(|ui| {
                    for (col, (label, path, modified)) in chunk.iter().enumerate() {
                        let i = row * PER_ROW + col;
                        let galley = ui.painter().layout_no_wrap(label.clone(), crate::theme::regular(12.0), t.text);
                        let (tile, resp) = ui.allocate_exact_size(vec2(THUMB.x + 8.0, THUMB.y + 12.0 + galley.size().y), Sense::click());
                        let on = *selected == Some(i);
                        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), on, label.as_str()));
                        let r = egui::Rect::from_min_size(tile.min + vec2(4.0, 4.0), THUMB);
                        let stroke = if on {
                            egui::Stroke::new(2.5, t.accent)
                        } else if resp.hovered() {
                            egui::Stroke::new(1.5, t.accent)
                        } else {
                            egui::Stroke::new(1.0, t.border_strong)
                        };
                        ui.painter().rect(r.expand(2.0), 2.0, egui::Color32::WHITE, stroke, egui::StrokeKind::Outside);
                        if let Some(h) = thumbnail(ui, path, *modified) {
                            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                            ui.painter().image(h.id(), r, uv, egui::Color32::WHITE);
                        }
                        let at = egui::pos2(r.center().x - galley.size().x.min(THUMB.x) / 2.0, r.max.y + 6.0);
                        ui.painter().with_clip_rect(tile).galley(at, galley, t.text);
                        if resp.clicked() {
                            *selected = Some(i);
                        }
                        if resp.double_clicked() {
                            *selected = Some(i);
                            insert = true;
                        }
                    }
                });
            }
        });
    }
    ui.add_space(4.0);
    if *skipped > 0 {
        let note = crate::i18n::tn(
            *skipped as u64,
            "{n} file left out: it isn't a readable document of one page.",
            "{n} files left out: they aren't readable documents of one page.",
        );
        ui.label(egui::RichText::new(note).color(t.text_dim).size(11.5));
    }
    // Where the templates are read from: the folder installed with the app, then the user's own
    // (the only one when the app runs without an installed folder). Each can be selected and copied.
    let dirs = &app.services.cover_dirs;
    if !dirs.is_empty() {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(tl!("Cover folders")).size(11.5).strong());
        let own = dirs.len().saturating_sub(1);
        for (i, dir) in dirs.iter().enumerate() {
            let what = if i == own { tl!("Yours:") } else { tl!("Default:") };
            let line = format!("{what} {}", dir.display());
            ui.add(egui::Label::new(egui::RichText::new(line).color(t.text_dim).size(11.5)).wrap().selectable(true));
        }
    }
    if !message.is_empty() {
        ui.colored_label(ui.visuals().error_fg_color, message.as_str());
    }
    let (ok, cancel) = buttons(ui, "Insert", "Cancel", selected.is_some());
    if cancel {
        return true;
    }
    if (ok || insert)
        && let Some((_, path, _)) = selected.and_then(|i| covers.get(i))
    {
        match app.run("insert.coverPage", json!({"file": path})) {
            Ok(_) => {
                app.canvas.want_focus = true;
                return true;
            }
            Err(e) => *message = e,
        }
    }
    false
}
