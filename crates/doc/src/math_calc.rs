//! Formulas: equations WordKu calculates, in the manner of a worksheet. A formula defines a
//! variable (`x := 5`, `y := 2·x + 1`) or a function (`f(x) := x² + 1`, `M(q; L) := q·L²/8`), or
//! shows a value (`y =`, `f(3) =`), whose result is written after the `=`. Formulas are calculated
//! in document order, so a formula sees the variables and functions defined above it.
//!
//! This module works on the equation tree alone ([`Arg`]): it reads each formula, calculates it
//! and gives back the formula with its result written in. Which equations are formulas, and
//! writing the results into the document, is the caller's.
//!
//! An equation (`Va − Vb ⩵ 0`, typed `==`) states that its two sides are equal. It defines nothing
//! by itself: when a formula below it reads a variable that isn't defined, the equations above
//! are solved for it ([`solve`]).
//!
//! What a formula can hold:
//! - decimal numbers (written with [`CalcOptions::decimal`]) and the constants `π` and `e`;
//! - variables (a letter followed by letters and digits, `L_total`, or a name with a subscript,
//!   `F₁`); two names side by side are one name (`ab`), as in a worksheet, not a product;
//! - `+ − · × * / ÷`, powers (superscripts and `^`), fractions, square and nth roots,
//!   parentheses, `|x|`, `n!`, and `°` and `rad` after an angle;
//! - the functions of [`FUNCTIONS`] (`sin(30)`, `log(100)`, `log(8; 2)`, `max(a; b; c)`), and
//!   the functions defined above; their arguments are separated by `;`, or by `,` where the
//!   decimal separator is a point;
//! - definite integrals (`∫₀² x² dx`), sums and products over a range (`∑ᵢ₌₁¹⁰ i²`), and the
//!   derivative at a variable's value (`d/dx (x³)`), all calculated numerically.
//!
//! A number before a name, a parenthesis or a structure multiplies it (`2x`, `3(a + b)`).
//! Angles are in degrees unless [`CalcOptions::degrees`] is off.

use std::cell::Cell;
use std::collections::HashMap;

use crate::math::{Arg, MNode, MRun, MSty, Notation, ScriptKind};
use crate::math_units::{Unit, UnitError};

mod solve;

/// Deepest nesting of structures, parentheses and function calls read; deeper is an error.
const MAX_NESTING: usize = 64;

/// Longest variable name, in characters.
const MAX_NAME: usize = 64;

/// Most work one formula may do (values read, function calls, integration steps): a recursive
/// function or a huge sum is an error, not a hang. A formula is calculated on the interface's
/// thread, so this keeps the worst one to a fraction of a second.
const MAX_WORK: u64 = 200_000;

/// Most equations of a document that are solved; the ones after are marked as an error.
const MAX_EQUATIONS: usize = 1_000;

/// The sign between the two sides of an equation (typed `==`).
pub const EQUATION_SIGN: char = '⩵';

/// Most terms of one sum or product.
const MAX_TERMS: i64 = 100_000;

/// The functions every formula knows: (name, fewest and most values it takes, `None`: no most,
/// category for the picker, what it does).
pub const FUNCTIONS: &[(&str, usize, Option<usize>, &str, &str)] = &[
    ("exp", 1, Some(1), "Exponents & Logarithms", "e to the power of x"),
    ("ln", 1, Some(1), "Exponents & Logarithms", "natural logarithm"),
    ("log", 1, Some(2), "Exponents & Logarithms", "logarithm, base 10 or the base given"),
    ("sqrt", 1, Some(1), "Roots & Powers", "square root"),
    ("sin", 1, Some(1), "Trigonometry", "sine"),
    ("cos", 1, Some(1), "Trigonometry", "cosine"),
    ("tan", 1, Some(1), "Trigonometry", "tangent"),
    ("cot", 1, Some(1), "Trigonometry", "cotangent"),
    ("sec", 1, Some(1), "Trigonometry", "secant"),
    ("csc", 1, Some(1), "Trigonometry", "cosecant"),
    ("arcsin", 1, Some(1), "Trigonometry", "arcsine"),
    ("arccos", 1, Some(1), "Trigonometry", "arccosine"),
    ("arctan", 1, Some(2), "Trigonometry", "arctangent; with two values y and x, the angle of the point (x, y)"),
    ("arccot", 1, Some(1), "Trigonometry", "arccotangent"),
    ("sinh", 1, Some(1), "Hyperbolic", "hyperbolic sine"),
    ("cosh", 1, Some(1), "Hyperbolic", "hyperbolic cosine"),
    ("tanh", 1, Some(1), "Hyperbolic", "hyperbolic tangent"),
    ("coth", 1, Some(1), "Hyperbolic", "hyperbolic cotangent"),
    ("arsinh", 1, Some(1), "Hyperbolic", "inverse hyperbolic sine"),
    ("arcosh", 1, Some(1), "Hyperbolic", "inverse hyperbolic cosine"),
    ("artanh", 1, Some(1), "Hyperbolic", "inverse hyperbolic tangent"),
    ("abs", 1, Some(1), "Rounding & Values", "absolute value"),
    ("round", 1, Some(2), "Rounding & Values", "rounded, to the decimals given"),
    ("floor", 1, Some(1), "Rounding & Values", "rounded down"),
    ("ceil", 1, Some(1), "Rounding & Values", "rounded up"),
    ("trunc", 1, Some(1), "Rounding & Values", "the whole part"),
    ("sign", 1, Some(1), "Rounding & Values", "−1, 0 or 1"),
    ("mod", 2, Some(2), "Rounding & Values", "remainder of x divided by y"),
    ("min", 1, None, "Minimum & Maximum", "the smallest value"),
    ("max", 1, None, "Minimum & Maximum", "the largest value"),
    ("C", 2, Some(2), "Combinatorics", "combinations of k from n"),
    ("P", 2, Some(2), "Combinatorics", "permutations of k from n"),
];

/// How formulas read and write numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CalcOptions {
    /// The decimal separator: `,` in Indonesian, `.` in English (the region's,
    /// [`crate::locale_number::decimal_separator`]). With a decimal comma, a function's
    /// arguments are separated by `;`.
    pub decimal: char,
    /// Most digits shown after the decimal separator; trailing zeros are dropped.
    pub digits: u8,
    /// Angles in degrees (`sin(30) = 0,5`; `rad` after an angle in radians); off, in radians
    /// (`°` after an angle in degrees).
    pub degrees: bool,
    /// How large and small results are written.
    pub notation: Notation,
    /// Thousands grouped in results (`1.234.567,5` with a decimal comma, `1,234,567.5` with a
    /// decimal point).
    pub thousands: bool,
}

impl Default for CalcOptions {
    fn default() -> Self {
        CalcOptions { decimal: '.', digits: 3, degrees: true, notation: Notation::Auto, thousands: false }
    }
}

/// Why a formula has no value.
#[derive(Clone, Debug, PartialEq)]
pub enum CalcError {
    /// Neither `:=` nor `=`: nothing to define or show.
    NothingToDo,
    /// A definition whose left side isn't a name or a function's name and parameters.
    BadName,
    /// Nothing to calculate (`x :=`, `=`).
    Empty,
    /// A variable not defined above this formula.
    Undefined(String),
    /// A name not defined above this formula whose letters are (`ab`, with `a` and `b`
    /// defined): `product` is how to write their product, `a·b`.
    UndefinedProduct { name: String, product: String },
    /// A name used as a function (`g(2)`) that is none.
    NotAFunction(String),
    /// A function given too few or too many values: its name, and how many it takes.
    Arguments(String, String),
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
    /// More work than [`MAX_WORK`] (a function calling itself, a sum of millions of terms).
    TooMuchWork,
    /// An integral without `dx` (or `dt`…) at the end of what it integrates.
    NoDifferential,
    /// An integral without limits: only definite integrals have a value.
    Indefinite,
    /// A sum or product whose start isn't `i = …`, or whose limits aren't whole numbers.
    BadRange,
    /// A function definition followed by `=`: a function has no value to show.
    FunctionValue,
    /// Units of different kinds added or compared (`6 m + 2 kN`): both units.
    UnitMismatch(String, String),
    /// A number without a unit added to one with a unit (`6 m + 2`): the unit.
    Unitless(String),
    /// A function given a value with a unit where it needs a plain number (`ln(6 m)`).
    NeedsNoUnit(String),
    /// A unit formulas don't know.
    UnknownUnit(String),
    /// A power or root that leaves a unit with a fractional power (`√(6 m)`).
    UnitPower,
    /// The unit chosen for the result is of another kind than the result's: both units.
    ResultUnit { chosen: String, unit: String },
    /// No value of the variable satisfies the equations above.
    NoSolution(String),
    /// The equations above don't fix the variable: `others` are unknown too (none: they hold for
    /// more than single values).
    NotDetermined { name: String, others: Vec<String> },
    /// Equations above that can't all hold: the variable they were solved for.
    Contradiction(String),
    /// More than [`MAX_EQUATIONS`] equations in the document.
    TooManyEquations,
    /// Within the solver only: this unit, which holds units of unknowns, must be none.
    #[doc(hidden)]
    UnitRelation(Unit),
}

impl std::fmt::Display for CalcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CalcError::NothingToDo => write!(f, "A formula needs := to define a variable or = to show a value"),
            CalcError::BadName => {
                write!(f, "Only a variable, or a function and its parameters, can be defined; type == between the sides of an equation")
            }
            CalcError::Empty => write!(f, "Nothing to calculate"),
            CalcError::Undefined(name) => write!(f, "{name} is not defined above this formula"),
            CalcError::UndefinedProduct { name, product } => write!(f, "{name} is not defined above this formula; for a product, write {product}"),
            CalcError::NotAFunction(name) => write!(f, "{name} is not a function"),
            CalcError::Arguments(name, takes) => write!(f, "{name} takes {takes}"),
            CalcError::Unexpected(what) => write!(f, "{what} can't be calculated"),
            CalcError::Syntax => write!(f, "The formula is incomplete or has an operator out of place"),
            CalcError::DivisionByZero => write!(f, "Division by zero"),
            CalcError::NotANumber => write!(f, "The result is not a number"),
            CalcError::TooDeep => write!(f, "The formula is nested too deeply"),
            CalcError::TooMuchWork => write!(f, "Too much to calculate (a function that calls itself, or too many terms)"),
            CalcError::NoDifferential => write!(f, "An integral needs dx (or the variable it integrates over) at its end"),
            CalcError::Indefinite => write!(f, "Only an integral with limits has a value"),
            CalcError::BadRange => write!(f, "A sum or product needs i = start below it and whole numbers as its limits"),
            CalcError::FunctionValue => write!(f, "A function has no value to show"),
            CalcError::UnitMismatch(a, b) => write!(f, "{a} and {b} are units of different kinds"),
            CalcError::Unitless(u) => write!(f, "A number without a unit is added to one in {u}"),
            CalcError::NeedsNoUnit(name) => write!(f, "{name} takes a number without a unit"),
            CalcError::UnknownUnit(u) => write!(f, "{u} is not a unit formulas know"),
            CalcError::UnitPower => write!(f, "The power or root leaves a unit with a fractional power"),
            CalcError::ResultUnit { chosen, unit } => write!(f, "The result is in {unit}, which can't be shown in {chosen}"),
            CalcError::NoSolution(name) => write!(f, "No value of {name} satisfies the equations above"),
            CalcError::NotDetermined { name, others } if others.is_empty() => write!(f, "The equations above don't determine {name}"),
            CalcError::NotDetermined { name, others } => {
                write!(f, "Too few equations above to find {name}; not defined either: {}", others.join(", "))
            }
            CalcError::Contradiction(name) => write!(f, "The equations above contradict each other; no value of {name} satisfies them all"),
            CalcError::TooManyEquations => write!(f, "Too many equations in this document"),
            CalcError::UnitRelation(_) => write!(f, "The units don't match"),
        }
    }
}

/// A formula's value: a number in SI units of its unit's kind, and the unit it is written in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Value {
    /// In SI units (kelvin for a temperature): `2 kN` is 2000.
    pub number: f64,
    /// The units it is written in; none for a plain number.
    pub unit: Unit,
    /// A temperature (`30 °C`), not a difference of temperatures (`30 °C − 20 °C`).
    pub absolute: bool,
}

impl Value {
    /// A number without a unit.
    pub fn plain(number: f64) -> Value {
        Value { number, ..Value::default() }
    }

    /// The number written in `unit` (one of the value's kind): `2000` N in kN is 2.
    pub fn shown_in(&self, unit: &Unit) -> f64 {
        match unit.temperature() {
            Some(t) if self.absolute => (self.number - t.offset) / t.factor,
            _ => self.number / unit.factor(),
        }
    }

    /// The number written in its own unit.
    pub fn shown(&self) -> f64 {
        self.shown_in(&self.unit)
    }

    /// The value with `number` written in its own unit.
    fn with_shown(&self, number: f64) -> Value {
        let number = match self.unit.temperature() {
            Some(t) if self.absolute => number * t.factor + t.offset,
            _ => number * self.unit.factor(),
        };
        Value { number, ..self.clone() }
    }

    /// A temperature read as a difference (for products and functions): `30 °C` is 30 K.
    fn relative(&self) -> Value {
        match self.unit.temperature() {
            Some(t) if self.absolute => Value { number: self.number - t.offset, unit: self.unit.clone(), absolute: false },
            _ => Value { absolute: false, ..self.clone() },
        }
    }

    fn is_plain_number(&self) -> bool {
        self.unit.dim() == [0; 7] && !self.unit.has_unknown()
    }
}

fn unit_error(e: UnitError) -> CalcError {
    match e {
        UnitError::Unknown(u) => CalcError::UnknownUnit(u),
        UnitError::Power => CalcError::UnitPower,
    }
}

/// Whether a math run is a unit: upright and literal, as the formula picker inserts units.
pub fn is_unit_run(r: &MRun) -> bool {
    r.lit && r.sty == Some(MSty::Plain)
}

/// Marks a unit run as the unit chosen for a result (invisible; the run holds the unit after it).
pub const CHOSEN_UNIT: char = '\u{2060}';
/// Before a unit: a thin space after the number.
pub const UNIT_SPACE: char = '\u{2009}';

/// The run that writes `unit` (chosen for a result when `chosen`).
pub fn unit_run(unit: &str, chosen: bool) -> MNode {
    let mut text = String::from(UNIT_SPACE);
    if chosen {
        text.push(CHOSEN_UNIT);
    }
    text.push_str(unit);
    MNode::Run(MRun { text, sty: Some(MSty::Plain), lit: true, ..MRun::default() })
}

/// What calculating one formula gave.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// The variable defined, if the formula defines one.
    pub defines: Option<String>,
    /// The function defined, if the formula defines one (its value is then 0).
    pub function: Option<String>,
    /// The defined function's parameters.
    pub params: Vec<String>,
    /// The formula's value, or why it has none.
    pub value: Result<Value, CalcError>,
    /// The formula with its result written after its `=`, when it shows one and the result
    /// differs from what is written there now. `None` leaves the formula as it is (a definition,
    /// an unchanged result, or an error: an error keeps the result written before).
    pub rewritten: Option<Arg>,
    /// Something that may not be what was meant, though the formula calculates.
    pub warning: Option<CalcWarning>,
    /// The variables the formula reads, each once, in order (not a function's parameters, nor
    /// the functions it calls).
    pub uses: Vec<String>,
    /// The formula is an equation (`a ⩵ b`): it has no value of its own (`value` is then 0).
    pub equation: bool,
    /// The variables it reads that the equations above were solved for, with their values.
    pub solved: Vec<(String, Value)>,
}

/// A formula that calculates, but may not mean what it says.
#[derive(Clone, Debug, PartialEq)]
pub enum CalcWarning {
    /// A name that is also a product of variables (`ab`, with `ab`, `a` and `b` all defined): the
    /// name is used. `product` is the other reading, `a·b`.
    Ambiguous { name: String, product: String },
    /// A variable defined again with another value; `before` is the value it had.
    Redefined { name: String, before: f64 },
    /// A definition that hides a constant or a function every formula knows (`e := 5`).
    Shadows(String),
    /// Two temperatures added (`30 °C + 20 °C`): a temperature and a difference were likely meant.
    TemperatureSum,
    /// An equation whose variables are all defined, and whose sides differ.
    Unequal,
    /// The equations above have more than one solution: the variable, the value used, and others
    /// that satisfy them too, as written.
    Several { name: String, used: String, others: Vec<String> },
}

impl std::fmt::Display for CalcWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CalcWarning::Ambiguous { name, product } => write!(f, "{name} is read as one variable; for a product, write {product}"),
            CalcWarning::Redefined { name, .. } => write!(f, "{name} is defined again with another value"),
            CalcWarning::Shadows(name) => write!(f, "{name} is defined here instead of the built-in {name}"),
            CalcWarning::TemperatureSum => write!(f, "Two temperatures are added; was a temperature difference meant?"),
            CalcWarning::Unequal => write!(f, "The two sides of this equation are not equal"),
            CalcWarning::Several { name, used, others } => {
                write!(f, "{name} has more than one solution: {used} is used, {} fits too", others.join("; "))
            }
        }
    }
}

/// A function defined in the document: its parameters and what it calculates.
#[derive(Clone, Debug, PartialEq)]
struct Function {
    params: Vec<String>,
    body: Vec<Tok>,
}

/// What one formula may still do, and what it found on the way.
struct Budget {
    /// Work done so far on this formula.
    work: Cell<u64>,
    /// Most work it may do ([`MAX_WORK`] for a formula).
    limit: u64,
    /// The largest number added or subtracted: what a difference near zero is measured against.
    largest: Cell<f64>,
    /// Two temperatures were added.
    temperature_sum: Cell<bool>,
}

impl Budget {
    fn new(limit: u64) -> Budget {
        Budget { work: Cell::new(0), limit, largest: Cell::new(0.0), temperature_sum: Cell::new(false) }
    }
}

impl Default for Budget {
    fn default() -> Budget {
        Budget::new(MAX_WORK)
    }
}

/// An equation: its two sides and the variables it names.
#[derive(Clone, Debug)]
struct Equation {
    left: Vec<Tok>,
    right: Vec<Tok>,
    /// The variables and functions it names, each once.
    names: Vec<String>,
}

/// What the formulas above a formula defined.
#[derive(Default)]
struct Env {
    vars: HashMap<String, Value>,
    funcs: HashMap<String, Function>,
    equations: Vec<Equation>,
    /// Values the equations were solved for, with the definitions as they are now: a new
    /// definition or equation clears them.
    solved: HashMap<String, Value>,
    /// Work spent solving equations in the whole document so far.
    solving: u64,
}

/// Whether `name` is a constant or a function every formula knows.
fn built_in(name: &str) -> bool {
    matches!(name, "π" | "e") || FUNCTIONS.iter().any(|f| f.0 == name)
}

/// Calculates `formulas` in order, each seeing the variables and functions the formulas before it
/// defined, and gives one [`Outcome`] for each.
pub fn calculate(formulas: &[Arg], options: &CalcOptions) -> Vec<Outcome> {
    calculate_each(formulas, &vec![*options; formulas.len()])
}

/// [`calculate`], each formula with its own options (`options[i]` for `formulas[i]`; the last
/// one for formulas past the end): how many decimals and which notation it writes.
pub fn calculate_each(formulas: &[Arg], options: &[CalcOptions]) -> Vec<Outcome> {
    let mut env = Env::default();
    let fallback = options.last().copied().unwrap_or_default();
    formulas
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let options = options.get(i).unwrap_or(&fallback);
            let budget = Budget::default();
            // `∑ … i=` typed in the sum's last slot: the `=` belongs after it.
            let hoisted = hoist_result_sign(f);
            let f = hoisted.as_ref().unwrap_or(f);
            let (mut outcome, function) = calculate_one(f, &mut env, options, &budget);
            if outcome.defines.is_some() || outcome.function.is_some() || outcome.equation {
                env.solved.clear();
            }
            if outcome.rewritten.is_none() {
                outcome.rewritten = hoisted;
            }
            if let Some(name) = outcome.defines.clone().or_else(|| outcome.function.clone())
                && outcome.value.is_ok()
                && outcome.warning.is_none()
                && built_in(&name)
                && !env.vars.contains_key(&name)
                && !env.funcs.contains_key(&name)
            {
                outcome.warning = Some(CalcWarning::Shadows(name));
            }
            if let Some(name) = &outcome.defines
                && let (Some(before), Ok(v)) = (env.vars.get(name), &outcome.value)
                && (before.number != v.number || before.unit.dim() != v.unit.dim())
                && outcome.warning.is_none()
            {
                outcome.warning = Some(CalcWarning::Redefined { name: name.clone(), before: before.shown() });
            }
            if let Some(name) = &outcome.defines {
                env.funcs.remove(name);
                match &outcome.value {
                    Ok(v) => {
                        env.vars.insert(name.clone(), v.clone());
                    }
                    // A definition that fails leaves its variable undefined, so later formulas
                    // don't quietly use an older value.
                    Err(_) => {
                        env.vars.remove(name);
                    }
                }
            }
            if let Some(name) = &outcome.function {
                env.vars.remove(name);
                match function {
                    Some(func) if outcome.value.is_ok() => {
                        env.funcs.insert(name.clone(), func);
                    }
                    _ => {
                        env.funcs.remove(name);
                    }
                }
            }
            outcome
        })
        .collect()
}

/// What a definition's left side names: a variable, or a function and its parameters.
enum Head {
    Variable(String),
    Function(String, Vec<String>),
}

fn calculate_one(formula: &Arg, env: &mut Env, options: &CalcOptions, budget: &Budget) -> (Outcome, Option<Function>) {
    let fail = |e| {
        (
            Outcome {
                defines: None,
                function: None,
                params: Vec::new(),
                value: Err(e),
                rewritten: None,
                warning: None,
                uses: Vec::new(),
                equation: false,
                solved: Vec::new(),
            },
            None,
        )
    };
    if let Some(sides) = sides(formula) {
        return (read_equation(sides, env, options), None);
    }
    let parts = match split(formula) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    let head = match &parts.name {
        Some(name) => match read_head(name, options) {
            Ok(h) => Some(h),
            Err(e) => return fail(e),
        },
        None => None,
    };
    let toks = tokens(&parts.expr, options, 0);
    let uses = |skip: &[String]| {
        let mut all = Vec::new();
        if let Ok(t) = &toks {
            names(t, &mut all, false, 0);
        }
        let mut out: Vec<String> = Vec::new();
        for n in all {
            if !skip.contains(&n) && !out.contains(&n) {
                out.push(n);
            }
        }
        out
    };
    if let Some(Head::Function(name, params)) = head {
        // A function is calculated when it is used; here it is only read.
        let used = uses(&params);
        let outcome = |value| Outcome {
            defines: None,
            function: Some(name.clone()),
            params: params.clone(),
            value,
            rewritten: None,
            warning: None,
            uses: used.clone(),
            equation: false,
            solved: Vec::new(),
        };
        return match toks {
            Ok(_) if parts.shown.is_some() => (outcome(Err(CalcError::FunctionValue)), None),
            Ok(t) if t.is_empty() => (outcome(Err(CalcError::Empty)), None),
            Ok(body) => (outcome(Ok(Value::plain(0.0))), Some(Function { params, body })),
            Err(e) => (outcome(Err(e)), None),
        };
    }
    let defines = match head {
        Some(Head::Variable(n)) => Some(n),
        _ => None,
    };
    let uses = uses(&[]);
    let mut several = None;
    let mut value = toks.as_ref().map_err(Clone::clone).and_then(|t| {
        loop {
            let v = Parser::new(t, env, &[], options, budget, 0).whole();
            // A variable not defined above: the equations above may say what it is.
            let Err(CalcError::Undefined(name)) = &v else { return v };
            if !solve::solve(env, name, options, &mut several)? {
                return v;
            }
        }
    });
    // `ab` undefined where `a` and `b` are: a product was probably meant.
    if let Err(CalcError::Undefined(name)) = &value
        && let Some(product) = product_of(name, &env.vars)
    {
        value = Err(CalcError::UndefinedProduct { name: name.clone(), product });
    }
    // `ab` defined, and `a` and `b` too: the name is read, but the product may have been meant.
    let warning = toks
        .ok()
        .and_then(|t| {
            let mut used = Vec::new();
            names(&t, &mut used, false, 0);
            used.into_iter().find_map(|name| {
                product_of(&name, &env.vars).filter(|_| env.vars.contains_key(&name)).map(|product| CalcWarning::Ambiguous { name, product })
            })
        })
        .or_else(|| (value.is_ok() && budget.temperature_sum.get()).then_some(CalcWarning::TemperatureSum))
        .or(several);
    let solved = uses.iter().filter_map(|n| env.solved.get(n).map(|v| (n.clone(), v.clone()))).collect();
    // The unit chosen for the result, if one was (it stays with the formula).
    let written = parts.shown.map(|at| cut(formula, (at.node, at.end), None));
    let chosen = written.as_ref().and_then(chosen_unit);
    if let (Ok(v), Some(chosen)) = (&value, &chosen) {
        match chosen {
            Ok(u) if u.dim() == v.unit.dim() => {}
            Ok(u) => value = Err(CalcError::ResultUnit { chosen: u.text(), unit: v.unit.text() }),
            Err(e) => value = Err(e.clone()),
        }
    }
    let rewritten = match (&value, parts.shown, written) {
        (Ok(v), Some(at), Some(written)) => {
            let mut nodes: Arg = formula.iter().take(at.node).cloned().collect();
            if let Some(MNode::Run(r)) = formula.get(at.node) {
                let mut kept = r.clone();
                kept.text = r.text.get(..at.end).unwrap_or(&r.text).to_string();
                nodes.push(MNode::Run(kept));
            }
            let shown_unit = chosen.and_then(Result::ok);
            let result = format_result(v, shown_unit.as_ref(), options);
            if reads_as(&written) == reads_as(&result) {
                None
            } else {
                nodes.extend(result);
                Some(nodes)
            }
        }
        _ => None,
    };
    (Outcome { defines, function: None, params: Vec::new(), value, rewritten, warning, uses, equation: false, solved }, None)
}

/// The two sides of an equation, split at its top-level `⩵` (or `==`); `None` for a formula that
/// isn't one, an error for one with another `⩵`, `=` or `:=` as well.
fn sides(formula: &Arg) -> Option<Result<(Arg, Arg), CalcError>> {
    let chars: Vec<(usize, usize, char)> = top_level_chars(formula);
    let is_sign = |k: usize| match chars.get(k).map(|c| c.2) {
        Some(EQUATION_SIGN) => Some(1),
        Some('=') if chars.get(k + 1).is_some_and(|c| c.2 == '=') => Some(2),
        _ => None,
    };
    let (k, wide) = (0..chars.len()).find_map(|k| is_sign(k).map(|w| (k, w)))?;
    let (&(node, byte, _), &(last_node, last_byte, last)) = (chars.get(k)?, chars.get(k + wide - 1)?);
    if chars.iter().enumerate().any(|(i, c)| !(k..k + wide).contains(&i) && matches!(c.2, '=' | '≔' | EQUATION_SIGN)) {
        return Some(Err(CalcError::Syntax));
    }
    Some(Ok((cut(formula, (0, 0), Some((node, byte))), cut(formula, (last_node, last_byte + last.len_utf8()), None))))
}

/// Reads an equation for the formulas below it, and checks it: its sides can be calculated, and
/// are equal when every variable in it is defined.
fn read_equation(sides: Result<(Arg, Arg), CalcError>, env: &mut Env, options: &CalcOptions) -> Outcome {
    let mut out = Outcome {
        defines: None,
        function: None,
        params: Vec::new(),
        value: Ok(Value::plain(0.0)),
        rewritten: None,
        warning: None,
        uses: Vec::new(),
        equation: true,
        solved: Vec::new(),
    };
    let read = sides.and_then(|(l, r)| {
        let (left, right) = (tokens(&l, options, 0)?, tokens(&r, options, 0)?);
        if left.is_empty() || right.is_empty() {
            return Err(CalcError::Empty);
        }
        if env.equations.len() >= MAX_EQUATIONS {
            return Err(CalcError::TooManyEquations);
        }
        let unique = |calls: bool| {
            let mut all = Vec::new();
            names(&left, &mut all, calls, 0);
            names(&right, &mut all, calls, 0);
            let mut out: Vec<String> = Vec::new();
            for n in all {
                if !out.contains(&n) {
                    out.push(n);
                }
            }
            out
        };
        let (uses, names) = (unique(false), unique(true));
        Ok((Equation { left, right, names }, uses))
    });
    match read {
        Err(e) => out.value = Err(e),
        Ok((equation, uses)) => {
            // `qL` undefined where `q` and `L` are: a product was probably meant.
            out.warning = uses
                .iter()
                .filter(|n| !env.vars.contains_key(*n))
                .find_map(|n| product_of(n, &env.vars).map(|product| CalcWarning::Ambiguous { name: n.clone(), product }));
            out.uses = uses;
            match solve::check(env, &equation, options) {
                Err(e) => out.value = Err(e),
                Ok(equal) => {
                    if !equal && out.warning.is_none() {
                        out.warning = Some(CalcWarning::Unequal);
                    }
                    env.equations.push(equation);
                }
            }
        }
    }
    out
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

/// A formula's top-level characters as (node, byte offset, char), so a sign split across runs
/// (`:=`) is found.
fn top_level_chars(formula: &Arg) -> Vec<(usize, usize, char)> {
    formula
        .iter()
        .enumerate()
        .filter_map(|(i, n)| match n {
            MNode::Run(r) if !r.nor => Some(r.text.char_indices().map(move |(b, c)| (i, b, c))),
            _ => None,
        })
        .flatten()
        .collect()
}

/// Splits a formula at its first top-level `:=` (or `≔`) and the first top-level `=` after it.
/// What follows the `=` is the result written before, which is replaced.
fn split(formula: &Arg) -> Result<Parts, CalcError> {
    let chars = top_level_chars(formula);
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

/// The variable names `toks` read, structures included; with `calls`, the names of the functions
/// called too.
fn names(toks: &[Tok], out: &mut Vec<String>, calls: bool, depth: usize) {
    if depth > MAX_NESTING {
        return;
    }
    for (i, t) in toks.iter().enumerate() {
        match t {
            Tok::Name(n) if calls || !matches!(toks.get(i + 1), Some(Tok::Open | Tok::Group(_) | Tok::List(_))) => out.push(n.clone()),
            Tok::Group(e) => expr_names(e, out, calls, depth + 1),
            Tok::List(args) => args.iter().for_each(|a| names(a, out, calls, depth + 1)),
            _ => {}
        }
    }
}

fn expr_names(e: &Expr, out: &mut Vec<String>, calls: bool, depth: usize) {
    if depth > MAX_NESTING {
        return;
    }
    match e {
        Expr::Var(n) => out.push(n.clone()),
        Expr::Bin(_, l, r) | Expr::Root(l, r) => {
            expr_names(l, out, calls, depth + 1);
            expr_names(r, out, calls, depth + 1);
        }
        Expr::Toks(t) | Expr::Abs(t) => names(t, out, calls, depth + 1),
        Expr::Call(name, args) => {
            if calls {
                out.push(name.clone());
            }
            args.iter().for_each(|a| names(a, out, calls, depth + 1));
        }
        Expr::Nary { var, from, to, body, .. } => {
            names(from, out, calls, depth + 1);
            names(to, out, calls, depth + 1);
            // The variable the sum or integral runs over is its own, not one defined above.
            let mut inner = Vec::new();
            names(body, &mut inner, calls, depth + 1);
            out.extend(inner.into_iter().filter(|n| n != var));
        }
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

/// What a definition's left side names: `x`, `F₁`, or a function and its parameters, `f(x)`,
/// `M(q; L)`.
fn read_head(name: &Arg, options: &CalcOptions) -> Result<Head, CalcError> {
    let toks = tokens(name, options, 0)?;
    let param = |t: &[Tok]| match t {
        [Tok::Name(p)] => Ok(p.clone()),
        _ => Err(CalcError::BadName),
    };
    match toks.as_slice() {
        [Tok::Name(n)] => Ok(Head::Variable(n.clone())),
        [Tok::Name(n), Tok::Group(Expr::Toks(p))] => Ok(Head::Function(n.clone(), split_args(p).iter().map(|p| param(p)).collect::<Result<_, _>>()?)),
        [Tok::Name(n), Tok::List(ps)] => Ok(Head::Function(n.clone(), ps.iter().map(|p| param(p)).collect::<Result<_, _>>()?)),
        [Tok::Name(n), Tok::Open, inner @ .., Tok::Close] => {
            let params = split_args(inner).iter().map(|p| param(p)).collect::<Result<Vec<_>, _>>()?;
            Ok(Head::Function(n.clone(), params))
        }
        [] => Err(CalcError::Empty),
        _ => Err(CalcError::BadName),
    }
    .and_then(|h| match &h {
        // Each parameter once: `f(x; x)` can't say which value is which.
        Head::Function(_, ps) if ps.iter().enumerate().any(|(i, p)| ps.iter().skip(i + 1).any(|q| q == p)) => Err(CalcError::BadName),
        Head::Function(_, ps) if ps.is_empty() => Err(CalcError::BadName),
        _ => Ok(h),
    })
}

/// Tokens split at the argument separators outside parentheses.
fn split_args(toks: &[Tok]) -> Vec<Vec<Tok>> {
    let mut out = vec![Vec::new()];
    let mut depth = 0usize;
    for t in toks {
        match t {
            Tok::Sep if depth == 0 => out.push(Vec::new()),
            _ => {
                match t {
                    Tok::Open => depth += 1,
                    Tok::Close => depth = depth.saturating_sub(1),
                    _ => {}
                }
                if let Some(last) = out.last_mut() {
                    last.push(t.clone());
                }
            }
        }
    }
    out
}

/// A formula read into tokens. Structures (fractions, powers, roots, functions, integrals) are
/// read into sub-expressions on the way.
#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Name(String),
    /// `+ - * / ^`, and after a value `!` (factorial) and `°` (degrees).
    Op(char),
    Open,
    Close,
    /// Between a function's arguments: `;`, or `,` where the decimal separator is a point.
    Sep,
    /// A structure's expression, already read.
    Group(Expr),
    /// A list in parentheses (the equation editor's `(a, b)`): a function's arguments.
    List(Vec<Vec<Tok>>),
    /// `d/dx`: the derivative of what follows, over the variable named.
    Deriv(String),
    /// A unit from the formula picker (`kN/m`): one of it.
    Unit(Unit),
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
    /// `|x|`.
    Abs(Vec<Tok>),
    /// A function written as the equation editor's function structure (`sin x`, `log₂ x`).
    Call(String, Vec<Vec<Tok>>),
    /// `∫` (with `op` `∫`), `∑` or `∏` over `var` from `from` to `to`.
    Nary {
        op: char,
        var: String,
        from: Vec<Tok>,
        to: Vec<Tok>,
        body: Vec<Tok>,
    },
}

fn tokens(arg: &Arg, options: &CalcOptions, depth: usize) -> Result<Vec<Tok>, CalcError> {
    if depth > MAX_NESTING {
        return Err(CalcError::TooDeep);
    }
    let mut out = Vec::new();
    // What is left of the run after an integral once its differential is taken (`dx=` → `=`).
    let mut rest_of_next: Option<String> = None;
    for (i, node) in arg.iter().enumerate() {
        if let Some(rest) = rest_of_next.take() {
            run_tokens(&rest, options, &mut out)?;
            continue;
        }
        match node {
            MNode::Run(r) if is_unit_run(r) => {
                let text: String = r.text.chars().filter(|c| !c.is_whitespace() && *c != CHOSEN_UNIT).collect();
                // Angles keep their own reading (`°` and `rad` after an angle).
                match text.as_str() {
                    "°" => out.push(Tok::Op('°')),
                    "rad" => out.push(Tok::Name("rad".into())),
                    _ => out.push(Tok::Unit(Unit::parse(&text).map_err(unit_error)?)),
                }
            }
            MNode::Run(r) => run_tokens(&r.text, options, &mut out)?,
            MNode::Frac { num, den, .. } => {
                let (num, den) = (tokens(num, options, depth + 1)?, tokens(den, options, depth + 1)?);
                // `d/dx`: the derivative of what follows.
                if let ([Tok::Name(d)], [Tok::Name(dv)]) = (num.as_slice(), den.as_slice())
                    && (d == "d" || d == "ⅆ")
                    && let Some(var) = differential(dv)
                {
                    out.push(Tok::Deriv(var));
                    continue;
                }
                out.push(Tok::Group(Expr::Bin('/', Box::new(Expr::Toks(num)), Box::new(Expr::Toks(den)))));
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
            MNode::Delim { beg: Some('|'), end: Some('|'), elems, .. } => {
                let [one] = elems.as_slice() else {
                    return Err(CalcError::Unexpected("A list between bars".into()));
                };
                out.push(Tok::Group(Expr::Abs(tokens(one, options, depth + 1)?)));
            }
            MNode::Delim { beg, end, elems, .. } if matches!((beg, end), (Some('('), Some(')')) | (Some('['), Some(']'))) => match elems.as_slice() {
                [one] => out.push(Tok::Group(Expr::Toks(tokens(one, options, depth + 1)?))),
                many => out.push(Tok::List(many.iter().map(|e| tokens(e, options, depth + 1)).collect::<Result<_, _>>()?)),
            },
            // An invisible group (`〖…〗` in the linear format) only groups.
            MNode::Delim { beg: None, end: None, elems, .. } if elems.len() == 1 => {
                for e in elems {
                    out.extend(tokens(e, options, depth + 1)?);
                }
            }
            MNode::Func { name, e } => {
                let mut call = function_node(name, e, options, depth + 1)?;
                // `asin`, `arcsinh`, `arsinh`: the editor sets `sin`/`sinh` apart as a function
                // and leaves the prefix before it as letters; together they are the inverse.
                if let (Some(Tok::Name(prefix)), Expr::Call(f, _)) = (out.last(), &mut call)
                    && let Some(inverse) = inverse_of(prefix, f)
                {
                    *f = inverse.to_string();
                    out.pop();
                }
                out.push(Tok::Group(call));
            }
            MNode::Nary { chr, sub, sup, e, .. } => match nary_node(*chr, sub, sup, e, None, options, depth + 1) {
                // `∫₀² x² dx` with the differential after the integral rather than in it.
                Err(CalcError::NoDifferential) => {
                    let after = match arg.get(i + 1) {
                        Some(MNode::Run(r)) if !is_unit_run(r) && !r.nor => leading_differential(&r.text),
                        _ => None,
                    };
                    let Some((var, rest)) = after else { return Err(CalcError::NoDifferential) };
                    out.push(Tok::Group(nary_node(*chr, sub, sup, e, Some(var), options, depth + 1)?));
                    rest_of_next = Some(rest);
                }
                other => out.push(Tok::Group(other?)),
            },
            MNode::Boxed { e } | MNode::Phant { e, .. } => out.extend(tokens(e, options, depth + 1)?),
            other => return Err(CalcError::Unexpected(structure_name(other).into())),
        }
    }
    Ok(out)
}

/// Other spellings of the functions of [`FUNCTIONS`]: `asin` for `arcsin`, `asinh` and
/// `arcsinh` for `arsinh`, `atan2` for `arctan`.
fn canonical(name: &str) -> &str {
    match name {
        "asin" => "arcsin",
        "acos" => "arccos",
        "atan" | "atan2" => "arctan",
        "acot" => "arccot",
        "asinh" | "arcsinh" => "arsinh",
        "acosh" | "arccosh" => "arcosh",
        "atanh" | "arctanh" => "artanh",
        other => other,
    }
}

/// The inverse function written as `prefix` then the function `f` (`a` + `sin`, `ar` + `sinh`).
fn inverse_of(prefix: &str, f: &str) -> Option<&'static str> {
    if !matches!(prefix, "a" | "ar" | "arc") {
        return None;
    }
    Some(match f {
        "sin" => "arcsin",
        "cos" => "arccos",
        "tan" => "arctan",
        "cot" => "arccot",
        "sinh" => "arsinh",
        "cosh" => "arcosh",
        "tanh" => "artanh",
        _ => return None,
    })
}

/// The variable of a differential: `x` of `dx` (or `ⅆx`).
fn differential(name: &str) -> Option<String> {
    let rest = name.strip_prefix('d').or_else(|| name.strip_prefix('ⅆ'))?;
    (!rest.is_empty()).then(|| rest.to_string())
}

/// The equation editor's function structure: `sin x`, `sin(x)`, `log₂ x`, `max(a, b)`.
fn function_node(name: &Arg, e: &Arg, options: &CalcOptions, depth: usize) -> Result<Expr, CalcError> {
    let text = |a: &Arg| -> Option<String> {
        let mut s = String::new();
        for n in a {
            let MNode::Run(r) = n else { return None };
            s.push_str(r.text.trim());
        }
        Some(s)
    };
    // `log₂`: the logarithm's base as a subscript.
    let (fname, base) = match name.as_slice() {
        [MNode::Script { kind: ScriptKind::Sub, base, sub, .. }] => (text(base), Some(tokens(sub, options, depth + 1)?)),
        _ => (text(name), None),
    };
    let Some(fname) = fname.filter(|f| !f.is_empty()) else {
        return Err(CalcError::Unexpected("This function".into()));
    };
    let mut args = match e.as_slice() {
        [MNode::Delim { beg: Some('('), end: Some(')'), elems, .. }] => {
            elems.iter().map(|a| tokens(a, options, depth + 1)).collect::<Result<Vec<_>, _>>()?
        }
        _ => vec![tokens(e, options, depth + 1)?],
    };
    // Arguments typed with separators inside one pair of parentheses.
    if let [one] = args.as_slice()
        && one.contains(&Tok::Sep)
    {
        args = split_args(one);
    }
    if let Some(b) = base {
        args.push(b);
    }
    Ok(Expr::Call(fname, args))
}

/// `∫ₐᵇ f(x) dx`, `∑ᵢ₌ₐᵇ`, `∏ᵢ₌ₐᵇ`.
/// A formula whose only `=` ends the last slot of the structure at its end, typed without
/// leaving the slot (`∑ᵢ₌₁¹⁰ (i=)`, `sin(30=)`, `2^(3=)`), with that `=` moved to the end of the
/// formula (`∑ᵢ₌₁¹⁰ i =`, `sin(30) =`), where it shows the result. A sum, product or integral may
/// have its differential after it (`∫₀² x² dx`). `None` for any other formula.
pub fn hoist_result_sign(formula: &Arg) -> Option<Arg> {
    let top_level_sign = formula.iter().any(|n| matches!(n, MNode::Run(r) if !r.nor && r.text.contains(['=', '≔', EQUATION_SIGN])));
    if top_level_sign {
        return None;
    }
    let blank = |n: &MNode| matches!(n, MNode::Run(r) if r.text.trim().is_empty());
    let differential = |n: &MNode| matches!(n, MNode::Run(r) if leading_differential(&r.text).is_some_and(|(_, rest)| rest.trim().is_empty()));
    // A factorial sign after the structure (`〖5〗!`) stays where it is.
    let postfix = |n: &MNode| matches!(n, MNode::Run(r) if !r.nor && r.text.trim().chars().all(|c| c == '!'));
    // The last structure: only blanks after it, or a differential after a sum or integral.
    let k = formula.iter().rposition(|n| !postfix(n))?;
    let k = match formula.get(k) {
        Some(MNode::Run(_)) if differential(formula.get(k)?) => {
            let n = formula.iter().rposition(|n| matches!(n, MNode::Nary { .. }))?;
            if !formula.iter().skip(n + 1).all(|m| blank(m) || differential(m)) {
                return None;
            }
            n
        }
        Some(MNode::Run(_)) | None => return None,
        Some(_) => k,
    };
    let mut out = formula.clone();
    if !strip_trailing_sign(last_slot_mut(out.get_mut(k)?)?, 0) {
        return None;
    }
    match out.last_mut() {
        // Not `!=` after a factorial, which reads as "not equal".
        Some(MNode::Run(r)) if r.text.trim_end().ends_with('!') => out.push(MNode::Run(MRun::new("="))),
        Some(MNode::Run(r)) if !is_unit_run(r) && !r.nor && !r.text.trim().is_empty() => r.text.push('='),
        _ => out.push(MNode::Run(MRun::new("="))),
    }
    Some(out)
}

/// The slot of a structure that is drawn last, where typing ends up just before leaving it.
fn last_slot_mut(n: &mut MNode) -> Option<&mut Arg> {
    match n {
        MNode::Frac { den, .. } => Some(den),
        MNode::Script { sub, sup, .. } => Some(if sup.is_empty() { sub } else { sup }),
        MNode::Delim { elems, .. } => elems.last_mut(),
        MNode::Matrix { rows, .. } => rows.last_mut()?.last_mut(),
        MNode::EqArr { rows } => rows.last_mut(),
        MNode::Rad { e, .. }
        | MNode::Nary { e, .. }
        | MNode::Func { e, .. }
        | MNode::Acc { e, .. }
        | MNode::Bar { e, .. }
        | MNode::BorderBox { e, .. }
        | MNode::Boxed { e, .. }
        | MNode::GroupChr { e, .. }
        | MNode::Phant { e, .. } => Some(e),
        MNode::Lim { e, .. } => Some(e),
        _ => None,
    }
}

/// Removes an `=` that ends `slot`, looking into the last slot of a structure at its end.
fn strip_trailing_sign(slot: &mut Arg, depth: usize) -> bool {
    if depth > MAX_NESTING {
        return false;
    }
    match slot.last_mut() {
        Some(MNode::Run(r)) if !r.nor => {
            let trimmed = r.text.trim_end();
            let Some(kept) = trimmed.strip_suffix('=') else { return false };
            if kept.ends_with([':', '<', '>', '!', '≠']) {
                return false;
            }
            let kept = kept.trim_end().to_string();
            if kept.is_empty() {
                slot.pop();
            } else {
                r.text = kept;
            }
            true
        }
        Some(MNode::Run(_)) | None => false,
        Some(n) => last_slot_mut(n).is_some_and(|s| strip_trailing_sign(s, depth + 1)),
    }
}

/// The differential at the start of `text` (`dx=` → `x` and `=`), spaces before it allowed.
fn leading_differential(text: &str) -> Option<(String, String)> {
    let t = text.trim_start();
    let mut chars = t.char_indices();
    let (_, d) = chars.next()?;
    if d != 'd' && d != 'ⅆ' {
        return None;
    }
    let start = d.len_utf8();
    let end = t.char_indices().skip(1).find(|(_, c)| !c.is_alphanumeric()).map_or(t.len(), |(k, _)| k);
    let var = t.get(start..end).filter(|v| v.chars().next().is_some_and(char::is_alphabetic))?;
    Some((var.to_string(), t.get(end..).unwrap_or("").to_string()))
}

/// A sum, product or integral. `outer` is an integral's variable when its differential follows
/// it (`∫₀² x² dx`, the `dx` after the integral) instead of ending its body.
fn nary_node(chr: char, sub: &Arg, sup: &Arg, e: &Arg, outer: Option<String>, options: &CalcOptions, depth: usize) -> Result<Expr, CalcError> {
    match chr {
        '∫' if outer.is_some() => {
            if sub.is_empty() || sup.is_empty() {
                return Err(CalcError::Indefinite);
            }
            let body = tokens(e, options, depth)?;
            if body.is_empty() {
                return Err(CalcError::Empty);
            }
            Ok(Expr::Nary { op: '∫', var: outer.unwrap_or_default(), from: tokens(sub, options, depth)?, to: tokens(sup, options, depth)?, body })
        }
        '∫' => {
            let mut body = tokens(e, options, depth)?;
            let var = match body.as_slice() {
                [.., Tok::Name(d), Tok::Name(v)] if d == "d" || d == "ⅆ" => Some((v.clone(), 2, None)),
                [.., Tok::Name(dv)] => differential(dv).map(|v| (v, 1, None)).or_else(|| {
                    // `xdx`: the letters run together, the integrand's last name before the `d`.
                    let k = dv.rfind(['d', 'ⅆ']).filter(|k| *k > 0)?;
                    let (before, after) = dv.split_at(k);
                    differential(after).map(|v| (v, 1, Some(before.to_string())))
                }),
                _ => None,
            };
            let Some((var, len, rest)) = var else {
                // `∫ dx x²`: the differential first.
                let (var, len) = match body.as_slice() {
                    [Tok::Name(d), Tok::Name(v), _, ..] if d == "d" || d == "ⅆ" => (v.clone(), 2),
                    [Tok::Name(dv), _, ..] => differential(dv).map(|v| (v, 1)).ok_or(CalcError::NoDifferential)?,
                    _ => return Err(CalcError::NoDifferential),
                };
                body.drain(..len);
                if sub.is_empty() || sup.is_empty() {
                    return Err(CalcError::Indefinite);
                }
                return Ok(Expr::Nary { op: '∫', var, from: tokens(sub, options, depth)?, to: tokens(sup, options, depth)?, body });
            };
            body.truncate(body.len().saturating_sub(len));
            body.extend(rest.map(Tok::Name));
            // `x² · dx`: an operator before the differential goes with it.
            if matches!(body.last(), Some(Tok::Op('*'))) {
                body.pop();
            }
            if sub.is_empty() || sup.is_empty() {
                return Err(CalcError::Indefinite);
            }
            Ok(Expr::Nary { op: '∫', var, from: tokens(sub, options, depth)?, to: tokens(sup, options, depth)?, body })
        }
        '∑' | '∏' => {
            // Below it, `i = 1`: the variable and where it starts.
            let parts = split(sub).map_err(|_| CalcError::BadRange)?;
            let (Some(at), None) = (parts.shown, parts.name) else { return Err(CalcError::BadRange) };
            let var = match tokens(&parts.expr, options, depth)?.as_slice() {
                [Tok::Name(v)] => v.clone(),
                _ => return Err(CalcError::BadRange),
            };
            let from = tokens(&cut(sub, (at.node, at.end), None), options, depth)?;
            if sup.is_empty() || from.is_empty() {
                return Err(CalcError::BadRange);
            }
            Ok(Expr::Nary { op: chr, var, from, to: tokens(sup, options, depth)?, body: tokens(e, options, depth)? })
        }
        _ => Err(CalcError::Unexpected("This operator".into())),
    }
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
        MNode::Nary { .. } => "This sum or integral",
        MNode::Func { .. } => "This function",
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
        } else if c.is_alphabetic() || c == 'ⅆ' {
            let mut s = String::new();
            while let Some(&d) = chars.get(i) {
                if d.is_alphanumeric() || d == '_' || d == 'ⅆ' {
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
                '!' => Tok::Op('!'),
                '°' => Tok::Op('°'),
                '(' | '[' => Tok::Open,
                ')' | ']' => Tok::Close,
                ';' => Tok::Sep,
                // With a decimal point, a comma separates a function's arguments.
                ',' if options.decimal == '.' => Tok::Sep,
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
    env: &'a Env,
    /// Values bound here, last first: a function's parameters, an integral's variable.
    locals: &'a [(String, Value)],
    opts: &'a CalcOptions,
    budget: &'a Budget,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn new(toks: &'a [Tok], env: &'a Env, locals: &'a [(String, Value)], opts: &'a CalcOptions, budget: &'a Budget, depth: usize) -> Self {
        Parser { toks, pos: 0, env, locals, opts, budget, depth }
    }

    fn whole(mut self) -> Result<Value, CalcError> {
        if self.depth > MAX_NESTING {
            return Err(CalcError::TooDeep);
        }
        if self.toks.is_empty() {
            return Err(CalcError::Empty);
        }
        let v = self.sum()?;
        if self.pos != self.toks.len() {
            return Err(CalcError::Syntax);
        }
        finite(v)
    }

    /// Counts one unit of work; past [`MAX_WORK`] the calculation stops.
    fn step(&self) -> Result<(), CalcError> {
        let n = self.budget.work.get().saturating_add(1);
        self.budget.work.set(n);
        if n > self.budget.limit { Err(CalcError::TooMuchWork) } else { Ok(()) }
    }

    /// `toks` calculated on their own, with `locals` bound.
    fn eval(&self, toks: &[Tok], locals: &[(String, Value)]) -> Result<Value, CalcError> {
        Parser::new(toks, self.env, locals, self.opts, self.budget, self.depth + 1).whole()
    }

    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn sum(&mut self) -> Result<Value, CalcError> {
        let mut v = self.product()?;
        while let Some(Tok::Op(op @ ('+' | '-'))) = self.peek() {
            let op = *op;
            self.pos += 1;
            let r = self.product()?;
            v = add(op, &v, &r, self.budget)?;
        }
        Ok(v)
    }

    fn product(&mut self) -> Result<Value, CalcError> {
        let mut v = self.unary()?;
        loop {
            match self.peek() {
                Some(Tok::Op(op @ ('*' | '/'))) => {
                    let op = *op;
                    self.pos += 1;
                    let r = self.unary()?;
                    v = binary(op, &v, &r)?;
                }
                // An angle's unit, after all of it: `30°`, `π/6 rad`.
                Some(Tok::Op('°')) => {
                    self.pos += 1;
                    if !self.opts.degrees {
                        v.number = v.number.to_radians();
                    }
                }
                Some(Tok::Name(n)) if n == "rad" && self.lookup("rad").is_err() => {
                    self.pos += 1;
                    if self.opts.degrees {
                        v.number = v.number.to_degrees();
                    }
                }
                // A unit after a value: the value in that unit (`6 m`, `30 °C`).
                Some(Tok::Unit(u)) if self.implicit_product() => {
                    let u = u.clone();
                    self.pos += 1;
                    v = attach(&v, &u)?;
                }
                // A number before a name, a parenthesis or a structure multiplies it (`2x`,
                // `3(a + b)`, `2√x`), and so does a closing parenthesis before one (`(a)(b)`).
                Some(Tok::Name(_) | Tok::Open | Tok::Group(_) | Tok::Num(_) | Tok::Deriv(_)) if self.implicit_product() => {
                    let r = self.unary()?;
                    v = binary('*', &v, &r)?;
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
            // A unit follows any value: `6 m`, `L m`, `(a + b) m`.
            (Some(Tok::Num(_) | Tok::Name(_) | Tok::Close | Tok::Group(_) | Tok::Op('!' | '°')), Some(Tok::Unit(_))) => true,
            (Some(Tok::Num(_) | Tok::Close | Tok::Group(_) | Tok::Op('!' | '°')), Some(_)) => true,
            // `x y` is not a product: names have no implicit multiplication after them.
            _ => false,
        }
    }

    fn unary(&mut self) -> Result<Value, CalcError> {
        match self.peek() {
            Some(Tok::Op('-')) => {
                self.pos += 1;
                let v = self.unary()?;
                Ok(negate(&v))
            }
            Some(Tok::Op('+')) => {
                self.pos += 1;
                self.unary()
            }
            _ => self.power(),
        }
    }

    fn power(&mut self) -> Result<Value, CalcError> {
        let base = self.postfix()?;
        if let Some(Tok::Op('^')) = self.peek() {
            self.pos += 1;
            // Right-associative, and binds tighter than a leading minus on its exponent.
            let exp = self.unary()?;
            return binary('^', &base, &exp);
        }
        Ok(base)
    }

    /// A value and the `!` after it.
    fn postfix(&mut self) -> Result<Value, CalcError> {
        let mut v = self.atom()?;
        loop {
            match self.peek() {
                Some(Tok::Op('!')) => {
                    self.pos += 1;
                    v = Value::plain(factorial(plain_number(&v, "!")?, self)?);
                }
                _ => return Ok(v),
            }
        }
    }

    /// A variable's value: bound here, defined above, or a constant.
    fn lookup(&self, name: &str) -> Result<Value, CalcError> {
        if let Some((_, v)) = self.locals.iter().rev().find(|(n, _)| n == name) {
            return Ok(v.clone());
        }
        if let Some(v) = self.env.vars.get(name) {
            return Ok(v.clone());
        }
        if let Some(v) = self.env.solved.get(name) {
            return Ok(v.clone());
        }
        match name {
            "π" => Ok(Value::plain(std::f64::consts::PI)),
            "e" => Ok(Value::plain(std::f64::consts::E)),
            _ => Err(CalcError::Undefined(name.to_string())),
        }
    }

    fn atom(&mut self) -> Result<Value, CalcError> {
        self.step()?;
        let tok = self.peek().cloned().ok_or(CalcError::Syntax)?;
        self.pos += 1;
        match tok {
            Tok::Num(n) => Ok(Value::plain(n)),
            Tok::Unit(u) => attach(&Value::plain(1.0), &u),
            Tok::Name(name) => match self.peek() {
                // `f(…)`: a function called.
                Some(Tok::Open) => {
                    let start = self.pos + 1;
                    let mut depth = 0usize;
                    let mut end = None;
                    for (k, t) in self.toks.iter().enumerate().skip(self.pos) {
                        match t {
                            Tok::Open => depth += 1,
                            Tok::Close => {
                                depth = depth.saturating_sub(1);
                                if depth == 0 {
                                    end = Some(k);
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                    let end = end.ok_or(CalcError::Syntax)?;
                    let args = split_args(self.toks.get(start..end).unwrap_or(&[]));
                    self.pos = end + 1;
                    self.call(&name, &args)
                }
                Some(Tok::Group(Expr::Toks(t))) => {
                    // `log(8; 2)` built up: one bracket group holding the separators.
                    let args = split_args(t);
                    self.pos += 1;
                    self.call(&name, &args)
                }
                Some(Tok::List(args)) => {
                    let args = args.clone();
                    self.pos += 1;
                    self.call(&name, &args)
                }
                _ => self.lookup(&name),
            },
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
            Tok::Deriv(var) => self.derivative(&var),
            Tok::Op(_) | Tok::Close | Tok::Sep | Tok::List(_) => Err(CalcError::Syntax),
        }
    }

    /// `d/dx` and what follows it: its derivative at the value `x` has, numerically.
    fn derivative(&mut self, var: &str) -> Result<Value, CalcError> {
        let x = self.lookup(var)?.relative();
        let start = self.pos;
        // Read once, for where it ends.
        self.unary()?;
        let body = self.toks.get(start..self.pos).unwrap_or(&[]).to_vec();
        let h = 1e-3 * x.number.abs().max(1.0);
        let mut locals = self.locals.to_vec();
        let mut unit: Option<Unit> = None;
        let mut at = |t: f64| -> Result<f64, CalcError> {
            locals.push((var.to_string(), Value { number: t, ..x.clone() }));
            let v = self.eval(&body, &locals);
            locals.pop();
            let v = v?.relative();
            same_kind(&mut unit, &v)?;
            Ok(v.number)
        };
        let (a, b, c, d) = (at(x.number + 2.0 * h)?, at(x.number + h)?, at(x.number - h)?, at(x.number - 2.0 * h)?);
        let unit = unit.unwrap_or_default().times(&x.unit, -1).map_err(unit_error)?;
        Ok(Value { number: (-a + 8.0 * b - 8.0 * c + d) / (12.0 * h), unit, absolute: false })
    }

    fn expr(&mut self, e: &Expr) -> Result<Value, CalcError> {
        self.depth += 1;
        if self.depth > MAX_NESTING {
            return Err(CalcError::TooDeep);
        }
        let v = match e {
            Expr::Num(n) => Ok(Value::plain(*n)),
            Expr::Var(name) => self.lookup(name),
            Expr::Bin(op, l, r) => {
                let l = self.expr(l)?;
                let r = self.expr(r)?;
                binary(*op, &l, &r)
            }
            Expr::Root(index, radicand) => {
                let n = self.expr(index)?;
                let x = self.expr(radicand)?;
                root(plain_number(&n, "√")?, &x)
            }
            Expr::Toks(toks) => self.eval(toks, self.locals),
            Expr::Abs(toks) => self.eval(toks, self.locals).map(|v| v.with_shown(v.shown().abs())),
            Expr::Call(name, args) => self.call(name, args),
            Expr::Nary { op, var, from, to, body } => self.nary(*op, var, (from, to), body),
        };
        self.depth -= 1;
        v
    }

    /// A function called with `args`: one defined above, or one of [`FUNCTIONS`].
    fn call(&mut self, name: &str, args: &[Vec<Tok>]) -> Result<Value, CalcError> {
        self.step()?;
        let name = if self.env.funcs.contains_key(name) { name } else { canonical(name) };
        if self.depth > MAX_NESTING {
            return Err(CalcError::TooDeep);
        }
        let values = args.iter().map(|a| self.eval(a, self.locals)).collect::<Result<Vec<Value>, _>>();
        if let Some(f) = self.env.funcs.get(name) {
            if f.params.len() != args.len() {
                return Err(CalcError::Arguments(name.to_string(), values_taken(f.params.len(), Some(f.params.len()))));
            }
            // The body sees its parameters and what is defined above, not the caller's locals.
            let locals: Vec<(String, Value)> = f.params.iter().cloned().zip(values?).collect();
            return self.eval(&f.body, &locals);
        }
        let Some(&(_, least, most, ..)) = FUNCTIONS.iter().find(|f| f.0 == name) else {
            return Err(CalcError::NotAFunction(name.to_string()));
        };
        if args.len() < least || most.is_some_and(|m| args.len() > m) {
            return Err(CalcError::Arguments(name.to_string(), values_taken(least, most)));
        }
        let v = values?;
        let first = v.first().cloned().unwrap_or_default();
        // Functions that keep their argument's unit.
        match name {
            "sqrt" => return root(2.0, &first),
            "abs" => return Ok(first.with_shown(first.shown().abs())),
            "floor" => return Ok(first.with_shown(first.shown().floor())),
            "ceil" => return Ok(first.with_shown(first.shown().ceil())),
            "trunc" => return Ok(first.with_shown(first.shown().trunc())),
            "round" => {
                let n = v.get(1).map(|d| plain_number(d, name)).transpose()?.unwrap_or(0.0).round().clamp(-15.0, 15.0);
                let p = 10f64.powf(n);
                return Ok(first.with_shown((first.shown() * p).round() / p));
            }
            "mod" => {
                let Some(m) = v.get(1) else { return Ok(first) };
                kinds_match(&first, m)?;
                if m.number == 0.0 {
                    return Err(CalcError::DivisionByZero);
                }
                return Ok(Value { number: first.number.rem_euclid(m.number), ..first.clone() });
            }
            "min" | "max" => {
                let mut best = first.clone();
                for x in v.iter().skip(1) {
                    kinds_match(&first, x)?;
                    if (name == "min" && x.number < best.number) || (name == "max" && x.number > best.number) {
                        best = Value { number: x.number, ..first.clone() };
                    }
                }
                return Ok(best);
            }
            "sign" => return Ok(Value::plain(if first.number == 0.0 { 0.0 } else { first.relative().number.signum() })),
            "arctan" if v.len() == 2 => {
                let xx = v.get(1).cloned().unwrap_or_default();
                kinds_match(&first, &xx)?;
                let a = first.number.atan2(xx.number);
                return Ok(Value::plain(if self.opts.degrees { a.to_degrees() } else { a }));
            }
            _ => {}
        }
        // The rest take plain numbers.
        let p = v.iter().map(|x| plain_number(x, name)).collect::<Result<Vec<f64>, _>>()?;
        let x = p.first().copied().unwrap_or(0.0);
        let y = p.get(1).copied();
        let rad = |a: f64| if self.opts.degrees { a.to_radians() } else { a };
        let angle = |a: f64| if self.opts.degrees { a.to_degrees() } else { a };
        let whole = |a: f64| if a.fract() == 0.0 && a >= 0.0 { Ok(a) } else { Err(CalcError::NotANumber) };
        let n = match name {
            "exp" => x.exp(),
            "ln" => x.ln(),
            "log" => match y {
                Some(1.0) => return Err(CalcError::DivisionByZero),
                Some(b) => x.ln() / b.ln(),
                None => x.log10(),
            },
            "sin" => rad(x).sin(),
            "cos" => rad(x).cos(),
            "tan" => rad(x).tan(),
            "cot" => divide(1.0, rad(x).tan())?,
            "sec" => divide(1.0, rad(x).cos())?,
            "csc" => divide(1.0, rad(x).sin())?,
            "arcsin" => angle(x.asin()),
            "arccos" => angle(x.acos()),
            "arctan" => angle(x.atan()),
            "arccot" => angle(if x == 0.0 { std::f64::consts::FRAC_PI_2 } else { (1.0 / x).atan() }),
            "sinh" => x.sinh(),
            "cosh" => x.cosh(),
            "tanh" => x.tanh(),
            "coth" => divide(1.0, x.tanh())?,
            "arsinh" => x.asinh(),
            "arcosh" => x.acosh(),
            "artanh" => x.atanh(),
            "C" | "P" => {
                let (n, k) = (whole(x)?, whole(y.unwrap_or(0.0))?);
                if k > n {
                    return Err(CalcError::NotANumber);
                }
                let k = if name == "C" { k.min(n - k) } else { k };
                if k > MAX_TERMS as f64 {
                    return Err(CalcError::TooMuchWork);
                }
                let mut r = 1.0;
                for i in 0..(k as i64) {
                    self.step()?;
                    r *= (n - i as f64) / if name == "C" { i as f64 + 1.0 } else { 1.0 };
                }
                r
            }
            _ => return Err(CalcError::NotAFunction(name.to_string())),
        };
        Ok(Value::plain(n))
    }

    /// `∫ₐᵇ … dx` numerically (adaptive Simpson), `∑ᵢ₌ₐᵇ` and `∏ᵢ₌ₐᵇ` term by term.
    fn nary(&mut self, op: char, var: &str, (from, to): (&[Tok], &[Tok]), body: &[Tok]) -> Result<Value, CalcError> {
        let (a, b) = (self.eval(from, self.locals)?.relative(), self.eval(to, self.locals)?.relative());
        let mut locals = self.locals.to_vec();
        let mut body_unit: Option<Unit> = None;
        if op == '∫' {
            kinds_match(&a, &b)?;
            let over = if a.unit.is_none() { b.unit.clone() } else { a.unit.clone() };
            let mut f = |t: f64| -> Result<f64, CalcError> {
                locals.push((var.to_string(), Value { number: t, unit: over.clone(), absolute: false }));
                let v = self.eval(body, &locals);
                locals.pop();
                let v = v?.relative();
                same_kind(&mut body_unit, &v)?;
                Ok(v.number)
            };
            let number = if a.number == b.number {
                0.0
            } else {
                let (lo, hi, sign) = if a.number < b.number { (a.number, b.number, 1.0) } else { (b.number, a.number, -1.0) };
                let (fa, fm, fb) = (f(lo)?, f((lo + hi) / 2.0)?, f(hi)?);
                let whole = (hi - lo) / 6.0 * (fa + 4.0 * fm + fb);
                sign * simpson(&mut f, (lo, hi), (fa, fm, fb), whole, 1e-9 * whole.abs().max(1.0), 24)?
            };
            let unit = body_unit.unwrap_or_default().times(&over, 1).map_err(unit_error)?;
            return Ok(Value { number, unit, absolute: false });
        }
        if !a.is_plain_number() || !b.is_plain_number() || a.number.fract() != 0.0 || b.number.fract() != 0.0 {
            return Err(CalcError::BadRange);
        }
        if b.number - a.number + 1.0 > MAX_TERMS as f64 {
            return Err(CalcError::TooMuchWork);
        }
        let mut acc: Option<Value> = None;
        let mut i = a.number;
        while i <= b.number {
            locals.push((var.to_string(), Value::plain(i)));
            let t = self.eval(body, &locals);
            locals.pop();
            let t = t?;
            acc = Some(match acc {
                None => t,
                Some(acc) if op == '∑' => add('+', &acc, &t, self.budget)?,
                Some(acc) => binary('*', &acc, &t)?,
            });
            i += 1.0;
        }
        Ok(acc.unwrap_or_else(|| Value::plain(if op == '∑' { 0.0 } else { 1.0 })))
    }
}

/// Keeps the unit of the first value a sum, integral or derivative calculated, and checks the
/// next ones are of its kind.
fn same_kind(unit: &mut Option<Unit>, v: &Value) -> Result<(), CalcError> {
    match unit {
        Some(u) if u.has_unknown() || v.unit.has_unknown() => units_match(u, &v.unit),
        Some(u) if u.dim() != v.unit.dim() => Err(CalcError::UnitMismatch(u.text(), v.unit.text())),
        Some(_) => Ok(()),
        None => {
            *unit = Some(v.unit.clone());
            Ok(())
        }
    }
}

/// `v` as a plain number, for `function`: a value with a unit (other than `%`) is an error.
fn plain_number(v: &Value, function: &str) -> Result<f64, CalcError> {
    if v.unit.has_unknown() {
        return Err(CalcError::UnitRelation(v.unit.clone()));
    }
    if v.is_plain_number() { Ok(v.number) } else { Err(CalcError::NeedsNoUnit(function.to_string())) }
}

/// Whether two units, some of an unknown not known yet, are of one kind; what must hold for them
/// to be goes to the solver as an error.
fn units_match(a: &Unit, b: &Unit) -> Result<(), CalcError> {
    let ratio = a.times(b, -1).map_err(unit_error)?;
    if ratio.has_unknown() {
        Err(CalcError::UnitRelation(ratio))
    } else if ratio.dim() == [0; 7] {
        Ok(())
    } else {
        Err(CalcError::UnitMismatch(a.without_unknown(None).text(), b.without_unknown(None).text()))
    }
}

/// Whether two values can be added or compared: both plain numbers, or units of one kind.
fn kinds_match(a: &Value, b: &Value) -> Result<(), CalcError> {
    if a.unit.has_unknown() || b.unit.has_unknown() {
        return units_match(&a.unit, &b.unit);
    }
    match (a.unit.is_none(), b.unit.is_none()) {
        (true, true) => Ok(()),
        (false, true) if a.is_plain_number() => Ok(()),
        (true, false) if b.is_plain_number() => Ok(()),
        (false, true) => Err(CalcError::Unitless(a.unit.text())),
        (true, false) => Err(CalcError::Unitless(b.unit.text())),
        (false, false) if a.unit.dim() == b.unit.dim() => Ok(()),
        (false, false) => Err(CalcError::UnitMismatch(a.unit.text(), b.unit.text())),
    }
}

/// `a + b` or `a − b`: units of one kind, written in the first term's unit (`6 m + 50 cm` is
/// `6,5 m`). A temperature minus a temperature is a difference; two temperatures added are
/// noted.
fn add(op: char, a: &Value, b: &Value, budget: &Budget) -> Result<Value, CalcError> {
    kinds_match(a, b)?;
    let unit = if a.unit.is_none() { b.unit.clone() } else { a.unit.clone() };
    let absolute = match (a.absolute, b.absolute) {
        (true, true) if op == '+' => {
            budget.temperature_sum.set(true);
            true
        }
        (true, true) => false,
        (true, false) => true,
        (false, true) => op == '+',
        (false, false) => false,
    };
    budget.largest.set(budget.largest.get().max(a.number.abs()).max(b.number.abs()));
    let number = if op == '+' { a.number + b.number } else { a.number - b.number };
    Ok(Value { number, unit, absolute })
}

/// `l op r` for `·`, `/` and `^`: units multiply, divide and rise with the values.
fn binary(op: char, l: &Value, r: &Value) -> Result<Value, CalcError> {
    let (l, r) = (l.relative(), r.relative());
    // A percentage times anything but a percentage is a plain number (`50 % · 8` is 4).
    let scales = |u: Unit| if l.unit.is_scale() && r.unit.is_scale() { u } else { u.without_scales() };
    match op {
        '*' => Ok(Value { number: l.number * r.number, unit: scales(l.unit.times(&r.unit, 1).map_err(unit_error)?), absolute: false }),
        '/' => Ok(Value { number: divide(l.number, r.number)?, unit: scales(l.unit.times(&r.unit, -1).map_err(unit_error)?), absolute: false }),
        '^' => {
            let n = plain_number(&r, "^")?;
            Ok(Value { number: l.number.powf(n), unit: l.unit.pow(n).map_err(unit_error)?, absolute: false })
        }
        '+' | '-' => add(op, &l, &r, &Budget::default()),
        _ => Err(CalcError::Syntax),
    }
}

fn divide(l: f64, r: f64) -> Result<f64, CalcError> {
    if r == 0.0 { Err(CalcError::DivisionByZero) } else { Ok(l / r) }
}

fn negate(v: &Value) -> Value {
    let r = v.relative();
    Value { number: -r.number, ..r }
}

/// `v` in unit `u` (`6` and `m` is `6 m`; `30` and `°C` is the temperature 30 °C).
fn attach(v: &Value, u: &Unit) -> Result<Value, CalcError> {
    match u.temperature() {
        Some(t) if v.unit.is_none() => Ok(Value { number: v.number * t.factor + t.offset, unit: u.clone(), absolute: true }),
        None if v.unit.is_none() && u.is_scale() => Ok(Value { number: v.number * u.factor(), unit: u.clone(), absolute: false }),
        _ => binary('*', v, &Value { number: u.factor(), unit: u.clone(), absolute: false }),
    }
}

/// How many values a function takes, in words.
fn values_taken(least: usize, most: Option<usize>) -> String {
    let n = |k: usize| if k == 1 { "1 value".to_string() } else { format!("{k} values") };
    match most {
        Some(m) if m == least => n(least),
        Some(m) => format!("{least} to {}", n(m)),
        None => format!("at least {}", n(least)),
    }
}

/// One step of adaptive Simpson integration over `lo..hi`, whose ends and middle `f` gave.
fn simpson(
    f: &mut dyn FnMut(f64) -> Result<f64, CalcError>,
    (lo, hi): (f64, f64),
    (fa, fm, fb): (f64, f64, f64),
    whole: f64,
    eps: f64,
    depth: u32,
) -> Result<f64, CalcError> {
    let m = (lo + hi) / 2.0;
    let (lm, rm) = ((lo + m) / 2.0, (m + hi) / 2.0);
    let (flm, frm) = (f(lm)?, f(rm)?);
    let left = (m - lo) / 6.0 * (fa + 4.0 * flm + fm);
    let right = (hi - m) / 6.0 * (fm + 4.0 * frm + fb);
    let delta = left + right - whole;
    if depth == 0 || delta.abs() <= 15.0 * eps {
        return Ok(left + right + delta / 15.0);
    }
    Ok(simpson(f, (lo, m), (fa, flm, fm), left, eps / 2.0, depth - 1)? + simpson(f, (m, hi), (fm, frm, fb), right, eps / 2.0, depth - 1)?)
}

/// `n!` for a whole number up to 170 (beyond, it is too large for a number).
fn factorial(n: f64, p: &Parser<'_>) -> Result<f64, CalcError> {
    if n.fract() != 0.0 || !(0.0..=170.0).contains(&n) {
        return Err(CalcError::NotANumber);
    }
    let mut r = 1.0;
    for i in 2..=(n as u32) {
        p.step()?;
        r *= f64::from(i);
    }
    Ok(r)
}

/// The `n`th root of `x`; an odd root of a negative number is negative (∛−8 = −2). Units take
/// the root too (`√(16 m²)` is `4 m`).
fn root(n: f64, x: &Value) -> Result<Value, CalcError> {
    if n == 0.0 {
        return Err(CalcError::DivisionByZero);
    }
    let x = x.relative();
    let unit = x.unit.pow(1.0 / n).map_err(unit_error)?;
    let number = if x.number < 0.0 && n.fract() == 0.0 && (n as i64) % 2 != 0 { -(-x.number).powf(1.0 / n) } else { x.number.powf(1.0 / n) };
    Ok(Value { number, unit, absolute: false })
}

fn finite(v: Value) -> Result<Value, CalcError> {
    if v.number.is_finite() { Ok(v) } else { Err(CalcError::NotANumber) }
}

/// The unit chosen for a result: the marked unit run in what follows its `=`.
fn chosen_unit(written: &Arg) -> Option<Result<Unit, CalcError>> {
    written.iter().find_map(|n| match n {
        MNode::Run(r) if is_unit_run(r) && r.text.contains(CHOSEN_UNIT) => Some(Unit::parse(&r.text).map_err(unit_error)),
        _ => None,
    })
}

/// The result written after a formula's `=`: its number, and its unit (`chosen`, else its own).
pub fn format_result(v: &Value, chosen: Option<&Unit>, options: &CalcOptions) -> Arg {
    let unit = chosen.unwrap_or(&v.unit);
    let mut nodes = format_value(&Value::plain(v.shown_in(unit)), options);
    if !unit.is_none() {
        nodes.push(unit_run(&unit.text(), chosen.is_some()));
    }
    nodes
}

/// The result as math nodes: `11`, `2,5`, `−0,333`, `1.234.567` with thousands grouped, or
/// `1,5·10⁸` (a power of ten as [`CalcOptions::notation`] says).
pub fn format_value(v: &Value, options: &CalcOptions) -> Arg {
    let x = if v.number == 0.0 { 0.0 } else { v.number };
    let digits = usize::from(options.digits.min(15));
    let abs = x.abs();
    // As it will be written (999,9996 is written 1000).
    let rounded = plain(abs, digits, '.', false).parse::<f64>().unwrap_or(abs);
    let step = match options.notation {
        Notation::Engineering => 3,
        _ => 1,
    };
    let powered = abs != 0.0
        && match options.notation {
            Notation::Auto => abs >= 1e15 || abs < 10f64.powi(-(digits as i32)),
            Notation::Scientific => abs < 1.0 || rounded >= 10.0,
            Notation::Engineering => abs < 1.0 || rounded >= 1000.0,
        };
    if powered {
        let mut exp = (abs.log10().floor() as i32).div_euclid(step) * step;
        let mut mantissa = x / 10f64.powi(exp);
        // Rounding may carry the mantissa to the next power (9,9996 → 10,000).
        let top = 10f64.powi(step);
        if plain(mantissa.abs(), digits, '.', false).parse::<f64>().is_ok_and(|m| m >= top) {
            mantissa /= top;
            exp += step;
        }
        if exp != 0 {
            return vec![
                MNode::Run(MRun::new(format!("{}·", plain(mantissa, digits, options.decimal, false)))),
                MNode::Script {
                    kind: ScriptKind::Sup,
                    base: vec![MNode::Run(MRun::new("10"))],
                    sub: Vec::new(),
                    sup: vec![MNode::Run(MRun::new(exp.to_string().replace('-', "−")))],
                },
            ];
        }
    }
    vec![MNode::Run(MRun::new(plain(x, digits, options.decimal, options.thousands)))]
}

/// `x` rounded to `digits` decimals, trailing zeros dropped, with `decimal`, a real minus, and
/// thousands grouped when `thousands` (with `.` beside a decimal comma, `,` beside a point).
fn plain(x: f64, digits: usize, decimal: char, thousands: bool) -> String {
    let s = format!("{x:.digits$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    let s = if s == "-0" { "0".to_string() } else { s };
    let (sign, rest) = match s.strip_prefix('-') {
        Some(r) => ("−", r),
        None => ("", s.as_str()),
    };
    let (int, frac) = rest.split_once('.').map_or((rest, None), |(i, f)| (i, Some(f)));
    let int = if thousands && int.len() > 3 {
        let group = if decimal == ',' { '.' } else { ',' };
        let mut out = String::with_capacity(int.len() + int.len() / 3);
        for (k, c) in int.chars().enumerate() {
            if k > 0 && (int.len() - k) % 3 == 0 {
                out.push(group);
            }
            out.push(c);
        }
        out
    } else {
        int.to_string()
    };
    match frac {
        Some(f) => format!("{sign}{int}{decimal}{f}"),
        None => format!("{sign}{int}"),
    }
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
        assert_eq!(out[1].value, Ok(Value::plain(11.0)));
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
        assert_eq!(out[1].value, Ok(Value::plain(6.0)));
    }

    #[test]
    fn a_definition_can_show_its_value() {
        let out = texts(&["r := 2", "A := 3·r^2 = 0"], &CalcOptions::default());
        assert_eq!(out[1].defines.as_deref(), Some("A"));
        assert_eq!(shown(&out[1]), "A := 3·r^2 =12");
    }

    #[test]
    fn the_decimal_separator_follows_the_options() {
        let comma = CalcOptions { decimal: ',', ..Default::default() };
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
        assert_eq!(value("2 + 3·4 ="), Ok(Value::plain(14.0)));
        assert_eq!(value("(2 + 3)·4 ="), Ok(Value::plain(20.0)));
        assert_eq!(value("2a + b ="), Ok(Value::plain(10.0)));
        assert_eq!(value("2(a + b) ="), Ok(Value::plain(14.0)));
        assert_eq!(value("−a^2 ="), Ok(Value::plain(-9.0)));
        assert_eq!(value("2^3^2 ="), Ok(Value::plain(512.0)));
        assert_eq!(value("12/b/3 ="), Ok(Value::plain(1.0)));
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
        assert_eq!(out[2].value, Ok(Value::plain(10.0)));
    }

    #[test]
    fn define_split_across_runs_and_the_colon_equals_sign() {
        let a = vec![run("k :"), run("= 7")];
        let b = vec![run("m ≔ k + 1")];
        let c = vec![run("m =")];
        let out = calculate(&[a, b, c], &CalcOptions::default());
        assert_eq!(out[0].defines.as_deref(), Some("k"));
        assert_eq!(out[2].value, Ok(Value::plain(8.0)));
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
            format_value(&Value::plain(x), &d)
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
            let notation = [Notation::Auto, Notation::Scientific, Notation::Engineering][(next() % 3) as usize];
            let options = CalcOptions { decimal, digits: (next() % 20) as u8, degrees: next() % 2 == 0, notation, thousands: next() % 2 == 0 };
            let formulas = vec![vec![run("x := 2")], vec![run(&text)], vec![run(&text), run("=")]];
            let _ = calculate(&formulas, &options);
        }
    }

    #[test]
    fn ambiguous_names_and_new_values_are_warnings() {
        let d = CalcOptions::default();
        let out = texts(&["a := 2", "b := 3", "ab := 10", "ab =", "a := 2", "a := 4", "a·b ="], &d);
        assert_eq!(out[3].value, Ok(Value::plain(10.0)), "the name is read");
        assert_eq!(out[3].warning, Some(CalcWarning::Ambiguous { name: "ab".into(), product: "a·b".into() }));
        assert_eq!(out[4].warning, None, "the same value again");
        assert_eq!(out[5].warning, Some(CalcWarning::Redefined { name: "a".into(), before: 2.0 }));
        assert_eq!(out[6].warning, None);
        assert_eq!(out[6].value, Ok(Value::plain(12.0)));
    }

    /// Values of single formulas after `defs`, rounded to 6 decimals; errors as they are.
    fn values(defs: &[&str], shown: &[&str], options: &CalcOptions) -> Vec<Result<f64, CalcError>> {
        let all: Vec<&str> = defs.iter().chain(shown).copied().collect();
        texts(&all, options).into_iter().skip(defs.len()).map(|o| o.value.map(|v| (v.number * 1e6).round() / 1e6)).collect()
    }

    #[test]
    fn built_in_functions_calculate() {
        let d = CalcOptions::default();
        let got = values(
            &[],
            &[
                "sin(30)=",
                "cos(60)=",
                "tan(45)=",
                "asin(0.5)=",
                "atan2(1,1)=",
                "exp(0)=",
                "ln(e)=",
                "log(1000)=",
                "log(8;2)=",
                "sqrt(16)=",
                "abs(-3)=",
                "round(2.71828;2)=",
                "floor(2.7)=",
                "ceil(2.1)=",
                "trunc(-2.7)=",
                "sign(-5)=",
                "mod(7;3)=",
                "min(4;2;8)=",
                "max(4;2;8)=",
                "C(5;2)=",
                "P(5;2)=",
                "5!=",
                "π=",
                "2sin(30)=",
                "sinh(0)=",
                "cosh(0)=",
                "cot(45)=",
            ],
            &d,
        );
        let want = [
            0.5,
            0.5,
            1.0,
            30.0,
            45.0,
            1.0,
            1.0,
            3.0,
            3.0,
            4.0,
            3.0,
            2.72,
            2.0,
            3.0,
            -2.0,
            -1.0,
            1.0,
            2.0,
            8.0,
            10.0,
            20.0,
            120.0,
            (std::f64::consts::PI * 1e6).round() / 1e6,
            1.0,
            0.0,
            1.0,
            1.0,
        ];
        assert_eq!(got, want.iter().map(|w| Ok(*w)).collect::<Vec<_>>());
    }

    #[test]
    fn angles_are_degrees_unless_set_otherwise() {
        let d = CalcOptions::default();
        assert_eq!(values(&[], &["sin(30°)=", "sin(π/6 rad)=", "cos(0.5π rad)="], &d), [Ok(0.5), Ok(0.5), Ok(0.0)]);
        let rad = CalcOptions { degrees: false, ..Default::default() };
        assert_eq!(
            values(&[], &["sin(π/6)=", "sin(30°)=", "arcsin(1)="], &rad),
            [Ok(0.5), Ok(0.5), Ok((std::f64::consts::FRAC_PI_2 * 1e6).round() / 1e6)]
        );
    }

    #[test]
    fn arguments_follow_the_decimal_separator() {
        let comma = CalcOptions { decimal: ',', ..Default::default() };
        assert_eq!(values(&[], &["log(8;2)=", "max(2,5;1,5)=", "round(2,71828;2)="], &comma), [Ok(3.0), Ok(2.5), Ok(2.72)]);
        // With a decimal comma, a comma is part of a number: `max(2,5)` is max of 2.5.
        assert_eq!(values(&[], &["max(2,5)="], &comma), [Ok(2.5)]);
    }

    #[test]
    fn functions_defined_above_are_called() {
        let d = CalcOptions::default();
        let out = texts(&["f(x):=x^2+1", "f(3)=", "M(q;L):=q·L^2/8", "M(2.5;6)=", "a:=2", "g(x):=a·x", "g(5)=", "f(f(1))="], &d);
        assert_eq!(out[0].function.as_deref(), Some("f"));
        assert_eq!(out[0].value, Ok(Value::plain(0.0)));
        let v = |i: usize| out[i].value.clone().map(|v| v.number);
        assert_eq!([v(1), v(3), v(6), v(7)], [Ok(10.0), Ok(11.25), Ok(10.0), Ok(5.0)]);
        let errs = values(&["f(x):=x+1"], &["f(1;2)=", "h(2)=", "f(x):=x=", "f(x;x):=x"], &d);
        assert_eq!(errs[0], Err(CalcError::Arguments("f".into(), "1 value".into())));
        assert_eq!(errs[1], Err(CalcError::NotAFunction("h".into())));
        assert_eq!(errs[2], Err(CalcError::FunctionValue));
        assert_eq!(errs[3], Err(CalcError::BadName));
        assert_eq!(values(&[], &["sin(1;2)=", "min()="], &d)[0], Err(CalcError::Arguments("sin".into(), "1 value".into())));
    }

    #[test]
    fn each_formula_says_which_variables_it_reads() {
        let d = CalcOptions::default();
        let out = texts(&["a:=2", "b:=a·a+c", "f(x):=a·x+b", "f(b)+π=", "g(2)="], &d);
        let uses: Vec<Vec<String>> = out.iter().map(|o| o.uses.clone()).collect();
        let n = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // Each once, a function's parameter and the function called are not variables.
        assert_eq!(uses, [n(&[]), n(&["a", "c"]), n(&["a", "b"]), n(&["b", "π"]), n(&[])]);
        // A sum's or an integral's own variable is not one defined above.
        let f = crate::math::parse_linear("∑_(i=1)^n▒(i·k)+∫_0^1▒〖x dx〗=");
        let out = calculate(&[vec![run("n:=3")], vec![run("k:=2")], vec![run("i:=7")], f], &d);
        assert_eq!(out[3].uses, n(&["n", "k"]));
    }

    #[test]
    fn a_function_calling_itself_stops() {
        let d = CalcOptions::default();
        let got = values(&["f(x):=f(x)+f(x)"], &["f(1)="], &d);
        assert!(matches!(got[0], Err(CalcError::TooDeep | CalcError::TooMuchWork)), "{got:?}");
    }

    #[test]
    fn built_ins_can_be_redefined_with_a_warning() {
        let d = CalcOptions::default();
        let out = texts(&["e:=5", "e·2=", "sin(x):=x", "sin(30)="], &d);
        assert_eq!(out[0].warning, Some(CalcWarning::Shadows("e".into())));
        assert_eq!(out[1].value, Ok(Value::plain(10.0)));
        assert_eq!(out[2].warning, Some(CalcWarning::Shadows("sin".into())));
        assert_eq!(out[3].value, Ok(Value::plain(30.0)));
    }

    fn nary(chr: char, sub: Arg, sup: Arg, e: Arg) -> MNode {
        MNode::Nary { chr, lim_loc: None, grow: false, sub_hide: false, sup_hide: false, sub, sup, e }
    }

    #[test]
    fn integrals_sums_and_products_calculate() {
        let d = CalcOptions::default();
        let integral = |from: &str, to: &str, body: &str| vec![nary('∫', vec![run(from)], vec![run(to)], vec![run(body)]), run("=")];
        let formulas = vec![
            vec![run("L:=4")],
            integral("0", "2", "x^2 dx"),
            integral("0", "L", "3t^2 dt"),
            integral("0", "π", "sin(x rad) dx"),
            integral("2", "0", "x dx"),
            vec![nary('∑', vec![run("i=1")], vec![run("10")], vec![run("i^2")]), run("=")],
            vec![nary('∏', vec![run("k=1")], vec![run("5")], vec![run("k")]), run("=")],
            integral("0", "1", "x^2"),
            vec![nary('∫', vec![], vec![], vec![run("x dx")]), run("=")],
            vec![nary('∑', vec![run("i")], vec![run("3")], vec![run("i")]), run("=")],
            vec![nary('∑', vec![run("i=1")], vec![run("1e9")], vec![run("i")]), run("=")],
        ];
        let out = calculate(&formulas, &d);
        let v = |i: usize| out[i].value.clone().map(|v| (v.number * 1e6).round() / 1e6);
        assert_eq!(v(1), Ok(2.666667));
        assert_eq!(v(2), Ok(64.0));
        assert_eq!(v(3), Ok(2.0));
        assert_eq!(v(4), Ok(-2.0));
        assert_eq!(v(5), Ok(385.0));
        assert_eq!(v(6), Ok(120.0));
        assert_eq!(v(7), Err(CalcError::NoDifferential));
        assert_eq!(v(8), Err(CalcError::Indefinite));
        assert_eq!(v(9), Err(CalcError::BadRange));
        assert!(v(10).is_err());
    }

    #[test]
    fn the_derivative_at_a_variables_value() {
        let d = CalcOptions::default();
        let deriv = MNode::Frac { kind: FracKind::Bar, num: vec![run("d")], den: vec![run("dx")] };
        let formulas = vec![
            vec![run("x:=2")],
            vec![
                deriv.clone(),
                MNode::Delim { beg: Some('('), end: Some(')'), sep: None, grow: true, shp_match: false, elems: vec![vec![run("x^3")]] },
                run("="),
            ],
            vec![run("f(t):=t^2")],
            vec![deriv, run("f(x)=")],
        ];
        let out = calculate(&formulas, &d);
        let v = |i: usize| out[i].value.clone().map(|v| (v.number * 1e4).round() / 1e4);
        assert_eq!(v(1), Ok(12.0));
        assert_eq!(v(3), Ok(4.0));
    }

    #[test]
    fn the_editors_function_and_bar_structures_calculate() {
        let d = CalcOptions::default();
        let func = |name: Arg, e: Arg| MNode::Func { name, e };
        let paren = |a: Vec<Arg>| MNode::Delim { beg: Some('('), end: Some(')'), sep: Some(','), grow: true, shp_match: false, elems: a };
        let formulas = vec![
            vec![func(vec![run("sin")], vec![run("30")]), run("=")],
            vec![
                func(vec![MNode::Script { kind: ScriptKind::Sub, base: vec![run("log")], sub: vec![run("2")], sup: vec![] }], vec![run("8")]),
                run("="),
            ],
            vec![func(vec![run("max")], vec![paren(vec![vec![run("1")], vec![run("7")], vec![run("3")]])]), run("=")],
            vec![MNode::Delim { beg: Some('|'), end: Some('|'), sep: None, grow: true, shp_match: false, elems: vec![vec![run("2-5")]] }, run("=")],
            vec![func(vec![run("lim")], vec![run("x")]), run("=")],
        ];
        let out = calculate(&formulas, &d);
        let v = |i: usize| out[i].value.clone().map(|v| (v.number * 1e6).round() / 1e6);
        assert_eq!([v(0), v(1), v(2), v(3)], [Ok(0.5), Ok(3.0), Ok(7.0), Ok(3.0)]);
        assert_eq!(v(4), Err(CalcError::NotAFunction("lim".into())));
    }

    #[test]
    fn function_names_are_not_ambiguous_names() {
        // `sin` used as a function with `s`, `i` and `n` defined is no ambiguous name.
        let d = CalcOptions::default();
        let out = texts(&["s:=1", "i:=2", "n:=3", "sin(30)="], &d);
        assert_eq!(out[3].warning, None);
        assert!(out[3].value.as_ref().is_ok_and(|v| (v.number - 0.5).abs() < 1e-12));
    }

    /// A formula with units: `[kN/m]` is a unit run, as the picker inserts it; `[!cm]` a unit
    /// chosen for the result.
    fn with_units(f: &str) -> Arg {
        let mut out = Vec::new();
        let mut rest = f;
        while let Some(i) = rest.find('[') {
            if i > 0 {
                out.push(run(rest.get(..i).unwrap()));
            }
            let j = rest.find(']').unwrap();
            let u = rest.get(i + 1..j).unwrap();
            out.push(match u.strip_prefix('!') {
                Some(u) => unit_run(u, true),
                None => unit_run(u, false),
            });
            rest = rest.get(j + 1..).unwrap();
        }
        if !rest.is_empty() {
            out.push(run(rest));
        }
        out
    }

    fn units(formulas: &[&str]) -> Vec<Outcome> {
        calculate(&formulas.iter().map(|f| with_units(f)).collect::<Vec<_>>(), &CalcOptions::default())
    }

    /// The value shown, rounded, and its unit.
    fn shown_with_unit(o: &Outcome) -> Result<(f64, String), CalcError> {
        o.value.clone().map(|v| ((v.shown() * 1e6).round() / 1e6, v.unit.text()))
    }

    #[test]
    fn units_follow_the_formula() {
        let out =
            units(&["L:=6[m]", "q:=2.5[kN/m]", "M:=q·L^2/8", "M=", "6[m]+50[cm]=", "12[kN·m]/(4[m])=", "6[m]/(2[m])=", "2·6[m]=", "sqrt(16[m²])="]);
        let got: Vec<_> = out.iter().skip(3).map(shown_with_unit).collect();
        let want = |n: f64, u: &str| Ok((n, u.to_string()));
        assert_eq!(got, [want(11.25, "kN·m"), want(6.5, "m"), want(3.0, "kN"), want(3.0, ""), want(12.0, "m"), want(4.0, "m")]);
        // The result is written with its unit, upright, after a thin space.
        assert_eq!(shown(&out[3]), "M=11.25\u{2009}kN·m");
        let unit = out[3].rewritten.as_ref().and_then(|n| n.last().cloned());
        assert!(matches!(unit, Some(MNode::Run(r)) if is_unit_run(&r)));
        // Written already: nothing to rewrite.
        let again = calculate(&[with_units("L:=6[m]"), out[3].rewritten.clone().unwrap()], &CalcOptions::default());
        assert_eq!(again[1].rewritten, None);
    }

    #[test]
    fn units_that_dont_fit_are_errors() {
        let out = units(&["6[m]+2[kN]=", "6[m]+2=", "ln(6[m])=", "sqrt(6[m])=", "sin(2[m])=", "6[parsec]="]);
        let errs: Vec<_> = out.iter().map(|o| o.value.clone().err()).collect();
        assert_eq!(
            errs,
            [
                Some(CalcError::UnitMismatch("m".into(), "kN".into())),
                Some(CalcError::Unitless("m".into())),
                Some(CalcError::NeedsNoUnit("ln".into())),
                Some(CalcError::UnitPower),
                Some(CalcError::NeedsNoUnit("sin".into())),
                Some(CalcError::UnknownUnit("parsec".into())),
            ]
        );
        // Percent is a plain number: 50 % of 8 is 4.
        let pct = units(&["ρ:=50[%]", "ρ=", "ρ·8="]);
        assert_eq!(shown_with_unit(&pct[1]), Ok((50.0, "%".into())));
        assert_eq!(shown_with_unit(&pct[2]), Ok((4.0, "".into())));
    }

    #[test]
    fn a_letter_typed_is_a_variable_not_a_unit() {
        let out = units(&["m:=2", "3m=", "3[m]="]);
        assert_eq!(shown_with_unit(&out[1]), Ok((6.0, "".into())));
        assert_eq!(shown_with_unit(&out[2]), Ok((3.0, "m".into())));
    }

    #[test]
    fn a_chosen_result_unit_stays() {
        let out = units(&["L:=6.5[m]", "L=[!cm]", "L=[!kN]", "F:=2[tf]", "F=[!kN]"]);
        assert_eq!(shown(&out[1]), "L=650\u{2009}\u{2060}cm");
        assert_eq!(out[2].value, Err(CalcError::ResultUnit { chosen: "kN".into(), unit: "m".into() }));
        assert_eq!(shown(&out[4]), "F=19.613\u{2009}\u{2060}kN");
    }

    #[test]
    fn temperatures_and_their_differences() {
        let out = units(&["T₁:=30[°C]", "T₂:=20[°C]", "d:=T₁-T₂", "d=", "T₂+d=", "T₁=[!K]", "T₁+T₂=", "α:=0.000012[1/K]", "α·d·10[m]=[!mm]"]);
        let t = |o: &Outcome| o.value.clone().map(|v| (v.shown() * 1e6).round() / 1e6);
        assert_eq!(t(&out[3]), Ok(10.0));
        assert_eq!(t(&out[4]), Ok(30.0));
        assert_eq!(shown(&out[5]), "T₁=303.15\u{2009}\u{2060}K");
        assert_eq!(out[6].warning, Some(CalcWarning::TemperatureSum));
        assert_eq!(out[4].warning, None);
        assert_eq!(shown(&out[8]), "α·d·10\u{2009}m=1.2\u{2009}\u{2060}mm");
    }

    #[test]
    fn sums_keep_their_terms_unit() {
        let f = vec![nary('∑', vec![run("i=1")], vec![run("3")], vec![run("2"), unit_run("kN", false)]), run("=")];
        let out = calculate(&[f], &CalcOptions::default());
        assert_eq!(shown_with_unit(&out[0]), Ok((6.0, "kN".into())));
    }

    fn written(x: f64, options: &CalcOptions) -> String {
        format_value(&Value::plain(x), options)
            .iter()
            .map(|n| match n {
                MNode::Run(r) => r.text.clone(),
                MNode::Script { sup, .. } => {
                    format!("10^{}", sup.iter().map(|n| if let MNode::Run(r) = n { r.text.as_str() } else { "" }).collect::<String>())
                }
                _ => String::new(),
            })
            .collect()
    }

    #[test]
    fn results_are_written_as_the_notation_says() {
        let o = |notation, digits| CalcOptions { notation, digits, ..CalcOptions::default() };
        let auto = o(Notation::Auto, 3);
        assert_eq!(written(12_500.0, &auto), "12500");
        assert_eq!(written(0.0001, &auto), "1·10^−4");
        let sci = o(Notation::Scientific, 3);
        assert_eq!(written(12_500.0, &sci), "1.25·10^4");
        assert_eq!(written(2.5, &sci), "2.5");
        assert_eq!(written(0.000_125, &sci), "1.25·10^−4");
        assert_eq!(written(9.9996, &sci), "1·10^1", "9,9996 rounds to 10");
        let eng = o(Notation::Engineering, 3);
        assert_eq!(written(12_500.0, &eng), "12.5·10^3");
        assert_eq!(written(1_250_000.0, &eng), "1.25·10^6");
        assert_eq!(written(0.000_125, &eng), "125·10^−6");
        assert_eq!(written(999.9996, &eng), "1·10^3");
        assert_eq!(written(250.0, &eng), "250");
        assert_eq!(written(-12_500.0, &eng), "−12.5·10^3");
        assert_eq!(written(1.23456, &o(Notation::Auto, 1)), "1.2");
        assert_eq!(written(1.23456, &o(Notation::Auto, 0)), "1");
    }

    #[test]
    fn thousands_are_grouped_as_the_region_writes_them() {
        let comma = CalcOptions { decimal: ',', thousands: true, ..CalcOptions::default() };
        assert_eq!(written(1_234_567.5, &comma), "1.234.567,5");
        assert_eq!(written(-1234.0, &comma), "−1.234");
        assert_eq!(written(999.0, &comma), "999");
        let point = CalcOptions { thousands: true, ..CalcOptions::default() };
        assert_eq!(written(1_234_567.5, &point), "1,234,567.5");
        assert_eq!(written(1_234_567.5, &CalcOptions::default()), "1234567.5");
    }

    #[test]
    fn each_formula_can_have_its_own_options() {
        let d = CalcOptions::default();
        let one = CalcOptions { digits: 1, ..d };
        let f: Vec<Arg> = ["a:=1/3", "a=", "a="].iter().map(|t| vec![run(t)]).collect();
        let out = calculate_each(&f, &[d, one, d]);
        assert_eq!(shown(&out[1]), "a=0.3");
        assert_eq!(shown(&out[2]), "a=0.333");
    }

    #[test]
    fn an_integrals_differential_can_follow_it_or_lead_it() {
        let d = CalcOptions::default();
        let integral = |e: Arg| nary('∫', vec![run("0")], vec![run("2")], e);
        let x2 = || MNode::Script { kind: ScriptKind::Sup, base: vec![run("x")], sub: Vec::new(), sup: vec![run("2")] };
        // `∫₀² x² dx =` with `dx` after the integral, and `∫₀² dx x² =` with it first.
        let after = vec![integral(vec![x2()]), run(" dx=")];
        let first = vec![integral(vec![run("dx"), x2()]), run("=")];
        for f in [after, first] {
            let out = calculate(&[f], &d);
            assert_eq!(out[0].value.as_ref().map(|v| (v.number * 1000.0).round()), Ok(2667.0), "{:?}", out[0]);
        }
        // Without one anywhere, it still says so.
        let out = calculate(&[vec![integral(vec![x2()]), run("=")]], &d);
        assert_eq!(out[0].value, Err(CalcError::NoDifferential));
        assert_eq!(leading_differential(" dt+1"), Some(("t".into(), "+1".into())));
        assert_eq!(leading_differential("x"), None);
    }

    #[test]
    fn an_equals_sign_typed_in_the_last_slot_shows_the_result() {
        let d = CalcOptions::default();
        let sum = vec![nary('∑', vec![run("i=1")], vec![run("10")], vec![run("i=")])];
        let out = calculate(&[sum], &d);
        assert_eq!(out[0].value.as_ref().map(|v| v.number), Ok(55.0));
        let rewritten = out[0].rewritten.clone().unwrap();
        assert!(matches!(rewritten.first(), Some(MNode::Nary { e, .. }) if matches!(e.as_slice(), [MNode::Run(r)] if r.text == "i")));
        assert_eq!(crate::math::to_linear(&rewritten), "∑_(i=1)^10▒i=55");
        // An integral with its differential after it: the `=` goes after the differential.
        let f = vec![nary('∫', vec![run("0")], vec![run("2")], vec![run("x=")]), run(" dx")];
        let out = calculate(&[f], &d);
        assert_eq!(out[0].value.as_ref().map(|v| v.number), Ok(2.0));
        // A formula with its own `=`, or nothing after the last slot, is left alone.
        assert_eq!(hoist_result_sign(&[run("a="), nary('∑', vec![run("i=1")], vec![run("2")], vec![run("i=")])].to_vec()), None);
        assert_eq!(hoist_result_sign(&[nary('∑', vec![run("i=1")], vec![run("2")], vec![run("i")])].to_vec()), None);
    }
}
