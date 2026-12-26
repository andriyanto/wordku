//! A presentation the agent made, looked at in WordKu: small in the pane, and as a slide show
//! over the whole screen of the window whose agent made it.

use std::sync::Arc;

use egui::{Color32, Key, Ui, vec2};
use wordcraft_engine::slides::{HEIGHT, Slides, WIDTH};

use super::{Entry, Made};
use crate::WordApp;

/// How long the slide show's buttons stay after the pointer moved, seconds.
const BUTTONS_FOR: f64 = 2.0;
/// The widest a slide is drawn, pixels: a 4K screen's.
const WIDEST: u32 = 3840;

/// A slide show under way.
pub struct Show {
    slides: Arc<Slides>,
    /// The slide shown, from 0; one past the last: the black end.
    at: usize,
    /// The slide as drawn last: which, how wide in pixels, and the picture.
    drawn: Option<(usize, u32, egui::TextureHandle)>,
    /// When the pointer moved last, in egui's time.
    pointer: f64,
}

/// A slide drawn small for the pane: which, how wide in pixels, and the picture.
pub(super) type Small = (usize, u32, egui::TextureHandle);

fn picture(ctx: &egui::Context, slides: &Slides, at: usize, width: u32) -> Option<egui::TextureHandle> {
    let img = slides.render(at, width)?;
    let size = [usize::try_from(img.width).ok()?, usize::try_from(img.height).ok()?];
    Some(ctx.load_texture("agent-slide", egui::ColorImage::from_rgba_unmultiplied(size, &img.to_straight()), egui::TextureOptions::LINEAR))
}

/// Pixels for a slide `points` wide on the screen.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn pixels(ctx: &egui::Context, points: f32) -> u32 {
    ((points * ctx.pixels_per_point()).round().max(1.0) as u32).min(WIDEST)
}

/// The presentation the window's agent made last: what the status bar's Slide Show shows.
pub fn last(app: &WordApp) -> Option<&Made> {
    app.agent.entries.iter().rev().find_map(|e| if let Entry::File(m) = e { Some(m) } else { None })
}

/// Whether the drawn window is showing a presentation.
pub fn presenting(app: &WordApp) -> bool {
    app.agent.show.is_some()
}

/// Start showing `slides` from slide `at`.
pub(super) fn start(app: &mut WordApp, slides: Arc<Slides>, at: usize) {
    let at = at.min(slides.len().saturating_sub(1));
    app.agent.show = Some(Show { slides, at, drawn: None, pointer: f64::NEG_INFINITY });
}

/// Back to the document, which has the keyboard again.
pub fn end(app: &mut WordApp) {
    if app.agent.show.take().is_some() {
        app.canvas.want_focus = true;
    }
}

/// Slide `made.at` of a presentation, as wide as the pane; true when it was clicked.
pub(super) fn preview(app: &mut WordApp, ui: &mut Ui, made: &Made) -> bool {
    let across = ui.available_width().min(480.0);
    let width = pixels(ui.ctx(), across);
    if !app.agent.small.get(&made.id).is_some_and(|(at, w, _)| (*at, *w) == (made.at, width)) {
        // Only what is in the conversation keeps a picture.
        let kept: std::collections::HashSet<u64> =
            app.agent.entries.iter().filter_map(|e| if let Entry::File(m) = e { Some(m.id) } else { None }).collect();
        app.agent.small.retain(|id, _| kept.contains(id));
        if let Some(t) = picture(ui.ctx(), &made.drawn, made.at, width) {
            app.agent.small.insert(made.id, (made.at, width, t));
        }
    }
    let Some((_, _, texture)) = app.agent.small.get(&made.id) else { return false };
    let image = egui::Image::new((texture.id(), vec2(across, across * HEIGHT / WIDTH))).sense(egui::Sense::click());
    let shown = ui.add(image);
    let name = crate::i18n::fmt(tl!("Slide {n} of {count}"), &[("n", &(made.at + 1).to_string()), ("count", &made.slides.to_string())]);
    shown.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    ui.painter().rect_stroke(shown.rect, 0.0, ui.visuals().widgets.noninteractive.bg_stroke, egui::StrokeKind::Inside);
    shown.on_hover_text(tl!("Show it over the whole screen, from this slide")).clicked()
}

/// What a frame's keys and clicks ask of the show.
#[derive(Clone, Copy, PartialEq)]
enum Step {
    Next,
    Back,
    First,
    Last,
    End,
}

/// The steps of the keys pressed: forward, back, the ends, and out.
fn steps(ctx: &egui::Context) -> Vec<Step> {
    ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Key { key, pressed: true, .. } => Some(*key),
                _ => None,
            })
            .filter_map(|key| match key {
                Key::ArrowRight | Key::ArrowDown | Key::PageDown | Key::Space | Key::Enter | Key::N => Some(Step::Next),
                Key::ArrowLeft | Key::ArrowUp | Key::PageUp | Key::Backspace | Key::P => Some(Step::Back),
                Key::Home => Some(Step::First),
                Key::End => Some(Step::Last),
                Key::Escape => Some(Step::End),
                _ => None,
            })
            .collect()
    })
}

/// Take `step`; false when the show ends with it: past the black end, or out.
fn take(show: &mut Show, step: Step) -> bool {
    let count = show.slides.len();
    show.at = match step {
        Step::Next if show.at >= count => return false,
        Step::Next => show.at + 1,
        Step::Back => show.at.saturating_sub(1),
        Step::First => 0,
        Step::Last => count.saturating_sub(1),
        Step::End => return false,
    };
    true
}

/// Draw the slide show in place of the window's interface; false when there is none to draw.
pub(crate) fn paint(app: &mut WordApp, ui: &mut Ui) -> bool {
    let Some(mut show) = app.agent.show.take() else { return false };
    let ctx = ui.ctx().clone();
    let mut asked = steps(&ctx);
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(Color32::BLACK)).show(ui, |ui| {
        let screen = ui.max_rect();
        let page = ui.interact(screen, ui.scope_id().with("slide"), egui::Sense::click());
        let count = show.slides.len();
        let name = crate::i18n::fmt(tl!("Slide {n} of {count}"), &[("n", &(show.at + 1).min(count).to_string()), ("count", &count.to_string())]);
        page.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        if page.clicked() {
            asked.push(Step::Next);
        }
        if show.at < count {
            let across = screen.width().min(screen.height() * WIDTH / HEIGHT);
            let width = pixels(&ctx, across);
            if !show.drawn.as_ref().is_some_and(|(at, w, _)| (*at, *w) == (show.at, width)) {
                show.drawn = picture(&ctx, &show.slides, show.at, width).map(|t| (show.at, width, t));
            }
            if let Some((_, _, texture)) = &show.drawn {
                let rect = egui::Rect::from_center_size(screen.center(), vec2(across, across * HEIGHT / WIDTH));
                let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                ui.painter().image(texture.id(), rect, whole, Color32::WHITE);
            }
        } else {
            let text = tl!("End of the slide show. Click to go back to the document.");
            ui.painter().text(screen.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(16.0), Color32::from_gray(200));
        }
        // Buttons while the pointer moves; without them the slide is all there is to see.
        let (now, moving) = ctx.input(|i| (i.time, i.pointer.delta() != egui::Vec2::ZERO));
        if moving {
            show.pointer = now;
        }
        let left = show.pointer + BUTTONS_FOR - now;
        if left > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            buttons(ui, screen, &name, &mut asked);
        } else {
            ctx.set_cursor_icon(egui::CursorIcon::None);
        }
    });
    let mut on = true;
    for step in asked {
        on = on && take(&mut show, step);
    }
    app.agent.show = Some(show);
    if !on {
        end(app);
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(500));
    true
}

/// Back, forward and out, at the bottom of the screen, with the slide's number.
fn buttons(ui: &mut Ui, screen: egui::Rect, name: &str, asked: &mut Vec<Step>) {
    let bar = egui::Rect::from_center_size(egui::pos2(screen.center().x, screen.bottom() - 36.0), vec2(360.0, 36.0));
    ui.painter().rect_filled(bar, 8.0, Color32::from_black_alpha(190));
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(bar.shrink(6.0)).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let white = |s: &str| egui::RichText::new(s).color(Color32::WHITE);
    for (label, step) in [(tl!("Back"), Step::Back), (tl!("Next"), Step::Next)] {
        if ui.add(egui::Button::new(white(label)).frame(false)).clicked() {
            asked.push(step);
        }
        ui.add_space(6.0);
    }
    ui.label(white(name));
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.add(egui::Button::new(white(tl!("End Show"))).frame(false)).clicked() {
            asked.push(Step::End);
        }
    });
}
