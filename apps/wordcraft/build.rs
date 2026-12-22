//! Windows only: embed the app icon and version info (VERSIONINFO) into `wordku.exe`, so it
//! shows in Explorer, the taskbar, the Start menu and Alt-Tab.
//!
//! On every other target this does nothing. A missing resource compiler is a warning, so a
//! cross-compile from macOS or Linux still links, unless `WORDCRAFT_REQUIRE_WINRES=1` turns it
//! into an error (for release builds).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../assets/app-icon/wordcraft.ico");
    println!("cargo:rerun-if-changed=../../assets/app-icon/wordku-document.ico");
    println!("cargo:rerun-if-env-changed=WORDCRAFT_REQUIRE_WINRES");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    // Explorer counts icons in the order of their ids: the app's is 0, the documents' 1 (the
    // installer's `ProgId`s name it, packaging/windows/wordcraft.wxs).
    res.set_icon("../../assets/app-icon/wordcraft.ico")
        .set_icon_with_id("../../assets/app-icon/wordku-document.ico", "2")
        .set("ProductName", "WordKu")
        .set("FileDescription", "WordKu word processor")
        .set("CompanyName", "andriyanto")
        .set("LegalCopyright", "Copyright (c) ArtCraft Team and the WordCraft contributors; WordKu modifications by andriyanto. MIT OR Apache-2.0.")
        .set("OriginalFilename", "wordku.exe")
        .set("InternalName", "wordku");
    if let Err(e) = res.compile() {
        if std::env::var_os("WORDCRAFT_REQUIRE_WINRES").is_some() {
            eprintln!("embedding Windows resources failed: {e}");
            std::process::exit(1);
        }
        println!("cargo:warning=wordku.exe built without icon/version resources: {e}");
    }
}
