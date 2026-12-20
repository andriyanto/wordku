//! Formulas (Insert › Formula): display equations WordKu calculates (`wordcraft_doc::math_calc`).
//! A formula sits alone in a paragraph of the body (tables included; not headers, footers, text
//! boxes or notes). Consecutive formula paragraphs in one container form a block: Enter in a
//! formula starts the block's next line, Enter on an empty last line leaves the block (the empty
//! line goes), and Down from the last line leaves it too.

use serde_json::Value;
use wordcraft_doc::math::{Arg, MNode, Math};
use wordcraft_doc::math_edit::{self as me, MathPos};
use wordcraft_doc::para::OBJ;
use wordcraft_doc::{InlineObject, Path, Pos, StoryRef};

use super::{apply_effect, current, delete_selection, result, sel_result, split_para, with_eq};
use crate::{CmdError, CmdResult, ImeEditOutcome, MathEdit, Selection, Session};

/// Why Insert › Formula is off: formulas go in the body only.
pub(super) fn insertable(s: &Session) -> Option<&'static str> {
    if s.sel.focus.story == StoryRef::Body { None } else { Some("formulas go in the body of the document") }
}

/// Whether the equation at `at` is a formula. A formula pasted into a header, a footer, a text
/// box or a note is an equation there.
pub(crate) fn is_formula(s: &Session, at: &Pos) -> bool {
    at.story == StoryRef::Body
        && matches!(s.doc.para_at(at).and_then(|p| p.object_at(at.off)), Some(InlineObject::Equation { math, .. }) if math.formula)
}

/// The formula of the paragraph at `path` in the body: where it is, when the paragraph holds a
/// formula and nothing else.
pub(crate) fn formula_in(s: &Session, path: &Path) -> Option<Pos> {
    let para = s.doc.para(StoryRef::Body, path)?;
    if para.text != OBJ.to_string() {
        return None;
    }
    matches!(para.object_at(0), Some(InlineObject::Equation { math, .. }) if math.formula).then(|| Pos::new(StoryRef::Body, path.clone(), 0))
}

/// The paragraph `step` places after (positive) or before (negative) `path` in its container.
fn sibling(path: &Path, step: isize) -> Option<Path> {
    let i = path.last().checked_add_signed(step)?;
    Some(path.with_last(i))
}

/// Insert › Formula: a new formula in a paragraph of its own at the caret, being edited.
pub(super) fn insert(s: &mut Session, _: &Value) -> CmdResult {
    if let Some(why) = insertable(s) {
        return Err(CmdError::Disabled(why.into()));
    }
    s.math = None;
    let props = s.typing_props();
    let mut at = delete_selection(s)?;
    // Alone in its paragraph: text before the caret stays in a paragraph above, text after it
    // goes to one below.
    if at.off > 0 {
        at = split_para(s, &at)?;
    }
    if s.doc.para_at(&at).is_some_and(|p| !p.text.is_empty()) {
        split_para(s, &at)?;
    }
    // A formula aligns with its paragraph (left unless the style says otherwise), not with the
    // alignment of the text it was split from.
    let para = s.doc.para_mut(at.story, &at.path)?;
    if para.props.align.is_some() {
        para.props.align = None;
        para.touch();
    }
    new_formula(s, &at, &props)
}

/// Puts an empty formula at `at` (an empty paragraph) and starts editing it.
fn new_formula(s: &mut Session, at: &Pos, props: &wordcraft_doc::props::CharProps) -> CmdResult {
    let math = Math { formula: true, ..Default::default() };
    let obj = InlineObject::Equation { linear: String::new(), display: true, math };
    s.doc.insert_object(at, obj, props)?;
    let Some(session) = crate::next_math_session() else {
        return Err(CmdError::Failed("no equation editing session available".into()));
    };
    s.sel = Selection::caret(at.clone());
    s.math = Some(MathEdit { at: at.clone(), pos: MathPos::default(), session });
    s.set_ime_edit_outcome(ImeEditOutcome {
        classified: true,
        content_changed: true,
        state_changed: true,
        transformed: false,
        selection_changed: false,
    });
    result(s)
}

/// Enter in a formula: finishes the line (AutoCorrect, build-up) and starts the next line of the
/// block, or, on an empty last line, leaves the block and drops that line.
pub(super) fn enter(s: &mut Session) -> CmdResult {
    let m = current(s)?;
    let latex = s.math_latex;
    let next_is_formula = sibling(&m.at.path, 1).is_some_and(|p| formula_in(s, &p).is_some());
    let empty = matches!(s.doc.para_at(&m.at).and_then(|p| p.object_at(m.at.off)), Some(InlineObject::Equation { math, linear, .. }) if math.nodes.is_empty() && linear.is_empty());
    if empty && !next_is_formula {
        // Enter twice: out of the block, as from an empty list item. The empty line becomes an
        // empty paragraph for the text that follows.
        s.math = None;
        s.sel = Selection { anchor: m.at.clone(), focus: Pos { off: m.at.off + OBJ.len_utf8(), ..m.at.clone() } };
        let at = delete_selection(s)?;
        s.sel = Selection::caret(at);
        s.set_ime_edit_outcome(ImeEditOutcome {
            classified: true,
            content_changed: true,
            state_changed: true,
            transformed: false,
            selection_changed: false,
        });
        return sel_result(s);
    }
    let mut pos = m.pos.clone();
    let (_, effect) = with_eq(s, &m.at, |math, _| {
        if math.linear {
            return;
        }
        if let Some(p) = me::autocorrect(&mut math.nodes, &pos) {
            pos = p;
        }
        if let Some(p) = me::build_up(&mut math.nodes, &pos, latex) {
            pos = p;
        }
    })?;
    apply_effect(s, effect, effect.content_changed);
    let props = s.typing_props();
    let after = Pos { off: m.at.off + OBJ.len_utf8(), ..m.at.clone() };
    s.math = None;
    let line = split_para(s, &after)?;
    new_formula(s, &line, &props)
}

/// Up or Down past the top or bottom of a formula line: the block's line above or below, or, from
/// the last line going down, out of the block. `None`: not a formula, or Up from the first line
/// (the caret stays, as in an equation).
pub(super) fn leave_vertically(s: &mut Session, up: bool) -> Option<CmdResult> {
    let m = s.math.clone()?;
    if m.at.story != StoryRef::Body || !is_formula(s, &m.at) {
        return None;
    }
    let step = if up { -1 } else { 1 };
    if let Some(line) = sibling(&m.at.path, step).and_then(|p| formula_in(s, &p)) {
        let nodes = nodes_at(s, &line).unwrap_or_default();
        let pos = if up { MathPos::new(Vec::new(), me::units(&nodes)) } else { MathPos::default() };
        if let Some(edit) = s.math.as_mut() {
            edit.at = line.clone();
            edit.pos = pos;
        }
        s.sel = Selection::caret(line);
        return Some(result(s));
    }
    if up {
        return None;
    }
    // Down from the last line: to the start of the next paragraph, or a new one when the block
    // ends its container.
    s.math = None;
    if let Some(next) = sibling(&m.at.path, 1).filter(|p| s.doc.para(StoryRef::Body, p).is_some()) {
        s.sel = Selection::caret(Pos::new(StoryRef::Body, next, 0));
        return Some(sel_result(s));
    }
    // `equation.move` is pure: a new paragraph is an edit of its own, undoable.
    s.checkpoint("New Paragraph");
    let after = Pos { off: m.at.off + OBJ.len_utf8(), ..m.at };
    let made = split_para(s, &after).map(|new| {
        s.sel = Selection::caret(new);
        s.touch();
    });
    Some(made.and_then(|_| sel_result(s)))
}

fn nodes_at(s: &Session, at: &Pos) -> Option<Arg> {
    match s.doc.para_at(at)?.object_at(at.off)? {
        InlineObject::Equation { math, linear, .. } if math.nodes.is_empty() && !linear.is_empty() => Some(wordcraft_doc::math::parse_linear(linear)),
        InlineObject::Equation { math, .. } => Some(math.nodes.clone()),
        _ => None,
    }
}

/// `:` then `=` typed in a formula is the definition sign `≔`.
pub(super) fn colon_equals(nodes: &mut Arg, pos: &MathPos) -> Option<MathPos> {
    let arg = me::arg_at(nodes, &pos.path)?;
    let (mut u, mut before) = (0, None);
    for n in arg {
        if let MNode::Run(r) = n {
            for c in r.text.chars() {
                u += 1;
                if u == pos.off {
                    before = Some(c);
                }
            }
        } else {
            u += 1;
        }
    }
    if before != Some(':') {
        return None;
    }
    let p = me::delete_back(nodes, pos);
    Some(me::insert_text(nodes, &p, "≔", me::TypeStyle::default()))
}

impl Session {
    /// The lines of the formula block being edited, top to bottom: the formula paragraphs next to
    /// the one being edited in its container. Empty when no formula is being edited.
    pub fn formula_block(&self) -> Vec<Pos> {
        let Some(m) = &self.math else { return Vec::new() };
        if m.at.story != StoryRef::Body || !is_formula(self, &m.at) {
            return Vec::new();
        }
        let mut first = m.at.path.clone();
        while let Some(p) = sibling(&first, -1).filter(|p| formula_in(self, p).is_some()) {
            first = p;
        }
        let mut lines = Vec::new();
        let mut next = Some(first);
        // At most one line per paragraph of the container, so this ends.
        while let Some(at) = next.and_then(|p| formula_in(self, &p)) {
            next = sibling(&at.path, 1);
            lines.push(at);
        }
        lines
    }
}

/// Equation › Justification on a formula: a formula aligns with its paragraph, so this sets the
/// paragraph's alignment. `None`: not a formula.
pub(super) fn justify(s: &mut Session, at: &Pos, jc: wordcraft_doc::math::MathJc) -> Option<CmdResult> {
    use wordcraft_doc::math::MathJc;
    use wordcraft_doc::props::Align;
    if !is_formula(s, at) {
        return None;
    }
    let align = match jc {
        MathJc::Right => Align::Right,
        MathJc::Center | MathJc::CenterGroup => Align::Center,
        MathJc::Left => Align::Left,
    };
    let para = match s.doc.para_mut(at.story, &at.path) {
        Ok(p) => p,
        Err(e) => return Some(Err(e.into())),
    };
    if para.props.align != Some(align) {
        para.props.align = Some(align);
        para.touch();
    }
    Some(result(s))
}

/// Most formula lines calculated in one document; a document with more calculates the first ones.
pub const MAX_FORMULAS: usize = 10_000;

/// The decimal separator formulas read and write: the region's (the one chosen in WordKu, else
/// the system's).
pub(crate) fn decimal(s: &Session) -> char {
    let r = s.region();
    let tag = if r.territory.is_empty() { r.language.clone() } else { format!("{}-{}", r.language, r.territory) };
    wordcraft_doc::locale_number::decimal_separator(Some(&tag))
}

/// The formula lines of the body (tables included), in document order.
pub(crate) fn formula_lines(s: &Session) -> Vec<Pos> {
    s.doc.para_paths(StoryRef::Body).iter().filter_map(|p| formula_in(s, p)).take(MAX_FORMULAS).collect()
}

/// What is wrong with a formula line: an error (it has no value; red) or a warning (it may not
/// mean what it says; orange), and why.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct FormulaIssue {
    pub warning: bool,
    pub message: String,
}

/// A formula line as the last calculation saw it: its linear text then, and its issue.
#[derive(Clone, Debug, PartialEq)]
pub struct FormulaLine {
    pub linear: String,
    pub issue: Option<FormulaIssue>,
}

fn issue_of(o: &wordcraft_doc::math_calc::Outcome) -> Option<FormulaIssue> {
    match (&o.value, &o.warning) {
        (Err(e), _) => Some(FormulaIssue { warning: false, message: e.to_string() }),
        (Ok(_), Some(w)) => Some(FormulaIssue { warning: true, message: w.to_string() }),
        (Ok(_), None) => None,
    }
}

/// The linear text of the equation at `at`.
fn linear_at(s: &Session, at: &Pos) -> String {
    match s.doc.para_at(at).and_then(|p| p.object_at(at.off)) {
        Some(InlineObject::Equation { linear, .. }) => linear.clone(),
        _ => String::new(),
    }
}

/// Calculates every formula of the document, top to bottom (`math_calc`), and writes the results
/// that changed after their `=` (unless `write` is false). True when one changed. The formula
/// being edited keeps its caret. What each line got wrong is kept for showing
/// ([`Session::formula_marks`]).
pub(crate) fn recalculate(s: &mut Session) -> bool {
    calculate_with(s, true)
}

/// What the formulas got wrong, worked out again without writing results (after Undo or Redo,
/// which put results back with their edits).
pub(crate) fn refresh_issues(s: &mut Session) {
    calculate_with(s, false);
}

fn calculate_with(s: &mut Session, write: bool) -> bool {
    let lines = formula_lines(s);
    if lines.is_empty() {
        s.formula_issues.clear();
        return false;
    }
    let formulas: Vec<Arg> = lines.iter().map(|at| nodes_at(s, at).unwrap_or_default()).collect();
    let options = wordcraft_doc::math_calc::CalcOptions { decimal: decimal(s), digits: 3 };
    let outcomes = wordcraft_doc::math_calc::calculate(&formulas, &options);
    let mut changed = false;
    let mut issues = Vec::with_capacity(lines.len());
    for (at, outcome) in lines.iter().zip(outcomes) {
        let issue = issue_of(&outcome);
        if write
            && let Some(nodes) = outcome.rewritten
            && with_eq(s, at, |math, _| math.nodes = nodes).is_ok()
        {
            changed = true;
        }
        issues.push(FormulaLine { linear: linear_at(s, at), issue });
    }
    s.formula_issues = issues;
    if changed && let Some(m) = s.math.clone() {
        let nodes = nodes_at(s, &m.at).unwrap_or_default();
        if let Some(edit) = s.math.as_mut() {
            edit.pos = me::clamp(&nodes, &m.pos);
        }
    }
    changed
}

/// The formula line being edited, if one is.
pub(crate) fn editing(s: &Session) -> Option<Pos> {
    s.math.as_ref().map(|m| m.at.clone()).filter(|at| is_formula(s, at))
}

/// The formulas of a document, as their linear text in order: what a command must change for the
/// formulas to be calculated again.
pub(crate) fn formula_texts(doc: &wordcraft_doc::Document) -> Vec<String> {
    doc.para_paths(StoryRef::Body)
        .iter()
        .filter_map(|p| doc.para(StoryRef::Body, p))
        .filter(|p| p.text == OBJ.to_string())
        .filter_map(|p| match p.object_at(0) {
            Some(InlineObject::Equation { linear, math, .. }) if math.formula => Some(linear.clone()),
            _ => None,
        })
        .take(MAX_FORMULAS)
        .collect()
}

impl Session {
    /// The formula lines to mark, with what is wrong with them: each line whose last calculation
    /// found an error or a warning and which is still as it was then. Not the line being edited:
    /// it is marked once it is finished.
    pub fn formula_marks(&self) -> Vec<(Pos, FormulaIssue)> {
        if self.formula_issues.iter().all(|l| l.issue.is_none()) {
            return Vec::new();
        }
        let editing = editing(self);
        formula_lines(self)
            .into_iter()
            .zip(self.formula_issues.iter())
            .filter(|(at, line)| Some(at) != editing.as_ref() && line.linear == linear_at(self, at))
            .filter_map(|(at, line)| line.issue.clone().map(|i| (at, i)))
            .collect()
    }
}

/// `formula.info`: the formula at the caret (or being edited), with what is wrong with it.
pub(super) fn info(s: &mut Session, _: &Value) -> CmdResult {
    let at = editing(s).or_else(|| formula_in(s, &s.sel.focus.path).filter(|_| s.sel.focus.story == StoryRef::Body));
    let Some(at) = at else {
        return Err(CmdError::Disabled("no formula at the caret".into()));
    };
    let lines = formula_lines(s);
    let index = lines.iter().position(|p| *p == at);
    let line = index.and_then(|i| s.formula_issues.get(i)).filter(|l| l.linear == linear_at(s, &at));
    Ok(serde_json::json!({
        "linear": linear_at(s, &at),
        "line": index,
        "issue": line.and_then(|l| l.issue.clone()),
        "block": s.formula_block().len(),
    }))
}
