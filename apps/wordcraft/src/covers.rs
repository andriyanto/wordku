//! Where Insert › Cover Page finds its templates: the folder installed with the app, then the
//! user's own `Cover Pages` folder in the settings folder.

use std::path::PathBuf;

/// The folder name next to the program (Windows, the portable zip and the tar.gz) and in the
/// settings folder.
const FOLDER: &str = "Cover Pages";

/// The cover folders, installed first. The user's own is made if it isn't there, so it can be
/// found and filled.
pub fn dirs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    out.extend(installed());
    if let Some(own) = wordcraft_control_key::settings_dir().map(|d| d.join(FOLDER)) {
        // Without it the dialog still lists the installed ones.
        let _ = std::fs::create_dir_all(&own);
        out.push(own);
    }
    out
}

/// The covers installed with the app: `WORDKU_COVERS_DIR` if set (a build run from its source
/// tree), else the first of these that is a folder, from where the program is: `Cover Pages`
/// beside it, `../Resources/Cover Pages` (a macOS bundle), `../share/wordku/covers` (Linux
/// packages and the AppImage).
fn installed() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("WORDKU_COVERS_DIR").map(PathBuf::from).filter(|d| d.is_absolute() && d.is_dir()) {
        return Some(dir);
    }
    let exe = std::env::current_exe().ok()?;
    let exe = exe.canonicalize().unwrap_or(exe);
    let beside = exe.parent()?;
    let candidates =
        [beside.join(FOLDER), beside.join("..").join("Resources").join(FOLDER), beside.join("..").join("share").join("wordku").join("covers")];
    candidates.into_iter().find(|d| d.is_dir()).map(|d| d.canonicalize().unwrap_or(d))
}
