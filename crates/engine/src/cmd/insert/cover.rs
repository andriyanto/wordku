//! Insert › Cover Page: a title page in a section of its own at the start of the document. It
//! fits on one page of the document's paper and margins, shows no header, footer or page number,
//! and the pages after it are numbered from 1.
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

use super::items::format_date;
use super::{Block, CharProps, CmdError, CmdResult, InlineObject, Paragraph, Rgb, Selection, Session, StoryRef, TextColor, Value, p, sel_result};

/// The gallery Word's cover pages come from (`w:docPartGallery`).
const GALLERY: &str = "Cover Pages";
/// The gallery that marks a blank page made here (Insert › Blank Page).
const BLANK_GALLERY: &str = "Blank Pages";

/// The space above the title and above the author, as shares of the page's text height, before
/// they are made smaller to fit.
const TITLE_DOWN: f32 = 0.25;
const AUTHOR_DOWN: f32 = 0.35;
/// The spacing tried, from the intended down to none, until the cover fits on its page.
const SPACING_STEPS: [f32; 5] = [1.0, 0.75, 0.5, 0.25, 0.0];
/// Title sizes tried when even no spacing leaves it too tall (a small page, a long title).
const TITLE_SIZES: [f32; 4] = [44.0, 32.0, 24.0, 18.0];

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
    let title = p::str(v, "title").unwrap_or("Document Title").to_string();
    let subtitle = p::str(v, "subtitle").unwrap_or("Document subtitle").to_string();
    let author = p::str(v, "author").unwrap_or(&s.author).to_string();
    let date = format_date("MMMM d, yyyy");
    // The paper and margins of the document's text, after any blank pages.
    let fronts = front_pages(&s.doc).len();
    let text = s.doc.sections().get(fronts).map(|(_, sp)| (*sp).clone()).unwrap_or_default();
    let cover = front_section(&text);
    let height = (cover.page_h - cover.margin_top - cover.margin_bottom).max(0.0);
    let blocks = cover_blocks(&title, &subtitle, &author, &date, cover);
    let count = blocks.len();
    for block in blocks.into_iter().rev() {
        s.doc.insert_block(StoryRef::Body, &Path::top(0), block)?;
    }
    number_text_from_one(s);
    s.touch();
    fit(s, count, height)?;
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
    sel_result(s)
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

/// Title (its border under it), subtitle, author and date; the date ends the cover's section.
/// The building block that marks the cover opens before the title and closes after the date.
fn cover_blocks(title: &str, subtitle: &str, author: &str, date: &str, section: SectionProps) -> Vec<Block> {
    let accent = Rgb(0x15, 0x60, 0x82);
    let mut t = Paragraph::with_text(title, CharProps { size: Some(TITLE_SIZES[0]), color: Some(TextColor::Rgb(accent)), ..Default::default() })
        .styled("Title");
    t.props.borders = Some(wordcraft_doc::props::Borders {
        bottom: Some(wordcraft_doc::props::Border { style: wordcraft_doc::props::BorderStyle::Single, width: 2.0, color: Some(accent), space: 6.0 }),
        ..Default::default()
    });
    // Built here, so these can't fail; a failure would only leave the cover unmarked.
    let _ = t.insert_object(0, mark(GALLERY), &CharProps::default());
    let sub = Paragraph::with_text(subtitle, CharProps::default()).styled("Subtitle");
    let by = Paragraph::with_text(author, CharProps { bold: Some(true), color: Some(TextColor::Rgb(accent)), ..Default::default() });
    let mut day = Paragraph::with_text(date, CharProps::default());
    let end = day.len();
    let _ = day.insert_object(end, InlineObject::ControlEnd, &CharProps::default());
    day.section = Some(Box::new(section));
    vec![Block::Para(t), Block::Para(sub), Block::Para(by), Block::Para(day)]
}

/// Space the cover's paragraphs (`count` blocks from the top) down a text area `height` tall,
/// as far as fits on the cover's one page: less space, then a smaller title, until its last
/// paragraph is on the first page.
fn fit(s: &mut Session, count: usize, height: f32) -> Result<(), CmdError> {
    let last = Path::top(count.saturating_sub(1));
    for size in TITLE_SIZES {
        for step in SPACING_STEPS {
            set_spacing(s, height * TITLE_DOWN * step, height * AUTHOR_DOWN * step, size)?;
            s.touch();
            let len = s.doc.para(StoryRef::Body, &last).map_or(0, Paragraph::len);
            let end = wordcraft_doc::Pos::new(StoryRef::Body, last.clone(), len);
            if s.layout().page_of(&end) == Some(0) {
                return Ok(());
            }
        }
    }
    // Nothing fits (a page smaller than the title's line): the smallest, on as many pages as it takes.
    Ok(())
}

fn set_spacing(s: &mut Session, above_title: f32, above_author: f32, title_size: f32) -> Result<(), CmdError> {
    let title = s.doc.para_mut(StoryRef::Body, &Path::top(0))?;
    title.props.space_before = Some(above_title);
    let len = title.len();
    title.format(0, len, &|c| c.size = Some(title_size))?;
    s.doc.para_mut(StoryRef::Body, &Path::top(2))?.props.space_before = Some(above_author);
    Ok(())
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
