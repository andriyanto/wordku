//! Whether this copy came from the Microsoft Store (`packaging/msix`).
//!
//! The Store installs and updates WordKu itself, so that copy doesn't look for releases on
//! GitHub, and Windows knows it by its package instead of by what the MSI registers.

use std::path::Path;

/// WordKu's page in the Microsoft Store (its Store ID, from Partner Center).
pub const PAGE: &str = "https://apps.microsoft.com/detail/9N821WJWN3VZ";

/// Every MSIX package has this file at its root, beside the program; no other package of ours has.
const MANIFEST: &str = "AppxManifest.xml";

/// Whether the running program is the one in the Store package.
pub fn is_store_copy() -> bool {
    cfg!(windows) && std::env::current_exe().ok().and_then(|exe| exe.parent().map(is_package)).unwrap_or(false)
}

/// Whether `folder` is the root of an MSIX package.
fn is_package(folder: &Path) -> bool {
    folder.join(MANIFEST).is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = include_str!("../../../packaging/msix/AppxManifest.xml.in");

    /// The values of every `<tag>value</tag>` in `xml`, in order.
    fn values<'a>(xml: &'a str, tag: &str) -> Vec<&'a str> {
        xml.split(&format!("<{tag}>")).skip(1).filter_map(|rest| rest.split('<').next()).collect()
    }

    #[test]
    fn a_folder_with_a_package_manifest_is_the_store_copy() {
        let dir = std::env::temp_dir().join(format!("wordku-store-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!is_package(&dir), "an MSI or portable folder");
        std::fs::write(dir.join(MANIFEST), "<Package/>").unwrap();
        assert!(is_package(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The Store refuses a package whose identity isn't the one Partner Center assigned.
    #[test]
    fn the_manifest_has_the_identity_partner_center_assigned() {
        assert!(SOURCE.contains(r#"Name="AndriYanto.WordKu""#));
        assert!(SOURCE.contains(r#"Publisher="CN=7D79760E-39CC-4AD2-9E33-EBEBF2CB8C99""#));
        assert_eq!(values(SOURCE, "PublisherDisplayName"), ["Andri Yanto"]);
        // The fourth part of the version is the Store's own and must be 0.
        assert!(SOURCE.contains(r#"Version="@VERSION@.0""#));
    }

    /// The Store copy opens the same file types as the MSI's.
    #[test]
    fn the_manifest_registers_the_file_types_the_installer_does() {
        let wxs = include_str!("../../../packaging/windows/wordcraft.wxs");
        let mut installer: Vec<&str> = wxs
            .split(r#"Key="Software\Classes\"#)
            .skip(1)
            .filter_map(|r| r.split_once(r"\OpenWithProgids").map(|(ext, _)| ext))
            .filter(|e| e.starts_with('.') && !e.contains('"'))
            .collect();
        let mut package = values(SOURCE, "uap:FileType");
        installer.sort_unstable();
        installer.dedup();
        package.sort_unstable();
        assert!(!installer.is_empty());
        assert_eq!(package, installer);
    }
}
