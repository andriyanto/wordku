//! The text of a presentation, as Markdown: each slide's title, points, tables and notes.
//!
//! The file is hostile: entries are inflated up to a cap (one, and all together), the slides and
//! the text kept are capped, and nothing recurses.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{Cursor, Read as _};

use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};

/// The largest part inflated, and the most in all.
const MAX_PART: u64 = 16 << 20;
const MAX_ALL: u64 = 128 << 20;
/// The most slides read, and the most text kept (bytes).
const MAX_READ_SLIDES: usize = 2_000;
const MAX_TEXT: usize = 4 << 20;

struct Package<'a> {
    zip: zip::ZipArchive<Cursor<&'a [u8]>>,
    left: u64,
}

impl Package<'_> {
    fn part(&mut self, name: &str) -> Result<Vec<u8>, String> {
        let file = self.zip.by_name(name).map_err(|_| format!("{name} is missing"))?;
        let most = MAX_PART.min(self.left);
        let mut out = Vec::new();
        file.take(most.saturating_add(1)).read_to_end(&mut out).map_err(|e| format!("{name}: {e}"))?;
        let len = out.len() as u64;
        if len > most {
            return Err(format!("{name} is too large"));
        }
        self.left = self.left.saturating_sub(len);
        Ok(out)
    }

    /// The parts `name` points to: id → (the last word of the kind, the part's name).
    fn links(&mut self, name: &str) -> HashMap<String, (String, String)> {
        let (folder, file) = name.rsplit_once('/').unwrap_or(("", name));
        let Ok(xml) = self.part(&format!("{folder}/_rels/{file}.rels")) else { return HashMap::new() };
        let mut out = HashMap::new();
        events(&xml, &mut |e| {
            if let Ev::Open(b"Relationship", tag) = e
                && let (Some(id), Some(kind), Some(target)) = (attr(tag, b"Id"), attr(tag, b"Type"), attr(tag, b"Target"))
            {
                let kind = kind.rsplit('/').next().unwrap_or_default().to_string();
                out.insert(id, (kind, resolve(folder, &target)));
            }
        });
        out
    }
}

/// `target` as a part's name, from a part in `folder`.
fn resolve(folder: &str, target: &str) -> String {
    let mut at: Vec<&str> = if target.starts_with('/') { Vec::new() } else { folder.split('/').collect() };
    for step in target.split('/') {
        match step {
            "" | "." => {}
            ".." => {
                at.pop();
            }
            step => at.push(step),
        }
    }
    at.join("/")
}

enum Ev<'e, 'x> {
    /// An element's local name and its tag.
    Open(&'e [u8], &'e BytesStart<'x>),
    Close(&'e [u8]),
    Text(String),
}

/// What is in `xml`, one thing after another; a broken end just ends it.
fn events(xml: &[u8], f: &mut dyn FnMut(Ev<'_, '_>)) {
    let mut reader = quick_xml::Reader::from_reader(xml);
    reader.config_mut().check_end_names = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => f(Ev::Open(e.local_name().as_ref(), &e)),
            Ok(Event::Empty(e)) => {
                f(Ev::Open(e.local_name().as_ref(), &e));
                f(Ev::Close(e.local_name().as_ref()));
            }
            Ok(Event::End(e)) => f(Ev::Close(e.local_name().as_ref())),
            Ok(Event::Text(t)) => f(Ev::Text(t.decode().map(|c| c.into_owned()).unwrap_or_default())),
            Ok(Event::CData(t)) => f(Ev::Text(String::from_utf8_lossy(&t).into_owned())),
            Ok(Event::GeneralRef(g)) => f(Ev::Text(match &g[..] {
                b"amp" => "&".to_string(),
                b"lt" => "<".to_string(),
                b"gt" => ">".to_string(),
                b"quot" => "\"".to_string(),
                b"apos" => "'".to_string(),
                _ => g.resolve_char_ref().ok().flatten().map(|c| c.to_string()).unwrap_or_default(),
            })),
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => {}
        }
    }
}

/// An attribute's value, by its whole name (`id` and `r:id` are both on a slide's entry).
fn attr(e: &BytesStart<'_>, name: &[u8]) -> Option<String> {
    let found = e.attributes().with_checks(false).flatten().take(64).find(|a| a.key.as_ref() == name)?;
    Some(
        found
            .normalized_value(XmlVersion::Explicit1_0)
            .map(|c| c.into_owned())
            .unwrap_or_else(|_| String::from_utf8_lossy(&found.value).into_owned()),
    )
}

/// A page's text: its title, and its points and tables in the order they are written.
fn page_text(xml: &[u8], notes: bool) -> (String, String) {
    let (mut title, mut body) = (String::new(), String::new());
    // The placeholder being read, the paragraph, and whether a run's text is.
    let (mut holder, mut line, mut level, mut in_text) = (String::new(), String::new(), 0_usize, false);
    // The table's row, and how many rows were written.
    let (mut row, mut cell, mut rows): (Option<Vec<String>>, String, usize) = (None, String::new(), 0);
    // The drawing a program that does not know the newer one shows: the same text again.
    let mut skipping = 0_usize;
    events(xml, &mut |e| match e {
        Ev::Open(b"Fallback", _) => skipping += 1,
        Ev::Close(b"Fallback") => skipping = skipping.saturating_sub(1),
        _ if skipping > 0 || title.len() + body.len() + line.len() + cell.len() > MAX_TEXT => {}
        Ev::Open(b"sp", _) => holder.clear(),
        Ev::Open(b"ph", tag) => holder = attr(tag, b"type").unwrap_or_else(|| "obj".into()),
        Ev::Open(b"tbl", _) => rows = 0,
        Ev::Open(b"tr", _) => row = Some(Vec::new()),
        Ev::Open(b"pPr", tag) => level = attr(tag, b"lvl").and_then(|l| l.parse().ok()).unwrap_or(0).min(8),
        Ev::Open(b"p", _) => {
            line.clear();
            level = 0;
        }
        Ev::Open(b"br", _) => line.push(' '),
        Ev::Open(b"t", _) => in_text = true,
        Ev::Close(b"t") => in_text = false,
        Ev::Text(t) if in_text => line.push_str(&t),
        Ev::Close(b"p") => {
            let text = line.trim();
            // A page's number, date and footer say nothing of what is on it.
            let furniture = matches!(holder.as_str(), "sldNum" | "dt" | "ftr" | "hdr" | "sldImg");
            if text.is_empty() || (row.is_none() && furniture) {
            } else if row.is_some() {
                if !cell.is_empty() {
                    cell.push(' ');
                }
                cell.push_str(&text.replace('|', "\\|"));
            } else if matches!(holder.as_str(), "title" | "ctrTitle") {
                if !title.is_empty() {
                    title.push(' ');
                }
                title.push_str(text);
            } else if notes {
                let _ = writeln!(body, "{text}");
            } else {
                let _ = writeln!(body, "{}- {text}", "  ".repeat(level));
            }
            line.clear();
        }
        Ev::Close(b"tc") => {
            let done = std::mem::take(&mut cell);
            if let Some(row) = &mut row {
                row.push(done);
            }
        }
        Ev::Close(b"tr") => {
            if let Some(cells) = row.take() {
                if rows == 0 {
                    body.push('\n');
                }
                let _ = writeln!(body, "| {} |", cells.join(" | "));
                if rows == 0 {
                    let _ = writeln!(body, "|{}", " --- |".repeat(cells.len()));
                }
                rows += 1;
            }
        }
        Ev::Close(b"tbl") => {
            holder.clear();
            body.push('\n');
        }
        _ => {}
    });
    (title, body)
}

/// The text of the presentation in `bytes` (`.pptx` and its kin), slide by slide.
pub fn read_text(bytes: &[u8]) -> Result<String, String> {
    wordcraft_doc::zip_guard::check(bytes, crate::MAX_ZIP_ENTRIES)?;
    let zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("not a valid presentation ({e})"))?;
    let mut package = Package { zip, left: MAX_ALL };
    let main = "ppt/presentation.xml";
    let xml = package.part(main).map_err(|e| format!("not a valid presentation ({e})"))?;
    let links = package.links(main);
    let mut order = Vec::new();
    events(&xml, &mut |e| {
        if let Ev::Open(b"sldId", tag) = e
            && order.len() < MAX_READ_SLIDES
            && let Some((_, part)) = attr(tag, b"r:id").and_then(|id| links.get(&id))
        {
            order.push(part.clone());
        }
    });
    let mut out = String::new();
    for (i, name) in order.iter().enumerate() {
        if out.len() > MAX_TEXT {
            out.push_str("\n(The rest was left out: the presentation is too long.)\n");
            break;
        }
        // A slide that cannot be read is named, and the others are read.
        let (title, body) = match package.part(name) {
            Ok(xml) => page_text(&xml, false),
            Err(e) => (String::new(), format!("(This slide could not be read: {e}.)\n")),
        };
        let _ = writeln!(out, "## Slide {}{}{title}\n\n{}", i + 1, if title.is_empty() { "" } else { ": " }, body.trim_start_matches('\n'));
        let notes = package.links(name).into_values().find(|(kind, _)| kind == "notesSlide");
        if let Some((_, part)) = notes
            && let Ok(xml) = package.part(&part)
        {
            let (_, said) = page_text(&xml, true);
            if !said.trim().is_empty() {
                let _ = writeln!(out, "Speaker notes:\n\n{}\n", said.trim());
            }
        }
    }
    Ok(out)
}
