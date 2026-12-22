//! Units for formulas ([`crate::math_calc`]): the units a formula knows, how they combine, and
//! how they are written.
//!
//! A unit is written in a formula as an upright, literal math run (`MRun` with `sty` plain and
//! `lit`), which the formula picker inserts; a letter typed in a formula stays a variable (`m` is
//! a variable, an upright `m` from the picker is the metre). The run holds a unit expression:
//! units joined by `·` and `/`, each with an optional power (`kN·m`, `kN/m²`, `kg/(m·s²)`).
//!
//! Every unit is a multiple of SI base units ([`Dim`]). A quantity keeps its value in SI and the
//! units it is written in ([`Unit`]): multiplying and dividing joins units and cancels units of
//! the same kind (`kN·m / mm` is `kN`), adding needs units of one kind and keeps the first term's.

/// Powers of the SI base units: length, mass, time, electric current, temperature, amount of
/// substance, luminous intensity.
pub type Dim = [i8; 7];

const L: usize = 0;
const M: usize = 1;
const T: usize = 2;
const K: usize = 4;

const fn dim(l: i8, m: i8, t: i8, k: i8) -> Dim {
    let mut d = [0; 7];
    d[L] = l;
    d[M] = m;
    d[T] = t;
    d[K] = k;
    d
}

/// A unit of its own: its symbol, its kind, and its size in SI (`kN` is 1000 N). `offset` is
/// added after scaling (°C is K + 273.15), for a temperature on its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Atom {
    pub symbol: &'static str,
    pub dim: Dim,
    pub factor: f64,
    pub offset: f64,
}

const fn atom(symbol: &'static str, dim: Dim, factor: f64) -> Atom {
    Atom { symbol, dim, factor, offset: 0.0 }
}

/// Standard gravity, for kilogram-force and tonne-force.
const G0: f64 = 9.806_65;

/// The units formulas know. SI with prefixes, and the technical units still in use (`kgf`, `tf`).
pub const ATOMS: &[Atom] = &[
    atom("mm", dim(1, 0, 0, 0), 1e-3),
    atom("cm", dim(1, 0, 0, 0), 1e-2),
    atom("m", dim(1, 0, 0, 0), 1.0),
    atom("km", dim(1, 0, 0, 0), 1e3),
    atom("g", dim(0, 1, 0, 0), 1e-3),
    atom("kg", dim(0, 1, 0, 0), 1.0),
    atom("t", dim(0, 1, 0, 0), 1e3),
    atom("s", dim(0, 0, 1, 0), 1.0),
    atom("min", dim(0, 0, 1, 0), 60.0),
    atom("h", dim(0, 0, 1, 0), 3600.0),
    atom("N", dim(1, 1, -2, 0), 1.0),
    atom("kN", dim(1, 1, -2, 0), 1e3),
    atom("MN", dim(1, 1, -2, 0), 1e6),
    atom("kgf", dim(1, 1, -2, 0), G0),
    atom("tf", dim(1, 1, -2, 0), G0 * 1e3),
    atom("Pa", dim(-1, 1, -2, 0), 1.0),
    atom("kPa", dim(-1, 1, -2, 0), 1e3),
    atom("MPa", dim(-1, 1, -2, 0), 1e6),
    atom("GPa", dim(-1, 1, -2, 0), 1e9),
    atom("J", dim(2, 1, -2, 0), 1.0),
    atom("kJ", dim(2, 1, -2, 0), 1e3),
    atom("W", dim(2, 1, -3, 0), 1.0),
    atom("kW", dim(2, 1, -3, 0), 1e3),
    atom("Hz", dim(0, 0, -1, 0), 1.0),
    atom("K", dim(0, 0, 0, 1), 1.0),
    Atom { symbol: "°C", dim: dim(0, 0, 0, 1), factor: 1.0, offset: 273.15 },
    atom("%", dim(0, 0, 0, 0), 0.01),
];

/// The temperature units, which [`Unit::temperature`] treats apart.
fn is_temperature(i: u16) -> bool {
    ATOMS.get(usize::from(i)).is_some_and(|a| a.dim[K] != 0)
}

/// Most units joined in one unit; longer is an error, not an allocation.
const MAX_ATOMS: usize = 16;

/// Units written together (`kN·m/m²`): each unit of [`ATOMS`] (by index) with its power, in the
/// order written. Empty: a plain number.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unit {
    pub atoms: Vec<(u16, i8)>,
}

/// Why units can't be combined or read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnitError {
    /// Text that isn't a unit expression of known units.
    Unknown(String),
    /// A power that leaves a unit with a fractional or too large power (`√m`, `m^0.5`).
    Power,
}

/// Atoms from this index on stand for the unit of an unknown being solved for
/// (`math_calc::solve`), not for one of [`ATOMS`]. They never leave the solver.
const UNKNOWN: u16 = 0x8000;

impl Unit {
    /// The unit, not known yet, of unknown `k`.
    pub(crate) fn unknown(k: u16) -> Unit {
        Unit { atoms: vec![(UNKNOWN | k, 1)] }
    }

    /// The unknowns whose units are in this unit, with their powers.
    pub(crate) fn unknowns(&self) -> impl Iterator<Item = (u16, i8)> + '_ {
        self.atoms.iter().filter(|(i, _)| *i >= UNKNOWN).map(|&(i, p)| (i & !UNKNOWN, p))
    }

    pub(crate) fn has_unknown(&self) -> bool {
        self.unknowns().next().is_some()
    }

    /// This unit without the unit of unknown `k` (every one's, for `None`).
    pub(crate) fn without_unknown(&self, k: Option<u16>) -> Unit {
        Unit { atoms: self.atoms.iter().copied().filter(|(i, _)| *i < UNKNOWN || k.is_some_and(|k| *i != UNKNOWN | k)).collect() }
    }

    /// This unit, or a power of one of its own units (else of the metre) when that is of the same
    /// kind: `kN/(GPa·mm)` is a length, `mm`; `kN/MPa` an area, `m²`; `kN·m` stays.
    pub(crate) fn simplest(&self) -> Unit {
        if self.atoms.len() < 2 {
            return self.clone();
        }
        let metre = ATOMS.iter().position(|a| a.symbol == "m").and_then(|i| u16::try_from(i).ok());
        let own = self.atoms.iter().map(|(i, _)| *i);
        for i in own.chain(metre) {
            for p in 1..=4 {
                let one = Unit { atoms: vec![(i, p)] };
                if one.dim() == self.dim() {
                    return one;
                }
            }
        }
        self.clone()
    }

    pub fn is_none(&self) -> bool {
        self.atoms.is_empty()
    }

    /// Without units that are only a scale (`%`): a percentage times anything else is a plain
    /// number (`50 % · 8` is 4).
    pub fn without_scales(&self) -> Unit {
        Unit { atoms: self.atoms.iter().copied().filter(|(i, _)| ATOMS.get(usize::from(*i)).is_none_or(|a| a.dim != [0; 7])).collect() }
    }

    /// Only scales (`%`), and at least one.
    pub fn is_scale(&self) -> bool {
        !self.atoms.is_empty() && self.without_scales().is_none()
    }

    /// The unit's kind: the powers of the SI base units.
    pub fn dim(&self) -> Dim {
        let mut d = [0i8; 7];
        for &(i, p) in &self.atoms {
            if let Some(a) = ATOMS.get(usize::from(i)) {
                for (x, y) in d.iter_mut().zip(a.dim) {
                    *x = x.saturating_add(y.saturating_mul(p));
                }
            }
        }
        d
    }

    /// How many SI units one of this unit is (`kN·m`: 1000).
    pub fn factor(&self) -> f64 {
        self.atoms.iter().filter_map(|&(i, p)| ATOMS.get(usize::from(i)).map(|a| a.factor.powi(i32::from(p)))).product()
    }

    /// A temperature on its own (°C or K, to the first power), whose offset applies.
    pub fn temperature(&self) -> Option<&'static Atom> {
        match self.atoms.as_slice() {
            [(i, 1)] if is_temperature(*i) => ATOMS.get(usize::from(*i)),
            _ => None,
        }
    }

    /// This unit times `other` (`other` to the power `sign`, 1 or −1): powers of a unit add up,
    /// and a unit of the same kind as one before it is written as that one (`kN·m / mm` is `kN`).
    pub fn times(&self, other: &Unit, sign: i8) -> Result<Unit, UnitError> {
        let mut atoms = self.atoms.clone();
        for &(i, p) in &other.atoms {
            let p = p.checked_mul(sign).ok_or(UnitError::Power)?;
            let kind = ATOMS.get(usize::from(i)).map(|a| a.dim);
            match atoms.iter_mut().find(|(j, _)| *j == i || (kind.is_some() && ATOMS.get(usize::from(*j)).map(|a| a.dim) == kind)) {
                Some((_, q)) => *q = q.checked_add(p).ok_or(UnitError::Power)?,
                None => atoms.push((i, p)),
            }
        }
        atoms.retain(|(_, p)| *p != 0);
        if atoms.len() > MAX_ATOMS {
            return Err(UnitError::Power);
        }
        Ok(Unit { atoms })
    }

    /// This unit to the power `n` (`m²` squared is `m⁴`, `√(m²)` is `m`). A power that isn't a
    /// whole number for every unit is an error.
    pub fn pow(&self, n: f64) -> Result<Unit, UnitError> {
        let mut atoms = Vec::with_capacity(self.atoms.len());
        for &(i, p) in &self.atoms {
            let q = f64::from(p) * n;
            if (q - q.round()).abs() > 1e-9 || q.abs() > 60.0 {
                return Err(UnitError::Power);
            }
            let q = q.round() as i8;
            if q != 0 {
                atoms.push((i, q));
            }
        }
        Ok(Unit { atoms })
    }

    /// How the unit is written: `kN·m`, `kN/m²`, `kg/(m·s²)`, `1/s`.
    pub fn text(&self) -> String {
        if self.atoms.is_empty() {
            return String::new();
        }
        let part = |positive: bool| {
            self.atoms
                .iter()
                .filter(|(_, p)| (*p > 0) == positive)
                .filter_map(|&(i, p)| ATOMS.get(usize::from(i)).map(|a| format!("{}{}", a.symbol, superscript(p.unsigned_abs()))))
                .collect::<Vec<_>>()
        };
        let (num, den) = (part(true), part(false));
        let top = if num.is_empty() { "1".to_string() } else { num.join("·") };
        match den.len() {
            0 => top,
            1 => format!("{top}/{}", den.join("")),
            _ => format!("{top}/({})", den.join("·")),
        }
    }

    /// `text` read as a unit expression: units of [`ATOMS`] joined by `·` (or `*`) and `/`,
    /// each with an optional power (superscript digits, or `^` and digits), a denominator in
    /// parentheses (`kg/(m·s²)`). Spaces are ignored.
    pub fn parse(text: &str) -> Result<Unit, UnitError> {
        let unknown = || UnitError::Unknown(text.trim().to_string());
        let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace() && !matches!(c, '\u{2060}' | '\u{200B}')).collect();
        if chars.is_empty() || chars.len() > 64 {
            return Err(unknown());
        }
        let mut unit = Unit::default();
        let mut k = 0;
        let mut sign = 1i8;
        let mut group = false;
        while k < chars.len() {
            match chars.get(k) {
                Some('/') if !group => {
                    sign = -1;
                    k += 1;
                    if chars.get(k) == Some(&'(') {
                        group = true;
                        k += 1;
                    }
                    continue;
                }
                Some('·' | '*' | '⋅' | '×') => {
                    k += 1;
                    if !group {
                        sign = 1;
                    }
                    continue;
                }
                // `1/s`: nothing above the line.
                Some('1') if k == 0 && chars.get(1) == Some(&'/') => {
                    k += 1;
                    continue;
                }
                Some(')') if group => {
                    group = false;
                    k += 1;
                    continue;
                }
                _ => {}
            }
            // The longest known symbol here (`kgf` before `kg`, `min` before `m`).
            let rest: String = chars.get(k..).unwrap_or(&[]).iter().collect();
            let (i, a) = ATOMS
                .iter()
                .enumerate()
                .filter(|(_, a)| rest.starts_with(a.symbol))
                .max_by_key(|(_, a)| a.symbol.chars().count())
                .ok_or_else(unknown)?;
            k += a.symbol.chars().count();
            let (p, used) = power(chars.get(k..).unwrap_or(&[]));
            k += used;
            let p = p.checked_mul(sign).ok_or(UnitError::Power)?;
            let i = u16::try_from(i).map_err(|_| unknown())?;
            unit.atoms.push((i, p));
            if !group && sign < 0 {
                sign = 1;
            }
            if unit.atoms.len() > MAX_ATOMS {
                return Err(unknown());
            }
        }
        if group {
            return Err(unknown());
        }
        // The same unit twice adds its powers (`m·m` is `m²`); units are kept as written.
        let mut merged: Vec<(u16, i8)> = Vec::new();
        for (i, p) in unit.atoms {
            match merged.iter_mut().find(|(j, _)| *j == i) {
                Some((_, q)) => *q = q.checked_add(p).ok_or(UnitError::Power)?,
                None => merged.push((i, p)),
            }
        }
        merged.retain(|(_, p)| *p != 0);
        Ok(Unit { atoms: merged })
    }
}

/// A power after a unit: superscript digits (with `⁻`) or `^` and digits (with `-`). Returns the
/// power (1 when none) and how many chars it took.
fn power(chars: &[char]) -> (i8, usize) {
    const SUP: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    let mut k = 0;
    let mut neg = false;
    let caret = chars.first() == Some(&'^');
    if caret {
        k += 1;
        if matches!(chars.get(k), Some('-' | '−')) {
            neg = true;
            k += 1;
        }
    } else if chars.first() == Some(&'⁻') {
        neg = true;
        k += 1;
    }
    let mut n: i32 = 0;
    let start = k;
    while let Some(c) = chars.get(k) {
        let d = if caret { c.to_digit(10) } else { SUP.iter().position(|s| s == c).and_then(|d| u32::try_from(d).ok()) };
        let Some(d) = d else { break };
        n = (n * 10 + i32::try_from(d).unwrap_or(0)).min(60);
        k += 1;
    }
    if k == start {
        return (1, 0);
    }
    let n = i8::try_from(n).unwrap_or(60);
    (if neg { -n } else { n }, k)
}

/// `n` as superscript digits; nothing for 1.
fn superscript(n: u8) -> String {
    const SUP: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    if n == 1 {
        return String::new();
    }
    n.to_string().chars().filter_map(|c| c.to_digit(10).and_then(|d| SUP.get(d as usize)).copied()).collect()
}

/// The units the formula picker offers, by category, as they are inserted.
pub const PICKER_UNITS: &[(&str, &[&str])] = &[
    ("Length", &["mm", "cm", "m", "km"]),
    ("Area & Volume", &["mm²", "cm²", "m²", "mm³", "cm³", "m³"]),
    ("Section Properties", &["mm³", "cm³", "m³", "mm⁴", "cm⁴", "m⁴"]),
    ("Mass", &["g", "kg", "t"]),
    ("Force", &["N", "kN", "MN", "kgf", "tf"]),
    ("Moment", &["N·mm", "N·m", "kN·m", "kgf·cm", "kgf·m", "tf·m"]),
    ("Distributed Load", &["N/m", "kN/m", "kN/m²", "kgf/m", "kgf/m²", "tf/m"]),
    ("Stress & Pressure", &["Pa", "kPa", "MPa", "GPa", "N/mm²", "kN/m²", "kgf/cm²"]),
    ("Density & Unit Weight", &["kg/m³", "t/m³", "kN/m³", "kgf/m³"]),
    ("Time", &["s", "min", "h"]),
    ("Velocity & Acceleration", &["m/s", "km/h", "m/s²"]),
    ("Angle", &["°", "rad"]),
    ("Temperature", &["°C", "K"]),
    ("Others", &["%", "Hz", "J", "kJ", "W", "kW"]),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Unit {
        Unit::parse(s).unwrap()
    }

    #[test]
    fn units_are_read_and_written_back() {
        for s in ["kN·m", "kN/m²", "kg/(m·s²)", "mm⁴", "kgf/cm²", "m/s²", "°C", "%", "N·mm", "1/s"] {
            assert_eq!(u(s).text(), s);
        }
        assert_eq!(u("kN*m^2").text(), "kN·m²");
        assert_eq!(u("m·m").text(), "m²");
        assert_eq!(u("min").text(), "min");
        assert_eq!(u("kgf").text(), "kgf");
        assert!(Unit::parse("parsec").is_err());
        assert!(Unit::parse("").is_err());
        assert!(Unit::parse("kg/(m").is_err());
    }

    #[test]
    fn every_picker_unit_is_known() {
        for (_, units) in PICKER_UNITS {
            for s in *units {
                if matches!(*s, "°" | "rad") {
                    continue;
                }
                assert!(Unit::parse(s).is_ok(), "{s}");
            }
        }
    }

    #[test]
    fn units_of_one_kind_cancel_and_kinds_are_kept() {
        let km = u("kN·m");
        assert_eq!(km.times(&u("mm"), -1).unwrap().text(), "kN");
        assert_eq!(km.times(&u("m³"), -1).unwrap().text(), "kN/m²");
        assert_eq!(u("kN/m").times(&u("m²"), 1).unwrap().text(), "kN·m");
        assert_eq!(u("m").times(&u("m"), -1).unwrap(), Unit::default());
        assert_eq!(u("kN·m").dim(), u("J").dim());
        assert!((u("kN·m").factor() - 1000.0).abs() < 1e-9);
        assert!((u("kgf/cm²").factor() - 98_066.5).abs() < 1e-6);
        assert_eq!(u("m²").pow(0.5).unwrap().text(), "m");
        assert_eq!(u("m").pow(0.5), Err(UnitError::Power));
        assert_eq!(u("kN/(GPa·mm)").simplest().text(), "mm");
        assert_eq!(u("kN/MPa").simplest().text(), "m²");
        assert_eq!(u("kN·m").simplest().text(), "kN·m");
    }
}
