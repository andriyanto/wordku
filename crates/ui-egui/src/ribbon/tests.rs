use super::arrange::group_menu_command;
use super::*;
use wordcraft_engine::Session;

/// #2601: Dropped / In margin send just the position and `keep`, so every selected paragraph keeps
/// its own lines, distance and font; None sends only the position.
#[test]
fn drop_cap_menu_keeps_the_options() {
    use super::insert::drop_cap_payload;
    assert_eq!(drop_cap_payload("dropped"), json!({"position": "dropped", "keep": true}));
    assert_eq!(drop_cap_payload("margin"), json!({"position": "margin", "keep": true}));
    assert_eq!(drop_cap_payload("none"), json!({"position": "none"}), "None takes it all away");
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Once")), crate::Services::default());
    app.run("insert.dropCap", json!({"position": "dropped", "lines": 5, "distance": 7.0, "font": "Liberation Mono"})).unwrap();
    app.run("insert.dropCap", drop_cap_payload("margin")).unwrap();
    let state = wordcraft_engine::cmd::insert::drop_cap_state(&app.session);
    assert_eq!((state.position, state.lines, state.distance, state.font.as_deref()), ("margin", 5, 7.0, Some("Liberation Mono")));
}

/// #4349: Insert › Shapes offers its shapes as a grid of drawn tiles under their groups'
/// headings, each named for screen readers and by its tooltip; a click picks that shape up, to
/// be drawn on the page (`shape_pen`), and inserts nothing yet. Every shape of the library is
/// there: the gallery had nine.
#[test]
fn the_shapes_menu_offers_its_shapes_as_a_grid_of_tiles() {
    use egui_kittest::kittest::Queryable;
    use wordcraft_doc::preset::{LIBRARY, ShapeGroup};
    let app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Lanterns")), crate::Services::default());
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(400.0, 1200.0))
        .build_ui_state(|ui, app: &mut WordApp| super::insert::shape_gallery(ui, app), app);
    h.run_steps(2);
    for group in ShapeGroup::ALL {
        h.get_by_label(group.label());
    }
    let rects: Vec<Rect> = LIBRARY.iter().filter(|s| s.group == ShapeGroup::Basic).map(|s| h.get_by_label(s.label).rect()).collect();
    // A grid, not a list: tiles sit side by side, wrapping into rows.
    assert_eq!(rects[0].top(), rects[1].top(), "the first two shapes share a row");
    assert!(rects[0].right() <= rects[1].left(), "side by side");
    let rows = rects.iter().map(|r| r.top().round() as i32).collect::<std::collections::BTreeSet<_>>().len();
    assert!(rows >= 2 && rows < rects.len(), "{rows} rows for {} shapes", rects.len());
    assert!(rects.iter().all(|r| r.width() >= 24.0 && r.height() >= 24.0), "tiles are big enough to read and hit");
    // Every tile picks its own shape up; the document is as it was until the shape is drawn.
    assert!(LIBRARY.len() > 60, "{} shapes", LIBRARY.len());
    let before = h.state().session.undo_depth();
    for shape in LIBRARY {
        assert!(wordcraft_engine::cmd::objects::named_shape(shape.name).is_ok(), "{} is a shape insert.shape takes", shape.name);
        h.get_by_label(shape.label).click();
        h.run_steps(2);
        assert_eq!(h.state().canvas.shape_tool.as_ref().map(|t| t.kind.as_str()), Some(shape.name), "{} picks a {} up", shape.label, shape.name);
        assert_eq!(h.state().session.undo_depth(), before, "{} inserts nothing yet", shape.label);
    }
}

/// Shape Format › Change Shape makes the selected shape another one from the same gallery (it
/// had no button: `shape.change` could only be run by name). The shape keeps its size and its
/// text; lines are not offered.
#[test]
fn change_shape_makes_the_selected_shape_another_one() {
    use egui_kittest::kittest::Queryable;
    use wordcraft_doc::para::{InlineObject, ShapeKind};
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    app.run("insert.shape", json!({"kind": "rectangle", "width": 120, "height": 80})).unwrap();
    app.run("text.insert", json!({"text": "Step"})).unwrap();
    // Out of its text: the shape itself selected.
    app.run("select.range", json!({"anchor": wordcraft_doc::Pos::body(0, 0), "focus": wordcraft_doc::Pos::body(0, '\u{FFFC}'.len_utf8())})).unwrap();
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(400.0, 1200.0))
        .build_ui_state(|ui, app: &mut WordApp| super::insert::shape_gallery_for(ui, app, super::insert::GalleryUse::Change), app);
    h.run_steps(2);
    assert!(h.query_by_label("Line").is_none(), "a shape is not made a line");
    h.get_by_label("Hexagon").click();
    h.run_steps(2);
    let shape =
        |h: &egui_kittest::Harness<'_, WordApp>| match h.state().session.doc.body.first().and_then(|b| b.as_para()).and_then(|p| p.objects.first()) {
            Some(InlineObject::Shape { kind, w, h, story, extra, .. }) => {
                (*kind, (*w, *h), story.is_some(), extra.preset.as_deref().map(|p| p.name.clone()))
            }
            o => panic!("{o:?}"),
        };
    assert_eq!(shape(&h), (ShapeKind::Rectangle, (120.0, 80.0), true, Some("hexagon".to_string())), "a hexagon, of the same size, with its text");
    // To a shape a kind stands for: the kept preset goes.
    h.get_by_label("Oval").click();
    h.run_steps(2);
    assert_eq!(shape(&h), (ShapeKind::Ellipse, (120.0, 80.0), true, None));
}

/// #4412: the Shading button's bar is the colour a click applies (the last one picked), as
/// the Font Color and Text Highlight Color buttons' bars are, not always the icon's yellow.
#[test]
fn the_shading_button_shows_the_last_picked_colour() {
    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), crate::Services::default());
    a.run("view.commentsPane", json!({"value": false})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    let ribbon_bars = |h: &egui_kittest::Harness<'_, WordApp>, hex: &str| {
        let want = crate::theme::c32(wordcraft_doc::Rgb::parse(hex).unwrap());
        h.output().shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == want && r.rect.height() < 4.0 && r.rect.width() > 10.0))
    };
    h.run_steps(6);
    assert!(ribbon_bars(&h, "FFF2CC"), "the default colour");
    h.state_mut().canvas.last_shading = "00B0F0".into();
    h.run_steps(3);
    assert!(ribbon_bars(&h, "00B0F0"), "the picked colour");
    assert!(!ribbon_bars(&h, "FFF2CC"), "and not the old one");
}

/// Two clicks arm and disarm the painter; the double-click handling then leaves it sticky (#2785).
#[test]
fn double_click_on_format_painter_makes_it_sticky() {
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), crate::Services::default());
    app.run("edit.formatPainter", json!({})).unwrap();
    assert!(matches!(app.session.painter, Some((_, _, false))), "one click arms it for one use");
    app.run("edit.formatPainter", json!({})).unwrap();
    assert!(app.session.painter.is_none(), "the second click of a double-click turns it off");
    painter_double_click(&mut app);
    assert!(matches!(app.session.painter, Some((_, _, true))), "the double-click leaves it sticky");
}

fn png_data() -> String {
    let img = image::RgbaImage::from_fn(20, 10, |x, y| {
        if x > 2 && x < 17 && y > 2 && y < 7 { image::Rgba([200, 30, 30, 255]) } else { image::Rgba([255, 255, 255, 255]) }
    });
    let mut b = Vec::new();
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
    wordcraft_engine::cmd::insert::base64_encode(&b)
}

/// The style set gallery fills exactly its own box and the next control starts after a gap,
/// so Colors and Fonts can't overlap the thumbnails (#638).
#[test]
fn design_style_set_gallery_stays_in_its_box() {
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    let mut seen = None;
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 200.0)).build_ui(|ui| {
        ui.horizontal_top(|ui| {
            let (gallery, used) = style_set_box(&mut app, ui);
            seen = Some((gallery, used, ui.cursor().min.x));
        });
    });
    h.run_steps(2);
    drop(h);
    let (gallery, used, next_x) = seen.unwrap();
    assert!((gallery.width() - crate::previews::STYLE_SET_GALLERY_W).abs() < 0.01);
    assert!(used.right() <= gallery.right() + 0.01, "{used:?} {gallery:?}");
    assert!(next_x >= gallery.right() + 8.0 - 0.01, "{next_x} {gallery:?}");
}

/// #5043: Home › Paragraph Tools: the drop-down's entries each run their own command over the
/// selection; "in the Whole Document" entries run the same command with `scope: "all"`.
#[test]
fn paragraph_tools_menu_entries_run_their_commands() {
    use egui_kittest::kittest::Queryable;
    let a = WordApp::new(Session::new(wordcraft_doc::Document::from_text("a  b\n\nc   d")), crate::Services::default());
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(900.0, 300.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::home::home(app, ui), a);
    h.run_steps(2);
    // The accessible label is the menu button's tip, "Paragraph Tools".
    h.get_by_label("Paragraph Tools").click();
    h.run_steps(2);
    // Items carry their (empty) shortcut text in the label, so match by containment.
    for name in [
        "Split Lines into Paragraphs",
        "Add Blank Paragraphs Between",
        "Separate Paragraphs",
        "Delete Blank Paragraphs",
        "Remove Leading Spaces",
        "Remove Extra Spaces",
        "Indent Leading Spaces",
        "Indents to Leading Spaces",
        "Join Lines",
        "Delete Blank Paragraphs in the Whole Document",
        "Remove Leading Spaces in the Whole Document",
        "Remove Extra Spaces in the Whole Document",
    ] {
        assert!(!h.query_all_by_label_contains(name).collect::<Vec<_>>().is_empty(), "{name} is a named entry");
    }
    // A caret, not a selection: the whole-document entries cover both paragraphs.
    h.get_by_label_contains("Remove Extra Spaces in the Whole Document").click();
    h.run_steps(2);
    assert_eq!(h.state().session.doc.plain_text(wordcraft_doc::StoryRef::Body), "a b\n\nc d");
    // The menu closed with the click; open it again for the next entry.
    h.get_by_label("Paragraph Tools").click();
    h.run_steps(2);
    // Both entries match by containment; the plain one is first in the menu.
    h.query_all_by_label_contains("Delete Blank Paragraphs").min_by(|a, b| a.rect().min.y.total_cmp(&b.rect().min.y)).unwrap().click();
    h.run_steps(2);
    assert_eq!(h.state().session.undo_depth(), 2, "the second entry is its own undo step");
}

/// #5750: in a right-to-left interface, the Design tab's style-set gallery lays out from the
/// right: the first style set ("default") is at the right edge, the remaining thumbnails read to
/// the left, and the next controls start after a gap to the left of the gallery.
#[test]
fn design_style_set_gallery_reads_from_the_right_in_rtl() {
    crate::i18n::set_current(crate::i18n::fixture_lang("ar", "\tHome\tالرئيسية\n"));
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    let mut seen = None;
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 200.0)).build_ui(|ui| {
        crate::rtl::root(ui, |ui| {
            crate::rtl::horizontal_top(ui, |ui| {
                let (gallery, used) = style_set_box(&mut app, ui);
                seen = Some((gallery, used, ui.cursor().max.x));
            });
        });
    });
    h.run_steps(2);
    let tiles: Vec<Rect> = h.ctx.viewport(|v| {
        v.prev_pass
            .widgets
            .layers()
            .flat_map(|(_, w)| w.iter())
            .filter(|w| (w.rect.width() - crate::previews::STYLE_SET_W).abs() < 0.1 && (w.rect.height() - CONTENT_H).abs() < 0.1)
            .map(|w| w.rect)
            .collect()
    });
    drop(h);
    crate::i18n::set_current(crate::i18n::Lang::EN);

    let (gallery, used, next_x) = seen.unwrap();
    assert!((gallery.width() - crate::previews::STYLE_SET_GALLERY_W).abs() < 0.01);
    assert!(used.left() >= gallery.left() - 0.01, "{used:?} {gallery:?}");
    assert!(used.right() <= gallery.right() + 0.01, "{used:?} {gallery:?}");
    assert!(next_x <= gallery.left() - 8.0 + 0.01, "{next_x} {gallery:?}");

    assert_eq!(tiles.len(), 7, "7 style set tiles");
    assert!((tiles[0].right() - gallery.right()).abs() < 0.01, "default tile at the right edge: {tiles:?} {gallery:?}");
    assert!((tiles[6].left() - gallery.left()).abs() < 0.01, "minimalist tile at the left edge: {tiles:?} {gallery:?}");
    for i in 1..tiles.len() {
        assert!(tiles[i].right() <= tiles[i - 1].left(), "tile {i} is to the left of tile {}", i - 1);
    }
}

/// #2738: Home › Underline's drop-down: every line sample is a named entry (assistive
/// technology, tooltips) that applies its own style; Words only, None and Underline Color ›
/// Automatic do what they say.
#[test]
fn underline_menu_entries_apply_their_style() {
    use egui_kittest::kittest::Queryable;
    use wordcraft_doc::props::Underline;
    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Lanterns")), crate::Services::default());
    a.run("select.all", json!({})).unwrap();
    // The app's real interface fonts carry the macOS shortcut symbols (⌘⇧⌥⌃); egui's
    // bare test defaults do not.
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(400.0, 700.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| underline_menu(ui, app), a);
    h.run_steps(2);
    let run = |h: &egui_kittest::Harness<'_, WordApp>| h.state().session.doc.para_at(&wordcraft_doc::Pos::body(0, 0)).unwrap().runs[0].props.clone();
    for (_, name) in UNDERLINE_STYLES {
        assert!(h.query_by_label(name).is_some(), "{name} is a named entry");
    }
    // Entries made with `mi` carry their shortcut text in their label (Words only: Ctrl+Shift+W).
    for (name, want) in
        [("Double", Underline::Double), ("Dot-dot-dash", Underline::DotDotDash), ("Wave", Underline::Wave), ("Words only", Underline::Words)]
    {
        h.get_by_label_contains(name).click();
        h.run_steps(2);
        assert_eq!(run(&h).underline, Some(want), "{name}");
    }
    h.get_by_label("None").click();
    h.run_steps(2);
    assert_eq!(run(&h).underline, Some(Underline::None));
    h.get_by_label("Double").click();
    h.run_steps(2);
    // The submenu opens on a click once the pointer is on it.
    let open_colors = |h: &mut egui_kittest::Harness<'_, WordApp>| {
        h.get_by_label("Underline Color").hover();
        h.run();
        h.get_by_label("Underline Color").click();
        h.run();
    };
    open_colors(&mut h);
    // Standard Colors' first swatch (C00000) sits just under its heading; swatches have no label.
    let heading = h.get_by_label("Standard Colors").rect();
    let at = egui::pos2(heading.left() + 7.0, heading.bottom() + 10.0);
    h.event(egui::Event::PointerMoved(at));
    h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
    h.step();
    h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
    h.run_steps(3);
    assert_eq!(run(&h).underline_color, wordcraft_doc::Rgb::parse("C00000"));
    assert_eq!(run(&h).underline, Some(Underline::Double), "a colour keeps the style");
    open_colors(&mut h);
    h.get_by_label_contains("Automatic").click();
    h.run_steps(2);
    assert_eq!(run(&h).underline_color, None);
    assert_eq!(run(&h).underline, Some(Underline::Double));
}

/// #658: menu buttons grey out (and don't open) while the command their menu is about is
/// disabled: the Table Layout menus outside a table; menus with no command stay on.
#[test]
fn menu_buttons_follow_their_command() {
    use crate::widgets::menu_enabled;
    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), crate::Services::default());
    for id in ["table.selectTable", "table.deleteTable", "table.autofit"] {
        assert!(!menu_enabled(&a, id), "{id} is off outside a table");
    }
    assert!(menu_enabled(&a, ""), "a menu without a command is always on");
    assert!(menu_enabled(&a, "insert.header"));
    a.run("insert.table", json!({"rows": 2, "cols": 2})).unwrap();
    for id in ["table.selectTable", "table.deleteTable", "table.autofit"] {
        assert!(menu_enabled(&a, id), "{id} is on inside a table");
    }
}

/// #4229: with a group selected the Group button stays on, so Ungroup in its menu can be
/// reached; with nothing selected it is off, and with two objects it offers Group.
#[test]
fn the_group_menu_stays_on_for_a_selected_group() {
    use crate::widgets::{enabled, menu_enabled};
    let mut a = crate::WordApp::new(
        Session::new(wordcraft_doc::Document::from_text(
            "one
two
three",
        )),
        crate::Services::default(),
    );
    assert!(!menu_enabled(&a, group_menu_command(&a)), "nothing selected");
    a.run("insert.shape", json!({"kind": "rectangle", "width": 80, "height": 40})).unwrap();
    a.run("arrange.bounds", json!({"page": 0, "x": 100, "y": 150})).unwrap();
    a.run("select.collapse", json!({"end": true})).unwrap();
    a.run("insert.shape", json!({"kind": "ellipse", "width": 80, "height": 40})).unwrap();
    a.run("arrange.bounds", json!({"page": 0, "x": 300, "y": 150})).unwrap();
    a.run("select.addObject", json!({"index": 0})).unwrap();
    assert_eq!(group_menu_command(&a), "arrange.group");
    assert!(menu_enabled(&a, group_menu_command(&a)), "two objects to group");
    a.run("arrange.group", json!({})).unwrap();
    assert!(!enabled(&a, "arrange.group"), "one group: nothing to group");
    assert_eq!(group_menu_command(&a), "arrange.ungroup");
    assert!(menu_enabled(&a, group_menu_command(&a)), "the menu reaches Ungroup");
}

/// #1206: Margins, Orientation, Size and Columns mark the caret section's setting, as Word
/// does. Every value differs from a new document's, so a default can't satisfy it.
#[test]
fn page_setup_menus_mark_the_current_setting() {
    use egui_kittest::kittest::{By, NodeT, Queryable};
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), crate::Services::default());
    app.run("layout.margins", json!({"preset": "narrow"})).unwrap();
    app.run("layout.orientation", json!({"value": "landscape"})).unwrap();
    app.run("layout.size", json!({"name": "A4"})).unwrap();
    app.run("layout.columns", json!({"preset": "right"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 1200.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            margins_items(ui, app);
            orientation_items(ui, app);
            size_menu(ui, app);
            columns_items(ui, app);
        },
        app,
    );
    h.run_steps(2);
    let checked: Vec<String> = h
        .query_all(By::new().predicate(|n| n.toggled() == Some(egui::accesskit::Toggled::True)))
        .filter_map(|n| n.accesskit_node().label())
        .collect();
    let first_words: Vec<&str> = checked.iter().filter_map(|l| l.trim_start_matches('✓').split_whitespace().next()).collect();
    assert_eq!(first_words, ["Narrow", "Landscape", "A4", "Right"], "{checked:?}");
}

/// The Language menu's built-in short list, as `language_checks` takes it.
fn short() -> Vec<(String, String)> {
    PROOFING_LANGUAGES.iter().map(|(t, n)| ((*t).to_string(), (*n).to_string())).collect()
}

/// Check marks with only `tag` checked.
fn listed_only(tag: &str) -> Vec<bool> {
    PROOFING_LANGUAGES.iter().map(|(t, _)| *t == tag).collect()
}

/// CP4.3: the menu's check marks are worked out one way (the tag, or the same proofing language
/// named alike), not by a case per language: a bare or ISO 639-2 tag checks its language, and a
/// region WordCraft proofs like another (New Zealand like the UK) doesn't check that one.
#[test]
fn language_menu_checks_by_tag_or_proofing_language() {
    for (current, tag) in [
        ("pl", "pl-PL"),
        ("pt", "pt-BR"),
        ("it", "it-IT"),
        ("hr", "hr-HR"),
        ("tr", "tr-TR"),
        ("ces", "cs-CZ"),
        ("in", "id-ID"),
        ("es", "es-ES"),
        ("en", "en-US"),
        ("RU-ru", "ru-RU"),
    ] {
        let c = language_checks(current, &short());
        assert_eq!((c.extra, c.listed), (None, listed_only(tag)), "{current}");
    }
    let c = language_checks("en-NZ", &short());
    assert_eq!(c.extra.as_deref(), Some("English (New Zealand)"));
    assert!(!c.listed.contains(&true), "English (New Zealand) doesn't check English (United Kingdom)");
    // A pack language in the list (once installed) is checked for its bare tag too.
    let mut entries = short();
    entries.push(("bg-BG".into(), "Bulgarian".into()));
    let c = language_checks("bg", &entries);
    assert_eq!((c.extra, c.listed.last().copied()), (None, Some(true)));
    // CP4.3 review: a bare pack-language tag checks the regioned row of the same pack, however
    // the packs are known (`nl` and `nl-NL` are both the `nl` pack's), and shows no second Dutch.
    entries.push(("nl-NL".into(), "Dutch".into()));
    for current in ["nl", "NL-nl"] {
        let c = language_checks(current, &entries);
        assert_eq!((c.extra, c.listed.last().copied()), (None, Some(true)), "{current}");
    }
    let c = language_checks("nl-BE", &entries);
    assert_eq!((c.extra.as_deref(), c.listed.last().copied()), (Some("Dutch (Belgium)"), Some(false)));
    assert!(super::language::same_language("sv", "sv-SE") && !super::language::same_language("sv-FI", "sv-SE"));
    // Nothing set (mixed selection): nothing checked, nothing above.
    let c = language_checks("", &entries);
    assert_eq!((c.extra, c.listed.contains(&true)), (None, false));
}

/// CP4.3 review: rows are matched by tag, never by the name shown. Serbian in Latin and in
/// Cyrillic letters of Bosnia show under the same name but are two languages, so neither checks
/// the other's row; a name that is translated or different doesn't matter to the match.
#[test]
fn rows_are_matched_by_tag_not_by_display_name() {
    use super::language::same_language;
    assert_eq!(language_name(Some("sr-Latn-BA")), language_name(Some("sr-Cyrl-BA")), "same display name");
    assert!(!same_language("sr-Latn-BA", "sr-Cyrl-BA"));
    let entries = vec![("sr-Latn-BA".to_string(), "Serbian".to_string()), ("sr-Cyrl-BA".to_string(), "Serbian".to_string())];
    assert_eq!(language_checks("sr-Cyrl-BA", &entries).listed, [false, true]);
    // A variant on an otherwise equal tag is the row without it, unless a pack or the lists name
    // the variant (Valencian is not Catalan); a language WordCraft has nothing for keeps its regions apart.
    assert!(same_language("de-DE-1996", "de-DE") && same_language("de-DE", "de-DE-1996"));
    assert!(!same_language("ca-ES-valencia", "ca-ES"));
    assert!(!same_language("xx", "xx-AA"), "xx vs xx-AA");
    assert!(same_language("xx-AA", "XX_aa"), "xx-AA vs XX_aa");
    assert_eq!(language_checks("de-DE-1996", &[("de-DE".to_string(), "German (Germany)".to_string())]).listed, [true]);
    // Two unknown languages never merge, though neither has a name but its tag.
    assert!(!same_language("xx", "yy") && !same_language("xx-AA", "yy-AA"));
    // The row's name can be anything (translated): the tag decides.
    let renamed = vec![("pl-PL".to_string(), "Polski".to_string())];
    assert_eq!(language_checks("pl", &renamed).listed, [true]);
    assert_eq!(language_checks("PL_pl", &renamed).listed, [true]);
    assert_eq!(language_checks("pt", &[("pt-PT".to_string(), "Portuguese (Brazil)".to_string())]).listed, [false]);
}

/// CP4.3 review: a name built from a language and a region (`Swedish (Finland)`) has no catalog row
/// of its own, so the language, the region and the `{language} ({region})` template are looked up
/// separately and joined. English stays as `language_name` builds it.
#[test]
fn a_language_and_region_name_is_translated_in_parts() {
    use super::language::display_name_with;
    let fake = |s: &str| -> String {
        match s {
            "Swedish" => "X".into(),
            "Finland" => "Y".into(),
            "{language} ({region})" => "{language} \u{2013} {region}".into(),
            other => other.to_string(),
        }
    };
    assert_eq!(display_name_with(Some("sv-FI"), &fake), "X \u{2013} Y");
    // A whole name is looked up as it is; the template isn't used for it.
    assert_eq!(display_name_with(Some("sv-SE"), &fake), "X");
    // Without a catalogue (English) the name is byte-identical to the English name.
    for tag in ["sv-FI", "es-CU", "fr-CA", "de-CH", "pt-AO", "en-SG", "sr-Latn-BA", "pl-PL", "nl", "xx-YY", "xx", "ca-valencia"] {
        assert_eq!(super::language::display_name(Some(tag)), language_name(Some(tag)), "{tag}");
    }
    assert_eq!(language_name(Some("sv-FI")), "Swedish (Finland)");
    // Matching never uses a translated name: Finnish Swedish and Swedish of Sweden stay two rows.
    assert!(!super::language::same_language("sv-FI", "sv-SE"));
}

/// #860 review: a tag the language list doesn't have shows by language and region, not as
/// the tag; Portuguese (Angola) isn't Brazil's, and no name shows twice in the menu.
#[test]
fn other_regions_show_by_name_once() {
    assert_eq!(language_name(Some("fr-CA")), "French (Canada)");
    assert_eq!(language_name(Some("en-AU")), "English (Australia)");
    assert_eq!(language_name(Some("de_AT")), "German (Austria)");
    assert_eq!(language_name(Some("pt-AO")), "Portuguese (Angola)");
    assert_eq!(language_name(Some("sr-Latn-BA")), "Serbian (Bosnia and Herzegovina)");
    assert_eq!(language_name(Some("en-ZZ")), "English (ZZ)");
    assert_eq!(language_name(Some("xx-YY")), "xx-YY");
    for tag in ["fr-CA", "pt-AO", "en-SG"] {
        let c = language_checks(tag, &short());
        let name = c.extra.expect("shown above the list");
        assert!(!PROOFING_LANGUAGES.iter().any(|(_, n)| *n == name), "{name} is listed once");
        assert!(!c.listed.contains(&true), "{tag}: nothing in the list checked");
    }
    // A tag named like a list entry checks that entry instead of showing it again.
    let c = language_checks("PT-br-x-test", &short());
    assert_eq!(c.extra, None);
    assert_eq!(c.listed, listed_only("pt-BR"));
}

/// The Englishes WordCraft proofs differently are in the menu, checked by their tags, and
/// every English region has a name (#1281, #1045).
#[test]
fn english_dialects_are_in_the_language_menu() {
    for (tag, name) in
        [("en-US", "English (United States)"), ("en-GB", "English (United Kingdom)"), ("en-AU", "English (Australia)"), ("en-CA", "English (Canada)")]
    {
        assert!(PROOFING_LANGUAGES.contains(&(tag, name)), "{tag}");
        assert_eq!(language_name(Some(tag)), name);
        let c = language_checks(&tag.to_ascii_lowercase(), &short());
        assert_eq!((c.extra, c.listed), (None, listed_only(tag)), "{tag}");
    }
    for (tag, name) in
        [("en-NZ", "English (New Zealand)"), ("en-IE", "English (Ireland)"), ("en-ZA", "English (South Africa)"), ("en-IN", "English (India)")]
    {
        assert!(crate::dialogs_layout::LANGUAGES.contains(&(tag, name)), "{tag}");
        assert_eq!(language_name(Some(tag)), name);
    }
    assert_eq!(language_name(Some("en-SG")), "English (Singapore)");
}

#[test]
fn indonesian_has_a_name_in_the_language_menu() {
    assert!(PROOFING_LANGUAGES.contains(&("id-ID", "Indonesian")));
    for tag in ["id", "id-ID", "ID-id", "ind", "in"] {
        assert_eq!(language_name(Some(tag)), "Indonesian", "{tag}");
    }
}

/// #3360, #3553: the Spanishes WordCraft proofs are in the menu, checked by their tags; other
/// Spanish regions show by name, and a bare `es` is Spain's.
#[test]
fn spanish_varieties_are_in_the_language_menu() {
    for (tag, name) in
        [("es-ES", "Spanish (Spain)"), ("es-MX", "Spanish (Mexico)"), ("es-419", "Spanish (Latin America)"), ("es-UY", "Spanish (Uruguay)")]
    {
        assert!(PROOFING_LANGUAGES.contains(&(tag, name)), "{tag}");
        assert!(crate::dialogs_layout::LANGUAGES.contains(&(tag, name)), "{tag}");
        assert_eq!(language_name(Some(tag)), name);
        let c = language_checks(&tag.to_ascii_lowercase(), &short());
        assert_eq!((c.extra, c.listed), (None, listed_only(tag)), "{tag}");
    }
    assert_eq!(language_name(Some("es")), "Spanish (Spain)");
    assert_eq!(language_name(Some("es-AR")), "Spanish (Argentina)");
    let c = language_checks("es-AR", &short());
    assert_eq!(c.extra.as_deref(), Some("Spanish (Argentina)"));
    assert!(!c.listed.contains(&true));
}

#[test]
fn czech_has_a_name_in_the_language_menu() {
    assert!(PROOFING_LANGUAGES.contains(&("cs-CZ", "Czech")));
    for tag in ["cs", "cs-CZ", "CS-cz", "ces", "CZE"] {
        assert_eq!(language_name(Some(tag)), "Czech", "{tag}");
    }
}

#[test]
fn portuguese_has_a_name_in_the_language_menu() {
    assert!(PROOFING_LANGUAGES.iter().any(|(t, _)| *t == "pt-BR"));
    assert_eq!(language_name(Some("pt-BR")), "Portuguese (Brazil)");
    assert_eq!(language_name(Some("pt")), "Portuguese (Brazil)");
    assert_eq!(language_name(Some("PT-BR".to_string().as_str())), "Portuguese (Brazil)");
}

#[test]
fn turkish_has_a_name_in_the_language_menu() {
    assert!(PROOFING_LANGUAGES.iter().any(|(t, _)| *t == "tr-TR"));
    assert_eq!(language_name(Some("tr-TR")), "Turkish");
    assert_eq!(language_name(Some("tr")), "Turkish");
    assert_eq!(language_name(Some("TR-TR")), "Turkish");
}

#[test]
fn picture_format_tab_appears_when_picture_selected() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    assert!(!has_picture_selected(&s));
    assert!(!contextual_tabs(&s).contains(&"Picture Format"));
    s.run("insert.picture", &json!({"data": png_data()})).unwrap();
    assert!(has_picture_selected(&s));
    assert!(contextual_tabs(&s).contains(&"Picture Format"));
    s.run("select.collapse", &json!({"end": true})).unwrap();
    s.run("text.insert", &json!({"text": "x"})).unwrap();
    assert!(!has_picture_selected(&s));
}

/// Insert › Canvas brings up the Canvas tab while the canvas (or a member of it) is selected;
/// an ordinary Drawing Canvas doesn't.
#[test]
fn canvas_tab_appears_while_a_canvas_is_selected() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("insert.canvas", &json!({})).unwrap();
    assert!(!contextual_tabs(&s).contains(&"Canvas"));
    s.run("select.collapse", &json!({"end": true})).unwrap();
    s.run("insert.canvasBlock", &json!({})).unwrap();
    assert!(contextual_tabs(&s).contains(&"Canvas"));
    s.run("insert.shape", &json!({"kind": "rectangle"})).unwrap();
    s.run("select.member", &json!({"index": 0})).unwrap();
    assert!(contextual_tabs(&s).contains(&"Canvas"), "a member picked: still the canvas's tab");
    s.run("select.collapse", &json!({"end": true})).unwrap();
    assert!(!contextual_tabs(&s).contains(&"Canvas"));
}

#[test]
fn shape_format_tab_appears_when_shape_selected() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("insert.shape", &json!({"kind": "rectangle"})).unwrap();
    assert!(contextual_tabs(&s).contains(&"Shape Format"));
    assert!(!contextual_tabs(&s).contains(&"Picture Format"));
    s.run("select.collapse", &json!({"end": true})).unwrap();
    s.run("text.insert", &json!({"text": "x"})).unwrap();
    assert!(!contextual_tabs(&s).contains(&"Shape Format"));
}

#[test]
fn page_setup_launcher_opens_the_dialog() {
    // A group launcher runs its command with no parameters (#471).
    let mut app = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    app.run("layout.pageSetup", json!({})).unwrap();
    assert!(matches!(app.dialog, Some(crate::dialogs::Dialog::PageSetup { .. })));
    // `ui.dialog` needs a dialog name, so it can't be a launcher.
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let ribbon: String = crate::rust_sources(&src)
        .iter()
        .filter(|p| **p == src.join("ribbon.rs") || p.starts_with(src.join("ribbon")))
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect();
    let launchers: Vec<&str> =
        ribbon.split("group(ui, \"").filter_map(|g| g.split_once('"')?.1.strip_prefix(", Some(\"")?.split('"').next()).collect();
    assert!(launchers.contains(&"layout.pageSetup"), "{launchers:?}");
    assert!(!launchers.contains(&"ui.dialog"), "{launchers:?}");
}

#[test]
fn smart_art_picker_inserts_and_design_tab_follows_the_selection() {
    let mut app = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), Default::default());
    // Insert › SmartArt without a layout opens the picker.
    let _ = app.run("insert.smartArt", json!({}));
    assert_eq!(app.dialog.as_ref().map(crate::dialogs::Dialog::name), Some("insertSmartArt"));
    app.dialog = None;
    app.run("insert.smartArt", json!({"layout": "cycle"})).unwrap();
    assert!(contextual_tabs(&app.session).contains(&"SmartArt Design"));
    app.run("smartArt.textPane", json!({})).unwrap();
    assert!(app.session.view.smart_art_pane);
    app.session.run("select.collapse", &json!({"end": true})).unwrap();
    app.session.run("text.insert", &json!({"text": "x"})).unwrap();
    assert!(!contextual_tabs(&app.session).contains(&"SmartArt Design"));
}

#[test]
fn chart_design_tab_appears_when_chart_selected_and_buttons_open_dialogs() {
    let mut app = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), Default::default());
    // Insert › Chart without a type opens the gallery; choosing inserts.
    let _ = app.run("insert.chart", json!({}));
    assert_eq!(app.dialog.as_ref().map(crate::dialogs::Dialog::name), Some("insertChart"));
    app.dialog = None;
    app.run("insert.chart", json!({"type": "doughnut"})).unwrap();
    assert!(contextual_tabs(&app.session).contains(&"Chart Design"));
    let _ = app.run("chart.editData", json!({}));
    assert_eq!(app.dialog.as_ref().map(crate::dialogs::Dialog::name), Some("chartData"));
    let _ = app.run("chart.type", json!({}));
    assert_eq!(app.dialog.as_ref().map(crate::dialogs::Dialog::name), Some("changeChartType"));
    app.session.run("select.collapse", &json!({"end": true})).unwrap();
    app.session.run("text.insert", &json!({"text": "x"})).unwrap();
    assert!(!contextual_tabs(&app.session).contains(&"Chart Design"));
}

/// No group's content runs into its label: View › Show stacked four check boxes in a column
/// made for three, so "Hide White Space" was drawn under "Show". Every tab, every language.
#[test]
fn ribbon_groups_fit_above_their_labels() {
    let app = WordApp::new(Session::new(wordcraft_engine::sample::sample_document()), crate::Services::default());
    // Wide enough that no tab hides groups behind its scroll arrows.
    let mut h = egui_kittest::Harness::builder().with_size(vec2(2560.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    let mut tall = Vec::new();
    for lang in crate::i18n::Lang::all() {
        h.state_mut().run("ui.language", json!({"value": lang.code()})).unwrap();
        for tab in TABS.iter().filter(|t| **t != "File") {
            h.state_mut().run("ui.tab", json!({"tab": tab})).unwrap();
            h.run_steps(2);
            crate::widgets::TALL_GROUPS.with(|g| g.borrow_mut().clear());
            h.run_steps(1);
            let found = crate::widgets::TALL_GROUPS.with(|g| g.take());
            tall.extend(found.into_iter().map(|g| format!("{} {tab} › {g}", lang.code())));
        }
    }
    tall.sort();
    tall.dedup();
    assert!(tall.is_empty(), "groups taller than the ribbon: {tall:#?}");
}

/// #897: the tabs that didn't fit were drawn under Comments / Editing / Share, so at 1280 pt
/// in Polish the table tabs were out of reach. They stay on the strip and a click opens them.
#[test]
fn table_tabs_stay_clickable_when_the_tab_strip_overflows() {
    if !crate::i18n::catalogs_embedded() {
        return;
    }
    use egui_kittest::kittest::Queryable;
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), crate::Services::default());
    app.run("insert.table", json!({"rows": 3, "cols": 3})).unwrap();
    app.run("ui.language", json!({"value": "pl"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(3);
    let buttons = [tl!("Comments"), tl!("Editing")].map(|b| h.get_by_label(b).rect());
    for tab in ["Table Design", "Table Layout"] {
        let r = h.get_by_label(tl!(tab)).rect();
        assert!(r.right() <= 1280.0 && buttons.iter().all(|b| !b.intersects(r)), "{tab} {r:?} under {buttons:?}");
        h.get_by_label(tl!(tab)).click();
        h.run_steps(2);
        assert_eq!(h.state().ui.tab, tab);
    }
}

/// #2026: at every width and in the longest languages no tab is drawn over Comments /
/// Editing / Share, the tabs stay inside the window, and the buttons keep their room.
#[test]
fn tab_strip_never_overlaps_the_right_buttons() {
    if !crate::i18n::catalogs_embedded() {
        return;
    }
    use egui_kittest::kittest::Queryable;
    for lang in ["en", "pl", "de"] {
        for width in [300.0, 420.0, 520.0, 640.0, 765.0, 1280.0] {
            let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), crate::Services::default());
            app.run("insert.table", json!({"rows": 3, "cols": 3})).unwrap();
            app.run("ui.language", json!({"value": lang})).unwrap();
            app.run("ui.tab", json!({"tab": "Table Layout"})).unwrap();
            let mut h = egui_kittest::Harness::builder().with_size(vec2(width, 600.0)).build_ui_state(
                |ui, app: &mut WordApp| {
                    let ctx = ui.ctx().clone();
                    app.logic(&ctx);
                    app.ui(ui);
                },
                app,
            );
            h.run_steps(3);
            let buttons: Vec<Rect> =
                [tl!("Comments"), tl!("Editing"), tl!("Export")].iter().filter_map(|b| h.query_by_label(b).map(|n| n.rect())).collect();
            assert_eq!(buttons.len(), 3, "{lang} {width}: the three buttons are on the strip");
            assert!(buttons.iter().all(|b| b.right() <= width + 0.5 && b.left() >= 0.0), "{lang} {width}: buttons inside {buttons:?}");
            for tab in crate::ribbon::TABS.iter().copied().chain(["Table Design", "Table Layout"]) {
                // A group folded into a button can share the tab's name (Draw): only the node on
                // the strip is the tab.
                let Some(r) = h.query_all_by_label(tl!(tab)).map(|n| n.rect()).find(|r| r.top() <= 40.0) else { continue };
                assert!(r.right() <= width + 0.5, "{lang} {width}: {tab} {r:?} past the window");
                assert!(buttons.iter().all(|b| !b.intersects(r)), "{lang} {width}: {tab} {r:?} under {buttons:?}");
            }
            assert!(h.query_by_label(tl!("File")).is_some(), "{lang} {width}: File stays on the strip");
        }
    }
}

#[test]
fn plan_strip_gives_way_in_order() {
    let spec = |text_w, file, active, contextual| TabSpec { text_w, file, active, contextual };
    let tabs = [spec(20.0, true, false, false), spec(30.0, false, true, false), spec(30.0, false, false, false), spec(40.0, false, false, true)];
    let buttons = [200.0, 150.0, 60.0];
    // Plenty of room: nothing gives way.
    let p = plan_strip(&tabs, buttons, 600.0, 26.0);
    assert_eq!((p.pad, p.buttons, p.fits.iter().all(|f| *f)), (18.0, 0, true));
    // Tighter: the padding goes first, then the Comments / Editing labels, then Share's.
    let p = plan_strip(&tabs, buttons, 380.0, 26.0);
    assert_eq!((p.pad, p.buttons), (10.0, 0));
    let p = plan_strip(&tabs, buttons, 330.0, 26.0);
    assert_eq!((p.pad, p.buttons), (10.0, 1));
    let p = plan_strip(&tabs, buttons, 240.0, 26.0);
    assert_eq!((p.pad, p.buttons), (10.0, 2));
    // Then the plain tab goes into »; File, the active and the contextual tab stay.
    let p = plan_strip(&tabs, buttons, 215.0, 26.0);
    assert_eq!(p.fits, [true, true, false, true]);
    // Then the labels of the active and contextual tabs are cut down.
    let p = plan_strip(&tabs, buttons, 208.0, 26.0);
    assert_eq!(p.fits, [true, true, false, true]);
    assert!(p.widths[3] < 52.0 && p.widths[3] >= MIN_TAB_W - 0.01, "{:?}", p.widths);
    // No room for that either: the contextual one goes into », the active one last.
    let p = plan_strip(&tabs, buttons, 190.0, 26.0);
    assert_eq!(p.fits, [true, true, false, false]);
    let p = plan_strip(&tabs, buttons, 140.0, 26.0);
    assert_eq!(p.fits, [true, false, false, false]);
    // The buttons' room is never taken, and hostile numbers don't panic.
    for avail in [0.0, -5.0, f32::NAN, f32::INFINITY] {
        let _ = plan_strip(&tabs, buttons, avail, 26.0);
    }
    let _ = plan_strip(&[], buttons, 100.0, 26.0);
    let _ = plan_strip(&[spec(f32::NAN, false, true, false)], [f32::NAN; 3], 100.0, f32::NAN);
}

/// #1110: the strip's drawn buttons have names for screen readers: Share, and the "»" that
/// holds the tabs that don't fit ("More tabs", not a glyph).
#[test]
fn the_tab_strip_buttons_have_names() {
    use egui_kittest::kittest::Queryable;
    let app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), crate::Services::default());
    let mut h = egui_kittest::Harness::builder().with_size(vec2(760.0, 700.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(3);
    h.get_by_role_and_label(egui::accesskit::Role::Button, tl!("Export"));
    let more = h.get_by_role_and_label(egui::accesskit::Role::Button, tl!("More tabs"));
    more.click();
    h.run_steps(2);
    // The menu lists a tab that didn't fit (View is among the last on a narrow strip).
    assert!(h.query_by_label(tl!("View")).is_some(), "the » menu lists the tabs left out");
}

#[test]
fn fit_tabs_keeps_the_kept_tabs_and_drops_from_the_end() {
    let tabs = [(40.0, true), (50.0, false), (50.0, false), (50.0, false), (60.0, true)];
    assert_eq!(fit_tabs(&tabs, 250.0, 20.0), [true; 5]);
    // 250 doesn't fit 240 with room for »: the last plain tabs give way, the kept ones stay.
    assert_eq!(fit_tabs(&tabs, 240.0, 20.0), [true, true, true, false, true]);
    // 200 would fit 210, but not with the » button too.
    assert_eq!(fit_tabs(&tabs, 210.0, 20.0), [true, true, false, false, true]);
    assert_eq!(fit_tabs(&tabs, 150.0, 20.0), [true, false, false, false, true]);
    // Nothing but the kept tabs fits: they stay anyway.
    assert_eq!(fit_tabs(&tabs, 10.0, 20.0), [true, false, false, false, true]);
    // Hostile numbers don't panic.
    let _ = fit_tabs(&[(f32::NAN, false), (f32::INFINITY, false)], f32::NAN, 20.0);
}

/// #860: Review › Language (and the status bar) reach every proofing language, not just the
/// short list: Set Proofing Language… opens the Language dialog (French, Set As Default),
/// Language Preferences… opens Options › Language, and French text shows by name, checked.
#[test]
fn language_menu_reaches_every_language() {
    use egui_kittest::kittest::{By, NodeT, Queryable};
    let item = |label: &'static str| By::new().label_contains(label);
    let app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Bonjour")), crate::Services::default());
    let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 600.0)).build_ui_state(|ui, app: &mut WordApp| language_menu(ui, app), app);
    h.run();
    assert!(h.query(item("French (France)")).is_none(), "the short list only, on an English document");
    assert!(!h.get(item("Set Proofing Language…")).accesskit_node().is_disabled(), "never greyed out on a fresh document");
    assert!(!h.get(item("English (United States)")).accesskit_node().is_disabled());
    h.get(item("Set Proofing Language…")).click();
    h.run();
    assert_eq!(h.state().dialog.as_ref().map(crate::dialogs::Dialog::name), Some("language"));
    h.state_mut().dialog = None;
    // French for the whole document: the menu and the status bar name it.
    h.state_mut().run("review.language", json!({"lang": "fr-FR", "default": true})).unwrap();
    h.run();
    assert_eq!(caret_language(h.state()), "French (France)");
    assert!(h.query(item("French (France)")).is_some(), "the current language is listed (only while it is the current one)");
    h.get(item("Language Preferences…")).click();
    h.run();
    assert!(h.state().ui.backstage, "File › Options opened");
    assert_eq!(h.state().ui.options_pane, "language");
    assert_eq!(language_name(Some("de-DE")), "German (Germany)");
}

/// #1281: every short-list entry (the four Englishes, Indonesian…) is picked in the menu:
/// clicking it sets the selection's proofing language, and the entry is then the checked one.
#[test]
fn every_proofing_language_is_picked_from_the_language_menu() {
    use egui_kittest::kittest::{By, NodeT, Queryable};
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Colour")), crate::Services::default());
    app.run("select.all", json!({})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 600.0)).build_ui_state(|ui, app: &mut WordApp| language_menu(ui, app), app);
    h.run();
    for (tag, name) in PROOFING_LANGUAGES {
        h.get(By::new().label_contains(name)).click();
        h.run();
        let st = h.state_mut().session.run("format.state", &json!({})).unwrap();
        assert_eq!(st.get("lang").and_then(Value::as_str), Some(tag), "{name}");
        for (_, other) in PROOFING_LANGUAGES {
            let ticked = h.get(By::new().label_contains(other)).accesskit_node().toggled();
            assert_eq!(ticked == Some(egui::accesskit::Toggled::True), other == name, "{name}: {other} ticked {ticked:?}");
        }
    }
}

#[test]
fn resolve_tab_falls_back_when_contextual_tab_expires() {
    let all = ["Home", "Table Design", "Picture Format"];
    assert_eq!(resolve_tab("Picture Format", &all), "Picture Format");
    assert_eq!(resolve_tab("Picture Format", &["Home"]), "Home");
    assert_eq!(resolve_tab("Table Design", &["Home"]), "Home");
    assert_eq!(resolve_tab("Home", &["Home"]), "Home");
}

/// #2573, #1901: Picture Format › Size's width shows the interface unit and takes a size typed
/// in pixels. It applies once typed (Enter), not while typing, keeping the picture's proportions, as one
/// undo step.
#[test]
fn picture_width_typed_in_pixels_keeps_the_proportions() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.run("file.options", json!({"units": "centimeters"})).unwrap();
    a.run("insert.picture", json!({"data": png_data()})).unwrap();
    a.run("ui.tab", json!({"tab": "Picture Format"})).unwrap();
    let size = |a: &crate::WordApp| wordcraft_engine::cmd::objects::selected(&a.session).and_then(|(_, o)| o.frame().map(|(w, h, _)| (w, h)));
    assert_eq!(size(&a), Some((15.0, 7.5)), "20×10 px at 96 ppi");
    // Wide enough for the whole tab: the Size group is its last.
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(2560.0, 900.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    let shown = h.get_by_role_and_label(Role::SpinButton, "W:").value().unwrap_or_default();
    assert!(shown.ends_with(" cm"), "the interface unit: {shown:?}");
    h.get_by_role_and_label(Role::SpinButton, "W:").click();
    h.run_steps(2);
    // Editing, the field is still a spin button, now showing the bare number to type over.
    let editing = h.get_by_role_and_label(Role::SpinButton, "W:");
    assert!(editing.is_focused() && editing.value().is_some_and(|v| !v.ends_with(" cm")), "a click starts typing");
    editing.type_text("300 px");
    h.run_steps(2);
    assert_eq!(size(h.state()), Some((15.0, 7.5)), "nothing applies while typing");
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    let (w, ht) = size(h.state()).unwrap();
    assert!((w - 225.0).abs() < 0.01 && (ht - 112.5).abs() < 0.01, "300 px = 225 pt, the height follows: {w}×{ht}");
    h.state_mut().run("edit.undo", json!({})).unwrap();
    assert_eq!(size(h.state()), Some((15.0, 7.5)), "one undo step");
    // Esc throws a typed size away.
    h.get_by_role_and_label(Role::SpinButton, "W:").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::SpinButton, "W:").type_text("500 px");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(size(h.state()), Some((15.0, 7.5)), "Esc cancels the typing");
}

/// #4196: Shape Format › Size shows the interface unit, in every unit, and takes a size typed in
/// any unit once typed (Enter, Tab), each side on its own, as one undo step; Esc throws it away.
/// A field focused and left without typing changes nothing, in Picture Format too, where the
/// size it shows is rounded.
#[test]
fn shape_size_fields_use_the_interface_unit() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let size = |a: &crate::WordApp| wordcraft_engine::cmd::objects::selected(&a.session).and_then(|(_, o)| o.frame().map(|(w, h, _)| (w, h)));
    let harness = |units: &str, picture: Option<&str>, wh: Option<(f32, f32)>| {
        let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
        a.run("file.options", json!({"units": units})).unwrap();
        if let Some(data) = picture {
            a.run("insert.picture", json!({"data": data})).unwrap();
        } else {
            a.run("insert.shape", json!({"kind": "rectangle"})).unwrap();
        }
        if let Some((w, h)) = wh {
            a.run("picture.size", json!({"width": w, "height": h, "lockAspect": false})).unwrap();
        }
        a.run("ui.tab", json!({"tab": if picture.is_some() { "Picture Format" } else { "Shape Format" }})).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(2560.0, 900.0)).build_ui_state(
            |ui, app: &mut crate::WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            a,
        );
        h.run_steps(4);
        h
    };
    for (units, suffix) in [("centimeters", " cm"), ("inches", "\""), ("millimeters", " mm"), ("points", " pt"), ("picas", " pi")] {
        let h = harness(units, None, None);
        for side in ["W:", "H:"] {
            let shown = h.get_by_role_and_label(Role::SpinButton, side).value().unwrap_or_default();
            assert!(shown.ends_with(suffix), "{units}, {side} {shown:?}");
        }
    }
    // Sizes the fields show rounded: 100×50 pt is 1.39"×0.69", a 3000×1 pt line's height
    // shows 0.01" (below the fields' 1 pt), a 20×10 px picture is 0.21"×0.1".
    for units in ["inches", "centimeters", "picas"] {
        for (picture, wh) in [(false, Some((100.0, 50.0))), (false, Some((3000.0, 1.0))), (true, None)] {
            let mut h = harness(units, picture.then(png_data).as_deref(), wh);
            let (before, undo) = (size(h.state()), h.state().session.undo_depth());
            assert!(wh.is_none() || before == wh, "showing the tab changes nothing: {before:?}");
            for (side, key) in [("W:", egui::Key::Enter), ("H:", egui::Key::Tab)] {
                h.get_by_role_and_label(Role::SpinButton, side).click();
                h.run_steps(2);
                h.key_press(key);
                h.run_steps(3);
            }
            let after = (size(h.state()), h.state().session.undo_depth());
            assert_eq!(after, (before, undo), "{units}, picture {picture}, {wh:?}: left without typing");
        }
    }
    let mut h = harness("centimeters", None, None);
    let (w0, h0) = size(h.state()).unwrap();
    let undo = h.state().session.undo_depth();
    for (side, typed, key, want) in [("W:", "3 cm", egui::Key::Enter, (85.04, h0)), ("H:", "300 px", egui::Key::Tab, (85.04, 225.0))] {
        let before = size(h.state());
        h.get_by_role_and_label(Role::SpinButton, side).click();
        h.run_steps(2);
        h.get_by_role_and_label(Role::SpinButton, side).type_text(typed);
        h.run_steps(2);
        assert_eq!(size(h.state()), before, "{side}: nothing applies while typing");
        h.key_press(key);
        h.run_steps(2);
        let (w, ht) = size(h.state()).unwrap();
        assert!((w - want.0).abs() < 0.01 && (ht - want.1).abs() < 0.01, "{side} {typed}: {w}×{ht}, want {want:?}");
    }
    assert_eq!(h.state().session.undo_depth(), undo + 2, "one undo step a side");
    h.state_mut().run("edit.undo", json!({})).unwrap();
    h.state_mut().run("edit.undo", json!({})).unwrap();
    assert_eq!(size(h.state()), Some((w0, h0)));
    h.run_steps(2);
    h.get_by_role_and_label(Role::SpinButton, "W:").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::SpinButton, "W:").type_text("10 cm");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(size(h.state()), Some((w0, h0)), "Esc cancels the typing");
    // A size typed at the range's bound applies although the field shows that bound: a 1×1 px
    // picture (0.75 pt, below the fields' 1 pt) typed to 1 pt.
    let img = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 255]));
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let mut h = harness("points", Some(&wordcraft_engine::cmd::insert::base64_encode(&png)), None);
    assert_eq!(size(h.state()), Some((0.75, 0.75)));
    h.get_by_role_and_label(Role::SpinButton, "W:").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::SpinButton, "W:").type_text("1");
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert_eq!(size(h.state()), Some((1.0, 1.0)), "1 pt typed at the bound");
    // A character and Enter in one frame (a slow frame, a paste and Enter) still apply.
    h.get_by_role_and_label(Role::SpinButton, "H:").click();
    h.run_steps(2);
    let enter = egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    h.input_mut().events.extend([egui::Event::Text("2".into()), enter]);
    h.step();
    h.run_steps(2);
    assert_eq!(size(h.state()), Some((2.0, 2.0)), "typed and confirmed in one frame");
}

/// #2573 review: showing Picture Format never resizes a picture whose size is outside the
/// fields' range (a 1×1 px spacer is 0.75 pt): egui clamps such a value by default and reports
/// it as a change.
#[test]
fn picture_format_leaves_a_tiny_picture_alone() {
    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    let img = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 255]));
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    a.run("insert.picture", json!({"data": wordcraft_engine::cmd::insert::base64_encode(&png)})).unwrap();
    a.run("ui.tab", json!({"tab": "Picture Format"})).unwrap();
    let size = |a: &crate::WordApp| wordcraft_engine::cmd::objects::selected(&a.session).and_then(|(_, o)| o.frame().map(|(w, h, _)| (w, h)));
    assert_eq!(size(&a), Some((0.75, 0.75)));
    let undo = a.session.undo_depth();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(2560.0, 900.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(6);
    assert_eq!(size(h.state()), Some((0.75, 0.75)), "shown, not resized");
    assert_eq!(h.state().session.undo_depth(), undo, "no undo step");
}

/// #3242: Align used to run `arrange.align` directly with no `value`, which always centers
/// (`crates/engine/src/cmd/objects.rs`) — there was no way to reach Left or Right from the
/// ribbon short of dragging. Align now opens a menu, like Word's own Align dropdown.
#[test]
fn align_menu_reaches_left_and_right_not_just_center() {
    use egui_kittest::kittest::{By, Queryable};
    let item = |label: &'static str| By::new().label_contains(label);
    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.run("insert.picture", json!({"data": png_data()})).unwrap();
    let frame = |a: &crate::WordApp| wordcraft_engine::cmd::objects::selected(&a.session).and_then(|(_, o)| o.frame().map(|(_, _, f)| (f.wrap, f.x)));
    assert!(matches!(frame(&a), Some((wordcraft_doc::para::Wrap::Inline, _))), "a freshly inserted picture is inline");
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(300.0, 300.0))
        .build_ui_state(|ui, app: &mut crate::WordApp| align_menu(ui, app, None), a);
    h.run();
    h.get(item("Align")).click();
    h.run();
    assert!(h.query(item("Align Left")).is_some(), "Align opens a menu, instead of running arrange.align with no value");
    h.get(item("Align Right")).click();
    h.run();
    let (wrap, right_x) = frame(h.state()).unwrap();
    assert_eq!(wrap, wordcraft_doc::para::Wrap::Square, "aligning floats an inline picture, as arrange.align already does");
    // A positive x alone doesn't pin Right down: Center's x is positive too whenever the
    // picture is narrower than the text column, so Right could silently dispatch Center.
    h.get(item("Align")).click();
    h.run();
    h.get(item("Align Center")).click();
    h.run();
    let center_x = frame(h.state()).unwrap().1;
    h.get(item("Align")).click();
    h.run();
    h.get(item("Align Left")).click();
    h.run();
    let left_x = frame(h.state()).unwrap().1;
    assert!(left_x < center_x && center_x < right_x, "Left, Center and Right each land at a distinct x: {left_x} < {center_x} < {right_x}");
}

/// #2573 review: Shape Format and Chart Design leave sizes outside their fields' ranges alone
/// too (a 0.5 pt high line; a chart narrower than 36 pt), as Picture Format does.
#[test]
fn shape_and_chart_formats_leave_out_of_range_sizes_alone() {
    let size = |a: &crate::WordApp| wordcraft_engine::cmd::objects::selected(&a.session).and_then(|(_, o)| o.frame().map(|(w, h, _)| (w, h)));
    let shown = |a: crate::WordApp| {
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(2560.0, 900.0)).build_ui_state(
            |ui, app: &mut crate::WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            a,
        );
        h.run_steps(6);
        let a = h.state();
        (size(a), a.session.undo_depth())
    };
    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.run("insert.shape", json!({"kind": "rectangle"})).unwrap();
    a.run("picture.size", json!({"width": 3000.0, "height": 1.0, "lockAspect": false})).unwrap();
    a.run("ui.tab", json!({"tab": "Shape Format"})).unwrap();
    let before = (size(&a), a.session.undo_depth());
    assert_eq!(before.0, Some((3000.0, 1.0)));
    assert_eq!(shown(a), before, "Shape Format shown, the shape untouched");

    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.run("insert.chart", json!({"type": "doughnut"})).unwrap();
    a.run("picture.size", json!({"width": 20.0, "height": 2500.0, "lockAspect": false})).unwrap();
    a.run("ui.tab", json!({"tab": "Chart Design"})).unwrap();
    let before = (size(&a), a.session.undo_depth());
    assert_eq!(before.0, Some((20.0, 2500.0)));
    assert_eq!(shown(a), before, "Chart Design shown, the chart untouched");
}

/// A window on a sentence with two words selected, drawn for a few frames.
fn window_with_a_selection() -> egui_kittest::Harness<'static, crate::WordApp> {
    use serde_json::json;
    let mut a = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
    a.ui.language = "en".into();
    a.run("text.insert", json!({"text": "The quick brown fox jumps over the lazy dog"})).unwrap();
    a.run("select.text", json!({"text": "brown fox"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::Vec2::new(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    frames(&mut h);
    h
}

fn frames(h: &mut egui_kittest::Harness<'static, crate::WordApp>) {
    for _ in 0..6 {
        h.step();
    }
}

/// The ribbon's font and size boxes (above the page), left to right.
fn ribbon_boxes(h: &egui_kittest::Harness<'static, crate::WordApp>) -> Vec<egui::Rect> {
    use egui_kittest::kittest::Queryable;
    let top = h.state().canvas.viewport.unwrap().min.y;
    let mut boxes: Vec<egui::Rect> = h.get_all_by_role(egui::accesskit::Role::TextInput).map(|n| n.rect()).filter(|r| r.max.y < top).collect();
    boxes.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
    boxes
}

fn press(h: &mut egui_kittest::Harness<'static, crate::WordApp>, at: egui::Pos2) {
    h.event(egui::Event::PointerMoved(at));
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
    }
    frames(h);
}

/// The Home tab's lists show on the page what the entry under the pointer would do, as the bar
/// over a selection does: a size in the Font Size list, a family in the Font list. The document
/// changes only when the entry is picked.
#[test]
fn hovering_an_entry_of_the_ribbons_font_and_size_lists_previews_it() {
    use egui_kittest::kittest::Queryable;
    use serde_json::json;
    let mut h = window_with_a_selection();
    let doc = h.state().session.doc.clone();
    let boxes = ribbon_boxes(&h);
    let (font_box, size_box) = (boxes[0], boxes[1]);
    // Font Size.
    press(&mut h, egui::pos2(size_box.max.x + 8.0, size_box.center().y));
    let twenty = h.get_all_by_label("20").map(|n| n.rect().center()).find(|p| p.y > size_box.max.y).expect("the list shows 20");
    h.event(egui::Event::PointerMoved(twenty));
    frames(&mut h);
    assert_eq!(h.state().canvas.command_previewed, Some(("format.size".to_string(), json!({"size": 20.0}))));
    assert_ne!(crate::canvas::page_doc(h.state()), &doc, "the page shows the 20 pt text");
    assert_eq!(&h.state().session.doc, &doc, "nothing is applied yet");
    // Off the list: the page is the document's again.
    h.event(egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() });
    h.event(egui::Event::PointerMoved(egui::pos2(720.0, 600.0)));
    frames(&mut h);
    assert_eq!(h.state().canvas.command_previewed, None);
    // Font.
    press(&mut h, egui::pos2(font_box.max.x + 8.0, font_box.center().y));
    let family = h.state_mut().previews.families().into_iter().find(|f| f != "Aptos Display" && f != "Aptos").expect("another family is installed");
    let at = h.get_all_by_label(&family).map(|n| n.rect().center()).find(|p| p.y > font_box.max.y).expect("the list shows the family");
    h.event(egui::Event::PointerMoved(at));
    frames(&mut h);
    assert!(h.state().canvas.command_previewed.as_ref().is_some_and(|(id, _)| id == "format.font"), "{:?}", h.state().canvas.command_previewed);
    assert_eq!(&h.state().session.doc, &doc);
    press(&mut h, at);
    assert_ne!(&h.state().session.doc, &doc, "clicking the family applies it");
}

/// A style in the Home tab's gallery is shown on the page while the pointer is over its tile.
#[test]
fn hovering_a_style_in_the_gallery_previews_it() {
    use egui_kittest::kittest::Queryable;
    let mut h = window_with_a_selection();
    let doc = h.state().session.doc.clone();
    let top = h.state().canvas.viewport.unwrap().min.y;
    let tile = h.get_all_by_label("Heading 1").map(|n| n.rect()).find(|r| r.max.y < top).expect("the gallery shows Heading 1");
    h.event(egui::Event::PointerMoved(tile.center()));
    frames(&mut h);
    let previewed = h.state().canvas.command_previewed.clone();
    assert!(
        previewed.as_ref().is_some_and(|(id, p)| id == "para.style" && p["style"].as_str().is_some_and(|s| s.contains("Heading"))),
        "{previewed:?}"
    );
    assert_ne!(crate::canvas::page_doc(h.state()), &doc, "the page shows the heading");
    assert_eq!(&h.state().session.doc, &doc, "nothing is applied yet");
    h.event(egui::Event::PointerMoved(egui::pos2(720.0, 600.0)));
    frames(&mut h);
    assert_eq!(h.state().canvas.command_previewed, None);
    assert_eq!(crate::canvas::page_doc(h.state()), &doc);
}

/// Insert › Cover Page is a button that opens a dialog of the cover templates in the cover
/// folders: the one-page ones, as tiles; one is picked and Insert puts it in. The button is
/// greyed out once the document has a cover, and on again without one.
#[test]
fn the_cover_page_button_opens_the_templates_and_is_off_once_there_is_a_cover() {
    use egui_kittest::kittest::Queryable;
    let dir = std::env::temp_dir().join(format!("wordku-cover-ui-{}", std::process::id()));
    let own = dir.join("own");
    std::fs::create_dir_all(&own).unwrap();
    wordcraft_engine::io::save_path(&dir.join("Formal.docx"), &wordcraft_doc::Document::from_text("Formal cover\nAuthor")).unwrap();
    wordcraft_engine::io::save_path(&own.join("Mine.docx"), &wordcraft_doc::Document::from_text("My cover")).unwrap();
    let long = (0..150).map(|i| format!("Line {i}")).collect::<Vec<_>>().join("\n");
    wordcraft_engine::io::save_path(&own.join("Report.docx"), &wordcraft_doc::Document::from_text(&long)).unwrap();
    let services = crate::Services { cover_dirs: vec![dir.clone(), own.clone()], ..Default::default() };
    let a = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), services);
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.state_mut().run("ui.tab", json!({"tab": "Insert"})).unwrap();
    h.run_steps(3);
    assert!(crate::widgets::enabled(h.state(), "ui.coverPage"));
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Cover Page").click();
    h.run_steps(3);
    assert_eq!(h.state().dialog.as_ref().map(|d| d.name()), Some("coverPage"));
    // The files are read on a worker; the dialog is open meanwhile.
    for _ in 0..500 {
        h.run_steps(2);
        if crate::dialogs::cover_previews_settled() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    h.run_steps(3);
    assert!(crate::dialogs::cover_previews_settled(), "the previews were drawn");
    // The installed folder's first, then the user's, each under its heading; the two-page file is left out.
    let tile =
        |h: &egui_kittest::Harness<'static, WordApp>, name: &str| h.query_by_role_and_label(egui::accesskit::Role::Button, name).map(|n| n.rect());
    let (formal, mine) = (tile(&h, "Formal").expect("Formal"), tile(&h, "Mine").expect("Mine"));
    assert!(tile(&h, "Report").is_none(), "a file of two pages is no cover");
    let (default, yours) = (h.get_by_label("Default").rect(), h.get_by_label("Yours").rect());
    assert!(
        default.bottom() <= formal.top() + 1.0 && formal.bottom() <= yours.top() + 1.0 && yours.bottom() <= mine.top() + 1.0,
        "{default:?} {formal:?} {yours:?} {mine:?}"
    );
    assert!(h.query_by_label_contains("1 file left out").is_some());
    assert!(h.query_by_label_contains("Reading the cover templates").is_none());
    // It says where both folders are: the installed one, then the user's own.
    let default = h.get_by_label(&format!("Default: {}", dir.display())).rect();
    let yours = h.get_by_label(&format!("Yours: {}", own.display())).rect();
    assert!(h.query_by_label("Cover folders").is_some() && default.bottom() <= yours.top() + 1.0, "{default:?} {yours:?}");
    // Nothing picked: Insert is off. A tile picks; Insert puts the cover in and closes.
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Mine").click();
    h.run_steps(2);
    // The dialog's Insert, not the ribbon tab of that name above it.
    let insert =
        h.get_all_by_role_and_label(egui::accesskit::Role::Button, "Insert").max_by(|a, b| a.rect().top().total_cmp(&b.rect().top())).unwrap();
    insert.click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    assert!(wordcraft_engine::cmd::insert::cover_end(&h.state().session.doc).is_some());
    assert!(h.state().session.doc.plain_text(wordcraft_doc::StoryRef::Body).contains("My cover"));
    assert!(!crate::widgets::enabled(h.state(), "ui.coverPage") && !crate::widgets::enabled(h.state(), "insert.coverPage"));
    assert!(h.state_mut().run("ui.coverPage", json!({})).is_err(), "no dialog for a second cover");
    h.state_mut().run("edit.undo", json!({})).unwrap();
    assert!(crate::widgets::enabled(h.state(), "ui.coverPage"));
}

/// Cover Page › Import… picks a cover template from anywhere and copies it into the user's cover
/// folder: it joins "Yours", picked, ready to insert. A file already there keeps its name (the
/// new one gets a number), and a file that is no cover is refused with the reason.
#[test]
fn cover_page_import_copies_a_template_into_the_users_folder() {
    use egui_kittest::kittest::Queryable;
    let dir = std::env::temp_dir().join(format!("wordku-cover-import-{}", std::process::id()));
    // A run that failed under the same process id may have left its files there.
    let _ = std::fs::remove_dir_all(&dir);
    let (own, elsewhere) = (dir.join("own"), dir.join("elsewhere"));
    std::fs::create_dir_all(&own).unwrap();
    std::fs::create_dir_all(&elsewhere).unwrap();
    let good = elsewhere.join("Proposal.docx");
    wordcraft_engine::io::save_path(&good, &wordcraft_doc::Document::from_text("Proposal cover")).unwrap();
    let long = (0..150).map(|i| format!("Line {i}")).collect::<Vec<_>>().join("\n");
    let two = elsewhere.join("Long.docx");
    wordcraft_engine::io::save_path(&two, &wordcraft_doc::Document::from_text(&long)).unwrap();
    let pick = std::rc::Rc::new(std::cell::RefCell::new(good.to_string_lossy().into_owned()));
    let (picked, asked) = (pick.clone(), std::rc::Rc::new(std::cell::RefCell::new(String::new())));
    let purpose = asked.clone();
    let services = crate::Services {
        cover_dirs: vec![own.clone()],
        pick_open: Some(Box::new(move |what| {
            *purpose.borrow_mut() = what.to_string();
            Some(picked.borrow().clone())
        })),
        ..Default::default()
    };
    let a = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), services);
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.state_mut().run("ui.coverPage", json!({})).unwrap();
    h.run_steps(3);
    let covers = |h: &egui_kittest::Harness<'static, WordApp>| match &h.state().dialog {
        Some(crate::dialogs::Dialog::CoverPage { covers, selected, message, .. }) => {
            (covers.iter().map(|c| c.0.clone()).collect::<Vec<_>>(), *selected, message.clone())
        }
        _ => panic!("the cover dialog"),
    };
    assert!(covers(&h).0.is_empty());
    // Import…, once the files listed so far are read (their tiles are drawn on a worker).
    let import = |h: &mut egui_kittest::Harness<'static, WordApp>| {
        for _ in 0..500 {
            h.run_steps(2);
            if crate::dialogs::cover_previews_settled() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        h.run_steps(2);
        h.get_by_role_and_label(egui::accesskit::Role::Button, "Import…").click();
        h.run_steps(3);
    };
    // Import sits between Insert and Cancel.
    let x = |h: &egui_kittest::Harness<'static, WordApp>, name: &str| {
        h.get_all_by_role_and_label(egui::accesskit::Role::Button, name)
            .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
            .unwrap()
            .rect()
            .center()
            .x
    };
    let (insert, middle, cancel) = (x(&h, "Insert"), x(&h, "Import…"), x(&h, "Cancel"));
    assert!((insert < middle && middle < cancel) || (cancel < middle && middle < insert), "{insert} {middle} {cancel}");
    import(&mut h);
    assert_eq!(asked.borrow().as_str(), "cover", "the file dialog offers cover templates");
    assert_eq!(covers(&h), (vec!["Proposal".to_string()], Some(0), String::new()));
    assert!(own.join("Proposal.docx").is_file() && good.is_file(), "copied, not moved");
    // Again: a copy under a new name; the first is not replaced.
    import(&mut h);
    assert_eq!(covers(&h).0, ["Proposal", "Proposal (2)"]);
    assert!(own.join("Proposal (2).docx").is_file());
    // A file of two pages is refused, and nothing is copied.
    *pick.borrow_mut() = two.to_string_lossy().into_owned();
    import(&mut h);
    let (names, _, message) = covers(&h);
    assert!(names.len() == 2 && message.contains("one page"), "{names:?} {message:?} {:?}", own.join("Long.docx").exists());
    assert!(!own.join("Long.docx").exists());
    // A file from a cover folder itself is not copied onto its own folder.
    *pick.borrow_mut() = own.join("Proposal.docx").to_string_lossy().into_owned();
    import(&mut h);
    assert!(covers(&h).2.contains("already in a cover folder"));
    // The imported one is picked: Insert puts it in.
    h.state_mut().dialog = None;
    h.state_mut().run("ui.coverPage", json!({})).unwrap();
    h.run_steps(2);
    let mut listed = covers(&h).0;
    listed.sort();
    assert_eq!(listed, ["Proposal", "Proposal (2)"], "they are in the folder the next time");
}

/// A click on a shape brings up Shape Format, one on a picture Picture Format; leaving the object
/// goes back to the tab shown before. Another tab chosen while it stays selected is kept, and the
/// caret merely passing a picture in the text changes nothing.
#[test]
fn clicking_a_shape_or_a_picture_brings_up_its_format_tab() {
    let img = image::RgbaImage::from_pixel(60, 40, image::Rgba([10, 20, 30, 255]));
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
    a.ui.language = "en".into();
    a.run("text.insert", json!({"text": "Text before the picture "})).unwrap();
    a.run("insert.picture", json!({"data": wordcraft_engine::cmd::insert::base64_encode(&png)})).unwrap();
    let picture = wordcraft_engine::cmd::objects::selected(&a.session).unwrap().0;
    a.run("select.collapse", json!({"end": true})).unwrap();
    a.run("text.insert", json!({"text": " and after it."})).unwrap();
    a.run("insert.shape", json!({"kind": "rectangle"})).unwrap();
    let shape = wordcraft_engine::cmd::objects::selected(&a.session).unwrap().0;
    let start = a.session.doc.start_of(wordcraft_doc::StoryRef::Body);
    a.session.sel = wordcraft_engine::Selection::caret(start.clone());
    a.ui.tab = "Home".into();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(6);
    assert_eq!(h.state().ui.tab, "Home");
    let click = |h: &mut egui_kittest::Harness<'static, WordApp>, pos: &wordcraft_doc::Pos| {
        let rect = h.state_mut().session.layout().object(pos, 0).expect("laid out").rect;
        let at = crate::frame::to_screen(h.state().canvas.page_rects[0], h.state().canvas.scale, rect).center();
        h.event(egui::Event::PointerMoved(at));
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            h.step();
        }
        h.run_steps(3);
    };
    let leave = |h: &mut egui_kittest::Harness<'static, WordApp>| {
        h.state_mut().session.sel = wordcraft_engine::Selection::caret(start.clone());
        h.run_steps(3);
    };

    click(&mut h, &shape);
    assert_eq!(h.state().ui.tab, "Shape Format", "a click on the shape");
    leave(&mut h);
    assert_eq!(h.state().ui.tab, "Home", "back to the tab shown before");

    click(&mut h, &picture);
    assert_eq!(h.state().ui.tab, "Picture Format", "a click on the picture");
    // Another tab chosen while the picture stays selected is kept, also once it is left.
    h.state_mut().ui.tab = "Insert".into();
    h.run_steps(3);
    assert_eq!(h.state().ui.tab, "Insert");
    leave(&mut h);
    assert_eq!(h.state().ui.tab, "Insert");

    // From one object straight to the other, then away: the tab from before the first.
    click(&mut h, &shape);
    assert_eq!(h.state().ui.tab, "Shape Format");
    click(&mut h, &picture);
    assert_eq!(h.state().ui.tab, "Picture Format");
    leave(&mut h);
    assert_eq!(h.state().ui.tab, "Insert");

    // The caret right after the picture (an arrow key past it) is not a pick.
    let mut after = picture.clone();
    after.off += wordcraft_doc::para::OBJ.len_utf8();
    h.state_mut().session.sel = wordcraft_engine::Selection::caret(after);
    h.run_steps(3);
    assert!(has_picture_selected(&h.state().session), "Picture Format is offered there");
    assert_eq!(h.state().ui.tab, "Insert", "but it is not brought up");
}

/// Help › Video Tutorial opens the owner's YouTube playlist in the user's browser. The button
/// on the Help tab runs `ui.videoTutorial`; `help.videoTutorial` is the same for the command
/// search and the control channel.
#[test]
fn help_video_tutorial_opens_the_playlist_in_the_browser() {
    assert_eq!(crate::VIDEO_TUTORIAL_URL, "https://www.youtube.com/playlist?list=PLd7CRfwocYkk");
    for id in ["ui.videoTutorial", "help.videoTutorial"] {
        let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
        assert!(a.canvas.open_url.is_none());
        a.run(id, json!({})).unwrap();
        assert_eq!(a.canvas.open_url.as_deref(), Some(crate::VIDEO_TUTORIAL_URL), "{id}");
    }
}

/// Shape Format › Shapes offers the connectors too, as Insert › Shapes does: a flowchart's lines
/// are drawn without leaving the tab.
#[test]
fn shape_format_shapes_menu_offers_the_connectors() {
    use egui_kittest::kittest::Queryable;
    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.ui.language = "en".into();
    a.run("insert.shape", json!({"kind": "rectangle"})).unwrap();
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1300.0, 700.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::shape::shape_format(app, ui), a);
    h.run_steps(2);
    assert!(h.query_by_label_contains("Elbow Arrow Connector").is_none());
    h.get_by_label("Shapes").click();
    h.run_steps(3);
    for name in
        ["Straight Connector", "Straight Arrow Connector", "Elbow Connector", "Elbow Arrow Connector", "Curved Connector", "Curved Arrow Connector"]
    {
        assert!(h.query_all_by_label_contains(name).next().is_some(), "{name} is in Shape Format › Shapes");
    }
}

/// The Format Shape pane has a Line section under Fill: no line or a solid one, its colour, width,
/// dash and cap, and for a line or connector its arrowheads; then the effects.
#[test]
fn format_shape_pane_sets_the_line() {
    use egui_kittest::kittest::Queryable;
    let stroke_of = |a: &WordApp| match wordcraft_engine::cmd::objects::selected(&a.session).unwrap().1 {
        wordcraft_doc::para::InlineObject::Shape { stroke, extra, .. } => (stroke, extra),
        o => panic!("{o:?}"),
    };
    let build = |a: WordApp| {
        egui_kittest::Harness::builder()
            .with_size(vec2(320.0, 900.0))
            .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
            .build_ui_state(|ui, app: &mut WordApp| crate::format_shape::pane(app, ui), a)
    };
    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.ui.language = "en".into();
    a.run("insert.shape", json!({"kind": "rectangle"})).unwrap();
    assert!(stroke_of(&a).0.is_some());
    let mut h = build(a);
    h.run_steps(2);
    for label in ["Fill", "Line", "Width", "Dash type", "Cap type", "Effects", "Shadow", "Glow size", "Soft edges"] {
        assert!(h.query_all_by_label(label).next().is_some(), "{label} is in the pane");
    }
    assert!(h.query_by_label("End arrow").is_none(), "a closed shape has no arrowheads");
    h.get_by_label("No line").click();
    h.run_steps(3);
    assert_eq!(stroke_of(h.state()).0, None);
    assert!(h.query_by_label("Dash type").is_none(), "nothing to set on no line");
    h.get_by_label("Solid line").click();
    h.run_steps(3);
    assert!(stroke_of(h.state()).0.is_some());
    // Dash type › Long Dash.
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Dash type").click();
    h.run_steps(3);
    h.get_by_label("Long Dash").click();
    h.run_steps(3);
    assert_eq!(stroke_of(h.state()).1.dash, wordcraft_doc::line_dash::LineDash::LongDash);

    // A connector: its arrowheads.
    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.ui.language = "en".into();
    a.run("insert.shape", json!({"kind": "straightConnector", "x": 100, "y": 100, "x1": 200, "y1": 100, "page": 0})).unwrap();
    assert!(!stroke_of(&a).1.arrow_end);
    let mut h = build(a);
    h.run_steps(2);
    assert!(h.query_by_label("End arrow size").is_none(), "no size without an arrowhead");
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "End arrow").click();
    h.run_steps(3);
    for kind in ["Open Arrow", "Stealth Arrow", "Diamond Arrow", "Oval Arrow"] {
        assert!(h.query_all_by_label(kind).next().is_some(), "{kind} is offered");
    }
    h.get_by_label("Diamond Arrow").click();
    h.run_steps(3);
    let extra = stroke_of(h.state()).1;
    assert!(extra.arrow_end && !extra.arrow_start);
    assert_eq!(extra.end_style.kind, wordcraft_doc::connector::ArrowKind::Diamond);
    assert!(h.query_all_by_label("End arrow size").next().is_some());
}

/// Canvas › Electrical Engineering › Symbols lists every electrical symbol once, by a code the
/// engine knows, under a name; a click on a tile picks the symbol up to be placed.
#[test]
fn electrical_symbols_gallery_offers_every_symbol() {
    use egui_kittest::kittest::Queryable;
    use wordcraft_doc::connector::SymbolKind;
    let listed: Vec<&str> = super::canvas::ELECTRICAL_GROUPS.iter().flat_map(|(_, list)| list.iter()).map(|(code, _)| *code).collect();
    let known: Vec<&str> = SymbolKind::ALL.iter().filter(|k| k.is_electrical()).map(|k| k.code()).collect();
    assert_eq!(listed, known, "the gallery and the engine's electrical symbols");
    let mut names: Vec<&str> = super::canvas::ELECTRICAL_GROUPS.iter().flat_map(|(_, list)| list.iter()).map(|(_, name)| *name).collect();
    names.sort_unstable();
    let count = names.len();
    names.dedup();
    assert_eq!(names.len(), count, "no two symbols share a name");
    // None of them is in the civil gallery.
    assert!(super::canvas::SYMBOL_GROUPS.iter().flat_map(|(_, list)| list.iter()).all(|(code, _)| !code.starts_with("elec.")));

    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.ui.language = "en".into();
    a.run("insert.canvasBlock", json!({})).unwrap();
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1500.0, 800.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::canvas::canvas(app, ui), a);
    h.run_steps(2);
    assert!(h.query_by_label("Zener Diode").is_none());
    assert!(h.query_by_label("Civil Engineering Symbols").is_some(), "the civil gallery stays");
    h.get_by_label("Electrical Engineering Symbols").click();
    h.run_steps(3);
    for name in ["Resistor", "Polarized Capacitor", "Circuit Breaker", "Zener Diode", "NPN Transistor", "Voltmeter", "Socket Outlet", "Junction"] {
        assert!(h.query_by_label(name).is_some(), "{name} is in the gallery");
    }
    assert!(h.query_by_label("Roller").is_none(), "the civil symbols are in their own gallery");
    h.get_by_label("Zener Diode").click();
    h.run_steps(2);
    assert_eq!(h.state().canvas.shape_tool.as_ref().map(|t| t.kind.as_str()), Some("symbol:elec.zener"));
}
