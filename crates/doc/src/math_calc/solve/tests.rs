use super::super::{CalcError, CalcWarning, Outcome, UNIT_SPACE, calculate, unit_run};
use super::*;
use crate::math::{Arg, MNode, MRun, ScriptKind, to_linear};

/// Formulas as text; `[kN]` is a unit, `x^{2}` a power.
fn formula(s: &str) -> Arg {
    let mut out = Arg::new();
    let mut rest = s;
    let run = |t: &str| MNode::Run(MRun::new(t));
    while let Some(i) = rest.find(['[', '{']) {
        let (before, at) = rest.split_at(i);
        let end = at.find([']', '}']).unwrap();
        let inside = &at[1..end];
        if at.starts_with('[') {
            out.push(run(before));
            out.push(unit_run(inside, false));
        } else {
            // The base is the one letter before `^{`.
            let base = before.trim_end_matches('^');
            let cut = base.char_indices().last().unwrap().0;
            out.push(run(&base[..cut]));
            out.push(MNode::Script { kind: ScriptKind::Sup, base: vec![run(&base[cut..])], sub: vec![], sup: vec![run(inside)] });
        }
        rest = &at[end + 1..];
    }
    out.push(run(rest));
    out.retain(|n| !matches!(n, MNode::Run(r) if r.text.is_empty()));
    out
}

fn all(lines: &[&str]) -> Vec<Outcome> {
    calculate(&lines.iter().map(|l| formula(l)).collect::<Vec<_>>(), &CalcOptions::default())
}

/// The last line's value in its unit, as it is written, or its error.
fn last(lines: &[&str]) -> Result<String, CalcError> {
    let o = all(lines).pop().unwrap();
    o.value.map(|v| to_linear(&format_result(&v, None, &CalcOptions::default())).replace(UNIT_SPACE, " "))
}

fn ok(s: &str) -> Result<String, CalcError> {
    Ok(s.to_string())
}

#[test]
fn an_equation_gives_the_variable_nothing_defines() {
    // The value it needs can come after the equation, or before it.
    let out = all(&["Va - Vb ⩵ 0", "Va := 15", "Vb ="]);
    assert!(out[0].equation && out[0].value.is_ok() && out[0].warning.is_none());
    assert_eq!(out[0].uses, ["Va", "Vb"]);
    assert_eq!(out[2].value.as_ref().map(|v| v.number), Ok(15.0));
    assert_eq!(out[2].solved.iter().map(|(n, v)| (n.as_str(), v.number)).collect::<Vec<_>>(), [("Vb", 15.0)]);
    assert_eq!(last(&["Va := 15", "Va - Vb == 0", "Vb ="]), ok("15"));
    assert_eq!(last(&["Va := 15", "0 ⩵ Va - Vb", "Vb ="]), ok("15"));
    // In the middle of a calculation, and in a definition.
    assert_eq!(last(&["Va := 15", "Va - Vb ⩵ 0", "2Vb + 1 ="]), ok("31"));
    assert_eq!(last(&["Va := 15", "Va - Vb ⩵ 0", "M := Vb·3", "M ="]), ok("45"));
}

#[test]
fn an_equation_is_solved_with_the_values_at_the_formula() {
    let out = all(&["Va - Vb ⩵ 0", "Va := 15", "Vb =", "Va := 20", "Vb ="]);
    assert_eq!(out[2].value.as_ref().map(|v| v.number), Ok(15.0));
    assert_eq!(out[4].value.as_ref().map(|v| v.number), Ok(20.0));
    // An equation below is not seen, as a definition below isn't.
    assert_eq!(last(&["Va := 15", "Vb ="]), Err(CalcError::Undefined("Vb".into())));
    let out = all(&["Va := 15", "Vb =", "Va - Vb ⩵ 0"]);
    assert_eq!(out[1].value, Err(CalcError::Undefined("Vb".into())));
    // A definition goes before the equations.
    assert_eq!(last(&["Va := 15", "Va - Vb ⩵ 0", "Vb := 3", "Vb ="]), ok("3"));
}

#[test]
fn units_of_the_unknown_come_from_the_equation() {
    assert_eq!(last(&["Va := 15[kN]", "Va - Vb ⩵ 0", "Vb ="]), ok("15 kN"));
    assert_eq!(last(&["q := 4[kN/m]", "L := 6[m]", "R·L ⩵ q·L·L/2", "R ="]), ok("12 kN"));
    assert_eq!(last(&["σ := 200[N/mm²]", "P := 50[kN]", "σ·A ⩵ P", "A ="]), ok("250 mm²"));
    assert_eq!(last(&["x + 3 ⩵ 5", "x ="]), ok("2"));
    // A root needs a unit it can be taken of.
    assert_eq!(last(&["sqrt(x) ⩵ 3[m]", "x ="]), ok("9 m²"));
    assert_eq!(last(&["b := 4[m]", "b·h^{3}/12 ⩵ 72[m⁴]", "h ="]), ok("6 m"));
    assert_eq!(last(&["T ⩵ 20[°C] + 5[K]", "T ="]), ok("25 °C"));
    // The sides are of different kinds, whatever the unknown is: said at the equation.
    let out = all(&["3[m] + 2[kN] ⩵ x"]);
    assert_eq!(out[0].value, Err(CalcError::UnitMismatch("m".into(), "kN".into())));
    let out = all(&["Va := 15[kN]", "Va - Vb ⩵ 2[m]"]);
    assert!(matches!(out[1].value, Err(CalcError::UnitMismatch(..))), "{:?}", out[1].value);
}

#[test]
fn a_beams_reactions_come_from_its_equilibrium() {
    let beam = ["ΣV := 0", "q := 2.5[kN/m]", "L := 6[m]", "P := 9[kN]", "a := 2[m]"];
    let equations = ["Va + Vb - q·L - P ⩵ 0", "Va·L - q·L·L/2 - P·(L - a) ⩵ 0"];
    let with = |more: &[&str]| last(&[&beam[..], &equations[..], more].concat());
    assert_eq!(with(&["Va ="]), ok("13.5 kN"));
    assert_eq!(with(&["Vb ="]), ok("10.5 kN"));
    // A true system: neither equation has one unknown.
    let system = ["x + y ⩵ 10[kN]", "x - y ⩵ 4[kN]"];
    assert_eq!(last(&[&system[..], &["x ="]].concat()), ok("7 kN"));
    assert_eq!(last(&[&system[..], &["y ="]].concat()), ok("3 kN"));
    // Of unknowns of different kinds, very different in size.
    let mixed = ["E := 200[GPa]", "Fx := 3[kN]", "l := 2[m]", "A := 100[mm²]", "σ·A ⩵ Fx", "ε·E ⩵ σ", "d ⩵ ε·l"];
    assert_eq!(last(&[&mixed[..], &["d ="]].concat()), ok("0.3 mm"));
    assert_eq!(last(&["a + b + c ⩵ 6", "a - b ⩵ −1", "b·2 - c ⩵ 1", "c ="]), ok("3"));
    assert_eq!(last(&["1000000·a + b ⩵ 1000003", "a - 1000·b ⩵ −2999", "b ="]), ok("3"));
}

#[test]
fn curves_give_the_smallest_positive_root_and_say_there_are_others() {
    let out = all(&["x^{2} ⩵ 4", "x =", "x + 1 ="]);
    assert_eq!(out[1].value.as_ref().map(|v| v.number), Ok(2.0));
    assert_eq!(out[1].warning, Some(CalcWarning::Several { name: "x".into(), used: "2".into(), others: vec!["−2".into()] }));
    assert_eq!(out[2].warning, None, "said once");
    assert_eq!(last(&["x^{2} - 5x + 6 ⩵ 0", "x ="]), ok("2"));
    // Another equation says which.
    let out = all(&["x^{2} ⩵ 4", "x + 2 ⩵ 0", "x ="]);
    assert_eq!((out[2].value.as_ref().map(|v| v.number), out[2].warning.clone()), (Ok(-2.0), None));
    // Touching zero, a pole, an angle, a power, a logarithm.
    let out = all(&["(x - 2)·(x - 2) ⩵ 0", "x ="]);
    assert_eq!((out[1].value.as_ref().map(|v| v.number), out[1].warning.clone()), (Ok(2.0), None));
    assert_eq!(last(&["1/x ⩵ 4", "x ="]), ok("0.25"));
    assert_eq!(last(&["1/x ⩵ 0", "x ="]), Err(CalcError::NoSolution("x".into())));
    assert_eq!(last(&["sin(x) ⩵ 0.5", "x ="]), ok("30"));
    assert_eq!(last(&["exp(x) ⩵ 20", "x ="]), ok("2.996"));
    assert_eq!(last(&["ln(x) ⩵ 2", "x ="]), ok("7.389"));
    assert_eq!(last(&["abs(x) ⩵ 5", "x ="]), ok("5"));
    assert_eq!(last(&["I := 312500000[mm⁴]", "b := 300[mm]", "b·h^{3}/12 ⩵ I", "h ="]), ok("232.079 mm"));
    // Together: a circle and a line.
    let circle = ["x^{2} + y^{2} ⩵ 25", "y - x ⩵ 1"];
    let out = all(&[&circle[..], &["x =", "y ="]].concat());
    assert_eq!(out[2].value.as_ref().map(|v| (v.number * 1e6).round() / 1e6), Ok(3.0));
    assert!(matches!(&out[2].warning, Some(CalcWarning::Several { others, .. }) if others == &["−4"]), "{:?}", out[2].warning);
    assert_eq!(out[3].value.as_ref().map(|v| (v.number * 1e6).round() / 1e6), Ok(4.0));
}

#[test]
fn a_functions_unknown_is_found_too() {
    assert_eq!(last(&["f(t) := a·t + 1", "f(2) ⩵ 11", "a ="]), ok("5"));
    assert_eq!(last(&["f(t) := t·Vb", "Vb - 3 ⩵ 0", "f(2) ="]), ok("6"));
}

#[test]
fn a_solution_is_exact_where_it_can_be() {
    // 0.1 + 0.2 and the like leave a little over; `floor` must not see it.
    assert_eq!(last(&["3x ⩵ 0.3 + 0.6", "floor(10x) ="]), ok("3"));
    assert_eq!(last(&["0.1 + 0.2 - x ⩵ 0.3", "x ="]), ok("0"));
    // Small values are not taken for zero.
    assert_eq!(last(&["200000000000·e_s ⩵ 100", "e_s·1000000000 ="]), ok("0.5"));
    assert_eq!(last(&["x + y ⩵ 3", "x - y ⩵ 3", "y ="]), ok("0"));
}

#[test]
fn what_cant_be_solved_says_why() {
    let err = |lines: &[&str]| last(lines).unwrap_err();
    assert_eq!(err(&["Va - Vb ⩵ 0", "Vb ="]), CalcError::NotDetermined { name: "Vb".into(), others: vec!["Va".into()] });
    assert_eq!(err(&["x - x ⩵ 0", "x ="]), CalcError::NotDetermined { name: "x".into(), others: vec![] });
    assert_eq!(err(&["x - x ⩵ 1", "x ="]), CalcError::NoSolution("x".into()));
    assert_eq!(err(&["x^{2} ⩵ −4", "x ="]), CalcError::NoSolution("x".into()));
    assert_eq!(err(&["x ⩵ 1", "x ⩵ 2", "x ="]), CalcError::Contradiction("x".into()));
    // The third follows from the first two.
    assert_eq!(err(&["a + b + c ⩵ 6", "a - b ⩵ −1", "2b + c ⩵ 7", "c ="]), CalcError::NotDetermined { name: "c".into(), others: vec![] });
    // The same equation twice, and two that can't both hold.
    assert_eq!(err(&["x + y ⩵ 1", "2x + 2y ⩵ 2", "x ="]), CalcError::NotDetermined { name: "x".into(), others: vec![] });
    assert_eq!(err(&["x + y ⩵ 1", "x + y ⩵ 2", "x ="]), CalcError::NoSolution("x".into()));
    assert_eq!(err(&["x + y ⩵ 1", "x - y ⩵ 1", "x + 2y ⩵ 7", "x ="]), CalcError::NoSolution("x".into()));
    assert_eq!(err(&["q := 2", "L := 3", "R + qL + S ⩵ 0", "R ="]), CalcError::UndefinedProduct { name: "qL".into(), product: "q·L".into() });
    // Enough equations for some of the unknowns only.
    let part = ["x + y ⩵ 10", "x - y ⩵ 4", "x + z + w ⩵ 1"];
    assert_eq!(last(&[&part[..], &["x ="]].concat()), ok("7"));
    assert_eq!(err(&[&part[..], &["z ="]].concat()), CalcError::NotDetermined { name: "z".into(), others: vec!["x".into(), "w".into()] });
}

#[test]
fn equations_are_checked_where_they_stand() {
    let one = |l: &[&str]| all(l).pop().unwrap();
    assert_eq!(one(&["x := 2", "x + 1 ⩵ 3"]).warning, None);
    assert_eq!(one(&["x := 2", "x + 1 ⩵ 4"]).warning, Some(CalcWarning::Unequal));
    assert_eq!(one(&["Va := 0.3", "Vb := 0.1 + 0.2", "Va - Vb ⩵ 0"]).warning, None, "equal but for rounding");
    assert_eq!(one(&["q := 2", "L := 3", "R ⩵ qL"]).warning, Some(CalcWarning::Ambiguous { name: "qL".into(), product: "q·L".into() }));
    for bad in ["x ⩵ 2 ⩵ y", "x ⩵ 2 =", "x := y ⩵ 2", "x + ⩵ 2", "(x ⩵ 2"] {
        assert_eq!(one(&[bad]).value, Err(CalcError::Syntax), "{bad}");
    }
    assert_eq!(one(&["x ⩵"]).value, Err(CalcError::Empty));
    assert_eq!(one(&["g(x) ⩵ 2"]).value, Err(CalcError::NotAFunction("g".into())));
    // A wrong equation is not used.
    assert_eq!(last(&["x ⩵ 2 ⩵ 3", "x ="]), Err(CalcError::Undefined("x".into())));
}

#[test]
fn a_document_made_to_be_slow_stops() {
    let start = std::time::Instant::now();
    // Many formulas that each solve a heavy curve anew.
    let mut lines: Vec<String> = Vec::new();
    for i in 0..400 {
        lines.push(format!("sin(x·x)·exp(x/{}) + cos(3x) ⩵ {}", i + 2, i));
        lines.push("x =".into());
    }
    let out = all(&lines.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(out.len(), 800);
    // Too many equations and unknowns.
    let chain: Vec<String> = (0..1500).map(|i| format!("v{i} + v{} ⩵ {i}", i + 1)).chain(["v0 =".into()]).collect();
    let out = all(&chain.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(out[1200].value, Err(CalcError::TooManyEquations));
    assert_eq!(out[1500].value, Err(CalcError::TooMuchWork));
    let recursive = all(&["f(x) := f(x) + f(x)", "f(y) ⩵ 2", "y ="]);
    assert!(recursive[2].value.is_err());
    println!("{:?}", start.elapsed());
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
}

#[test]
fn random_equations_never_panic() {
    let parts = ["x", "y", "z", "2", "0", "0.5", "+", "-", "·", "/", "(", ")", "⩵", "=", "^", "sin(", "√", "|", ":=", "!", ";", "π", "a"];
    let mut seed = 7u64;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % n
    };
    for _ in 0..1500 {
        let mut lines: Vec<String> = Vec::new();
        for _ in 0..1 + next(4) {
            let side = |next: &mut dyn FnMut(usize) -> usize| (0..1 + next(5)).map(|_| parts[next(parts.len())]).collect::<String>();
            let l = side(&mut next);
            let r = side(&mut next);
            lines.push(format!("{l}⩵{r}"));
        }
        lines.push("x =".into());
        for o in all(&lines.iter().map(String::as_str).collect::<Vec<_>>()) {
            assert!(!matches!(o.value, Err(CalcError::UnitRelation(_))));
            assert!(o.value.is_err() || o.value.is_ok_and(|v| v.number.is_finite() && !v.unit.has_unknown()));
        }
    }
}
