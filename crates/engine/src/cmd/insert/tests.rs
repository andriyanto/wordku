use super::*;

/// #3619: a huge finite width can't make a tall picture's height infinite, which a `.json` save
/// writes as `null` and can't read back.
#[test]
fn a_huge_picture_width_keeps_the_size_finite() {
    let img = image::RgbaImage::from_pixel(2, 400, image::Rgba([10, 20, 30, 255]));
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let mut s = Session::new(wordcraft_doc::Document::new());
    let r = s.run("insert.picture", &json!({"data": base64_encode(&png), "width": 3e38})).unwrap();
    let (w, h) = (r["width"].as_f64().unwrap(), r["height"].as_f64().unwrap());
    assert!(w.is_finite() && h.is_finite() && (h / w - 200.0).abs() < 0.01, "{w} x {h}");
    let saved = crate::io::save_bytes("a.json", &s.doc).unwrap();
    assert!(crate::io::open_bytes("a.json", &saved).is_ok());
}

/// A 4 × 4 RGB TIFF that says its strips are JPEG (they aren't): its header still reads.
fn jpeg_strip_tiff() -> Vec<u8> {
    let mut t = Vec::new();
    image::RgbImage::new(4, 4).write_to(&mut std::io::Cursor::new(&mut t), image::ImageFormat::Tiff).unwrap();
    assert_eq!(&t[..4], b"II*\0");
    let ifd = u32::from_le_bytes(t[4..8].try_into().unwrap()) as usize;
    let n = usize::from(u16::from_le_bytes([t[ifd], t[ifd + 1]]));
    let e = (0..n).map(|i| ifd + 2 + 12 * i).find(|&e| t[e..e + 2] == 259u16.to_le_bytes()).unwrap();
    t[e + 8..e + 10].copy_from_slice(&7u16.to_le_bytes());
    t
}

/// #3645: a TIFF with JPEG strips is never decoded, so it is neither inserted nor swapped in;
/// before, its readable header was all insertion looked at.
#[test]
fn tiffs_with_jpeg_strips_are_refused() {
    let tiff = jpeg_strip_tiff();
    assert_eq!(wordcraft_render::image_size(&tiff), Some((4, 4)), "its header reads");
    let mut s = Session::new(wordcraft_doc::Document::new());
    let e = s.run("insert.picture", &json!({"data": base64_encode(&tiff)})).unwrap_err().to_string();
    assert!(e.contains("TIFF"), "{e}");
    assert!(s.doc.media.is_empty());
    let mut plain = Vec::new();
    image::RgbImage::new(4, 4).write_to(&mut std::io::Cursor::new(&mut plain), image::ImageFormat::Tiff).unwrap();
    s.run("insert.picture", &json!({"data": base64_encode(&plain)})).unwrap();
    let e = s.run("picture.change", &json!({"data": base64_encode(&tiff)})).unwrap_err().to_string();
    assert!(e.contains("TIFF"), "{e}");
    assert_eq!(s.doc.media.len(), 1);
}

/// Closing the header or footer (Esc, the ribbon) puts the caret back where it was in the
/// body, not on page 1 (#3331).
#[test]
fn close_header_returns_to_the_body_selection() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("text.insert", &json!({"text": "One"})).unwrap();
    s.run("insert.pageBreak", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "Two words here"})).unwrap();
    s.run("select.text", &json!({"text": "words"})).unwrap();
    let before = s.sel.clone();
    // A header written to stays.
    s.run("insert.editHeader", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "Head"})).unwrap();
    s.run("insert.closeHeader", &json!({})).unwrap();
    assert_eq!(s.sel, before);
    // An empty one made by a double-click on page 2 is taken away again.
    s.run("insert.editFooter", &json!({"page": 1})).unwrap();
    s.run("insert.closeHeader", &json!({})).unwrap();
    assert_eq!(s.sel, before);
    assert_eq!(s.doc.last_section.footers, Default::default());
}

/// #960: editing the header of a page that has none creates the one that page shows (first
/// page, even page or default); typing goes into it, and closing an unwritten one takes it
/// away again so the saved file stays as it was.
#[test]
fn edit_header_on_a_page_creates_its_slot() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("text.insert", &json!({"text": "One"})).unwrap();
    s.run("insert.pageBreak", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "Two"})).unwrap();
    assert_eq!(s.layout().pages.len(), 2);
    // Plain document: the default header, then closing it unwritten leaves no header.
    let r = s.run("insert.editHeader", &json!({"page": 1})).unwrap();
    let id = r["story"].as_u64().unwrap() as u32;
    assert_eq!(s.sel.focus.story, StoryRef::Part(id));
    assert_eq!(s.doc.last_section.headers.default, Some(id));
    s.run("insert.closeHeader", &json!({})).unwrap();
    assert_eq!(s.doc.last_section.headers, Default::default());
    assert!(!s.doc.parts.contains_key(&id));
    let back = wordcraft_docx::read(&wordcraft_docx::write(&s.doc).unwrap()).unwrap();
    assert!(back.parts.values().all(|p| !matches!(p.kind, PartKind::Header | PartKind::Footer)), "no empty header saved");
    // Written footer stays.
    let r = s.run("insert.editFooter", &json!({"page": 0})).unwrap();
    let foot = r["story"].as_u64().unwrap() as u32;
    s.run("text.insert", &json!({"text": "Foot"})).unwrap();
    s.run("insert.closeHeader", &json!({})).unwrap();
    assert_eq!(s.doc.last_section.footers.default, Some(foot));
    assert_eq!(s.layout().pages[1].footer_story, Some(foot));
    // Different first page: page 0's header is the first-page one, page 1's the default.
    s.run("layout.differentFirstPage", &json!({"value": true})).unwrap();
    let first = s.run("insert.editHeader", &json!({"page": 0})).unwrap()["story"].as_u64().unwrap() as u32;
    s.run("text.insert", &json!({"text": "Cover"})).unwrap();
    assert_eq!(s.doc.last_section.headers.first, Some(first));
    assert_eq!(s.doc.last_section.headers.default, None);
    // Odd & even: page 1 (page number 2) gets the even header.
    s.run("layout.differentOddEven", &json!({"value": true})).unwrap();
    let even = s.run("insert.editHeader", &json!({"page": 1})).unwrap()["story"].as_u64().unwrap() as u32;
    s.run("text.insert", &json!({"text": "Even"})).unwrap();
    assert_eq!(s.doc.last_section.headers.even, Some(even));
    // A page that shows a header edits that one; a junk page is an error, not a panic.
    assert_eq!(s.run("insert.editHeader", &json!({"page": 0})).unwrap()["story"].as_u64(), Some(first as u64));
    assert!(s.run("insert.editHeader", &json!({"page": 99})).is_err());
    assert!(s.run("insert.editHeader", &json!({"page": u64::MAX})).is_err());
}

/// #2826: with Different First Page on, Insert › Header and Edit Header with the caret on
/// page 1 give page 1 its own header; page 2 keeps the default one.
#[test]
fn different_first_page_header_is_reachable_from_page_one() {
    let mut s = two_pages();
    s.run("insert.header", &json!({"text": "Head"})).unwrap();
    s.run("insert.closeHeader", &json!({})).unwrap();
    let head = s.doc.last_section.headers.default.unwrap();
    s.run("layout.differentFirstPage", &json!({"value": true})).unwrap();
    assert_eq!(s.layout().pages[0].header_story, None, "page 1 shows the empty first-page header");
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
    let first = s.run("insert.header", &json!({"preset": "title"})).unwrap()["story"].as_u64().unwrap() as u32;
    assert_ne!(first, head);
    assert_eq!(s.doc.last_section.headers.first, Some(first));
    let pages = s.layout().pages.clone();
    assert_eq!((pages[0].header_story, pages[1].header_story), (Some(first), Some(head)));
    // Edit Footer from page 1 (no page given): page 1's own footer, not the default.
    s.run("insert.closeHeader", &json!({})).unwrap();
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
    let foot = s.run("insert.editFooter", &json!({})).unwrap()["story"].as_u64().unwrap() as u32;
    assert_eq!((s.doc.last_section.footers.first, s.doc.last_section.footers.default), (Some(foot), None));
}

fn two_pages() -> Session {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("text.insert", &json!({"text": "One"})).unwrap();
    s.run("insert.pageBreak", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "Two"})).unwrap();
    s
}

fn headers(s: &Session) -> usize {
    s.doc.parts.values().filter(|p| matches!(p.kind, PartKind::Header | PartKind::Footer)).count()
}

/// #960 review: making a header is an edit — a read-only document refuses it (an existing
/// header can still be gone into), and Undo takes a made one away again.
#[test]
fn creating_a_header_is_an_undoable_protected_edit() {
    let mut s = two_pages();
    s.doc.settings.protection = Some("readOnly".into());
    assert!(s.run("insert.editHeader", &json!({"page": 0})).is_err(), "read only: no new header");
    assert!(s.run("insert.editFooter", &json!({})).is_err(), "read only: no new footer");
    assert_eq!(headers(&s), 0);
    s.doc.settings.protection = None;
    let id = s.run("insert.editHeader", &json!({"page": 1})).unwrap()["story"].as_u64().unwrap() as u32;
    assert!(s.doc.parts.contains_key(&id));
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(headers(&s), 0, "undo takes the new header away");
    assert_eq!(s.doc.last_section.headers, Default::default());
    // Going into one that is there is no edit: allowed read-only, and no undo step.
    let id = s.run("insert.editHeader", &json!({"page": 0})).unwrap()["story"].as_u64().unwrap() as u32;
    s.run("text.insert", &json!({"text": "Head"})).unwrap();
    s.run("insert.closeHeader", &json!({})).unwrap();
    let steps = s.undo_labels().len();
    s.doc.settings.protection = Some("readOnly".into());
    assert_eq!(s.run("insert.editHeader", &json!({"page": 1})).unwrap()["story"].as_u64(), Some(id as u64));
    assert_eq!(s.undo_labels().len(), steps);
}

/// #960 review: a new header still empty isn't saved, even while it is open; and one an Undo
/// brings back after closing is taken away on the next close.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn an_empty_new_header_is_never_saved() {
    let dir = std::env::temp_dir().join(format!("wordcraft-hf960-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("x.docx");
    let mut s = two_pages();
    s.run("insert.editHeader", &json!({"page": 0})).unwrap();
    s.run("file.save", &json!({"path": path.to_string_lossy()})).unwrap();
    let back = wordcraft_docx::read(&std::fs::read(&path).unwrap()).unwrap();
    assert!(back.parts.values().all(|p| p.kind != PartKind::Header), "no empty header saved");
    assert_eq!(headers(&s), 1, "still open for typing");
    s.run("insert.closeHeader", &json!({})).unwrap();
    assert_eq!(headers(&s), 0);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(headers(&s), 1, "undo brings it back");
    s.run("insert.closeHeader", &json!({})).unwrap();
    assert_eq!(headers(&s), 0, "and the next close takes it away again");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #960 review: with no header anywhere, one made on a later section's page goes in the first
/// section, linked through to the later ones (Word's "Link to Previous" default); with Odd &
/// Even on and only a default header, an even page edits the one it shows.
#[test]
fn new_header_links_to_previous_and_even_pages_edit_what_they_show() {
    let mut s = two_pages();
    s.run("layout.break", &json!({"kind": "nextPage"})).unwrap();
    s.run("text.insert", &json!({"text": "Three"})).unwrap();
    let pages = s.layout().pages.len();
    assert!(pages >= 3 && s.layout().pages[pages - 1].section == 1, "a second section");
    let id = s.run("insert.editHeader", &json!({"page": pages - 1})).unwrap()["story"].as_u64().unwrap() as u32;
    s.run("text.insert", &json!({"text": "All"})).unwrap();
    s.run("insert.closeHeader", &json!({})).unwrap();
    assert!(s.layout().pages.iter().all(|p| p.header_story == Some(id)), "every page shows it");
    assert_eq!(s.doc.sections()[0].1.headers.default, Some(id));
    s.run("layout.differentOddEven", &json!({"value": true})).unwrap();
    assert_eq!(s.layout().pages[1].header_story, Some(id));
    assert_eq!(s.run("insert.editHeader", &json!({"page": 1})).unwrap()["story"].as_u64(), Some(id as u64));
    assert_eq!(s.doc.sections()[0].1.headers.even, None, "nothing made");
}

#[test]
fn base64_round_trip() {
    let data = b"hello world!?";
    assert_eq!(base64_decode(&base64_encode(data)).unwrap(), data);
    assert!(base64_decode("!!!").is_none());
}

/// Every bookmark mark in the body, in order: (paragraph, start or end, name).
fn bookmark_marks(s: &Session) -> Vec<(usize, bool, String)> {
    let mut out = Vec::new();
    for (i, path) in s.doc.para_paths(StoryRef::Body).iter().enumerate() {
        let p = s.doc.para(StoryRef::Body, path).unwrap();
        for off in p.object_offsets() {
            match p.object_at(off) {
                Some(InlineObject::BookmarkStart { name }) => out.push((i, true, name.clone())),
                Some(InlineObject::BookmarkEnd { name }) => out.push((i, false, name.clone())),
                _ => {}
            }
        }
    }
    out
}

/// Insert › Bookmark › Delete (#1236): a bookmark across two paragraphs loses both its marks,
/// the text and the selection stay where they were, and one undo brings it back. Go To
/// selects the bookmark's text, as in Word.
#[test]
fn deleting_a_bookmark_removes_its_start_and_end() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Alpha beta\ngamma delta"));
    s.sel = Selection { anchor: Pos::body(0, 6), focus: Pos::body(1, 5) };
    s.run("insert.bookmark", &json!({"name": "Across"})).unwrap();
    assert_eq!(bookmark_marks(&s), vec![(0, true, "Across".into()), (1, false, "Across".into())]);
    s.run("edit.goto", &json!({"bookmark": "Across"})).unwrap();
    let picked = s.selected_text();
    assert!(picked.starts_with("beta") && picked.ends_with("gamma"), "{picked:?}");
    s.run("select.text", &json!({"text": "delta"})).unwrap();
    s.run("insert.deleteBookmark", &json!({"name": "Across"})).unwrap();
    assert!(bookmark_marks(&s).is_empty(), "{:?}", bookmark_marks(&s));
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Alpha beta\ngamma delta");
    assert_eq!(s.selected_text(), "delta", "the selection stays on its text");
    assert!(s.run("insert.deleteBookmark", &json!({"name": "Across"})).is_err(), "gone");
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(bookmark_marks(&s).len(), 2, "one undo step");
}

/// Adding a bookmark under a name in use moves it, and the old end goes too — it was only
/// looked for in the start's paragraph, so a bookmark across paragraphs left a stray end.
#[test]
fn adding_a_bookmark_again_moves_all_of_it() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Alpha beta\ngamma delta"));
    s.sel = Selection { anchor: Pos::body(0, 6), focus: Pos::body(1, 5) };
    s.run("insert.bookmark", &json!({"name": "Spot"})).unwrap();
    s.run("select.text", &json!({"text": "delta"})).unwrap();
    s.run("insert.bookmark", &json!({"name": "Spot"})).unwrap();
    assert_eq!(bookmark_marks(&s), vec![(1, true, "Spot".into()), (1, false, "Spot".into())]);
    assert_eq!(crate::cmd::references::bookmark_text(&s.doc, "Spot").as_deref(), Some("delta"));
}

/// #3491: Bookmark names are validated by Unicode character count and character classes.
#[test]
fn bookmark_name_validation_rules() {
    // Valid names:
    assert!(bookmark_name_ok("Mark1"));
    assert!(bookmark_name_ok("A"));
    assert!(bookmark_name_ok("Alpha_Beta_123"));
    // Valid leading underscore (Word hidden bookmarks, e.g. _Toc, _Ref, _Hidden):
    assert!(bookmark_name_ok("_Hidden"));
    assert!(bookmark_name_ok("_foo"));
    // Valid 27-character Unicode Cyrillic name (51 UTF-8 bytes):
    assert!(bookmark_name_ok("быстрый_доступ_к_документам"));
    // Valid 40-character name:
    let exactly_40 = "a".repeat(40);
    assert!(bookmark_name_ok(&exactly_40));
    let exactly_40_unicode = "я".repeat(40);
    assert!(bookmark_name_ok(&exactly_40_unicode));

    // Invalid: empty
    assert!(!bookmark_name_ok(""));
    // Invalid: leading digit
    assert!(!bookmark_name_ok("1mark"));
    // Invalid: symbols / punctuation
    assert!(!bookmark_name_ok("a&b"));
    assert!(!bookmark_name_ok("a!b"));
    assert!(!bookmark_name_ok("a-b"));
    assert!(!bookmark_name_ok("a.b"));
    assert!(!bookmark_name_ok("foo bar"));
    // Invalid: more than 40 characters
    assert!(!bookmark_name_ok(&"a".repeat(41)));
    assert!(!bookmark_name_ok(&"я".repeat(41)));

    // Verification through `insert.bookmark` command
    let mut s = Session::new(wordcraft_doc::Document::from_text("Test content"));
    assert!(s.run("insert.bookmark", &json!({"name": "быстрый_доступ_к_документам"})).is_ok());
    assert!(s.run("insert.bookmark", &json!({"name": "_Hidden"})).is_ok());
    assert!(s.run("insert.bookmark", &json!({"name": "1mark"})).is_err());
    assert!(s.run("insert.bookmark", &json!({"name": "a&b"})).is_err());
    assert!(s.run("insert.bookmark", &json!({"name": "a!b"})).is_err());
}

/// Insert › Symbol with a font: only the symbol takes it, the caret's font carries on after.
#[test]
fn a_mixed_symbol_string_keeps_symbols_and_text_apart() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("a"));
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("insert.symbol", &json!({"char": "\u{F041}A", "font": "My Custom Font"})).unwrap();
    let p = s.doc.para(StoryRef::Body, &Path::top(0)).unwrap();
    assert_eq!(p.props_of_char(1).sym_font.as_deref(), Some("My Custom Font"), "the private-use glyph");
    assert_eq!(p.props_of_char(4).sym_font, None, "the plain letter");
    assert_eq!(p.props_of_char(4).font.as_deref(), Some("My Custom Font"));
}

#[test]
fn an_astral_symbol_stays_text_in_its_font() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("a"));
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("insert.symbol", &json!({"char": "\u{1F600}", "font": "Wingdings"})).unwrap();
    let p = s.doc.para(StoryRef::Body, &Path::top(0)).unwrap();
    assert_eq!(p.props_of_char(1).sym_font, None, "w:sym can't hold it");
    assert_eq!(p.props_of_char(1).font.as_deref(), Some("Wingdings"));
}

#[test]
fn symbol_takes_its_own_font() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("ab"));
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("insert.symbol", &json!({"char": "\u{2665}", "font": "DejaVu Sans"})).unwrap();
    s.run("text.insert", &json!({"text": "c"})).unwrap();
    let p = s.doc.para(StoryRef::Body, &Path::top(0)).unwrap();
    assert_eq!(p.text, "ab\u{2665}c");
    assert_eq!(p.props_of_char(2).font.as_deref(), Some("DejaVu Sans"), "the symbol");
    assert_eq!(p.props_of_char(5).font, None, "typing after it (byte offsets)");
    assert!(s.run("insert.symbol", &json!({"char": ""})).is_err());
}

#[test]
fn date_pictures_keep_quoted_text() {
    // Text in single quotes is shown as it is (Word's date-time picture); two quotes are one.
    assert_eq!(format_date_parts("H' o''clock'", 2026, 10, 21, (8, 0, 0), 0), "8 o'clock");
    assert_eq!(format_date_parts("'Day' d 'at' h", 2026, 10, 21, (17, 0, 0), 0), "Day 21 at 5");
    // An unclosed quote runs to the end.
    assert_eq!(format_date_parts("yyyy 'and so", 2026, 10, 21, (0, 0, 0), 0), "2026 and so");
    // Two quotes outside quoted text are one too (an apostrophe), not an empty quoted text.
    assert_eq!(format_date_parts("yyyy '' MM", 2026, 10, 21, (0, 0, 0), 0), "2026 ' 10");
    assert_eq!(format_date_parts("d''MM", 2026, 10, 21, (0, 0, 0), 0), "21'10");
}

#[test]
fn date_pictures() {
    // Word accepts either case for the day and year instructions.
    assert_eq!(format_date_parts("MM/DD/YYYY", 2026, 10, 21, (17, 27, 3), 0), "10/21/2026");
    assert_eq!(format_date_parts("D MMMM YYYY", 2026, 10, 21, (17, 27, 3), 0), "21 October 2026");
    // Both 12-hour instructions pad a single-digit hour; only the 12-hour one wraps at noon.
    assert_eq!(format_date_parts("hh:mm", 2026, 10, 21, (17, 27, 3), 0), "05:27");
    assert_eq!(format_date_parts("h:mm", 2026, 10, 21, (17, 27, 3), 0), "5:27");
    assert_eq!(format_date_parts("HH:mm", 2026, 10, 21, (5, 7, 3), 0), "05:07");
    let d = format_date("yyyy-MM-dd");
    assert_eq!(d.len(), 10);
    assert!(format_date("MMMM d, yyyy").contains(", "));
    let t = format_date("h:mm:ss am/pm");
    assert!(t.ends_with(" AM") || t.ends_with(" PM"), "{t}");
    assert_eq!(t.matches(':').count(), 2, "{t}");
    use super::super::references::date_picture;
    assert_eq!(date_picture(r#"DATE \@ "MMMM d, yyyy" \* MERGEFORMAT"#).as_deref(), Some("MMMM d, yyyy"));
    assert_eq!(date_picture(r#"TIME \@ HH:mm"#).as_deref(), Some("HH:mm"));
    assert_eq!(date_picture("DATE"), None);
}

/// #1707: Insert ▸ Date & Time and DATE/TIME fields use the local civil date, time and
/// weekday, not UTC's.
#[test]
fn format_date_uses_the_local_offset() {
    // Noon on Saturday 31 October in New Zealand (UTC+13) is 2026-10-30T23:00:00Z.
    assert_eq!(format_date_at("dddd, MMMM d, yyyy h:mm am/pm", 1_793_401_200, 13 * 3600), "Saturday, October 31, 2026 12:00 PM");
    assert_eq!(format_date_at("M/d/yyyy H:mm", 1_793_498_400, -5 * 3600), "10/31/2026 21:00");
    assert_eq!(format_date_at("M/d/yyyy H:mm", 1_793_401_200, 0), "10/30/2026 23:00");
}

#[test]
fn local_civil_date_follows_the_utc_offset() {
    let pic = "dddd d MMMM yyyy HH:mm";
    let show = |unix: u64, off: i64| {
        let (y, m, d, hms, days) = crate::cmd::local_civil(unix, off);
        format_date_parts(pic, y, m as usize, d, hms, days)
    };
    // 2026-10-30T23:00:00Z in New Zealand (UTC+13) is Saturday 31 October, noon.
    assert_eq!(show(1_793_401_200, 13 * 3600), "Saturday 31 October 2026 12:00");
    // 2026-11-01T02:00:00Z at UTC-5 is still Saturday 31 October, 21:00.
    assert_eq!(show(1_793_498_400, -5 * 3600), "Saturday 31 October 2026 21:00");
    // Offset 0 is UTC.
    assert_eq!(show(1_793_401_200, 0), "Friday 30 October 2026 23:00");
    // Near the epoch with a negative offset: the day before 1970, no overflow.
    assert_eq!(show(0, -3600), "Wednesday 31 December 1969 23:00");
    // Hostile values never panic.
    let _ = crate::cmd::local_civil(u64::MAX, i64::MAX);
    let _ = crate::cmd::local_civil(u64::MAX, i64::MIN);
    let _ = crate::cmd::local_civil(0, i64::MIN);
    // The machine's zone is a real offset (within ±26 h) and asking never panics.
    for unix in [0, 1_793_401_200, u64::MAX] {
        assert!(crate::cmd::local_offset_secs(unix).abs() <= 26 * 3600);
    }
}

/// Two sections, a page each, the first with a footer "Hal. " and a page number.
fn two_sections_with_a_footer() -> (Session, u32) {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("text.insert", &json!({"text": "Satu"})).unwrap();
    s.run("layout.break", &json!({"kind": "nextPage"})).unwrap();
    s.run("text.insert", &json!({"text": "Dua"})).unwrap();
    let id = s.run("insert.editFooter", &json!({"page": 0})).unwrap()["story"].as_u64().unwrap() as u32;
    s.run("text.insert", &json!({"text": "Hal. "})).unwrap();
    s.run("insert.field", &json!({"instr": "PAGE"})).unwrap();
    s.run("insert.closeHeader", &json!({})).unwrap();
    (s, id)
}

fn footer_text(s: &mut Session, page: usize) -> String {
    let l = s.layout();
    let id = l.pages[page].footer_story.unwrap();
    s.doc.parts[&id].blocks.iter().filter_map(|b| if let Block::Para(p) = &**b { Some(p.text.clone()) } else { None }).collect()
}

/// A later section's footer starts linked to the one before it; Link to Previous off gives it
/// its own, a copy, which changes without changing the first section's; on again shows the
/// first's (Word's Header & Footer › Link to Previous).
#[test]
fn link_to_previous_off_gives_a_section_its_own_footer() {
    let (mut s, first) = two_sections_with_a_footer();
    assert_eq!(s.layout().pages[1].footer_story, Some(first), "linked at first");
    let editing = s.run("insert.editFooter", &json!({"page": 1})).unwrap()["story"].as_u64().unwrap() as u32;
    assert_eq!(editing, first);
    assert_eq!(
        {
            s.layout();
            hf_linked(&s, true)
        },
        Some(true)
    );
    assert_eq!(s.run("layout.linkToPrevious", &json!({})).unwrap()["linked"], false);
    assert_eq!(
        {
            s.layout();
            hf_linked(&s, true)
        },
        Some(false)
    );
    let own = s.layout().pages[1].footer_story.unwrap();
    assert_ne!(own, first, "its own footer");
    assert_eq!(s.sel.focus.story, StoryRef::Part(own), "the caret goes on in the footer the page shows");
    // The copy keeps the text and the page number; changing it leaves page 1's alone.
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Part(own)));
    s.run("text.insert", &json!({"text": "Lampiran "})).unwrap();
    assert!(footer_text(&mut s, 1).starts_with("Lampiran Hal. "));
    assert!(footer_text(&mut s, 0).starts_with("Hal. "));
    // On again: page 2 shows page 1's footer.
    assert_eq!(s.run("layout.linkToPrevious", &json!({"value": true})).unwrap()["linked"], true);
    assert_eq!(s.layout().pages[1].footer_story, Some(first));
    assert_eq!(s.sel.focus.story, StoryRef::Part(first));
    // Undo takes it back step by step.
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.layout().pages[1].footer_story, Some(own));
}

/// The first section has nothing to link to; the header of the caret's page is the default.
#[test]
fn link_to_previous_needs_a_section_before() {
    let (mut s, _) = two_sections_with_a_footer();
    s.run("insert.editFooter", &json!({"page": 0})).unwrap();
    assert_eq!(
        {
            s.layout();
            hf_linked(&s, true)
        },
        None
    );
    assert!(s.run("layout.linkToPrevious", &json!({})).is_err());
    // From the body, on page 2, the header (none yet anywhere) unlinks into an empty one of its own.
    s.run("insert.closeHeader", &json!({})).unwrap();
    s.sel = Selection::caret(wordcraft_doc::Pos::body(1, 0));
    assert_eq!(
        {
            s.layout();
            hf_linked(&s, false)
        },
        Some(true)
    );
    s.run("layout.linkToPrevious", &json!({"footer": false, "value": false})).unwrap();
    assert!(s.doc.sections()[1].1.headers.default.is_some());
    assert_eq!(s.doc.sections()[0].1.headers.default, None);
}

/// Different First Page, while editing the footer a later section shows from the one before
/// it, is that later section's.
#[test]
fn header_options_apply_to_the_section_of_the_page_being_edited() {
    let (mut s, _) = two_sections_with_a_footer();
    s.run("insert.editFooter", &json!({"page": 1})).unwrap();
    s.run("layout.differentFirstPage", &json!({"value": true})).unwrap();
    let sections = s.doc.sections();
    assert!(!sections[0].1.title_page && sections[1].1.title_page, "{:?}", sections.iter().map(|x| x.1.title_page).collect::<Vec<_>>());
}

/// A document of `n` paragraphs, with a header on every page.
fn document_with_header(n: usize) -> Session {
    let text = (1..=n).map(|i| format!("Paragraph {i} of the report.")).collect::<Vec<_>>().join("\n");
    let mut s = Session::new(wordcraft_doc::Document::from_text(&text));
    s.run("insert.header", &json!({"text": "Report header"})).unwrap();
    s.run("insert.closeHeader", &json!({})).unwrap();
    s
}

/// A cover template for the tests, as a file: four short paragraphs (title, subtitle, author,
/// date), and the params that insert it.
fn cover() -> serde_json::Value {
    json!({"file": cover_file("Cover", "Document Title\nDocument subtitle\nAuthor\nDate")})
}

/// A .docx of `text` in a folder of this test run's own; its path.
fn cover_file(name: &str, text: &str) -> String {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("wordku-cover-test-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.docx"));
    crate::io::save_path(&path, &wordcraft_doc::Document::from_text(text)).unwrap();
    path.to_string_lossy().into_owned()
}

/// Insert › Cover Page puts a template on one page of the document's paper, shows no header,
/// footer or page number, and the text after it starts on the next page, numbered 1, with its
/// header.
#[test]
fn the_cover_page_fits_one_page_without_header_or_page_number() {
    for (name, setup) in [
        ("Letter", json!({})),
        ("A4", json!({"name": "A4"})),
        ("A5", json!({"name": "A5"})),
        ("A6", json!({"width": 298, "height": 420})),
        ("wide", json!({"width": 842, "height": 420})),
    ] {
        let mut s = document_with_header(3);
        if setup.as_object().is_some_and(|o| !o.is_empty()) {
            s.run("layout.size", &setup).unwrap();
        }
        s.run("insert.coverPage", &cover()).unwrap();
        let end = cover_end(&s.doc).unwrap_or_else(|| panic!("{name}: the cover is marked"));
        let layout = s.layout();
        let last = wordcraft_doc::Path::top(end);
        let len = s.doc.para(StoryRef::Body, &last).unwrap().len();
        assert_eq!(layout.page_of(&Pos::new(StoryRef::Body, last, len)), Some(0), "{name}: the cover fits on page 1");
        let text = Pos::new(StoryRef::Body, wordcraft_doc::Path::top(end + 1), 0);
        assert_eq!(layout.page_of(&text), Some(1), "{name}: the text starts on the next page");
        let (cover, next) = (&layout.pages[0], &layout.pages[1]);
        assert!(cover.header_story.is_none() && cover.footer_story.is_none() && cover.header.is_empty(), "{name}: no header on the cover");
        assert!(next.header_story.is_some(), "{name}: the text keeps its header");
        assert_eq!(next.number, 1, "{name}: the text is numbered from 1");
    }
}

/// The cover takes no header or footer: going into one there is refused, one inserted with the
/// caret on the cover goes on the text's pages, and a header made by double-clicking a later
/// page stays off the cover. A document with a cover can't take another, also after a save.
#[test]
fn the_cover_page_takes_no_header_and_is_replaced() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Body text"));
    s.run("insert.coverPage", &cover()).unwrap();
    assert!(s.run("insert.editHeader", &json!({"page": 0})).is_err());
    assert!(s.run("insert.createFooter", &json!({"page": 0})).is_err());
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
    assert!(s.run("insert.editHeader", &json!({})).is_err(), "the caret's page is the cover");
    s.run("insert.pageNumber", &json!({"position": "bottom"})).unwrap();
    s.run("insert.createHeader", &json!({"page": 1})).unwrap();
    s.run("insert.header", &json!({"text": "H"})).unwrap();
    let layout = s.layout();
    assert!(layout.pages[0].header_story.is_none() && layout.pages[0].footer_story.is_none());
    assert!(layout.pages[1].header_story.is_some() && layout.pages[1].footer_story.is_some());
    // A second cover is refused, and the document is as it was.
    let before = s.doc.plain_text(StoryRef::Body);
    let err = s.run("insert.coverPage", &cover()).unwrap_err().to_string();
    assert!(err.contains("already has a cover page"), "{err}");
    assert_eq!((s.doc.plain_text(StoryRef::Body), s.doc.sections().len()), (before, 2));
    // Undone, the button is on again.
    let mut t = Session::new(wordcraft_doc::Document::from_text("Body text"));
    t.run("insert.coverPage", &cover()).unwrap();
    t.run("edit.undo", &json!({})).unwrap();
    assert!(cover_end(&t.doc).is_none() && t.run("insert.coverPage", &cover()).is_ok());
    // Saved and opened again, it is still the cover.
    let saved = crate::io::save_bytes("a.docx", &s.doc).unwrap();
    let back = crate::io::open_bytes("a.docx", &saved).unwrap();
    assert_eq!(cover_end(&back), Some(3));
    let mut again = Session::new(back);
    assert!(again.run("insert.editHeader", &json!({"page": 0})).is_err());
    assert!(again.run("insert.coverPage", &cover()).is_err());
    assert_eq!(again.layout().pages[1].number, 1);
}

/// Insert › Blank Page: an empty page before the text with no header, footer or page number, at
/// the top without a cover and after it with one, each new one after those already there; as
/// many as wanted. The text after them is still numbered from 1 with its header.
#[test]
fn blank_pages_go_at_the_top_after_the_cover_without_header_or_number() {
    let mut s = document_with_header(2);
    s.run("insert.blankPage", &json!({})).unwrap();
    s.run("insert.blankPage", &json!({})).unwrap();
    assert_eq!(front_pages(&s.doc), [(0, false), (1, false)]);
    let layout = s.layout();
    assert_eq!(layout.page_of(&Pos::new(StoryRef::Body, wordcraft_doc::Path::top(2), 0)), Some(2), "the text after two blank pages");
    for pg in &layout.pages[..2] {
        assert!(pg.header_story.is_none() && pg.footer_story.is_none(), "no header on a blank page");
    }
    assert!(layout.pages[2].header_story.is_some());
    assert_eq!(layout.pages[2].number, 1);
    // A cover goes first, before the blank pages; the next blank page goes after the last one.
    s.run("insert.coverPage", &cover()).unwrap();
    s.run("insert.blankPage", &json!({})).unwrap();
    let fronts = front_pages(&s.doc);
    assert_eq!(fronts.len(), 4);
    assert!(fronts[0].1 && fronts[1..].iter().all(|(_, cover)| !cover), "{fronts:?}");
    assert_eq!(cover_end(&s.doc), Some(fronts[0].0));
    let first_text = s.doc.para(StoryRef::Body, &wordcraft_doc::Path::top(fronts[3].0 + 1)).map(|p| p.text.clone());
    assert_eq!(first_text.as_deref(), Some("Paragraph 1 of the report."));
    let layout = s.layout();
    assert_eq!(layout.pages.len(), 5, "cover, three blank pages and the text");
    assert!(layout.pages[..4].iter().all(|pg| pg.header_story.is_none() && pg.footer_story.is_none()));
    assert_eq!((layout.pages[4].number, layout.pages[4].header_story.is_some()), (1, true));
    // No header or footer on them: refused there, and one asked for with the caret in one goes on
    // the text's pages.
    assert!(s.run("insert.editHeader", &json!({"page": 2})).is_err());
    s.sel = Selection::caret(Pos::new(StoryRef::Body, wordcraft_doc::Path::top(fronts[2].0), 0));
    s.run("insert.pageNumber", &json!({"position": "bottom"})).unwrap();
    let layout = s.layout();
    assert!(layout.pages[2].footer_story.is_none() && layout.pages[4].footer_story.is_some());
    // Saved and opened again, they are still blank pages, and one more goes after them.
    let saved = crate::io::save_bytes("a.docx", &s.doc).unwrap();
    let mut again = Session::new(crate::io::open_bytes("a.docx", &saved).unwrap());
    assert_eq!(front_pages(&again.doc).len(), 4);
    again.run("insert.blankPage", &json!({})).unwrap();
    assert_eq!(front_pages(&again.doc).len(), 5);
    // Undone, it is gone.
    again.run("edit.undo", &json!({})).unwrap();
    assert_eq!(front_pages(&again.doc).len(), 4);
}

/// How many pages of the layout belong to section `i`.
fn pages_of_section(s: &mut Session, i: usize) -> usize {
    s.layout().pages.iter().filter(|p| p.section == i).count()
}

/// Enter and typing on a cover or blank page move the text down; what passes the bottom of the
/// page goes on to the next page (the next blank page or the text), and the cover or blank page
/// stays one page: it used to become two cover pages.
#[test]
fn text_past_a_front_page_goes_on_to_the_next_page() {
    let mut s = document_with_header(2);
    s.run("insert.coverPage", &cover()).unwrap();
    s.run("insert.blankPage", &json!({})).unwrap();
    // On the blank page: many lines, then a long paragraph.
    for i in 0..60 {
        s.run("text.insert", &json!({"text": format!("Line {i}")})).unwrap();
        s.run("text.newParagraph", &json!({})).unwrap();
    }
    s.run("text.insert", &json!({"text": "word ".repeat(400)})).unwrap();
    let fronts = front_pages(&s.doc);
    assert_eq!(fronts.len(), 2, "still a cover and a blank page: {fronts:?}");
    assert_eq!((pages_of_section(&mut s, 0), pages_of_section(&mut s, 1)), (1, 1), "each stays one page");
    // The caret went on with the text it was typing, on a page after the blank page.
    let caret = s.sel.focus.clone();
    assert!(caret.path.0[0] as usize > fronts[1].0, "the caret follows its text");
    let layout = s.layout();
    assert!(layout.page_of(&caret).unwrap() >= 2);
    // The text's first page is still numbered 1, with its header.
    let first_text = layout.pages.iter().find(|p| p.section == 2).unwrap();
    assert_eq!(first_text.number, 1);
    assert!(first_text.header_story.is_some());
    // On the cover: Enter after the date.
    let date = fronts[0].0;
    let len = s.doc.para(StoryRef::Body, &wordcraft_doc::Path::top(date)).unwrap().len() - wordcraft_doc::para::OBJ.len_utf8();
    s.sel = Selection::caret(Pos::new(StoryRef::Body, wordcraft_doc::Path::top(date), len));
    for _ in 0..80 {
        s.run("text.newParagraph", &json!({})).unwrap();
    }
    assert_eq!(front_pages(&s.doc).len(), 2);
    assert_eq!(pages_of_section(&mut s, 0), 1, "the cover stays one page");
    // One undo takes the last Enter back.
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(front_pages(&s.doc).len(), 2);
}

/// A blank page has no margins and the cover has its template's (this one's are the default
/// inch), and neither takes a canvas, formula or caption.
#[test]
fn front_pages_have_no_margins_and_take_no_canvas_formula_or_caption() {
    let mut s = document_with_header(2);
    s.run("insert.coverPage", &cover()).unwrap();
    s.run("insert.blankPage", &json!({})).unwrap();
    let sections = s.doc.sections();
    let margins = |sp: &wordcraft_doc::section::SectionProps| (sp.margin_top, sp.margin_bottom, sp.margin_left, sp.margin_right);
    assert_eq!(margins(sections[0].1), (72.0, 72.0, 72.0, 72.0), "the cover template's margins");
    assert_eq!(margins(sections[1].1), (0.0, 0.0, 0.0, 0.0), "a blank page has none");
    assert_eq!((sections[0].1.header, sections[0].1.footer), (0.0, 0.0));
    assert!(sections[2].1.margin_left > 0.0, "the text keeps its margins");
    for at in [0, front_end(&s.doc).unwrap()] {
        s.sel = Selection::caret(Pos::new(StoryRef::Body, wordcraft_doc::Path::top(at), 0));
        for id in ["insert.canvas", "insert.canvasBlock", "insert.formula", "references.caption"] {
            let err = s.run(id, &json!({})).unwrap_err().to_string();
            assert!(err.contains("not on the cover or a blank page"), "{id}: {err}");
        }
    }
    // In the text they go in as before.
    let text = front_end(&s.doc).unwrap() + 1;
    s.sel = Selection::caret(Pos::new(StoryRef::Body, wordcraft_doc::Path::top(text), 0));
    for id in ["insert.canvasBlock", "insert.formula"] {
        assert!(s.why_disabled(id).is_none(), "{id}");
    }
}

/// A shape drawn on a blank page is anchored at the start of its paragraph, before the page's
/// mark: the page is still a blank page, and takes no canvas or formula (it lost the mark's
/// place, so both went in).
#[test]
fn a_shape_drawn_on_a_blank_page_keeps_it_a_blank_page() {
    let mut s = document_with_header(2);
    s.run("insert.coverPage", &cover()).unwrap();
    s.run("insert.blankPage", &json!({})).unwrap();
    s.run("insert.shape", &json!({"kind": "rectangle", "x": 300, "y": 100, "page": 1, "width": 150, "height": 200})).unwrap();
    let blank = front_pages(&s.doc).get(1).map(|(end, _)| *end).expect("still a blank page");
    let para = s.doc.para(StoryRef::Body, &wordcraft_doc::Path::top(blank)).unwrap();
    assert!(matches!(para.object_at(0), Some(wordcraft_doc::para::InlineObject::Shape { .. })), "the shape is first in the paragraph");
    s.sel = Selection::caret(Pos::new(StoryRef::Body, wordcraft_doc::Path::top(blank), para.len() - wordcraft_doc::para::OBJ.len_utf8()));
    s.run("text.insert", &json!({"text": "notes"})).unwrap();
    for id in ["insert.canvasBlock", "insert.canvas", "insert.formula", "references.caption"] {
        assert!(s.run(id, &json!({})).is_err(), "{id}");
    }
    // A blank page drawn on before it with the shape there too: still one blank page each.
    s.run("insert.shape", &json!({"kind": "rectangle", "x": 100, "y": 100, "page": 0, "width": 50, "height": 50})).unwrap();
    assert_eq!(front_pages(&s.doc).len(), 2);
    // A drawn shape on the first page of a document without a cover keeps its blank page too.
    let mut t = document_with_header(2);
    t.run("insert.blankPage", &json!({})).unwrap();
    t.run("insert.shape", &json!({"kind": "rectangle", "x": 100, "y": 100, "page": 0, "width": 50, "height": 50})).unwrap();
    assert_eq!(front_pages(&t.doc).len(), 1);
    assert_eq!(t.layout().pages[1].number, 1);
}

/// A cover comes from a template file: it keeps the template's text, shapes and margins on the
/// document's paper, a template of more than one page is refused (and not listed), and the
/// command needs its file.
#[test]
fn a_cover_comes_from_a_one_page_template_file() {
    let mut s = document_with_header(2);
    s.run("layout.size", &json!({"name": "A5"})).unwrap();
    let paper = s.doc.sections().last().map(|(_, sp)| (sp.page_w, sp.page_h)).unwrap();
    // A template with a drawn shape and margins of its own, on Letter paper.
    let mut t = Session::new(wordcraft_doc::Document::from_text("Annual Report\nby the team"));
    t.run("layout.margins", &json!({"top": 30, "bottom": 30, "left": 40, "right": 40})).unwrap();
    t.run("insert.shape", &json!({"kind": "rectangle", "x": 100, "y": 100, "page": 0, "width": 80, "height": 60})).unwrap();
    let dir = std::path::PathBuf::from(cover_file("Zeta", "x")).parent().unwrap().to_path_buf();
    let good = dir.join("Annual.docx");
    crate::io::save_path(&good, &t.doc).unwrap();
    s.run("insert.coverPage", &json!({"file": good.to_string_lossy()})).unwrap();
    let end = cover_end(&s.doc).expect("the cover is marked");
    let text = s.doc.plain_text(StoryRef::Body);
    assert!(text.contains("Annual Report") && text.contains("by the team"), "{text}");
    let sections = s.doc.sections();
    let cover = sections.first().map(|(_, sp)| (*sp).clone()).unwrap();
    assert_eq!((cover.page_w, cover.page_h), paper, "the document's paper");
    assert_eq!((cover.margin_top, cover.margin_left), (30.0, 40.0), "the template's margins");
    let shapes = (0..=end)
        .filter_map(|b| s.doc.para(StoryRef::Body, &wordcraft_doc::Path::top(b)))
        .flat_map(|p| p.objects_with_offsets().map(|(_, o)| o.clone()).collect::<Vec<_>>())
        .filter(|o| matches!(o, wordcraft_doc::para::InlineObject::Shape { .. }))
        .count();
    assert_eq!(shapes, 1, "the template's shape came along");
    let layout = s.layout();
    assert!(layout.pages[0].header_story.is_none());
    assert_eq!(layout.pages[1].number, 1);
    // No file, a file that isn't a document, and a template of two pages are refused.
    let mut u = document_with_header(1);
    assert!(u.run("insert.coverPage", &json!({})).is_err());
    assert!(u.run("insert.coverPage", &json!({"file": dir.join("missing.docx").to_string_lossy()})).is_err());
    let long = (0..120).map(|i| format!("Line {i}")).collect::<Vec<_>>().join("\n");
    let two = cover_file("Two", &long);
    let err = u.run("insert.coverPage", &json!({"file": two})).unwrap_err().to_string();
    assert!(err.contains("one page"), "{err}");
    assert!(cover_end(&u.doc).is_none());
    // The folder lists its one-page templates by name and says what it left out.
    std::fs::write(dir.join("notes.txt"), "not a template").unwrap();
    std::fs::write(dir.join("Broken.docx"), "not a zip").unwrap();
    crate::io::save_path(&dir.join("Long.docx"), &wordcraft_doc::Document::from_text(&long)).unwrap();
    let found = crate::cmd::insert::list_covers(&[dir.to_string_lossy().into_owned(), dir.join("none").to_string_lossy().into_owned()]).unwrap();
    assert_eq!(found.covers.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), ["Annual", "Zeta"]);
    assert_eq!(found.skipped, ["Broken.docx", "Long.docx"]);
    let listed = u.run("insert.listCoverPages", &json!({"dirs": [dir.to_string_lossy()]})).unwrap();
    assert_eq!(listed["covers"].as_array().map(Vec::len), Some(2));
    assert!(u.run("insert.listCoverPages", &json!({"dirs": ["relative/folder"]})).is_err());
}

/// The cover stays the cover whatever is done on its page: a shape drawn on it, one moved onto it
/// from the text, one pasted at its start or end, Enter and pasted paragraphs before its mark,
/// Backspace and Delete at its marks. Backspace at the start of the text after it and Delete at
/// its end do nothing: they joined the two paragraphs, and the cover (or a blank page) became
/// ordinary text, with the text's header and page number.
#[test]
fn the_cover_stays_a_cover_through_edits_on_its_page() {
    let fresh = || {
        let mut t = Session::new(wordcraft_doc::Document::from_text("Annual Report"));
        t.run("layout.margins", &json!({"top": 0, "bottom": 0, "left": 0, "right": 0})).unwrap();
        t.run("insert.shape", &json!({"kind": "rectangle", "x": 100, "y": 100, "page": 0, "width": 80, "height": 60})).unwrap();
        let file = std::path::PathBuf::from(cover_file("Other", "x")).with_file_name("One.docx");
        crate::io::save_path(&file, &t.doc).unwrap();
        let mut s = document_with_header(3);
        s.run("insert.coverPage", &json!({"file": file.to_string_lossy()})).unwrap();
        s
    };
    let top = wordcraft_doc::Path::top;
    let at = |s: &mut Session, block: usize, off: usize| s.sel = Selection::caret(Pos::new(StoryRef::Body, top(block), off));
    let len_of = |s: &Session, block: usize| s.doc.para(StoryRef::Body, &top(block)).unwrap().len();
    let still = |name: &str, s: &mut Session| {
        assert!(cover_end(&s.doc).is_some(), "{name}: still a cover");
        assert_eq!((s.doc.sections().len(), pages_of_section(s, 0)), (2, 1), "{name}: a section of its own, one page");
        let layout = s.layout();
        assert!(layout.pages[0].header_story.is_none() && layout.pages[1].header_story.is_some(), "{name}: no header on it");
        assert_eq!(layout.pages[1].number, 1, "{name}");
        at(s, 0, 0);
        assert!(s.run("insert.canvasBlock", &json!({})).is_err(), "{name}: no canvas on it");
    };
    type Edit = fn(&mut Session, usize);
    let edits: [(&str, Edit); 11] = [
        ("Backspace at the text's start", |s, end| {
            s.sel = Selection::caret(Pos::new(StoryRef::Body, wordcraft_doc::Path::top(end + 1), 0));
            s.run("text.backspace", &json!({})).unwrap();
        }),
        ("Ctrl+Backspace at the text's start", |s, end| {
            s.sel = Selection::caret(Pos::new(StoryRef::Body, wordcraft_doc::Path::top(end + 1), 0));
            s.run("text.deleteWordBack", &json!({})).unwrap();
        }),
        ("Delete at the cover's end", |s, end| {
            let len = s.doc.para(StoryRef::Body, &wordcraft_doc::Path::top(end)).unwrap().len();
            s.sel = Selection::caret(Pos::new(StoryRef::Body, wordcraft_doc::Path::top(end), len));
            s.run("text.delete", &json!({})).unwrap();
        }),
        ("Delete before the closing mark", |s, end| {
            s.sel = Selection::caret(Pos::new(StoryRef::Body, wordcraft_doc::Path::top(end), 0));
            s.run("text.delete", &json!({})).unwrap();
        }),
        ("Backspace after the closing mark", |s, end| {
            let len = s.doc.para(StoryRef::Body, &wordcraft_doc::Path::top(end)).unwrap().len();
            s.sel = Selection::caret(Pos::new(StoryRef::Body, wordcraft_doc::Path::top(end), len));
            s.run("text.backspace", &json!({})).unwrap();
        }),
        ("Enter and typing before the opening mark", |s, _| {
            s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
            s.run("text.newParagraph", &json!({})).unwrap();
            s.run("text.insert", &json!({"text": "typed"})).unwrap();
        }),
        ("paragraphs pasted before the opening mark", |s, _| {
            s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
            s.run("edit.paste", &json!({"text": "one\ntwo\nthree"})).unwrap();
        }),
        ("a shape drawn on it", |s, _| {
            s.run("insert.shape", &json!({"kind": "ellipse", "x": 300, "y": 300, "page": 0, "width": 50, "height": 50})).unwrap();
        }),
        ("a shape moved onto it from the text", |s, _| {
            s.run("insert.shape", &json!({"kind": "ellipse", "x": 300, "y": 300, "page": 1, "width": 50, "height": 50})).unwrap();
            s.run("arrange.bounds", &json!({"page": 0, "x": 200, "y": 400})).unwrap();
        }),
        ("a shape pasted at its start", |s, _| {
            s.run("insert.shape", &json!({"kind": "ellipse", "x": 300, "y": 300, "page": 1, "width": 50, "height": 50})).unwrap();
            s.run("edit.copy", &json!({})).unwrap();
            s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
            s.run("edit.paste", &json!({})).unwrap();
        }),
        ("a shape pasted at its end", |s, end| {
            s.run("insert.shape", &json!({"kind": "ellipse", "x": 300, "y": 300, "page": 1, "width": 50, "height": 50})).unwrap();
            s.run("edit.copy", &json!({})).unwrap();
            s.sel = Selection::caret(Pos::new(StoryRef::Body, wordcraft_doc::Path::top(end), 0));
            s.run("edit.paste", &json!({})).unwrap();
        }),
    ];
    for (name, edit) in edits {
        let mut s = fresh();
        let end = cover_end(&s.doc).unwrap();
        edit(&mut s, end);
        still(name, &mut s);
    }
    // A blank page keeps its end the same way, and the text below is as it was.
    let mut s = document_with_header(3);
    s.run("insert.blankPage", &json!({})).unwrap();
    let end = front_end(&s.doc).unwrap();
    let before = s.doc.plain_text(StoryRef::Body);
    at(&mut s, end + 1, 0);
    s.run("text.backspace", &json!({})).unwrap();
    let len = len_of(&s, end);
    at(&mut s, end, len);
    s.run("text.delete", &json!({})).unwrap();
    assert_eq!((front_pages(&s.doc).len(), s.doc.sections().len()), (1, 2));
    assert_eq!(s.doc.plain_text(StoryRef::Body), before);
    // Backspace elsewhere in the text still joins paragraphs.
    at(&mut s, end + 2, 0);
    s.run("text.backspace", &json!({})).unwrap();
    assert_ne!(s.doc.plain_text(StoryRef::Body), before);
}

/// File › Export › cover page template: the document's cover as it is now, alone in a file that
/// Insert › Cover Page takes. The text after it, the header, the comment, a picture of the text
/// and the document's properties stay behind, and the document is not changed.
#[test]
fn the_cover_page_exports_as_a_template_of_its_own() {
    let mut s = document_with_header(3);
    s.run("insert.coverPage", &cover()).unwrap();
    // The user's changes to the cover: a word typed, a text box drawn, a comment on it.
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
    s.run("text.insert", &json!({"text": "Annual "})).unwrap();
    s.run("select.text", &json!({"text": "subtitle"})).unwrap();
    s.run("review.newComment", &json!({"text": "A private remark"})).unwrap();
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
    s.run("insert.textBox", &json!({"text": "Boxed on the cover"})).unwrap();
    // A picture in the text, after the cover.
    let end = cover_end(&s.doc).unwrap();
    s.sel = Selection::caret(Pos::new(StoryRef::Body, wordcraft_doc::Path::top(end + 1), 0));
    let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([10, 20, 30, 255]));
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    s.run("insert.picture", &json!({"data": base64_encode(&png)})).unwrap();
    s.doc.core.creator = "A. Writer".into();
    assert!(!s.doc.media.is_empty() && !s.doc.comments.is_empty());
    let (rev, before) = (s.rev(), s.doc.clone());

    let dir = std::path::PathBuf::from(cover_file("unused", "x")).parent().unwrap().to_path_buf();
    let target = dir.join("My cover");
    let r = s.run("file.exportCoverPage", &json!({"path": target.to_string_lossy()})).unwrap();
    let path = r["path"].as_str().unwrap().to_string();
    assert!(path.ends_with("My cover.docx"), "{path}");
    assert_eq!((s.rev(), &s.doc), (rev, &before), "the document is as it was");

    let template = cover_template(std::path::Path::new(&path)).expect("a cover template: one page");
    let text = template.plain_text(StoryRef::Body);
    assert!(text.starts_with("Annual Document Title"), "{text:?}");
    assert!(!text.contains("Paragraph"), "none of the text after the cover: {text:?}");
    assert!(cover_end(&template).is_none(), "plain content: no cover mark");
    assert!(template.control_ranges(StoryRef::Body).is_empty());
    assert_eq!(template.sections().len(), 1);
    assert!(template.parts.values().all(|p| p.kind == wordcraft_doc::PartKind::TextBox), "only its text box: {:?}", template.parts.keys());
    assert_eq!(template.parts.len(), 1);
    assert!(template.comments.is_empty() && template.media.is_empty());
    assert_eq!(template.core.creator, "");

    // It goes into another document as its cover, text box and all.
    let mut other = Session::new(wordcraft_doc::Document::from_text("Other text"));
    other.run("insert.coverPage", &json!({"file": path})).unwrap();
    assert!(cover_end(&other.doc).is_some());
    assert!(other.doc.plain_text(StoryRef::Body).starts_with("Annual Document Title"));
    assert_eq!(other.doc.parts.values().filter(|p| p.kind == wordcraft_doc::PartKind::TextBox).count(), 1);
    assert_eq!(other.layout().pages.len(), 2);

    // Without a cover there is nothing to export, and nothing is written.
    let mut plain = Session::new(wordcraft_doc::Document::from_text("No cover"));
    let none = dir.join("None.docx");
    assert!(plain.run("file.exportCoverPage", &json!({"path": none.to_string_lossy()})).is_err());
    assert!(!none.exists());
}
