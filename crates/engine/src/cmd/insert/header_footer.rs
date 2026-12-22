use super::{
    Align, Block, Border, Borders, CharProps, CmdError, CmdResult, InlineObject, Paragraph, PartKind, Selection, Session, StoryRef, Table, Value,
    json, p, para_block,
};

/// The header (or footer) of the caret's section in the slot the caret's page uses (first page,
/// even page or the default), made when there is none: with Different First Page on, a header
/// inserted on page 1 is the one page 1 shows (#2826).
/// The cover and blank pages have none: one asked for there is the text's.
pub(super) fn hf_part(s: &mut Session, header: bool) -> u32 {
    let mut block = s.sel.focus.path.0.first().copied().unwrap_or(0) as usize;
    let layout = s.layout();
    let mut page = if s.sel.focus.story == StoryRef::Body { layout.page_of(&s.sel.focus) } else { Some(s.page_hint) };
    if let Some(end) = super::front_end(&s.doc)
        && (block <= end || page.is_some_and(|pg| on_cover(&layout, &s.doc, pg)))
    {
        block = end + 1;
        page = layout.page_of(&wordcraft_doc::Pos::new(StoryRef::Body, wordcraft_doc::Path::top(block), 0));
    }
    let slot = page.and_then(|pg| layout.pages.get(pg)).map(|pg| pg.hf_slot).unwrap_or_default();
    fn slot_of(slot: wordcraft_layout::HfSlot, set: &mut wordcraft_doc::section::HeaderSet) -> &mut Option<u32> {
        match slot {
            wordcraft_layout::HfSlot::First => &mut set.first,
            wordcraft_layout::HfSlot::Even => &mut set.even,
            wordcraft_layout::HfSlot::Default => &mut set.default,
        }
    }
    let mut sect = s.doc.section_mut(block).clone();
    let existing = *slot_of(slot, if header { &mut sect.headers } else { &mut sect.footers });
    if let Some(id) = existing.filter(|id| s.doc.parts.contains_key(id)) {
        return id;
    }
    let style = if header { "Header" } else { "Footer" };
    let id = s.doc.add_part(if header { PartKind::Header } else { PartKind::Footer }, vec![para_block(Paragraph::new().styled(style))]);
    let sect = s.doc.section_mut(block);
    *slot_of(slot, if header { &mut sect.headers } else { &mut sect.footers }) = Some(id);
    id
}

/// Three independently editable cells spanning the section's text width.
fn three_column_hf(s: &Session, style: &str) -> wordcraft_doc::Blocks {
    let block = s.sel.focus.path.0.first().copied().unwrap_or(0) as usize;
    // The section `section_mut` would pick, read without making anything unique.
    let sections = s.doc.sections();
    let own = sections.iter().position(|(end, _)| block <= *end).filter(|i| i + 1 < sections.len()).and_then(|i| sections.get(i));
    let width = own.map_or_else(|| s.doc.last_section.text_width(), |(_, sec)| sec.text_width());
    let mut table = Table::new(1, 3, width);
    table.props.style = Some("TableNormal".into());
    table.props.width = Some(width);
    table.props.fixed = true;
    // Explicit nil borders also override borders inherited from the document's table style.
    table.props.borders = Some(Borders::all(Border::default()));
    for row in &mut table.rows {
        for (cell, align) in row.cells.iter_mut().zip([Align::Left, Align::Center, Align::Right]) {
            let mut para = Paragraph::new().styled(style);
            para.props.align = Some(align);
            cell.blocks = vec![para_block(para)];
        }
    }
    // Keep a trailing paragraph so the story can also be edited after the table.
    vec![std::sync::Arc::new(Block::Table(table)), para_block(Paragraph::new().styled(style))]
}

pub(super) fn header_footer(s: &mut Session, v: &Value, header: bool) -> CmdResult {
    let id = hf_part(s, header);
    let style = if header { "Header" } else { "Footer" };
    if let Some(text) = p::str(v, "text") {
        let blocks = text.split('\n').map(|l| para_block(Paragraph::with_text(l, CharProps::default()).styled(style))).collect();
        s.doc.set_story(StoryRef::Part(id), blocks)?;
    } else if p::str(v, "preset") == Some("blankThree") {
        let blocks = three_column_hf(s, style);
        s.doc.set_story(StoryRef::Part(id), blocks)?;
    } else if let Some(preset) = p::str(v, "preset") {
        let mut para = Paragraph::new().styled(style);
        match preset {
            "title" => {
                para.insert_text(0, if s.doc.core.title.is_empty() { "[Document title]" } else { &s.doc.core.title }, &CharProps::default())?;
                para.props.align = Some(Align::Center);
            }
            "pageNumber" => {
                para.props.align = Some(Align::Center);
                para.insert_object(
                    0,
                    InlineObject::Field { instr: "PAGE".into(), result: "1".into(), locked: false, dirty: false, code: false, form: String::new() },
                    &CharProps::default(),
                )?;
            }
            _ => {
                para.insert_text(0, "[Type here]", &CharProps::default())?;
            }
        }
        s.doc.set_story(StoryRef::Part(id), vec![para_block(para)])?;
    }
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Part(id)));
    Ok(json!({"story": id}))
}

pub(super) fn edit_hf(s: &mut Session, v: &Value, header: bool) -> CmdResult {
    let mut page = p::u64(v, "page").map(|page| usize::try_from(page).unwrap_or(usize::MAX));
    if page.is_none() && s.sel.focus.story == StoryRef::Body {
        // The caret's page: with Different First Page on, page 1 edits its own header (#2826).
        let focus = s.sel.focus.clone();
        page = s.layout().page_of(&focus);
    }
    let shown = match page {
        Some(page) => shown_hf(s, page, header)?,
        None => {
            let block = s.sel.focus.path.0.first().copied().unwrap_or(0) as usize;
            let set = s
                .doc
                .sections()
                .into_iter()
                .find(|(end, _)| block <= *end)
                .or_else(|| s.doc.sections().pop())
                .map(|(_, sp)| if header { sp.headers.default } else { sp.footers.default });
            set.flatten().filter(|id| s.doc.parts.contains_key(id))
        }
    };
    let Some(id) = shown else {
        // None yet: made by the mutating command, so it is an undo step and protection applies.
        let cmd = if header { "insert.createHeader" } else { "insert.createFooter" };
        let params = page.map_or_else(|| json!({}), |page| json!({ "page": page }));
        return s.run(cmd, &params);
    };
    if let Some(page) = page {
        s.page_hint = page;
    }
    s.touch();
    s.sel = Selection::caret(s.doc.end_of(StoryRef::Part(id)));
    Ok(json!({"story": id}))
}

/// Whether page `page` is the cover or a blank page ([`super::front_pages`]), which have no
/// header or footer.
fn on_cover(layout: &wordcraft_layout::DocLayout, doc: &wordcraft_doc::Document, page: usize) -> bool {
    let fronts = super::front_pages(doc).len();
    layout.pages.get(page).is_some_and(|pg| pg.section < fronts)
}

/// The header (or footer) page `page` shows, if any; an error for a page that isn't there, and
/// for the cover and blank pages, which take none.
fn shown_hf(s: &mut Session, page: usize, header: bool) -> Result<Option<u32>, CmdError> {
    let layout = s.layout();
    let pg = layout.pages.get(page).ok_or_else(|| CmdError::Params(format!("no page {page}")))?;
    if on_cover(&layout, &s.doc, page) {
        return Err(CmdError::Failed("the cover and blank pages have no header or footer".into()));
    }
    let shown = if header { pg.header_story } else { pg.footer_story };
    Ok(shown.filter(|id| s.doc.parts.contains_key(id)))
}

pub(super) fn create_hf(s: &mut Session, v: &Value, header: bool) -> CmdResult {
    let id = match p::u64(v, "page") {
        Some(page) => {
            let page = usize::try_from(page).unwrap_or(usize::MAX);
            s.page_hint = page;
            page_hf_part(s, page, header)?
        }
        None => {
            let before = s.doc.parts.len();
            let id = hf_part(s, header);
            if s.doc.parts.len() > before {
                s.new_header_parts.push(id);
            }
            id
        }
    };
    s.sel = Selection::caret(s.doc.end_of(StoryRef::Part(id)));
    Ok(json!({"story": id}))
}

/// The header (or footer) page `page` shows; when it shows none, a new empty one in the slot the
/// page uses (first page, even page or the default), as Word creates on a double-click in the
/// empty header area (#960). It goes in the first section: sections link to the previous one by
/// default, so as in Word it shows on every page that uses that slot and has none of its own.
fn page_hf_part(s: &mut Session, page: usize, header: bool) -> Result<u32, CmdError> {
    if let Some(id) = shown_hf(s, page, header)? {
        return Ok(id);
    }
    let layout = s.layout();
    let slot = layout.pages.get(page).map(|pg| pg.hf_slot).unwrap_or_default();
    // The page shows none, so no section up to its own has this slot: the first section's is
    // inherited all the way to it. After the cover and blank pages, the first is the text's.
    let first = super::front_pages(&s.doc).len();
    let block = s.doc.sections().get(first).map(|(end, _)| *end).unwrap_or(0);
    let style = if header { "Header" } else { "Footer" };
    let id = s.doc.add_part(if header { PartKind::Header } else { PartKind::Footer }, vec![para_block(Paragraph::new().styled(style))]);
    let sect = s.doc.section_mut(block);
    let set = if header { &mut sect.headers } else { &mut sect.footers };
    match slot {
        wordcraft_layout::HfSlot::First => set.first = Some(id),
        wordcraft_layout::HfSlot::Even => set.even = Some(id),
        wordcraft_layout::HfSlot::Default => set.default = Some(id),
    }
    s.new_header_parts.push(id);
    Ok(id)
}

/// The headers/footers made by `insert.createHeader`/`insert.createFooter` that are still empty
/// (one empty paragraph). The list keeps them after they are taken away, so one an undo brings
/// back is taken away again on the next close.
pub(super) fn new_empty_headers(s: &Session) -> Vec<u32> {
    s.new_header_parts
        .iter()
        .copied()
        .filter(|id| {
            s.doc.parts.get(id).is_some_and(|part| {
                matches!(part.kind, PartKind::Header | PartKind::Footer)
                    && part.blocks.len() == 1
                    && part.blocks.first().is_some_and(|b| matches!(&**b, Block::Para(p) if p.text.is_empty() && p.objects.is_empty()))
            })
        })
        .collect()
}

/// The document as saved: without the headers/footers just made and still empty, so an unwritten
/// one is never saved (`None` when there are none, to save the document as it is).
pub(crate) fn saved_copy(s: &Session) -> Option<wordcraft_doc::Document> {
    let ids = new_empty_headers(s);
    if ids.is_empty() {
        return None;
    }
    let mut doc = s.doc.clone();
    strip_headers(&mut doc, &ids).then_some(doc)
}

/// Takes headers/footers `ids` out of the document and every section that refers to them;
/// whether anything was taken away.
pub(super) fn strip_headers(doc: &mut wordcraft_doc::Document, ids: &[u32]) -> bool {
    if ids.is_empty() {
        return false;
    }
    let clear = |set: &mut wordcraft_doc::section::HeaderSet| {
        for slot in [&mut set.default, &mut set.first, &mut set.even] {
            if slot.is_some_and(|id| ids.contains(&id)) {
                *slot = None;
            }
        }
    };
    clear(&mut doc.last_section.headers);
    clear(&mut doc.last_section.footers);
    for path in doc.para_paths(StoryRef::Body) {
        if doc.para(StoryRef::Body, &path).is_some_and(|p| p.section.is_some())
            && let Ok(p) = doc.para_mut(StoryRef::Body, &path)
            && let Some(sec) = p.section.as_mut()
        {
            clear(&mut sec.headers);
            clear(&mut sec.footers);
        }
    }
    let mut any = false;
    for id in ids {
        any |= doc.parts.remove(id).is_some();
    }
    any
}

/// The header (or footer) slot the caret's page uses in section `si`: its own part, or `None`
/// when it shows the one before it (linked to previous).
fn hf_slot_mut(set: &mut wordcraft_doc::section::HeaderSet, slot: wordcraft_layout::HfSlot) -> &mut Option<u32> {
    match slot {
        wordcraft_layout::HfSlot::First => &mut set.first,
        wordcraft_layout::HfSlot::Even => &mut set.even,
        wordcraft_layout::HfSlot::Default => &mut set.default,
    }
}

/// The section and slot (first page, even page or default) of the header or footer being
/// edited, or of the caret's page in the body, found in `layout`. `None` outside the body,
/// headers and footers.
fn hf_place_in(s: &Session, layout: Option<&wordcraft_layout::DocLayout>) -> Option<(usize, wordcraft_layout::HfSlot)> {
    let si = crate::cmd::page::section_index_of_focus(s);
    let page = match s.sel.focus.story {
        StoryRef::Body => layout.and_then(|l| l.page_of(&s.sel.focus)),
        StoryRef::Part(id) => {
            let kind = s.doc.parts.get(&id).map(|p| p.kind);
            if !matches!(kind, Some(PartKind::Header | PartKind::Footer)) {
                return None;
            }
            Some(s.page_hint)
        }
    };
    let slot = page.and_then(|pg| layout?.pages.get(pg)).filter(|pg| pg.section == si).map(|pg| pg.hf_slot).unwrap_or_default();
    Some((si, slot))
}

fn hf_place(s: &mut Session) -> Option<(usize, wordcraft_layout::HfSlot)> {
    let layout = s.layout();
    hf_place_in(s, Some(&layout))
}

/// Whether the header (`footer` false) or footer being edited, or the caret page's, is linked to
/// the previous section's, from the layout last made: `None` in the first section (nothing
/// before it) or outside the body, headers and footers.
pub fn hf_linked(s: &Session, footer: bool) -> Option<bool> {
    let (si, slot) = hf_place_in(s, s.last_layout().map(|l| &**l))?;
    if si == 0 {
        return None;
    }
    let sections = s.doc.sections();
    let (_, sect) = sections.get(si)?;
    let mut set = if footer { sect.footers } else { sect.headers };
    Some(hf_slot_mut(&mut set, slot).is_none())
}

/// Whether the header or footer being edited is a footer.
pub fn editing_footer(s: &Session) -> bool {
    matches!(s.sel.focus.story, StoryRef::Part(id) if s.doc.parts.get(&id).map(|p| p.kind) == Some(PartKind::Footer))
}

/// Link to Previous (Header & Footer › Navigation): `value` true makes the section show the
/// previous section's header (or footer), dropping its own; false gives it its own, starting as
/// a copy of the one it showed, so changing it leaves the sections before it alone. Without
/// `value` it toggles. The first section has nothing before it.
pub(crate) fn link_to_previous(s: &mut Session, v: &Value) -> CmdResult {
    let footer = p::bool(v, "footer").unwrap_or_else(|| editing_footer(s));
    let Some((si, slot)) = hf_place(s) else { return Err(CmdError::Disabled("edit a header or footer, or put the caret in the document".into())) };
    if si == 0 {
        return Err(CmdError::Disabled("the first section has no section before it to link to".into()));
    }
    let sections = s.doc.sections();
    let end = sections.get(si).map(|(e, _)| *e).unwrap_or(0);
    // What the section shows now: its own part, else the nearest earlier section's.
    let set_of = |sp: &wordcraft_doc::section::SectionProps| if footer { sp.footers } else { sp.headers };
    let own = sections.get(si).map(|(_, sp)| *hf_slot_mut(&mut set_of(sp), slot)).unwrap_or_default();
    let inherited = sections.iter().take(si).rev().find_map(|(_, sp)| *hf_slot_mut(&mut set_of(sp), slot));
    let linked = own.is_none();
    let want = p::bool(v, "value").unwrap_or(!linked);
    if want == linked {
        return Ok(json!({"linked": linked}));
    }
    let editing = match s.sel.focus.story {
        StoryRef::Part(id) => Some(id),
        StoryRef::Body => None,
    };
    let caret = s.sel.focus.clone();
    let shown = if want {
        let sect = s.doc.section_mut(end);
        *hf_slot_mut(if footer { &mut sect.footers } else { &mut sect.headers }, slot) = None;
        inherited
    } else {
        let style = if footer { "Footer" } else { "Header" };
        let blocks = inherited
            .and_then(|id| s.doc.parts.get(&id))
            .map(|part| part.blocks.clone())
            .filter(|b| !b.is_empty())
            .unwrap_or_else(|| vec![para_block(Paragraph::new().styled(style))]);
        let id = s.doc.add_part(if footer { PartKind::Footer } else { PartKind::Header }, blocks);
        let sect = s.doc.section_mut(end);
        *hf_slot_mut(if footer { &mut sect.footers } else { &mut sect.headers }, slot) = Some(id);
        Some(id)
    };
    // Editing the one the section showed: go on editing the one it shows now, at the same place.
    if editing.is_some_and(|id| Some(id) == own || Some(id) == inherited)
        && let Some(id) = shown
    {
        let mut at = caret;
        at.story = StoryRef::Part(id);
        let fits = s.doc.para(at.story, &at.path).is_some_and(|p| at.off <= p.len());
        s.sel = Selection::caret(if fits { at } else { s.doc.start_of(StoryRef::Part(id)) });
    }
    Ok(json!({"linked": want}))
}
