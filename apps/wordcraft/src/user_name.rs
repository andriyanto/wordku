//! The name of the person signed in to the computer, as WordKu's default user name: new comments
//! and tracked changes are recorded under it, and its initials show in the title bar. A name the
//! person typed in File › Options › General is kept and wins over this one.
//!
//! - Windows: the display name of the signed-in account (the one the sign-in screen shows,
//!   `HKLM\…\Authentication\LogonUI`), when that screen's last account is this one; otherwise
//!   the account name (`USERNAME`).
//! - macOS: the account's full name (`id -F`), otherwise the short name (`USER`).
//! - Linux and the BSDs: the full name in the account's `/etc/passwd` entry, otherwise the login
//!   name (`USER`, `LOGNAME`).

use wordcraft_engine::Session;

/// The signed-in person's name, cleaned like a name typed in File › Options; `None` when the
/// system doesn't say.
pub fn system() -> Option<String> {
    let name = full_name().or_else(login)?;
    wordcraft_engine::cmd::file::normalize_author(&name).ok()
}

/// Replaces WordKu's built-in user name with the system's. A name of the person's own (typed in
/// File › Options and saved) stays, and so does one they cleared on purpose (#4368). Earlier
/// versions saved the built-in name with the preferences, so a saved "WordKu User" counts as
/// built-in too.
pub fn apply(author: &mut String, system: Option<String>) {
    if author == Session::DEFAULT_AUTHOR
        && let Some(name) = system
    {
        *author = name;
    }
}

/// The account's login name from the environment.
fn login() -> Option<String> {
    let keys: &[&str] = if cfg!(target_os = "windows") { &["USERNAME"] } else { &["USER", "LOGNAME"] };
    keys.iter().filter_map(|k| std::env::var(k).ok()).map(|v| v.trim().to_string()).find(|v| !v.is_empty())
}

#[cfg(target_os = "windows")]
fn full_name() -> Option<String> {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    let key = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Authentication\\LogonUI").ok()?;
    let sam: String = key.get_value("LastLoggedOnSAMUser").ok()?;
    let display: String = key.get_value("LastLoggedOnDisplayName").ok()?;
    windows_display(&sam, &display, &login()?)
}

#[cfg(target_os = "macos")]
fn full_name() -> Option<String> {
    let out = std::process::Command::new("/usr/bin/id").arg("-F").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let name = String::from_utf8(out.stdout).ok()?;
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn full_name() -> Option<String> {
    // A passwd file is small; a huge one is not read whole.
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open("/etc/passwd").ok()?.take(4 << 20).read_to_string(&mut text).ok()?;
    passwd_full_name(&text, &login()?)
}

/// The sign-in screen's display name, when its last account (`DOMAIN\name` in
/// `LastLoggedOnSAMUser`) is the one running WordKu: on a shared computer, someone else's name
/// must not be taken.
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
fn windows_display(sam: &str, display: &str, login: &str) -> Option<String> {
    let account = sam.rsplit('\\').next()?.trim();
    let display = display.trim();
    (account.eq_ignore_ascii_case(login.trim()) && !display.is_empty()).then(|| display.to_string())
}

/// The full name in `login`'s passwd entry: the first comma-separated part of the fifth field
/// (GECOS). `None` when there is no entry or no name in it.
#[cfg_attr(any(target_os = "windows", target_os = "macos"), allow(dead_code))]
fn passwd_full_name(passwd: &str, login: &str) -> Option<String> {
    let entry = passwd.lines().find(|l| l.split(':').next() == Some(login))?;
    let gecos = entry.split(':').nth(4)?;
    let name = gecos.split(',').next()?.trim();
    (!name.is_empty()).then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_name_replaces_only_the_built_in_one() {
        let mut built_in = Session::DEFAULT_AUTHOR.to_string();
        apply(&mut built_in, Some("Andriyanto".into()));
        assert_eq!(built_in, "Andriyanto");

        let mut own = "Ir. Andriyanto".to_string();
        apply(&mut own, Some("andri".into()));
        assert_eq!(own, "Ir. Andriyanto", "a name typed in File › Options stays");

        let mut cleared = String::new();
        apply(&mut cleared, Some("andri".into()));
        assert_eq!(cleared, "", "a name cleared on purpose stays cleared");

        let mut unknown = Session::DEFAULT_AUTHOR.to_string();
        apply(&mut unknown, None);
        assert_eq!(unknown, Session::DEFAULT_AUTHOR, "without a system name the built-in one stays");
    }

    #[test]
    fn the_passwd_entry_gives_the_full_name() {
        let passwd = "root:x:0:0:root:/root:/bin/bash\nandri:x:1000:1000:Andriyanto Putra,,,:/home/andri:/bin/bash\nsvc:x:998:998::/var/svc:/usr/sbin/nologin\n";
        assert_eq!(passwd_full_name(passwd, "andri").as_deref(), Some("Andriyanto Putra"));
        assert_eq!(passwd_full_name(passwd, "svc"), None, "no name in the entry");
        assert_eq!(passwd_full_name(passwd, "andr"), None, "a login is matched whole");
        assert_eq!(passwd_full_name("garbage", "andri"), None);
    }

    #[test]
    fn the_sign_in_name_is_taken_only_for_this_account() {
        assert_eq!(windows_display("LAPTOP-1\\andri", "Andriyanto", "andri").as_deref(), Some("Andriyanto"));
        assert_eq!(windows_display(".\\Andri", "Andriyanto", "andri").as_deref(), Some("Andriyanto"), "case does not matter");
        assert_eq!(windows_display("LAPTOP-1\\budi", "Budi", "andri"), None, "someone else's sign-in");
        assert_eq!(windows_display("LAPTOP-1\\andri", "  ", "andri"), None);
    }
}
