//! Insert › Cover Page: the cover templates in the cover folders (the ones WordKu installs and
//! the user's own), each as a thumbnail of its one page. One is picked, and Insert puts it at
//! the start of the document.
//!
//! The dialog opens on the files' names alone. Each file is then read, checked (a cover is one
//! page) and drawn on a worker thread, the tiles in view first, so a folder of many files never
//! holds the window up; a tile shows an empty page until its picture is ready, and a file that
//! is no cover goes from the list. What was drawn is kept while the app runs (by the file's path
//! and time), so the dialog shows at once the next time.

use std::collections::{HashMap, VecDeque};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard};

use super::dialogs_insert::buttons;
use super::{Dialog, Sense, Tokens, Ui, WordApp, json, vec2};

/// A thumbnail's size, points (an A4 page's shape).
const THUMB: egui::Vec2 = vec2(120.0, 170.0);
/// Thumbnails in a row.
const PER_ROW: usize = 4;

impl Dialog {
    /// The dialog on the files in the cover folders now (they are listed each time it opens;
    /// nothing is read yet).
    pub(super) fn cover_page(app: &WordApp) -> Dialog {
        let dirs: Vec<String> = app.services.cover_dirs.iter().map(|d| d.to_string_lossy().into_owned()).collect();
        let found = wordcraft_engine::cmd::insert::list_cover_files(&dirs).unwrap_or_default();
        // The last folder is the user's own (the only one, when nothing is installed).
        let own = dirs.len().saturating_sub(1);
        Dialog::CoverPage {
            covers: found.covers.into_iter().map(|c| (c.label, c.path, c.modified.unwrap_or(0), c.dir == own)).collect(),
            skipped: found.skipped.len(),
            selected: None,
            message: String::new(),
        }
    }
}

/// What is known of one template file.
#[derive(Clone)]
enum Preview {
    /// Waiting for the worker.
    Queued,
    /// Its page, drawn.
    Ready(egui::TextureHandle),
    /// It doesn't read, or isn't one page: not a cover.
    Bad,
}

/// A file for the worker to read and draw.
struct Job {
    key: String,
    path: String,
    /// The thumbnail's width in pixels.
    width_px: f32,
    ctx: egui::Context,
}

#[derive(Default)]
struct Previews {
    known: Mutex<HashMap<String, Preview>>,
    queue: Mutex<VecDeque<Job>>,
    wake: Condvar,
    /// The worker runs (it is started with the first job).
    started: Mutex<bool>,
}

static PREVIEWS: LazyLock<Previews> = LazyLock::new(Previews::default);

/// A lock that a panicked holder doesn't keep shut: what it guards is only a cache.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The page of the template at `path`, or `Bad` if it is no cover.
fn draw(job: &Job) -> Preview {
    let Ok(doc) = wordcraft_engine::cmd::insert::cover_template(std::path::Path::new(&job.path)) else { return Preview::Bad };
    let s = wordcraft_engine::Session::new(doc);
    let l = s.export_layout();
    let Some(page) = l.pages.first() else { return Preview::Bad };
    let img = wordcraft_render::render_page(&s.doc, page, job.width_px / page.w.max(1.0), &crate::canvas::screen_render_options());
    let px = img.to_straight();
    let image = egui::ColorImage::from_rgba_unmultiplied([img.width as usize, img.height as usize], &px);
    Preview::Ready(job.ctx.load_texture(&job.key, image, egui::TextureOptions::LINEAR))
}

fn work() {
    loop {
        let job = {
            let mut queue = lock(&PREVIEWS.queue);
            loop {
                if let Some(job) = queue.pop_front() {
                    break job;
                }
                queue = PREVIEWS.wake.wait(queue).unwrap_or_else(std::sync::PoisonError::into_inner);
            }
        };
        // A file that makes the reader or the renderer panic is no cover; the worker goes on.
        let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| draw(&job))).unwrap_or(Preview::Bad);
        lock(&PREVIEWS.known).insert(job.key.clone(), drawn);
        job.ctx.request_repaint();
    }
}

/// What is known of the template at `path`; the first ask queues it, and a tile in view
/// (`visible`) goes to the front of the queue.
fn preview(ui: &Ui, path: &str, modified: u64, visible: bool) -> Preview {
    let ppp = ui.ctx().pixels_per_point();
    let key = format!("cover:{path}:{modified}:{ppp}");
    let state = lock(&PREVIEWS.known).get(&key).cloned();
    match state {
        Some(Preview::Queued) if visible => {
            let mut queue = lock(&PREVIEWS.queue);
            if let Some(at) = queue.iter().position(|j| j.key == key).filter(|at| *at > 0)
                && let Some(job) = queue.remove(at)
            {
                queue.push_front(job);
            }
            Preview::Queued
        }
        Some(known) => known,
        None => {
            lock(&PREVIEWS.known).insert(key.clone(), Preview::Queued);
            let job = Job { key: key.clone(), path: path.to_string(), width_px: THUMB.x * ppp, ctx: ui.ctx().clone() };
            let mut started = lock(&PREVIEWS.started);
            if !*started {
                *started = std::thread::Builder::new().name("cover-previews".into()).spawn(work).is_ok();
            }
            if *started {
                lock(&PREVIEWS.queue).push_back(job);
                PREVIEWS.wake.notify_one();
                Preview::Queued
            } else {
                // No thread to be had: drawn here, once.
                let drawn = draw(&job);
                lock(&PREVIEWS.known).insert(key, drawn.clone());
                drawn
            }
        }
    }
}

/// Whether every file asked for so far has been read (tests wait for this).
#[cfg(test)]
pub(crate) fn previews_settled() -> bool {
    lock(&PREVIEWS.queue).is_empty() && !lock(&PREVIEWS.known).values().any(|p| matches!(p, Preview::Queued))
}

/// `label` on one line of at most a thumbnail's width, cut with an ellipsis.
fn caption(ui: &Ui, label: &str, color: egui::Color32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(label.to_string(), crate::theme::regular(12.0), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(THUMB.x + 6.0);
    ui.painter().layout_job(job)
}

/// Returns true to close.
pub(super) fn cover_page_dialog(app: &mut WordApp, ui: &mut Ui, d: &mut Dialog) -> bool {
    let Dialog::CoverPage { covers, skipped, selected, message } = d else {
        return false;
    };
    let t = Tokens::get(ui.ctx());
    let mut insert = false;
    let mut bad = 0;
    let mut waiting = false;
    ui.set_min_width(PER_ROW as f32 * (THUMB.x + 16.0));
    let two_folders = app.services.cover_dirs.len() > 1;
    // The bar is always drawn: with a folder of many covers it says there is more below.
    let bar = egui::scroll_area::ScrollBarVisibility::AlwaysVisible;
    egui::ScrollArea::vertical().max_height(2.0 * (THUMB.y + 48.0) + 40.0).scroll_bar_visibility(bar).show(ui, |ui| {
        ui.set_min_width(PER_ROW as f32 * (THUMB.x + 16.0));
        for own in [false, true] {
            // What is known of each file of this folder; the ones that are no cover are left out.
            let mut shown = Vec::new();
            for (i, (label, path, modified, in_own)) in covers.iter().enumerate() {
                if *in_own != own {
                    continue;
                }
                // Everything is asked for, so files that are no cover leave the list without
                // being scrolled to; the tiles in view are asked for again below, to go first.
                match preview(ui, path, *modified, false) {
                    Preview::Bad => bad += 1,
                    state => {
                        waiting |= matches!(state, Preview::Queued);
                        shown.push((i, label, path, *modified));
                    }
                }
            }
            if two_folders || own {
                ui.label(egui::RichText::new(if own { tl!("Yours") } else { tl!("Default") }).strong());
            }
            if shown.is_empty() {
                let none = if own { tl!("No cover templates of your own yet.") } else { tl!("No cover templates were found.") };
                if two_folders || own {
                    ui.label(egui::RichText::new(none).color(t.text_dim).size(11.5));
                }
                ui.add_space(6.0);
                continue;
            }
            for row in shown.chunks(PER_ROW) {
                ui.horizontal(|ui| {
                    for (i, label, path, modified) in row {
                        let galley = caption(ui, label, t.text);
                        let (tile, resp) = ui.allocate_exact_size(vec2(THUMB.x + 8.0, THUMB.y + 12.0 + galley.size().y), Sense::click());
                        let on = *selected == Some(*i);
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
                        if let Preview::Ready(h) = preview(ui, path, *modified, ui.is_rect_visible(tile)) {
                            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                            ui.painter().image(h.id(), r, uv, egui::Color32::WHITE);
                        } else {
                            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "…", crate::theme::regular(18.0), t.text_disabled);
                        }
                        let at = egui::pos2(r.center().x - galley.size().x / 2.0, r.max.y + 6.0);
                        ui.painter().galley(at, galley, t.text);
                        // The whole name, for one too long for its tile.
                        let resp = resp.on_hover_text(label.as_str());
                        if resp.clicked() {
                            *selected = Some(*i);
                        }
                        if resp.double_clicked() {
                            *selected = Some(*i);
                            insert = true;
                        }
                    }
                });
            }
            ui.add_space(6.0);
        }
    });
    // A file found to be no cover after it was picked is no longer picked.
    if let Some((_, path, modified, _)) = selected.and_then(|i| covers.get(i))
        && matches!(preview(ui, path, *modified, false), Preview::Bad)
    {
        *selected = None;
    }
    let left_out = *skipped + bad;
    if left_out > 0 {
        let note = crate::i18n::tn(
            left_out as u64,
            "{n} file left out: it isn't a readable document of one page.",
            "{n} files left out: they aren't readable documents of one page.",
        );
        ui.label(egui::RichText::new(note).color(t.text_dim).size(11.5));
    }
    if waiting {
        ui.label(egui::RichText::new(tl!("Reading the cover templates…")).color(t.text_dim).size(11.5));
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
        && let Some((_, path, _, _)) = selected.and_then(|i| covers.get(i))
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
