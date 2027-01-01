//! Reading problems that are put together from parts: values with units, the parameters they may
//! refer to as `"$name"`, and ids. Every core that assembles something reads them in this way.

use super::error::{err, hint, Error, Result};
use super::model::Range;
use super::problem::Parameter;
use super::scenario::{Scenario, Value};
use super::units::{parse_quantity, parse_unit, Dim, Quantity};
use std::f64::consts::TAU;

type Pair = [Value; 2];

/// Values of the named parameters while a world is built.
pub struct Values<'a> {
    pub parameters: &'a [Parameter],
    pub p: &'a [f64],
}

impl Values<'_> {
    pub fn get(&self, value: &Value, unit: &str, what: &str) -> Result<f64> {
        let want = parse_unit(unit).expect("a unit of the engine").dim;
        let (x, dim) = match value {
            Value::Text(s) if s.contains('$') => {
                let s = s.trim();
                let (sign, name) = s.strip_prefix("-$").map_or((1.0, s.trim_start_matches('$')), |n| (-1.0, n));
                let names = || self.parameters.iter().map(|p| p.name.as_ref());
                match self.parameters.iter().position(|p| p.name == name) {
                    Some(i) => (sign * self.p[i], self.parameters[i].dim),
                    None => return err(format!("{what}: '{s}' is not a parameter{}", hint(name, names()))),
                }
            }
            _ => {
                let q = parse_quantity(&value.text()).map_err(|e| Error(format!("{what}: {e}")))?;
                if q.sigma > 0.0 {
                    return err(format!("{what}: give uncertain values a name in [parameters]"));
                }
                (q.value, q.dim)
            }
        };
        // A bare 0 is the same in every unit.
        if dim != want && !(x == 0.0 && dim == Dim::NONE) {
            return err(format!("{what}: '{}' has the dimension {}, expected {}", value.text(), dim.si(), want.si()));
        }
        Ok(x)
    }

    pub fn or(&self, value: &Option<Value>, unit: &str, default: f64, what: &str) -> Result<f64> {
        value.as_ref().map_or(Ok(default), |x| self.get(x, unit, what))
    }

    /// A value that must be greater than 0 (`strict`) or at least 0.
    pub fn positive(&self, value: &Value, unit: &str, strict: bool, what: &str) -> Result<f64> {
        let x = self.get(value, unit, what)?;
        if x < 0.0 || (strict && x == 0.0) {
            return err(format!("{what} must be {}", if strict { "greater than 0" } else { "0 or greater" }));
        }
        Ok(x)
    }

    pub fn not_negative(&self, value: &Option<Value>, unit: &str, default: f64, what: &str) -> Result<f64> {
        value.as_ref().map_or(Ok(default), |x| self.positive(x, unit, false, what))
    }

    pub fn vector(&self, p: &Pair, unit: &str, what: &str) -> Result<[f64; 2]> {
        Ok([self.get(&p[0], unit, what)?, self.get(&p[1], unit, what)?])
    }

    /// An angular frequency. What is written in hertz counts whole cycles.
    pub fn frequency(&self, value: &Value, what: &str) -> Result<f64> {
        let x = self.get(value, "rad/s", what)?;
        let text = value.text();
        let unit = match text.split_once('$') {
            Some((_, name)) => self.parameters.iter().find(|p| p.name == name.trim()).map_or("", |p| p.unit.as_str()),
            None => &text,
        };
        Ok(if unit.ends_with("Hz") { x * TAU } else { x })
    }
}

/// The [parameters] of a scenario, whose names the user chose.
pub fn parameters(scenario: &Scenario) -> Result<Vec<Parameter>> {
    let mut parameters = Vec::new();
    for (name, value) in &scenario.parameters {
        if !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return err(format!("parameter '{name}': use letters, digits and _ only"));
        }
        let q: Quantity =
            parse_quantity(&value.text()).map_err(|e| Error(format!("parameter '{name}': {e}")))?;
        parameters.push(Parameter {
            name: name.clone().into(),
            unit: unit_of(&value.text(), q.dim),
            dim: q.dim,
            value: q.value,
            sigma: q.sigma,
            range: Range::Any,
            doc: "".into(),
        });
    }
    Ok(parameters)
}

/// Ids are used in the names of results.
pub fn check_id(id: &str) -> Result<()> {
    if id.is_empty() || id.chars().any(|c| c.is_whitespace() || c.is_control() || ".@|<>=$'\"{}[],;#".contains(c)) {
        return err(format!("'{id}' is no valid id: no spaces and none of . @ | < > = $ ' \" {{ }} [ ] , ; #"));
    }
    Ok(())
}

/// SI unit for display: as written where that is SI already.
fn unit_of(text: &str, dim: Dim) -> String {
    let unit = text.trim_start_matches(|c: char| !c.is_alphabetic() && c != '%');
    match parse_unit(unit) {
        Ok(u) if !unit.is_empty() && u.factor == 1.0 && u.dim == dim => unit.into(),
        Ok(_) if unit == "deg" => "rad".into(),
        _ => dim.si(),
    }
}
