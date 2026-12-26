//! Formulas (Insert › Formula): display equations WordKu calculates (`warkah_doc::math_calc`).
//! A formula sits alone in a paragraph of the body (tables included; not headers, footers, text
//! boxes or notes). Consecutive formula paragraphs in one container form a block: Enter in a
//! formula starts the block's next line, Enter on an empty last line leaves the block (the empty
//! line goes), and Down from the last line leaves it too.

use serde_json::Value;
use warkah_doc::math::{Arg, MNode, Math};
use warkah_doc::math::{FormulaFormat, Notation};
use warkah_doc::math_edit::{self as me, MathPos};
use warkah_doc::para::OBJ;
use warkah_doc::{InlineObject, Path, Pos, StoryRef};

use super::{apply_effect, current, delete_selection, result, sel_result, split_para, with_eq};
use crate::{CmdError, CmdResult, ImeEditOutcome, MathEdit, Selection, Session};

/// Why Insert › Formula is off: formulas go in the body only.
pub(super) fn insertable(s: &Session) -> Option<&'static str> {
    if s.sel.focus.story != StoryRef::Body {
        return Some("formulas go in the body of the document");
    }
    crate::cmd::insert::front_page_off(s)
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
    is_formula_para(para).then(|| Pos::new(StoryRef::Body, path.clone(), 0))
}

/// Whether a paragraph is a formula line: nothing but one formula.
fn is_formula_para(para: &warkah_doc::para::Paragraph) -> bool {
    para.text.len() == OBJ.len_utf8()
        && para.text.starts_with(OBJ)
        && matches!(para.objects.first(), Some(InlineObject::Equation { math, .. }) if math.formula)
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
fn new_formula(s: &mut Session, at: &Pos, props: &warkah_doc::props::CharProps) -> CmdResult {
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
    let arg_sep = argument_separator(s);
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
            math.nodes = argument_separators(std::mem::take(&mut math.nodes), arg_sep);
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
        InlineObject::Equation { math, linear, .. } if math.nodes.is_empty() && !linear.is_empty() => Some(warkah_doc::math::parse_linear(linear)),
        InlineObject::Equation { math, .. } => Some(math.nodes.clone()),
        _ => None,
    }
}

/// `:` then `=` typed in a formula is the definition sign `≔`; `=` then `=` is the sign `⩵`
/// between the sides of an equation.
pub(super) fn double_sign(nodes: &mut Arg, pos: &MathPos) -> Option<MathPos> {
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
    let sign = match before {
        Some(':') => "≔",
        Some('=') => "⩵",
        _ => return None,
    };
    let p = me::delete_back(nodes, pos);
    Some(me::insert_text(nodes, &p, sign, me::TypeStyle::default()))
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
pub(super) fn justify(s: &mut Session, at: &Pos, jc: warkah_doc::math::MathJc) -> Option<CmdResult> {
    use warkah_doc::math::MathJc;
    use warkah_doc::props::Align;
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
    warkah_doc::locale_number::decimal_separator(Some(&tag))
}

/// The formula lines of the body (tables included), in document order.
pub(crate) fn formula_lines(s: &Session) -> Vec<Pos> {
    let lines = s.doc.paras_with_objects(StoryRef::Body).into_iter().filter(|(_, para)| is_formula_para(para));
    lines.map(|(path, _)| Pos::new(StoryRef::Body, path, 0)).take(MAX_FORMULAS).collect()
}

/// What is wrong with a formula line: an error (it has no value; red) or a warning (it may not
/// mean what it says; orange), and why.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct FormulaIssue {
    pub warning: bool,
    pub message: String,
}

/// A formula line as the last calculation saw it: its linear text then, its issue, and the
/// function it defines (its name and parameters), if it defines one.
#[derive(Clone, Debug, PartialEq)]
pub struct FormulaLine {
    pub linear: String,
    pub issue: Option<FormulaIssue>,
    pub function: Option<(String, Vec<String>)>,
    /// The variable the line defines, if it defines one.
    pub defines: Option<String>,
    /// The line's value, when it has one (not a function's definition).
    pub value: Option<warkah_doc::math_calc::Value>,
    /// The variables the line reads.
    pub uses: Vec<String>,
    /// The line is an equation (`a ⩵ b`), which has no value of its own.
    pub equation: bool,
    /// The variables it reads that the equations above were solved for, with their values.
    pub solved: Vec<(String, warkah_doc::math_calc::Value)>,
}

/// One entry of the function picker (shown beside the formula being edited): its category, what
/// it shows, the linear-format text it inserts (`⬚` an empty slot, `;` between arguments) and an
/// example.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickerItem {
    pub category: &'static str,
    pub label: &'static str,
    pub template: &'static str,
    pub example: &'static str,
}

const fn item(category: &'static str, label: &'static str, template: &'static str, example: &'static str) -> PickerItem {
    PickerItem { category, label, template, example }
}

/// The picker's categories, in order. "Your Functions" lists the functions the document defines.
pub const PICKER_CATEGORIES: &[&str] = &[
    "Roots & Powers",
    "Exponents & Logarithms",
    "Trigonometry",
    "Hyperbolic",
    "Rounding & Values",
    "Minimum & Maximum",
    "Combinatorics",
    "Constants & Angles",
    "Calculus & Series",
    "Equations",
    "Your Functions",
];

/// What the function picker offers, by category (`math_calc` calculates all of it).
pub const PICKER: &[PickerItem] = &[
    item("Roots & Powers", "√x", "√⬚", "√16 = 4"),
    item("Roots & Powers", "ⁿ√x", "√(⬚&⬚)", "∛27 = 3"),
    item("Roots & Powers", "xⁿ", "⬚^⬚", "2³ = 8"),
    item("Roots & Powers", "a/b", "⬚/⬚", "3/4 = 0.75"),
    item("Exponents & Logarithms", "exp", "exp(⬚)", "exp(0) = 1"),
    item("Exponents & Logarithms", "ln", "ln(⬚)", "ln(e) = 1"),
    item("Exponents & Logarithms", "log", "log(⬚)", "log(1000) = 3"),
    item("Exponents & Logarithms", "log base b", "log(⬚│⬚)", "log(8; 2) = 3"),
    item("Trigonometry", "sin", "sin(⬚)", "sin(30) = 0.5"),
    item("Trigonometry", "cos", "cos(⬚)", "cos(60) = 0.5"),
    item("Trigonometry", "tan", "tan(⬚)", "tan(45) = 1"),
    item("Trigonometry", "cot", "cot(⬚)", "cot(45) = 1"),
    item("Trigonometry", "sec", "sec(⬚)", "sec(60) = 2"),
    item("Trigonometry", "csc", "csc(⬚)", "csc(30) = 2"),
    item("Trigonometry", "arcsin", "arcsin(⬚)", "arcsin(0.5) = 30"),
    item("Trigonometry", "arccos", "arccos(⬚)", "arccos(0.5) = 60"),
    item("Trigonometry", "arctan", "arctan(⬚)", "arctan(1) = 45"),
    item("Trigonometry", "arccot", "arccot(⬚)", "arccot(1) = 45"),
    item("Trigonometry", "arctan(y; x)", "arctan(⬚│⬚)", "arctan(1; −1) = 135"),
    item("Hyperbolic", "sinh", "sinh(⬚)", "sinh(0) = 0"),
    item("Hyperbolic", "cosh", "cosh(⬚)", "cosh(0) = 1"),
    item("Hyperbolic", "tanh", "tanh(⬚)", "tanh(0) = 0"),
    item("Hyperbolic", "coth", "coth(⬚)", "coth(1) = 1.313"),
    item("Hyperbolic", "arsinh", "arsinh(⬚)", "arsinh(0) = 0"),
    item("Hyperbolic", "arcosh", "arcosh(⬚)", "arcosh(1) = 0"),
    item("Hyperbolic", "artanh", "artanh(⬚)", "artanh(0) = 0"),
    item("Rounding & Values", "|x|", "|⬚|", "|2 − 5| = 3"),
    item("Rounding & Values", "round", "round(⬚│⬚)", "round(2.718; 2) = 2.72"),
    item("Rounding & Values", "floor", "floor(⬚)", "floor(2.7) = 2"),
    item("Rounding & Values", "ceil", "ceil(⬚)", "ceil(2.1) = 3"),
    item("Rounding & Values", "trunc", "trunc(⬚)", "trunc(−2.7) = −2"),
    item("Rounding & Values", "sign", "sign(⬚)", "sign(−5) = −1"),
    item("Rounding & Values", "mod", "mod(⬚│⬚)", "mod(7; 3) = 1"),
    item("Minimum & Maximum", "min", "min(⬚│⬚)", "min(4; 2; 8) = 2"),
    item("Minimum & Maximum", "max", "max(⬚│⬚)", "max(4; 2; 8) = 8"),
    item("Combinatorics", "n!", "〖⬚〗!", "5! = 120"),
    item("Combinatorics", "C(n; k)", "C(⬚│⬚)", "C(5; 2) = 10"),
    item("Combinatorics", "P(n; k)", "P(⬚│⬚)", "P(5; 2) = 20"),
    item("Constants & Angles", "π", "π", "π = 3.142"),
    item("Constants & Angles", "e", "e", "e = 2.718"),
    item("Constants & Angles", "° (degrees)", "°", "sin(30°) = 0.5"),
    item("Constants & Angles", "rad (radians)", " rad", "sin(π/6 rad) = 0.5"),
    // Every slot is empty so Tab reaches each in turn: lower limit, upper limit, then what is
    // summed or integrated. The differential follows the integral; a sum starts at 1, which can
    // be changed.
    item("Calculus & Series", "∫ integral", "∫_⬚^⬚▒⬚ dx", "∫₀² x² dx = 2.667"),
    item("Calculus & Series", "∑ sum", "∑_(i=1)^⬚▒⬚", "∑ i² for i = 1…10 = 385"),
    item("Calculus & Series", "∏ product", "∏_(k=1)^⬚▒⬚", "∏ k for k = 1…5 = 120"),
    item("Calculus & Series", "d/dx derivative", "d/dx (⬚)", "x := 2, d/dx (x³) = 12"),
    item("Equations", "a == b", "⬚⩵⬚", "x + 2 == 5, then x = 3"),
    item("Your Functions", "f(x) := …", "f(x)≔⬚", "f(x) := x² + 1, then f(3) = 10"),
];

/// A picker template as the region writes it: `;` between arguments with a decimal comma, `,`
/// with a decimal point.
/// The character between a function's arguments: `;` where the decimal separator is a comma.
pub(crate) fn argument_separator(s: &Session) -> char {
    if decimal(s) == ',' { ';' } else { ',' }
}

/// `nodes` with each bracket of several arguments separated by `sep` instead of `|`.
pub(crate) fn argument_separators(nodes: Vec<MNode>, sep: char) -> Vec<MNode> {
    nodes
        .into_iter()
        .map(|n| match warkah_doc::math_linear::map_args(n, &|a| argument_separators(a, sep)) {
            MNode::Delim { beg, end, sep: Some('|'), grow, shp_match, elems } if elems.len() > 1 => {
                MNode::Delim { beg, end, sep: Some(sep), grow, shp_match, elems }
            }
            other => other,
        })
        .collect()
}

pub fn picker_template(s: &Session, template: &str) -> String {
    if decimal(s) == '.' { template.replace(';', ",") } else { template.to_string() }
}

fn issue_of(o: &warkah_doc::math_calc::Outcome) -> Option<FormulaIssue> {
    match (&o.value, &o.warning) {
        (Err(e), _) => Some(FormulaIssue { warning: false, message: e.to_string() }),
        (Ok(_), Some(w)) => Some(FormulaIssue { warning: true, message: w.to_string() }),
        (Ok(_), None) => None,
    }
}

/// Whether a formula holds nothing but spaces.
fn is_blank(nodes: &[MNode]) -> bool {
    nodes.iter().all(|n| matches!(n, MNode::Run(r) if r.text.trim().is_empty()))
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
    let base = calc_options(s);
    let options: Vec<_> = lines.iter().map(|at| with_format(base, format_at(s, at))).collect();
    let outcomes = warkah_doc::math_calc::calculate_each(&formulas, &options);
    let mut changed = false;
    let mut issues = Vec::with_capacity(lines.len());
    for ((at, outcome), nodes) in lines.iter().zip(outcomes).zip(&formulas) {
        // An empty line (one left behind in a block) is not wrong, only empty.
        let issue = if is_blank(nodes) { None } else { issue_of(&outcome) };
        if write
            && let Some(nodes) = outcome.rewritten
            && with_eq(s, at, |math, _| math.nodes = nodes).is_ok()
        {
            changed = true;
        }
        let function = outcome.function.clone().map(|f| (f, outcome.params.clone()));
        let value = outcome.value.as_ref().ok().filter(|_| function.is_none() && !outcome.equation).cloned();
        issues.push(FormulaLine {
            linear: linear_at(s, at),
            issue,
            function,
            defines: outcome.defines,
            value,
            uses: outcome.uses,
            equation: outcome.equation,
            solved: outcome.solved,
        });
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
pub(crate) fn formula_texts(doc: &warkah_doc::Document) -> Vec<String> {
    doc.paras_with_objects(StoryRef::Body)
        .into_iter()
        .filter(|(_, p)| is_formula_para(p))
        .filter_map(|(_, p)| match p.objects.first() {
            Some(InlineObject::Equation { linear, .. }) => Some(linear.clone()),
            _ => None,
        })
        .take(MAX_FORMULAS)
        .collect()
}

impl Session {
    /// The functions the document's formulas define (as the last calculation found them), by
    /// name, with their parameters: the function picker's "Your Functions".
    pub fn formula_functions(&self) -> Vec<(String, Vec<String>)> {
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        for (name, params) in self.formula_issues.iter().filter_map(|l| l.function.clone()) {
            out.retain(|(n, _)| *n != name);
            out.push((name, params));
        }
        out.sort();
        out
    }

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

/// A formula line in the Formula pane: its place in the document's formulas (`line`, for
/// `formula.goto`), where it is, its text and what the last calculation found wrong with it.
#[derive(Clone, Debug, PartialEq)]
pub struct OverviewLine {
    pub line: usize,
    pub at: Pos,
    pub text: String,
    pub issue: Option<FormulaIssue>,
}

/// Where a variable is defined, or an equation was solved for it: its block (from 0), its line in the document's formulas, and the
/// value it got there (`None`: the definition has an error).
#[derive(Clone, Debug, PartialEq)]
pub struct Definition {
    pub block: usize,
    pub line: usize,
    /// The value as written in its unit.
    pub value: Option<f64>,
    /// Its unit (`kN/m`); empty for a plain number.
    pub unit: String,
    /// Found from the equations above the line, not defined by it.
    pub solved: bool,
}

/// A variable of the document's formulas, for the Formula pane's Variables tab.
#[derive(Clone, Debug, PartialEq)]
pub struct FormulaVariable {
    pub name: String,
    /// Every definition, top to bottom; the last one's value is the variable's value below it.
    pub definitions: Vec<Definition>,
    /// How many lines read it.
    pub uses: usize,
    /// A line above its first definition reads it.
    pub used_before_defined: bool,
}

/// The document's formulas, by block, and their variables by name: what the Formula pane shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FormulaOverview {
    pub blocks: Vec<Vec<OverviewLine>>,
    pub variables: Vec<FormulaVariable>,
}

/// A formula's linear text, easier to read: `L≔6` as `L := 6`, `M=q·L^2/8=11,25` as
/// `M = q·L^2/8 = 11,25`.
fn readable(linear: &str) -> String {
    let mut out = String::with_capacity(linear.len() + 8);
    for c in linear.chars() {
        match c {
            '≔' => out.push_str(" := "),
            '=' => out.push_str(" = "),
            '⩵' => out.push_str(" == "),
            // A unit's thin space and the mark of a unit chosen for a result.
            '\u{2009}' => out.push(' '),
            '\u{2060}' => {}
            // Linear-format marks that are not read as text: an n-ary's body and its brackets.
            '▒' => out.push(' '),
            '〖' => out.push('('),
            '〗' => out.push(')'),
            _ => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Session {
    /// A formula value written as results are written (the region's decimal separator, 3
    /// decimals; a very large or small one as `1,5·10^9`).
    pub fn formula_number(&self, v: f64) -> String {
        let options = calc_options(self);
        warkah_doc::math::to_linear(&warkah_doc::math_calc::format_value(&warkah_doc::math_calc::Value::plain(v), &options))
    }

    /// The document's formula blocks and variables (the Formula pane). Lines and blocks are as the
    /// document is now; issues, values and uses as the last calculation found them.
    pub fn formula_overview(&self) -> FormulaOverview {
        let lines = formula_lines(self);
        let mut blocks: Vec<Vec<OverviewLine>> = Vec::new();
        let mut last: Option<&Path> = None;
        for (i, at) in lines.iter().enumerate() {
            let calculated = self.formula_issues.get(i);
            let linear = linear_at(self, at);
            let issue = calculated.filter(|l| l.linear == linear).and_then(|l| l.issue.clone());
            let line = OverviewLine { line: i, at: at.clone(), text: readable(&linear), issue };
            match blocks.last_mut() {
                Some(block) if last.and_then(|p| sibling(p, 1)).as_ref() == Some(&at.path) => block.push(line),
                _ => blocks.push(vec![line]),
            }
            last = Some(&at.path);
        }
        let block_of = |line: usize| blocks.iter().position(|b| b.iter().any(|l| l.line == line)).unwrap_or(0);
        let mut variables: Vec<FormulaVariable> = Vec::new();
        for (i, l) in self.formula_issues.iter().enumerate().take(lines.len()) {
            let defined = l.defines.iter().map(|name| (name, l.value.as_ref(), false));
            let solved = l.solved.iter().map(|(name, value)| (name, Some(value), true));
            for (name, value, solved) in defined.chain(solved) {
                let definition = Definition {
                    block: block_of(i),
                    line: i,
                    value: value.map(warkah_doc::math_calc::Value::shown),
                    unit: value.map(|v| v.unit.text()).unwrap_or_default(),
                    solved,
                };
                match variables.iter_mut().find(|v| v.name == *name) {
                    // A value found again, the same, is not another.
                    Some(v)
                        if solved && v.definitions.last().is_some_and(|d| d.solved && d.value == definition.value && d.unit == definition.unit) => {}
                    Some(v) => v.definitions.push(definition),
                    None => {
                        variables.push(FormulaVariable { name: name.clone(), definitions: vec![definition], uses: 0, used_before_defined: false })
                    }
                }
            }
        }
        for v in &mut variables {
            let first = v.definitions.first().map_or(0, |d| d.line);
            for (i, l) in self.formula_issues.iter().enumerate().take(lines.len()) {
                if l.uses.contains(&v.name) {
                    v.uses += 1;
                    // An equation can name a variable before it has a value.
                    v.used_before_defined |= i < first && !l.equation;
                }
            }
        }
        variables.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.name.cmp(&b.name)));
        FormulaOverview { blocks, variables }
    }
}

/// `formula.goto`: edit the document's formula line `line` (from 0, in document order, as the
/// Formula pane and `formula.info` count them).
pub(super) fn goto(s: &mut Session, v: &Value) -> CmdResult {
    let n = v.get("line").and_then(Value::as_u64).ok_or_else(|| CmdError::Params("line: the formula line's number, from 0".into()))?;
    let lines = formula_lines(s);
    let at = usize::try_from(n).ok().and_then(|n| lines.get(n)).cloned().ok_or_else(|| CmdError::Params(format!("no formula line {n}")))?;
    s.math = None;
    s.sel = Selection::caret(at);
    super::edit(s, &serde_json::json!({}))
}

/// The units the formula picker offers, by category (`warkah_doc::math_units`).
pub use warkah_doc::math_units::PICKER_UNITS;

/// The unit `text` as a unit run reads it: one of the picker's, or another unit expression of
/// known units. `°` and `rad` are angles.
fn unit_text(text: &str) -> Result<String, CmdError> {
    let t = text.trim();
    if matches!(t, "°" | "rad") {
        return Ok(t.to_string());
    }
    warkah_doc::math_units::Unit::parse(t).map(|u| u.text()).map_err(|_| CmdError::Params(format!("{t} is not a unit formulas know")))
}

/// `formula.insertUnit`: a unit at the caret of the formula being edited (`{"unit": "kN/m"}`).
pub(super) fn insert_unit(s: &mut Session, v: &Value) -> CmdResult {
    let text = unit_text(crate::p::req_str(v, "unit")?)?;
    let m = current(s)?;
    if !is_formula(s, &m.at) {
        return Err(CmdError::Disabled("units go in formulas".into()));
    }
    let mut pos = m.pos.clone();
    let (_, effect) = with_eq(s, &m.at, |math, _| {
        pos = me::insert_nodes(&mut math.nodes, &pos, vec![warkah_doc::math_calc::unit_run(&text, false)]);
    })?;
    if let Some(m) = s.math.as_mut() {
        m.pos = pos;
    }
    apply_effect(s, effect, false);
    result(s)
}

/// Where the top-level `=` that shows a result ends in `nodes`: the index of the run holding it
/// and the byte after it. `None` when the formula shows no result.
fn result_start(nodes: &[MNode]) -> Option<(usize, usize)> {
    for (i, n) in nodes.iter().enumerate() {
        let MNode::Run(r) = n else { continue };
        if r.nor || warkah_doc::math_calc::is_unit_run(r) {
            continue;
        }
        let mut prev = None;
        for (b, c) in r.text.char_indices() {
            // `:=` defines; an `=` alone shows the result.
            if c == '=' && prev != Some(':') {
                return Some((i, b + c.len_utf8()));
            }
            prev = Some(c);
        }
    }
    None
}

impl Session {
    /// For the formula being edited, when it shows a result with a unit: the unit it is written
    /// in, whether that one was chosen, and the units of the picker it could be shown in.
    pub fn formula_result_units(&self) -> Option<(String, bool, Vec<String>)> {
        let at = editing(self)?;
        let lines = formula_lines(self);
        let line = lines.iter().position(|p| *p == at).and_then(|i| self.formula_issues.get(i))?;
        let value = line.value.as_ref()?;
        let nodes = nodes_at(self, &at)?;
        let (node, _) = result_start(&nodes)?;
        let written: Option<&warkah_doc::math::MRun> = nodes.iter().skip(node + 1).find_map(|n| match n {
            MNode::Run(r) if warkah_doc::math_calc::is_unit_run(r) => Some(r),
            _ => None,
        });
        let chosen = written.is_some_and(|r| r.text.contains(warkah_doc::math_calc::CHOSEN_UNIT));
        let shown = written.and_then(|r| warkah_doc::math_units::Unit::parse(&r.text).ok()).unwrap_or_else(|| value.unit.clone());
        let kind = shown.dim();
        if shown.is_none() {
            return None;
        }
        let mut choices: Vec<String> = Vec::new();
        for (_, units) in PICKER_UNITS {
            for u in units.iter() {
                if let Ok(unit) = warkah_doc::math_units::Unit::parse(u)
                    && unit.dim() == kind
                    && !unit.is_scale()
                    && !choices.iter().any(|c| c == u)
                {
                    choices.push((*u).to_string());
                }
            }
        }
        Some((shown.text(), chosen, choices))
    }

    /// Whether the caret of the formula being edited is in its result (after its `=`).
    pub fn formula_caret_in_result(&self) -> bool {
        let Some(m) = &self.math else { return false };
        if editing(self).is_none() {
            return false;
        }
        let Some(nodes) = nodes_at(self, &m.at) else { return false };
        let Some((node, byte)) = result_start(&nodes) else { return false };
        let Some(first) = m.pos.path.first() else {
            let before: usize = nodes.iter().take(node).map(|n| me::units(std::slice::from_ref(n))).sum();
            let inside = match nodes.get(node) {
                Some(MNode::Run(r)) => r.text.get(..byte).map_or(0, |t| t.chars().count()),
                _ => 0,
            };
            return m.pos.off >= before + inside;
        };
        first.0 > node
    }
}

/// `formula.resultUnit`: show the result of the formula being edited in `unit` (one of its kind),
/// or in its own unit again (`"auto"`). The formulas are calculated again.
pub(super) fn result_unit(s: &mut Session, v: &Value) -> CmdResult {
    let wanted = crate::p::req_str(v, "unit")?.trim().to_string();
    let chosen = if wanted == "auto" { None } else { Some(unit_text(&wanted)?) };
    let m = current(s)?;
    if !is_formula(s, &m.at) {
        return Err(CmdError::Disabled("not a formula".into()));
    }
    let nodes = nodes_at(s, &m.at).unwrap_or_default();
    let Some((node, byte)) = result_start(&nodes) else {
        return Err(CmdError::Disabled("the formula shows no result".into()));
    };
    // What follows the `=` goes; the calculation writes the result in the unit chosen.
    let mut kept: Arg = nodes.iter().take(node).cloned().collect();
    if let Some(MNode::Run(r)) = nodes.get(node) {
        let mut r = r.clone();
        r.text = r.text.get(..byte).unwrap_or(&r.text).to_string();
        kept.push(MNode::Run(r));
    }
    if let Some(u) = &chosen {
        kept.push(warkah_doc::math_calc::unit_run(u, true));
    }
    let end = MathPos { path: Vec::new(), off: me::units(&kept) };
    let (_, effect) = with_eq(s, &m.at, |math, _| math.nodes = kept)?;
    if let Some(m) = s.math.as_mut() {
        m.pos = end;
    }
    apply_effect(s, effect, false);
    recalculate(s);
    result(s)
}

/// The name of the document property that holds the document's formula settings.
pub const SETTINGS_PROPERTY: &str = "WarkahFormula";
/// [`SETTINGS_PROPERTY`] as WordKu 2.1.0 and earlier wrote it. Still read; a change to the settings
/// writes them under the new name and removes this one.
pub const SETTINGS_PROPERTY_OLD: &str = "WordKuFormula";

/// The document's formula settings: how results are written unless a formula says otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormulaSettings {
    /// Most decimals shown (0 to 15; trailing zeros are dropped).
    pub digits: u8,
    pub notation: Notation,
    /// Thousands grouped as the region writes them.
    pub thousands: bool,
}

impl Default for FormulaSettings {
    fn default() -> Self {
        FormulaSettings { digits: 3, notation: Notation::Auto, thousands: true }
    }
}

fn notation_name(n: Notation) -> &'static str {
    match n {
        Notation::Auto => "auto",
        Notation::Scientific => "scientific",
        Notation::Engineering => "engineering",
    }
}

fn notation_of(name: &str) -> Option<Notation> {
    match name.trim() {
        "auto" => Some(Notation::Auto),
        "scientific" => Some(Notation::Scientific),
        "engineering" => Some(Notation::Engineering),
        _ => None,
    }
}

impl FormulaSettings {
    /// As kept in the document property: `digits=3;notation=auto;thousands=1`.
    fn text(&self) -> String {
        format!("digits={};notation={};thousands={}", self.digits, notation_name(self.notation), u8::from(self.thousands))
    }

    /// What [`FormulaSettings::text`] wrote; what can't be read keeps its default.
    fn read(text: &str) -> FormulaSettings {
        let mut f = FormulaSettings::default();
        for part in text.split(';') {
            match part.split_once('=').map(|(k, v)| (k.trim(), v.trim())) {
                Some(("digits", v)) => f.digits = v.parse::<u8>().ok().filter(|d| *d <= 15).unwrap_or(f.digits),
                Some(("notation", v)) => f.notation = notation_of(v).unwrap_or(f.notation),
                Some(("thousands", v)) => f.thousands = v != "0",
                _ => {}
            }
        }
        f
    }
}

impl Session {
    /// The document's formula settings (its `WarkahFormula` property, or `WordKuFormula` in a file WordKu wrote, else the defaults).
    pub fn formula_settings(&self) -> FormulaSettings {
        let props = &self.doc.custom_props;
        props
            .iter()
            .find(|p| p.name == SETTINGS_PROPERTY)
            .or_else(|| props.iter().find(|p| p.name == SETTINGS_PROPERTY_OLD))
            .map(|p| FormulaSettings::read(&p.value))
            .unwrap_or_default()
    }

    /// The own result settings of the formula being edited, if one is.
    pub fn formula_format(&self) -> Option<FormulaFormat> {
        editing(self).map(|at| format_at(self, &at))
    }
}

/// How the document's formulas read and write numbers.
fn calc_options(s: &Session) -> warkah_doc::math_calc::CalcOptions {
    let f = s.formula_settings();
    warkah_doc::math_calc::CalcOptions { decimal: decimal(s), digits: f.digits, degrees: true, notation: f.notation, thousands: f.thousands }
}

/// `options` with a formula's own settings.
fn with_format(mut options: warkah_doc::math_calc::CalcOptions, f: FormulaFormat) -> warkah_doc::math_calc::CalcOptions {
    if let Some(d) = f.digits {
        options.digits = d.min(15);
    }
    if let Some(n) = f.notation {
        options.notation = n;
    }
    options
}

/// The own result settings of the formula at `at`.
fn format_at(s: &Session, at: &Pos) -> FormulaFormat {
    match s.doc.para(StoryRef::Body, &at.path).and_then(|p| p.object_at(at.off)) {
        Some(InlineObject::Equation { math, .. }) => math.format,
        _ => FormulaFormat::default(),
    }
}

/// `formula.settings`: the document's formula settings (`{"digits"?: 0–15, "notation"?:
/// "auto" | "scientific" | "engineering", "thousands"?: bool}`). The formulas are calculated again.
pub(super) fn settings(s: &mut Session, v: &Value) -> CmdResult {
    let mut f = s.formula_settings();
    if let Some(d) = v.get("digits") {
        f.digits = d.as_u64().filter(|d| *d <= 15).and_then(|d| u8::try_from(d).ok()).ok_or_else(|| CmdError::Params("digits: 0 to 15".into()))?;
    }
    if let Some(n) = v.get("notation") {
        f.notation = n.as_str().and_then(notation_of).ok_or_else(|| CmdError::Params("notation: auto, scientific or engineering".into()))?;
    }
    if let Some(t) = v.get("thousands") {
        f.thousands = t.as_bool().ok_or_else(|| CmdError::Params("thousands: true or false".into()))?;
    }
    let text = f.text();
    s.doc.custom_props.retain(|p| p.name != SETTINGS_PROPERTY_OLD);
    match s.doc.custom_props.iter_mut().find(|p| p.name == SETTINGS_PROPERTY) {
        Some(p) => p.value = text,
        None => s.doc.custom_props.push(warkah_doc::CustomProp {
            name: SETTINGS_PROPERTY.into(),
            kind: "lpwstr".into(),
            value: text,
            ..Default::default()
        }),
    }
    recalculate(s);
    result(s)
}

/// `formula.format`: the own result settings of the formula being edited (`{"digits"?: 0–15 or
/// null, "notation"?: … or null}`; null follows the document). The formulas are calculated again.
pub(super) fn format(s: &mut Session, v: &Value) -> CmdResult {
    let m = current(s)?;
    if !is_formula(s, &m.at) {
        return Err(CmdError::Disabled("not a formula".into()));
    }
    let mut f = format_at(s, &m.at);
    if let Some(d) = v.get("digits") {
        f.digits = match d {
            Value::Null => None,
            d => Some(
                d.as_u64()
                    .filter(|d| *d <= 15)
                    .and_then(|d| u8::try_from(d).ok())
                    .ok_or_else(|| CmdError::Params("digits: 0 to 15, or null".into()))?,
            ),
        };
    }
    if let Some(n) = v.get("notation") {
        f.notation = match n {
            Value::Null => None,
            n => Some(n.as_str().and_then(notation_of).ok_or_else(|| CmdError::Params("notation: auto, scientific, engineering, or null".into()))?),
        };
    }
    let (_, effect) = with_eq(s, &m.at, |math, _| math.format = f)?;
    apply_effect(s, effect, false);
    recalculate(s);
    result(s)
}
