# craft-libs crates kept in this repository

These crates are copies of [`storytold/craft-libs`](https://github.com/storytold/craft-libs), each
taken from the commit WordKu was built with before they were copied here (23 December 2026), so
WordKu no longer fetches them from that repository. They are licensed `MIT OR Apache-2.0`
(`LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`; third-party texts in `licenses/`).

| Crate | Folder | craft-libs commit |
|---|---|---|
| `craft-atomic` | `crates/atomic` | `762a06a4c6b48b522b7d4de84a87917ef90265e6` |
| `craft-font-catalog` | `crates/font-catalog` | `762a06a4c6b48b522b7d4de84a87917ef90265e6` |
| `craft-font-store` | `crates/font-store` | `762a06a4c6b48b522b7d4de84a87917ef90265e6` |
| `craft-fonts-build` | `crates/fonts-build` | `92d392cff132eaf53e13afff77f38b5c11b73aa0` |
| `craft-i18n` | `crates/i18n` | `92d392cff132eaf53e13afff77f38b5c11b73aa0` |
| `craft-ui` | `crates/ui` | `92d392cff132eaf53e13afff77f38b5c11b73aa0` |
| `craft-window` | `crates/window` | `92d392cff132eaf53e13afff77f38b5c11b73aa0` |
| `craft-pdf` | `crates/pdf` | `1b34eba41e62138fc2438d2734523b302840b45d` |
| `krilla` (craft-libs' patched 0.8.2, see its `README.craft.md`) | `vendor/krilla` | `1b34eba41e62138fc2438d2734523b302840b45d` |
| `craft-print` | `crates/print` | `a3e0b5a9440d18f19422a9dca13516747b7d3181` |
| `craft-proof` | `crates/proof` | `01315d9c92b5b0e69082d35ca56099461a1efd45` |
| `craft-web-api` | `crates/web-api` | `fd5e2feff6ea25bed371a99cc732b3968d621505` |
| `craft-web-host` | `crates/web-host` | `fd5e2feff6ea25bed371a99cc732b3968d621505` |

The source is unchanged. Each crate is kept as Cargo packages it (`cargo vendor`): its manifest
names its dependencies' versions instead of the craft-libs workspace's, and the files Cargo
leaves out of a package are not here. Left out as well: the crates' tests, examples and
benchmarks, with their entries in the manifests (they are not built for WordKu, and some carry
font files, which this repository does not keep). `craft-print`'s manifest takes `winprint` and
`craft-winprint-gdi` from `../../../winprint.rs` instead of git.

The language data `craft-proof` embeds is still `storytold/craft-i18n` (`CRAFT_I18N_DIR`).

To take a newer commit of a crate, copy it again the same way and record the commit here.
