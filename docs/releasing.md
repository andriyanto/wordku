# Releasing WordCraft

## This repository (unsigned builds)

Releases are built and published in a repository of their own,
[andriyanto/wordku-release](https://github.com/andriyanto/wordku-release), so the release page
holds the installers and notes only. Its workflow (`.github/workflows/release.yml` there) builds
a chosen commit of this repository with the data it pins (`andriyanto/wordku-support`):

1. Bump the version on `main` through a pull request: `cargo xtask version set <version>`.
2. In andriyanto/wordku-release's Actions tab run **Release**, with the WordKu branch, tag or
   commit to build (default `main`) and "draft" ticked.
3. Review the draft release `WordKu v<version>` there, write its notes, and add this line, so the
   download page names the policy, then publish it:
   `Code signing policy and privacy: https://github.com/andriyanto/wordku#code-signing-policy`

It builds macOS (universal dmg, ad-hoc signature, not notarized), Windows x64 and arm64 (MSI and
portable zip, unsigned) and Linux x86_64 and aarch64 (AppImage, deb, rpm, tar.gz). There is no
Android build: the project has no Android target. Copies 2.0.0 and 2.0.1 look for updates there.
2.1.0 is the last release made there: from it on the app looks in
[andriyanto/warkah-release](https://github.com/andriyanto/warkah-release) (`UPDATE_REPO` in
`crates/ui-egui/src/lib.rs`), where the next version, Warkah, is published. Keep 2.1.0 as the
newest release in wordku-release, so older copies are led through it. Copies of WordKu up to 1.4
look in andriyanto/wordku.

The Microsoft Store's packages are made from the Windows portable zips by hand:
[`packaging/msix/README.md`](../packaging/msix/README.md).

The rest of this page describes the release inherited from the original project, whose workflow
this repository no longer has.


1. Bump the version on `main`: `cargo xtask version set 0.2.0` (the one source of truth is
   `[workspace.package] version`; the app shows it in `--version` and About, with the commit from
   `WORDCRAFT_BUILD_SHA`).
2. Merge `main` into `release` and push. `.github/workflows/release.yml` builds:

| Platform | Artifacts | Signing |
|---|---|---|
| macOS | universal `WordCraft.app` in a `.dmg`, universal CLI zip | Developer ID + notarization (`APPLE_*` secrets) |
| Windows | x64, x86 and arm64 `.msi` (one dual-scope package: per-user by default, needs no admin rights; "Everyone on this computer" installs per machine) + portable `.zip` | Azure Trusted Signing (`AZURE_*` secrets) |
| Linux | x86_64 and aarch64 `.AppImage` (+ `.zsync` for AppImageUpdate), `.flatpak` bundle, `.deb`, `.rpm`, `.tar.gz`; Flathub manifest | checksums |
| Linux riscv64 | `.tar.gz` (cross-compiled on `ubuntu-24.04`, glibc >= 2.39; CLI smoke-tested under QEMU) | checksums |
| FreeBSD | x86_64 `.tar.gz` | checksums |

3. The run drafts a GitHub Release `WordCraft v<version>` with `SHA256SUMS.txt`; review and publish it.

Signing secrets live in the repository's `release` environment (deployment branch: `release` only),
synced from the release manager's machine. Missing secrets
produce unsigned builds with a warning, so forks still build.

Local packaging: `packaging/macos/package.sh --arch universal`, `packaging/windows/package.ps1`,
`packaging/linux/package.sh` (then `packaging/linux/flatpak-bundle.sh` for the Flatpak).

Dry run: `gh workflow run release.yml --ref <branch>` builds the unsigned jobs (version, Linux,
Linux riscv64, Flatpak, FreeBSD) on any branch; the signing jobs are refused there by the `release`
environment's branch rule, so no draft release is made.
