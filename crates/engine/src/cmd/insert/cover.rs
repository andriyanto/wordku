//! Insert › Cover Page: a title page in a section of its own at the start of the document, taken
//! from a cover template: a one-page .docx (or .dotx) in one of the cover folders (the ones
//! WordKu installs, and the user's own). It is on the document's paper with the template's
//! margins, shows no header, footer or page number, and the pages after it are numbered from 1.
//!
//! Insert › Blank Page puts empty pages of the same kind after the cover (at the top without one),
//! each after those already there.
//!
//! The cover is marked as Word marks its cover pages, a building-block content control of the
//! "Cover Pages" gallery around its paragraphs, so it is found again in a saved file: a document
//! that has one can't take another (the command is off), and its page takes no header or footer
//! ([`cover_end`]).

use wordcraft_doc::control::{ContentControl, ControlKind};
use wordcraft_doc::section::{Columns, HeaderSet, PageVAlign, SectionProps, SectionStart};
use wordcraft_doc::{Document, Path};

use super::{Block, CharProps, CmdError, CmdResult, InlineObject, Paragraph, Selection, Session, StoryRef, Value, json, p, sel_result};

/// The gallery Word's cover pages come from (`w:docPartGallery`).
const GALLERY: &str = "Cover Pages";
/// The gallery that marks a blank page made here (Insert › Blank Page).
const BLANK_GALLERY: &str = "Blank Pages";

/// Most cover templates listed (the folders are the user's: one may hold anything).
pub const MAX_COVERS: usize = 100;
/// Most entries looked at in one cover folder.
const MAX_ENTRIES: usize = 2_000;
/// The largest file read as a cover template: a cover is one page.
const MAX_COVER_FILE: u64 = 32 << 20;
/// Most cover folders listed in one call.
const MAX_DIRS: usize = 8;

/// The pages before the document's text: the cover page, then the blank pages, each a section of
/// its own marked by a building block of its gallery ("Cover Pages", only first; "Blank Pages")
/// that starts it and ends within it. Each one's last body block and whether it is the cover, in
/// order; empty without any. They take no header, footer or page number.
pub fn front_pages(doc: &Document) -> Vec<(usize, bool)> {
    // The ribbon asks on every frame: a document whose first paragraph doesn't open one of these
    // marks has none, found without going through the document. The mark needn't be first in
    // it: a shape drawn on the page is anchored at the paragraph's start, before it.
    let opens = doc.body.first().and_then(|b| b.as_para()).is_some_and(|p| front_mark_at(p).is_some());
    if !opens {
        return Vec::new();
    }
    let sections = doc.sections();
    let marks: Vec<(usize, usize, bool)> = doc
        .control_ranges(StoryRef::Body)
        .into_iter()
        .filter(|r| r.start.path.depth() == 0 && r.end.path.depth() == 0)
        .filter_map(|r| match &r.control.kind {
            ControlKind::Gallery { list: false, gallery, .. } if gallery == GALLERY || gallery == BLANK_GALLERY => {
                Some((r.start.path.last(), r.end.path.last(), gallery == GALLERY))
            }
            _ => None,
        })
        .collect();
    let mut out = Vec::new();
    let mut start = 0;
    // The last section is the document's text: it is never one of them.
    for (i, (end, _)) in sections.iter().enumerate().take(sections.len().saturating_sub(1)) {
        let Some(&(_, _, cover)) = marks.iter().find(|(a, b, cover)| *a == start && *b <= *end && (!*cover || i == 0)) else { break };
        out.push((*end, cover));
        start = end + 1;
    }
    out
}

/// The last body block of the document's cover page ([`front_pages`]), `None` without one.
pub fn cover_end(doc: &Document) -> Option<usize> {
    front_pages(doc).first().filter(|(_, cover)| *cover).map(|(end, _)| *end)
}

/// The last body block of the cover and blank pages, `None` without any.
pub fn front_end(doc: &Document) -> Option<usize> {
    front_pages(doc).last().map(|(end, _)| *end)
}

/// Why something that is numbered and listed (a canvas, a formula, a caption) can't go at the
/// selection: it is on the cover or a blank page, which only hold their own text.
pub fn front_page_off(s: &Session) -> Option<&'static str> {
    let (a, _) = s.sel.ordered();
    let block = |p: &wordcraft_doc::Pos| (p.story == StoryRef::Body).then(|| p.path.0.first().copied().unwrap_or(0) as usize);
    let end = front_end(&s.doc)?;
    [block(&a), block(&s.sel.focus)].into_iter().flatten().any(|b| b <= end).then_some("not on the cover or a blank page")
}

/// The document's text starts on a page of its own after the cover and blank pages, numbered 1
/// unless its section says otherwise.
fn number_text_from_one(s: &mut Session) {
    let Some(end) = front_end(&s.doc) else { return };
    let text = s.doc.section_mut(end + 1);
    text.start = SectionStart::NextPage;
    if text.page_num_start.is_none() {
        text.page_num_start = Some(1);
    }
}

/// A building block of `gallery` around whole paragraphs.
fn mark(gallery: &str) -> InlineObject {
    let mut control = ContentControl::new(ControlKind::Gallery { list: false, gallery: gallery.into(), category: String::new(), unique: false });
    control.block = true;
    InlineObject::ControlStart { control: Box::new(control) }
}

/// Insert › Blank Page: an empty page before the document's text, after the cover and the blank
/// pages already there, with no header, footer or page number. As many as wanted.
pub(super) fn blank_page(s: &mut Session, _v: &Value) -> CmdResult {
    let fronts = front_pages(&s.doc);
    let at = fronts.last().map_or(0, |(end, _)| end + 1);
    let text = s.doc.sections().get(fronts.len()).map(|(_, sp)| (*sp).clone()).unwrap_or_default();
    let mut para = Paragraph::new();
    para.insert_object(0, mark(BLANK_GALLERY), &CharProps::default())?;
    let end = para.len();
    para.insert_object(end, InlineObject::ControlEnd, &CharProps::default())?;
    para.section = Some(Box::new(front_section(&text)));
    s.doc.insert_block(StoryRef::Body, &Path::top(at), Block::Para(para))?;
    number_text_from_one(s);
    s.touch();
    s.sel = Selection::caret(wordcraft_doc::Pos::new(StoryRef::Body, Path::top(at), wordcraft_doc::para::OBJ.len_utf8()));
    sel_result(s)
}

/// Why Insert › Cover Page is off: the document has its cover.
pub(super) fn cover_page_off(s: &Session) -> Option<&'static str> {
    cover_end(&s.doc).map(|_| "the document already has a cover page")
}

pub(super) fn cover_page(s: &mut Session, v: &Value) -> CmdResult {
    let file = p::req_str(v, "file")?;
    let template = cover_template(std::path::Path::new(file)).map_err(CmdError::Failed)?;
    // The paper of the document's text (after any blank pages) with the template's margins:
    // what the template puts on its page is placed from them.
    let fronts = front_pages(&s.doc).len();
    let text = s.doc.sections().get(fronts).map(|(_, sp)| (*sp).clone()).unwrap_or_default();
    let mut cover = front_section(&text);
    if let Some((_, own)) = template.sections().last() {
        // A margin that leaves no room on this paper is not kept.
        if own.margin_left + own.margin_right < cover.page_w && own.margin_top + own.margin_bottom < cover.page_h {
            cover.margin_top = own.margin_top.max(0.0);
            cover.margin_bottom = own.margin_bottom.max(0.0);
            cover.margin_left = own.margin_left.max(0.0);
            cover.margin_right = own.margin_right.max(0.0);
        }
    }
    // Its styles, lists, pictures and text boxes come along under ids of their own, and it keeps
    // its look where a style of ours has the same name.
    let frag = s.doc.adopt_with(template, true);
    let mut blocks = s.doc.adopt_fragment(&frag);
    super::super::paste::unlink_sections(&mut blocks);
    // The mark opens in the cover's first paragraph and closes in its last, which ends the section.
    if !matches!(blocks.first(), Some(Block::Para(_))) {
        blocks.insert(0, Block::Para(Paragraph::new()));
    }
    if blocks.len() < 2 || !matches!(blocks.last(), Some(Block::Para(_))) {
        blocks.push(Block::Para(Paragraph::new()));
    }
    if let Some(Block::Para(first)) = blocks.first_mut() {
        first.insert_object(0, mark(GALLERY), &CharProps::default())?;
    }
    if let Some(Block::Para(last)) = blocks.last_mut() {
        let end = last.len();
        last.insert_object(end, InlineObject::ControlEnd, &CharProps::default())?;
        last.section = Some(Box::new(cover));
    }
    for block in blocks.into_iter().rev() {
        s.doc.insert_block(StoryRef::Body, &Path::top(0), block)?;
    }
    number_text_from_one(s);
    s.touch();
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
    sel_result(s)
}

/// The document in the file at `path` if it can be a cover: it reads, and it is one page long.
pub fn cover_template(path: &std::path::Path) -> Result<Document, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if !is_cover_name(&name) {
        return Err(format!("{name:?} isn't a cover template (a .docx or .dotx file)"));
    }
    let doc = crate::io::open_path(path)?;
    let pages = Session::new(doc.clone()).layout().pages.len();
    if pages != 1 {
        return Err(format!("a cover template is one page; {name:?} has {pages}"));
    }
    Ok(doc)
}

/// The cover page of `doc` as a document of its own, to keep as a cover template: its
/// paragraphs, shapes and text boxes on its own page (the paper and margins of its section),
/// with the styles and lists they use. Nothing else of the document goes along: not the text
/// after it, the headers and footers, the comments, the document's properties, its sources or
/// its building blocks, nor a picture the cover doesn't show.
pub fn cover_document(doc: &Document) -> Result<Document, String> {
    let end = cover_end(doc).ok_or("the document has no cover page")?;
    // Where its mark closes, read before anything moves.
    let close = doc
        .control_ranges(StoryRef::Body)
        .into_iter()
        .find(|r| {
            r.start.path.depth() == 0
                && r.start.path.last() == 0
                && matches!(&r.control.kind, ControlKind::Gallery { list: false, gallery, .. } if gallery == GALLERY)
        })
        .map(|r| (r.end.path.last(), r.end.off));
    let mut out = doc.clone();
    out.body.truncate(end.saturating_add(1));
    let obj = wordcraft_doc::para::OBJ.len_utf8();
    // A template is plain content: the mark is put around it again when it is inserted.
    if let Some((block, off)) = close
        && let Some(Block::Para(p)) = out.body.get_mut(block).map(std::sync::Arc::make_mut)
        && matches!(p.object_at(off), Some(InlineObject::ControlEnd))
    {
        p.delete(off, off.saturating_add(obj)).map_err(|e| e.to_string())?;
    }
    if let Some(Block::Para(p)) = out.body.first_mut().map(std::sync::Arc::make_mut)
        && let Some(off) = front_mark_at(p)
    {
        p.delete(off, off.saturating_add(obj)).map_err(|e| e.to_string())?;
    }
    // Its section is the template's only one.
    if let Some(Block::Para(p)) = out.body.last_mut().map(std::sync::Arc::make_mut)
        && let Some(section) = p.section.take()
    {
        out.last_section = *section;
    }
    out.last_section.headers = HeaderSet::default();
    out.last_section.footers = HeaderSet::default();
    out.last_section.title_page = false;
    // Comments are about the document, not part of a template: their marks go, in the cover's
    // paragraphs and its text boxes.
    let uncomment = |p: &mut Paragraph| {
        let marks: Vec<usize> = p
            .objects_with_offsets()
            .filter(|(_, o)| matches!(o, InlineObject::CommentStart { .. } | InlineObject::CommentEnd { .. }))
            .map(|(off, _)| off)
            .collect();
        for off in marks.into_iter().rev() {
            let _ = p.delete(off, off.saturating_add(obj));
        }
    };
    for b in out.body.iter_mut() {
        super::super::paste::each_para(std::sync::Arc::make_mut(b), 0, &mut |p| uncomment(p));
    }
    out.comments.clear();
    // The stories the cover shows (its text boxes, a note) stay; every other one goes.
    let live: std::collections::BTreeSet<StoryRef> = out.counted_stories().into_iter().collect();
    out.parts.retain(|id, _| live.contains(&StoryRef::Part(*id)));
    for part in out.parts.values_mut() {
        for b in part.blocks.iter_mut() {
            super::super::paste::each_para(std::sync::Arc::make_mut(b), 0, &mut |p| uncomment(p));
        }
    }
    // Only the pictures it shows (and the page's own, if the document has one).
    let blocks: Vec<Block> = out.body.iter().map(|b| (**b).clone()).collect();
    let mut media = out.media_of(&blocks, &out.parts);
    if let Some(key) = out.settings.page_picture.as_ref().map(|p| p.media.clone())
        && let Some(bytes) = out.media.get(&key)
    {
        media.insert(key, bytes.clone());
    }
    out.media = media;
    out.core = Default::default();
    out.custom_props.clear();
    out.sources.clear();
    out.glossary.clear();
    out.passthrough.clear();
    out.kept = Default::default();
    // What is written must come back as a cover: one page.
    let pages = Session::new(out.clone()).layout().pages.len();
    if pages != 1 {
        return Err(format!("the cover page doesn't fit one page as a template (it takes {pages})"));
    }
    Ok(out)
}

/// `file.exportCoverPage`: write the document's cover page to `path` as a cover template.
pub(crate) fn export_cover_page(s: &mut Session, v: &Value) -> CmdResult {
    // No path: the app asks where to save, as file.exportPdf does.
    let Some(path) = p::str(v, "path") else {
        s.push_ui_request(json!({"open": "exportCoverPage"}));
        return Ok(json!({"exported": false}));
    };
    let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let path =
        if name.to_lowercase().ends_with(".docx") || name.to_lowercase().ends_with(".dotx") { path.to_string() } else { format!("{path}.docx") };
    let doc = cover_document(&s.doc).map_err(CmdError::Failed)?;
    let bytes = crate::io::save_bytes(&path, &doc).map_err(CmdError::Failed)?;
    crate::io::write_file(&path, &bytes).map_err(CmdError::Failed)?;
    Ok(json!({"path": path, "bytes": bytes.len()}))
}

/// Why there is no cover page to export.
pub(crate) fn no_cover_page(s: &Session) -> Option<&'static str> {
    cover_end(&s.doc).is_none().then_some("the document has no cover page")
}

/// Whether a file of this name may be a cover template.
pub fn is_cover_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    !name.starts_with('.') && !name.starts_with("~$") && (lower.ends_with(".docx") || lower.ends_with(".dotx"))
}

/// A cover template found in a cover folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverTemplate {
    /// Its file name without the extension.
    pub label: String,
    pub path: String,
    /// Which of the folders asked for it is in (its index).
    pub dir: usize,
    /// When the file last changed, in seconds since the Unix epoch, if the system says.
    pub modified: Option<u64>,
}

/// What [`list_covers`] and [`list_cover_files`] found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CoverListing {
    pub covers: Vec<CoverTemplate>,
    /// Files left out: they don't read, are too large, or aren't one page.
    pub skipped: Vec<String>,
    /// Some were not looked at (a cap was reached).
    pub truncated: bool,
}

/// The cover templates in the folders `dirs`, in that order and by name within each: the .docx
/// and .dotx files directly in them that are one page long. A folder that isn't there has none;
/// a network folder is refused, like the templates folder. Every file is read and laid out: for
/// a list to show at once, [`list_cover_files`] and then [`cover_template`] for each.
pub fn list_covers(dirs: &[String]) -> Result<CoverListing, CmdError> {
    let mut out = list_cover_files(dirs)?;
    let (covers, skipped): (Vec<_>, Vec<_>) =
        std::mem::take(&mut out.covers).into_iter().partition(|c| cover_template(std::path::Path::new(&c.path)).is_ok());
    out.covers = covers;
    out.skipped.extend(skipped.into_iter().filter_map(|c| std::path::Path::new(&c.path).file_name().map(|n| n.to_string_lossy().into_owned())));
    out.skipped.sort();
    Ok(out)
}

/// The files in the folders `dirs` that may be cover templates, by their names alone (nothing
/// is opened): the .docx and .dotx files directly in them, at most [`MAX_COVERS`]. A file too
/// large to be a cover is in `skipped`.
pub fn list_cover_files(dirs: &[String]) -> Result<CoverListing, CmdError> {
    let mut out = CoverListing::default();
    if dirs.len() > MAX_DIRS {
        return Err(CmdError::Params(format!("at most {MAX_DIRS} cover folders")));
    }
    for (index, dir) in dirs.iter().enumerate() {
        super::super::user_templates::check_dir(dir)?;
        let root = std::path::Path::new(dir.trim());
        if !root.is_dir() {
            continue;
        }
        let Ok((mut entries, cut)) = crate::io::list_dir(root, MAX_ENTRIES) else { continue };
        out.truncated |= cut;
        entries.retain(|e| !e.dir && is_cover_name(&e.name));
        entries.sort_by_key(|e| e.name.to_lowercase());
        for e in entries {
            if out.covers.len() >= MAX_COVERS {
                out.truncated = true;
                return Ok(out);
            }
            if e.len > MAX_COVER_FILE {
                out.skipped.push(e.name);
                continue;
            }
            let label = e.name.get(..e.name.len().saturating_sub(5)).unwrap_or(&e.name).trim_end().to_string();
            out.covers.push(CoverTemplate { label, path: e.path.to_string_lossy().into_owned(), dir: index, modified: e.modified });
        }
    }
    Ok(out)
}

pub(super) fn list_cover_pages(_s: &mut Session, v: &Value) -> CmdResult {
    let dirs: Vec<String> = match v.get("dirs") {
        Some(Value::Array(a)) => a.iter().filter_map(|d| d.as_str().map(str::to_string)).collect(),
        _ => return Err(CmdError::Params("give `dirs`: the cover folders to list".into())),
    };
    let found = list_covers(&dirs)?;
    Ok(json!({
        "covers": found.covers.iter().map(|c| json!({"label": c.label, "path": c.path})).collect::<Vec<_>>(),
        "skipped": found.skipped,
        "truncated": found.truncated,
    }))
}

/// The section of a cover or blank page: the text's paper with no margins, in one column, from
/// the top, with no header, footer or page numbering of its own (and none to inherit: those
/// before it are cover and blank pages too).
fn front_section(first: &SectionProps) -> SectionProps {
    SectionProps {
        margin_top: 0.0,
        margin_bottom: 0.0,
        margin_left: 0.0,
        margin_right: 0.0,
        header: 0.0,
        footer: 0.0,
        header_gap: 0.0,
        footer_gap: 0.0,
        gutter: 0.0,
        headers: HeaderSet::default(),
        footers: HeaderSet::default(),
        title_page: false,
        page_num_start: None,
        columns: Columns::default(),
        line_numbers: None,
        valign: PageVAlign::default(),
        fmt_change: None,
        ..first.clone()
    }
}

/// Backspace at the start of the text after a cover or blank page, and Delete at the end of
/// one, do nothing: joining the two paragraphs would take the page's end with it (its mark's
/// close and its section), and the page would be ordinary text again, with the text's header,
/// margins and page number. `Some` is the command's result when it is one of these.
pub fn keep_front_page_end(s: &mut Session, id: &str) -> Option<CmdResult> {
    let back = matches!(id, "text.backspace" | "text.deleteWordBack");
    if !back && !matches!(id, "text.delete" | "text.deleteWordForward") {
        return None;
    }
    let at = &s.sel.focus;
    if !s.sel.is_collapsed() || at.story != StoryRef::Body || at.path.depth() != 0 {
        return None;
    }
    let block = at.path.last();
    let ends = front_pages(&s.doc);
    let held = if back {
        at.off == 0 && block > 0 && ends.iter().any(|(end, _)| end + 1 == block)
    } else {
        ends.iter().any(|(end, _)| *end == block)
            && s.doc.para(StoryRef::Body, &at.path).is_some_and(|p| at.off >= p.len().saturating_sub(wordcraft_doc::para::OBJ.len_utf8()))
    };
    held.then(|| sel_result(s))
}

/// Most cover and blank pages put back on their page after one edit (each move is one page).
const MAX_FRONT_FIXES: usize = 64;

/// The cover and each blank page stay one page: text that runs past the bottom of one (Enter,
/// typing, a paste) goes on to the next page, which is the next blank page or the document's
/// text, rather than onto a second page of the cover. The page's end (its section break and the
/// end of its mark) moves up to the last paragraph that fits; a paragraph that starts on the page
/// and runs past it is split where the page ends. Run after every edit.
pub(crate) fn keep_front_pages_whole(s: &mut Session) {
    for _ in 0..MAX_FRONT_FIXES {
        if front_end(&s.doc).is_none() || !fix_one_front_page(s) {
            return;
        }
    }
}

/// Puts the first cover or blank page that runs onto a second page back on one; false when none
/// does (or it can't be helped: one paragraph too tall for the page with nothing before it to
/// split from).
fn fix_one_front_page(s: &mut Session) -> bool {
    let fronts = front_pages(&s.doc);
    let layout = s.layout();
    let at = |b: usize, off: usize| wordcraft_doc::Pos::new(StoryRef::Body, Path::top(b), off);
    let mut start = 0;
    for (end, _) in fronts {
        let Some(page) = layout.page_of(&at(start, 0)) else {
            start = end + 1;
            continue;
        };
        for b in start..=end {
            let Some(para) = s.doc.para(StoryRef::Body, &Path::top(b)) else { continue };
            if b > start && layout.page_of(&at(b, 0)).is_some_and(|p| p > page) {
                return move_page_end(s, b - 1, end).is_ok();
            }
            let len = para.len();
            if layout.page_of(&at(b, len)).is_none_or(|p| p <= page) {
                continue;
            }
            // The paragraph runs past the page: split it at its first character on the next.
            let offsets: Vec<usize> = para.text.char_indices().map(|(i, _)| i).filter(|i| *i > 0).collect();
            let first_after = offsets.partition_point(|off| layout.page_of(&at(b, *off)).is_none_or(|p| p <= page));
            let Some(&split) = offsets.get(first_after) else { return false };
            // Nothing of it on the page (the mark's start alone): the page break goes before it.
            if split <= wordcraft_doc::para::OBJ.len_utf8() && b == start {
                return false;
            }
            return split_and_move(s, b, split, end).is_ok();
        }
        start = end + 1;
    }
    false
}

/// Splits paragraph `b` at `off` (the selection follows its text) and ends the page after the
/// first half.
fn split_and_move(s: &mut Session, b: usize, off: usize, end: usize) -> Result<(), CmdError> {
    let at = wordcraft_doc::Pos::new(StoryRef::Body, Path::top(b), off);
    s.doc.split_paragraph(&at)?;
    let shift = |p: &mut wordcraft_doc::Pos| {
        if p.story != StoryRef::Body {
            return;
        }
        let Some(first) = p.path.0.first().copied() else { return };
        let first = first as usize;
        if first == b && p.path.depth() == 0 && p.off >= off {
            *p = wordcraft_doc::Pos::new(StoryRef::Body, Path::top(b + 1), p.off - off);
        } else if first > b
            && let Some(f) = p.path.0.first_mut()
        {
            *f = f.saturating_add(1);
        }
    };
    shift(&mut s.sel.anchor);
    shift(&mut s.sel.focus);
    move_page_end(s, b, end + 1)
}

/// Where in `p` the mark of a cover or blank page opens, if it does.
fn front_mark_at(p: &Paragraph) -> Option<usize> {
    p.objects_with_offsets().find(|(_, o)| opens_front_mark(Some(o))).map(|(off, _)| off)
}

/// Whether `o` opens the mark of a cover or blank page.
fn opens_front_mark(o: Option<&InlineObject>) -> bool {
    matches!(o, Some(InlineObject::ControlStart { control }) if matches!(&control.kind, ControlKind::Gallery { list: false, gallery, .. } if gallery == GALLERY || gallery == BLANK_GALLERY))
}

/// Moves the end of the page from paragraph `end` (its section break and the end of its mark) to
/// paragraph `last`, before it: the paragraphs after `last` go on to the next page. When that is
/// a blank page, its mark moves up to start with them, so it stays a blank page.
fn move_page_end(s: &mut Session, last: usize, end: usize) -> Result<(), CmdError> {
    let mark_len = wordcraft_doc::para::OBJ.len_utf8();
    let next = Path::top(end + 1);
    if let Some(at) = s.doc.para(StoryRef::Body, &next).and_then(front_mark_at) {
        let para = s.doc.para_mut(StoryRef::Body, &next)?;
        let Some(InlineObject::ControlStart { control }) = para.object_at(at).cloned() else { return Ok(()) };
        para.delete(at, at + mark_len)?;
        let first = s.doc.para_mut(StoryRef::Body, &Path::top(last + 1))?;
        first.insert_object(0, InlineObject::ControlStart { control }, &CharProps::default())?;
        for p in [&mut s.sel.anchor, &mut s.sel.focus] {
            if p.story == StoryRef::Body && p.path.depth() == 0 {
                let b = p.path.last();
                if b == end + 1 && p.off > at {
                    p.off = p.off.saturating_sub(mark_len);
                }
                if b == last + 1 {
                    p.off = p.off.saturating_add(mark_len);
                }
            }
        }
    }
    let para = s.doc.para_mut(StoryRef::Body, &Path::top(end))?;
    let section = para.section.take();
    // The mark's end is the paragraph's last object; anything else there is left alone.
    let len = para.len();
    if len >= mark_len && matches!(para.object_at(len - mark_len), Some(InlineObject::ControlEnd)) {
        para.delete(len - mark_len, len)?;
    }
    let para = s.doc.para_mut(StoryRef::Body, &Path::top(last))?;
    para.section = section;
    let len = para.len();
    para.insert_object(len, InlineObject::ControlEnd, &CharProps::default())?;
    s.touch();
    Ok(())
}
