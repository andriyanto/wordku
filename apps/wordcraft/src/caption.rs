//! The caption Windows draws above the window takes the theme's header colour, as the title bar
//! under it does: blue in the light theme, the system's own in the dark one. Windows 11 only;
//! Windows 10 has no such setting and ignores the call.

use std::sync::atomic::{AtomicU8, Ordering};

use eframe::egui;
use winit::platform::windows::{Color, WindowExtWindows as _};
use wordcraft_ui_egui::theme::Tokens;

const UNKNOWN: u8 = 0;
const LIGHT: u8 = 1;
const DARK: u8 = 2;

/// The theme the captions were last coloured for.
static THEME: AtomicU8 = AtomicU8::new(UNKNOWN);

/// Recolours the first window's caption when the theme changed. A second document window that is
/// already open keeps the caption it was made with: eframe hands out only the first window.
pub fn follow_theme(ctx: &egui::Context, frame: &eframe::Frame) {
    let now = if Tokens::get(ctx).dark { DARK } else { LIGHT };
    let Some(window) = frame.winit_window() else { return };
    if THEME.swap(now, Ordering::Relaxed) != now {
        paint(window, now);
    }
}

/// Colours the caption of every window made after the first frame (more document windows).
pub struct NewWindows;

impl eframe::ViewportHooks for NewWindows {
    fn window_created(&self, _viewport: egui::ViewportId, window: &winit::window::Window) {
        paint(window, THEME.load(Ordering::Relaxed));
    }
}

fn paint(window: &winit::window::Window, theme: u8) {
    let (background, text) = match theme {
        LIGHT => {
            let t = Tokens::light();
            (color(t.title_bar), color(t.on_title_bar().text))
        }
        DARK => (Color::SYSTEM_DEFAULT, Color::SYSTEM_DEFAULT),
        _ => return,
    };
    window.set_title_background_color(Some(background));
    window.set_title_text_color(text);
}

fn color(c: egui::Color32) -> Color {
    Color::from_rgb(c.r(), c.g(), c.b())
}
