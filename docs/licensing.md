# WordKu's licence

Status: 24 December 2026.

WordKu is licensed under the **GNU General Public License, version 3 or (at the recipient's
option) any later version** (SPDX `GPL-3.0-or-later`). The text is in [`LICENSE`](../LICENSE).
It was `MIT OR Apache-2.0` until 24 December 2026; the owner changed it on that day.

## What changed, and what did not

- The workspace's packages (`Cargo.toml`, `fuzz/Cargo.toml`), the packages built from them (the
  MSI's licence page, the Linux package metadata, the macOS bundle, the Windows version
  resource) and the About window now name `GPL-3.0-or-later`.
- Version 1.4.0 and earlier were published under `MIT OR Apache-2.0`. A licence already given
  is not taken back: copies of those versions keep those terms.
- The code that came from WordCraft was published by the ArtCraft Team and the WordCraft
  contributors under `MIT OR Apache-2.0`. Both licences allow the code to be part of a work under
  other terms as long as their notices stay with it, and the Apache License 2.0 can be combined
  with GPL version 3. So their copyright notice in [`NOTICE`](../NOTICE) and the files
  [`LICENSE-MIT`](../LICENSE-MIT) and [`LICENSE-APACHE`](../LICENSE-APACHE) stay, and are still
  put in every package.
- Vendored code (`vendor/`: egui, craft-libs, krilla, winit, winprint) keeps its own licences
  and its own `Cargo.toml` licence fields.
- Fonts, language data and other assets keep the licences recorded in `NOTICE` and
  `ATTRIBUTION.md`.

## Dependencies

On 24 December 2026 every dependency in `Cargo.lock` had a licence expression that can be
satisfied with licences that may be combined with GPL version 3: MIT, Apache-2.0, BSD-2-Clause,
BSD-3-Clause, ISC, Zlib, 0BSD, BSL-1.0, Unicode-3.0, Unlicense, CC0-1.0, MPL-2.0 and
CDLA-Permissive-2.0 (checked with `cargo metadata`). The licence allowlist in `AGENTS.md` is
unchanged: it is still what a new dependency or asset must fit. The clean-room rule is unchanged
too: no code is copied from other products, whatever their licence.

## What the licence asks of people who distribute WordKu

Whoever gives someone a copy of WordKu, changed or not, gives it under the GPL, with the source
code or a written offer of it, and with the licence and the notices. Using WordKu, and the
documents made with it, are not restricted by the licence.

This file describes what was done; it is not legal advice.
