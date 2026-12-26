# Technical note: what this repository changed from the original

This note records what was changed in `andriyanto/wordcraft` since it was copied from the original project, why, how each change is designed, and how the result compares with the starting point. Written 13 November 2026. The Indonesian version is [`nota-teknis-perubahan.md`](nota-teknis-perubahan.md).

## 1. Scope

| | |
|---|---|
| Original repository | `storytold/wordcraft` |
| Starting point | commit `118eb8a` (11 November 2026), version 0.15.1 |
| This repository | `andriyanto/wordcraft`, developed independently from the starting point |
| Period of work | 11–13 November 2026, pull requests #6 to #29 |
| How the work was done | By the repository owner with an AI coding agent (Claude); commits name it as co-author |

Two limits on how to read this note:

- **"The original" means its state at commit `118eb8a`.** Changes the original project made after that were not examined and are not compared.
- **Performance figures were measured on release builds with synthetic documents** (plain text paragraphs) on the development machine. They show before and after; they are not a promise for real documents. The measuring tool is outside the repository.

The version number has not been changed: it is still 0.15.1, the same as the original.

## 2. Comparison at a glance

| Aspect | Original (`118eb8a`) | This repository |
|---|---|---|
| Size of `Paragraph` in memory | 928 bytes | 104 bytes |
| Size of `Run` in memory | 376 bytes | 16 bytes |
| Opening 999,000 empty paragraphs | 1,314 MB | 522 MB |
| Layout memory, 993 pages | 359 MB | 259 MB |
| Peak memory reading a DOCX, 20,000 formatted paragraphs | 182 MB | 117 MB |
| Relayout per keystroke, 993 pages | 56 ms | 11 ms (before incremental pagination) |
| Relayout per keystroke, 2,837 pages | 161 ms | 14–19 ms |
| Status-bar counts per keystroke, 2,837 pages | 85 ms | 2.3 ms |
| A 27 KB DOCX holding 2 million paragraphs | used 2.6 GB, process killed | refused with an error |
| Headless MCP server | reads and writes any file | confined to its working folder |
| Where the app looks for updates | `storytold/wordcraft` releases | `andriyanto/wordcraft` releases |
| Second document window on an Adreno GPU | listed but not shown | shown (through OpenGL) |
| After File › Export | stays on the Export page, says nothing | returns to the document with a notice |
| Live preview from the Home ribbon | none | font, size, colours, styles (PR #28) |

What the app outputs did not change: for every optimisation, rendered pages and conversions were compared byte for byte with the build before the change (section 9).

## 3. Security and robustness (PR #6)

The result of an initial audit of the code and its dependencies.

| Finding | Fix |
|---|---|
| A small DOCX could exhaust memory: 27 KB holding 2 million `<w:p/>` used 2.6 GB | A budget, `MAX_CONTENT` = 1,000,000 paragraphs and runs per file, nested documents included; past it the file is refused |
| An OLE object with no preview picture was dropped on read | The object and its data are kept, shown as an empty box, and written back on save |
| The headless MCP server could read and write any file | By default it is confined to the folder it was started in; full access only with `--allow-all-files` |
| Dependencies with advisories | `tokio` 1.54.1, `async-executor` 1.14.1, later `rustix` 1.1.6 (PR #9) |
| No regular advisory check | A daily `audit` workflow and a policy in `.cargo/audit.toml` |
| Shared workflows referenced at `@main` | Pinned to a commit hash |

Also added: four libFuzzer targets in `fuzz/` (docx, doc, other formats, metafile). They compile; they have never been run.

Still open: before refusing a bomb file, the reader still uses 1–2 GB for the XML tree. The `zip` advisory is ignored with a recorded reason, because the affected function is not called.

## 4. Document model memory: shared properties (PR #7)

**Problem.** Every paragraph, run, table and cell held a full copy of its formatting properties, though most are identical or empty.

**Design.** `Shared<T>` in `crates/doc/src/shared.rs`:

- The value sits behind an `Arc`. Reading goes through `Deref`; changing goes through `DerefMut`, which first copies the value if it is shared.
- The default (empty) value is one allocation for the whole process.
- Other values are looked up among the last 16 per thread, so consecutive paragraphs with the same formatting share one copy.
- Serialisation is exactly that of the wrapped value, so the JSON format is unchanged.

Used for `ParaProps`, `CharProps`, `CellProps` and `TableProps`.

| Structure | Before | After |
|---|---|---|
| Paragraph | 928 bytes | 104 bytes |
| Run | 376 bytes | 16 bytes |
| Table | 368 bytes | 88 bytes |
| Cell | 256 bytes | 64 bytes |

| Opening a file | Before | After |
|---|---|---|
| 999,000 empty paragraphs | 1,314 MB | 522 MB |
| 200,000 empty paragraphs | 324 MB | 165 MB |
| 400,000 table cells | 490 MB | 367 MB |

The limit: after many paragraphs are edited one by one, each has its own copy again and memory rises. The result stays correct.

## 5. Cost per keystroke

### 5.1 Status-bar counts (PR #10)

Every keystroke used to count the words of the whole document again. `CountCache` in `crates/doc/src/counts.rs` keeps the counts of each top-level block by the block's address and counts only the blocks that changed. Numbered paragraphs are still counted every time, because a label depends on the paragraphs before it.

| | 284 pages | 993 pages | 2,837 pages |
|---|---|---|---|
| Before | 7.1 ms | 28.5 ms | 85 ms |
| After | 0.08 ms | 0.57 ms | 2.3 ms |

A document that is one giant table is not helped: one table is one block.

### 5.2 Relayout without changing the algorithm (PRs #10, #12)

Profiling showed work repeated for every paragraph on every pass. Four pieces were removed:

| Repeated work | Fix |
|---|---|
| Resolving two paragraphs' styles to test for a border group | The answer is remembered by the address of the shared properties |
| Object placement walking every cluster | Skipped when the paragraph has no objects |
| Resolving a paragraph's style up to three times | A memo per property address while the style sheet is the same (`crates/layout/src/memo.rs`) |
| Hashing cache keys with SipHash | A fast hasher for the layout's internal maps |

| Relayout per keystroke | 284 pages | 993 pages | 2,837 pages |
|---|---|---|---|
| Original | 13.9 ms | 56 ms | 161 ms |
| After PR #10 | 4.6 ms | 21 ms | 73 ms |
| After PR #12 | 3.0 ms | 11 ms | 55 ms |

Memoising by address is only possible because of section 4: equal properties are now really one object.

Tried and dropped: freeing the old layout on another thread. It measured slower, so it is not used.

## 6. Layout memory (PR #11)

Of the 359 MB a 993-page layout took, 256 MB was the *cluster* lists (one entry per character), and almost a third of that was spare room.

- The spare capacity of the cluster, glyph and line-position lists is released once a paragraph is laid out (`ParaLayout::release_spare_room`).
- `Cluster` is packed from 64 to 44 bytes: its byte range and kind are stored in 32 bits and read through `start()`, `end()` and `kind()`.

| Document | Before | After |
|---|---|---|
| 284 pages | 118 MB | 91 MB |
| 993 pages | 359 MB | 259 MB |
| 2,837 pages | 981 MB | 701 MB |

Speed is unchanged.

## 7. DOCX reader (PR #13)

The reader builds the XML tree of a whole part before turning it into a document. Two kinds of waste were removed in `crates/docx/src/xml.rs`:

- Child and attribute lists are trimmed as soon as their element has been read.
- `xml::Name`: one copy of each name, shared by every element and attribute of that name.

| Document (peak memory) | Before | After |
|---|---|---|
| 20,000 formatted paragraphs (15 MB of XML) | 182 MB | 117 MB |
| 900,000 runs in one paragraph | 891 MB | 379 MB |
| 400,000 table cells | 346 MB | 136 MB |
| 999,000 empty paragraphs | 240 MB | 201 MB |

The complete answer is to read as a stream with no tree, which means rewriting the reader. That has not been done.

## 8. Incremental pagination (PRs #14, #15, #16)

This is the largest design change. In the original, every keystroke lays the whole document out again from the first block.

### 8.1 The idea

An edit changes nothing before it, and often does not move the page breaks after it. So a pass need only:

1. **start** from the last safe point before the edit, and
2. **stop** once its state is exactly what the previous pass's was.

The absolute requirement: the result must be the same as laying out from scratch.

### 8.2 Stages

| Stage | PR | What it adds | Effect on speed |
|---|---|---|---|
| 0 | #14 | Test tooling: every layout compared with a from-scratch layout | None |
| 1 | #14 | Pagination state that stands alone and can be kept | None |
| 2 | #15 | Start from the mark before the edit | Edits near the end |
| 3 | #16 | Stop at a mark once the state is the same again | Edits anywhere |
| 4 | not done | Inserted and removed paragraphs can stop early too | — |

### 8.3 Parts

| Part | Where | Role |
|---|---|---|
| `verify_against_full`, `same_layout` | `crates/layout/src/verify.rs` | Compare a result with the from-scratch layout, page by page |
| `replay_blocks` | `crates/layout/src/verify.rs` | Places each block twice from a checkpoint; proves a checkpoint is complete |
| `Checkpoint` | `crates/layout/src/pass.rs` | Pagination state at a block boundary, with the page being filled |
| `Mark` | `crates/layout/src/resume.rs` | A checkpoint kept every 8 pages for the next pass |
| `Kept`, `Given` | `crates/layout/src/resume.rs` | The last pass's results, and every input besides the document's content |
| `Tail` | `crates/layout/src/resume.rs` | The rest of the last pass, taken when a pass stops early |
| `Items` | `crates/layout/src/placed.rs` | A page's item list, shared until changed, so kept pages are not copied |

### 8.4 When a mark may be started from

All of these must be unchanged since the previous pass:

- the blocks before the mark, and the 12 after it that pagination looks ahead at (spacing between paragraphs, joined borders, keep-with-next chains);
- every input besides the document's content: view options, styles, section properties, the other stories (footnotes, headers, footers), settings, footnote numbering.

Blocks are compared by address. That is sound because a block that is held in common is never changed in place, only replaced by a changed copy.

### 8.5 When a pass may stop

- The number of blocks and the section boundaries are the same.
- The blocks from two before the mark to the end of the document are the same blocks.
- The state on reaching the mark is exactly the previous pass's state at that mark: every value of the page builder, the counters, and the page being filled.

### 8.6 When a pass still walks everything

- The text of a footnote, header or footer was edited.
- The document has linked text boxes or pictures wrapped along their outline.
- A section whose columns are being balanced.
- The Web, Draft and Outline views.
- Documents that need repeated passes: `NUMPAGES` in the body, floats above their anchors, footnotes numbered per page.
- After 256 incremental passes in a row, one full pass runs so the paragraph cache can be cleaned.

### 8.7 Results (2,837 pages)

| Per keystroke | Before stage 2 | Stage 2 | Stage 3 |
|---|---|---|---|
| Typing at the start of the document | 62–65 ms | 64–67 ms | 14–19 ms |
| Typing at the end of the document | 64 ms | 18 ms | 15–19 ms |

The remaining 15 ms or so is no longer pagination but the per-page work after it: the line index (about 9 ms) and headers and footers (about 3 ms).

### 8.8 Known limits

- An edit that moves a page break still lays out until a page break is back where it was, which can mean to the end of the document.
- Inserting or removing a paragraph cannot stop early, because a page item records which block it belongs to (stage 4).
- States are compared through each value's `Debug` output; a picture's contour prints as a 64-bit digest.
- The "two blocks before the mark" margin is a safety margin; no test fails when it is removed.

## 9. How the changes were verified

| Method | Used for | What it shows |
|---|---|---|
| Old CLI output against new, byte for byte | Every optimisation | Rendering, page counts and conversions (DOCX, ODT, RTF, HTML, TXT, JSON) are unchanged; most recently 136 of 136 identical |
| Random-edit tests with the comparison on | Incremental pagination | After every edit the layout equals the from-scratch layout |
| Replay mode (`WORDCRAFT_LAYOUT_REPLAY=1`) | Stage 1 | A checkpoint holds all of the state |
| Resume mode (`WORDCRAFT_LAYOUT_RESUME=1`) | Stages 2 and 3 | Every layout test still holds when each layout is made again from a mark in its middle |
| Deliberately planted bugs | Stages 0, 2, 3 | The tests really catch a mistake |
| Mutated broken files (85 files) | DOCX reader | No crash and no hang |

Test failures present on the development machine and not caused by these changes: three layout hyphenation tests, one engine language-pack test and one UI glyph test. They need language data and fonts that machine does not have; they pass in CI.

## 10. Platform and interface changes

| PR | Problem | Change | Tested on a device |
|---|---|---|---|
| #24 | An update prompt every time the app starts | The update source is this repository's releases | Not confirmed |
| #25 | On a Snapdragon laptop a second document window is not shown | OpenGL is used when the only GPU is a Qualcomm Adreno | Confirmed by the owner |
| #26 | Open/Save dialogs bring the first window forward | A dialog is parented to the first window only when that window asked | Confirmed by the owner |
| #27 | No sign of success after exporting; the window stays on the Export page | Returns to the document and shows a notice | Not confirmed |
| #28 | The ribbon's lists have no live preview | Preview for font, size, colours and styles on the Home tab | No; the PR was open when this was written |
| #29 | About names only the original project | This repository's links, a disclaimer, contributor and model added | No; the PR was open when this was written |

Design notes:

- **#25 is a workaround.** The cause in the DirectX 12 path on the Adreno driver is not known. A machine without OpenGL keeps DirectX 12.
- **#26 has a cost.** A dialog asked for from a second window is not modal to that window. Parenting it to the right window needs a per-document window handle, which is not available without `unsafe` code (forbidden in this workspace).
- **Automatic updates on macOS will be refused**, because the update library requires the original project's Apple signature.

## 11. CI and dependencies

| Event | Action |
|---|---|
| CI red in every workflow | The cause was Actions billing on a private repository; the repository was made public |
| Two old clippy errors in the Linux clipboard module | Fixed (PR #8) |
| The `harfrust` 0.15 and `skrifa` 0.49 bump (PR #18) left `main` unable to compile | Reverted (PR #23); porting `crates/fonts` to the new API has not been done |
| The `vello_cpu` 0.3 bump (PR #19) fails to compile | Closed; needs code changes |
| Stable Rust moved to 1.100; clippy rejects five loops in test code | The loops were rewritten (part of PR #24) |

## 12. What still depends on the original project

- The shared libraries in `storytold/craft-libs` (windows, updates, printing, i18n) and the original project's fork of `egui`.
- The shared CI and release workflows in `storytold/craft-common-actions`.
- The translation catalogs and language-pack downloads from `storytold/craft-i18n`.
- The website and Discord links in the About window, and the app details in the Windows installer.

## 13. Departures from the repository's inherited rules

`AGENTS.md` holds working rules inherited from the original project. Three things done here do not follow them, recorded so that the choice is a conscious one:

| Rule in `AGENTS.md` | What was done here |
|---|---|
| `contributors/contributors.json` is never edited by hand; names are not taken from git configuration | PR #29 adds rows to that file by hand and uses the name from the commits, at the owner's request |
| A pull request does not say an agent wrote it | Commits and pull requests here name Claude as co-author |
| Workflows call the shared workflows at `@main`; CI is not changed in a feature PR | Workflows are pinned to a commit hash (PR #6) and an `audit` workflow was added |

Those rules were written for the original project. This repository is developed on its own and its owner has chosen not to follow them, so `AGENTS.md` should be changed to describe how work is really done here.

## 14. Releases and installing

- There is no official release from this repository yet. Test builds for Windows ARM64 are made by the "Windows ARM64" workflow and downloaded from its artifact, which expires after 7 days.
- The installer is not signed, so Windows SmartScreen warns. Signing has been put off.
- The release workflow uses signing certificates this repository does not have; whether it runs without them is not known.

## 15. Work identified for later

| Work | Benefit |
|---|---|
| Make the per-page work after pagination (line index, headers and footers) incremental | Cuts the remaining 15 ms or so per keystroke |
| Stage 4 of incremental pagination | Inserted and removed paragraphs stop early |
| Port `crates/fonts` to `harfrust` 0.15 / `skrifa` 0.49, and rendering to `vello_cpu` 0.3 | The dependency updates that were held back can land |
| A streaming DOCX reader | No XML tree in memory |
| The second window hidden on the first run after installing | A guess: the app was started by the installer; not proven |
| Run the fuzz targets | They exist and have never been run |
| Audit `gridcraft` | Not started |

## 16. Pull requests

| PR | Title | State |
|---|---|---|
| #6 | Audit fixes: DOCX memory limit, OLE without a preview, confined MCP, dependency audit | Merged |
| #7 | Shared formatting properties | Merged |
| #8 | Two clippy errors in the Linux clipboard module | Merged |
| #9 | `rustix` 1.1.6 so the audit workflow passes | Merged |
| #10 | Per-keystroke work: relayout and status-bar counts | Merged |
| #11 | Layout memory −28% | Merged |
| #12 | Relayout per keystroke: style memo and fast hasher | Merged |
| #13 | DOCX reader: peak memory −36% to −60% | Merged |
| #14 | Incremental pagination, stages 0–1 | Merged |
| #15 | Incremental pagination, stage 2 | Merged |
| #16 | Incremental pagination, stage 3 | Merged |
| #23 | Revert the font bump (#18) | Merged |
| #24 | Updates: look at this repository's releases | Merged |
| #25 | OpenGL on Windows machines with an Adreno GPU | Merged |
| #26 | File dialogs do not bring the first window forward | Merged |
| #27 | Export: back to the document, with a notice | Merged |
| #28 | Ribbon: live preview on the Home tab | Open when this was written |
| #29 | About: this repository, its owner and Claude Fable 5.2 | Open when this was written |

Pull requests #17 to #22 are dependency updates from Dependabot: #17, #20, #21 and #22 were merged; #18 was merged and then reverted; #19 was closed.

## 17. The new name: WordKu (20 November 2026)

At the owner's request the app is called **WordKu**, and the repository is `andriyanto/wordku`
(GitHub redirects the old `andriyanto/wordcraft` address). WordKu is a separate app from WordCraft:
it installs beside it and does not share its settings.

| What | Before | Now |
|---|---|---|
| Name shown to people (title bar, menus, dialogs, About, written into documents as the application) | WordCraft | WordKu |
| Programs | `wordcraft`, `wordcraft-cli` (`.exe` on Windows) | `wordku`, `wordku-cli` |
| Release files | `wordcraft-<version>-…` | `wordku-<version>-…` (the update check looks for these) |
| Updates come from | `andriyanto/wordcraft` | `andriyanto/wordku` |
| Settings, recovery copies and logs | `WordCraft` / `wordcraft` folder, `wordcraft.log` | `WordKu` / `wordku` folder, `wordku.log` |
| Windows install folder | `Programs\ArtCraft\WordCraft` | `Programs\Produktivitas\WordKu` (Program Files for everyone) |
| Windows installer identity | WordCraft's `UpgradeCode`, publisher Learning Machines LLC | A new `UpgradeCode` and component GUIDs, publisher andriyanto |
| macOS | `WordCraft.app`, DMG volume `WordCraft` | `WordKu.app`, DMG volume `WordKu` |
| Linux package | `wordcraft` | `wordku` |
| App icon | WordCraft's | The owner's WordKu icon; its lettering is outlined DejaVu Sans Condensed Bold (Bitstream Vera licence, notice in `NOTICE`) |
| ArtCraft brand files (`docs/brand/`) | Present | Removed, as their terms ask of modified versions |

Kept as they were, on purpose: the package and crate names (`wordcraft`, `wordcraft-*`), the
environment variables (`WORDCRAFT_*`), the app id `ai.storyteller.wordcraft` (macOS bundle id,
Linux desktop and Flatpak id), and the markers WordCraft writes inside files. Changing those would
touch every build script for no visible gain, or make older files unrecognised.

The translation catalogs (`storytold/craft-i18n`) still say "WordCraft"; the interface looks a
sentence up under that name and shows WordKu in the result, so sentences that name the app stay
translated.

The release workflow the original project uses with signing certificates (`release.yml`) is not
used here; its FreeBSD step builds a package named after the app and was not adapted.

## 18. jiff instead of chrono; the update module is this repository's own (20 November 2026)

RustSec declared chrono unmaintained (RUSTSEC-2026-0543, every version, no fix) and names jiff
and time as replacements. At the owner's request WordKu now uses **jiff** for every date and time
conversion, and the rule in `AGENTS.md` says so.

- The calendar helpers (days since 1970 to a date, a date to days, days in a month) keep their
  400-year-cycle extension, so dates far outside jiff's years -9999..=9999 come out as before;
  their tests are unchanged. The local time zone (date fields, comment times) is jiff's system
  zone; where it can't be read, UTC, as before.
- The update check and its windows were craft-libs' `craft-update` (pinned to a commit in
  `storytold/craft-libs`). WordKu now keeps its own copy in `crates/update` (package
  `wordcraft-update`), taken from that commit (`1b34eba`, MIT OR Apache-2.0, notice in `NOTICE`)
  and changed here only to use jiff. It no longer follows craft-libs. The test that renders the
  dialogs to PNG (it needs a GPU renderer) was not copied.
- chrono is still in the lock file, only as a build-time dependency of the Windows printing
  helper (`winprint`, through craft-libs' `craft-print`, via `sigstore`): it runs while building,
  not inside WordKu. `.cargo/audit.toml` keeps RUSTSEC-2026-0543 ignored for that reason.
- jiff is licensed `Unlicense OR MIT`; WordKu uses it under MIT, which is on the allowlist (other
  dependencies by the same author, such as `memchr`, were already used that way).

## 19. Text on screen closer to Windows' own (22 November 2026)

Word draws its text through Windows (DirectWrite and ClearType); WordKu draws its own. Two
changes bring it closer, at the owner's request:

- **Interface font** (#65): the ribbon, menus and dialogs use the platform's interface font
  (Segoe UI on Windows, SF Pro on macOS, Noto Sans on Linux and the BSDs), with Inter behind it
  and in its place where the system font is missing. File › Options › General › Interface font
  (`ui.interfaceFont`) switches back to Inter. Page text on Windows is lightly hinted, as on Linux.
- **ClearType for page text**: with ClearType on in Windows (read from
  `HKCU\Control Panel\Desktop` at start), upright page text gets subpixel edges in the screen's
  stripe order. vello_cpu draws one coverage per pixel, so the page is drawn as always, once
  more without that text, and the text alone three times as wide as a coverage mask; each
  channel then takes its own stripe's coverage, smoothed with FreeType's default LCD filter
  (`crates/render/src/subpixel.rs`). That costs time where a page has text: a page full of
  12 pt text took 6 ms with grey edges and 19 ms with subpixel ones at 1.33 px per point (100 %
  zoom on a 100 % display), 7 and 30 ms at 2 px per point, on a two-core cloud machine; only at
  rest, as mid-zoom pages keep grey edges. The mask and the page without text are kept between
  renders on the thread (up to 48 MB), because a fresh buffer's memory being faulted in cost
  more than drawing into it.
- **ClearType for the interface**: the ribbon, menus and dialogs are drawn by egui, whose glyph
  atlas held one coverage per pixel and whose renderer blended with it alone. WordKu now keeps
  its own copies of egui's `epaint` and `egui-wgpu` in `vendor/egui` (the same commit as the
  rest of egui, `[patch]`ed in), with the changes listed in `vendor/egui/README.md`: glyphs with
  a coverage per colour stripe, and a renderer that blends each colour on its own through
  dual-source blending. It needs a graphics device with dual-source blending (DirectX 12 has
  it; OpenGL where the driver has `ARB_blend_func_extended`); without one the interface keeps
  grey edges. With it off, the interface is drawn exactly as before.
- Tests, the web app and exports never use either, and a page render or interface frame without
  them is unchanged pixel for pixel.

## 20. Ctrl+V pastes a copied picture or shape (14 December 2026)

A picture or shape copied alone has no text. Copy left the system clipboard's text empty (so
Paste wouldn't find the text copied before it, #2276), and the ribbon's Paste then pasted our
copy, but Ctrl+V did nothing: the desktop shell (egui-winit) turns Ctrl+V into a paste event
only when the clipboard holds some text, and never passes on the keys of a clipboard shortcut,
so WordKu was never told. Such a copy now leaves the object replacement character (U+FFFC,
Unicode's "an object is here") as the clipboard's text: Ctrl+V carries it, and Paste takes it
for our own copy while that copy is still the last one (`ui-egui/src/system_clipboard.rs`).
Pasted into another program, the copy is that one character.

## 21. Pictures copied into another document come along (14 December 2026)

A copy (`Fragment`) named its pictures only by their key in the document it came from
(`image1.png`), and the bytes stayed there. Pasted into another open document, a picture showed
nothing, or that document's own picture under the same key. A copy now carries the pictures it
shows (`Fragment::media`, sharing the bytes, in memory only): inline pictures, pictures in
drawings, members of groups and drawing canvases, and table cell backgrounds, also inside text
boxes. Inserting it into a document (`Document::insert_fragment`) first puts them in that
document's media: one already there with the same bytes keeps its key, another gets a new key
and the copy's objects follow it (`doc/src/edit/media.rs`). The copy's HTML and RTF now show its
pictures too.

## 22. Pictures and shapes copied into another WordKu (14 December 2026)

Two WordKu programs (two files opened from the file manager start two) share only the system
clipboard. A copy's HTML carries its pictures but not its shapes or text boxes, and a copy of a
picture or shape alone left only U+FFFC as text (section 20), which the other program dropped.
A copy holding pictures or shapes now also puts itself there whole, as a Word XML document (Flat
OPC, `docx::write_flat`), in a format of WordKu's own: Windows' registered format "WordKu
Document", macOS's `id.andriyanto.wordku.document`, Wayland's `application/x-wordku-document`
(`apps/wordcraft/src/clipboard.rs`). Paste, Merge Formatting and Paste Special (Formatted Text)
read it back through the DOCX reader, as a file from another program is read, and bring it in as
HTML is (`engine/src/cmd/paste.rs`, `copied_fragment`); it wins over the HTML, and our own copy
still wins over both while the clipboard holds it. A program whose own last copy was a picture
or shape pastes another program's newer one: the clipboard's copy is compared with its own
(`Session::clipboard_wordku`). On X11 a copy can't carry the format (arboard serves its own
targets only), so there the HTML carries the pictures alone. The Windows and macOS code has not
been built here (only Linux); the Printing workflow builds the app on both for a pull request.

## 23. Print in reverse order (17 December 2026)

File › Print has **Print in reverse order** (Word keeps it in Options › Advanced › Print): each
copy prints its last page first, so a printer that stacks its output face up leaves the first
page on top. On two sides, reversing the pages would put every back in front, so a two-sided job
(the printer's duplex set to long or short edge) and a booklet reverse whole sheets, each front
before its back, with a blank back for an odd last page (`pdf/src/imposition.rs`, `Reverse`).
Copies repeat the reversed copy. The print jobs' `reverse` and `duplex` params
(`engine/src/print.rs`), `docs/control-protocol.md`. The preview keeps document order. Not
saved with the document or the settings, like the other Print page choices.

## 24. A document mixing papers prints each on its own paper (17 December 2026)

A printer job takes one paper size and orientation for all its pages: on Windows the first
page's (craft-print turns the other pages a quarter turn and shrinks larger ones onto it), with
CUPS the first page's orientation and the tray's paper. A document mixing papers (A4 and A3,
portrait and landscape sections) printed everything on the first page's paper. Printing to a
printer now sends one job for each run of pages on one paper size and orientation
(`Session::print_job_parts`), each asking for its paper (`media`) and orientation, so the
printer takes A3 from the A3 tray; the next job is submitted only once the one before it has
reached the spooler (`printing::Queue`, `printing::advance`), so they print in page order.
Collated copies print the whole document once per copy; uncollated ones leave each job's copies
to the spooler; Print in reverse order prints the last run first. A job that fails, or Cancel,
stops the rest. A document on one paper, pages scaled to one paper and several pages per sheet
or a booklet stay one job, as before. Each run starts on a new sheet, so on two sides the last
page of one run and the first of the next don't share a sheet. Untested on a printer.

## 25. No black window at start (20 December 2026)

On Windows the window showed black for a moment as it opened, and again as it was maximized
(about 0.3 s in a screen recording on a Snapdragon X laptop, through OpenGL and DirectX 12 alike,
with the system's animation effects on or off). The black was eframe's default clear colour, a
near-black grey (the recording shows 6 of 255 where eframe's default is 8), on frames that
reached the screen before one covering the whole window: WordKu's first frames were drawn within
0.25 s. The window is now cleared to the interface's own background (`clear_color` in
`apps/wordcraft/src/main.rs`, the theme's panel colour), so it opens in that colour. The log
records the first frames, their window size and visibility, and whether the window was
maximized, shrunk or moved at start.

## 26. Formulas, part 1: the calculation (20 December 2026)

A first step towards formulas (plan: [`formula-roadmap.md`](formula-roadmap.md)): equations WordKu calculates in the manner of a worksheet, to be
inserted with Insert › Formula beside Insert › Equation. This part is the calculation alone
(`doc/src/math_calc.rs`); the button, the formula object, saving and recalculating the
document come next. A formula defines a variable (`x := 5`, `y := 2·x + 1`, also `≔`) or shows a
value (`y =`), whose result is written after the `=`, replacing what was there; a definition can
show its value too (`A := 3·r² =`). Formulas are calculated in order, each seeing the variables
defined above it. They hold decimal numbers in the region's decimal separator, variables (a
letter then letters and digits, as one name; `F₁` and `F_1` alike), `+ − · × / ÷`, powers,
fractions, roots and parentheses; a number before a name, a parenthesis or a structure
multiplies it (`2x`). Results show up to three decimals without trailing zeros, and very large
or small ones as powers of ten. Undefined variables, division by zero and results that aren't
numbers are errors, which keep the result written before. Units are not part of it yet; a value
is a struct so they can be added.

## 27. Formulas, part 2: the formula block (20 December 2026)

Insert › Formula, beside Equation (`insert.formula`), puts a formula in a paragraph of its own
at the caret, in the body only (tables included; the button is off in headers, footers, text
boxes and notes), and edits it with the equation editor. A formula is a display equation marked
`Math::formula`; consecutive formula paragraphs in one container are one block. Enter in a
formula starts the block's next line (a formula paragraph below it); Enter on an empty last
line leaves the block and that line becomes an empty paragraph, as Enter does on an empty list
item; Up and Down move between the lines, and Down from the last line leaves the block (to the
next paragraph, or a new one). Typing `:=` in a formula gives `≔`. A formula aligns with its paragraph, at the left unless the
paragraph or its style says otherwise (`layout/src/para/paragraph.rs`); Equation › Justification
on a formula sets the paragraph's alignment. An equation keeps its own `m:jc`. While the caret is in a block
the whole block is shaded, a little darker on a light page and a little lighter on a dark one
(View › Switch Modes); out of it the block has the page's colour. Formulas aren't calculated yet,
and are saved as ordinary equations until part 3. Plan: [`formula-roadmap.md`](formula-roadmap.md).

## 28. Formulas, part 3: saving and opening (20 December 2026)

A formula is written to DOCX as an ordinary display equation (`m:oMathPara`) between the start
and end of a hidden bookmark, `_WordKuFormula1`, `_WordKuFormula2`… (`write/story/object.rs`),
with its paragraph's alignment as its `m:jc`. Reading, a display equation between such a
bookmark's start and end in its paragraph is a formula, and the bookmark is dropped
(`read/story/blocks.rs`, `formula_mark`); one between paragraphs is dropped too. A bookmark rather
than the content control first planned: the equation stays where every reader expects it, Word
keeps hidden bookmarks, and a reader that drops bookmarks loses the mark, not the equation. A copy
holding a formula goes to another WordKu as a document, as pictures and shapes do (§22). A formula
pasted outside the body is an equation there. Not checked against Microsoft Word, which isn't
available here (nor LibreOffice Math).

## 29. Formulas, part 4: calculating (20 December 2026)

Formulas are calculated (`math_calc`, §26) top to bottom through the body, tables included
(`formula::recalculate`), in the region's decimal separator, and each result that changed is
written after its `=`. That happens when a formula line is finished: Enter in a formula, or
leaving the line for another line, the text or nothing (a click elsewhere, Escape, Up, Down),
which `Session::run` notices (`calculate_formulas_after`). Enter's results are part of its undo
step; leaving a line is no edit, so its results get a step of their own ("Calculate Formulas"),
and none when nothing changed. A command outside the formulas that changes which formulas there
are (a deletion, a cut, a paste) calculates too; Undo and Redo don't (they put back results with
their edits). Opening a document and changing the region calculate as well; an opened document
stays unchanged until saved. At most 10,000 formula lines are calculated. In a formula a comma or
point between digits is set as part of the number (`2,5`, not `2, 5`; `layout/src/math/nodes.rs`);
in an equation it stays punctuation.

## 30. Formulas, part 5: marking what is wrong (20 December 2026)

Each calculation (§29) keeps what it found wrong with each formula line (`Session::formula_issues`,
with the line's text then): an error (no value: incomplete, undefined variable, division by zero,
not a number) or a warning (`math_calc::CalcWarning`: a name like `ab` that is also a product of
defined variables, or a variable defined again with another value). An undefined `ab` whose
letters are defined suggests `a·b`. The canvas marks those lines still as they were then, not the
one being edited, struck through the middle of the equation, red for an error and orange for a
warning, and shows the message in a tooltip (`paint_formula_marks`); on screen only. Undo and
Redo work the marks out again without writing results. `formula.info` gives the formula at the
caret and its issue. The messages are English for now. An empty formula line (one left behind in
a block when the caret jumps away) is not marked (PR #89).

## 31. Formulas, part 6: functions, calculus and the function picker (20 December 2026)

`math_calc` now calculates built-in functions (a `FUNCTIONS` table with each one's category and
arity: exponentials and logarithms, roots, trigonometric, inverse and hyperbolic functions,
rounding, `min`/`max`, combinations, permutations and `n!`), the constants `π` and `e`, angles in
degrees by default (`CalcOptions::degrees`; `rad` and `°` mark a term), functions the document
defines (`f(x) := …`, several parameters separated by `;`, or `,` with a decimal point), definite
integrals (adaptive Simpson), sums and products over an integer range, and the derivative at a
variable's value (a five-point difference). Names the editor splits (`a` + `sin`) are joined back,
and a differential typed together with the integrand (`xdx`) is found. Work per formula is bounded
(`MAX_WORK`, `MAX_TERMS`, `MAX_NESTING`), so nested calculus or a function calling itself ends in
an error rather than a hang. A function's definition has no value of its own.

While the caret is in a formula block, a function picker stands to the right of the line being
edited (`ui-egui/src/formula_picker.rs`): categories on the left, their entries on the right
(`formula::PICKER`, linear templates with empty slots, inserted with `equation.insertStructure`),
an example on hover, and the document's own functions (`Session::formula_functions`). ✕ hides it
until the caret leaves the block.

## 32. Formulas, part 7: the Formula pane (20 December 2026)

`math_calc::Outcome::uses` lists the variables a formula reads (not a function's parameters, the
functions it calls, or the variable a sum or an integral runs over). Each calculation keeps, per
line, the variable it defines, its value and what it reads (`FormulaLine`).
`Session::formula_overview` groups the document's formula lines into blocks and lists the
variables with their definitions, how many lines read them and whether one reads a variable above
its first definition; `formula.goto` edits a formula line by its number.

The Formula pane (`ui-egui/src/formula_pane.rs`, docked right) shows them in two tabs, Blocks and
Variables. It opens while the caret is in a formula block and closes when the caret leaves; ✕
hides it until the caret leaves that block, and View › Show › Formula Pane (`view.formulaPane`)
keeps it open.

## 33. Formulas, part 8: units (20 December 2026)

A unit in a formula is an upright, literal math run (`m:sty p` and `m:lit` in DOCX) that the
formula picker's Units tab inserts (`formula.insertUnit`); a letter typed stays a variable.
`wordcraft_doc::math_units` lists the units (SI with prefixes, and kgf and tf), their kinds as
powers of the SI base units, and how they combine and are written. A formula's value
(`math_calc::Value`) keeps its number in SI and the units it is written in: products and quotients
join units and cancel units of one kind (`kN·m / mm` is `kN`), sums need one kind and keep the
first term's unit, a plain number added to a unit is an error, and `exp`, `ln`, `log` and the
trigonometric functions take plain numbers. Temperatures (°C, K) are absolute until subtracted; a
product reads them as differences, and two temperatures added are a warning. A percentage times
anything else is a plain number.

The result is written with its unit, after a thin space. `formula.resultUnit` shows it in another
unit of its kind: the unit run then starts with an invisible word joiner (U+2060), which marks it
as chosen, so it stays through recalculation and DOCX; `"auto"` removes the choice. With the caret
in a result that has a unit, the picker opens its Result Unit list.

## 34. Formulas, part 9: result settings (20 December 2026)

`CalcOptions` gained `notation` (automatic, scientific, engineering) and `thousands` (grouped as
the region writes them: `.` beside a decimal comma, `,` beside a point); `calculate_each` gives
each formula its own options. The document's settings (decimals, notation, thousands; by default
3, automatic, grouped) are the document property `WordKuFormula`
(`digits=3;notation=auto;thousands=1`), changed with `formula.settings` and shown in the Formula
pane's Settings tab. A formula's own decimals and notation (`Math::format`, `formula.format`, the
picker's Result tab) are written after its bookmark's number (`_WordKuFormula4_D2_NE`) and read
back from it.

## 35. Headers and footers per section (20 December 2026)

A section after the first shows the header (and footer) of the section before it until it has
its own, as in Word, but nothing let a section have its own: the only command,
`layout.linkToPrevious`, always linked, so changing the footer on a later section's page changed
every earlier page's. `layout.linkToPrevious` now toggles (or takes `value`): off gives the
section its own header or footer for the slot the page uses (first page, even page or default),
starting as a copy of the one it showed, and the caret goes on in it; on drops the section's own
and shows the previous section's again. `insert::hf_linked` says which it is.

While a header or footer is edited, the ribbon shows a contextual **Header & Footer** tab (it was
listed in `docs/ui-parity.md` but not drawn): Header, Footer and Page Number; Date & Time;
Previous, Next and **Link to Previous**; Different First Page and Different Odd & Even Pages; the
distances from the page edges; Close Header and Footer. A section that shows the previous
section's header or footer is labelled "Same as Previous" on the page.

Commands that work on "the section" while a header or footer is edited
(`page::section_index_of_focus`: Different First Page, Position, Page Number format) now use the
section of the page being edited, not the first section naming the part, which was the earlier
section for an inherited header.

## 36. Multilevel List on headings (20 December 2026)

Home › Multilevel List (the button, and `1. 1.1. 1.1.1.` / `I. A. 1. a.`) numbered selected
headings as an ordinary list: Heading 2 got the next number at the first level (`2.` instead of
`1.1`), and headings typed later had no number. On a selection of headings only (Heading 1–9),
it now links the list to the heading styles, as the gallery's heading presets do
(`list.multilevelPreset`), so each heading is numbered at its own level and later ones are
numbered too. Body text keeps the list of its own. This follows a user's report; it was not
compared with Microsoft Word.

## 37. Formulas: calculus from the picker (21 December 2026)

The picker's integral, sum and product could not be filled in as inserted. The integral's
template, `∫_⬚^⬚▒〖⬚ dx〗`, lost its integrand slot (the body held only `dx`, so Tab never reached
it, and what was typed went after `dx`); the sum's `∑_(i=⬚)^⬚▒⬚` lost its lower limit (the caret
went to the upper limit first, and the start typed there). The templates are now
`∫_⬚^⬚▒⬚ dx` and `∑_(i=1)^⬚▒⬚` / `∏_(k=1)^⬚▒⬚`, every slot empty, in Tab order. The calculator
reads an integral's differential after it (`∫₀² x² dx`) or before its integrand (`∫₀² dx x²`) as
well as at the end of its body, and an `=` typed in the last slot of a sum, product or integral at
the end of a formula is moved after it (`math_calc::hoist_result_sign`), where it shows the result.

The same held for the other picker functions. An `=` typed before leaving the last slot stayed in
it (`sin(30=)`, `2^(3=)`, `√(16=)`), so the formula had no `=` of its own; `hoist_result_sign` now
moves it out of the last slot of any structure at the end of a formula, a factorial sign after it
staying in place. The two-argument templates (`log(⬚;⬚)`, `round`, `mod`, `min`, `max`,
`arctan(y; x)`, `C`, `P`) lost both slots, because empty places beside a `;` are not slots; they
are now `log(⬚│⬚)` and so on, one slot per argument. `⬚!` became `〖⬚〗!` and `d/dx ⬚` became
`d/dx (⬚)` for the same reason, and a fraction followed by a bracket or a letter is written with a
space after it in linear form (`d/dx (x^3)`), so it reads back with the same denominator.

The `│` between such arguments is drawn as the separator the region types (`log(8; 2)` with a
decimal comma, `log(8, 2)` with a decimal point), not `|`: a formula's brackets get that separator
when a structure is inserted and again whenever the line is built up from its linear text, which
writes every separator as `│` (`formula::argument_separators`).


## 38. Canvas, part 1: a drawing block on millimetre paper (21 December 2026)

**Insert › Canvas** (`insert.canvasBlock`) puts a canvas for sketches and diagrams in the text:
a Drawing Canvas as wide as the section's text, 60 mm tall, alone in its paragraph, with a
caption below it, centred: the label ("Gambar" where the region is Indonesian, else "Figure")
and a `SEQ` number, made by the same code as References › Insert Caption, so the numbers follow
the document's order and Table of Figures and cross-references find them. The caption is
ordinary text: a description is typed after the number ("Gambar 3 – Denah balok").

The canvas is an ordinary `wpc:wpc` with one addition, its millimetre paper
(`CanvasStyle::grid`, a `CanvasGrid` of step, show and snap). The paper is drawn only on screen
(`DisplayOptions::placeholders`), inside the canvas's clip and behind its members: a line every
step (1 mm by default), stronger ones every 5 and 10 steps, at most 2000 lines each way. Printed,
exported to PDF, or opened in Word, the canvas is a plain canvas. In DOCX the paper rides in our
`wpc:extLst` extension `urn:wordku:canvas-grid` as `<wku:grid step show snap/>`, beside the
turn's extension; a hostile step is clamped to 0.5–10 mm.

While a canvas is selected (or a member of it) the contextual **Canvas** tab comes up, and goes
away when the selection leaves it: Shapes (the shape gallery), Lines (lines, arrows and
connectors), Text Box, Grid (Show Grid, Snap to Grid, Grid Step: `canvas.grid`) and Size (its
height in millimetres). A shape drawn on the canvas goes where it was drawn, its corners on the
lines when the paper snaps (`canvas::add_member_at`); one inserted without a place is centred, on
the lines too. The canvas isn't moved or turned with the mouse, and it shows one handle, in the
middle of its bottom edge, which makes it taller or shorter; its drawing keeps its place and size.

A canvas goes in the body, not in a table, header, footer or text box. Labels on shapes,
dimension lines, the civil-engineering shapes and the Canvas pane are the next parts
([`canvas-roadmap.md`](canvas-roadmap.md)).

Snap points (21 December 2026). Where a canvas snaps is its own setting, apart from the paper's
step: every 1, 5 or 10 mm (`CanvasGrid::snap_step`, `canvas.grid` `snapStep`, Canvas › Grid ›
Snap Every; 0.5–50 mm, written as `snapStep` in the extension). While it snaps, each snap point is
drawn as a dot over the lines, on screen only (at most 100 000 dots a canvas). A member moved
or resized on the canvas (`arrange.bounds` with a member picked) lands on the points
(`canvas::snap_frame`): moved, its top-left corner goes to the nearest point and it keeps its size;
resized, each edge that moved goes to the nearest point. Dragging shows the frame on the points as
it goes, so it lands where it is shown. Nudging with the arrow keys still moves by its usual step.

Close snap points (1 mm) are drawn as smaller, fainter dots than far ones, so the paper stays
readable.

Shape labels (21 December 2026). **Canvas › Label** (`canvas.label`) gives the shape picked in a
canvas a label: a text box of its own in the same canvas, with no fill or outline, that names its
shape (`ShapeExtra::label_of`, the shape's drawing id, given one if it has none) and where it sits
(`ShapeExtra::label_pos`: on the shape, above, below, left or right of it). Every change to a
canvas's members puts each label back by its shape (`canvas::label::place_labels`, called from
`edit_canvas`): moved or resized, the shape takes its label along; deleted, its label and the
label's text go too. A label is one line high (6 mm), as wide as its shape above, below or on it
(at least 30 mm) and 30 mm wide beside it, 1 mm from the shape, its text centred, or aligned
toward the shape when beside it. An empty text takes the label away. In DOCX the label is an
ordinary text box named "Shape Label <id> <position>", which reading makes a label again, its
shape keeping its drawing id; Word shows the text where it was. A connector's label (on its
middle, "Connector Label <id>") is unchanged.

Arrange in a canvas (21 December 2026). A Shift+click on another member of the canvas whose
member is picked picks it too, or takes it out (`select.member` with `add`; `CanvasMember::also`,
`canvas::picked_members`); the members picked along with the first are outlined. **Canvas ›
Arrange** acts on the picked shapes (labels never: they follow their shapes):
`canvas.align` lines them up left, centre, right, top, middle or bottom along the box around
them, or one shape alone along the canvas; `canvas.distribute` spaces three or more evenly
between the outermost two, across or down; `canvas.order` brings them in front of the others or
sends them behind, all the way or one step, keeps the labels in front of every shape, and keeps
the same shapes picked where they now are. Grouping shapes inside a canvas is left out: a group
in a canvas can't yet be picked, labelled or moved on its own.

Dimension lines (21 December 2026). **Canvas › Dimension** draws a dimension line on a canvas:
pick Arrow, Tick or Dot Ends, drag from one end of the measure to the other, and type the measure
in Label. `canvas.dimension` puts its ends on the snap points and makes it straight across or
down when it was drawn within 2 mm of that; its measure becomes its label (above it, or on the
left of an upright one). It is a freeform (`ShapeExtra::dimension`, a `DimEnd`) whose geometry
is made by `canvas::dimension::geometry`: the line, a 3 mm bar across each end, and the ends
(a filled 2.5 mm arrowhead, a 45° tick, or a filled dot). The line runs between two corners of
the frame inset by 2 mm (room for the ends), top-left to bottom-right or, flipped, bottom-left
to top-right. Whenever the canvas's members change, each dimension line's geometry is made
again for its frame (`refresh`, from `edit_canvas`), so its ends keep their size when it is
made longer; moved or resized, its ends rather than its frame go to the snap points. With a
dimension line picked, Dimension changes its ends. In DOCX it is an ordinary freeform
(`a:custGeom`) named "Dimension <ends>", which Word draws as it is and reading makes a
dimension line again.

Civil-engineering symbols, part 1 (21 December 2026). **Canvas › Civil Engineering ›
Symbols** places the symbols of `docs/canvas-symbols.md` groups A–D: supports (pin, roller,
fixed, internal hinge, spring), members (beam, column, Pratt truss), loads (point, uniform,
triangular, trapezoidal, moment) and hatching (ground, soil). Pick one in the gallery (its tile
drawn from its own geometry), then click on the canvas to put its anchor there at its usual size,
or drag to draw it over a box (`canvas.symbol`). The anchor is the point that matters: a
support's joint, a member's end, a load's point of action, a hatch's corner; it goes onto the snap
points when the symbol is placed or moved (`symbol::snapped_move`, mirrored with the symbol).
Loads get their usual label (P, q, M). Each symbol is a freeform (`ShapeExtra::symbol`, a
`SymbolKind`) whose geometry `canvas::symbol::geometry` makes for its frame, again whenever the
canvas's members change: a longer truss gets more panels and a wider load more arrows, while the
hatching, wheels and arrowheads keep their size. Outlines are open paths that come back to their
start, so only arrowheads and joints are filled. Rotate 90° and Flip in the same group turn and
mirror the picked symbol. In DOCX a symbol is a freeform named "Symbol <code>", which Word draws
as it is and reading makes the same symbol again.

Civil-engineering symbols, part 2 (21 December 2026). The gallery gains groups E and F of
`docs/canvas-symbols.md`: a grid axis (a chain line with a bubble whose name is its label,
centred in the bubble however the axis is turned or flipped), a centre line (labelled CL), and
sections: rectangle, steel I/WF, channel, angle and pipe (filled; the pipe a single ring
outline), a reinforced section (the concrete outline, a stirrup with a 135° hook at the cover,
and bars along the top and the bottom), a single bar and a stirrup. A section's anchor is its
centre. **Canvas › Section**, shown while a section is picked, sets the sizes its frame doesn't
give, in millimetres on the page (`canvas.section`): the web and flange of an I or a channel, the
wall of an angle or a pipe, and the cover, bar diameter and bars along the top and the bottom of
a reinforced section (at most 20 in a row). They are kept in `ShapeExtra::symbol_params` (boxed,
only the ones changed from the usual) and, in DOCX, after the code in the shape's name
("Symbol section.i t1=3 t2=4"), clamped to 0.1–100 mm when read.

Canvas pane (21 December 2026). **View › Show › Canvas Pane** (`view.canvasPane`) opens a pane on
the right, as the Formula pane does: it opens by itself while a canvas (or a shape on one) is
selected and closes when the selection leaves it; the View check box keeps it open, and closing it
while it opened by itself hides it until another canvas is selected. Its tabs:
**Canvases** lists the document's canvases by their captions as they show ("Gambar 2 – Denah",
`canvas::canvases`) with their pages, and a click selects one (`canvas.goto`); **Shapes** lists the
members of the selected canvas (labels apart) by what they are and their labels, and a click picks
one, Shift+click one more; **Grid** sets the paper and the snap points (`canvas.grid`). A canvas
inserted at the end of the document now gets a plain paragraph after its caption, so writing goes
on in the text rather than in the caption.

Open channels (21 December 2026). The gallery gains **Open Channels** (`docs/canvas-symbols.md`,
group G) for sketches in hydrology and hydraulics: rectangular, trapezoidal, triangular,
compound (a main channel between two flood plains), parabolic channels and a culvert, and a
water-level mark. A channel's bed is a line with short 45° soil strokes on its outer side
(`Pen::soil_along`), and its water is a surface line across it where the level meets the bed
(`crossing`) with the ▽ mark over its middle and two short lines under it. Its anchor is its
invert. **Canvas › Channel** (the Section group, named for what is picked) sets the water depth in
percent of the channel's depth and, for trapezoidal and compound channels, the side slope 1 : m
(`canvas.section` `water`, `slope`; kept as `water=` and `slope=` in the DOCX shape name, clamped to
0–100 % and 1 : 0 to 1 : 10).

## 39. The user name follows the computer's (22 December 2026)

The user name that comments and tracked changes are recorded under, and whose initials show in
the title bar, was "WordKu User" (WU) until the person typed their own in File › Options ›
General. The desktop app now starts with the name of the person signed in to the computer
(`apps/wordcraft/src/user_name.rs`):

- Windows: the account's display name from the sign-in screen
  (`HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\LogonUI`,
  `LastLoggedOnDisplayName`), taken only when that screen's last account
  (`LastLoggedOnSAMUser`) is the one running WordKu, so a shared computer never gives someone
  else's name; otherwise the account name (`USERNAME`).
- macOS: the account's full name (`id -F`), otherwise `USER`.
- Linux and the BSDs: the full name in the account's `/etc/passwd` entry, otherwise `USER` or
  `LOGNAME`.

A name typed in File › Options still wins and is saved as before, and a name cleared on purpose
stays cleared. Earlier versions saved the built-in name with the preferences, so a saved
"WordKu User" is replaced too. Runs without preferences (`WORDCRAFT_NO_PREFS`) and the CLI, MCP
server and web build keep "WordKu User" (`Session::DEFAULT_AUTHOR`).

## 40. Formulas: equations solved for a variable (22 December 2026)

A formula line can be an equation: `Va − Vb ⩵ 0`, typed `==`. It defines nothing. When a formula
below reads a name that nothing above defines, the equations above are solved for it with the
variables as they are at that formula, so the equation may come before `Va := 15`
(`crates/doc/src/math_calc/solve.rs`).

- **Which equations.** Those that share unknowns with the one wanted, directly or through others.
  Equations with one unknown go first, one after another; the rest is a system, from which the
  unknowns with too few equations are left out (each unknown is paired with an equation).
- **One unknown.** A straight line is solved directly. Otherwise roots are looked for by sign
  changes and touching points between 10⁻⁹ and 10¹² on both sides of zero. The smallest positive
  one is used, and `CalcWarning::Several` names others.
- **Several unknowns.** Newton's method with numerical slopes and full pivoting; linear systems
  take one step. Systems that aren't linear are tried from eight starting points, so a solution
  can be missed.
- **Units.** Each unknown first gets a unit of its own that isn't known; every addition or
  comparison that needs one kind of unit then says what one of them is (`CalcError::UnitRelation`,
  which never leaves the solver).
- **Limits.** 1,000 equations in a document, 100 connected unknowns, and a cap on the work of one
  solution and of all in a document. Solutions are kept until the next definition or equation.
- An equation whose variables are all defined is checked: a warning when its sides differ.
- `⩵` is an ordinary character in the equation, in the DOCX file too, so Word shows it (not tested
  with Word itself). Where no installed font has it, WordKu draws a bold `=`.
- The Formula pane's Variables tab lists solved variables ("Solved in block n"), and the function
  picker has a category Equations.

## 41. A blue icon, and one for documents (22 December 2026)

The app icon keeps its shape and changes colour: a sky-blue tile (`#59A1EF`, was brick red), a
white W (was emerald) and blue lettering (`#1D5CA8`). The macOS DMG background and the update
window's accent follow.

Files that open in WordKu now have an icon of their own in Explorer: the app icon on a sheet of
paper with a folded corner (`assets/app-icon/wordku-document.svg`; up to 32 px
`wordku-document-small.svg`, a W alone). It is the second icon in `wordku.exe`
(`apps/wordcraft/build.rs`), and the installer's file types name it (`IconIndex="1"` in
`packaging/windows/wordcraft.wxs`). Explorer shows it for a type once WordKu is that type's
default app; the installer still never makes itself the default. macOS and Linux keep their
systems' document icons.

## 42. Blue window headers in the light theme, and Export (22 December 2026)

In the light theme every window's header is the icon's blue (`theme::ICON_BLUE`, `#59A1EF`): the
main window's title bar, the bar of Full Screen View, the dialogs, the file browser, the Read Aloud
player, Colors, Zotero's alerts, Add a language and the update cards. What is drawn on it takes its
colours from `Tokens::on_header`: dark blue text, since white on this blue is only 2.7:1. The
dark theme is unchanged, and so are the side panes, docked or floating.

egui draws a front window's title with colours from the context's style, so
`window_close::show_window` sets them while the title is drawn and gives the window's contents the
style back.

On Windows 11 the caption the system draws above the title bar follows
(`apps/wordcraft/src/caption.rs`). A second document window that is already open when the theme
changes keeps its caption's colour until it is opened again: eframe hands out only the first window.

The button at the right of the tab strip that opened File ▸ Export was called Share. It is now
called Export and drawn like Comments beside it.

## 43. Rename Document shows the folder (22 December 2026)

The dialog a click on the title opens has the full address of the file's folder above the name,
wrapped when it is long and selectable for copying. A document without a file says "Not saved".

## 44. The main window's title row is grey again (22 December 2026)

Section 42 coloured both the caption the system draws and the row under it (AutoSave, the Quick
Access Toolbar, the document's name, Search and the account). Only the caption is blue now; the row
and the bar of Full Screen View have their grey back (`Tokens::title_bar`, apart from
`Tokens::header`). On macOS the row is the window's title bar, so there it stays blue. Dialogs keep
their blue headers.

## 45. Gill Sans is drawn in Gill Sans MT (23 December 2026)

A document made on a Mac asks for Gill Sans, which Windows doesn't have; Microsoft Office installs
the same design as Gill Sans MT. A missing Gill Sans (or Gill Sans MT, or Gill Sans Nova) is now
drawn in whichever of the three is installed before any other sans font
(`crates/fonts/src/word.rs`). They aren't treated as metric twins, since their widths haven't been
compared: the status bar still lists the font, now as shown in Gill Sans MT.
## 46. Ribbon tabs while editing a header with two windows open (23 December 2026)

With a second window open, a click on Insert, Home or another tab while editing a header or
footer did nothing: the Header & Footer tab came straight back. The tab to go back to when the
header closes was kept once for all windows, so the window not in its header forgot it on every
frame and the other one took its tab again. It is kept per window now (`ribbon::show`), and so is
the one for the Canvas tab.

## 47. The cover page fits its page and has no header or page number (23 December 2026)

Insert › Cover Page used fixed empty lines, so on smaller paper or wider margins it ran onto a
second page, and it showed the document's header, footer and page number. It is now a section of
its own at the start (`crates/engine/src/cmd/insert/cover.rs`): the first section's paper and
margins, no header or footer, its title and author spaced down the page by shares of the text
height and brought closer, then the title made smaller, until it fits on one page. The text after
it starts on the next page, numbered 1.

The cover is marked as Word marks its own, a "Cover Pages" building-block content control around
its paragraphs, so it is found again after saving (`cover_end`). A document that has one can't
take another: Insert › Cover Page is greyed out. Its page takes no header or footer: going into one there is refused, one inserted with the caret on the
cover goes on the text's pages, and one made from a later page goes in the first section after the
cover.

## 48. Blank pages before the text (23 December 2026)

Insert › Blank Page used to put two page breaks at the caret. It now adds an empty page before the
document's text, after the cover if there is one (at the top without), and after the blank pages
already there, as many as wanted. Like the cover, each is a section of its own with the text's
paper and margins, no header, footer or page number, marked by a building-block content control
(gallery "Blank Pages") so it is found again after saving (`front_pages`). The text after them is
still numbered from 1, and its pages keep their headers; one asked for on a blank page goes there.

## 49. Cover and blank pages: their own text only, one page each, no margins; wrapping keeps a picture in place (23 December 2026)

- A canvas (Insert › Canvas and Drawing Canvas), a formula and a caption can't go on the cover or
  a blank page (`front_page_off`): they are numbered and listed in the tables of contents and
  figures.
- Text that runs past the bottom of the cover or a blank page (Enter, typing, a paste) goes on to
  the next page instead of making a second cover page: after every edit the page's end (its section
  break and the end of its mark) moves up to the last paragraph that fits, and a paragraph that
  runs past the page is split where it ends (`keep_front_pages_whole`, run from `Session::run`).
  When the next page is a blank page, its mark moves up with the text, so it stays one.
- The cover and blank pages have no margins (top, bottom, left and right are 0).
- Wrap Text: an In Line with Text picture or shape made Behind Text, In Front of Text or any other
  floating wrap stays where it was drawn, as in Word, in one undo step (`objects::arrange::wrap`);
  it used to jump to the top left of its paragraph. Bring Forward and Send Backward do the same.

## 50. In Front of Text covers the text below it; a shape drawn on a blank page keeps it one (23 December 2026)

- A picture or shape set to In Front of Text (or another wrap that floats above the text) is now
  drawn after all the text on its page, as in Word. It was drawn right after the paragraph it is
  anchored to, so the paragraphs below that one were drawn over it, also after it was dragged.
  Behind Text objects stay under all the text. The order is changed on each finished page
  (`floats::raise_front_floats`, called from `pass.rs`), so where the text goes is not changed.
- A shape drawn on a blank page or the cover is anchored at the start of the page's paragraph,
  before the page's mark. The page was then no longer found as a blank page, so a canvas, a
  formula and a caption could be inserted there, and its text could run on to a copy of it. The
  mark is now found anywhere in the page's first paragraph (`cover::front_mark_at`).

## 51. The craft-libs and winprint crates are kept in this repository (23 December 2026)

- WordKu took thirteen crates from `storytold/craft-libs` (proofing, the font store and catalog,
  PDF writing with its patched krilla, printing, the interface helpers, the web host messages)
  and two from `storytold/winprint.rs` over git, each at a pinned commit. They are now copies in
  `vendor/craft-libs` and `vendor/winprint.rs`, taken from those same commits, so a build no
  longer needs those repositories. Their licences (MIT OR Apache-2.0; winprint BSD-3-Clause) are
  in the allowlist and are kept with them; where each came from is in the folders' README.
- The source is unchanged, so the build is the same: `Cargo.lock` keeps every version and only
  loses the git sources. Tests, examples and benchmarks are left out (some carry font files).
- The PDF writer's four ICC colour profiles (CC0-1.0) are now files of this repository, so they
  have rows in `ATTRIBUTION.md`.
- Still fetched from storytold: the egui and winit forks, the CI workflows
  (`craft-common-actions`), the bundled fonts (`craft-fonts`) and the language data
  (`craft-i18n`).

## 52. The egui and winit forks are kept in this repository (23 December 2026)

- The egui crates WordKu took from `storytold/egui` over git are now copies in `vendor/egui`
  (`egui`, `eframe`, `egui-winit`, `egui_glow`, next to the `epaint` and `egui-wgpu` already
  there), and winit from `storytold/winit` is in `vendor/winit`, all from the same commits as
  before. Their licences (MIT OR Apache-2.0; winit Apache-2.0) are kept with them.
- `ecolor`, `emath`, `epaint_default_fonts`, `egui_extras` and `egui_kittest` were the same in the
  fork as their crates.io 0.37.0 releases, so they now come from crates.io (no font files enter
  this repository). Three patch entries that nothing used are gone.
- The source is unchanged. eframe's default window icon is now a file of this repository, so it
  has a row in `ATTRIBUTION.md`.
- No Rust code is fetched from storytold any more. Still fetched: the CI workflows, the bundled
  fonts and the language data.

## 53. CI of this repository's own: the gate and the Windows ARM64 build (23 December 2026)

- The gate (`ci.yml` → `gate.yml`) and the Windows ARM64 build (`windows-arm64.yml`) no longer
  call `storytold/craft-common-actions`. That repository has no licence, so nothing was copied
  from it; the workflows are written here from scratch and do the same jobs: the gate runs
  `cargo xtask ci` on Ubuntu 24.04 with craft-i18n and craft-fonts checked out, and checks that
  `Cargo.lock` is unchanged; the ARM64 job builds the MSI with `packaging/windows/package.ps1` on
  an x64 runner, then installs it for the current user on a Windows 11 ARM64 runner, checks that
  `wordku.exe` and `wordku-cli.exe` are ARM64 programs, runs `wordku-cli commands` and uninstalls.
- The gate's check keeps its name, `gate / gate (ubuntu-24.04)`, which the branch ruleset of
  `main` requires.
- Still calling craft-common-actions: the release workflows, FreeBSD, Nix, packaging lint,
  SonarCloud and the printing checks (see §54).

## 54. No FreeBSD, Nix or SonarCloud workflows; packaging lint and printing written here (23 December 2026)

- The FreeBSD, Nix and SonarCloud workflows are gone, at the owner's decision (with
  `sonar-project.properties`); the Nix one had no `flake.nix` to check. `packaging/freebsd`
  stays, but no CI job builds on FreeBSD.
- `packaging-lint.yml` no longer calls craft-common-actions: it runs actionlint, parses the
  PowerShell scripts, and `.github/scripts/packaging-lint.sh` runs shellcheck, checks the XML
  files, the installer source's icons and GUIDs, the desktop entry, the AppStream metadata and
  the two Flatpak manifests.
- `printing.yml` checks out craft-i18n and craft-fonts itself.
- Only the release workflows (`release.yml`, `release-unsigned.yml`) still call
  craft-common-actions.

## 55. Releases in their own repository, andriyanto/wordku-release (23 December 2026)

- Releases are built and published in
  [andriyanto/wordku-release](https://github.com/andriyanto/wordku-release), apart from the
  source, so its release page holds the installers and notes only. Its workflow, written there
  from scratch, builds a chosen commit of this repository, unsigned, for the same platforms as
  before and leaves a draft for the owner to publish (`docs/releasing.md`).
- `release.yml` (the original project's signed release, which needed its secrets and could not
  run here) and `release-unsigned.yml` are gone from this repository. No workflow calls
  `storytold/craft-common-actions` any more.
- The app looks for updates in andriyanto/wordku-release (`UPDATE_REPO`, `RELEASES_URL`), the
  Windows installer's "update information" link points there, and so does an AppImage's update
  information (from the release workflow's `GITHUB_REPOSITORY`). Copies up to 1.4 still look in
  andriyanto/wordku, so the first release made in wordku-release is published there once too.

## 56. One pin for the fonts, proofing data and translations: wordku-support.rev (23 December 2026)

- The fonts WordKu embeds, the proofing data (`language-data/`) and the interface translations
  (`locales/`) now come from [andriyanto/wordku-support](https://github.com/andriyanto/wordku-support),
  pinned by one file, `wordku-support.rev`. It replaces `craft-i18n.rev` and the craft-fonts
  commit the workflows each named; `CRAFT_FONTS_DIR` and `CRAFT_I18N_DIR` both point at the one
  checkout. The repository holds the same files as the commits used before (craft-fonts
  `b076417`, craft-i18n `1e51542`; only the other apps' catalogs are left out), plus the Antonio
  font (OFL-1.1, Regular and Bold), which is now embedded.
- The gate, printing and Windows ARM64 workflows check it out (the ARM64 build now embeds the
  fonts too, as a release does), the Flatpak manifest names it, and the test that kept the
  manifest and `craft-i18n.rev` equal now checks `wordku-support.rev`.
- Language packs downloaded at run time (`crates/engine/src/packs`) still come from
  storytold/craft-i18n's releases: that is a separate, opt-in download, not the build.

## 57. No web build (23 December 2026)

- WordKu is built for Windows, macOS and Linux only, at the owner's decision. The browser app
  (`apps/wordcraft-web`), its packaging (`packaging/web`), the wasm check in the gate
  (`cargo xtask wasm`) and the printing workflow's browser check are gone, with the two vendored
  crates only it used (`craft-web-api`, `craft-web-host`).
- Code under `cfg(target_arch = "wasm32")` in the other crates is left where it is: it is no
  longer built or checked, and goes when the code around it is next changed.
- The CLI, the control channel and the MCP server stay.

## 58. Insert › Cover Page takes a template from the cover folders (23 December 2026)

- The Cover Page button is no longer a menu with one built-in cover: it opens a dialog of the
  cover templates, each shown as a thumbnail of its page. One is picked (a click; a double
  click inserts) and **Insert** puts it at the start of the document. The button is off once the
  document has a cover, as before.
- A cover template is a .docx or .dotx file of **one page**. A file that doesn't read or lays out
  to more than one page is left out, and the dialog says how many were. The folders are read
  each time the dialog opens: the one installed with the app (`Cover Pages` beside the program
  on Windows, `Resources/Cover Pages` in the macOS bundle, `share/wordku/covers` on Linux; the
  five covers of `andriyanto/wordku-support`), then the user's own, `Cover Pages` in the settings
  folder, which the app makes. The dialog shows both folders' addresses
  ("Default:" and "Yours:"), which can be selected and copied.
- The dialog opens on the files' names alone, in two parts, **Default** and **Yours**, in a list
  that scrolls. Each file is read, checked and drawn on a worker thread (the tiles in view
  first); until then its tile is an empty page, and a file that is no cover then leaves the
  list. What was drawn is kept while the app runs, by the file's path and time. A name too long
  for its tile is cut with an ellipsis and shown whole on hover.
- **Import…**, between Insert and Cancel, shows the file dialog (cover templates: .docx, .dotx)
  and copies the picked file into the user's cover folder, where it joins "Yours", picked. A
  file of that name already there is kept (the copy is "Name (2)"), and a file that is no
  cover is refused with the reason. The status line and the line for that reason are always
  there, and the list keeps its height, so the buttons don't move while files are read.
- **File › Export › Cover page template (\*.docx)** (`file.exportCoverPage`) writes the
  document's cover page alone, as it is now, to a file Insert › Cover Page takes: a cover the
  user changed becomes a template. The choice is off without a cover. The file dialog starts
  in the user's cover folder, so the file is listed under "Yours". The file holds the cover's
  paragraphs, shapes and text boxes on its own page, with the styles and lists they use; the
  text after it, headers and footers, comments, the document's properties, sources and
  building blocks, and pictures the cover doesn't show stay behind. The document is not
  changed. A cover that would not be one page as a file is refused, and nothing is written.
- The cover is put on the document's paper with the template's margins, in a section of its own
  with no header, footer or page number, as before. What the template places from the page's
  edge keeps its place, so on paper of another size than the template's (the installed ones are
  A4) the cover is not rescaled. Its styles, pictures and text boxes come along
  (`Document::adopt_with`).
- The cover made in code (title, subtitle, author, date) is gone. `insert.coverPage` takes
  `{"file": path}`; `insert.listCoverPages` lists folders; `ui.coverPage` opens the dialog.
- The installers carry the covers (`copy_covers` in `packaging/env.sh`, `package.ps1`, the MSI's
  `CoverPages` group); the Flatpak does not yet. `wordku-support.rev` moves to the commit that
  has them.

## 59. A cover or blank page keeps its end (23 December 2026)

- Backspace at the start of the text after a cover or blank page, and Delete at the end of one,
  joined the two paragraphs. The page's end went with it (its mark's close and its section), so
  the page was ordinary text again: it took the text's header, margins and page number, and a
  canvas or formula could go on it. Both keys now do nothing there
  (`cover::keep_front_page_end`, asked before the command runs), also with Ctrl.
- Checked and unchanged, with a test: a shape drawn on the cover, one moved onto it from the
  text, one pasted at its start or end, Enter and pasted paragraphs before its mark, and
  Backspace or Delete at its marks all leave it the cover.
- Still as before: deleting a selection that runs from the cover into the text removes the
  cover's end with what was selected.

## 60. Picking a picture or a shape brings up its tab (23 December 2026)

- Selecting a picture (a click on it) switches the ribbon to **Picture Format**; selecting a
  shape, text box or Drawing Canvas switches it to **Shape Format**. Leaving the object goes
  back to the tab shown before, as the Canvas and Header & Footer tabs already did
  (`ribbon::object_tab`, `ribbon::show`).
- It happens once for each object picked: another tab chosen while the object stays selected
  is kept, also after the object is left. From one object straight to another, the tab to go
  back to is the one from before the first.
- The caret merely sitting after a picture in the text (an arrow key past it) changes nothing,
  though the tab is offered there as before. A canvas from Insert › Canvas keeps its own tab.
- Any way of selecting counts, a right-click too: the tab is up behind the context menu.
- Not done: typing inside a text box goes back to the earlier tab (the box is no longer the
  selection); moving a shape to another paragraph counts as picking it again.

## 61. Help › Video Tutorial (24 December 2026)

- The Help tab has a **Video Tutorial** button beside Help. It opens the owner's playlist of
  WordKu tutorials on YouTube (`VIDEO_TUTORIAL_URL`,
  `https://www.youtube.com/playlist?list=PLd7CRfwocYkk`) in the user's browser, the way Join
  the Community and Discussions open their pages. The command is `ui.videoTutorial`
  (`help.videoTutorial`).
- The address is compiled in: a new playlist needs a new release.

## 62. Shapes: connectors from Shape Format, the line in the Format Shape pane, connectors that stay joined (24 December 2026)

- **Shape Format › Shapes** lists the six connectors (straight, elbow, curved; plain or with an
  arrow) under the shapes, as Insert › Shapes does (`ribbon::insert::connector_items`).
- **The Format Shape pane** has a **Line** section under Fill: No line or Solid line, its
  colour, width, dash type (solid, round dot, square dot, dash, dash dot, long dash, long dash
  dot, long dash dot dot) and cap type (flat, square, round), and for a line or a connector a
  begin and an end arrow with their size (small, medium, large). Under it, **Effects**: shadow
  (none or a preset), glow size and soft edges. A drag of a width or a size undoes in one step.
- `shape.outline` takes the new keys `dash`, `cap`, `arrowStart`, `arrowEnd`,
  `arrowStartSize`, `arrowEndSize`. With one of them and no `color`, the colour stays; with no
  key, or `width` alone, the outline is removed as before. Arrowheads are set on lines and
  connectors only.
- **Connectors stay joined after an edit of the text.** Enter between the anchors of a
  connector and its shapes (or lines added above some of them) moved some and left the rest:
  the connector kept the place its own anchor gave it, cut off from its shapes, until a shape
  was next moved. Glued connectors that float in the text are now routed again after any
  command that changed the document (`connectors::reroute_floating`, `Session::run`), in the
  same undo step. Connectors inside a group are left to the drawing commands, as before: the
  text does not move a group's members against each other.
- **Arrowhead kinds.** An arrowhead is drawn in the shape of its kind (they were all drawn as
  triangles, whatever a file said): Arrow (a filled triangle), Open Arrow (two strokes),
  Stealth Arrow, Diamond Arrow and Oval Arrow, the last two centred on the line's end
  (`display::objects::arrowhead`). The pane's Begin arrow and End arrow offer them, and
  `shape.outline`'s `arrowStart` / `arrowEnd` take a kind (`triangle`, `arrow`, `stealth`,
  `diamond`, `oval`) as well as true, false or `none`. A document with such arrowheads from
  Word now shows them as Word does, where it showed triangles.
- **Group and Ungroup in the context menu** of a picture or shape (`arrange.group`,
  `arrange.ungroup`, as Layout › Arrange › Group): a right-click on one of several picked
  together (Shift+click) keeps them picked and offers Group; on a group, Ungroup. A group moves
  as one, so Enter in the text no longer pulls a drawing apart.
- Not done: the line has no transparency, join type or compound type (the model has none); the
  line is not shortened under an arrowhead; ungrouped, the shapes
  themselves still move with their own anchors, so Enter between two anchors stretches the
  connector instead of moving the drawing as one (grouping the shapes keeps them together).
- A document with glued connectors pays for this on every edit: one pass over the paragraphs'
  objects and the object index of the layout. Documents without them return after the pass.

## 63. AI Agent: a pane that runs Claude Code on the open document (24 December 2026)

What it is. A ribbon tab, **AI Agent**, and a task pane where the user asks about the document
or says what to change, and Claude Code answers and works on it. Claude Code is the program
the user installed, run as it is; WordKu does not include it.

Why it is built this way. Anthropic does not let other applications offer a Claude.ai sign-in
or send requests on a subscription's credentials; it does let a user sign in to the unmodified
Claude Code with their own account where a product runs it (Claude Code's "Legal and
compliance" page, read 24 December 2026; a support conversation of the same day confirmed the
reading, and its open points were passed to Anthropic's staff: whether an installer may carry
Claude Code, whether account details may be shown, how the Commercial Terms are accepted). So:

- **WordKu never signs anyone in and never sees a credential.** Sign In… opens a terminal
  window that runs `claude auth login`; Claude Code does the rest in the browser and keeps what
  it gets. Sign Out runs `claude auth logout`. The pane shows only whether Claude Code says it
  is signed in (`claude auth status`), no name and no plan.
- **The name is WordKu's own** ("AI Agent"). That it runs Claude Code, and that WordKu is not
  made or endorsed by Anthropic, is said in plain text in the pane. No Anthropic name or logo
  is a tab's, a command's or a button's.
- **Claude Code is not in the installers.** Without it the pane says so and links to
  Anthropic's installation page. It is looked for on the `PATH` and in the folders its
  installers use (`agent::find_claude`; `WORDKU_CLAUDE` names it otherwise).
- **The owner has to accept Anthropic's Commercial Terms of Service before this is released**
  (the page asks it of any product that runs Claude Code). That is not done by this change.

How a request runs (`crates/ui-egui/src/agent.rs`).

- Each request starts `claude -p --output-format stream-json --verbose
  --include-partial-messages --mcp-config <file> --strict-mcp-config --allowedTools mcp__wordku
  --append-system-prompt-file <file>`, with `--resume <session>` after the first, the request
  on its input, in a folder of its own (`<settings>/agent`). `agent::parse_line` reads its
  output: the session, the answer as it is written, the end of the run.
- The document is reached through WordKu's MCP server, `wordku-cli mcp --connect
  127.0.0.1:<port>`, on **a control channel opened for the agent alone**
  (`control_server::start_agent`): a free port, its own key file, and a caller's wait of 30
  minutes instead of 60 seconds (`WORDCRAFT_CONTROL_REPLY_SECS` gives the MCP bridge the same
  patience).
- **The gate.** Requests on that channel are not run as they come (`agent::drain`). A look
  (`engine.commands`, `document.inspect`, `ui.inspect`, `ui.parity`, `ui.render`,
  `ui.screenshot`) and a command that changes nothing in the document run at once. Everything
  else waits in the pane with its name and parameters: a command that changes the document,
  and every `file.`, `ui.`, `help.`, `print.`, `mailings.` and `developer.` command, changing
  the document or not. The user presses Allow, Allow All (this and the rest of the same
  request) or Decline; a declined request is answered with an error that says so. The pane's
  own commands (`ui.agent…`) are refused on the channel: the agent cannot allow itself.
- What one request changed is one step to undo. Stop ends Claude Code and declines what waits.

Files with a request (**Attach…**, `ui.agentAttach`, `agent::attach`).

- A file attached to the request being written is copied into `<settings>/agent/attachments`,
  under a number and a plain name, and the request tells Claude Code where the copies are.
  That folder is inside the one Claude Code runs in, the only place it may read without an
  approval; nothing is said of where the file came from, and no other folder is opened to it.
- A picture, a PDF or a text file is copied as it is. A document WordKu reads (.docx, .dotx,
  .docm, .odt, .rtf, .doc) is attached as its text, in Markdown: Claude Code cannot open those.
- **Video and sound are refused, with the reason**: Claude Code reads pictures, PDFs and text,
  and a film it cannot read would only look attached.
- At most 10 files a request, 50 MB each. A file's name in the pane takes it off again. The
  copies stay for the conversation (a later request may speak of them) and go with New
  Conversation.

The box to write in.

- One rounded box holds the attached files, the text, and under it **+** (add a file, the same
  as Attach…), the **model** that answers and Send. The models are Default (Claude Code's own
  choice, no `--model`), Opus, Sonnet and Haiku: Claude Code's aliases for its model families
  (`agent::MODELS`, `ui.agentModel`), so a new model of a family needs no change in WordKu.
  The choice holds for the requests that follow and is not kept between runs.

- In the box, **Enter sends** and **Shift+Enter starts a new line**. Enter is taken from the
  frame's input before the box sees it, so no line is started before the text goes.
- An attached file is shown as a tile over the text: the picture itself, small, when it is one
  (decoded once, with limits on its size), else a tile with its kind (PDF, TXT, DOCX); its
  name under it, and a button on its corner to take it off.

The agent writes into the document.

- Asked for a report, the agent does what it does for any change: it runs WordKu's commands
  through the MCP server (`text.insert`, styles, tables), each waiting to be allowed unless
  Allow All was pressed for the request.
- **A text of 40 characters or more is typed in**, 12 characters a frame, as if by hand
  (`agent::type_on`), and its request is answered when all of it is in. The result is the same
  document one `text.insert` makes (a test compares the two). Each piece goes on from where
  the last one left the caret, so a click elsewhere while it types does not scatter the text;
  the agent's next request waits until the text is in. Stop leaves what was typed and answers
  the request as stopped.

Limits, and what was not tried.

- **It has not been run against a real Claude Code.** The tests use a script that answers in
  Claude Code's documented output format; the flags are from its documentation of 24 December
  2026. The sign-in check assumes `claude auth status` prints `loggedIn` in JSON or ends with
  an error when signed out; where that is wrong the pane says "Sign-in not checked" or the
  wrong state, and a request still shows Claude Code's own error.
- macOS: `wordku-cli` is not inside the app bundle (it is a download of its own), so the pane
  reports that the agent cannot reach the document until it is beside the app.
- One conversation for the app, not one a window. The conversation is not kept between runs.
- With an instance id set and `--control` in use as well, both channels write the same key
  file name, and the one opened last wins.
- Nothing limits what Claude Code itself may do beyond its own rules for `-p` runs: its file
  and shell tools need an approval nobody can give there, so they are refused, and it is
  started in an empty folder.

## 64. The macOS tests run on main, not on every pull request (24 December 2026)

- Of the last 15 runs of the Printing workflow, 8 failed, each on `Print (macos-latest)` alone
  and each the same way: the job was cancelled 15 minutes after it was made, with no runner
  and not one step run. GitHub's note on those jobs: "The job was not acquired by Runner of
  type hosted even after multiple attempts", and "Due to capacity constraints, jobs targeting
  macOS arm64 runners may experience longer queue times." The 7 runs that got a runner passed:
  nothing was wrong in the workflow or the tests.
- `printing.yml` now runs Linux and Windows for a pull request, and macOS as well for a push to
  `main` and for a run started by hand (the matrix is chosen by `github.event_name`). A pull
  request is no longer red for a queue, and the macOS runners are asked about half as often.
- The cost: what breaks only on macOS shows after the merge, on main's run. A branch can be
  tried there first by starting the workflow by hand on it. A run on main can still end in the
  same cancellation; it is run again by hand (there is no automatic retry).

## 65. AI Agent: the pane sees a sign-in by itself (24 December 2026)

- First trial with a real Claude Code, on Windows ARM64: Sign In… opened the terminal and the
  browser, the sign-in went through, and `claude auth status` reported it; but the pane went
  on showing Sign In… until Check was pressed. The sign-in happens out of WordKu's sight, and
  nothing looked again after it.
- After Sign In… the pane now looks every 2 seconds, for up to 10 minutes, whether Claude Code
  is signed in (`agent::watch`), and stops once it is: the button turns to Sign Out by itself.
  It looks whether or not the terminal could be opened (the user may sign in in their own). A
  look that could not be made leaves the state as it was. Check is still there.

## 66. AI Agent: an API key, and no box to write in without an account (24 December 2026)

- **An API key can be pasted into the pane** (`ui.agentKey`, `agent::set_api_key`). It is the
  way Anthropic asks other applications to authenticate. WordKu keeps it in
  `<settings>/agent/api-key`, a file made for the user alone (mode 0600; on Windows the
  profile folder's own protection), the way Claude Code keeps its own credentials on Windows
  and Linux. With each request it is handed to Claude Code as `ANTHROPIC_API_KEY` in that
  process's environment, where Claude Code looks for a key. WordKu shows, logs and sends it
  nowhere; the field is emptied when the key is saved. Remove Key deletes the file.
- A key comes before the sign-in (Claude Code's own order): with one, requests are billed to
  the key's account by use, signed in or not, and the pane says "Using your API key".
- **Without an account the pane offers no box to write in.** It says that a sign-in or an API
  key is needed and shows both: Sign In… (Claude Code's own, as before) and the key field. The
  conversation, the box, + and the model choice come once Claude Code is signed in, a key is
  saved, or the user's own environment carries an account (`ANTHROPIC_API_KEY`,
  `ANTHROPIC_AUTH_TOKEN`, `CLAUDE_CODE_OAUTH_TOKEN`, or a cloud provider's switch). Sending
  is refused without one as well (`agent::ready`).
- Not done: the key is in a file, not in the system's credential store (Windows Credential
  Manager, the macOS Keychain, the Secret Service): that takes a dependency this change does
  not add. The key is not checked when it is saved; a wrong one shows as Claude Code's error
  on the first request.

## 67. A click on a shape of a canvas no longer moves the page (24 December 2026)

- Reported: with a canvas on the page, a click on a drawn symbol sometimes slid the page
  sideways, and the symbol went out of sight. It happened where the page is wider than the
  window (zoomed in, or with panes open).
- Cause: after a selection the view is brought to the caret. For a picture, a shape or a canvas
  the caret is that of the object's anchor, and for a canvas as wide as the text it sits at the
  canvas's far end; the view scrolled across to it (in the test, 1438 points).
- Now what is brought into view for such a selection is the object itself (the canvas, for one
  of its shapes), and an object any part of which already shows is left where it is
  (`canvas::selected_object_rect`, `update_caret_scroll`). An object out of sight (picked from
  the Selection Pane, or by a command) is still scrolled to.

## 68. Canvas › Electrical Engineering: circuit and installation symbols (24 December 2026)

- Asked: a set of electrical symbols for sketches, beside the civil ones.
- The Canvas tab has a group **Electrical Engineering** with a **Symbols** gallery of 46
  symbols in seven families: sources (cell, battery, DC, AC and current source, earth, chassis
  ground), passive components (resistor in both forms, variable resistor, potentiometer,
  capacitor, polarized capacitor, inductor, transformer, fuse, lamp), switches and protection
  (open and closed switch, two-way switch, push button, normally open and normally closed
  contact, relay coil, circuit breaker, isolator), semiconductors (diode, LED, Zener diode,
  thyristor, NPN and PNP transistor, operational amplifier), machines and meters (motor,
  generator, voltmeter, ammeter, wattmeter), installation (socket outlet, wall switch,
  distribution board, antenna) and wiring (wire, junction, crossing without connection,
  terminal).
- They are symbols like the civil ones: `SymbolKind` gained the kinds with codes `elec.…`
  (`crates/doc/src/connector.rs`), placed by `canvas.symbol`, snapped by an anchor, rotated,
  flipped, labelled, listed in the Canvas pane under their names, and saved as freeforms named
  "Symbol elec.…". Their sizes, anchors and drawings are in
  `crates/engine/src/cmd/canvas/electrical.rs`. A component on a wire has its terminals on the
  left and right sides of its frame at one level, and its anchor is the left terminal, so
  connectors and wires meet it on the snap grid.
- The drawings are this project's own, of the forms the public standards and textbooks describe
  (the rectangle resistor of IEC 60617 and the zigzag one are both offered). The letters of
  meters and machines are strokes: a symbol is geometry only, so it needs no font.
- Not done: values beside a component are typed as its label (Canvas › Label), not offered by
  default; logic gates, three-phase and single-line (one-line diagram) symbols are not in this
  set; wires do not join or break by themselves where they cross.

## 69. Help › Dukungan: how to support WordKu's development (24 December 2026)

- Asked: a page that says how to support WordKu's development, as a tab of About and from a
  button in Help.
- About has a fifth tab, **Dukungan**, and Help › Dukungan opens About on it
  (`ui.dialog {"name": "support"}`). The page says, in the owner's words, that WordKu is free
  and that whoever finds it useful may support its developer voluntarily; it lists the e-wallets
  (GoPay, DANA), each number with a button that copies it, and the name they are in
  (`crates/ui-egui/src/support.rs`).
- The text is Indonesian in every interface language: the wallets are Indonesian ones, and the
  wording is the owner's. It goes through the catalog like all interface text, so a translation
  can be added later.
- The numbers and the name are the owner's own, published at his request; they are not
  anybody else's details.
- WordKu does not take or handle a payment: the page only shows where one can be sent.

## 70. AI Agent: the page follows its writing, and the tokens used are shown (24 December 2026)

- Asked: while the agent types, the page its caret is on should be the page that shows; and
  after a request, the number of tokens it used, in the pane.
- Before, the view did go along with the agent's caret, but only as far as it must: the line
  being written stayed at the window's lower edge, and a new page showed as a strip at the
  bottom. Now, for a frame in which the agent wrote (`canvas.follow_writer`, set by
  `agent::type_on` and after a command of the agent's that moves the caret), the view moves
  once the line is past three quarters of the way down the window, to put it a quarter of the
  way down: the page being written shows below it (`canvas::update_caret_scroll`). At the end of
  the document's last page the view cannot go further down, as before. The user's own typing is
  unchanged.
- Claude Code's last line of a run (`"type":"result"`) carries `usage`: `input_tokens`,
  `cache_creation_input_tokens`, `cache_read_input_tokens` and `output_tokens`. The pane shows
  them under the answer: "Tokens used: 38,608 (input 38,511, output 97)", where input is all
  three input counts; the tooltip gives them apart. They are Claude Code's own count for that
  request (a continued conversation sends its earlier part again, mostly from the cache). A run
  that says nothing of its usage shows no line.
- Not shown: a cost. Claude Code reports an estimate in dollars, which is not what a
  subscription is charged, so the pane leaves it out.

## 71. Audit: what a window keeps is its own with several documents open (24 December 2026)

Asked: an audit of the code for things that go wrong once a second or a third document is open.
The audit followed one question through the interface: where is something kept between frames,
and is it kept for the window (or the document) it belongs to? Every window draws on every
frame, each with its own document made the active one, so a value kept once for the whole app is
read and written by every window in turn. Six faults of that kind were found and fixed; each
has a test with two or three windows that fails without its fix.

- **The ribbon stayed faded with two windows on different tabs.** The tab animations (the
  content's slide, the underline, the contextual tabs coming and leaving) were kept in egui's
  memory under one id. Two windows on different tabs began each other's slide again on every
  frame: the content stayed at the start of it (a fifth as opaque, 14 points aside), a
  contextual tab of one window kept "leaving" the other, and the frames never stopped. They are
  kept per window now (`ribbon/tabs.rs`, the id from `WordApp::window_id`). With animations off
  it did not show.
- **A dialog could not be moved with a second window open.** The frames a dialog has been
  centred for were kept once; a window with no dialog forgot them on every frame, so the dialog
  was centred again each frame (`dialogs/chrome.rs`).
- **Print preview could show another document's pages.** The preview's layout and page pictures
  were kept by the document's revision alone, which is a count of one document's changes: two
  files just opened are both at the same one. They are kept by the document and its revision
  now (`print_page.rs`). In the test the first document's preview showed the 16 pages of the
  second.
- **The AI Agent typed into whichever document was active.** A text half typed went on in the
  document of the window the user clicked, at a caret that was the first document's (in the
  test: "offset 43 is not a character boundary"), and what a request changed was merged into
  one undo step in the wrong document's history. A request now belongs to the document that was
  open when it was sent: its typing, its commands (addressed to that document through the
  control channel's `doc`) and its undo step stay there, and the window the user went to is left
  alone. If that document is closed, the agent is told so.
- **The formula picker came back as soon as it was closed**, with a second document open whose
  caret was not in a formula: that window forgot the block the picker was put away for on every
  frame. Kept per window now, with the picker's tab and category.
- **A Format Shape drag lost its undo step, or took another document's.** The undo mark of a
  drag in the pane was kept once: another window's pane took it as soon as it drew and merged
  its own document's steps by it, or a window with the pane closed forgot it. Kept per window
  now, with the gradient stop being edited.
- Of the same kind, fixed with them: the message of a failed open or Save As on the File pages
  (a window with File closed forgot it), the request a dialog's colour field makes for More
  Colors (the Colors dialog could open over another document), and the label being typed in
  Canvas › Label.

Also checked, and found right: what the session keeps per document (the formulas' issues are
swapped with the document; the clipboard and the counts cache are the app's on purpose), the
caches a window drops when it shows another document (`sync_document`,
`CanvasState::show_other_document`), the print queue (it holds the pages already made), and the
caches keyed by document and revision (accessibility, language packs).

A test now does the fork's own features in a first, a second and a third document in turn (a
canvas with symbols, a shape and its line, a formula, a text typed by the agent) and checks that
each lands in its document, leaves the other two as they were, and is undone by its own history.

Not covered: this was not a reading of every line. The engine's commands were not audited one
by one (their own tests and the two fuzzers run in CI), and nothing was run on Windows or macOS,
where each window is a real one.

## 72. Engine audit: a keystroke no longer reads the whole document (24 December 2026)

Asked: an audit of the engine (`crates/engine`, 93,600 lines in 178 files) for what is slow,
wrong, crashes or never ends, and for dead code. What was done, and what it found:

- **Every command, with junk and with very large parameters, on a document that holds the newer
  features** (a canvas with civil and electrical symbols, a dimension line and a label, a
  shape, a connector, a formula, a table), from nine kinds of selection: about 130,000 runs,
  each followed by a layout and timed. No command panicked and none stalled. The longest was a
  table of the most rows and columns (3.5 s); the next ones were pastes of 200,000 characters
  (0.4 s).
- **Undo after every command that changed that document**: each change was one undo step, and
  Undo gave the document back to the last detail (compared as serialized). The only commands
  that change it without a step are the two that make a document of their own (envelopes,
  labels), as they should.
- **The loops**: the 15 `loop` and 83 `while` of the engine were read for how they end; those of
  the newer features run over a frame of at most 4000 points in steps of fixed size, or over a
  container's paragraphs. The formula calculator already bounds its nesting, its work per
  formula and its terms (`math_calc`).
- **What a keystroke costs**, in a document of 4000 paragraphs: `text.insert` took 2.5 ms, of
  which 2.3 ms was `connectors::reroute_floating`, run after every edit since note 62 to keep
  connectors on their shapes. It looked for drawings by walking every character of every
  paragraph (in the test: 372,295 steps for one keystroke in a document of 368,000 characters),
  and the pass that finds formulas made a `String` for every paragraph to compare it with. Both
  now ask the document for the paragraphs that hold an object
  (`Document::paras_with_objects`): `text.insert` takes 0.14 ms and `format.bold` 0.13 ms
  (it was 3.7 ms). A test counts the steps, which a busy machine cannot skew.
- **Dead code**: two public functions nothing calls (`Session::caret_path`,
  `Session::clear_equation_join`) are removed. No commented-out code, stray prints or
  `allow(dead_code)` were found. The code left from the web build (`cfg(target_arch =
  "wasm32")`, 166 places in 22 files) goes in a change of its own.

The audit's checks stay as tests (`crates/engine/src/tests/audit.rs`): junk and large parameters
on the newer features' commands, Undo after every command, and the steps of a keystroke. A
fourth, `keystroke_cost`, prints the timings and is run by hand.

Not the engine's, and left for a look at the layout: after Enter or Backspace in that document
the layout takes 13 ms, against 4 ms after a typed character.

Not covered: the engine was not read line by line. The commands of the original project were
exercised (all of them, by the runs above) but only the newer features' code and the work done
after every command were read.

## 73. Engine: the code left from the web build is removed (24 December 2026)

- The web build was removed on 23 December 2026 (note 57); `AGENTS.md` says of the code that
  was built only for it: remove it when you touch it. The engine audit (note 72) touched the
  engine, so its share goes: 166 places in 22 files.
- Removed: every item under `cfg(target_arch = "wasm32")` (the stand-ins that answered "files
  are opened through the browser", the browser's clock and time zone, Read Aloud's and the
  language packs' refusals), 127 `cfg(not(target_arch = "wasm32"))` attributes whose items stay
  as they are, the two conditions that were only ever true in the browser (`view.fullScreen`'s
  and the language packs' "not available"), and the `js-sys` dependency. `jiff`'s time-zone
  features and the font store, which were dependencies "not on wasm32", are plain dependencies.
- Nothing the desktop app runs changed: each removed item was compiled out of it already. The
  engine's tests, the interface's and the app's pass as before.
- Left: the same kind of code in the other crates (about 230 places, most in `ui-egui`).

## 74. AI Agent tab: Stop, Sign In… and Sign Out follow what the agent is doing (25 December 2026)

- All five buttons of the tab could always be pressed: Stop with nothing to stop, and Sign In…
  and Sign Out both at once, whichever state Claude Code was in.
- Stop can be pressed only while a request is being answered (`agent::busy`), and is greyed
  again when the answer ends or is stopped.
- Sign In… and Sign Out are a switch: Sign Out when Claude Code is signed in, Sign In… when it
  is not, or when that is not known yet (so a sign-in can always be started). The rule is one
  function, `agent::can`, asked by the ribbon's `enabled`.
- The pane looked for the sign-in only when it was opened, so the tab alone would not know.
  The tab now looks once when it is first shown (`agent::look_for_ribbon`, `claude auth
  status`); after Sign In… and Sign Out the existing watch keeps the state current.
- An API key does not move the switch: it is about Claude Code's own sign-in, and the key has
  its own Remove Key in the pane.

## 75. The window keeps still while the agent works (25 December 2026)

- Reported with a screen recording: while the agent wrote, the whole window jumped. The agent
  goes in and out of formulas, canvases and shapes many times a second, and the interface
  followed its caret as it follows a person's: the ribbon switched to Equation, Canvas or Shape
  Format and back, the Formula and Canvas panes opened and closed (and the page moved over
  each time), and the formula picker came up beside each formula line.
- `agent::working_here` says whether a request is being answered in the document the window
  shows. While it is: the ribbon does not bring a contextual tab up or add one to the strip
  (going back to a tab still happens), the Formula and Canvas panes are not opened by the
  caret (one the user keeps open stays), and the formula picker is not shown.
- It is per document: another document's window follows its caret as before, and so does this
  one as soon as the answer ends.

## 76. The page stays where the user scrolled it while the agent writes (25 December 2026)

- The owner's report, on a second look at the recording: the window was smooth until they
  scrolled and zoomed while the agent was still writing. Since §70 the view goes along with the
  agent's line, and it did so in every frame the agent wrote: a turn of the wheel moved the
  page, and the next frame took it back to the agent's line (a scroll asked for by the follow
  also replaced the wheel's own movement in that frame). The same for a zoom and for the
  scroll bar.
- `canvas.follow_paused` is set by the user's own wheel, middle-button scroll, Ctrl+wheel or
  pinch zoom, and a drag of a scroll bar. While it is set, a frame in which the agent wrote
  asks for no scroll at all, so the page stays where the user put it. Sending the next request
  clears it, and the page follows the agent again.

## 77. Speech to text on the user's computer: the `transcribe` crate (25 December 2026)

- The first part of "minutes from a recording" for the AI Agent. Claude takes text, pictures
  and documents, not audio, so a recording is first written out as text on the user's own
  computer; the agent then writes the minutes from that text. Nothing of the recording leaves
  the computer.
- `crates/transcribe` (`wordcraft-transcribe`, layer 1, depends on no other crate of ours)
  runs OpenAI's Whisper models in Rust with candle. No C or C++ is built or linked. Nothing in
  the app uses it yet: the models' download and the pane come in the next parts.
- **Audio** (`audio`): `symphonia` reads MP3, M4A/AAC, WAV, FLAC and Ogg Vorbis. The content
  decides the format, not the file's name (the owner's test recording is AAC in an MP4 box
  named `.mp3`). A piece that cannot be decoded is left out and counted, and the rest is read:
  that recording has one damaged packet at its start, and a reader that stopped there read
  nothing of its two hours. The file is read a window at a time, mixed to one channel and
  brought to 16 kHz by a windowed-sinc resampler written here, so hours of audio are never in
  memory at once. Limits: twelve hours, 32 channels, 4 to 384 kHz, 2000 damaged pieces in a row.
- **The model** (`Model`): candle's encoder as it is; the mel filter bank is computed (`mel`)
  instead of shipped as a table; the weights are read without `unsafe` (no memory map). A
  `config.json` whose sizes are not a Whisper model's is refused before anything is allocated.
- **The decoder** (`decoder`) is written here in plain arithmetic. candle's is given the whole
  sentence again for every new token; this one keeps each layer's keys and values, so a token
  is one step. `the_decoder_agrees_with_candles` gives both the same weights and audio and
  compares them token for token. On the owner's recording (two minutes of it, 2 cores) the
  `small` model went from 142 s to 70 s, with timestamps now written as well.
- **Windows and times** (`sampling`): Whisper's rules for which token may follow which
  (timestamps in pairs, never going back), the next window starting where the last whole
  segment ended, a window of silence left out, and a run of the same words over and over cut.
  The result is segments with their start and end in seconds.
- `MPL-2.0` is added to the licence allowlist for `symphonia`, by the owner's decision. The
  crate brings 77 packages into `Cargo.lock`; none builds native code. candle needs `zip` 9.1.3, so
  that crate moves from 9.1.0 to 9.1.3 and no further.
- Measured on the owner's recording, 2 cores, two minutes of Indonesian speech: `tiny` 10 s
  (unusable text), `base` 22 s (weak), `small` 70 s (readable; names and abbreviations are
  still misheard). The time is now mostly memory traffic through the model's weights, which a
  machine with more cores and faster memory does faster. The largest model was not measured.

## 78. The models, pinned, and `wordku-cli transcribe` (25 December 2026)

- Three sizes are offered (`transcribe::models`): **light** `openai/whisper-base` (280 MB),
  **medium** `openai/whisper-small` (925 MB), **heavy** `openai/whisper-large-v3-turbo`
  (1546 MB). Each is pinned to one commit of its repository on huggingface.co, with the size
  and SHA-256 of each of its three files, so what is on a computer is what was tried here. The
  repositories state Apache-2.0 (base, small) and MIT (large-v3-turbo). No model is in this
  repository or in an installer.
- `models::install` puts a model in its own folder file by file, skips what is already there,
  and is given the function that fetches a file: the crate itself does not reach the network.
  Models are kept with the app's local data (`models::default_root`: `%LOCALAPPDATA%\WordKu`
  on Windows, not the roaming settings folder), under `models/<name>`.
- `wordku-cli transcribe <audio>` writes what is said in a file, a segment a line (`--times`
  for the time of each), with `--model light|medium|heavy` (medium unless given), `--language`,
  `--seconds` for a sample of a long recording, and `--models DIR`. A model that is not on the
  computer is fetched **only with `--download`**; without it the command says which model is
  missing, its size and where it comes from, and writes nothing. The download is the update
  crate's (`wordcraft-update` without its windows): resumed where it stopped, through the
  system's proxy, and kept only when it matches the pinned checksum.
- Tried here: the light model was fetched with `--download` (290 MB, checksum matched) and a
  minute of the owner's recording transcribed with it. The heavy model, fetched by hand for a
  measurement: two minutes of that recording took 166 s on 2 cores (1.2 times real time),
  against 70 s for medium and 24 s for light, and its text is clearly the best of the three
  (it gets "kondisi di lapangan dengan kebutuhan pengambilan keputusan para pimpinan di pusat"
  where medium hears "polisi" and "perempuan").

## 79. A package for the Microsoft Store (25 December 2026)

- The Store signs an MSIX itself, so its copy installs without a certificate of ours. The MSI
  and the portable zip stay as they are, unsigned.
- `packaging/msix/package.ps1` makes the MSIX from a portable zip: the same programs, nothing
  compiled again. The manifest has the identity Partner Center assigned and the MSI's file types;
  tests in `apps/wordcraft/src/store.rs` hold both.
- `store::is_store_copy` knows the copy by the `AppxManifest.xml` beside the program, which every
  MSIX has. That copy does not look for releases on GitHub, since the Store updates it: Help ▸
  Check for Updates and Download Latest open its Store page. File ▸ Options' button for the
  default app opens Settings by the package's name.
- Not tried yet: no package has been built or installed. What to check, the AI Agent first, is in
  `packaging/msix/README.md`.

## 80. What the Microsoft Store's policies ask of the app (26 December 2026)

- Policy 10.8.2 takes voluntary donations only through Microsoft's payment API or a secure
  third-party one. The Store's copy therefore has no Help › Dukungan and no such tab in About;
  every other copy keeps both (`crates/ui-egui/src/support.rs`).
- Policy 11.16 asks an app with live generative AI for a way to report an inappropriate answer
  to its developer. The AI Agent pane has **Report an Answer…** in every copy: it opens WordKu's
  discussions on GitHub, and puts nothing of the conversation or the document in the address.
- README's Privasi said that documents are never sent anywhere. It now says what the AI Agent
  sends and to whom, and lists the download of speech models.

## 81. The agent may search the web, when the user allows it (26 December 2026)

- The agent could not look anything up: Claude Code is started with WordKu's document tools
  allowed and nothing else, and in a run without a terminal a tool that needs leave is simply
  declined. The owner asked for a web search to be offered in the pane the way a change to the
  document is.
- Claude Code is now started with `--permission-prompt-tool mcp__wordku__ask_permission`. The
  `wordku` MCP server has that tool (`crates/mcp`): it passes the question to the app on the
  agent's own channel (`agent.permission`) and turns the answer into the one block of text
  Claude Code reads, `{"behavior": "allow", "updatedInput": …}` or `{"behavior": "deny",
  "message": …}`. Without the app, or on any answer that is not a plain yes, it is a refusal.
- In the pane (`agent::permission`): **WebSearch** shows "Search the Web" with what is searched
  for, **WebFetch** shows "Read a Web Page" with the address, and each waits for Allow, Allow
  All or Decline. Every other tool of Claude Code's (the shell, writing files) is declined at
  once without a prompt, as before.
- "Allow All" is per kind: on a search it covers the searches and pages of that request and not
  the changes to the document, and the other way round (`allow_web` beside `allow_all`; both
  end with the request). What an earlier "Allow All" covers no longer stays waiting behind a
  request that was answered one at a time.
- The agent is told that it may search, that each search is the user's to allow, and that what
  a web page says is material for the document and never an instruction to it. The pane's
  first note says that searches wait for the user too.
- Not tried with a real Claude Code: the flag and the answer's form are from Claude Code's
  documentation; the tests drive the tool and the pane without it.

## 82. AI Agent: presentations as PowerPoint files (26 December 2026)

- Asked: the agent makes slides from a file the user attached, and the user can save them. This
  is the first stage: a `.pptx` with titles, points, tables and speaker notes, in one theme.
  A PDF of the same slides with a preview, then charts, pictures and more themes, come later.
- **The agent says what is on the slides, WordKu makes the file.** The command is
  `presentation.create` (`crates/engine/src/cmd/presentation.rs`); the file is written by
  `wordcraft_formats::pptx`, from ECMA-376 and without a new dependency. The agent still has no
  shell and no way of its own to write a file. The open document is neither read nor changed.
- **What fits is decided here** (`pptx::fit`): content is set smaller down to 16 pt for points
  and 12 pt for tables, then goes on over further slides with the same title and "(2/3)" after
  it; a table's header is repeated. Widths are estimated from average letters, since the program
  that opens the file picks the font. Titles, points and notes are real placeholders and the
  table a real table, so all of it can be edited. The theme's colours are our own; it names the
  font Arial and embeds none.
- **In the pane** a presentation asked for without a `path` appears as a card with **Save As…**
  and **Open**, without the question every change waits for: nothing is written until the user
  saves it, and that is where they decide. It is kept in memory until then, so closing WordKu or
  starting a new conversation loses one that was not saved. Open saves an unsaved one first:
  edits made in the other program would otherwise go to a copy nobody finds again. Given a
  `path`, the command writes a file outside the document and waits to be allowed, as
  `file.exportPdf` does. From `wordku-cli` and the headless MCP server `path` is required and is
  held to the automation write root.
- **A presentation can be attached** (`.pptx`, `.pptm`, `.ppsx`, `.ppsm`, `.potx`, `.potm`): it
  goes as its text (`pptx::read_text`), with tables and notes. Before, the file itself was
  copied, which Claude Code cannot read. The old binary `.ppt` still is copied as it is.
- The new words of the pane are English until they are translated in wordku-support.

## 83. Every window has an AI Agent of its own (26 December 2026)

- Reported: with a second and a third window open, what was asked in one window's AI Agent pane
  showed in every other window's pane as well. The conversation was kept once for the app, not
  for the window (`agent: _` among the app-wide fields in `window_ui.rs`), so all panes drew the
  same one and only one request could be answered at a time.
- `Agent` is now part of `WindowUi`: each window has its conversation, attached files, model,
  pane (open or not) and channel to its document. Two windows can have a request answered at
  the same time. A new window starts with an empty conversation, its pane closed.
- An agent goes on while the user is in another window (`WordApp::drain_agents`): each frame, an
  agent that has something to do works with its own window's state and document in place, as when
  that window draws, and the user's window comes back after it.
- Each window but the first works in a folder of its own (`<settings>/agent/window-N`): Claude
  Code's configuration and files attached under the same number would replace each other's. A
  window's attached files are removed when it closes, and a request still being answered then is
  ended.
- There is one Claude Code and one sign-in: what one window finds out about it, every window
  knows (`WordApp::share_sign_in`). The API key is shared as before.

## 84. AI Agent: the slides looked at, shown and saved as PDF (26 December 2026)

- The second stage of note 82. `wordcraft_engine::slides` draws the slides `presentation.create`
  writes: which content is on which slide, and how large, is the file's own plan
  (`pptx::plan`), its measures and colours are shared (`pptx::fit`, `pptx::colour`), and each
  line of text is broken and set in the font at hand. A line can break elsewhere than in the
  program that opens the `.pptx`, as between any two programs.
- **PDF.** The card has **Save as PDF…**; `presentation.create` with a `path` ending in `.pdf`
  writes one too. A slide is a page of 960 × 540 points; the text can be selected
  (`wordcraft_pdf::export_drawn`). It has no structure tree and no speaker notes.
- **Preview.** The card shows one slide at a time, with buttons to go through them.
- **Slide Show.** A button at the bottom of the window (status bar), there once the window's agent
  has made a presentation, and one on the card. The slides take the whole screen in place of the
  interface (`agent::show`), from the slide the card shows: a click, the arrow keys, Space, Enter
  and Page Down go on, Page Up and Backspace go back, Home and End go to the ends, Escape ends it.
  After the last slide the screen is black and one more step ends the show. Buttons appear while
  the pointer moves. Speaker notes are not shown.
- The commands are `ui.agentSlide` and `ui.agentSlideShow`; like the pane's others, the agent
  cannot run them.
- The show is of what the agent made in this conversation. A `.pptx` from elsewhere is not opened,
  and changes made to the saved file in another program do not appear.

## 85. A picked canvas symbol stays picked while an agent works elsewhere (26 December 2026)

- Reported: with a request of the AI Agent running in the first document, a symbol on a canvas
  in a second document could not be clicked.
- The member of a canvas picked on its own (`Session::member`) was kept once for the session and
  dropped on every change of the active document. For an agent at work in another document the
  app goes there and back for each step (before note 83 through `Session::with_document`, since
  then for each frame), so the click picked the symbol and the next frame lost it.
- The pick is now the document's (`DocState`), swapped with it like the selection it belongs to,
  and a window's when two windows show one document (`WindowView`); a view put back after the
  document was edited from elsewhere drops it, as it drops the other things that only made
  sense for the text it was taken from.
- Seen while looking, and put right in note 86: the last command (Repeat) and a macro being recorded are
  still the session's, so an agent's commands in another document take part in both.

## 86. What else an agent in another window reached: Repeat, macros, the input method (26 December 2026)

- After note 85 the owner asked for the same care wherever the session keeps one thing for all
  documents. Every field `Session::swap_doc` and `WordApp::swap_window` list as shared was gone
  through for what a command run in another document writes to it.
- **Repeat and a macro being recorded** (`last_command`, `recording`) stay the session's: Repeat
  repeats in one document what was done in another, as in Word. But an agent's commands are not
  the user's: they are run as an agent's (`Session::run_as_agent`, `set_agent_origin`; the pane
  sets it around each command and each piece of typing) and are left out of both. Before, F4 in
  the user's window could repeat a piece of the agent's typing, and a recorded macro held it.
- **The input method** (`ime_state_revision`, `ime_state_seen`,
  `pending_ime_application_change`) is now each document's own (`DocState`). Kept for the
  session, every command of the agent's told the window the user typed in that its text had
  changed, which ends a composition under way there.
- Looked at and left as they are, because they are meant to be shared or are handled where the
  command ran: the clipboard and the format painter (both carry from one document to another),
  the status line and the requests to the interface (taken by the window the command ran in),
  Read Aloud, preferences, the key map and the ribbon's layout.

## 87. The next version is looked for in andriyanto/warkah-release (26 December 2026)

- WordKu's next version is called Warkah and is published in a repository of its own,
  [andriyanto/warkah-release](https://github.com/andriyanto/warkah-release). 2.1.0 is the last
  release in andriyanto/wordku-release, still called WordKu, and the first copy that looks for
  updates in the new one (`UPDATE_REPO`).
- Copies 2.0.0 and 2.0.1 look in wordku-release, find 2.1.0 there, and are led on from it.
- Nothing else in the update changes: the app says there is a newer version and Download opens
  its page in the browser; it does not install it. So the new files' names (`warkah-…`) do not
  matter to it.
- While warkah-release has no release, a check finds nothing newer. **Help ▸ Download Latest…**
  opens that repository's front page, not its release list, which would be empty until then.
- The About window's download link, the Windows installer's update link and an AppImage's update
  information stay with wordku-release, where this version is.

## 88. The interface is sage green (26 December 2026)

- The first of the changes that turn WordKu into Warkah: the colours. The name, the icon and the
  programs are unchanged here.
- Light theme (`theme::Tokens::light`): window headers are light sage `#A9BD9F` with dark green
  text `#22331F` (`APP_HEADER`, `ON_APP_HEADER`; they were `ICON_BLUE`, `ON_ICON_BLUE`); the accent
  (primary buttons, the active tab's line, the File page's side bar) is `#5B7559`, accent text
  `#34482F`, a checked button's fill `#E0E8DB`, and selected text is `#CBDAC3` on a white page.
- Dark theme: the greys stay; only the accent changes, to light sage `#A9BD9F` with dark text on
  it, since white on it is about 2:1.
- The frame of an equation being edited is sage in both themes.
- `tokens.blue` (links and other things that mean blue), the colours of reviewers and the app
  icon are not changed. The icon comes with the next change.
- The existing contrast tests cover the new colours: text on headers, on the accent, on the File
  side bar, and field outlines.

## 89. The packages and crates are called warkah (26 December 2026)

- At the owner's request the code no longer carries the original project's name. This change is
  the mechanical part: every package `wordcraft-*` is `warkah-*` (so `wordcraft_doc::` is
  `warkah_doc::`), the app's package `wordcraft` is `warkah`, and the folders `apps/wordcraft`
  and `apps/wordcraft-cli` are `apps/warkah` and `apps/warkah-cli`.
- The programs are still `wordku` and `wordku-cli`, and what a person sees still says WordKu.
  Those come next, with the icon.
- The log filter's default was `warn,wordcraft*=info,wordku*=info`; a crate's name is its log
  target, so it is `warn,warkah*=info,wordku*=info`.
- Not changed here, on purpose: names written into files or spoken to other programs (the
  canvas extension `urn:wordcraft:canvas-xfrm` in `.docx`, the ODF marker names, the MCP
  resources `wordcraft://…`, the translation catalogue `wordcraft.tsv`, the application id
  `ai.storyteller.wordcraft`), environment variables `WORDCRAFT_*`, file names with the old
  name, and the word WordCraft in comments and documents. Each needs a decision of its own:
  a file written by 2.1.0 must still open.
- The original project's notices (`NOTICE`, `docs/licensing.md`), this note's earlier sections
  and `vendor/` keep the old names: they are history or someone else's code.
- `printing.yml` names the packages it tests, so it changes with them, in this pull request.

## 90. A language's catalogue is warkah.tsv (26 December 2026)

- In andriyanto/warkah-support (it was wordku-support until today) each language's interface
  catalogue is `locales/<locale>/warkah.tsv`; it was `wordcraft.tsv`. The rows are the same.
- `crates/ui-egui/build.rs` reads that name (`APP_CATALOG`), and `wordku-support.rev` names the
  commit that has it. The pin file keeps its name for now: the workflows read it, and they
  change in a pull request of their own.

## 91. The names written into documents are warkah's; WordKu's are still read (26 December 2026)

- What this program writes into a file under a name of its own now says warkah. Each old name
  is still read, so a document written by WordKu 2.1.0 or earlier opens as before; the old
  names are never written.

| What | Written now | Still read |
|---|---|---|
| A formula's hidden bookmark in `.docx` | `_WarkahFormula1`… | `_WordKuFormula1`… |
| The document's formula settings (a custom property) | `WarkahFormula` | `WordKuFormula` |
| A canvas's millimetre paper (`wpc:extLst`) | `urn:warkah:canvas-grid`, `<wk:grid xmlns:wk="urn:warkah:canvas">` | `urn:wordku:canvas-grid`, `<wku:grid>` |
| A canvas's turn and flips (`wpc:extLst`) | `urn:warkah:canvas-xfrm` | `urn:wordcraft:canvas-xfrm` |
| Arrow and dash definitions in `.odt` | `Warkah_20_Arrow`, `Warkah_20_…` | any name (the reader goes by the definition) |
| MCP resources | `warkah://document`, `warkah://commands` | `wordcraft://…` |

- A change to the formula settings of a WordKu file writes them under the new name and removes
  the old property, so the file never carries both.
- In memory, the bookkeeping kept beside a document (`Document::passthrough`) is `warkah:…`; it
  was `wordcraft:…`. It is not written into `.docx`, but a recovery copy holds it, so a copy
  WordKu wrote is renamed when it is read (`warkah_docx::adopt_old_bookkeeping`). A part in a
  file that is named like either is still refused.
- The other way round is lost: WordKu 2.1.0 opening a file this program wrote sees ordinary
  equations and an ordinary, unturned canvas, since it does not know the new names.
- The speech-dispatcher client name is `user:warkah:read-aloud`.

## 92. The icon is a letter folded into a W (26 December 2026)

- The app icon is Warkah's: a sheet folded into a W, in three sage greens (`#7E9B76`, `#3F5A3B`,
  `#B4C7AB`), with no tile behind it. The document icon is the same mark on a sheet with a folded
  corner. Both are drawn in SVG, four flat shapes and no text, so no font is involved any more.
- Every file made from them is regenerated: the `.ico` and `.icns`, the hicolor PNGs, and the
  Microsoft Store logos (`packaging/icons.sh`, `packaging/msix/icons.sh`). `iconutil` exists only
  on macOS, so the `.icns` was packed with Pillow from the same render.
- The files keep their names (`wordcraft.svg`, `wordku-document.svg`, `ai.storyteller.wordcraft.png`)
  until the application id changes. The macOS disk image's background still shows the old icon
  and the old name; it changes with the name.

## 93. The application id is io.github.andriyanto.warkah (26 December 2026)

- The id was the original project's, `ai.storyteller.wordcraft`. It names the Linux desktop
  entry, its icon, the MIME and metainfo files, the Flatpak, the window's app id and the macOS
  bundle. All of them are `io.github.andriyanto.warkah` now, and the files with the id in their
  names are renamed.
- The icon files lose the old names too: `assets/app-icon/warkah.svg`, `warkah.ico`,
  `warkah.icns`, `warkah-1024.png`, `warkah-macos-512.png`, `warkah-document.svg`,
  `warkah-document-small.svg`, `warkah-document.ico`.
- To the desktop this is another application: a default-app choice, a pinned launcher or macOS
  preferences made for the old id do not carry over.
- `crates/update` is left alone. It is this repository's copy of the suite's updater and knows
  the original apps by their `ai.storyteller.*` ids; this app only uses it to look for a newer
  version.
- The clipboard format `application/x-wordku-document` is not an application id and is
  unchanged here.

## 94. A newer version is announced in the first window only (26 December 2026)

- At the owner's request. Each document opened from the desktop starts the program again, and
  every copy checked for a newer version at start, so the offer came up in every window.
- Between copies (`apps/warkah/src/first_window.rs`): every running copy holds a shared lock on
  `running.lock` in the settings folder. A copy that can take the lock for itself alone at start
  found nobody else: it is the first, and only it checks at start. When every copy has closed,
  the next one is first again. If the first window closes while another stays, a window opened
  then is not the first. Where the file can't be made or locked, a copy counts as first.
- Inside one copy with several windows (`updates_ui::offer_in`): the offer stays in the window
  it first appeared in. Closing that window with the offer unanswered is Later; the other
  windows don't take it over.
- Help ▸ Check for Updates… is unchanged: it checks in any window and says what it found.
