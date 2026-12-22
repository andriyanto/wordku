//! Solving equations (`Va − Vb ⩵ 0`) for the variables a formula reads and nothing above defines.
//!
//! The equations above the formula that share unknowns with the one wanted are looked at
//! together, with the variables as they are defined where the formula is. Equations with a single
//! unknown go first, one after another; what is left is solved as a system, from which the
//! unknowns that have too few equations are left out.
//!
//! Everything is numerical. One unknown: a straight line is solved directly; otherwise its roots
//! are looked for on both sides of zero, from 10⁻⁹ to 10¹². The smallest positive root is used
//! (without one, the closest to zero), and the formula is marked when there are others. Several
//! unknowns: Newton's method, which solves linear equations in one step, from several starting
//! points when they aren't linear.
//!
//! Units: the unknowns first get units of their own, not known yet; each addition or comparison
//! that needs units of one kind says what one of them must be (`Va − Vb` with `Va` in kN).

use super::{
    Budget, CalcError, CalcOptions, CalcWarning, Env, Equation, FUNCTIONS, Parser, Tok, Unit, Value, add, canonical, format_result, names, product_of,
};

/// Most work solving for one variable may do.
const SOLVE_WORK: u64 = 1_000_000;

/// Most work all solving in one document may do: a document made to be slow stops here.
const DOCUMENT_WORK: u64 = 8_000_000;

/// Most unknowns looked at together.
const MAX_UNKNOWNS: usize = 100;

/// How close two sides are for an equation to hold, against the size of what is in it.
const EQUAL: f64 = 1e-6;

/// Points per power of ten, and the powers of ten, between which roots are looked for.
const POINTS: i32 = 24;
const FROM: i32 = -9;
const TO: i32 = 12;

/// Solves the equations above for `want`; its value (and those of the unknowns found on the way)
/// go into [`Env::solved`]. False when no equation names it. `several` is set when there is more
/// than one solution.
pub(super) fn solve(env: &mut Env, want: &str, options: &CalcOptions, several: &mut Option<CalcWarning>) -> Result<bool, CalcError> {
    if env.equations.is_empty() || env.solved.contains_key(want) {
        return Ok(false);
    }
    if env.solving >= DOCUMENT_WORK {
        return Err(CalcError::TooMuchWork);
    }
    let budget = Budget::new(SOLVE_WORK.min(DOCUMENT_WORK - env.solving));
    let mut solver = Solver { env, options, budget: &budget };
    let found = solver.run(want, several);
    // Reading the equations is work too, so many formulas that each find nothing also stop.
    env.solving = env.solving.saturating_add(budget.work.get()).saturating_add(env.equations.len() as u64);
    found
}

/// Whether an equation's sides are equal, as far as can be said where it stands: true while it
/// has unknowns. An error when it can't be calculated whatever they are.
pub(super) fn check(env: &mut Env, e: &Equation, options: &CalcOptions) -> Result<bool, CalcError> {
    let budget = Budget::default();
    let mut solver = Solver { env, options, budget: &budget };
    let unknowns = solver.unknowns_of(e);
    if unknowns.is_empty() {
        return match solver.holds(e) {
            // An equation can hold or not only where it has a value.
            Err(CalcError::DivisionByZero | CalcError::NotANumber) => Ok(true),
            other => other,
        };
    }
    if unknowns.len() > MAX_UNKNOWNS {
        return Err(CalcError::TooMuchWork);
    }
    solver.units(std::slice::from_ref(e), &unknowns)?;
    Ok(true)
}

/// An equation while solving, with the unknowns left in it.
struct Left {
    equation: Equation,
    unknowns: Vec<String>,
}

struct Solver<'a> {
    env: &'a mut Env,
    options: &'a CalcOptions,
    budget: &'a Budget,
}

/// The values of several unknowns, in the units they are written in.
type Point = Vec<f64>;

impl Solver<'_> {
    fn run(&mut self, want: &str, several: &mut Option<CalcWarning>) -> Result<bool, CalcError> {
        let mut left = self.connected(want)?;
        if left.is_empty() {
            return Ok(false);
        }
        // Equations with one unknown, until none is left or the one wanted is found.
        let mut failed: Option<CalcError> = None;
        while let Some(name) = left.iter().find(|l| l.unknowns.len() == 1).and_then(|l| l.unknowns.first().cloned()) {
            // All that name only it: with two solutions of one, another may say which.
            let (own, rest): (Vec<Left>, Vec<Left>) = left.into_iter().partition(|l| l.unknowns == [name.clone()]);
            left = rest;
            let equations: Vec<Equation> = own.into_iter().map(|l| l.equation).collect();
            match self.one(&equations, &name, several.is_none() && name == want) {
                Ok((value, warning)) => {
                    if warning.is_some() {
                        *several = warning;
                    }
                    self.env.solved.insert(name.clone(), value);
                    for l in &mut left {
                        l.unknowns.retain(|n| *n != name);
                    }
                }
                Err(e @ CalcError::TooMuchWork) => return Err(e),
                Err(e) if name == want => return Err(e),
                // Another way to the one wanted may be left.
                Err(e) => failed = Some(failed.unwrap_or(e)),
            }
            // Equations left without unknowns must hold.
            let (known, rest): (Vec<Left>, Vec<Left>) = left.into_iter().partition(|l| l.unknowns.is_empty());
            left = rest;
            for l in known {
                if !self.holds(&l.equation)? {
                    return Err(CalcError::Contradiction(want.to_string()));
                }
            }
            if self.env.solved.contains_key(want) {
                return Ok(true);
            }
        }
        // The rest together, without the unknowns that have too few equations.
        let too_few = |left: &[Left]| {
            let mut others: Vec<String> = Vec::new();
            for n in left.iter().filter(|l| l.unknowns.iter().any(|n| n == want)).flat_map(|l| &l.unknowns) {
                if n != want && !others.contains(n) {
                    others.push(n.clone());
                }
            }
            CalcError::NotDetermined { name: want.to_string(), others }
        };
        let fixed = determined(&left);
        if !fixed.iter().any(|n| n == want) {
            return Err(failed.unwrap_or_else(|| {
                // `qL` among the unknowns where `q` and `L` are defined: a product was meant.
                left.iter()
                    .flat_map(|l| &l.unknowns)
                    .find_map(|n| product_of(n, &self.env.vars).map(|product| CalcError::UndefinedProduct { name: n.clone(), product }))
                    .unwrap_or_else(|| too_few(&left))
            }));
        }
        left.retain(|l| l.unknowns.iter().all(|n| fixed.contains(n)));
        let left = reachable(left, want);
        let mut unknowns: Vec<String> = Vec::new();
        for n in left.iter().flat_map(|l| &l.unknowns) {
            if !unknowns.contains(n) {
                unknowns.push(n.clone());
            }
        }
        let equations: Vec<Equation> = left.into_iter().map(|l| l.equation).collect();
        let (values, warning) = self.system(&equations, &unknowns, want)?;
        *several = warning.or(several.take());
        self.env.solved.extend(unknowns.into_iter().zip(values));
        Ok(true)
    }

    /// The equations above that share unknowns, directly or through others, with `want`.
    fn connected(&self, want: &str) -> Result<Vec<Left>, CalcError> {
        let all: Vec<Left> = self
            .env
            .equations
            .iter()
            .map(|e| Left { equation: e.clone(), unknowns: self.unknowns_of(e) })
            .filter(|l| !l.unknowns.is_empty())
            .collect();
        let found = reachable(all, want);
        let count = found.iter().flat_map(|l| &l.unknowns).collect::<std::collections::HashSet<_>>().len();
        if count > MAX_UNKNOWNS || found.len() > 2 * MAX_UNKNOWNS {
            return Err(CalcError::TooMuchWork);
        }
        Ok(found)
    }

    /// The variables an equation reads, itself or in the functions it calls, that have no value.
    fn unknowns_of(&self, e: &Equation) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        let mut look = e.names.clone();
        while let Some(n) = look.pop() {
            if seen.contains(&n) || seen.len() > 10 * MAX_UNKNOWNS {
                continue;
            }
            seen.push(n.clone());
            if let Some(f) = self.env.funcs.get(&n) {
                let mut inner = Vec::new();
                names(&f.body, &mut inner, true, 0);
                look.extend(inner.into_iter().filter(|m| !f.params.contains(m)));
                continue;
            }
            let known = self.env.vars.contains_key(&n)
                || self.env.solved.contains_key(&n)
                || matches!(n.as_str(), "π" | "e" | "rad")
                || FUNCTIONS.iter().any(|f| f.0 == canonical(&n));
            if !known {
                out.push(n);
            }
        }
        // In the order they are written.
        out.sort_by_key(|n| e.names.iter().position(|m| m == n).unwrap_or(usize::MAX));
        out
    }

    fn eval(&self, toks: &[Tok]) -> Result<Value, CalcError> {
        Parser::new(toks, self.env, &[], self.options, self.budget, 0).whole()
    }

    /// The left side less the right, and what to measure it against. A side that is just `0` is
    /// zero of the other side's unit (`Va − Vb ⩵ 0`).
    fn residual(&self, e: &Equation) -> Result<(f64, f64), CalcError> {
        let zero = |t: &[Tok]| matches!(t, [Tok::Num(n)] if *n == 0.0);
        self.budget.largest.set(0.0);
        if zero(&e.right) {
            let l = self.eval(&e.left)?.relative().number;
            return Ok((l, self.budget.largest.get().max(l.abs())));
        }
        if zero(&e.left) {
            let r = self.eval(&e.right)?.relative().number;
            return Ok((-r, self.budget.largest.get().max(r.abs())));
        }
        let (l, r) = (self.eval(&e.left)?, self.eval(&e.right)?);
        let d = add('-', &l, &r, self.budget)?;
        Ok((d.number, l.number.abs().max(r.number.abs())))
    }

    fn holds(&self, e: &Equation) -> Result<bool, CalcError> {
        self.residual(e).map(|(d, size)| d.abs() <= EQUAL * size)
    }

    /// What each unknown is measured in, from what the equations add and compare.
    fn units(&mut self, equations: &[Equation], unknowns: &[String]) -> Result<Vec<Unit>, CalcError> {
        // The unknowns' units as a power of a unit not known yet: 1, or 6 where a root needs a
        // unit it can be taken of (`√x`).
        'power: for power in [1i8, 6] {
            let of = |k: usize| u16::try_from(k).map(Unit::unknown).unwrap_or_default();
            let mut units: Vec<Unit> = Vec::new();
            for k in 0..unknowns.len() {
                units.push(of(k).pow(f64::from(power)).map_err(super::unit_error)?);
            }
            for e in equations {
                // Values to calculate with: any at which the equation has a value will do.
                let mut tries = [1.0, 0.7, 0.31, 2.3, -1.0].into_iter();
                let mut at = tries.next();
                // Each relation found settles one unit, so this ends.
                while let Some(t) = at {
                    for (k, n) in unknowns.iter().enumerate() {
                        let unit = units.get(k).cloned().unwrap_or_default();
                        self.env.solved.insert(n.clone(), value_at(&unit, t + 0.01 * k as f64));
                    }
                    let r = self.residual(e);
                    self.forget(unknowns);
                    match r {
                        Ok(_) => break,
                        Err(CalcError::UnitRelation(relation)) => {
                            if !settle(&mut units, &relation) {
                                continue 'power;
                            }
                        }
                        Err(CalcError::UnitPower) if power == 1 => continue 'power,
                        Err(CalcError::DivisionByZero | CalcError::NotANumber) => at = tries.next(),
                        Err(other) => return Err(other),
                    }
                }
            }
            // A unit nothing says anything about is none.
            return Ok(units.into_iter().map(|u| if u.has_unknown() { Unit::default() } else { u.simplest() }).collect());
        }
        Err(CalcError::UnitPower)
    }

    fn forget(&mut self, unknowns: &[String]) {
        for n in unknowns {
            self.env.solved.remove(n);
        }
    }

    /// The equations' residuals with the unknowns at `at`; `None` where one has no value.
    fn residuals(&mut self, equations: &[Equation], unknowns: &[String], units: &[Unit], at: &[f64]) -> Result<Option<Vec<f64>>, CalcError> {
        for ((n, unit), x) in unknowns.iter().zip(units).zip(at) {
            self.env.solved.insert(n.clone(), value_at(unit, *x));
        }
        let mut out = Vec::with_capacity(equations.len());
        let mut r = Ok(());
        for e in equations {
            match self.residual(e) {
                Ok((d, _)) if d.is_finite() => out.push(d),
                Ok(_) => r = Err(CalcError::NotANumber),
                Err(e) => r = Err(e),
            }
            if r.is_err() {
                break;
            }
        }
        self.forget(unknowns);
        match r {
            Ok(()) => Ok(Some(out)),
            Err(CalcError::DivisionByZero | CalcError::NotANumber) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Whether the equations all hold with the unknowns at `at`.
    fn all_hold(&mut self, equations: &[Equation], unknowns: &[String], units: &[Unit], at: &[f64]) -> Result<bool, CalcError> {
        for ((n, unit), x) in unknowns.iter().zip(units).zip(at) {
            self.env.solved.insert(n.clone(), value_at(unit, *x));
        }
        let mut all = Ok(true);
        for e in equations {
            all = match self.holds(e) {
                Err(CalcError::DivisionByZero | CalcError::NotANumber) => Ok(false),
                other => other,
            };
            if !matches!(all, Ok(true)) {
                break;
            }
        }
        self.forget(unknowns);
        all
    }

    /// The value of the one unknown of `equations`, and a warning when others fit too.
    fn one(&mut self, equations: &[Equation], name: &str, warn: bool) -> Result<(Value, Option<CalcWarning>), CalcError> {
        let Some((first, others)) = equations.split_first() else { return Err(CalcError::NoSolution(name.to_string())) };
        let unknown = [name.to_string()];
        let units = self.units(equations, &unknown)?;
        let unit = units.first().cloned().unwrap_or_default();
        let mut roots = {
            let mut f = |t: f64| -> Result<Option<f64>, CalcError> {
                Ok(self.residuals(std::slice::from_ref(first), &unknown, &units, &[t])?.and_then(|r| r.first().copied()))
            };
            match line(&mut f)? {
                Line::Root(x) => vec![x],
                Line::Never => return Err(CalcError::NoSolution(name.to_string())),
                Line::Always => return self.anywhere(others, name, warn),
                Line::Curved => scan(&mut f)?,
            }
        };
        if roots.is_empty() {
            return Err(CalcError::NoSolution(name.to_string()));
        }
        let mut fit = Vec::new();
        for x in roots.drain(..) {
            if self.all_hold(others, &unknown, &units, &[x])? {
                fit.push(x);
            }
        }
        // The smallest positive one; without one, the closest to zero.
        fit.sort_by(|a, b| (*a <= 0.0).cmp(&(*b <= 0.0)).then(a.abs().total_cmp(&b.abs())));
        let Some((&x, rest)) = fit.split_first() else { return Err(CalcError::Contradiction(name.to_string())) };
        let value = value_at(&unit, x);
        let warning = (warn && !rest.is_empty()).then(|| self.several(name, &value, rest.iter().map(|t| value_at(&unit, *t))));
        Ok((value, warning))
    }

    /// The first of an unknown's equations holds for any value: the others decide.
    fn anywhere(&mut self, others: &[Equation], name: &str, warn: bool) -> Result<(Value, Option<CalcWarning>), CalcError> {
        if others.is_empty() {
            return Err(CalcError::NotDetermined { name: name.to_string(), others: Vec::new() });
        }
        self.one(others, name, warn)
    }

    fn several(&self, name: &str, used: &Value, others: impl Iterator<Item = Value>) -> CalcWarning {
        let text = |v: &Value| crate::math::to_linear(&format_result(v, None, self.options)).replace(super::UNIT_SPACE, " ");
        let used = text(used);
        let mut more: Vec<String> = Vec::new();
        for t in others.map(|v| text(&v)) {
            if t != used && !more.contains(&t) && more.len() < 3 {
                more.push(t);
            }
        }
        CalcWarning::Several { name: name.to_string(), used, others: more }
    }

    /// The values of `unknowns`, of which there are two or more and no more than `equations`.
    fn system(&mut self, equations: &[Equation], unknowns: &[String], want: &str) -> Result<(Vec<Value>, Option<CalcWarning>), CalcError> {
        let units = self.units(equations, unknowns)?;
        let n = unknowns.len();
        let w = unknowns.iter().position(|u| u == want).unwrap_or(0);
        // Where to start: near one, at other sizes and on both sides of zero, and never the same
        // for all, so equations alike don't stay alike.
        let starts: [fn(usize) -> f64; 8] = [
            |k| 1.0 + 0.1 * k as f64,
            |k| 10.0 + 1.3 * k as f64,
            |k| if k % 2 == 0 { 1.0 + 0.1 * k as f64 } else { -1.0 - 0.1 * k as f64 },
            |k| if k % 2 == 0 { -1.0 - 0.1 * k as f64 } else { 1.0 + 0.1 * k as f64 },
            |k| 0.1 + 0.03 * k as f64,
            |k| -2.0 - 0.3 * k as f64,
            |k| 100.0 + 17.0 * k as f64,
            |k| 1000.0 + 130.0 * k as f64,
        ];
        let mut found: Vec<Point> = Vec::new();
        let mut singular = None;
        for start in starts {
            let x: Point = (0..n).map(start).collect();
            let mut f = |x: &[f64]| self.residuals(equations, unknowns, &units, x);
            match newton(&mut f, x)? {
                Newton::Found { at, linear } => {
                    let same = |p: &Point| p.iter().zip(&at).all(|(a, b)| (a - b).abs() <= EQUAL * (a.abs().max(b.abs()).max(1e-3)));
                    if !found.iter().any(same) {
                        found.push(at);
                    }
                    if linear {
                        break;
                    }
                }
                Newton::Singular { consistent } => {
                    singular = Some(consistent);
                    break;
                }
                Newton::Lost => {}
            }
        }
        // All positive first, then the smallest.
        let size = |p: &Point| p.iter().map(|x| x.abs()).fold(0.0, f64::max);
        found.sort_by(|a, b| {
            let negative = |p: &Point| p.iter().any(|x| *x < 0.0);
            negative(a).cmp(&negative(b)).then(size(a).total_cmp(&size(b)))
        });
        let Some((first, rest)) = found.split_first() else {
            return Err(match singular {
                Some(true) => CalcError::NotDetermined { name: want.to_string(), others: Vec::new() },
                _ => CalcError::NoSolution(want.to_string()),
            });
        };
        let values: Vec<Value> = units.iter().zip(first).map(|(u, x)| value_at(u, *x)).collect();
        let unit = units.get(w).cloned().unwrap_or_default();
        let others: Vec<Value> = rest.iter().filter_map(|p| p.get(w)).map(|x| value_at(&unit, *x)).collect();
        let warning = values.get(w).map(|v| self.several(want, v, others.into_iter()));
        Ok((values, warning.filter(|w| matches!(w, CalcWarning::Several { others, .. } if !others.is_empty()))))
    }
}

/// `x` written in `unit`; in °C, a temperature.
fn value_at(unit: &Unit, x: f64) -> Value {
    let absolute = unit.temperature().is_some_and(|t| t.offset != 0.0);
    Value { number: 0.0, unit: unit.clone(), absolute }.with_shown(x)
}

/// Uses a relation between units (`relation` must be none) to write one unknown's unit by the
/// others. False when none can be, for a fractional power.
fn settle(units: &mut [Unit], relation: &Unit) -> bool {
    for (k, p) in relation.unknowns() {
        // `uᵖ · rest` is none: `u` is `rest` to the power −1/p.
        let rest = relation.without_unknown(Some(k));
        let replaced: Option<Vec<Unit>> = units
            .iter()
            .map(|u| match u.unknowns().find(|(j, _)| *j == k) {
                Some((_, q)) => {
                    let by = rest.pow(-f64::from(q) / f64::from(p)).ok()?;
                    u.without_unknown(Some(k)).times(&by, 1).ok()
                }
                None => Some(u.clone()),
            })
            .collect();
        if let Some(new) = replaced {
            units.clone_from_slice(&new);
            return true;
        }
    }
    false
}

/// The equations that share unknowns, directly or through others, with `want`.
fn reachable(mut left: Vec<Left>, want: &str) -> Vec<Left> {
    let mut near: std::collections::HashSet<String> = [want.to_string()].into();
    let mut out: Vec<(usize, Left)> = Vec::new();
    let mut order: Vec<usize> = (0..left.len()).collect();
    loop {
        let (mut keep, mut keep_order, mut any) = (Vec::new(), Vec::new(), false);
        for (l, i) in left.into_iter().zip(order) {
            if l.unknowns.iter().any(|n| near.contains(n)) {
                near.extend(l.unknowns.iter().cloned());
                out.push((i, l));
                any = true;
            } else {
                keep.push(l);
                keep_order.push(i);
            }
        }
        if !any {
            break;
        }
        (left, order) = (keep, keep_order);
    }
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, l)| l).collect()
}

/// The unknowns that have enough equations: each unknown is paired with an equation of its own;
/// one left without a pair, and those tied to it, have too few.
fn determined(left: &[Left]) -> Vec<String> {
    let mut unknowns: Vec<&String> = Vec::new();
    for n in left.iter().flat_map(|l| &l.unknowns) {
        if !unknowns.contains(&n) {
            unknowns.push(n);
        }
    }
    let index = |n: &String| unknowns.iter().position(|m| *m == n);
    let of: Vec<Vec<usize>> = left.iter().map(|l| l.unknowns.iter().filter_map(index).collect()).collect();
    let holding = |u: usize| of.iter().enumerate().filter(move |(_, us)| us.contains(&u)).map(|(e, _)| e);
    // `pair[e]`: the unknown equation `e` is paired with.
    let mut pair: Vec<Option<usize>> = vec![None; left.len()];
    let mut loose: Vec<usize> = Vec::new();
    for u in 0..unknowns.len() {
        // Equations reached from `u`, each with the unknown it was reached from.
        let mut from: Vec<Option<usize>> = vec![None; left.len()];
        let mut look = vec![u];
        let mut free = None;
        'search: while let Some(v) = look.pop() {
            for e in holding(v) {
                if from.get(e).is_some_and(Option::is_some) {
                    continue;
                }
                if let Some(f) = from.get_mut(e) {
                    *f = Some(v);
                }
                match pair.get(e).copied().flatten() {
                    Some(next) => look.push(next),
                    None => {
                        free = Some(e);
                        break 'search;
                    }
                }
            }
        }
        // Back along the way, each unknown takes the equation it reached; at most one step per
        // equation.
        let mut at = free;
        for _ in 0..=left.len() {
            let Some(e) = at else { break };
            let Some(v) = from.get(e).copied().flatten() else { break };
            at = pair.iter().position(|p| *p == Some(v));
            if let Some(p) = pair.get_mut(e) {
                *p = Some(v);
            }
            if let Some(old) = at
                && let Some(p) = pair.get_mut(old)
            {
                *p = None;
            }
        }
        if free.is_none() {
            loose.push(u);
        }
    }
    // Everything tied to an unknown without an equation of its own is loose too.
    let mut look = loose.clone();
    while let Some(u) = look.pop() {
        for next in holding(u).filter_map(|e| pair.get(e).copied().flatten()) {
            if !loose.contains(&next) {
                loose.push(next);
                look.push(next);
            }
        }
    }
    unknowns.iter().enumerate().filter(|(u, _)| !loose.contains(u)).map(|(_, n)| (*n).clone()).collect()
}

type Function<'a> = dyn FnMut(f64) -> Result<Option<f64>, CalcError> + 'a;

/// What an equation of one unknown is when it is a straight line.
enum Line {
    Root(f64),
    /// Level, and not at zero.
    Never,
    /// Zero everywhere.
    Always,
    /// Not a straight line.
    Curved,
}

fn line(f: &mut Function<'_>) -> Result<Line, CalcError> {
    let mut y = Vec::new();
    let at = [1.0, 2.0, 3.0, -7.3, 0.0, 1234.5];
    for t in at {
        let Some(v) = f(t)? else { return Ok(Line::Curved) };
        y.push(v);
    }
    let (Some(&y1), Some(&last)) = (y.first(), y.last()) else { return Ok(Line::Curved) };
    let size = y.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    if size == 0.0 {
        return Ok(Line::Always);
    }
    let slope = (last - y1) / 1233.5;
    if at.iter().zip(&y).any(|(t, v)| (v - y1 - slope * (t - 1.0)).abs() > 1e-9 * size) {
        return Ok(Line::Curved);
    }
    if slope.abs() * 1233.5 <= 1e-13 * size {
        return Ok(Line::Never);
    }
    let mut x = 1.0 - y1 / slope;
    // Again from there: what the first step rounded off. A curve that looked straight misses.
    for _ in 0..3 {
        let Some(v) = f(x)? else { return Ok(Line::Curved) };
        x -= v / slope;
    }
    let near = y1.abs().max((slope * x).abs()).max(slope.abs());
    match f(x)? {
        Some(v) if v.abs() <= 1e-9 * near => {}
        _ => return Ok(Line::Curved),
    }
    let exact = near * 1e-13;
    for t in [0.0, tidy(x)] {
        if f(t)?.is_some_and(|v| v.abs() <= exact) {
            return Ok(Line::Root(t));
        }
    }
    Ok(Line::Root(x))
}

/// `x` to 9 digits where the rest is only what the calculation rounded off (14,9999999999998 is
/// 15): `floor` of a solution, or a comparison with it, then gives what is expected.
fn tidy(x: f64) -> f64 {
    let r = digits(x, 9);
    if (r - x).abs() <= 1e-11 * x.abs() { r } else { x }
}

/// `x` rounded to `n` digits.
fn digits(x: f64, n: usize) -> f64 {
    format!("{:.*e}", n.saturating_sub(1), x).parse().unwrap_or(x)
}

/// The roots of a curve, by its sign at points on both sides of zero that lie closer together
/// near it, and by where it only touches zero.
fn scan(f: &mut Function<'_>) -> Result<Vec<f64>, CalcError> {
    let sizes = || (FROM * POINTS..=TO * POINTS).map(|k| 10f64.powf(f64::from(k) / f64::from(POINTS)));
    let mut points: Vec<f64> = sizes().rev().map(|x| -x).collect();
    points.push(0.0);
    points.extend(sizes());
    let mut at: Vec<(f64, Option<f64>)> = Vec::with_capacity(points.len());
    for t in points {
        at.push((t, f(t)?));
    }
    let mut roots: Vec<f64> = Vec::new();
    let mut found = |x: f64| {
        if !roots.iter().any(|r| (r - x).abs() <= 1e-7 * r.abs().max(x.abs())) {
            roots.push(x);
        }
    };
    for (i, w) in at.windows(2).enumerate() {
        let &[(a, Some(ya)), (b, Some(yb))] = w else { continue };
        let before = i.checked_sub(1).and_then(|k| at.get(k)).and_then(|p| p.1);
        // Zero at one point is a root; at points next to each other it is zero in between too,
        // or too small a number to tell.
        if yb == 0.0 && ya != 0.0 && at.get(i + 2).and_then(|p| p.1) != Some(0.0) {
            found(b);
        } else if ya != 0.0 && yb != 0.0 && (ya < 0.0) != (yb < 0.0) {
            if let Some(x) = bisect(f, (a, ya), (b, yb))? {
                found(x);
            }
        } else if let Some(y0) = before
            && ya != 0.0
            && (y0 < 0.0) == (ya < 0.0)
            && ya.abs() <= y0.abs()
            && ya.abs() <= yb.abs()
            && let Some(x) = touch(f, at.get(i.saturating_sub(1)).map_or(a, |p| p.0), b, y0.abs().max(yb.abs()))?
        {
            found(x);
        }
    }
    Ok(roots)
}

/// The root between `a` and `b`, where the sign changes; `None` where it changes by a jump (at
/// 1/x, or at a step).
fn bisect(f: &mut Function<'_>, (mut a, ya): (f64, f64), (mut b, yb): (f64, f64)) -> Result<Option<f64>, CalcError> {
    let below = ya < 0.0;
    let (mut la, mut lb) = (ya.abs(), yb.abs());
    for _ in 0..200 {
        let m = a + (b - a) / 2.0;
        if m <= a || m >= b {
            break;
        }
        let Some(y) = f(m)? else { return Ok(None) };
        if y == 0.0 {
            return Ok(Some(m));
        }
        if (y < 0.0) == below {
            (a, la) = (m, y.abs());
        } else {
            (b, lb) = (m, y.abs());
        }
    }
    let (x, left) = if la <= lb { (a, la) } else { (b, lb) };
    if left > EQUAL * ya.abs().max(yb.abs()) {
        return Ok(None);
    }
    let t = tidy(x);
    Ok(Some(if f(t)?.is_some_and(|v| v.abs() <= left.max(1e-13 * ya.abs().max(yb.abs()))) { t } else { x }))
}

/// Where the curve touches zero between `a` and `b` without crossing it (`(x − 2)² ⩵ 0`).
fn touch(f: &mut Function<'_>, mut a: f64, mut b: f64, size: f64) -> Result<Option<f64>, CalcError> {
    let g = (5f64.sqrt() - 1.0) / 2.0;
    let (mut c, mut d) = (b - g * (b - a), a + g * (b - a));
    let at = |f: &mut Function<'_>, t: f64| Ok::<f64, CalcError>(f(t)?.map_or(f64::INFINITY, f64::abs));
    let (mut yc, mut yd) = (at(f, c)?, at(f, d)?);
    for _ in 0..80 {
        if yc < yd {
            (b, d, yd) = (d, c, yc);
            c = b - g * (b - a);
            yc = at(f, c)?;
        } else {
            (a, c, yc) = (c, d, yd);
            d = a + g * (b - a);
            yd = at(f, d)?;
        }
    }
    let x = a + (b - a) / 2.0;
    let y = at(f, x)?;
    if y > 1e-12 * size {
        return Ok(None);
    }
    // Touching is found to about 8 digits only.
    let t = digits(x, 6);
    Ok(Some(if at(f, t)? <= y { t } else { x }))
}

/// Where Newton's method came to.
enum Newton {
    /// `linear`: straight, so there is no other solution.
    Found { at: Point, linear: bool },
    /// Straight, and without a single solution: `consistent` when there are many.
    Singular { consistent: bool },
    /// Nowhere, from this start.
    Lost,
}

type System<'a> = dyn FnMut(&[f64]) -> Result<Option<Vec<f64>>, CalcError> + 'a;

/// The derivative of each equation by each unknown at `x`, one row for each equation.
fn slopes(f: &mut System<'_>, x: &[f64], rows: usize) -> Result<Option<Vec<Vec<f64>>>, CalcError> {
    let mut j = vec![vec![0.0; x.len()]; rows];
    let mut p = x.to_vec();
    for (k, &at) in x.iter().enumerate() {
        let h = 1e-4 * at.abs().max(1e-3);
        let mut side = |t: f64| {
            if let Some(v) = p.get_mut(k) {
                *v = t;
            }
            f(&p)
        };
        let (Some(up), Some(down)) = (side(at + h)?, side(at - h)?) else { return Ok(None) };
        side(at).map(|_| ())?;
        for ((row, u), d) in j.iter_mut().zip(up).zip(down) {
            if let Some(cell) = row.get_mut(k) {
                *cell = (u - d) / (2.0 * h);
            }
        }
    }
    Ok(Some(j))
}

/// The size of each equation's terms at `x`: what its residual is measured against.
fn row_sizes(j: &[Vec<f64>], x: &[f64], y: &[f64]) -> Vec<f64> {
    j.iter().zip(y).map(|(row, y)| row.iter().zip(x).map(|(a, x)| (a * x).abs()).fold(y.abs(), f64::max)).collect()
}

fn newton(f: &mut System<'_>, mut x: Point) -> Result<Newton, CalcError> {
    let Some(mut y) = f(&x)? else { return Ok(Newton::Lost) };
    let rows = y.len();
    let Some(mut j) = slopes(f, &x, rows)? else { return Ok(Newton::Lost) };
    let first = j.clone();
    let mut sizes = row_sizes(&j, &x, &y);
    // Whether the slopes at another point are the same: straight equations.
    let alike = |a: &[Vec<f64>], b: &[Vec<f64>]| {
        a.iter().zip(b).all(|(p, q)| {
            let size = p.iter().chain(q).fold(0.0f64, |m, v| m.max(v.abs()));
            p.iter().zip(q).all(|(u, v)| (u - v).abs() <= 1e-6 * size)
        })
    };
    for _ in 0..60 {
        let step = match eliminate(&j, &y, x.len()) {
            Step::To(step) => step,
            Step::Singular { consistent } => {
                // Elsewhere the same: there is no other way to go.
                let far: Point = x.iter().enumerate().map(|(k, v)| 3.7 * v + 5.1 + k as f64).collect();
                let straight = slopes(f, &far, rows)?.is_some_and(|k| alike(&j, &k));
                return Ok(if straight { Newton::Singular { consistent } } else { Newton::Lost });
            }
        };
        // Shorter steps while the whole one makes it worse.
        let size = |y: &[f64], s: &[f64]| y.iter().zip(s).map(|(y, s)| if *s > 0.0 { (y / s).powi(2) } else { 0.0 }).sum::<f64>();
        let now = size(&y, &sizes);
        let mut part = 1.0;
        let next = loop {
            let p: Point = x.iter().zip(&step).map(|(x, d)| x + part * d).collect();
            if p.iter().all(|v| v.is_finite())
                && let Some(q) = f(&p)?
                && (size(&q, &sizes) < now || part < 1e-6 || now == 0.0)
            {
                break Some((p, q));
            }
            part /= 2.0;
            if part < 1e-7 {
                break None;
            }
        };
        let Some((p, q)) = next else {
            // No better point: this is it, or nothing is.
            break;
        };
        let moved = p.iter().zip(&x).any(|(p, x)| (p - x).abs() > 1e-13 * p.abs().max(x.abs()));
        (x, y) = (p, q);
        let Some(k) = slopes(f, &x, rows)? else { return Ok(Newton::Lost) };
        j = k;
        sizes = row_sizes(&j, &x, &y).into_iter().zip(sizes).map(|(now, before)| now.max(before * 1e-3)).collect();
        if !moved || y.iter().zip(&sizes).all(|(y, s)| y.abs() <= 1e-15 * s) {
            break;
        }
    }
    let within = |y: &[f64], by: f64| y.iter().zip(&sizes).all(|(y, s)| y.abs() <= by * s);
    let linear = alike(&first, &j);
    if !within(&y, 1e-9) {
        // Straight equations that leave something over have no solution at all.
        return Ok(if linear { Newton::Singular { consistent: false } } else { Newton::Lost });
    }
    // Zero, or fewer digits, where that fits as well.
    for k in 0..x.len() {
        let was = x.get(k).copied().unwrap_or(0.0);
        for t in [0.0, tidy(was)] {
            if let Some(v) = x.get_mut(k) {
                *v = t;
            }
            if f(&x)?.is_some_and(|y| within(&y, 1e-12)) {
                break;
            }
            if let Some(v) = x.get_mut(k) {
                *v = was;
            }
        }
    }
    Ok(Newton::Found { at: x, linear })
}

enum Step {
    To(Point),
    Singular { consistent: bool },
}

/// Solves `j · step = −y` by elimination, taking the largest number left each time. Of more
/// equations than unknowns, the ones left over are for the caller to check.
fn eliminate(j: &[Vec<f64>], y: &[f64], n: usize) -> Step {
    // Each column, then each row, at the size of one: units and sizes differ.
    let columns: Vec<f64> = (0..n)
        .map(|c| {
            let m = j.iter().zip(y).fold(0.0f64, |m, (row, _)| {
                let largest = row.iter().fold(0.0f64, |m, v| m.max(v.abs()));
                let cell = row.get(c).map_or(0.0, |v| v.abs());
                if largest > 0.0 { m.max(cell / largest) } else { m }
            });
            if m > 0.0 { m } else { 1.0 }
        })
        .collect();
    let mut a: Vec<Vec<f64>> = j
        .iter()
        .zip(y)
        .map(|(row, y)| {
            let mut r: Vec<f64> = row.iter().zip(&columns).map(|(v, c)| v / c).collect();
            let size = r.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            let size = if size > 0.0 { size } else { 1.0 };
            r.push(-y);
            r.iter_mut().for_each(|v| *v /= size);
            r
        })
        .collect();
    let before = a.iter().filter_map(|r| r.last()).fold(1.0f64, |m, v| m.max(v.abs()));
    let mut pivots: Vec<(Vec<f64>, usize)> = Vec::new();
    for _ in 0..n {
        let mut best = (0, 0, 0.0f64);
        for (r, row) in a.iter().enumerate() {
            for (c, v) in row.iter().take(n).enumerate() {
                if v.abs() > best.2 {
                    best = (r, c, v.abs());
                }
            }
        }
        if best.2 < 1e-9 {
            // Rows left that say `0 = something` can't be satisfied.
            let consistent = a.iter().filter_map(|r| r.last()).all(|v| v.abs() <= 1e-7 * before);
            return Step::Singular { consistent };
        }
        let mut pivot = a.swap_remove(best.0);
        let by = pivot.get(best.1).copied().unwrap_or(1.0);
        pivot.iter_mut().for_each(|v| *v /= by);
        for row in a.iter_mut().chain(pivots.iter_mut().map(|(r, _)| r)) {
            let times = row.get(best.1).copied().unwrap_or(0.0);
            if times != 0.0 {
                for (v, p) in row.iter_mut().zip(&pivot) {
                    *v -= times * p;
                }
                if let Some(v) = row.get_mut(best.1) {
                    *v = 0.0;
                }
            }
        }
        pivots.push((pivot, best.1));
    }
    let mut out = vec![0.0; n];
    for (row, c) in &pivots {
        if let (Some(o), Some(v), Some(size)) = (out.get_mut(*c), row.last(), columns.get(*c)) {
            *o = v / size;
        }
    }
    Step::To(out)
}

#[cfg(test)]
mod tests;
