//! Questions asked of a problem: which values give a wanted result, which are best, what happens
//! where, which values fit measured data. Written once, against [`Problem`], for every core.

use super::analysis::{parallel, Series};
use super::error::{err, hint, Error, Result};
use super::problem::{Name, Problem};
use super::scenario::{Scenario, Value};
use super::sim::{Run, Settings};
use super::units::{parse_quantity, parse_unit};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A parameter that may take any value in a range.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unknown {
    pub parameter: String,
    pub from: Value,
    pub to: Value,
}

/// `quantity` names a value of the summary, or a column as `name@end`, `@start`, `@min`, `@max`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub quantity: String,
    pub equals: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Solve {
    pub unknowns: Vec<Unknown>,
    pub targets: Vec<Target>,
    /// Conditions such as `rope.tension@max < 20 N`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub require: Vec<String>,
    /// Places where the range is searched first; narrow solutions need more.
    #[serde(default = "points")]
    pub points: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Goal {
    Maximize,
    Minimize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Optimum {
    pub goal: Goal,
    pub quantity: String,
    pub unknowns: Vec<Unknown>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub require: Vec<String>,
    #[serde(default = "points")]
    pub points: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Map {
    pub x: Unknown,
    pub y: Unknown,
    #[serde(default = "steps")]
    pub steps: usize,
    /// Its value is given for every point, and its sign separates regions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantity: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fit {
    pub unknowns: Vec<Unknown>,
    /// Columns of measured values in SI units; `t` is the time.
    #[serde(with = "gaps")]
    pub data: BTreeMap<String, Vec<f64>>,
}

/// A missing value is null in JSON and NaN in here.
mod gaps {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;
    type Data = BTreeMap<String, Vec<f64>>;
    type Loose = BTreeMap<String, Vec<Option<f64>>>;

    pub fn serialize<S: Serializer>(d: &Data, s: S) -> Result<S::Ok, S::Error> {
        let loose: Loose =
            d.iter().map(|(k, v)| (k.clone(), v.iter().map(|x| x.is_finite().then_some(*x)).collect())).collect();
        loose.serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Data, D::Error> {
        let loose = Loose::deserialize(d)?;
        Ok(loose.into_iter().map(|(k, v)| (k, v.into_iter().map(|x| x.unwrap_or(f64::NAN)).collect())).collect())
    }
}

fn points() -> usize {
    48
}
fn steps() -> usize {
    41
}

/// A parameter with the value found for it.
#[derive(Debug, Clone, Serialize)]
pub struct Found {
    pub name: Name,
    pub unit: Name,
    pub description: Name,
    pub value: f64,
    /// Standard error, where data were fitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Solution {
    pub parameters: Vec<Found>,
    /// What the targets, or the quantity to be optimised, come to.
    pub reached: Vec<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SolveResult {
    pub model: &'static str,
    pub solutions: Vec<Solution>,
    /// Why there is no solution, or what to know about those found.
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MapResult {
    pub model: &'static str,
    pub x: Series,
    pub y: Series,
    /// What happens in each region.
    pub regions: Vec<Region>,
    /// Row by row from the lowest y: index into `regions`.
    pub cells: Vec<usize>,
    /// The quantity of the map for each cell, if one was asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantity: Option<Series>,
    /// Points on the lines between regions, located between the cells.
    pub borders: Vec<[f64; 2]>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Region {
    pub label: String,
    /// Kinds of the events, for front ends in another language.
    pub kinds: Vec<String>,
    pub share: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct FitResult {
    pub model: &'static str,
    pub parameters: Vec<Found>,
    /// Share of the variance explained.
    pub r_squared: f64,
    /// Root mean square difference of each column, in its unit.
    pub residuals: Vec<Series>,
    pub notes: Vec<String>,
}

/// A parameter index with its range in SI units.
#[derive(Clone, Copy)]
struct Axis {
    index: usize,
    from: f64,
    to: f64,
}

impl Axis {
    fn new(problem: &dyn Problem, u: &Unknown) -> Result<Axis> {
        let index = problem.index(&u.parameter)?;
        let spec = &problem.parameters()[index];
        let bound = |v: &Value| -> Result<f64> {
            let q = parse_quantity(&v.text())?;
            if q.dim != spec.dim {
                return err(format!("'{}' for '{}' has the dimension {}, expected {}", v.text(), spec.name, q.dim.si(), spec.dim.si()));
            }
            if !spec.range.contains(q.value) {
                return err(format!("'{}' must be {}", spec.name, spec.range.describe()));
            }
            Ok(q.value)
        };
        let (from, to) = (bound(&u.from)?, bound(&u.to)?);
        if from >= to {
            return err(format!("the range of '{}' must go from a smaller to a greater value", spec.name));
        }
        Ok(Axis { index, from, to })
    }

    fn at(&self, x: f64) -> f64 {
        if x <= 0.0 {
            self.from
        } else if x >= 1.0 {
            self.to
        } else {
            self.from + (self.to - self.from) * x
        }
    }

    fn found(&self, problem: &dyn Problem, x: f64) -> Found {
        let p = &problem.parameters()[self.index];
        Found { name: p.name.clone(), unit: p.unit.clone().into(), description: p.doc.clone(), value: self.at(x), error: None }
    }
}

fn axes(problem: &dyn Problem, unknowns: &[Unknown], most: usize) -> Result<Vec<Axis>> {
    if unknowns.is_empty() || unknowns.len() > most {
        return err(format!("give from 1 to {most} unknown parameters"));
    }
    let axes: Vec<Axis> = unknowns.iter().map(|u| Axis::new(problem, u)).collect::<Result<_>>()?;
    for (i, a) in axes.iter().enumerate() {
        if axes[..i].iter().any(|b| b.index == a.index) {
            return err(format!("'{}' is unknown twice", unknowns[i].parameter));
        }
    }
    Ok(axes)
}

/// Value and unit of a quantity of a run. NaN if this run does not produce it.
pub fn read(run: &Run, name: &str) -> Result<(f64, String)> {
    if let Some(s) = run.summary.iter().find(|s| s.name == name) {
        return Ok((s.value, s.unit.to_string()));
    }
    if let Some((column, at)) = name.rsplit_once('@') {
        let Some(c) = run.columns.iter().find(|c| c.name == column.trim()) else {
            let names = run.columns.iter().map(|c| c.name.as_ref());
            return err(format!("there is no column '{column}'{}", hint(column, names)));
        };
        let v = &c.values;
        let value = match at.trim() {
            "start" => v[0],
            "end" => v[v.len() - 1],
            "max" => peak(v, 1.0),
            "min" => -peak(v, -1.0),
            _ => return err(format!("'{at}' is not one of start, end, min, max")),
        };
        return Ok((value, c.unit.to_string()));
    }
    Ok((f64::NAN, String::new()))
}

/// Greatest value of sign * v, between the samples too.
fn peak(v: &[f64], sign: f64) -> f64 {
    let at = |i: usize| sign * v[i];
    let k = (0..v.len()).max_by(|a, b| at(*a).total_cmp(&at(*b))).unwrap_or(0);
    if k == 0 || k + 1 >= v.len() {
        return at(k);
    }
    let (a, b, c) = (at(k - 1), at(k), at(k + 1));
    let bend = a - 2.0 * b + c;
    if bend < 0.0 { b - (c - a).powi(2) / (8.0 * bend) } else { b }
}

/// Names a quantity must have been looked for among, if no run produced it.
fn unknown_quantity(problem: &dyn Problem, settings: &Settings, names: &[&str]) -> Error {
    match problem.run(&problem.values(), settings) {
        Ok(r) => {
            let missing = |n: &&&str| read(&r, n).map_or(true, |v| v.0.is_nan());
            let name = *names.iter().find(missing).unwrap_or(&names[0]);
            let names: Vec<&str> = r.summary.iter().map(|s| s.name.as_ref()).collect();
            Error(format!(
                "no run gives a quantity '{name}'{}; there are: {}. A column is read as name@end, @start, @min or @max",
                hint(name, names.iter().copied()),
                names.join(", ")
            ))
        }
        Err(e) => e,
    }
}

/// Kinds and texts of what happens in a run, and the value and unit of the quantity of the map.
type Seen = (Vec<(String, String)>, f64, String);

struct Condition {
    quantity: String,
    below: bool,
    level: f64,
}

impl Condition {
    fn parse(text: &str) -> Result<Condition> {
        let Some((i, c)) = text.char_indices().find(|(_, c)| matches!(c, '<' | '>')) else {
            return err(format!("'{text}' is not a condition; write it like 'rope.tension@max < 20 N'"));
        };
        let level = parse_quantity(text[i + 1..].trim_start_matches('='))?.value;
        Ok(Condition { quantity: text[..i].trim().into(), below: c == '<', level })
    }
    fn holds(&self, run: &Run) -> Result<bool> {
        let v = read(run, &self.quantity)?.0;
        Ok(if self.below { v <= self.level } else { v >= self.level })
    }
}

fn conditions(texts: &[String]) -> Result<Vec<Condition>> {
    texts.iter().map(|t| Condition::parse(t)).collect()
}

/// The problem seen as a function of its unknowns, each from 0 to 1.
struct View<'a> {
    problem: &'a dyn Problem,
    settings: Settings,
    base: Vec<f64>,
    axes: Vec<Axis>,
}

impl View<'_> {
    fn run(&self, x: &[f64]) -> Result<Run> {
        let mut p = self.base.clone();
        for (a, x) in self.axes.iter().zip(x) {
            p[a.index] = a.at(*x);
        }
        self.problem.check(&p)?;
        self.problem.run(&p, &self.settings)
    }
    fn found(&self, x: &[f64]) -> Vec<Found> {
        self.axes.iter().zip(x).map(|(a, x)| a.found(self.problem, *x)).collect()
    }
}

fn check_points(points: usize) -> Result<()> {
    if (4..=20_000).contains(&points) { Ok(()) } else { err("'points' must be from 4 to 20000") }
}

pub fn solve(problem: &dyn Problem, scenario: &Scenario) -> Result<SolveResult> {
    let Some(spec) = &scenario.solve else { return err("the scenario has no [solve] section") };
    check_points(spec.points)?;
    if spec.targets.is_empty() {
        return err("give at least one target, such as range = 30 m");
    }
    if spec.unknowns.len() > spec.targets.len() {
        return err("there are more unknowns than targets; infinitely many solutions would fit");
    }
    let view = View { problem, settings: scenario.settings()?, base: problem.values(), axes: axes(problem, &spec.unknowns, 6)? };
    let require = conditions(&spec.require)?;
    let wanted: Vec<_> = spec.targets.iter().map(|t| parse_quantity(&t.equals.text())).collect::<Result<_>>()?;
    let values = |run: &Run| -> Result<Vec<f64>> {
        let mut out = Vec::new();
        for (t, w) in spec.targets.iter().zip(&wanted) {
            let (v, unit) = read(run, &t.quantity)?;
            if v.is_finite() && parse_unit(&unit)?.dim != w.dim {
                return err(format!("'{}' is measured in {unit}, the target '{}' is not", t.quantity, t.equals.text()));
            }
            out.push(v);
        }
        Ok(out)
    };
    let quantities: Vec<&str> = spec.targets.iter().map(|t| t.quantity.as_str()).collect();
    let mut notes = Vec::new();
    let mut places: Vec<Vec<f64>> = Vec::new();
    if view.axes.len() == 1 && wanted.len() == 1 {
        let goal = wanted[0].value;
        let grid = |k: usize| k as f64 / (spec.points - 1) as f64;
        let all = parallel(spec.points, |k| Ok(view.run(&[grid(k)]).map(|r| values(&r))))?;
        let (mut f, mut failure, mut ran) = (Vec::new(), None, false);
        for a in all {
            f.push(match a {
                Ok(v) => {
                    ran = true;
                    v?[0] - goal
                }
                Err(e) => {
                    failure = Some(e);
                    f64::NAN
                }
            });
        }
        if f.iter().all(|v| v.is_nan()) {
            return Err(failure.filter(|_| !ran).unwrap_or_else(|| unknown_quantity(problem, &view.settings, &quantities)));
        }
        let (low, high) = f.iter().filter(|v| v.is_finite()).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        let close = 1e-7 * goal.abs().max(high - low);
        let g = |x: f64| view.run(&[x]).and_then(|r| values(&r)).map_or(f64::NAN, |v| v[0] - goal);
        for k in 0..f.len() {
            if f[k] == 0.0 {
                places.push(vec![grid(k)]);
            }
            if k + 1 < f.len() && f[k] * f[k + 1] < 0.0 {
                let (x, size) = cross(&g, (grid(k), f[k]), (grid(k + 1), f[k + 1]));
                if size <= close {
                    places.push(vec![x]);
                } else if size.is_finite() {
                    let jump = view.found(&[x]).remove(0);
                    notes.push(format!("'{}' jumps over the target at {} = {} {}", spec.targets[0].quantity, jump.name, short(jump.value), jump.unit));
                }
            }
            // A curve may touch the target without crossing it: a dip that is deep compared with
            // what is left. A level stretch is no dip.
            if k > 0 && k + 1 < f.len() && f[k - 1] * f[k] > 0.0 && f[k] * f[k + 1] > 0.0 {
                let (left, here, right) = (f[k - 1].abs(), f[k].abs(), f[k + 1].abs());
                if left < here || right < here || here > 2.0 * (left.max(right) - here) {
                    continue;
                }
                let (x, size) = lowest(&|x| g(x).abs(), grid(k - 1), grid(k + 1));
                if size <= close {
                    places.push(vec![x]);
                }
            }
        }
        if places.is_empty() {
            // The samples rarely hit the extremes themselves.
            let reach = |sign: f64, at: f64| {
                let k = (0..f.len()).filter(|k| f[*k].is_finite()).min_by(|a, b| (sign * f[*a]).total_cmp(&(sign * f[*b]))).unwrap_or(0);
                let v = lowest(&|x| sign * g(x), grid(k.saturating_sub(1)), grid((k + 1).min(f.len() - 1))).1;
                let v = goal + if v.is_finite() { sign * v.min(sign * at) } else { at };
                if v.abs() < 1e-9 * (high - low) { 0.0 } else { v }
            };
            let (low, high) = (reach(1.0, low), reach(-1.0, high));
            let unit = read(&view.run(&[0.5]).or_else(|_| view.run(&[0.0]))?, &spec.targets[0].quantity)?.1;
            notes.push(format!(
                "no value in this range gives '{}' = {}; it stays between {} and {} {unit}",
                spec.targets[0].quantity,
                spec.targets[0].equals.text(),
                short(low),
                short(high)
            ));
        }
    } else {
        let residual = |x: &[f64]| -> Option<Vec<f64>> {
            let v = view.run(x).and_then(|r| values(&r)).ok()?;
            let out: Vec<f64> = v.iter().zip(&wanted).map(|(v, w)| (v - w.value) / w.value.abs().max(1e-9)).collect();
            out.iter().all(|r| r.is_finite()).then_some(out)
        };
        // A misspelt quantity would look like a problem without solutions.
        values(&view.run(&vec![0.5; view.axes.len()])?)?;
        let starts = spec.points.max(24);
        let ends = parallel(starts, |k| Ok(least_squares(&residual, &halton(k, view.axes.len()), None)))?;
        let mut nearest = f64::MAX;
        for e in ends.into_iter().flatten() {
            nearest = nearest.min(e.cost.sqrt());
            let new = |p: &Vec<f64>| p.iter().zip(&e.x).any(|(a, b)| (a - b).abs() > 1e-5);
            if e.cost.sqrt() < 1e-6 && places.iter().all(new) {
                places.push(e.x);
            }
        }
        places.sort_by(|a, b| a[0].total_cmp(&b[0]));
        if places.is_empty() {
            notes.push(if nearest < f64::MAX {
                format!("no solution in these ranges; the closest miss is {:.2} %", 100.0 * nearest)
            } else {
                return Err(unknown_quantity(problem, &view.settings, &quantities));
            });
        } else if places.len() > 20 {
            places.truncate(20);
            notes.push("there are many solutions; 20 are shown".into());
        }
    }
    let mut solutions = Vec::new();
    for x in places {
        let run = view.run(&x)?;
        let mut kept = true;
        for (c, text) in require.iter().zip(&spec.require) {
            if !c.holds(&run)? {
                kept = false;
                let f = view.found(&x).remove(0);
                notes.push(format!("{} = {} {} also reaches the target but breaks the condition '{text}'", f.name, short(f.value), f.unit));
            }
        }
        if kept {
            solutions.push(Solution { parameters: view.found(&x), reached: values(&run)? });
        }
    }
    Ok(SolveResult { model: problem.id(), solutions, notes })
}

pub fn optimize(problem: &dyn Problem, scenario: &Scenario) -> Result<SolveResult> {
    let Some(spec) = &scenario.optimum else { return err("the scenario has no [optimum] section") };
    check_points(spec.points)?;
    let view = View { problem, settings: scenario.settings()?, base: problem.values(), axes: axes(problem, &spec.unknowns, 6)? };
    let require = conditions(&spec.require)?;
    let sign = if spec.goal == Goal::Maximize { -1.0 } else { 1.0 };
    let n = view.axes.len();
    // Smaller is better; what breaks a condition or cannot run is out of the question.
    let value = |x: &[f64]| -> Result<f64> {
        let Ok(run) = view.run(x) else { return Ok(f64::INFINITY) };
        for c in &require {
            if !c.holds(&run)? {
                return Ok(f64::INFINITY);
            }
        }
        let v = read(&run, &spec.quantity)?.0;
        Ok(if v.is_nan() { f64::INFINITY } else { sign * v })
    };
    let starts = if n == 1 { spec.points } else { spec.points * n };
    let place = |k: usize| if n == 1 { vec![k as f64 / (starts - 1) as f64] } else { halton(k, n) };
    let first = parallel(starts, |k| value(&place(k)))?;
    let mut order: Vec<usize> = (0..starts).filter(|k| first[*k].is_finite()).collect();
    order.sort_by(|a, b| first[*a].total_cmp(&first[*b]));
    if order.is_empty() {
        return Err(if require.is_empty() {
            unknown_quantity(problem, &view.settings, &[&spec.quantity])
        } else {
            Error("no value in these ranges meets the conditions".into())
        });
    }
    let f = |x: &[f64]| value(x).unwrap_or(f64::INFINITY);
    let (x, _) = if n == 1 {
        let step = 1.0 / (starts - 1) as f64;
        let c = place(order[0])[0];
        let (x, v) = lowest(&|x| f(&[x]), (c - step).max(0.0), (c + step).min(1.0));
        if v <= first[order[0]] { (vec![x], v) } else { (vec![c], first[order[0]]) }
    } else {
        let tries = order.len().min(8);
        let ends = parallel(tries, |k| Ok(simplex(&f, &place(order[k]), 0.5 / (starts as f64).powf(1.0 / n as f64))))?;
        ends.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).expect("at least one try")
    };
    let mut notes = Vec::new();
    for (a, x) in view.axes.iter().zip(&x) {
        if *x < 1e-6 || *x > 1.0 - 1e-6 {
            notes.push(format!("'{}' ends at the edge of its range; a wider range may be better still", problem.parameters()[a.index].name));
        }
    }
    let reached = read(&view.run(&x)?, &spec.quantity)?.0;
    Ok(SolveResult { model: problem.id(), solutions: vec![Solution { parameters: view.found(&x), reached: vec![reached] }], notes })
}

pub fn map(problem: &dyn Problem, scenario: &Scenario) -> Result<MapResult> {
    let Some(spec) = &scenario.map else { return err("the scenario has no [map] section") };
    if !(3..=400).contains(&spec.steps) {
        return err("map 'steps' must be from 3 to 400");
    }
    let n = spec.steps;
    let view = View {
        problem,
        settings: scenario.settings()?,
        base: problem.values(),
        axes: axes(problem, &[spec.x.clone(), spec.y.clone()], 2)?,
    };
    let look = |x: f64, y: f64| -> Result<Seen> {
        let run = match view.run(&[x, y]) {
            Ok(r) => r,
            Err(e) => return Ok((vec![("none".into(), format!("no result: {e}"))], f64::NAN, String::new())),
        };
        let mut what: Vec<(String, String)> = Vec::new();
        if at_rest(&run) {
            what.push(("rest".into(), "stays at rest".into()));
        }
        for e in &run.events {
            let item = (e.kind.map_or(e.name.to_string(), str::to_string), e.name.to_string());
            if e.kind != Some("stop") && !what.contains(&item) {
                what.push(item);
            }
        }
        what.sort();
        let (mut value, mut unit) = (f64::NAN, String::new());
        if let Some(q) = &spec.quantity {
            (value, unit) = read(&run, q)?;
            if value < 0.0 {
                what.push(("negative".into(), format!("{q} < 0")));
            } else if value > 0.0 {
                what.push(("positive".into(), format!("{q} > 0")));
            }
        }
        if what.is_empty() {
            what.push(("smooth".into(), "moves without events".into()));
        }
        Ok((what, value, unit))
    };
    let place = |k: usize| k as f64 / (n - 1) as f64;
    let all = parallel(n * n, |k| look(place(k % n), place(k / n)))?;
    if let (Some(q), true) = (&spec.quantity, all.iter().all(|a| a.1.is_nan())) {
        return Err(unknown_quantity(problem, &view.settings, &[q]));
    }
    let mut kinds: Vec<Vec<(String, String)>> = Vec::new();
    let mut cells = Vec::new();
    for (what, ..) in &all {
        let at = kinds.iter().position(|k| k == what).unwrap_or_else(|| {
            kinds.push(what.clone());
            kinds.len() - 1
        });
        cells.push(at);
    }
    // Bisect between neighbours that differ.
    let mut edges = Vec::new();
    for k in 0..n * n {
        if k % n + 1 < n && cells[k] != cells[k + 1] {
            edges.push((k, k + 1));
        }
        if k + n < n * n && cells[k] != cells[k + n] {
            edges.push((k, k + n));
        }
    }
    // A chaotic map has no lines worth locating.
    let borders = if edges.len() > 40 * n {
        vec![]
    } else {
        parallel(edges.len(), |i| {
            let (a, b) = edges[i];
            let (mut p, mut q) = ([place(a % n), place(a / n)], [place(b % n), place(b / n)]);
            for _ in 0..10 {
                let m = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
                if look(m[0], m[1])?.0 == all[a].0 { p = m } else { q = m }
            }
            Ok([view.axes[0].at((p[0] + q[0]) / 2.0), view.axes[1].at((p[1] + q[1]) / 2.0)])
        })?
    };
    let series = |a: &Axis| {
        let p = &problem.parameters()[a.index];
        Series { name: p.name.clone(), unit: p.unit.clone().into(), description: p.doc.clone(), values: (0..n).map(|k| a.at(place(k))).collect() }
    };
    let regions = kinds
        .iter()
        .enumerate()
        .map(|(i, k)| Region {
            label: k.iter().map(|x| x.1.as_str()).collect::<Vec<_>>().join(", "),
            kinds: k.iter().map(|x| x.0.clone()).collect(),
            share: cells.iter().filter(|c| **c == i).count() as f64 / cells.len() as f64,
        })
        .collect();
    Ok(MapResult {
        model: problem.id(),
        x: series(&view.axes[0]),
        y: series(&view.axes[1]),
        regions,
        cells,
        quantity: spec.quantity.as_ref().map(|q| Series {
            name: q.clone().into(),
            unit: all.iter().find(|a| !a.2.is_empty()).map_or(String::new(), |a| a.2.clone()).into(),
            description: q.clone().into(),
            values: all.iter().map(|a| a.1).collect(),
        }),
        borders,
    })
}

/// No position changes, or nothing at all where a run has no positions.
fn at_rest(run: &Run) -> bool {
    let place = |u: &str| u == "m" || u == "rad";
    let any = run.columns[1..].iter().any(|c| place(&c.unit));
    let size = |unit: &str| {
        let all = run.columns.iter().filter(|c| c.unit == unit).flat_map(|c| &c.values);
        all.fold(0.0f64, |m, x| m.max(x.abs()))
    };
    run.columns[1..].iter().filter(|c| !any || place(&c.unit)).all(|c| {
        let small = 1e-9 * size(&c.unit);
        c.values.iter().all(|x| (x - c.values[0]).abs() <= small)
    })
}

pub fn fit(problem: &dyn Problem, scenario: &Scenario) -> Result<FitResult> {
    let Some(spec) = &scenario.fit else { return err("the scenario has no [fit] section") };
    let Some(t) = spec.data.get("t") else { return err("the data need a column 't' with the time") };
    let names: Vec<&String> = spec.data.keys().filter(|k| *k != "t").collect();
    if names.is_empty() {
        return err("the data need at least one column besides 't'");
    }
    if spec.data.values().any(|c| c.len() != t.len()) {
        return err("the columns of the data differ in length");
    }
    if t.iter().any(|x| !x.is_finite() || *x < 0.0) {
        return err("the times must be numbers from 0 upwards");
    }
    let end = t.iter().fold(0.0f64, |m, x| m.max(*x));
    let settings = Settings { duration: Some(end), samples: 2001, ..scenario.settings()? };
    let view = View { problem, settings, base: problem.values(), axes: axes(problem, &spec.unknowns, 8)? };
    // Gaps in the data are allowed.
    let points: Vec<(usize, usize, f64)> = names
        .iter()
        .enumerate()
        .flat_map(|(c, n)| spec.data[*n].iter().enumerate().filter(|(_, v)| v.is_finite()).map(move |(i, v)| (c, i, *v)))
        .collect();
    let free = view.axes.len();
    if points.len() <= free {
        return err("there are not more data points than unknowns");
    }
    // Each column counts by its own spread, so that metres and seconds can be fitted together.
    let spread: Vec<f64> = (0..names.len())
        .map(|c| {
            let v: Vec<f64> = points.iter().filter(|p| p.0 == c).map(|p| p.2).collect();
            let mean = v.iter().sum::<f64>() / v.len().max(1) as f64;
            let s = (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / v.len().max(1) as f64).sqrt();
            if s > 0.0 { s } else { mean.abs().max(1e-300) }
        })
        .collect();
    let trial = view.run(&vec![0.5; free])?;
    for n in &names {
        if !trial.columns.iter().any(|c| c.name == n.as_str()) {
            return err(format!("there is no column '{n}'{}", hint(n, trial.columns.iter().map(|c| c.name.as_ref()))));
        }
    }
    let residual = |x: &[f64]| -> Option<Vec<f64>> {
        let run = view.run(x).ok()?;
        let time = &run.columns[0].values;
        let columns: Vec<&Vec<f64>> =
            names.iter().filter_map(|n| run.columns.iter().find(|c| c.name == n.as_str()).map(|c| &c.values)).collect();
        // A run that ends before the data do is no match; its last value stands for the rest.
        Some(points.iter().map(|(c, i, v)| (between(time, columns[*c], t[*i]) - v) / spread[*c]).collect())
    };
    let starts = 12 * free;
    let given: Vec<f64> = view.axes.iter().map(|a| ((view.base[a.index] - a.from) / (a.to - a.from)).clamp(0.0, 1.0)).collect();
    let ends = parallel(starts, |k| {
        let x = if k == 0 { given.clone() } else { halton(k - 1, free) };
        Ok(least_squares(&residual, &x, Some(points.len())))
    })?;
    let Some(best) = ends.into_iter().flatten().min_by(|a, b| a.cost.total_cmp(&b.cost)) else {
        return err("no value in these ranges gives a run to compare with the data");
    };
    let variance = best.cost * points.len() as f64 / (points.len() - free) as f64;
    let mut notes = Vec::new();
    let mut parameters = view.found(&best.x);
    for (i, p) in parameters.iter_mut().enumerate() {
        let a = &view.axes[i];
        p.error = best.covariance.as_ref().map(|c| (c[i][i] * variance).sqrt() * (a.to - a.from));
        if best.x[i] < 1e-6 || best.x[i] > 1.0 - 1e-6 {
            notes.push(format!("'{}' ends at the edge of its range", p.name));
        }
    }
    if best.covariance.is_none() {
        notes.push("the data do not determine all unknowns separately".into());
    }
    let r = residual(&best.x).ok_or_else(|| Error("the best fit cannot be run".into()))?;
    let residuals = names
        .iter()
        .enumerate()
        .map(|(c, n)| {
            let v: Vec<f64> = points.iter().zip(&r).filter(|(p, _)| p.0 == c).map(|(_, r)| (r * spread[c]).powi(2)).collect();
            let column = trial.columns.iter().find(|x| x.name == n.as_str()).expect("checked above");
            Series {
                name: column.name.clone(),
                unit: column.unit.clone(),
                description: column.description.clone(),
                values: vec![(v.iter().sum::<f64>() / v.len().max(1) as f64).sqrt()],
            }
        })
        .collect();
    Ok(FitResult { model: problem.id(), parameters, r_squared: 1.0 - best.cost, residuals, notes })
}

/// A column at time `at`, by a cubic through the four nearest samples.
fn between(t: &[f64], v: &[f64], at: f64) -> f64 {
    let n = t.len();
    if at >= t[n - 1] || n < 4 {
        return v[n - 1];
    }
    let i = t.partition_point(|x| *x <= at).clamp(2, n - 2) - 2;
    (i..i + 4)
        .map(|j| v[j] * (i..i + 4).filter(|k| *k != j).map(|k| (at - t[k]) / (t[j] - t[k])).product::<f64>())
        .sum()
}

/// A root between two places of different sign, and how far from zero the function is there.
fn cross(f: &dyn Fn(f64) -> f64, mut a: (f64, f64), mut b: (f64, f64)) -> (f64, f64) {
    for k in 0..120 {
        let secant = a.0 - a.1 * (b.0 - a.0) / (b.1 - a.1);
        let inside = secant > a.0 && secant < b.0;
        let x = if k % 3 == 2 || !inside { (a.0 + b.0) / 2.0 } else { secant };
        if x <= a.0 || x >= b.0 || b.0 - a.0 < 1e-14 {
            break;
        }
        let y = f(x);
        if y == 0.0 {
            return (x, 0.0);
        }
        if y.is_nan() {
            return (x, f64::NAN);
        }
        if (y < 0.0) == (a.1 < 0.0) { a = (x, y) } else { b = (x, y) }
    }
    let best = if a.1.abs() < b.1.abs() { a } else { b };
    // On both sides of a jump the function stays away from zero.
    (best.0, best.1.abs())
}

/// Golden section: where f is lowest between a and b, and its value.
fn lowest(f: &dyn Fn(f64) -> f64, mut a: f64, mut b: f64) -> (f64, f64) {
    let g = (5f64.sqrt() - 1.0) / 2.0;
    let (mut x, mut y) = (b - g * (b - a), a + g * (b - a));
    let (mut fx, mut fy) = (f(x), f(y));
    for _ in 0..60 {
        if b - a < 1e-11 {
            break;
        }
        if fx <= fy {
            (b, y, fy) = (y, x, fx);
            x = b - g * (b - a);
            fx = f(x);
        } else {
            (a, x, fx) = (x, y, fy);
            y = a + g * (b - a);
            fy = f(y);
        }
    }
    let best = [(a, f(a)), (x, fx), (y, fy), (b, f(b))].into_iter().filter(|p| !p.1.is_nan()).min_by(|p, q| p.1.total_cmp(&q.1));
    best.unwrap_or((x, f64::INFINITY))
}

/// Nelder-Mead inside the unit cube.
fn simplex(f: &dyn Fn(&[f64]) -> f64, start: &[f64], size: f64) -> (Vec<f64>, f64) {
    let n = start.len();
    let inside = |x: Vec<f64>| -> Vec<f64> { x.into_iter().map(|v| v.clamp(0.0, 1.0)).collect() };
    let mut s: Vec<(Vec<f64>, f64)> = (0..=n)
        .map(|i| {
            let mut x = start.to_vec();
            if i > 0 {
                x[i - 1] += if x[i - 1] + size > 1.0 { -size } else { size };
            }
            let v = f(&x);
            (x, v)
        })
        .collect();
    for _ in 0..300 * n {
        s.sort_by(|a, b| a.1.total_cmp(&b.1));
        let wide = (1..=n).flat_map(|i| (0..n).map(move |j| (i, j))).map(|(i, j)| (s[i].0[j] - s[0].0[j]).abs()).fold(0.0, f64::max);
        if wide < 1e-10 {
            break;
        }
        let centre: Vec<f64> = (0..n).map(|j| s[..n].iter().map(|p| p.0[j]).sum::<f64>() / n as f64).collect();
        let along = |k: f64| inside((0..n).map(|j| centre[j] + k * (s[n].0[j] - centre[j])).collect());
        let try_at = |k: f64| {
            let x = along(k);
            let v = f(&x);
            (x, v)
        };
        let r = try_at(-1.0);
        if r.1 < s[0].1 {
            let e = try_at(-2.0);
            s[n] = if e.1 < r.1 { e } else { r };
        } else if r.1 < s[n - 1].1 {
            s[n] = r;
        } else {
            let c = if r.1 < s[n].1 { try_at(-0.5) } else { try_at(0.5) };
            if c.1 < s[n].1.min(r.1) {
                s[n] = c;
            } else {
                let best = s[0].0.clone();
                for p in &mut s[1..] {
                    let x: Vec<f64> = p.0.iter().zip(&best).map(|(x, b)| b + (x - b) / 2.0).collect();
                    *p = (x.clone(), f(&x));
                }
            }
        }
    }
    s.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).expect("a simplex has corners")
}

struct End {
    x: Vec<f64>,
    /// Mean of the squared residuals.
    cost: f64,
    /// Inverse of JᵀJ; None if it is singular or was not asked for.
    covariance: Option<Vec<Vec<f64>>>,
}

/// Levenberg-Marquardt inside the unit cube. With `count` the covariance is worked out as well.
fn least_squares(f: &dyn Fn(&[f64]) -> Option<Vec<f64>>, start: &[f64], count: Option<usize>) -> Option<End> {
    let n = start.len();
    let mean = |r: &[f64]| r.iter().map(|v| v * v).sum::<f64>() / r.len() as f64;
    let mut x = start.to_vec();
    let mut r = f(&x)?;
    let mut cost = mean(&r);
    let mut damping = 1e-3;
    let slope = |x: &[f64]| -> Option<Vec<Vec<f64>>> {
        (0..n)
            .map(|j| {
                let h = 1e-6;
                let (mut a, mut b) = (x.to_vec(), x.to_vec());
                a[j] = (x[j] - h).max(0.0);
                b[j] = (x[j] + h).min(1.0);
                let (fa, fb) = (f(&a)?, f(&b)?);
                Some(fa.iter().zip(&fb).map(|(p, q)| (q - p) / (b[j] - a[j])).collect())
            })
            .collect()
    };
    let normal = |j: &[Vec<f64>]| -> Vec<Vec<f64>> {
        (0..n).map(|a| (0..n).map(|b| j[a].iter().zip(&j[b]).map(|(p, q)| p * q).sum()).collect()).collect()
    };
    'steps: for _ in 0..80 {
        if cost < 1e-28 {
            break;
        }
        let j = slope(&x)?;
        let a = normal(&j);
        let g: Vec<f64> = j.iter().map(|c| c.iter().zip(&r).map(|(p, q)| p * q).sum()).collect();
        loop {
            let mut m = a.clone();
            for (i, row) in m.iter_mut().enumerate() {
                row[i] += damping * row[i].max(1e-12);
            }
            let step = invert(&m).map(|inv| (0..n).map(|i| -(0..n).map(|k| inv[i][k] * g[k]).sum::<f64>()).collect::<Vec<_>>());
            if let Some(step) = step {
                let y: Vec<f64> = x.iter().zip(&step).map(|(x, s)| (x + s).clamp(0.0, 1.0)).collect();
                if let Some(ry) = f(&y) {
                    let c = mean(&ry);
                    if c < cost {
                        let small = cost - c < 1e-12 * cost && y.iter().zip(&x).all(|(a, b)| (a - b).abs() < 1e-9);
                        (x, r, cost) = (y, ry, c);
                        damping = (damping * 0.2).max(1e-12);
                        if small {
                            break 'steps;
                        }
                        break;
                    }
                }
            }
            damping *= 5.0;
            if damping > 1e10 {
                break 'steps;
            }
        }
    }
    let covariance = count.and_then(|_| invert(&normal(&slope(&x)?)));
    Some(End { x, cost, covariance })
}

fn invert(a: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let n = a.len();
    // Scaled to a unit diagonal, so that "singular" does not depend on the units.
    let d: Vec<f64> = (0..n).map(|i| a[i][i].sqrt()).collect();
    if d.iter().any(|v| !v.is_finite() || *v == 0.0) {
        return None;
    }
    let mut m: Vec<Vec<f64>> = (0..n)
        .map(|i| (0..n).map(|j| a[i][j] / d[i] / d[j]).chain((0..n).map(|j| f64::from(u8::from(i == j)))).collect())
        .collect();
    for c in 0..n {
        let p = (c..n).max_by(|i, j| m[*i][c].abs().total_cmp(&m[*j][c].abs()))?;
        m.swap(c, p);
        if m[c][c].abs() < 1e-12 {
            return None;
        }
        let pivot = m[c].clone();
        for (i, row) in m.iter_mut().enumerate() {
            let k = if i == c { 1.0 - 1.0 / pivot[c] } else { row[c] / pivot[c] };
            for (v, p) in row.iter_mut().zip(&pivot) {
                *v -= k * p;
            }
        }
    }
    Some((0..n).map(|i| (0..n).map(|j| m[i][n + j] / d[i] / d[j]).collect()).collect())
}

/// Evenly spread places in the unit cube.
fn halton(k: usize, n: usize) -> Vec<f64> {
    [2usize, 3, 5, 7, 11, 13, 17, 19][..n]
        .iter()
        .map(|b| {
            let (mut f, mut i, mut x) = (1.0, k + 1, 0.0);
            while i > 0 {
                f /= *b as f64;
                x += f * (i % b) as f64;
                i /= b;
            }
            x
        })
        .collect()
}

fn short(x: f64) -> String {
    format!("{}", format!("{x:.5e}").parse::<f64>().unwrap_or(x))
}
