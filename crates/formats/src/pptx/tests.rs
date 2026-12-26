use std::io::Read as _;

use super::fit::{ACROSS, BODY_HIGH, BODY_TOP, Page, lines, pages};
use super::*;

fn point(text: &str, level: u8) -> Point {
    Point { text: text.into(), level }
}

fn rows(rows: &[&[&str]]) -> Vec<Vec<String>> {
    rows.iter().map(|r| r.iter().map(|c| (*c).to_string()).collect()).collect()
}

fn deck() -> Deck {
    Deck {
        title: "Laporan Kesehatan 2025".into(),
        subtitle: "Kabupaten Tirta Kencana".into(),
        slides: vec![
            Slide {
                title: "Stunting & imunisasi".into(),
                points: vec![point("Stunting turun < 19%", 0), point("Target 18,0%", 1)],
                table: rows(&[&["Puskesmas", "Prevalensi (%)"], &["Pesisir Utara", "26,0"], &["A|B"]]),
                notes: "Jelaskan selisih target.\nBaris kedua.".into(),
            },
            Slide { title: "Penutup".into(), points: vec![point("Terima kasih", 0)], ..Slide::default() },
        ],
    }
}

fn parts(bytes: &[u8]) -> std::collections::BTreeMap<String, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut f = zip.by_index(i).unwrap();
            let mut text = String::new();
            f.read_to_string(&mut text).unwrap();
            (f.name().unwrap().into_owned(), text)
        })
        .collect()
}

/// What is written reads back: every title, point, cell and note, in order.
#[test]
fn a_deck_reads_back_as_text() {
    let (bytes, count) = write(&deck()).unwrap();
    assert_eq!(count, 3);
    assert_eq!(
        read_text(&bytes).unwrap(),
        "## Slide 1: Laporan Kesehatan 2025\n\n- Kabupaten Tirta Kencana\n\n\
         ## Slide 2: Stunting & imunisasi\n\n- Stunting turun < 19%\n  - Target 18,0%\n\n\
         | Puskesmas | Prevalensi (%) |\n| --- | --- |\n| Pesisir Utara | 26,0 |\n| A\\|B |  |\n\n\n\
         Speaker notes:\n\nJelaskan selisih target.\nBaris kedua.\n\n\
         ## Slide 3: Penutup\n\n- Terima kasih\n\n"
    );
}

/// The package holds together: every part is well formed and has its content type, and every
/// relationship leads to a part that is there. A presentation program refuses, or offers to
/// repair, a file where one does not.
#[test]
fn every_part_is_well_formed_typed_and_reached() {
    let (bytes, _) = write(&deck()).unwrap();
    let parts = parts(&bytes);
    let types = &parts["[Content_Types].xml"];
    for (name, xml) in &parts {
        let mut reader = quick_xml::Reader::from_str(xml);
        loop {
            match reader.read_event() {
                Ok(quick_xml::events::Event::Eof) => break,
                Ok(_) => {}
                Err(e) => panic!("{name}: {e}"),
            }
        }
        if name.ends_with(".rels") {
            let folder = name.split("_rels/").next().unwrap();
            for target in xml.split("Target=\"").skip(1).map(|t| t.split('"').next().unwrap()) {
                let mut at: Vec<&str> = folder.split('/').filter(|s| !s.is_empty()).collect();
                for step in target.split('/') {
                    if step == ".." {
                        at.pop();
                    } else {
                        at.push(step)
                    }
                }
                assert!(parts.contains_key(&at.join("/")), "{name} leads to {target}");
            }
        } else if name != "[Content_Types].xml" {
            assert!(types.contains(&format!("PartName=\"/{name}\"")), "{name} has no type");
        }
    }
    // The colours another drawing of the slides takes are the file's.
    for (part, colour) in
        [("ppt/slideMasters/slideMaster1.xml", colour::QUIET), ("ppt/slides/slide2.xml", colour::RULE), ("ppt/theme/theme1.xml", colour::BULLET)]
    {
        assert!(parts[part].contains(&colour::hex(colour)), "{part}");
    }
    // The notes are on the slide that has them, and only there.
    assert!(parts.contains_key("ppt/notesSlides/notesSlide2.xml") && !parts.contains_key("ppt/notesSlides/notesSlide3.xml"));
}

/// Characters XML 1.0 cannot hold, and markup in the text, do not break the file.
#[test]
fn awkward_text_is_written_as_text() {
    let mut d = deck();
    d.title = "A\u{0}\u{1}B</a:t>\u{fffe} \"q\"\nC".into();
    let (bytes, _) = write(&d).unwrap();
    assert!(read_text(&bytes).unwrap().starts_with("## Slide 1: AB</a:t> \"q\" C\n"));
}

fn bottom(page: &Page) -> f32 {
    page.table.as_ref().map_or(BODY_TOP + page.points_high, |t| t.top + t.rows.iter().map(|(h, _)| h).sum::<f32>())
}

/// Content that fits stays on one slide, smaller when it must be; more goes on over further
/// slides, all of it, in order, with a table's header on each, and nothing runs off a slide.
#[test]
fn long_content_goes_on_over_more_slides() {
    let few = Slide { title: "T".into(), points: vec![point("one", 0); 5], ..Slide::default() };
    let set = pages(&few).unwrap();
    assert_eq!((set.len(), set[0].point_size, set[0].title.as_str()), (1, 22.0, "T"));

    let more = Slide { points: vec![point("one", 0); 12], ..few.clone() };
    let set = pages(&more).unwrap();
    assert_eq!(set.len(), 1);
    assert!(set[0].point_size < 22.0);

    let long = "kata panjang ".repeat(20);
    let many = Slide {
        points: (0..30).map(|i| point(&format!("{i} {long}"), (i % 3) as u8)).collect(),
        table: std::iter::once(rows(&[&["No", "Nama"]]).remove(0)).chain((0..50).map(|i| vec![i.to_string(), "x".into()])).collect(),
        notes: "say".into(),
        ..few
    };
    let set = pages(&many).unwrap();
    assert!(set.len() > 3);
    let points: Vec<&Point> = set.iter().flat_map(|p| &p.points).collect();
    assert_eq!(points, many.points.iter().collect::<Vec<_>>());
    let body: Vec<&Vec<String>> = set.iter().filter_map(|p| p.table.as_ref()).flat_map(|t| t.rows.iter().skip(1).map(|(_, r)| r)).collect();
    assert_eq!(body, many.table.iter().skip(1).collect::<Vec<_>>());
    for (i, page) in set.iter().enumerate() {
        assert!(bottom(page) <= BODY_TOP + BODY_HIGH + 0.01, "slide {i} ends at {}", bottom(page));
        assert_eq!(page.title, format!("T ({}/{})", i + 1, set.len()));
        assert_eq!(page.notes.is_empty(), i > 0);
        if let Some(t) = &page.table {
            assert_eq!(t.rows[0].1, ["No", "Nama"]);
            assert_eq!(t.numbers, [true, false]);
            assert!((t.widths.iter().sum::<f32>() - ACROSS).abs() < 0.1);
        }
    }
}

#[test]
fn lines_are_counted_by_words() {
    assert!((lines("", 20.0, 100.0) - 1.0).abs() < f32::EPSILON);
    assert!((lines("aaaa aaaa", 20.0, 100.0) - 1.0).abs() < f32::EPSILON);
    assert!((lines("aaaa aaaa aaaa", 20.0, 100.0) - 2.0).abs() < f32::EPSILON);
    // One word longer than the line is broken.
    assert!((lines(&"a".repeat(20), 20.0, 100.0) - 3.0).abs() < f32::EPSILON);
}

/// The largest deck that is let through can be written, with nothing off a slide; past any
/// limit the error says where and how much.
#[test]
fn limits_are_said() {
    let full = Slide {
        title: "W".repeat(MAX_TITLE),
        points: vec![point(&"W".repeat(MAX_POINT), 2); MAX_POINTS],
        table: vec![vec!["i".repeat(MAX_CELL); 2]; MAX_ROWS],
        notes: "n\n".repeat(MAX_NOTES / 2),
    };
    for page in pages(&full).unwrap() {
        assert!(bottom(&page) <= BODY_TOP + BODY_HIGH + 0.01, "{}", bottom(&page));
    }
    let mut d = deck();
    d.slides = vec![full; 2];
    write(&d).unwrap();

    let fails = |change: &dyn Fn(&mut Deck)| {
        let mut d = deck();
        change(&mut d);
        write(&d).unwrap_err()
    };
    assert_eq!(fails(&|d| d.title = " ".into()), "the presentation has no title");
    assert_eq!(fails(&|d| d.slides.clear()), "the presentation has no slides");
    assert_eq!(fails(&|d| d.slides[1].title.clear()), "slide 2 has no title");
    assert!(fails(&|d| d.slides[1].title = "x".repeat(MAX_TITLE + 1)).contains("slide 2: the title has 121"));
    assert!(fails(&|d| d.slides[0].points[1].text = "x".repeat(MAX_POINT + 1)).contains("slide 1: point 2 has 601"));
    assert!(fails(&|d| d.slides[0].table[1] = vec![String::new(); MAX_COLS + 1]).contains("columns of table row 2: 11"));
    assert!(fails(&|d| d.slides = vec![Slide { title: "x".into(), ..Slide::default() }; MAX_SLIDES + 1]).contains("at most 100"));
    // A row no slide can hold.
    assert!(fails(&|d| d.slides[0].table = vec![vec!["W ".repeat(MAX_CELL / 2); MAX_COLS]; 2]).contains("table row 2 is too tall"));
}

/// Files that are not presentations are errors, and a damaged one gives what it still has.
#[test]
fn hostile_files_never_panic() {
    assert!(read_text(b"").is_err());
    assert!(read_text(b"PK\x03\x04junk").is_err());
    let bomb = wordcraft_doc::zip_guard::zip64_entry_count_sample(crate::MAX_ZIP_ENTRIES + 1);
    assert!(read_text(&bomb).is_err());
    let (bytes, _) = write(&deck()).unwrap();
    for cut in (0..bytes.len()).step_by(97) {
        let _ = read_text(&bytes[..cut]);
        let mut bent = bytes.clone();
        bent[cut] ^= 0x55;
        let _ = read_text(&bent);
    }
}
