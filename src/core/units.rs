//! Quantities with units. Values are held in SI; dimensions are checked on input.

use super::error::{err, Error, Result};

/// Exponents of m, kg, s, A, K, mol, cd.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Dim(pub [i8; 7]);

impl Dim {
    pub const NONE: Dim = Dim([0; 7]);

    fn combine(self, other: Dim, sign: i32) -> Result<Dim> {
        let mut out = [0i8; 7];
        for (o, (a, b)) in out.iter_mut().zip(self.0.iter().zip(other.0)) {
            *o = i8::try_from(i32::from(*a) + sign * i32::from(b))
                .map_err(|_| Error("unit exponent is out of range".into()))?;
        }
        Ok(Dim(out))
    }

    pub fn si(self) -> String {
        let names = ["m", "kg", "s", "A", "K", "mol", "cd"];
        let text: Vec<String> = names
            .iter()
            .zip(self.0)
            .filter(|(_, e)| *e != 0)
            .map(|(n, e)| if e == 1 { n.to_string() } else { format!("{n}^{e}") })
            .collect();
        if text.is_empty() { "1".into() } else { text.join(" ") }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Unit {
    pub factor: f64,
    pub dim: Dim,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quantity {
    /// Value in SI units.
    pub value: f64,
    /// Standard uncertainty in SI units.
    pub sigma: f64,
    pub dim: Dim,
}

const PI: f64 = std::f64::consts::PI;
const AU: f64 = 149_597_870_700.0;
const EV: f64 = 1.602_176_634e-19;

/// name, factor to SI, dimension, accepts SI prefixes
#[rustfmt::skip]
const UNITS: &[(&str, f64, [i8; 7], bool)] = &[
    ("m", 1.0, [1,0,0,0,0,0,0], true),
    ("g", 1e-3, [0,1,0,0,0,0,0], true),
    ("s", 1.0, [0,0,1,0,0,0,0], true),
    ("A", 1.0, [0,0,0,1,0,0,0], true),
    ("K", 1.0, [0,0,0,0,1,0,0], true),
    ("mol", 1.0, [0,0,0,0,0,1,0], true),
    ("cd", 1.0, [0,0,0,0,0,0,1], true),
    ("rad", 1.0, [0; 7], true),
    ("deg", PI / 180.0, [0; 7], false),
    ("°", PI / 180.0, [0; 7], false),
    ("arcmin", PI / 10_800.0, [0; 7], false),
    ("arcsec", PI / 648_000.0, [0; 7], false),
    ("rev", 2.0 * PI, [0; 7], false),
    ("sr", 1.0, [0; 7], false),
    ("%", 0.01, [0; 7], false),
    ("N", 1.0, [1,1,-2,0,0,0,0], true),
    ("J", 1.0, [2,1,-2,0,0,0,0], true),
    ("W", 1.0, [2,1,-3,0,0,0,0], true),
    ("Pa", 1.0, [-1,1,-2,0,0,0,0], true),
    ("Hz", 1.0, [0,0,-1,0,0,0,0], true),
    ("C", 1.0, [0,0,1,1,0,0,0], true),
    ("V", 1.0, [2,1,-3,-1,0,0,0], true),
    ("ohm", 1.0, [2,1,-3,-2,0,0,0], true),
    ("Ω", 1.0, [2,1,-3,-2,0,0,0], true),
    ("S", 1.0, [-2,-1,3,2,0,0,0], true),
    ("F", 1.0, [-2,-1,4,2,0,0,0], true),
    ("H", 1.0, [2,1,-2,-2,0,0,0], true),
    ("T", 1.0, [0,1,-2,-1,0,0,0], true),
    ("Wb", 1.0, [2,1,-2,-1,0,0,0], true),
    ("Bq", 1.0, [0,0,-1,0,0,0,0], true),
    ("Gy", 1.0, [2,0,-2,0,0,0,0], true),
    ("Sv", 1.0, [2,0,-2,0,0,0,0], true),
    ("min", 60.0, [0,0,1,0,0,0,0], false),
    ("h", 3600.0, [0,0,1,0,0,0,0], false),
    ("d", 86_400.0, [0,0,1,0,0,0,0], false),
    ("yr", 31_557_600.0, [0,0,1,0,0,0,0], true),
    ("rpm", 2.0 * PI / 60.0, [0,0,-1,0,0,0,0], false),
    ("L", 1e-3, [3,0,0,0,0,0,0], true),
    ("t", 1000.0, [0,1,0,0,0,0,0], false),
    ("bar", 1e5, [-1,1,-2,0,0,0,0], true),
    ("atm", 101_325.0, [-1,1,-2,0,0,0,0], false),
    ("mmHg", 133.322_387_415, [-1,1,-2,0,0,0,0], false),
    ("Wh", 3600.0, [2,1,-2,0,0,0,0], true),
    ("cal", 4.184, [2,1,-2,0,0,0,0], true),
    ("eV", EV, [2,1,-2,0,0,0,0], true),
    ("u", 1.660_539_068_92e-27, [0,1,0,0,0,0,0], false),
    ("angstrom", 1e-10, [1,0,0,0,0,0,0], false),
    ("in", 0.0254, [1,0,0,0,0,0,0], false),
    ("ft", 0.3048, [1,0,0,0,0,0,0], false),
    ("mi", 1609.344, [1,0,0,0,0,0,0], false),
    ("lb", 0.453_592_37, [0,1,0,0,0,0,0], false),
    ("AU", AU, [1,0,0,0,0,0,0], false),
    ("au", AU, [1,0,0,0,0,0,0], false),
    ("ly", 299_792_458.0 * 31_557_600.0, [1,0,0,0,0,0,0], true),
    ("pc", AU * 648_000.0 / PI, [1,0,0,0,0,0,0], true),
];

#[rustfmt::skip]
const PREFIXES: &[(&str, f64)] = &[
    ("da", 1e1), ("Q", 1e30), ("R", 1e27), ("Y", 1e24), ("Z", 1e21), ("E", 1e18), ("P", 1e15),
    ("T", 1e12), ("G", 1e9), ("M", 1e6), ("k", 1e3), ("h", 1e2), ("d", 1e-1), ("c", 1e-2),
    ("m", 1e-3), ("µ", 1e-6), ("μ", 1e-6), ("u", 1e-6), ("n", 1e-9), ("p", 1e-12), ("f", 1e-15),
    ("a", 1e-18), ("z", 1e-21), ("y", 1e-24), ("r", 1e-27), ("q", 1e-30),
];

fn lookup(name: &str) -> Result<Unit> {
    let find = |n: &str| UNITS.iter().find(|u| u.0 == n);
    if let Some(u) = find(name) {
        return Ok(Unit { factor: u.1, dim: Dim(u.2) });
    }
    for (prefix, scale) in PREFIXES {
        if let Some(u) = name.strip_prefix(prefix).and_then(find).filter(|u| u.3) {
            return Ok(Unit { factor: scale * u.1, dim: Dim(u.2) });
        }
    }
    if ["°C", "degC", "celsius", "°F", "degF"].contains(&name) {
        return err(format!("'{name}' has an offset zero; give the temperature in K"));
    }
    err(format!("unknown unit '{name}'"))
}

/// Parse a unit such as `m/s^2`, `kg m^2`, `J/(kg K)` or `km/h`.
/// `/` divides by the next factor only; use brackets for more than one.
pub fn parse_unit(text: &str) -> Result<Unit> {
    let chars: Vec<char> = text.trim().chars().collect();
    let mut pos = 0;
    let unit = product(&chars, &mut pos, 0)?;
    if pos != chars.len() {
        return err(format!("cannot read the unit '{text}'"));
    }
    if !(unit.factor.is_finite() && unit.factor > 0.0) {
        return err(format!("the unit '{text}' is out of range"));
    }
    Ok(unit)
}

fn product(c: &[char], pos: &mut usize, depth: usize) -> Result<Unit> {
    if depth > 16 {
        return err("too many brackets in the unit");
    }
    let mut total = Unit { factor: 1.0, dim: Dim::NONE };
    let mut sign = 1;
    let mut operator = false;
    loop {
        while *pos < c.len() && c[*pos].is_whitespace() {
            *pos += 1;
        }
        if *pos >= c.len() || c[*pos] == ')' {
            return if operator { err("a unit ends with an operator") } else { Ok(total) };
        }
        match c[*pos] {
            '*' | '·' | '/' if operator => return err("two operators in a row in the unit"),
            ch @ ('*' | '·' | '/') => {
                *pos += 1;
                operator = true;
                sign = if ch == '/' { -1 } else { 1 };
                continue;
            }
            _ => {}
        }
        let mut factor = if c[*pos] == '(' {
            *pos += 1;
            let inner = product(c, pos, depth + 1)?;
            if c.get(*pos) != Some(&')') {
                return err("a bracket in the unit is not closed");
            }
            *pos += 1;
            inner
        } else if c[*pos] == '1' {
            *pos += 1;
            Unit { factor: 1.0, dim: Dim::NONE }
        } else {
            let start = *pos;
            while *pos < c.len() && (c[*pos].is_alphabetic() || matches!(c[*pos], '°' | '%')) {
                *pos += 1;
            }
            if start == *pos {
                return err(format!("unexpected '{}' in the unit", c[*pos]));
            }
            lookup(&c[start..*pos].iter().collect::<String>())?
        };
        let power = exponent(c, pos)? * sign;
        let mut dim = Dim::NONE;
        for _ in 0..power.abs() {
            dim = dim.combine(factor.dim, power.signum())?;
        }
        factor.factor = factor.factor.powi(power);
        total.factor *= factor.factor;
        total.dim = total.dim.combine(dim, 1)?;
        sign = 1;
        operator = false;
    }
}

fn exponent(c: &[char], pos: &mut usize) -> Result<i32> {
    const SUPER: &str = "⁰¹²³⁴⁵⁶⁷⁸⁹";
    let superscript = |ch: char| {
        SUPER.chars().position(|s| s == ch).map(|d| char::from(b'0' + d as u8))
    };
    let mut digits = String::new();
    let caret = c.get(*pos) == Some(&'^');
    if caret {
        *pos += 1;
    }
    while let Some(&ch) = c.get(*pos) {
        if digits.is_empty() && (ch == '-' || ch == '⁻') {
            digits.push('-');
        } else if let Some(d) = superscript(ch).or(ch.is_ascii_digit().then_some(ch)) {
            digits.push(d);
        } else {
            break;
        }
        *pos += 1;
    }
    if digits.is_empty() && !caret {
        return Ok(1);
    }
    match digits.parse::<i32>() {
        Ok(n) if n.abs() <= 20 => Ok(n),
        _ => err("a unit exponent must be a whole number from -20 to 20"),
    }
}

/// Split the longest leading number off `text`.
fn number(text: &str) -> Option<(f64, &str)> {
    let end = text
        .char_indices()
        .find(|(_, ch)| !(ch.is_ascii_digit() || matches!(ch, '+' | '-' | '.' | 'e' | 'E')))
        .map_or(text.len(), |(i, _)| i);
    (1..=end).rev().find_map(|n| Some((text[..n].parse().ok()?, &text[n..])))
}

/// Parse `9.81 m/s^2`, `45 deg`, `0.5` or, with a standard uncertainty, `20 +/- 0.1 m/s`.
pub fn parse_quantity(text: &str) -> Result<Quantity> {
    let bad = || Error(format!("cannot read '{text}' as a quantity; write it like '9.81 m/s^2'"));
    let (value, rest) = number(text.trim()).ok_or_else(bad)?;
    let trimmed = rest.trim_start();
    let (sigma, unit) = match trimmed.strip_prefix("+/-").or_else(|| trimmed.strip_prefix('±')) {
        Some(tail) => number(tail.trim_start()).ok_or_else(bad)?,
        None => (0.0, rest),
    };
    if !value.is_finite() || !sigma.is_finite() || sigma < 0.0 {
        return Err(bad());
    }
    let unit = parse_unit(unit)?;
    let q = Quantity { value: value * unit.factor, sigma: sigma * unit.factor, dim: unit.dim };
    if q.value.is_finite() && q.sigma.is_finite() { Ok(q) } else { Err(bad()) }
}

pub fn convert(quantity: &str, to: &str) -> Result<f64> {
    let q = parse_quantity(quantity)?;
    let u = parse_unit(to)?;
    if q.dim != u.dim {
        return err(format!("cannot convert {} to {}", q.dim.si(), u.dim.si()));
    }
    Ok(q.value / u.factor)
}
