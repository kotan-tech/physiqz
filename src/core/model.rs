//! The contract between the core and a branch of physics.

use super::error::{err, hint, Error, Result};
use super::problem::Name;
use super::units::{parse_quantity, parse_unit, Dim};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Range {
    Any,
    Positive,
    NonNegative,
    /// Closed interval in SI units.
    Between(f64, f64),
}

impl Range {
    pub fn contains(self, x: f64) -> bool {
        match self {
            Range::Any => true,
            Range::Positive => x > 0.0,
            Range::NonNegative => x >= 0.0,
            Range::Between(a, b) => (a..=b).contains(&x),
        }
    }

    pub fn describe(self) -> String {
        match self {
            Range::Any => "any value".into(),
            Range::Positive => "greater than 0".into(),
            Range::NonNegative => "0 or greater".into(),
            Range::Between(a, b) => format!("from {a} to {b} (SI)"),
        }
    }
}

pub struct Param {
    pub name: &'static str,
    /// Default as a quantity; it also fixes the dimension of the parameter.
    pub default: &'static str,
    pub range: Range,
    pub doc: &'static str,
}

impl Param {
    pub fn default_si(&self) -> f64 {
        parse_quantity(self.default).expect("a default is a valid quantity").value
    }
    /// SI unit for display: as written in the default where that is SI already.
    pub fn si_unit(&self) -> String {
        let unit = self.default.split_once(' ').map_or("", |(_, u)| u);
        match unit {
            "" => "1".into(),
            "deg" => "rad".into(),
            u if parse_unit(u).is_ok_and(|x| x.factor == 1.0) => u.into(),
            _ => self.dim().si(),
        }
    }
    pub fn dim(&self) -> Dim {
        parse_quantity(self.default).expect("a default is a valid quantity").dim
    }
}

/// An output column or an invariant: name, SI unit, meaning.
pub struct Field(pub &'static str, pub &'static str, pub &'static str);

/// A single number that characterises a run.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Scalar {
    pub name: Name,
    pub value: f64,
    pub unit: Name,
    pub description: Name,
}

pub fn scalar(name: &'static str, value: f64, unit: &'static str, description: &'static str) -> Scalar {
    Scalar { name: name.into(), value, unit: unit.into(), description: description.into() }
}

/// Everything the documentation, the CLI and a graphical front end show about a model.
pub struct Info {
    pub id: &'static str,
    pub title: &'static str,
    pub equations: &'static [&'static str],
    pub assumptions: &'static [&'static str],
    pub references: &'static [&'static str],
    pub params: &'static [Param],
    /// Integrated variables.
    pub states: &'static [Field],
    /// Further columns computed from the state.
    pub derived: &'static [Field],
    pub cases: &'static [Case],
    /// Former names of parameters, still read: (old, new).
    pub renamed: &'static [(&'static str, &'static str)],
}

/// A validation case: parameters that differ from the defaults, and the largest relative error
/// accepted against the exact solution and the conservation laws.
pub struct Case {
    pub name: &'static str,
    pub set: &'static [(&'static str, &'static str)],
    pub tolerance: f64,
}

pub enum Action {
    /// Record the event and carry on.
    Continue,
    /// Carry on from a new state and phase.
    Reset(Vec<f64>, u32),
    /// End the simulation.
    Stop,
}

#[derive(Debug, Clone)]
pub struct Event {
    pub index: usize,
    pub t: f64,
    pub y: Vec<f64>,
}

pub struct Trajectory {
    pub t: Vec<f64>,
    pub y: Vec<Vec<f64>>,
    pub events: Vec<Event>,
    pub stopped: bool,
}

impl Trajectory {
    pub fn event(&self, index: usize) -> Option<&Event> {
        self.events.iter().find(|e| e.index == index)
    }
    pub fn event_times(&self, index: usize) -> Vec<f64> {
        self.events.iter().filter(|e| e.index == index).map(|e| e.t).collect()
    }
    pub fn last(&self) -> &[f64] {
        self.y.last().expect("a trajectory has at least one point")
    }
}

/// `p` holds the parameters in SI units, in the order of `Info::params`.
///
/// `phase` numbers the regimes of a model whose equations change at an event (engine on or off,
/// sliding or at rest). The equations must be smooth within a phase.
pub trait Model: Sync {
    fn info(&self) -> &'static Info;
    /// Conditions that involve several parameters.
    fn check(&self, _p: &[f64]) -> Result<()> {
        Ok(())
    }
    fn initial(&self, p: &[f64]) -> (Vec<f64>, u32);
    fn rhs(&self, p: &[f64], phase: u32, t: f64, y: &[f64], dy: &mut [f64]);
    fn duration(&self, p: &[f64]) -> f64;
    fn derived(&self, _p: &[f64], _phase: u32, _t: f64, _y: &[f64]) -> Vec<f64> {
        Vec::new()
    }
    /// True if the state is [positions, velocities] and forces do not depend on velocity.
    fn separable(&self, _p: &[f64]) -> bool {
        false
    }
    fn events(&self) -> &'static [&'static str] {
        &[]
    }
    /// Event `i` happens when this function falls through zero.
    fn event(&self, _p: &[f64], _phase: u32, _i: usize, _t: f64, _y: &[f64]) -> f64 {
        1.0
    }
    fn on_event(&self, _p: &[f64], _phase: u32, _i: usize, _t: f64, _y: &[f64]) -> Action {
        Action::Continue
    }
    /// Quantities conserved for these parameters, as (value, natural scale).
    fn invariants(&self, _p: &[f64], _t: f64, _y: &[f64]) -> Vec<(&'static str, f64, f64)> {
        Vec::new()
    }
    /// Closed-form state at time t where one exists; NaN for components without one.
    fn exact(&self, _p: &[f64], _t: f64) -> Option<Vec<f64>> {
        None
    }
    /// Must not depend on how densely the trajectory was sampled.
    fn summary(&self, _p: &[f64], _tr: &Trajectory) -> Vec<Scalar> {
        Vec::new()
    }
    /// Reasons to distrust this particular run.
    fn warnings(&self, _p: &[f64], _tr: &Trajectory) -> Vec<String> {
        Vec::new()
    }
}

pub fn find(models: &[&'static dyn Model], id: &str) -> Result<&'static dyn Model> {
    let exact = models.iter().find(|m| m.info().id == id);
    // "kepler" is enough as long as only one branch has a model of that name.
    let mut short = models.iter().filter(|m| m.info().id.rsplit('.').next() == Some(id));
    match (exact, short.next(), short.next()) {
        (Some(m), _, _) | (None, Some(m), None) => Ok(*m),
        (None, Some(_), Some(_)) => err(format!("'{id}' exists in several branches; use the full name")),
        _ => {
            let names = models.iter().flat_map(|m| {
                let id = m.info().id;
                [id, id.rsplit('.').next().unwrap_or(id)]
            });
            err(format!("unknown model '{id}'{}", hint(id, names)))
        }
    }
}

/// Validated SI parameters, and their standard uncertainties, from user text.
pub fn resolve<'a>(
    info: &Info,
    given: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Result<(Vec<f64>, Vec<f64>)> {
    let mut values: Vec<f64> = info.params.iter().map(Param::default_si).collect();
    let mut sigmas = vec![0.0; values.len()];
    for (name, text) in given {
        let i = param_index(info, name)?;
        let q = parse_quantity(text).map_err(|e| Error(format!("parameter '{name}': {e}")))?;
        let spec = &info.params[i];
        if q.dim != spec.dim() {
            return err(format!(
                "parameter '{name}': '{text}' has the dimension {}, expected {} (for example '{}')",
                q.dim.si(),
                spec.dim().si(),
                spec.default
            ));
        }
        // Hertz counts whole cycles, the parameter radians.
        let turn = if spec.si_unit() == "rad/s" && text.trim_end().ends_with("Hz") { std::f64::consts::TAU } else { 1.0 };
        values[i] = q.value * turn;
        sigmas[i] = q.sigma * turn;
    }
    for (spec, v) in info.params.iter().zip(&values) {
        if !spec.range.contains(*v) {
            return err(format!("parameter '{}' must be {}", spec.name, spec.range.describe()));
        }
    }
    Ok((values, sigmas))
}

pub fn param_index(info: &Info, name: &str) -> Result<usize> {
    let name = info.renamed.iter().find(|r| r.0 == name).map_or(name, |r| r.1);
    info.params.iter().position(|p| p.name == name).ok_or_else(|| {
        let names = info.params.iter().map(|p| p.name);
        Error(format!("{} has no parameter '{name}'{}", info.id, hint(name, names)))
    })
}
