//! Insert › Cover Page: a title page in a section of its own at the start of the document. It
//! fits on one page of the document's paper and margins, shows no header, footer or page number,
//! and the pages after it are numbered from 1.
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

/// The space above the title and above the author, as shares of the page's text height, before
/// they are made smaller to fit.
const TITLE_DOWN: f32 = 0.25;
const AUTHOR_DOWN: f32 = 0.35;
/// The spacing tried, from the intended down to none, until the cover fits on its page.
const SPACING_STEPS: [f32; 5] = [1.0, 0.75, 0.5, 0.25, 0.0];
/// Title sizes tried when even no spacing leaves it too tall (a small page, a long title).
const TITLE_SIZES: [f32; 4] = [44.0, 32.0, 24.0, 18.0];

/// The last body block of the document's cover page: its first section, when that section is a
/// cover made here or marked the same way (it starts with a "Cover Pages" building block that
/// ends within it, and another section follows). `None` without one.
pub fn cover_end(doc: &Document) -> Option<usize> {
    let sections = doc.sections();
    if sections.len() < 2 {
        return None;
    }
    let end = sections.first()?.0;
    doc.control_ranges(StoryRef::Body).into_iter().find_map(|r| {
        let starts_cover = r.start.path.depth() == 0 && r.start.path.last() == 0 && r.start.off == 0;
        let cover = matches!(&r.control.kind, ControlKind::Gallery { list: false, gallery, .. } if gallery == GALLERY);
        let ends_in = r.end.path.depth() == 0 && r.end.path.last() <= end;
        (starts_cover && cover && ends_in).then_some(end)
    })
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
    let first = s.doc.sections().first().map(|(_, sp)| (*sp).clone()).unwrap_or_default();
    let cover = cover_section(&first);
    let height = (cover.page_h - cover.margin_top - cover.margin_bottom).max(0.0);
    let blocks = cover_blocks(&title, &subtitle, &author, &date, cover);
    let count = blocks.len();
    for block in blocks.into_iter().rev() {
        s.doc.insert_block(StoryRef::Body, &Path::top(0), block)?;
    }
    // The text after the cover starts on a page of its own, numbered 1.
    let after = s.doc.section_mut(count);
    after.start = SectionStart::NextPage;
    if after.page_num_start.is_none() {
        after.page_num_start = Some(1);
    }
    s.touch();
    fit(s, count, height)?;
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
    sel_result(s)
}

/// The cover's section: the first section's paper and margins in one column, its text from the
/// top, with no header, footer or page numbering of its own (and none to inherit: it is first).
fn cover_section(first: &SectionProps) -> SectionProps {
    SectionProps {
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
    let mut control = ContentControl::new(ControlKind::Gallery { list: false, gallery: GALLERY.into(), category: String::new(), unique: true });
    control.block = true;
    // Built here, so these can't fail; a failure would only leave the cover unmarked.
    let _ = t.insert_object(0, InlineObject::ControlStart { control: Box::new(control) }, &CharProps::default());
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
