//! Is this the first copy of the program running?
//!
//! Each document opened from the desktop starts the program again, so "the first window" is a
//! question between processes. Every running copy keeps a shared lock on one file in the settings
//! folder for as long as it runs. A copy that could take the lock for itself alone at start found
//! nobody else there: it is the first. When every copy has closed, the next one is first again.
//!
//! The update check at start asks this, so that a newer version is announced once, in the first
//! window, and not again in every window opened after it.

use std::fs::File;
use std::path::Path;

/// The file every running copy holds, in the settings folder.
const FILE: &str = "running.lock";

/// A running copy's place among the others. Keep it for as long as the program runs: dropping it
/// lets a later copy find nobody there.
pub struct Presence {
    /// No other copy was running when this one started.
    pub first: bool,
    _held: Option<File>,
}

/// Takes this copy's place in `dir`. When the file can't be made or locked (no settings folder, a
/// file system without locks), the copy counts as the first: an announcement too many is better
/// than none.
pub fn claim(dir: &Path) -> Presence {
    let alone = Presence { first: true, _held: None };
    if std::fs::create_dir_all(dir).is_err() {
        return alone;
    }
    let Ok(file) = File::options().read(true).write(true).create(true).truncate(false).open(dir.join(FILE)) else {
        return alone;
    };
    // Alone on the file means nobody else is running. Then join the others' kind of hold, so the
    // next copy to start finds this one.
    let first = file.try_lock().is_ok();
    if first && file.unlock().is_err() {
        return alone;
    }
    if file.try_lock_shared().is_err() {
        // Another copy is between its two steps right now, or locks don't work here.
        return Presence { first, _held: None };
    }
    Presence { first, _held: Some(file) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("warkah-first-window-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// The first copy is first, the ones started while it runs are not, and once every copy has
    /// closed the next one is first again.
    #[test]
    fn only_a_copy_that_starts_alone_is_the_first() {
        let d = dir("alone");
        let a = claim(&d);
        assert!(a.first, "nobody else is running");
        let b = claim(&d);
        let c = claim(&d);
        assert!(!b.first && !c.first, "the first is still running");
        // The first window closes, another stays: a new one is still not the first.
        drop(a);
        let e = claim(&d);
        assert!(!e.first, "the second is still running");
        drop((b, c, e));
        assert!(claim(&d).first, "everything was closed");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A settings folder that can't be made leaves the check as it was: this copy announces.
    #[test]
    fn a_folder_that_cannot_be_used_counts_as_first() {
        let d = dir("blocked");
        std::fs::write(&d, "a file where the folder should be").unwrap();
        assert!(claim(&d).first);
        assert!(claim(&d).first, "and so does the next: nothing was held");
        let _ = std::fs::remove_file(&d);
    }
}
