//! Formulas: equations WordKu calculates, in the manner of a worksheet. A formula either defines
//! a variable (`x := 5`, `y := 2·x + 1`) or shows a value (`y =`, `x² + 1 =`), whose result is
//! written after the `=`. Formulas are calculated in document order, so a formula sees the
//! variables defined above it.
//!
//! This module works on the equation tree alone ([`Arg`]): it reads each formula, calculates it
//! and gives back the formula with its result written in. Which equations are formulas, and
//! writing the results into the document, is the caller's.
//!
//! What a formula can hold: decimal numbers (written with [`CalcOptions::decimal`]), variables
//! (a letter followed by letters and digits, `L_total`, or a name with a subscript, `F₁`), `+`
//! `−` `·` `×` `*` `/` `÷`, powers (superscripts and `^`), fractions, square and nth roots, and
//! parentheses. A number before a name or a parenthesis multiplies it (`2x`, `3(a + b)`); two names
//! side by side are one name (`ab`), as in a worksheet, not a product.

use std::collections::HashMap;

use crate::math::{Arg, MNode, MRun, ScriptKind};

/// Deepest nesting of structures and parentheses read; deeper formulas are an error.
const MAX_NESTING: usize = 64;

/// Longest variable name, in characters.
const MAX_NAME: usize = 64;

/// How formulas read and write numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CalcOptions {
    /// The decimal separator: `,` in Indonesian, `.` in English (the region's,
    /// [`crate::locale_number::decimal_separator`]).
    pub decimal: char,
    /// Most digits shown after the decimal separator; trailing zeros are dropped.
    pub digits: u8,
}

impl Default for CalcOptions {
    fn default() -> Self {
        CalcOptions { decimal: '.', digits: 3 }
    }
}

/// Why a formula has no value.
#[derive(Clone, Debug, PartialEq)]
pub enum CalcError {
    /// Neither `:=` nor `=`: nothing to define or show.
    NothingToDo,
    /// A definition whose left side isn't a single name (`2x := 5`).
    BadName,
    /// Nothing to calculate (`x :=`, `=`).
    Empty,
    /// A variable not defined above this formula.
    Undefined(String),
    /// A name not defined above this formula whose letters are (`ab`, with `a` and `b`
    /// defined): `product` is how to write their product, `a·b`.
    UndefinedProduct { name: String, product: String },
    /// A character or structure a formula can't read.
    Unexpected(String),
    /// Operators or operands out of place (`2 + · 3`, `(2`).
    Syntax,
    /// Division by zero.
    DivisionByZero,
    /// A result that isn't a finite number (too large, or the root of a negative number).
    NotANumber,
    /// Nested deeper than [`MAX_NESTING`].
    TooDeep,
}

impl std::fmt::Display for CalcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CalcError::NothingToDo => write!(f, "A formula needs := to define a variable or = to show a value"),
            CalcError::BadName => write!(f, "Only a variable name can be defined"),
            CalcError::Empty => write!(f, "Nothing to calculate"),
            CalcError::Undefined(name) => write!(f, "{name} is not defined above this formula"),
            CalcError::UndefinedProduct { name, product } => write!(f, "{name} is not defined above this formula; for a product, write {product}"),
            CalcError::Unexpected(what) => write!(f, "{what} can't be calculated"),
            CalcError::Syntax => write!(f, "The formula is incomplete or has an operator out of place"),
            CalcError::DivisionByZero => write!(f, "Division by zero"),
            CalcError::NotANumber => write!(f, "The result is not a number"),
            CalcError::TooDeep => write!(f, "The formula is nested too deeply"),
        }
    }
}

/// A formula's value. A struct of its own so units can join the number later.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Value {
    pub number: f64,
}

/// What calculating one formula gave.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// The variable defined, if the formula defines one.
    pub defines: Option<String>,
    /// The formula's value, or why it has none.
    pub value: Result<Value, CalcError>,
    /// The formula with its result written after its `=`, when it shows one and the result
    /// differs from what is written there now. `None` leaves the formula as it is (a definition,
    /// an unchanged result, or an error: an error keeps the result written before).
    pub rewritten: Option<Arg>,
    /// Something that may not be what was meant, though the formula calculates.
    pub warning: Option<CalcWarning>,
}

/// A formula that calculates, but may not mean what it says.
#[derive(Clone, Debug, PartialEq)]
pub enum CalcWarning {
    /// A name that is also a product of variables (`ab`, with `ab`, `a` and `b` all defined): the
    /// name is used. `product` is the other reading, `a·b`.
    Ambiguous { name: String, product: String },
    /// A variable defined again with another value; `before` is the value it had.
    Redefined { name: String, before: f64 },
}

impl std::fmt::Display for CalcWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CalcWarning::Ambiguous { name, product } => write!(f, "{name} is read as one variable; for a product, write {product}"),
            CalcWarning::Redefined { name, .. } => write!(f, "{name} is defined again with another value"),
        }
    }
}

/// Calculates `formulas` in order, each seeing the variables the formulas before it defined, and
/// gives one [`Outcome`] for each.
pub fn calculate(formulas: &[Arg], options: &CalcOptions) -> Vec<Outcome> {
    let mut vars: HashMap<String, Value> = HashMap::new();
    formulas
        .iter()
        .map(|f| {
            let mut outcome = calculate_one(f, &vars, options);
            if let Some(name) = &outcome.defines
                && let (Some(before), Ok(v)) = (vars.get(name), &outcome.value)
                && before.number != v.number
                && outcome.warning.is_none()
            {
                outcome.warning = Some(CalcWarning::Redefined { name: name.clone(), before: before.number });
            }
            if let Some(name) = &outcome.defines {
                match outcome.value {
                    Ok(v) => {
                        vars.insert(name.clone(), v);
                    }
                    // A definition that fails leaves its variable undefined, so later formulas
                    // don't quietly use an older value.
                    Err(_) => {
                        vars.remove(name);
                    }
                }
            }
            outcome
        })
        .collect()
}

fn calculate_one(formula: &Arg, vars: &HashMap<String, Value>, options: &CalcOptions) -> Outcome {
    let parts = match split(formula) {
        Ok(p) => p,
        Err(e) => return Outcome { defines: None, value: Err(e), rewritten: None, warning: None },
    };
    let defines = match &parts.name {
        Some(name) => match read_name(name, options) {
            Ok(n) => Some(n),
            Err(e) => return Outcome { defines: None, value: Err(e), rewritten: None, warning: None },
        },
        None => None,
    };
    let toks = tokens(&parts.expr, options, 0);
    let mut value = toks.as_ref().map_err(Clone::clone).and_then(|t| Parser { toks: t, pos: 0, vars, depth: 0 }.whole());
    // `ab` undefined where `a` and `b` are: a product was probably meant.
    if let Err(CalcError::Undefined(name)) = &value
        && let Some(product) = product_of(name, vars)
    {
        value = Err(CalcError::UndefinedProduct { name: name.clone(), product });
    }
    // `ab` defined, and `a` and `b` too: the name is read, but the product may have been meant.
    let warning = toks.ok().and_then(|t| {
        let mut used = Vec::new();
        names(&t, &mut used, 0);
        used.into_iter()
            .find_map(|name| product_of(&name, vars).filter(|_| vars.contains_key(&name)).map(|product| CalcWarning::Ambiguous { name, product }))
    });
    let rewritten = match (&value, parts.shown) {
        (Ok(v), Some(at)) => {
            let mut nodes: Arg = formula.iter().take(at.node).cloned().collect();
            if let Some(MNode::Run(r)) = formula.get(at.node) {
                let mut kept = r.clone();
                kept.text = r.text.get(..at.end).unwrap_or(&r.text).to_string();
                nodes.push(MNode::Run(kept));
            }
            let result = format_value(*v, options);
            let written = cut(formula, (at.node, at.end), None);
            if reads_as(&written) == reads_as(&result) {
                None
            } else {
                nodes.extend(result);
                Some(nodes)
            }
        }
        _ => None,
    };
    Outcome { defines, value, rewritten, warning }
}

/// Where the `=` that shows the result ends: in top-level node `node`, a run, at byte `end`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shown {
    node: usize,
    end: usize,
}

/// A formula split at its `:=` and `=`.
struct Parts {
    /// The nodes before `:=`.
    name: Option<Arg>,
    /// The nodes to calculate: after `:=` (if any), before `=` (if any).
    expr: Arg,
    /// The `=` after which the result goes.
    shown: Option<Shown>,
}

/// Splits a formula at its first top-level `:=` (or `≔`) and the first top-level `=` after it.
/// What follows the `=` is the result written before, which is replaced.
fn split(formula: &Arg) -> Result<Parts, CalcError> {
    // Top-level characters as (node, byte offset, char), so `:=` split across runs is found.
    let chars: Vec<(usize, usize, char)> = formula
        .iter()
        .enumerate()
        .filter_map(|(i, n)| match n {
            MNode::Run(r) if !r.nor => Some(r.text.char_indices().map(move |(b, c)| (i, b, c))),
            _ => None,
        })
        .flatten()
        .collect();
    let mut define: Option<(usize, usize, usize, usize)> = None; // start node/byte, end node/byte
    let mut equals: Option<(usize, usize)> = None;
    let mut k = 0;
    while k < chars.len() {
        let Some(&(node, byte, c)) = chars.get(k) else { break };
        let next = chars.get(k + 1).map(|&(_, _, c)| c);
        if define.is_none() && equals.is_none() && (c == '≔' || (c == ':' && next == Some('='))) {
            let wide = if c == '≔' { 0 } else { 1 };
            let (end_node, end_byte, end_c) = chars.get(k + wide).copied().unwrap_or((node, byte, c));
            define = Some((node, byte, end_node, end_byte + end_c.len_utf8()));
            k += wide + 1;
            continue;
        }
        if c == '=' && equals.is_none() {
            equals = Some((node, byte));
            break;
        }
        k += 1;
    }
    if define.is_none() && equals.is_none() {
        return Err(CalcError::NothingToDo);
    }
    let name = define.map(|(n, b, _, _)| cut(formula, (0, 0), Some((n, b))));
    let expr_from = define.map(|(_, _, n, b)| (n, b)).unwrap_or((0, 0));
    let expr = cut(formula, expr_from, equals);
    let shown = equals.map(|(node, byte)| Shown { node, end: byte + '='.len_utf8() });
    Ok(Parts { name, expr, shown })
}

/// `a·b` for a name of two or more letters that are each a defined variable (`ab`).
fn product_of(name: &str, vars: &HashMap<String, Value>) -> Option<String> {
    let letters: Vec<String> = name.chars().map(String::from).collect();
    (letters.len() > 1 && letters.iter().all(|l| vars.contains_key(l))).then(|| letters.join("·"))
}

/// The variable names `toks` read, structures included.
fn names(toks: &[Tok], out: &mut Vec<String>, depth: usize) {
    if depth > MAX_NESTING {
        return;
    }
    for t in toks {
        match t {
            Tok::Name(n) => out.push(n.clone()),
            Tok::Group(e) => expr_names(e, out, depth + 1),
            _ => {}
        }
    }
}

fn expr_names(e: &Expr, out: &mut Vec<String>, depth: usize) {
    if depth > MAX_NESTING {
        return;
    }
    match e {
        Expr::Var(n) => out.push(n.clone()),
        Expr::Bin(_, l, r) | Expr::Root(l, r) => {
            expr_names(l, out, depth + 1);
            expr_names(r, out, depth + 1);
        }
        Expr::Toks(t) => names(t, out, depth + 1),
        Expr::Num(_) => {}
    }
}

/// `formula` between (node, byte) `from` and `to` (`None`: to the end), cutting runs at those
/// bytes; a structure at `to`'s node is left out.
fn cut(formula: &Arg, from: (usize, usize), to: Option<(usize, usize)>) -> Arg {
    let mut out = Arg::new();
    for (i, n) in formula.iter().enumerate() {
        if i < from.0 || to.is_some_and(|t| i > t.0) {
            continue;
        }
        match n {
            MNode::Run(r) => {
                let start = if i == from.0 { from.1 } else { 0 };
                let end = match to {
                    Some(t) if i == t.0 => t.1,
                    _ => r.text.len(),
                };
                if let Some(text) = r.text.get(start..end)
                    && !text.is_empty()
                {
                    out.push(MNode::Run(MRun { text: text.to_string(), ..r.clone() }));
                }
            }
            _ if to.is_some_and(|t| i == t.0) => {}
            other => out.push(other.clone()),
        }
    }
    out
}

/// Math nodes compared as they read: adjacent runs joined, spaces ignored, structures as they are.
fn reads_as(arg: &Arg) -> Vec<Result<String, &MNode>> {
    let mut out: Vec<Result<String, &MNode>> = Vec::new();
    for n in arg {
        match n {
            MNode::Run(r) => {
                let text: String = r.text.chars().filter(|c| !c.is_whitespace()).collect();
                match out.last_mut() {
                    Some(Ok(prev)) => prev.push_str(&text),
                    _ => out.push(Ok(text)),
                }
            }
            other => out.push(Err(other)),
        }
    }
    out.retain(|x| x.as_ref().map_or(true, |t| !t.is_empty()));
    out
}

/// The variable a definition's left side names.
fn read_name(name: &Arg, options: &CalcOptions) -> Result<String, CalcError> {
    match tokens(name, options, 0)?.as_slice() {
        [Tok::Name(n)] => Ok(n.clone()),
        [] => Err(CalcError::Empty),
        _ => Err(CalcError::BadName),
    }
}

/// A formula read into tokens. Structures (fractions, powers, roots) are read into
/// sub-expressions on the way.
#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Name(String),
    Op(char),
    Open,
    Close,
    /// A structure's expression, already read.
    Group(Expr),
}

#[derive(Clone, Debug, PartialEq)]
enum Expr {
    Num(f64),
    Var(String),
    Bin(char, Box<Expr>, Box<Expr>),
    /// `index`th root of the radicand.
    Root(Box<Expr>, Box<Expr>),
    /// Tokens to parse once the variables are known (a structure's argument).
    Toks(Vec<Tok>),
}

fn tokens(arg: &Arg, options: &CalcOptions, depth: usize) -> Result<Vec<Tok>, CalcError> {
    if depth > MAX_NESTING {
        return Err(CalcError::TooDeep);
    }
    let mut out = Vec::new();
    for node in arg {
        match node {
            MNode::Run(r) => run_tokens(&r.text, options, &mut out)?,
            MNode::Frac { num, den, .. } => {
                let num = Expr::Toks(tokens(num, options, depth + 1)?);
                let den = Expr::Toks(tokens(den, options, depth + 1)?);
                out.push(Tok::Group(Expr::Bin('/', Box::new(num), Box::new(den))));
            }
            MNode::Script { kind: ScriptKind::Sub, base, sub, .. } => {
                // `F₁`: a name with a subscript is a name of its own.
                let name = match tokens(base, options, depth + 1)?.as_slice() {
                    [Tok::Name(n)] => n.clone(),
                    _ => return Err(CalcError::Unexpected("A subscript".into())),
                };
                out.push(Tok::Name(subscripted(&name, sub)?));
            }
            MNode::Script { kind: ScriptKind::Sup, base, sup, .. } => {
                let base = Expr::Toks(tokens(base, options, depth + 1)?);
                let exp = Expr::Toks(tokens(sup, options, depth + 1)?);
                out.push(Tok::Group(Expr::Bin('^', Box::new(base), Box::new(exp))));
            }
            MNode::Script { kind: ScriptKind::SubSup, base, sub, sup } => {
                let name = match tokens(base, options, depth + 1)?.as_slice() {
                    [Tok::Name(n)] => n.clone(),
                    _ => return Err(CalcError::Unexpected("A subscript".into())),
                };
                let base = Expr::Var(subscripted(&name, sub)?);
                let exp = Expr::Toks(tokens(sup, options, depth + 1)?);
                out.push(Tok::Group(Expr::Bin('^', Box::new(base), Box::new(exp))));
            }
            MNode::Rad { deg, e, .. } => {
                let deg = if deg.is_empty() { Expr::Num(2.0) } else { Expr::Toks(tokens(deg, options, depth + 1)?) };
                let e = Expr::Toks(tokens(e, options, depth + 1)?);
                out.push(Tok::Group(Expr::Root(Box::new(deg), Box::new(e))));
            }
            MNode::Delim { beg, end, elems, .. } if matches!((beg, end), (Some('('), Some(')')) | (Some('['), Some(']'))) => {
                let [one] = elems.as_slice() else {
                    return Err(CalcError::Unexpected("A list in parentheses".into()));
                };
                out.push(Tok::Group(Expr::Toks(tokens(one, options, depth + 1)?)));
            }
            MNode::Boxed { e } | MNode::Phant { e, .. } => out.extend(tokens(e, options, depth + 1)?),
            other => return Err(CalcError::Unexpected(structure_name(other).into())),
        }
    }
    Ok(out)
}

/// `name_sub`: the subscript is read as plain characters (letters and digits).
fn subscripted(name: &str, sub: &Arg) -> Result<String, CalcError> {
    let mut s = format!("{name}_");
    for n in sub {
        let MNode::Run(r) = n else {
            return Err(CalcError::Unexpected("A structure in a subscript".into()));
        };
        for c in r.text.chars().filter(|c| !c.is_whitespace()) {
            if !c.is_alphanumeric() {
                return Err(CalcError::Unexpected(format!("“{c}” in a subscript")));
            }
            s.push(c);
        }
    }
    if s.ends_with('_') || s.chars().count() > MAX_NAME {
        return Err(CalcError::BadName);
    }
    Ok(s)
}

fn structure_name(n: &MNode) -> &'static str {
    match n {
        MNode::Nary { .. } => "A sum or integral",
        MNode::Func { .. } => "A function",
        MNode::Matrix { .. } => "A matrix",
        MNode::Delim { .. } => "These brackets",
        MNode::Script { .. } => "A pre-script",
        MNode::EqArr { .. } => "An equation array",
        _ => "This structure",
    }
}

fn run_tokens(text: &str, options: &CalcOptions, out: &mut Vec<Tok>) -> Result<(), CalcError> {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let next = chars.get(i + 1).copied();
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || (c == options.decimal && next.is_some_and(|n| n.is_ascii_digit())) {
            let mut s = String::new();
            let mut seen_decimal = false;
            while let Some(&d) = chars.get(i) {
                if d.is_ascii_digit() {
                    s.push(d);
                } else if d == options.decimal && !seen_decimal && chars.get(i + 1).is_some_and(|n| n.is_ascii_digit()) {
                    seen_decimal = true;
                    s.push('.');
                } else {
                    break;
                }
                i += 1;
            }
            let n: f64 = s.parse().map_err(|_| CalcError::Syntax)?;
            out.push(Tok::Num(n));
        } else if c.is_alphabetic() {
            let mut s = String::new();
            while let Some(&d) = chars.get(i) {
                if d.is_alphanumeric() || d == '_' {
                    s.push(d);
                    i += 1;
                } else {
                    break;
                }
            }
            if s.chars().count() > MAX_NAME || s.ends_with('_') {
                return Err(CalcError::BadName);
            }
            out.push(Tok::Name(s));
        } else {
            let tok = match c {
                '+' => Tok::Op('+'),
                '-' | '−' => Tok::Op('-'),
                '*' | '·' | '×' | '⋅' | '∙' => Tok::Op('*'),
                '/' | '÷' | '∕' => Tok::Op('/'),
                '^' => Tok::Op('^'),
                '(' | '[' => Tok::Open,
                ')' | ']' => Tok::Close,
                other => return Err(CalcError::Unexpected(format!("“{other}”"))),
            };
            out.push(tok);
            i += 1;
        }
    }
    Ok(())
}

/// A precedence-climbing parser that calculates as it reads.
struct Parser<'a> {
    toks: &'a [Tok],
    pos: usize,
    vars: &'a HashMap<String, Value>,
    depth: usize,
}

impl Parser<'_> {
    fn whole(mut self) -> Result<Value, CalcError> {
        if self.toks.is_empty() {
            return Err(CalcError::Empty);
        }
        let v = self.sum()?;
        if self.pos != self.toks.len() {
            return Err(CalcError::Syntax);
        }
        finite(v)
    }

    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn sum(&mut self) -> Result<f64, CalcError> {
        let mut v = self.product()?;
        while let Some(Tok::Op(op @ ('+' | '-'))) = self.peek() {
            let op = *op;
            self.pos += 1;
            let r = self.product()?;
            v = if op == '+' { v + r } else { v - r };
        }
        Ok(v)
    }

    fn product(&mut self) -> Result<f64, CalcError> {
        let mut v = self.unary()?;
        loop {
            match self.peek() {
                Some(Tok::Op(op @ ('*' | '/'))) => {
                    let op = *op;
                    self.pos += 1;
                    let r = self.unary()?;
                    v = binary(op, v, r)?;
                }
                // A number before a name, a parenthesis or a structure multiplies it (`2x`,
                // `3(a + b)`, `2√x`), and so does a closing parenthesis before one (`(a)(b)`).
                Some(Tok::Name(_) | Tok::Open | Tok::Group(_) | Tok::Num(_)) if self.implicit_product() => {
                    let r = self.unary()?;
                    v *= r;
                }
                _ => return Ok(v),
            }
        }
    }

    /// Whether the token just read can multiply the next one without an operator.
    fn implicit_product(&self) -> bool {
        let prev = self.pos.checked_sub(1).and_then(|p| self.toks.get(p));
        match (prev, self.peek()) {
            // `2 3` is a mistake, not 6.
            (_, Some(Tok::Num(_))) => false,
            (Some(Tok::Num(_) | Tok::Close | Tok::Group(_)), Some(_)) => true,
            // `x(…)` and `x y` are not products: names have no implicit multiplication after them.
            _ => false,
        }
    }

    fn unary(&mut self) -> Result<f64, CalcError> {
        match self.peek() {
            Some(Tok::Op('-')) => {
                self.pos += 1;
                Ok(-self.unary()?)
            }
            Some(Tok::Op('+')) => {
                self.pos += 1;
                self.unary()
            }
            _ => self.power(),
        }
    }

    fn power(&mut self) -> Result<f64, CalcError> {
        let base = self.atom()?;
        if let Some(Tok::Op('^')) = self.peek() {
            self.pos += 1;
            // Right-associative, and binds tighter than a leading minus on its exponent.
            let exp = self.unary()?;
            return binary('^', base, exp);
        }
        Ok(base)
    }

    fn atom(&mut self) -> Result<f64, CalcError> {
        let tok = self.peek().cloned().ok_or(CalcError::Syntax)?;
        self.pos += 1;
        match tok {
            Tok::Num(n) => Ok(n),
            Tok::Name(name) => self.vars.get(&name).map(|v| v.number).ok_or(CalcError::Undefined(name)),
            Tok::Open => {
                self.depth += 1;
                if self.depth > MAX_NESTING {
                    return Err(CalcError::TooDeep);
                }
                let v = self.sum()?;
                self.depth -= 1;
                match self.peek() {
                    Some(Tok::Close) => {
                        self.pos += 1;
                        Ok(v)
                    }
                    _ => Err(CalcError::Syntax),
                }
            }
            Tok::Group(e) => self.expr(&e),
            Tok::Op(_) | Tok::Close => Err(CalcError::Syntax),
        }
    }

    fn expr(&mut self, e: &Expr) -> Result<f64, CalcError> {
        self.depth += 1;
        if self.depth > MAX_NESTING {
            return Err(CalcError::TooDeep);
        }
        let v = match e {
            Expr::Num(n) => Ok(*n),
            Expr::Var(name) => self.vars.get(name).map(|v| v.number).ok_or_else(|| CalcError::Undefined(name.clone())),
            Expr::Bin(op, l, r) => {
                let l = self.expr(l)?;
                let r = self.expr(r)?;
                binary(*op, l, r)
            }
            Expr::Root(index, radicand) => {
                let n = self.expr(index)?;
                let x = self.expr(radicand)?;
                root(n, x)
            }
            Expr::Toks(toks) => {
                let inner = Parser { toks, pos: 0, vars: self.vars, depth: self.depth };
                inner.whole().map(|v| v.number)
            }
        };
        self.depth -= 1;
        v
    }
}

fn binary(op: char, l: f64, r: f64) -> Result<f64, CalcError> {
    match op {
        '+' => Ok(l + r),
        '-' => Ok(l - r),
        '*' => Ok(l * r),
        '/' if r == 0.0 => Err(CalcError::DivisionByZero),
        '/' => Ok(l / r),
        '^' => Ok(l.powf(r)),
        _ => Err(CalcError::Syntax),
    }
}

/// The `n`th root of `x`; an odd root of a negative number is negative (∛−8 = −2).
fn root(n: f64, x: f64) -> Result<f64, CalcError> {
    if n == 0.0 {
        return Err(CalcError::DivisionByZero);
    }
    if x < 0.0 && n.fract() == 0.0 && (n as i64) % 2 != 0 {
        return Ok(-(-x).powf(1.0 / n));
    }
    Ok(x.powf(1.0 / n))
}

fn finite(v: f64) -> Result<Value, CalcError> {
    if v.is_finite() { Ok(Value { number: v }) } else { Err(CalcError::NotANumber) }
}

/// The result as math nodes: `11`, `2,5`, `−0,333`, or `1,5·10⁸` for very large and very small
/// numbers.
pub fn format_value(v: Value, options: &CalcOptions) -> Arg {
    let x = if v.number == 0.0 { 0.0 } else { v.number };
    let digits = usize::from(options.digits.min(15));
    let abs = x.abs();
    if abs != 0.0 && (abs >= 1e15 || abs < 10f64.powi(-(digits as i32))) {
        let mut exp = abs.log10().floor() as i32;
        let mut mantissa = x / 10f64.powi(exp);
        // Rounding may carry the mantissa to 10 (9,9996 → 10,000).
        if plain(mantissa, digits, options.decimal).trim_start_matches('−') == "10" {
            mantissa /= 10.0;
            exp += 1;
        }
        return vec![
            MNode::Run(MRun::new(format!("{}·", plain(mantissa, digits, options.decimal)))),
            MNode::Script {
                kind: ScriptKind::Sup,
                base: vec![MNode::Run(MRun::new("10"))],
                sub: Vec::new(),
                sup: vec![MNode::Run(MRun::new(exp.to_string().replace('-', "−")))],
            },
        ];
    }
    vec![MNode::Run(MRun::new(plain(x, digits, options.decimal)))]
}

/// `x` rounded to `digits` decimals, trailing zeros dropped, with `decimal` and a real minus.
fn plain(x: f64, digits: usize, decimal: char) -> String {
    let s = format!("{x:.digits$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    let s = if s == "-0" { "0".to_string() } else { s };
    s.replace('-', "−").replace('.', &decimal.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::FracKind;

    fn run(s: &str) -> MNode {
        MNode::Run(MRun::new(s))
    }

    fn texts(formulas: &[&str], options: &CalcOptions) -> Vec<Outcome> {
        let formulas: Vec<Arg> = formulas.iter().map(|f| vec![run(f)]).collect();
        calculate(&formulas, options)
    }

    fn shown(o: &Outcome) -> String {
        o.rewritten.as_ref().map(|a| a.iter().map(|n| if let MNode::Run(r) = n { r.text.as_str() } else { "□" }).collect()).unwrap_or_default()
    }

    #[test]
    fn definitions_are_seen_by_the_formulas_below() {
        let out = texts(&["x := 5", "y := 2·x + 1", "y =", "x^2 + 1 ="], &CalcOptions::default());
        assert_eq!(out[0].defines.as_deref(), Some("x"));
        assert_eq!(out[1].value, Ok(Value { number: 11.0 }));
        assert_eq!(shown(&out[2]), "y =11");
        assert_eq!(shown(&out[3]), "x^2 + 1 =26");
    }

    #[test]
    fn a_variable_used_above_its_definition_is_undefined() {
        let out = texts(&["y =", "y := 3"], &CalcOptions::default());
        assert_eq!(out[0].value, Err(CalcError::Undefined("y".into())));
        assert_eq!(out[0].rewritten, None, "an error keeps the result written before");
    }

    #[test]
    fn the_old_result_after_the_equals_is_replaced() {
        let out = texts(&["a := 2", "a·3 = 5"], &CalcOptions::default());
        assert_eq!(shown(&out[1]), "a·3 =6");
        // An unchanged result leaves the formula alone.
        let out = texts(&["a := 2", "a·3 =6"], &CalcOptions::default());
        assert_eq!(out[1].rewritten, None);
        assert_eq!(out[1].value, Ok(Value { number: 6.0 }));
    }

    #[test]
    fn a_definition_can_show_its_value() {
        let out = texts(&["r := 2", "A := 3·r^2 = 0"], &CalcOptions::default());
        assert_eq!(out[1].defines.as_deref(), Some("A"));
        assert_eq!(shown(&out[1]), "A := 3·r^2 =12");
    }

    #[test]
    fn the_decimal_separator_follows_the_options() {
        let comma = CalcOptions { decimal: ',', digits: 3 };
        let out = texts(&["x := 2,5", "x·3 =", "1/3 ="], &comma);
        assert_eq!(shown(&out[1]), "x·3 =7,5");
        assert_eq!(shown(&out[2]), "1/3 =0,333");
        let out = texts(&["x := 2.5", "x·3 ="], &CalcOptions::default());
        assert_eq!(shown(&out[1]), "x·3 =7.5");
        // With a decimal comma, a point is not part of a number.
        assert!(matches!(texts(&["2.5 ="], &comma)[0].value, Err(CalcError::Unexpected(_))));
    }

    #[test]
    fn precedence_parentheses_and_implicit_products() {
        let d = CalcOptions::default();
        let value = |s: &str| texts(&["a := 3", "b := 4", s], &d)[2].value.clone();
        assert_eq!(value("2 + 3·4 ="), Ok(Value { number: 14.0 }));
        assert_eq!(value("(2 + 3)·4 ="), Ok(Value { number: 20.0 }));
        assert_eq!(value("2a + b ="), Ok(Value { number: 10.0 }));
        assert_eq!(value("2(a + b) ="), Ok(Value { number: 14.0 }));
        assert_eq!(value("−a^2 ="), Ok(Value { number: -9.0 }));
        assert_eq!(value("2^3^2 ="), Ok(Value { number: 512.0 }));
        assert_eq!(value("12/b/3 ="), Ok(Value { number: 1.0 }));
        // Two names side by side are one name, as in a worksheet.
        assert_eq!(value("ab ="), Err(CalcError::UndefinedProduct { name: "ab".into(), product: "a·b".into() }));
        assert_eq!(value("ac ="), Err(CalcError::Undefined("ac".into())));
        assert_eq!(value("2 3 ="), Err(CalcError::Syntax));
        assert_eq!(value("2 + ·3 ="), Err(CalcError::Syntax));
        assert_eq!(value("(2 ="), Err(CalcError::Syntax));
    }

    #[test]
    fn structures_calculate() {
        let d = CalcOptions::default();
        let x = vec![run("x := 9")];
        let frac = vec![MNode::Frac { kind: FracKind::Bar, num: vec![run("x + 1")], den: vec![run("2")] }, run("=")];
        let sup = vec![MNode::Script { kind: ScriptKind::Sup, base: vec![run("x")], sub: vec![], sup: vec![run("2")] }, run("=")];
        let rad = vec![MNode::Rad { deg: vec![], deg_hide: true, e: vec![run("x")] }, run("=")];
        let cube = vec![MNode::Rad { deg: vec![run("3")], deg_hide: false, e: vec![run("−8")] }, run("=")];
        let paren = vec![
            run("2"),
            MNode::Delim { beg: Some('('), end: Some(')'), sep: None, grow: true, shp_match: false, elems: vec![vec![run("x − 4")]] },
            run("="),
        ];
        let out = calculate(&[x, frac, sup, rad, cube, paren], &d);
        let values: Vec<_> = out.iter().skip(1).map(|o| o.value.clone().map(|v| v.number)).collect();
        assert_eq!(values, [Ok(5.0), Ok(81.0), Ok(3.0), Ok(-2.0), Ok(10.0)]);
    }

    #[test]
    fn subscripted_names_are_names_of_their_own() {
        let f1 = vec![MNode::Script { kind: ScriptKind::Sub, base: vec![run("F")], sub: vec![run("1")], sup: vec![] }, run(" := 4")];
        let f2 = vec![run("F_2 := 6")];
        let sum = vec![MNode::Script { kind: ScriptKind::Sub, base: vec![run("F")], sub: vec![run("1")], sup: vec![] }, run(" + F_2 =")];
        let out = calculate(&[f1, f2, sum], &CalcOptions::default());
        assert_eq!(out[0].defines.as_deref(), Some("F_1"));
        assert_eq!(out[2].value, Ok(Value { number: 10.0 }));
    }

    #[test]
    fn define_split_across_runs_and_the_colon_equals_sign() {
        let a = vec![run("k :"), run("= 7")];
        let b = vec![run("m ≔ k + 1")];
        let c = vec![run("m =")];
        let out = calculate(&[a, b, c], &CalcOptions::default());
        assert_eq!(out[0].defines.as_deref(), Some("k"));
        assert_eq!(out[2].value, Ok(Value { number: 8.0 }));
    }

    #[test]
    fn errors_are_reported_not_panicked() {
        let d = CalcOptions::default();
        let one = |s: &str| texts(&[s], &d)[0].value.clone();
        assert_eq!(one("1/0 ="), Err(CalcError::DivisionByZero));
        assert_eq!(one("(−1)^0.5 ="), Err(CalcError::NotANumber));
        assert_eq!(one("10^400 ="), Err(CalcError::NotANumber));
        assert_eq!(one("2x := 5"), Err(CalcError::BadName));
        assert_eq!(one("x :="), Err(CalcError::Empty));
        assert_eq!(one("1 + 2"), Err(CalcError::NothingToDo));
        assert!(matches!(one("3 % 2 ="), Err(CalcError::Unexpected(_))));
        // A failed definition leaves its variable undefined below it.
        let out = texts(&["x := 1", "x := 1/0", "x ="], &d);
        assert_eq!(out[2].value, Err(CalcError::Undefined("x".into())));
    }

    #[test]
    fn deep_nesting_is_an_error() {
        let mut arg = vec![run("1")];
        for _ in 0..200 {
            arg = vec![MNode::Delim { beg: Some('('), end: Some(')'), sep: None, grow: true, shp_match: false, elems: vec![arg] }];
        }
        arg.push(run("="));
        assert_eq!(calculate(&[arg], &CalcOptions::default())[0].value, Err(CalcError::TooDeep));
        let deep = format!("{}1{} =", "(".repeat(200), ")".repeat(200));
        assert_eq!(texts(&[&deep], &CalcOptions::default())[0].value, Err(CalcError::TooDeep));
    }

    #[test]
    fn results_are_rounded_and_large_ones_use_powers_of_ten() {
        let d = CalcOptions::default();
        let f = |x: f64| {
            format_value(Value { number: x }, &d)
                .iter()
                .map(|n| match n {
                    MNode::Run(r) => r.text.clone(),
                    MNode::Script { base, sup, .. } => {
                        let text = |a: &Arg| a.iter().map(|s| if let MNode::Run(r) = s { r.text.as_str() } else { "" }).collect::<String>();
                        format!("{}^{}", text(base), text(sup))
                    }
                    _ => String::new(),
                })
                .collect::<String>()
        };
        assert_eq!(f(11.0), "11");
        assert_eq!(f(2.5), "2.5");
        assert_eq!(f(-1.0 / 3.0), "−0.333");
        assert_eq!(f(-0.0001 + 0.0001), "0");
        assert_eq!(f(1.5e20), "1.5·10^20");
        assert_eq!(f(2.5e-5), "2.5·10^−5");
        assert_eq!(f(9.9996e20), "1·10^21");
    }

    /// Formulas typed at random never panic, whatever they hold.
    #[test]
    fn random_formulas_never_panic() {
        let alphabet: Vec<char> = "0123456789.,:=≔+-−·×*/÷^()[]xyzF_ ²√%𝑥\u{0}".chars().collect();
        let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..5000 {
            let len = (next() % 24) as usize;
            let text: String = (0..len).map(|_| alphabet[(next() % alphabet.len() as u64) as usize]).collect();
            let decimal = if next() % 2 == 0 { '.' } else { ',' };
            let options = CalcOptions { decimal, digits: (next() % 20) as u8 };
            let formulas = vec![vec![run("x := 2")], vec![run(&text)], vec![run(&text), run("=")]];
            let _ = calculate(&formulas, &options);
        }
    }

    #[test]
    fn ambiguous_names_and_new_values_are_warnings() {
        let d = CalcOptions::default();
        let out = texts(&["a := 2", "b := 3", "ab := 10", "ab =", "a := 2", "a := 4", "a·b ="], &d);
        assert_eq!(out[3].value, Ok(Value { number: 10.0 }), "the name is read");
        assert_eq!(out[3].warning, Some(CalcWarning::Ambiguous { name: "ab".into(), product: "a·b".into() }));
        assert_eq!(out[4].warning, None, "the same value again");
        assert_eq!(out[5].warning, Some(CalcWarning::Redefined { name: "a".into(), before: 2.0 }));
        assert_eq!(out[6].warning, None);
        assert_eq!(out[6].value, Ok(Value { number: 12.0 }));
    }
}
