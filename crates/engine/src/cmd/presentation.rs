//! `presentation.create`: a PowerPoint file (.pptx), or a PDF, made from a list of slides. It has nothing
//! to do with the open document, which it neither reads nor changes; what goes where on a slide
//! is [`wordcraft_formats::pptx`]'s to decide.

use serde_json::{Value, json};
use wordcraft_formats::pptx::{self, Deck, MAX_LEVEL, Point, Slide};

use crate::{CmdError, CommandSpec, p};

/// The command's id, for the AI Agent pane, which keeps the file itself.
pub const CREATE: &str = "presentation.create";
/// The files [`text`] reads.
pub const EXTENSIONS: [&str; 6] = ["pptx", "pptm", "ppsx", "ppsm", "potx", "potm"];

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CREATE, "Create Presentation", "AI Agent", |_, v| {
            let path = p::req_str(v, "path")?;
            let pdf = path.to_ascii_lowercase().ends_with(".pdf");
            let path = if pdf || path.to_ascii_lowercase().ends_with(".pptx") { path.to_string() } else { format!("{path}.pptx") };
            // Refused before the work, as every write outside the folders automation may use is.
            crate::file_access::check_write(&path).map_err(CmdError::Failed)?;
            let (bytes, slides) = if pdf {
                let drawn = slides(v)?;
                (drawn.pdf().map_err(CmdError::Failed)?, drawn.len())
            } else {
                create(v)?
            };
            crate::io::write_file(&path, &bytes).map_err(CmdError::Failed)?;
            Ok(json!({"path": path, "slides": slides}))
        })
        .params(
            r#"{"title": string (the cover's), "subtitle"?: string, "slides": [{"title": string, "points"?: [string | {"text": string, "level"?: 0 | 1 | 2}], "table"?: [[cell, …], …] (first row: the header; at most 10 columns), "notes"?: string (speaker notes)}], "path": string (.pptx, or .pdf for a PDF of the same slides; leave it out in the AI Agent pane, where the user is given the file to save)} → {"path", "slides": n}: a file with a cover and these slides, in one theme. The cover is made from title and subtitle: do not list it. Content too long for a slide goes on on another, so 3 to 6 short points read best. The open document is not changed"#,
        )
        .pure(),
    ]
}

/// The presentation `v` describes, as a .pptx's bytes, and how many slides it has.
pub fn create(v: &Value) -> Result<(Vec<u8>, usize), CmdError> {
    pptx::write(&deck(v)?).map_err(CmdError::Params)
}

/// The slides of the presentation `v` describes, drawn.
pub fn slides(v: &Value) -> Result<crate::slides::Slides, CmdError> {
    crate::slides::Slides::of(&deck(v)?).map_err(CmdError::Params)
}

/// The text of a presentation file (one of [`EXTENSIONS`]), as Markdown.
pub fn text(bytes: &[u8]) -> Result<String, String> {
    pptx::read_text(bytes)
}

fn bad(what: String) -> CmdError {
    CmdError::Params(what)
}

/// A list of `v`'s, empty when it is left out; anything else is said to be wrong, so that
/// content given in another shape is not dropped without a word.
fn list<'a>(v: &'a Value, key: &str, at: &str) -> Result<&'a [Value], CmdError> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(a)) => Ok(a),
        Some(_) => Err(bad(format!("{at}`{key}` must be a list"))),
    }
}

fn string(v: &Value, key: &str, at: &str) -> Result<String, CmdError> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(s)) => Ok(s.clone()),
        Some(_) => Err(bad(format!("{at}`{key}` must be text"))),
    }
}

/// The deck `v` describes. How much of each there may be is checked by [`pptx::write`]; the
/// lists are cut one past what it takes, so an endless one costs nothing and is still refused.
fn deck(v: &Value) -> Result<Deck, CmdError> {
    let mut slides = Vec::new();
    for (i, s) in list(v, "slides", "")?.iter().take(pptx::MAX_SLIDES + 1).enumerate() {
        let at = format!("slide {}: ", i + 1);
        if !s.is_object() {
            return Err(bad(format!("{at}must be an object with a `title`")));
        }
        let mut points = Vec::new();
        for point in list(s, "points", &at)?.iter().take(pptx::MAX_POINTS + 1) {
            points.push(match point {
                Value::String(text) => Point { text: text.clone(), level: 0 },
                Value::Object(_) => Point {
                    text: string(point, "text", &at)?,
                    level: p::u64(point, "level").and_then(|l| u8::try_from(l).ok()).unwrap_or(0).min(MAX_LEVEL),
                },
                _ => return Err(bad(format!("{at}a point must be text or {{\"text\", \"level\"}}"))),
            });
        }
        // An empty point would be a bullet with nothing after it.
        points.retain(|p| !p.text.trim().is_empty());
        let mut table = Vec::new();
        for row in list(s, "table", &at)?.iter().take(pptx::MAX_ROWS + 1) {
            let Some(cells) = row.as_array() else {
                return Err(bad(format!("{at}`table` must be a list of rows, each a list of cells")));
            };
            let cells = cells.iter().take(pptx::MAX_COLS + 1).map(|c| match c {
                Value::String(s) => Ok(s.clone()),
                Value::Null => Ok(String::new()),
                Value::Number(_) | Value::Bool(_) => Ok(c.to_string()),
                _ => Err(bad(format!("{at}a table cell must be text or a number"))),
            });
            table.push(cells.collect::<Result<Vec<_>, _>>()?);
        }
        slides.push(Slide { title: string(s, "title", &at)?, points, table, notes: string(s, "notes", &at)? });
    }
    Ok(Deck { title: string(v, "title", "")?, subtitle: string(v, "subtitle", "")?, slides })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Session;

    /// The command writes the file it is asked for and leaves the document alone.
    #[test]
    fn a_presentation_is_written_and_the_document_is_not_changed() {
        let dir = std::env::temp_dir().join(format!("wordku-presentation-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Session::new(wordcraft_doc::Document::from_text("Body"));
        let mark = s.undo_mark();
        let r = s
            .run(
                CREATE,
                &json!({"title": "Laporan", "subtitle": "2025", "path": dir.join("laporan").to_string_lossy(), "slides": [
                    {"title": "Satu", "points": ["a", {"text": "b", "level": 1}, " "], "notes": "ucapkan"},
                    {"title": "Dua", "table": [["Nama", "Nilai"], ["x", 1.5], [null, true]]}
                ]}),
            )
            .unwrap();
        assert_eq!(r["slides"], 3);
        let path = r["path"].as_str().unwrap();
        assert!(path.ends_with("laporan.pptx"), "{path}");
        let said = text(&std::fs::read(path).unwrap()).unwrap();
        for part in ["## Slide 1: Laporan", "- a\n  - b\n", "Speaker notes:\n\nucapkan", "| x | 1.5 |\n|  | true |"] {
            assert!(said.contains(part), "{part:?} is not in {said}");
        }
        assert_eq!((s.undo_mark(), s.doc.plain_text(wordcraft_doc::StoryRef::Body).trim()), (mark, "Body"));
        // The same slides as a PDF.
        let r =
            s.run(CREATE, &json!({"title": "Laporan", "path": dir.join("laporan.PDF").to_string_lossy(), "slides": [{"title": "Satu"}]})).unwrap();
        assert_eq!(r["slides"], 2);
        assert!(std::fs::read(r["path"].as_str().unwrap()).unwrap().starts_with(b"%PDF-"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// What is wrong is said, and nothing is dropped without a word.
    #[test]
    fn what_is_wrong_with_a_deck_is_said() {
        let fails = |v: Value| create(&v).unwrap_err().to_string();
        assert!(fails(json!({})).contains("no title"));
        assert!(fails(json!({"title": "x"})).contains("no slides"));
        assert!(fails(json!({"title": 5, "slides": []})).contains("`title` must be text"));
        assert!(fails(json!({"title": "x", "slides": "one"})).contains("`slides` must be a list"));
        assert!(fails(json!({"title": "x", "slides": ["one"]})).contains("slide 1: must be an object"));
        assert!(fails(json!({"title": "x", "slides": [{"title": "a", "points": "b"}]})).contains("slide 1: `points` must be a list"));
        assert!(fails(json!({"title": "x", "slides": [{"title": "a", "points": [1]}]})).contains("slide 1: a point"));
        assert!(fails(json!({"title": "x", "slides": [{"title": "a", "table": ["b"]}]})).contains("list of rows"));
        assert!(fails(json!({"title": "x", "slides": [{"title": "a", "table": [[{}]]}]})).contains("table cell"));
        let endless = vec![json!({"title": "a"}); 5000];
        assert!(fails(json!({"title": "x", "slides": endless})).contains("at most 100"));
    }

    /// Without a path there is nowhere to write to, and outside the automation's folder it may not.
    #[test]
    fn a_path_is_needed_and_kept_to() {
        let mut s = Session::new(wordcraft_doc::Document::from_text(""));
        let deck = json!({"title": "x", "slides": [{"title": "a"}]});
        assert!(s.run(CREATE, &deck).unwrap_err().to_string().contains("path"));
        let base = std::env::temp_dir().join(format!("wordku-presentation-roots-{}", std::process::id()));
        std::fs::create_dir_all(base.join("out")).unwrap();
        let roots = crate::file_access::AutomationRoots::new(None, Some(&base.join("out"))).unwrap();
        let mut write = |name: &str| {
            let mut v = deck.clone();
            v["path"] = json!(base.join(name).to_string_lossy());
            crate::file_access::confine(roots.as_ref(), || s.run(CREATE, &v))
        };
        assert!(write("out/a.pptx").is_ok());
        assert!(write("b.pptx").unwrap_err().to_string().contains("outside the write root"));
        assert!(!base.join("b.pptx").exists());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
