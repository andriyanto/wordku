//! WordCraft desktop app.
//!
//! Usage: `wordku [--control <port>] [--sample] [files…]`; `--help` prints `USAGE`.
//!
//! `--control <port>` (or `WORDCRAFT_CONTROL_PORT`) starts a localhost JSON-lines control server:
//! `{"id":1,"key":"…","method":"engine.execute","params":{"command":"text.insert","params":{"text":"Hi"}}}`.
//! Every request needs the key the app writes to `<settings>/control-key.<instance>` (mode 0600,
//! removed on exit). See `docs/control-protocol.md`.
#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod animations;
#[cfg(target_os = "linux")]
mod appimage_env;
#[cfg(target_os = "macos")]
mod apple_events;
#[cfg(target_os = "windows")]
mod caption;
mod cleartype;
mod clipboard;
mod control_server;
mod covers;
mod default_apps;
mod file_dialogs;
mod first_window;
#[cfg(any(target_os = "windows", target_os = "macos", test))]
mod graphics;
mod logging;
mod print;
mod region;
mod store;
#[cfg(target_os = "macos")]
mod traffic_lights;
mod user_name;

use warkah_engine::Session;
use warkah_ui_egui::{
    Services, UiState, WordApp,
    window_geometry::{RawWindowState, WindowGeometry, reachable, take_rescue},
};

/// The app, the restored window geometry (or, with none, the default: no position) until the
/// first frame that knows the monitor has checked it, the control server's key file (removed on
/// exit), the file dialogs the app asked for, this frame's raw host window state and, on macOS,
/// the documents opened from Finder.
struct App(
    WordApp,
    Option<WindowGeometry>,
    Option<control_server::KeyFile>,
    file_dialogs::Launcher,
    // The host's answer for this frame. `InputState` still describes the last painted frame on
    // a hidden logic tick.
    RawWindowState,
    #[cfg(target_os = "macos")] fmv_macos_events::Inbox,
);

impl eframe::App for App {
    /// Advances one desktop frame: polls Finder events on macOS, runs the app and its file dialogs,
    /// fits or rescues the window and maximizes it after opening, then gates a close or quit request
    /// on unsaved changes and active printing.
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        log_start_frame(ctx);
        #[cfg(target_os = "macos")]
        apple_events::poll(&self.5, &mut self.0, ctx);
        self.0.logic(ctx);
        #[cfg(target_os = "windows")]
        caption::follow_theme(ctx, frame);
        self.3.show(frame, file_dialogs::first_window_asks(self.0.active_viewport()));
        let mut window = self.4;
        // A new document window opens on the monitor of the window focused last, measured on the
        // monitors themselves: egui reports a monitor's size, not where it is.
        self.0.set_monitors(monitor_rects(frame));
        // Only until the off-screen check below has run: it is the one reader.
        if self.1.is_some() {
            let (on_a_monitor, primary_monitor_rect) = monitor_geometry(frame, ctx.pixels_per_point());
            window.on_a_monitor = on_a_monitor;
            window.primary_monitor_rect = primary_monitor_rect;
        }
        // A window that doesn't fit on its screen (the default size on a laptop) shrinks to fit
        // there, so all of the scroll bar can be dragged (#1215). Checked on the frame that first
        // knows the monitor: the off-screen check below takes the pending geometry then.
        if let Some((pos, size)) = self.1.and_then(|g| g.fit_on_monitor(&window)) {
            log::info!("window: shrunk to fit its monitor, {size:?} at {pos:?}");
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
            let b = self.0.window_builder().clone().with_inner_size(size);
            self.0.set_window_builder(b);
        }
        // The geometry saved for the next start is the active window's.
        let prev = self.0.ui.window;
        // Another document window's state is the one it last painted with: the host reports only
        // the root window's for this frame.
        let active = self.0.active_viewport();
        let tracked = if active == egui::ViewportId::ROOT {
            window
        } else {
            ctx.input_for(active, |i| RawWindowState::from_viewport(Some(i.viewport()), Some(i.viewport_rect())))
        };
        self.0.ui.window = WindowGeometry::track(prev, &tracked);
        // The first frame, once the monitor is known (as `take_rescue` waits for): maximize a
        // window that opened at its normal size so it never flashed on screen half-opened.
        let maximize = self.1.and_then(|g| g.maximize_after_open()).filter(|_| window.monitor_size.is_some());
        if let Some(pos) = take_rescue(&mut self.1, &window) {
            log::info!("window: moved onto a monitor, at {pos:?}");
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
        }
        if let Some(command) = maximize {
            log::info!("window: maximized after opening");
            ctx.send_viewport_cmd(command);
        }
        // The window's close button: with other windows open only this window closes (the app
        // handles that while drawing it); the last one quits, asking first about unsaved changes
        // (`WordApp::close_requested`).
        let closing = ctx.input(|i| i.viewport().close_requested());
        if closing && (self.0.closes_a_window() || !self.0.close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        } else if (closing || self.0.quit_requested) && !self.0.printing.busy() {
            // On macOS, letting eframe drop the window inside `-[NSApplication run]` aborts in
            // `-[_NSTouchBarFinderObservation invalidate]`. Command-Q calls `terminate:`. Once
            // the close is allowed, take that path instead of dropping the window on this turn.
            #[cfg(target_os = "macos")]
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.0.quit_requested = false;
                schedule_macos_terminate(&mut self.0, self.2.as_ref());
            }
            #[cfg(not(target_os = "macos"))]
            if self.0.quit_requested {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
    /// Records this frame's native window state before forwarding the hook, so logic never reads a
    /// stale inner rectangle from a hidden tick.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        // Keep this frame's native window state. `logic` must not read the last painted
        // `InputState` when a hidden Wayland tick reports no fresh inner rect.
        self.4 = RawWindowState::from_raw(raw);
        self.0.raw_input_hook(ctx, raw);
    }
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.0.ui(ui);
        self.3.show(frame, file_dialogs::first_window_asks(self.0.active_viewport()));
        log_start_frame_drawn(ui.ctx(), frame);
    }
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        window_background(visuals)
    }
    fn on_exit(&mut self) {
        print::finish_pending_jobs();
        self.0.session.finish_recovery();
        save_prefs(&self.0);
        if let Some(key_file) = &self.2 {
            key_file.remove();
        }
        control_server::remove_agent_keys();
    }
}

/// Every monitor's rectangle in physical pixels, the desktop's shared coordinates. Empty where
/// the platform can't list them (Wayland, headless).
fn monitor_rects(frame: &eframe::Frame) -> Vec<egui::Rect> {
    let Some(w) = frame.winit_window() else { return Vec::new() };
    w.available_monitors()
        .map(|m| {
            let (pos, size) = (m.position(), m.size());
            egui::Rect::from_min_size(egui::pos2(pos.x as f32, pos.y as f32), egui::vec2(size.width as f32, size.height as f32))
        })
        .filter(|r| r.is_finite() && r.is_positive())
        .collect()
}

/// Whether a grippable part of the window is on a monitor, and the primary monitor bounds.
/// Winit reports physical pixels; egui positions use points. `None` where the platform cannot
/// report the window or primary monitor (Wayland, headless).
fn monitor_geometry(frame: &eframe::Frame, pixels_per_point: f32) -> (Option<bool>, Option<egui::Rect>) {
    let Some(w) = frame.winit_window() else {
        return (None, None);
    };
    if !pixels_per_point.is_finite() || pixels_per_point <= 0.0 {
        return (None, None);
    }
    let Some(pos) = w.outer_position().ok() else {
        return (None, None);
    };
    let size = w.outer_size();
    let physical_rect = |(x, y): (i32, i32), (width, height): (u32, u32)| {
        egui::Rect::from_min_size(egui::pos2(x as f32, y as f32), egui::vec2(width as f32, height as f32))
    };
    let monitors: Vec<egui::Rect> =
        w.available_monitors().map(|m| physical_rect((m.position().x, m.position().y), (m.size().width, m.size().height))).collect();
    let on_a_monitor = (!monitors.is_empty()).then(|| reachable(physical_rect((pos.x, pos.y), (size.width, size.height)), &monitors));
    let primary_monitor_rect = w.primary_monitor().map(|m| {
        let pos = m.position();
        let size = m.size();
        egui::Rect::from_min_size(
            egui::pos2(pos.x as f32, pos.y as f32) / pixels_per_point,
            egui::vec2(size.width as f32, size.height as f32) / pixels_per_point,
        )
    });
    (on_a_monitor, primary_monitor_rect)
}

/// Quit the way Command-Q does, on the next turn of the main queue.
///
/// Called when the window is closing. Doing it on the next turn lets the close
/// button's display cycle finish while the window still exists; `terminate:`
/// then ends the process. Preferences are written and the control key file is
/// removed first, as `on_exit` does, because a fallback [`std::process::exit`]
/// skips `on_exit`. A second close while a quit is already scheduled is ignored.
#[cfg(target_os = "macos")]
fn schedule_macos_terminate(app: &mut WordApp, key_file: Option<&control_server::KeyFile>) {
    use std::sync::atomic::{AtomicBool, Ordering};
    if app.printing.busy() {
        return;
    }
    static QUIT: AtomicBool = AtomicBool::new(false);
    if QUIT.swap(true, Ordering::Relaxed) {
        return;
    }
    log::info!("window close: quitting");
    // This path can bypass on_exit. Join the owned workers before termination and cleanup.
    print::finish_pending_jobs();
    app.session.finish_recovery();
    save_prefs(app);
    if let Some(key_file) = key_file {
        key_file.remove();
    }
    control_server::remove_agent_keys();
    dispatch2::DispatchQueue::main().exec_async(|| {
        if let Some(mtm) = objc2::MainThreadMarker::new() {
            objc2_app_kit::NSApplication::sharedApplication(mtm).terminate(None);
        }
        // `terminate:` does not return when it succeeds. If it did, leave anyway:
        // staying up after the close was cancelled would trap the user in the window.
        std::process::exit(0);
    });
}

/// `ui.json` in the settings folder, which the MCP bridge also uses to find the control key.
fn prefs_path() -> Option<std::path::PathBuf> {
    warkah_control_key::settings_dir().map(|b| b.join("ui.json"))
}

/// Where the log files live: `logs` in the preferences folder (see `logging`).
fn log_dir() -> Option<std::path::PathBuf> {
    Some(prefs_path()?.parent()?.join("logs"))
}

/// `custom-dictionary.txt` in the settings folder: the words Add to Dictionary kept (#40).
fn user_dict_path() -> Option<std::path::PathBuf> {
    warkah_control_key::settings_dir().map(|b| b.join(warkah_engine::Session::USER_DICT_FILE))
}

fn load_user_dictionary(app: &mut WordApp) {
    if !prefs_enabled() {
        return;
    }
    if let Some(p) = user_dict_path() {
        warkah_proof::load_user_dictionary(&p);
        app.session.user_dict_path = Some(p);
    }
}

/// Runs without preferences (`WORDCRAFT_NO_PREFS`, agents' test runs) neither read nor write them.
fn prefs_enabled() -> bool {
    std::env::var_os("WORDCRAFT_NO_PREFS").is_none()
}

fn load_prefs(app: &mut WordApp) {
    if !prefs_enabled() {
        return;
    }
    if let Some(p) = prefs_path()
        && let Ok(bytes) = std::fs::read(&p)
        && let Some(ui) = UiState::from_json(&bytes)
    {
        app.apply_prefs(ui);
    }
}

/// Fonts the user added (#582) live in `fonts` in the settings folder: load them, and store fonts
/// added later there. Runs without preferences neither read nor keep them.
fn load_user_fonts() {
    if !prefs_enabled() {
        return;
    }
    let Some(dir) = warkah_control_key::settings_dir().map(|d| d.join("fonts")) else { return };
    let (loaded, skipped) = warkah_fonts::FontDb::global().load_user_fonts(&dir);
    if !loaded.is_empty() || !skipped.is_empty() {
        log::info!("user fonts: {} loaded, {} skipped from {}", loaded.len(), skipped.len(), dir.display());
    }
}

/// The saved preferences, read before the window opens for its geometry and, on Linux and the
/// BSDs, the display server (`load_prefs` runs after).
fn saved_ui() -> Option<UiState> {
    if !prefs_enabled() {
        return None;
    }
    let bytes = std::fs::read(prefs_path()?).ok()?;
    UiState::from_json(&bytes)
}

/// Whether the window runs through XWayland (X11) rather than native Wayland, and the log line
/// saying why. `WORDCRAFT_WAYLAND` wins (`0`, `false`, `no` or `off` asks for X11, any other value
/// for Wayland), then File › Options › Advanced › Linux display server (#2184). Automatic is X11
/// whenever there's an X server: winit has no file drag-and-drop on Wayland, so dropping files from
/// the file manager showed a "no" cursor. X11 is only forced with an X server (`DISPLAY`), and
/// unforced winit picks Wayland when it's there and X11 otherwise, so a choice that isn't
/// available falls back to the other instead of failing to start.
#[cfg(all(unix, not(target_os = "macos")))]
fn uses_x11(setting: warkah_ui_egui::DisplayServer, env: impl Fn(&str) -> Option<std::ffi::OsString>) -> (bool, String) {
    use warkah_ui_egui::DisplayServer;
    let set = |name: &str| env(name).is_some_and(|v| !v.is_empty());
    let (wanted, by) = match env("WORDCRAFT_WAYLAND") {
        Some(v) if matches!(v.to_string_lossy().trim().to_ascii_lowercase().as_str(), "0" | "false" | "no" | "off") => {
            (DisplayServer::X11, "WORDCRAFT_WAYLAND")
        }
        Some(_) => (DisplayServer::Wayland, "WORDCRAFT_WAYLAND"),
        None => (setting, "the setting"),
    };
    let x11 = wanted != DisplayServer::Wayland && set("DISPLAY");
    let runs = if x11 {
        "X11"
    } else if set("WAYLAND_DISPLAY") || set("WAYLAND_SOCKET") {
        "native Wayland"
    } else if set("DISPLAY") {
        "X11 (no Wayland)"
    } else {
        "neither (no Wayland or X server found)"
    };
    (x11, format!("display: {runs}; {} asks for {}", by, wanted.code()))
}

fn save_prefs(app: &WordApp) {
    if let Err(e) = try_save_prefs(app) {
        log::warn!("preferences: {e}");
    }
}

/// Saves the preferences and says why when it could not. `Ok(false)`: nothing was written
/// because preferences are switched off or there is no settings folder.
fn try_save_prefs(app: &WordApp) -> Result<bool, String> {
    if !prefs_enabled() {
        return Ok(false);
    }
    let Some(p) = prefs_path() else { return Ok(false) };
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let bytes = serde_json::to_vec_pretty(&app.prefs()).map_err(|e| format!("cannot serialize: {e}"))?;
    write_prefs(&p, &bytes).map_err(|e| format!("cannot save {}: {e}", p.display()))?;
    Ok(true)
}

/// Writes `bytes` to a sibling temporary file and renames it over `path`, so a failed or
/// interrupted write leaves the previous preferences in place.
fn write_prefs(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "ui.json".into());
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    let written = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

/// Native file dialogs, shown without blocking the window (`file_dialogs`, #94), File › Print
/// through the system spooler (`print`), the system clipboard's text, formatted copies,
/// pictures and format names (`clipboard`, #45, #584, #687, #833), the system's animation setting
/// (`animations`), and making WordCraft the default app for Word documents (`default_apps`, #295).
fn services(file_dialog: file_dialogs::Hook, ctx: &egui::Context) -> Services {
    Services {
        file_dialog: Some(file_dialog),
        printers: Some(print::discover()),
        print_native: Some(print::submit()),
        cancel_print: Some(print::cancel()),
        clipboard_picture: Some(Box::new(clipboard::picture)),
        make_default_app: default_apps::hook(),
        // Personal templates live in `Templates` in the settings folder (#2852), made on first save.
        templates_dir: warkah_control_key::settings_dir().map(|d| d.join("Templates")),
        cover_dirs: covers::dirs(),
        // AI Agent: Claude Code reaches the document through `wordku-cli mcp --connect`, on a
        // control channel of its own, opened the first time something is sent.
        agent_channel: Some(Box::new(|ctx| {
            let (port, requests) = control_server::start_agent(ctx.clone(), warkah_control_key::settings_dir().as_deref())?;
            Some(warkah_ui_egui::agent::AgentChannel { port, requests })
        })),
        agent_cli: std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join(if cfg!(windows) { "wordku-cli.exe" } else { "wordku-cli" }))),
        agent_dir: warkah_control_key::settings_dir().map(|d| d.join("agent")),
        agent_claude: None,
        open_file: Some(Box::new(|path| warkah_update::process::open(path.as_os_str()))),
        animations_enabled: Some(animations::hook(ctx)),
        clipboard_text: Some(Box::new(clipboard::text)),
        clipboard_html: Some(Box::new(clipboard::html)),
        set_clipboard_rich: Some(Box::new(clipboard::set_rich)),
        clipboard_wordku: Some(Box::new(clipboard::wordku)),
        clipboard_rtf: Some(Box::new(clipboard::rtf)),
        clipboard_formats: Some(Box::new(clipboard::formats)),
        save_prefs: Some(Box::new(try_save_prefs)),
        ..Default::default()
    }
}

/// Window, Dock and taskbar icon.
fn app_icon() -> Option<egui::IconData> {
    #[cfg(target_os = "macos")]
    let png: &[u8] = include_bytes!("../../../assets/app-icon/warkah-macos-512.png");
    #[cfg(not(target_os = "macos"))]
    let png: &[u8] = include_bytes!("../../../assets/app-icon/hicolor/256x256/apps/io.github.andriyanto.warkah.png");
    eframe::icon_data::from_png_bytes(png).map_err(|e| log::warn!("app icon: {e}")).ok()
}

const USAGE: &str = "\
wordku — the WordKu desktop app

USAGE:
  wordku [--sample] [--control PORT] [FILE…]

OPTIONS:
  --sample            open the sample document
  --control PORT      start the localhost control server on PORT, for agents and scripts
                      (or set WORDCRAFT_CONTROL_PORT); see docs/control-protocol.md
  --version           print the version
  -h, --help          print this help
";

/// The commit the build came from (short), or `dev`.
fn build_sha() -> &'static str {
    option_env!("WORDCRAFT_BUILD_SHA").map(|s| s.get(..8).unwrap_or(s)).unwrap_or("dev")
}

/// The arguments as text, and apart the files whose names aren't valid Unicode, such as a Latin-1
/// one (#1440). A `--control` port that isn't is an error.
fn text_args() -> (Vec<String>, Vec<std::path::PathBuf>) {
    let (mut args, mut files) = (Vec::new(), Vec::new());
    for (i, a) in std::env::args_os().skip(1).enumerate() {
        match a.into_string() {
            Ok(a) => args.push(a),
            Err(a) if args.last().is_some_and(|p| p == "--control") => {
                // Unlike `eprintln!`, never panics.
                let (n, lossy) = (i + 1, a.to_string_lossy());
                let _ = std::io::Write::write_fmt(&mut std::io::stderr(), format_args!("wordku: argument {n} is not valid Unicode: {lossy}\n"));
                std::process::exit(2);
            }
            Err(a) => files.push(a.into()),
        }
    }
    (args, files)
}

/// The arguments without the ones macOS adds when it launches an app (#1103): `-psn_0_12345`, and
/// the `-NS…` / `-Apple…` options (`-AppleLanguages (en)`, `-NSDocumentRevisionsDebugMode YES`) with
/// the value after each. They are not files, and opening them as files fails.
fn without_launch_args(args: Vec<String>) -> Vec<String> {
    let mut kept = Vec::with_capacity(args.len());
    let mut args = args.into_iter().peekable();
    while let Some(a) = args.next() {
        if a.starts_with("-psn_") {
            continue;
        }
        if a.starts_with("-NS") || a.starts_with("-Apple") {
            // Its value, unless the next argument is another flag.
            args.next_if(|v| !v.starts_with('-'));
            continue;
        }
        kept.push(a);
    }
    kept
}

/// Open a file whose name isn't valid Unicode (#1440). `file.open` takes its path as text, so it
/// gets the file's bytes under the lossy name, and the document then keeps the real path to save to.
/// The bytes are read as `file.open` reads a path: only a regular file, and at most 2 GB. A Word
/// template starts a new document instead ([`WordApp::open_from_platform`]), which has no path.
fn open_non_unicode(app: &mut WordApp, path: &std::path::Path) {
    let name = path.to_string_lossy();
    let opened = warkah_engine::io::read_document(path)
        .and_then(|bytes| app.open_from_platform(&name, Some(&warkah_engine::cmd::insert::base64_encode(&bytes))));
    match opened {
        // Not when it waits for a password: that open names the document itself.
        Ok(r) if r.get("pending").is_none() && !warkah_ui_egui::documents::is_word_template(&name) => app.session.path = Some(path.into()),
        Ok(_) => {}
        Err(e) => {
            app.report_open_failure(&name, &e);
        }
    }
}

/// Parses the command line, installs logging and the panic hook, restores preferences and window
/// geometry, opens requested documents or the Start screen, starts the control server when
/// asked, and runs the eframe event loop.
/// Logs the first frame's start, so a slow start shows up in the log (with the lines
/// [`log_start_frame_drawn`] writes).
fn log_start_frame(ctx: &egui::Context) {
    if ctx.cumulative_frame_nr() == 0 {
        log::info!("first frame: the window is shown once it is painted");
    }
}

/// The colour eframe clears the window to before the interface is drawn over it: the
/// interface's own background. eframe's default is a near-black grey, and on Windows the window
/// showed it for a moment as it opened and as it was maximized (about 0.3 s, through OpenGL and
/// DirectX 12 alike), before a frame covering all of it reached the screen.
fn window_background(visuals: &egui::Visuals) -> [f32; 4] {
    visuals.panel_fill.to_opaque().to_normalized_gamma_f32()
}

/// Logs the first frames once drawn, before eframe paints them: with [`log_start_frame`]'s
/// line for the next frame, the gap between them is the painting and showing. The size, scale
/// and visibility tell whether the window changed meanwhile.
fn log_start_frame_drawn(ctx: &egui::Context, frame: &eframe::Frame) {
    let nr = ctx.cumulative_frame_nr();
    if nr > 3 {
        return;
    }
    let visible = frame.winit_window().and_then(|w| w.is_visible());
    let size = frame.winit_window().map(|w| w.inner_size()).map(|s| (s.width, s.height));
    log::info!("frame {nr} drawn: {:?} px, scale {}, visible {visible:?}", size, ctx.pixels_per_point());
}

fn main() -> eframe::Result {
    #[cfg(windows)]
    if let Some(code) = print::isolated::helper_mode() {
        std::process::exit(code);
    }
    // Linux: before anything reads another program's AppImage variables, or a thread starts (#5653).
    #[cfg(target_os = "linux")]
    let start_over_failed = appimage_env::drop_inherited();
    // First, so the panic hook and every start-up warning are recorded (`logging`).
    let logger = logging::install();
    logging::install_panic_hook();
    #[cfg(target_os = "linux")]
    if let Some(e) = start_over_failed {
        log::error!("couldn't start again without another program's AppImage variables: {e}");
    }
    let mut control_port: Option<u16> = std::env::var("WORDCRAFT_CONTROL_PORT").ok().and_then(|p| p.parse().ok());
    let mut files = Vec::new();
    let mut sample = false;
    let (args, other_files) = text_args();
    // Only macOS (Finder / LaunchServices) adds these; elsewhere `-NS…` could be a real file name.
    let args = if cfg!(target_os = "macos") { without_launch_args(args) } else { args };
    let mut bad_control: Option<Option<String>> = None;
    let mut args = args.into_iter().peekable();
    while let Some(a) = args.next() {
        match a.as_str() {
            // A flag after `--control` stays a flag; a bad or missing port is an error (#1426).
            "--control" => {
                let port = args.next_if(|p| p.strip_prefix('-').is_none_or(|n| n.starts_with(|c: char| c.is_ascii_digit())));
                match port.as_deref().and_then(|p| p.parse::<std::num::NonZeroU16>().ok()) {
                    Some(p) => control_port = Some(p.get()),
                    None => bad_control = Some(port),
                }
            }
            "--sample" => sample = true,
            "--version" => {
                println!("wordku {} ({})", env!("CARGO_PKG_VERSION"), build_sha());
                return Ok(());
            }
            // Before the window opens (#968). Unlike `print!`, a closed stdout can't panic.
            "--help" | "-h" => {
                let _ = std::io::Write::write_all(&mut std::io::stdout(), USAGE.as_bytes());
                return Ok(());
            }
            _ => files.push(a),
        }
    }
    // After the loop, so `--version` later on the line still wins. Unlike `eprintln!`, never panics.
    if let Some(port) = bad_control {
        let got = port.map(|p| format!(", got {p:?}")).unwrap_or_default();
        let _ = std::io::Write::write_fmt(&mut std::io::stderr(), format_args!("wordku: --control needs a port number from 1 to 65535{got}\n"));
        std::process::exit(2);
    }
    // The log file lives in the settings directory, next to the preferences; opened after the
    // arguments, so `--version` leaves no file behind. Records logged until now are written to it
    // first. Runs without preferences (agents' test runs) log to standard error only, so they
    // don't rotate away the user's own logs.
    if let Some(logger) = logger {
        match log_dir().filter(|_| prefs_enabled()) {
            Some(dir) => match logger.attach_dir(&dir) {
                Ok(path) => log::info!("WordKu {} ({}), log file {}", env!("CARGO_PKG_VERSION"), build_sha(), path.display()),
                // Standard error only by now (`attach_dir` gave up on the file); unlike `eprintln!`, never panics.
                Err(e) => log::warn!("no log file: {e}"),
            },
            None => logger.no_file(),
        }
    }
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("WordKu")
            .with_app_id("io.github.andriyanto.warkah")
            .with_inner_size([1440.0, 920.0])
            .with_min_inner_size([760.0, 480.0])
            .with_drag_and_drop(true)
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false),
        ..Default::default()
    };
    if let Some(icon) = app_icon() {
        options.viewport = options.viewport.with_icon(icon);
    }
    // Every document window's caption is coloured as it is made.
    #[cfg(target_os = "windows")]
    {
        options.viewport_hooks = Some(std::sync::Arc::new(caption::NewWindows));
    }
    // Before eframe creates the wgpu instance: default Windows to DirectX 12 only, or OpenGL when
    // DirectX 12 has no GPU driver or this is a 32-bit build, and compile DirectX 12 shaders with
    // FXC, which needs no DLL of ours (#603; see graphics.rs).
    #[cfg(target_os = "windows")]
    graphics::configure(&mut options, eframe::wgpu::Backends::from_env());
    // Intel Macs: Metal's compiler aborts on wgpu's indirect-validation shaders (#2652). An x86_64
    // build under Rosetta on Apple silicon keeps them (#5199).
    #[cfg(target_os = "macos")]
    graphics::configure_indirect_validation(&mut options, graphics::skips_indirect_validation(true, cfg!(target_arch = "x86_64")));
    load_user_fonts();
    // The interface may use the system font (Segoe UI, SF Pro…) when the person chooses it, the
    // default. Runs without preferences (agents' test runs) keep the bundled Inter, so their
    // screenshots look the same on every machine.
    if prefs_enabled() {
        warkah_ui_egui::theme::allow_system_ui_font();
        // Page and interface text with ClearType's subpixel edges where Windows draws its own
        // text so. The interface needs a graphics device that blends each colour on its own;
        // without one its text keeps grey edges.
        let cleartype = cleartype::system_order();
        warkah_ui_egui::canvas::set_subpixel_text(cleartype);
        #[cfg(target_os = "windows")]
        if let Some(order) = cleartype {
            use warkah_ui_egui::canvas::SubpixelOrder;
            eframe::egui_wgpu::want_lcd_text(Some(match order {
                SubpixelOrder::Rgb => eframe::egui::epaint::text::LcdOrder::Rgb,
                SubpixelOrder::Bgr => eframe::egui::epaint::text::LcdOrder::Bgr,
            }));
            graphics::configure_dual_source_blending(&mut options);
        }
    }
    // Windows opened for further documents start like the first one, before its saved place.
    let window_builder = options.viewport.clone();
    let saved = saved_ui();
    let restored = saved.as_ref().and_then(|ui| ui.window?.sanitized());
    if let Some(window) = restored {
        options.viewport = window.apply(options.viewport);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let (x11, why) = uses_x11(saved.as_ref().map(|ui| ui.display_server).unwrap_or_default(), |name| std::env::var_os(name));
        log::info!("{why}");
        if x11 {
            options.event_loop_builder = Some(Box::new(|b| {
                use winit::platform::x11::EventLoopBuilderExtX11;
                b.with_x11();
            }));
        }
    }
    // Registered before the event loop starts, so it catches the Finder event that launched us as
    // well as later ones. Lives until the event loop returns; the app creator only borrows it.
    #[cfg(target_os = "macos")]
    let apple_events = apple_events::AppleEvents::install();
    #[cfg(target_os = "macos")]
    let apple_events = &apple_events;
    eframe::run_native(
        "WordKu",
        options,
        Box::new(move |cc| {
            // The system region picks the new document's paper, the units and the decimal
            // separator (#838).
            let region = region::system();
            let doc = if sample { warkah_engine::sample::sample_document() } else { warkah_engine::blank_document(&region) };
            let (file_dialog, dialogs) = file_dialogs::hook(&cc.egui_ctx);
            let mut session = Session::new(doc);
            session.system_region = region;
            let mut app = WordApp::new(session, services(file_dialog, &cc.egui_ctx));
            if store::is_store_copy() {
                // The Store updates its own copy.
                app.set_store_page(store::PAGE);
            } else {
                // A newer version is announced in the first window only: a copy started while
                // another runs does not check at start (Help ▸ Check for Updates… still does).
                static PRESENCE: std::sync::OnceLock<first_window::Presence> = std::sync::OnceLock::new();
                let first = match warkah_control_key::settings_dir() {
                    Some(dir) => PRESENCE.get_or_init(|| first_window::claim(&dir)).first,
                    None => true,
                };
                app.set_startup_update_check(first);
            }
            load_prefs(&mut app);
            // Comments and tracked changes go under the computer's user name, unless the person
            // set one in File › Options. Runs without preferences (agents' tests) keep the
            // built-in name, so their output doesn't depend on the machine.
            if prefs_enabled() {
                user_name::apply(&mut app.session.author, user_name::system());
            }
            load_user_dictionary(&mut app);
            // Language packs from the suite's font store; an Install click is the person's own.
            warkah_engine::packs::use_font_store(true);
            // A region chosen in File › Options replaces the system's for the first blank
            // document too (#838).
            if !sample && app.session.prefs.region.is_some() {
                let doc = app.session.blank_document();
                app.replace_startup_document(doc);
            }
            app.watch_desktop_theme(&cc.egui_ctx);
            if prefs_enabled()
                && let Some(dir) = warkah_control_key::settings_dir()
            {
                let ctx = cc.egui_ctx.clone();
                if let Err(e) = app.session.enable_recovery(dir.join("recovery"), std::sync::Arc::new(move || ctx.request_repaint())) {
                    log::warn!("local recovery unavailable: {e}");
                }
                // A file being read is named in a marker there, so a crash while reading it is
                // reported on the next start: here, for an earlier run's crash.
                warkah_engine::open_watch::enable(dir.join("opening"));
                app.report_interrupted_opens(&warkah_engine::open_watch::interrupted());
            }
            app.ui.window = restored;
            app.set_window_builder(window_builder);
            app.integrated_titlebar = cfg!(target_os = "macos");
            #[cfg(target_os = "macos")]
            if let Some(bar) = traffic_lights::title_bar() {
                log::info!("title bar: {bar:?}");
                app.mac_titlebar = bar;
            }
            let mut key_file = None;
            if let Some(port) = control_port
                && let Some((rx, file)) = control_server::start(port, cc.egui_ctx.clone(), warkah_control_key::settings_dir().as_deref())
            {
                app = app.with_control(rx);
                key_file = file;
            }
            // Nothing to open (no files, no sample, no control channel driving the editor): start
            // on File › Home, as Word does (#766), unless the Start screen option is off. Files
            // macOS hands over later open on top of it and close it (`apple_events`).
            if files.is_empty() && other_files.is_empty() && !sample && control_port.is_none() {
                app.start_screen();
            }
            // A Word template named here starts a new document based on it (#3433).
            for f in files {
                if let Err(e) = app.open_from_platform(&f, None) {
                    app.report_open_failure(&f, &e);
                }
            }
            for f in other_files {
                open_non_unicode(&mut app, &f);
            }
            Ok(Box::new(App(
                app,
                // With nothing restored, the window the system placed is checked all the same.
                Some(restored.unwrap_or_default()),
                key_file,
                dialogs,
                RawWindowState::default(),
                #[cfg(target_os = "macos")]
                apple_events.connect(&cc.egui_ctx),
            )))
        }),
    )
}

// Not on macOS: APFS refuses file names that aren't valid UTF-8, so no such file can exist there.
#[cfg(all(test, unix, not(target_os = "macos")))]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStringExt;

    #[test]
    fn a_file_whose_name_isnt_unicode_opens_and_saves_back_to_itself() {
        let dir = std::env::temp_dir().join(format!("wc-app-non-utf8-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(std::ffi::OsString::from_vec(b"caf\xe9.txt".to_vec()));
        std::fs::write(&path, "Bonjour").unwrap();

        let mut app = WordApp::new(Session::new(warkah_doc::Document::new()), Services::default());
        open_non_unicode(&mut app, &path);
        assert_eq!(app.session.doc.plain_text(warkah_doc::StoryRef::Body).trim(), "Bonjour");
        assert_eq!(app.session.path.as_deref(), Some(path.as_path()));

        app.run("caret.docEnd", serde_json::json!({})).unwrap();
        app.run("text.insert", serde_json::json!({"text": " encore"})).unwrap();
        app.run("file.save", serde_json::json!({})).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("Bonjour encore"));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "a second file was written");

        // A file that can't be read is a warning, as one that fails to open by name is.
        open_non_unicode(&mut app, &dir.join(std::ffi::OsString::from_vec(b"gon\xe9.txt".to_vec())));
        assert_eq!(app.session.path.as_deref(), Some(path.as_path()));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// #2184: `WORDCRAFT_WAYLAND` beats the setting, Automatic keeps XWayland where there's an X
    /// server, and a choice that isn't available falls back to the other.
    #[test]
    fn the_display_server_follows_the_variable_then_the_setting() {
        use warkah_ui_egui::DisplayServer::{Auto, Wayland, X11};
        let x11 = |setting, vars: &[(&str, &str)]| {
            uses_x11(setting, |name| vars.iter().find(|(k, _)| *k == name).map(|(_, v)| std::ffi::OsString::from(v))).0
        };
        let both = [("DISPLAY", ":0"), ("WAYLAND_DISPLAY", "wayland-0")];
        assert!(x11(Auto, &both), "Automatic keeps XWayland, for file drag-and-drop");
        assert!(x11(X11, &both));
        assert!(!x11(Wayland, &both));
        for (value, wants_x11) in [("1", false), ("", false), ("yes", false), ("0", true), (" Off ", true), ("FALSE", true), ("no", true)] {
            let vars = [both[0], both[1], ("WORDCRAFT_WAYLAND", value)];
            for setting in [Auto, Wayland, X11] {
                assert_eq!(x11(setting, &vars), wants_x11, "WORDCRAFT_WAYLAND={value:?} beats {setting:?}");
            }
        }
        // Without an X server X11 isn't forced: winit connects to Wayland instead of failing.
        let wayland_only = [("WAYLAND_DISPLAY", "wayland-0"), ("DISPLAY", "")];
        assert!(!x11(X11, &wayland_only) && !x11(Auto, &wayland_only));
        // Without Wayland, Wayland isn't forced either: unforced winit picks X11.
        let (forced, why) = uses_x11(Wayland, |name| (name == "DISPLAY").then(|| ":0".into()));
        assert!(!forced && why.contains("X11 (no Wayland)"), "{why}");
    }

    /// A named pipe or a device under such a name is a warning, not a read: the pipe blocked
    /// start-up until something wrote to it, and `/dev/zero` read until memory ran out.
    #[test]
    fn a_pipe_or_device_whose_name_isnt_unicode_is_not_read() {
        let dir = std::env::temp_dir().join(format!("wc-app-non-utf8-dev-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fifo = dir.join(std::ffi::OsString::from_vec(b"fif\xe9.txt".to_vec()));
        if !std::process::Command::new("mkfifo").arg(&fifo).status().is_ok_and(|s| s.success()) {
            let _ = std::fs::remove_dir_all(&dir);
            eprintln!("mkfifo unavailable; skipping");
            return;
        }
        let zero = dir.join(std::ffi::OsString::from_vec(b"z\xe9ro.txt".to_vec()));
        std::os::unix::fs::symlink("/dev/zero", &zero).unwrap();
        // If the open blocks on the pipe, a writer comes after 10 s, so the test fails rather than hangs.
        let unblock = fifo.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(10));
            let _ = std::fs::OpenOptions::new().write(true).open(unblock);
        });

        let mut app = WordApp::new(Session::new(warkah_doc::Document::new()), Services::default());
        app.run("text.insert", serde_json::json!({"text": "kept"})).unwrap();
        for p in [&fifo, &zero] {
            let started = std::time::Instant::now();
            open_non_unicode(&mut app, p);
            assert!(started.elapsed() < std::time::Duration::from_secs(5), "{p:?} took {:?}", started.elapsed());
            assert_eq!(app.session.path, None, "{p:?}");
            assert!(app.session.doc.plain_text(warkah_doc::StoryRef::Body).contains("kept"), "{p:?}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(all(test, not(target_os = "macos")))]
mod startup_tests {
    use super::{App, Services, Session, WordApp, file_dialogs};
    use warkah_ui_egui::window_geometry::RawWindowState;

    /// The window is cleared to the interface's background, not eframe's near-black default,
    /// which showed as a black window for a moment while it opened (Windows).
    #[test]
    fn the_window_is_cleared_to_the_interface_background() {
        let ctx = egui::Context::default();
        let app = App(
            WordApp::new(Session::new(warkah_doc::Document::new()), Services::default()),
            None,
            None,
            file_dialogs::hook(&ctx).1,
            RawWindowState::default(),
        );
        for visuals in [egui::Visuals::light(), egui::Visuals::dark()] {
            let [r, g, b, a] = eframe::App::clear_color(&app, &visuals);
            let fill = visuals.panel_fill.to_normalized_gamma_f32();
            assert_eq!([r, g, b], [fill[0], fill[1], fill[2]]);
            assert_eq!(a, 1.0, "opaque");
        }
        let [r, g, b, _] = eframe::App::clear_color(&app, &egui::Visuals::light());
        assert!(r.min(g).min(b) > 0.5, "a light interface opens light, not black: {r} {g} {b}");
    }
}

#[cfg(test)]
mod launch_arg_tests {
    use super::without_launch_args;

    fn strip(args: &[&str]) -> Vec<String> {
        without_launch_args(args.iter().map(|a| a.to_string()).collect())
    }

    #[test]
    fn macos_launch_arguments_are_not_files() {
        assert_eq!(strip(&["-psn_0_12345", "a.docx"]), ["a.docx"]);
        assert_eq!(strip(&["-AppleLanguages", "(en)", "a.docx"]), ["a.docx"]);
        assert_eq!(strip(&["a.docx", "-NSDocumentRevisionsDebugMode", "YES", "b.docx"]), ["a.docx", "b.docx"]);
        // A flag with no value after it, or followed by another flag, takes nothing with it.
        assert_eq!(strip(&["a.docx", "-AppleLocale"]), ["a.docx"]);
        assert_eq!(strip(&["-NSFoo", "--sample", "a.docx"]), ["--sample", "a.docx"]);
    }

    #[test]
    fn real_arguments_are_kept() {
        assert_eq!(strip(&["--control", "7981", "--sample", "-h"]), ["--control", "7981", "--sample", "-h"]);
        // Files whose names merely start like a launch argument keep their place when they are paths.
        assert_eq!(strip(&["./-psn_x.docx", "Apple.docx", "-", "-nsfoo"]), ["./-psn_x.docx", "Apple.docx", "-", "-nsfoo"]);
        assert!(strip(&[]).is_empty());
    }
}

#[cfg(test)]
mod prefs_tests {
    use super::write_prefs;

    #[test]
    fn failed_preferences_write_keeps_the_old_file_and_reports_the_error() {
        let dir = std::env::temp_dir().join(format!("wordcraft-prefs-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ui.json");
        std::fs::write(&path, b"old").unwrap();
        write_prefs(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        // A directory squatting on the temporary name makes the preparation step fail.
        std::fs::create_dir(dir.join(format!(".ui.json.{}.tmp", std::process::id()))).unwrap();
        assert!(write_prefs(&path, b"newer").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
