//! The collection: quantities with names, units and signs, and topics with their equations.

use super::expr::{Dims, Expr, PURE};
use crate::core::error::{err, hint, Error, Result};
use crate::core::units::{parse_quantity, parse_unit, Quantity, Unit};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Any,
    Positive,
    NotNegative,
    /// Angle from 0 to 90 degrees.
    Quarter,
    /// Angle from 0 to 180 degrees.
    Half,
    /// Angle from -90 to 90 degrees.
    Lean,
    /// Any angle, given between -180 and 180 degrees.
    Turn,
}

#[derive(Debug, Clone)]
pub struct Var {
    pub key: String,
    /// LaTeX.
    pub symbol: String,
    pub unit: String,
    pub scale: Unit,
    pub en: String,
    pub tr: String,
    pub kind: Kind,
    pub whole: bool,
    /// An absolute temperature, which may be given in °C.
    pub absolute: bool,
    /// Value of a constant in SI units.
    pub usual: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct Equation {
    pub left: Expr,
    pub right: Expr,
    pub en: String,
    pub tr: String,
}

/// Givens, and what is asked with its answer.
pub type Example = (Vec<(String, String)>, (String, String));

#[derive(Debug, Clone)]
pub struct Topic {
    pub id: String,
    pub chapter: String,
    pub en: String,
    pub tr: String,
    pub equations: Vec<Equation>,
    /// Quantities that are sizes here and cannot be negative.
    pub sizes: Vec<String>,
    pub examples: Vec<Example>,
}

pub struct Collection {
    pub vars: HashMap<String, Var>,
    pub topics: Vec<Topic>,
}

/// Chapters, as they are usually ordered in a first course.
pub const CHAPTERS: [(&str, &str, &str); 7] = [
    ("1-14", "Mechanics", "Mekanik"),
    ("15-18", "Oscillations and waves", "Titreşim ve dalgalar"),
    ("19-22", "Heat", "Isı ve termodinamik"),
    ("23-34", "Electricity and magnetism", "Elektrik ve manyetizma"),
    ("35-38", "Light", "Işık ve optik"),
    ("39-46", "Modern physics", "Modern fizik"),
    ("F", "Further topics", "İleri konular"),
];

pub fn part(chapter: &str) -> usize {
    match chapter.parse::<u32>() {
        Ok(1..=14) => 0,
        Ok(15..=18) => 1,
        Ok(19..=22) => 2,
        Ok(23..=34) => 3,
        Ok(35..=38) => 4,
        Ok(_) => 5,
        Err(_) => 6,
    }
}

pub fn dims(u: &Unit) -> Dims {
    u.dim.0.map(f64::from)
}

fn quantity(line: &str) -> Result<Var> {
    let f: Vec<&str> = line.split(';').map(str::trim).collect();
    let [key, symbol, unit, en, tr, flags] = f[..] else { return err(format!("wrong number of fields: {line}")) };
    let scale = if unit == "1" { Unit { factor: 1.0, dim: crate::core::units::Dim::NONE } } else { parse_unit(unit)? };
    let (flags, usual) = match flags.split_once('=') {
        Some((f, v)) => (f, Some(v.trim().parse::<f64>().map_err(|_| Error(format!("not a number: {line}")))? * scale.factor)),
        None => (flags, None),
    };
    let has = |c: char| flags.contains(c);
    Ok(Var {
        key: key.into(),
        symbol: symbol.into(),
        unit: if unit == "1" { String::new() } else { unit.into() },
        kind: if has('q') {
            Kind::Quarter
        } else if has('l') {
            Kind::Lean
        } else if has('h') {
            Kind::Half
        } else if has('+') {
            Kind::Positive
        } else if has('0') {
            Kind::NotNegative
        } else if unit == "deg" || has('t') {
            Kind::Turn
        } else {
            Kind::Any
        },
        scale,
        en: en.into(),
        tr: tr.into(),
        whole: has('n'),
        absolute: has('K'),
        usual,
    })
}

pub fn equation(line: &str) -> Result<Equation> {
    let mut f = line.split('|').map(str::trim);
    let (left, right) = Expr::equation(f.next().unwrap_or_default())?;
    let en: String = f.next().unwrap_or_default().into();
    Ok(Equation { left, right, tr: f.next().map_or_else(|| en.clone(), Into::into), en })
}

fn example(line: &str) -> Result<Example> {
    let bad = || Error(format!("not an example: {line}"));
    let pair = |t: &str| t.split_once('=').map(|(a, b)| (a.trim().to_string(), b.trim().to_string())).ok_or_else(bad);
    let (givens, answer) = line.split_once("->").ok_or_else(bad)?;
    let givens = givens.trim();
    let givens = if givens.is_empty() { Vec::new() } else { givens.split(", ").map(pair).collect::<Result<_>>()? };
    Ok((givens, pair(answer)?))
}

fn read() -> Result<Collection> {
    let mut vars = HashMap::new();
    for line in include_str!("topics/quantities.txt").lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let v = quantity(line)?;
        if let Some(old) = vars.insert(v.key.clone(), v) {
            return err(format!("the quantity {} is listed twice", old.key));
        }
    }
    let mut topics: Vec<Topic> = Vec::new();
    let files = [
        include_str!("topics/mechanics.txt"),
        include_str!("topics/heat_waves.txt"),
        include_str!("topics/electricity.txt"),
        include_str!("topics/light_modern.txt"),
        include_str!("topics/more.txt"),
    ];
    for line in files.iter().flat_map(|f| f.lines()).filter(|l| !l.trim().is_empty()) {
        if let Some(head) = line.strip_prefix('@') {
            let f: Vec<&str> = head.split('|').map(str::trim).collect();
            let [id, chapter, en, tr] = f[..] else { return err(format!("wrong heading: {line}")) };
            topics.push(Topic {
                id: id.into(),
                chapter: chapter.into(),
                en: en.into(),
                tr: tr.into(),
                equations: Vec::new(),
                sizes: Vec::new(),
                examples: Vec::new(),
            });
            continue;
        }
        let topic = topics.last_mut().ok_or_else(|| Error("a line before the first heading".into()))?;
        match (line.strip_prefix('>'), line.strip_prefix('+')) {
            (Some(e), _) => topic.examples.push(example(e)?),
            (_, Some(names)) => topic.sizes.extend(names.split(',').map(|n| n.trim().to_string())),
            _ => topic.equations.push(equation(line)?),
        }
    }
    topics.sort_by_key(|t| t.chapter.parse::<u32>().unwrap_or(99));
    Ok(Collection { vars, topics })
}

/// The collection is part of the program; that it can be read is tested.
pub fn collection() -> &'static Collection {
    static ALL: OnceLock<Collection> = OnceLock::new();
    ALL.get_or_init(|| read().expect("the collection of topics is well formed"))
}

pub fn find(id: &str) -> Result<&'static Topic> {
    let all = &collection().topics;
    let wanted = id.trim().to_lowercase().replace([' ', '-'], "_");
    all.iter()
        .find(|t| t.id == wanted)
        .ok_or_else(|| Error(format!("unknown topic '{id}'{}", hint(&wanted, all.iter().map(|t| t.id.as_str())))))
}

impl Topic {
    /// Every variable of the equations, in the order they appear.
    pub fn variables(&self) -> Vec<String> {
        let mut names = Vec::new();
        for e in &self.equations {
            e.left.variables(&mut names);
            e.right.variables(&mut names);
        }
        names
    }
}

/// The symbol without LaTeX: `v_0` becomes `v0`, `\Delta V` becomes `DeltaV`.
pub fn plain(symbol: &str) -> String {
    symbol
        .replace("\\mathrm", "")
        .replace("\\mathcal", "")
        .replace("\\varepsilon", "epsilon")
        .replace("\\varphi", "phi")
        .chars()
        .filter(|c| !matches!(c, '\\' | '{' | '}' | '_' | ' '))
        .collect()
}

impl Var {
    /// A value with its unit; absolute temperatures may be in °C or °F.
    pub fn read(&self, text: &str) -> Result<f64> {
        let t = text.trim();
        for (ends, offset, factor) in [(&["°C", "degC"][..], 273.15, 1.0), (&["°F", "degF"][..], 459.67, 5.0 / 9.0)] {
            if let Some(n) = ends.iter().find_map(|e| t.strip_suffix(e)) {
                let n: f64 = n.trim().parse().map_err(|_| Error(format!("cannot read '{t}' as a temperature")))?;
                if self.absolute {
                    return Ok((n + offset) * factor);
                }
                if self.scale.dim == parse_unit("K")?.dim {
                    return Ok(n * factor);
                }
            }
        }
        let Quantity { value, dim, .. } = parse_quantity(t)?;
        // A bare number is in the usual unit.
        let bare = t.parse::<f64>().is_ok();
        if bare {
            return Ok(value * self.scale.factor);
        }
        if dim != self.scale.dim {
            let unit = if self.unit.is_empty() { "no unit".into() } else { format!("a unit like {}", self.unit) };
            return err(format!("{} ({}) needs {unit}, not '{t}'", self.key, self.en));
        }
        Ok(value)
    }

    pub fn allows(&self, x: f64) -> bool {
        use std::f64::consts::{FRAC_PI_2, PI};
        let near = 1e-9;
        x.is_finite()
            && match self.kind {
                Kind::Any => true,
                Kind::Turn => x > -PI - near && x <= PI + near,
                Kind::Positive => x > 0.0,
                Kind::NotNegative => x >= 0.0,
                Kind::Quarter => (-near..=FRAC_PI_2 + near).contains(&x),
                Kind::Lean => x.abs() <= FRAC_PI_2 + near,
                Kind::Half => (-near..=PI + near).contains(&x),
            }
    }
}

/// A quantity that is not in the collection: one of the user's own equations.
pub fn own(key: &str) -> Var {
    Var {
        key: key.into(),
        symbol: match key.find(|c: char| c == '_' || c.is_ascii_digit()).filter(|i| *i > 0) {
            Some(i) => format!("{}_{{{}}}", &key[..i], key[i..].trim_start_matches('_')),
            None => key.into(),
        },
        unit: String::new(),
        scale: Unit { factor: 1.0, dim: crate::core::units::Dim::NONE },
        en: key.into(),
        tr: key.into(),
        kind: Kind::Any,
        whole: false,
        absolute: false,
        usual: None,
    }
}

/// Check units of every equation; used by the tests and for the user's own equations.
pub fn check_units(e: &Equation, get: &dyn Fn(&str) -> Option<Dims>) -> Result<()> {
    let (l, r) = (e.left.dims(get)?, e.right.dims(get)?);
    let zero = |x: &Expr| *x == Expr::Num(0.0);
    match (l, r) {
        (Some(l), Some(r)) if !super::expr::same(&l, &r) && !zero(&e.left) && !zero(&e.right) => {
            err(format!("the two sides of {} = {} have different units", e.left.text(), e.right.text()))
        }
        _ => Ok(()),
    }
}

pub const NO_DIMS: Dims = PURE;
