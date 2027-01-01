//! Textbook problems: what is given, what is asked, and every step from one to the other.
//!
//! The formulas are data ([`data`]): topics with equations between quantities from one dictionary.
//! Nothing is programmed for a single problem. The solver ([`solve`]) finds the chain of equations,
//! turns each of them round ([`expr`]), takes several at once where it must, and returns every
//! solution the signs allow. Units are checked on the way in and in every equation.

pub mod data;
pub mod expr;
pub mod report;
pub mod solve;

use crate::core::error::{err, hint, Error, Result};
use crate::core::registry::{CoreInfo, Role};
use crate::core::rng::Rng;
use crate::core::units::{parse_unit, Dim, Unit};
use data::{collection, find, own, part, plain, Equation, Kind, Topic, Var, CHAPTERS};
use expr::{digits, Expr};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use solve::{Solution, Solver};
use std::collections::{BTreeMap, HashMap};

pub const CORE: CoreInfo = CoreInfo {
    id: "problems",
    title: "Textbook problems with every step",
    // It repeats formulas whose laws belong to the cores, and serves to check them.
    role: Role::Reference,
    owns: &[],
    validity: &["each topic holds for the case its title and notes name", "the givens describe one state, not a motion in time"],
};

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Ask {
    /// A topic, several joined with `+`, or nothing to look for one that fits.
    pub topic: String,
    /// Quantity and value with unit.
    pub given: serde_json::Map<String, Value>,
    /// What is asked; `t in min` for the answer in another unit.
    pub find: Names,
    /// More equations, as `F = m*a`.
    pub equations: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Names {
    One(String),
    Many(Vec<String>),
}

impl Default for Names {
    fn default() -> Self {
        Names::Many(Vec::new())
    }
}

impl Names {
    fn list(&self) -> Vec<String> {
        match self {
            Names::One(s) => s.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
            Names::Many(v) => v.clone(),
        }
    }
}

/// A problem ready to be solved.
struct Ready {
    topics: Vec<&'static Topic>,
    equations: Vec<Equation>,
    vars: HashMap<String, Var>,
    given: BTreeMap<String, f64>,
    /// Constants taken as usual.
    assumed: Vec<String>,
    want: Vec<String>,
    /// Quantities on which the answer does not depend, such as the mass in free fall.
    dropped: Vec<String>,
}

fn names(en: &str, tr: &str) -> Value {
    json!({"en": en, "tr": tr})
}

fn names_of(equations: &[Equation]) -> Vec<String> {
    let mut all = Vec::new();
    for e in equations {
        e.left.variables(&mut all);
        e.right.variables(&mut all);
    }
    all
}

/// The key for a name: the key itself, or the symbol as it is typed.
fn key(name: &str, all: &[String]) -> Result<String> {
    let name = name.trim();
    if all.iter().any(|k| k == name) {
        return Ok(name.into());
    }
    let vars = &collection().vars;
    let like: Vec<&String> = all.iter().filter(|k| vars.get(*k).is_some_and(|v| plain(&v.symbol) == name.replace('_', ""))).collect();
    // theta for theta0, if there is no other theta.
    let bare = |k: &str| k.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_').to_string();
    let near: Vec<&String> = all.iter().filter(|k| bare(k) == bare(name)).collect();
    match (&like[..], &near[..]) {
        ([k], _) | ([], [k]) => Ok((*k).clone()),
        _ => err(format!("'{name}' is not a quantity of this problem{}; it has {}", hint(name, all.iter().map(String::as_str)), all.join(", "))),
    }
}

fn text_of(v: &Value) -> Result<String> {
    match v {
        Value::String(s) => Ok(s.clone()),
        Value::Number(n) => Ok(n.to_string()),
        v => err(format!("cannot read the value {v}")),
    }
}

fn unit_of(text: &str) -> Result<Unit> {
    if text.is_empty() || text == "1" { Ok(Unit { factor: 1.0, dim: Dim::NONE }) } else { parse_unit(text) }
}

impl Ready {
    fn new(ask: &Ask, topics: Vec<&'static Topic>) -> Result<Ready> {
        let mut equations: Vec<Equation> = Vec::new();
        for e in topics.iter().flat_map(|t| &t.equations) {
            if !equations.iter().any(|o| o.left == e.left && o.right == e.right) {
                equations.push(e.clone());
            }
        }
        for text in &ask.equations {
            equations.push(data::equation(text)?);
        }
        let all = names_of(&equations);
        let known = &collection().vars;
        let mut vars: HashMap<String, Var> = all.iter().map(|k| (k.clone(), known.get(k).cloned().unwrap_or_else(|| own(k)))).collect();
        for k in topics.iter().flat_map(|t| &t.sizes) {
            vars.get_mut(k).expect("a size is a quantity of the topic").kind = Kind::NotNegative;
        }
        let mut given = BTreeMap::new();
        for (name, v) in &ask.given {
            let k = key(name, &all)?;
            let text = text_of(v)?;
            let var = vars.get_mut(&k).expect("every name has a variable");
            if !known.contains_key(&k) {
                // The user's own quantity has the unit it is given in.
                if let Some(i) = text.trim().find(char::is_whitespace) {
                    let unit = text.trim()[i..].trim();
                    var.scale = unit_of(unit)?;
                    var.unit = unit.into();
                }
            }
            let x = var.read(&text)?;
            if !x.is_finite() {
                return err(format!("{k} must be a finite number"));
            }
            if !var.allows(x) {
                let why = match var.kind {
                    Kind::Positive => "must be greater than zero",
                    Kind::NotNegative => "cannot be negative",
                    Kind::Quarter => "must lie between 0 and 90 degrees",
                    Kind::Lean => "must lie between -90 and 90 degrees",
                    Kind::Half => "must lie between 0 and 180 degrees",
                    _ => "must lie between -180 and 180 degrees",
                };
                return err(format!("{k} ({}) {why}", var.en));
            }
            if given.insert(k.clone(), x).is_some() {
                return err(format!("{k} is given twice"));
            }
        }
        let mut want = Vec::new();
        for name in ask.find.list() {
            let (name, unit) = name.split_once(" in ").map_or((name.as_str(), None), |(n, u)| (n, Some(u.trim())));
            let k = key(name, &all)?;
            if given.contains_key(&k) {
                return err(format!("{k} is given and asked at once"));
            }
            if let Some(unit) = unit {
                let scale = unit_of(unit)?;
                let var = vars.get_mut(&k).expect("every name has a variable");
                if known.contains_key(&k) && scale.dim != var.scale.dim {
                    return err(format!("{k} ({}) cannot be given in {unit}", var.en));
                }
                var.scale = scale;
                var.unit = unit.into();
            }
            if !want.contains(&k) {
                want.push(k);
            }
        }
        let mut assumed = Vec::new();
        for k in &all {
            if let Some(x) = vars[k].usual.filter(|_| !given.contains_key(k) && !want.contains(k)) {
                given.insert(k.clone(), x);
                assumed.push(k.clone());
            }
        }
        let mut ready = Ready { topics, equations, vars, given, assumed, want, dropped: Vec::new() };
        ready.units(&ask.equations, &ask.given)?;
        Ok(ready)
    }

    /// Units of the user's own quantities follow from the equations; the rest is checked.
    fn units(&mut self, own: &[String], given: &Map<String, Value>) -> Result<()> {
        if own.is_empty() {
            return Ok(());
        }
        let known = &collection().vars;
        let mut dims: HashMap<String, expr::Dims> = HashMap::new();
        for (k, v) in &self.vars {
            if known.contains_key(k) || given.contains_key(k) || !v.unit.is_empty() {
                dims.insert(k.clone(), data::dims(&v.scale));
            }
        }
        for _ in 0..self.equations.len() {
            for e in &self.equations {
                for v in names_of(std::slice::from_ref(e)) {
                    if !dims.contains_key(&v) {
                        if let Some(f) = expr::isolate(&e.left, &e.right, &v).first() {
                            if let Some(d) = f.dims(&|n| dims.get(n).copied())? {
                                dims.insert(v, d);
                            }
                        }
                    }
                }
            }
        }
        for e in &self.equations {
            data::check_units(e, &|n| dims.get(n).copied())?;
        }
        for (k, d) in dims {
            let v = self.vars.get_mut(&k).expect("a variable");
            if !known.contains_key(&k) && v.unit.is_empty() && d.iter().all(|x| x.fract() == 0.0) {
                let dim = Dim(d.map(|x| x as i8));
                if dim != Dim::NONE {
                    v.unit = dim.si();
                }
            }
        }
        Ok(())
    }

    fn solver(&self) -> Solver<'_> {
        Solver { equations: &self.equations, vars: &self.vars }
    }

    /// Solve; a usual constant gives way where the givens say otherwise.
    fn solve(&mut self) -> Result<solve::Found> {
        if self.want.is_empty() {
            return err("say what is asked");
        }
        let first = self.solver().solve(&self.given, &self.want);
        if matches!(&first, Ok(f) if f.conflicts.is_empty()) {
            return first;
        }
        for k in self.assumed.clone() {
            let mut given = self.given.clone();
            given.remove(&k);
            if let Ok(f) = self.solver().solve(&given, &self.want) {
                if f.conflicts.is_empty() {
                    self.given = given;
                    self.assumed.retain(|a| *a != k);
                    return Ok(f);
                }
            }
        }
        if first.is_err() {
            let (found, helps) = self.without_one();
            if let Some(f) = found {
                return Ok(f);
            }
            if matches!(&first, Err(Error(e)) if e.contains("not enough") || e.contains("drops out")) && !helps.is_empty() {
                let list: Vec<String> = helps.iter().map(|k| format!("{k} ({})", self.vars[k].en)).collect();
                return err(format!("the givens are not enough to find {}; one of these would do: {}", self.want.join(", "), list.join(", ")));
            }
        }
        first
    }

    /// The givens do not suffice, but the answer may be the same whatever a missing one is.
    /// Otherwise the quantities that would suffice.
    fn without_one(&mut self) -> (Option<solve::Found>, Vec<String>) {
        let mut open: Vec<String> = names_of(&self.equations);
        open.retain(|k| !self.given.contains_key(k) && !self.want.contains(k));
        open.sort_by_key(|k| (!k.starts_with('m'), k.len()));
        open.truncate(10);
        let mut helps = Vec::new();
        for k in open {
            let scale = self.vars[&k].scale.factor;
            let attempt = |x: f64| {
                let mut given = self.given.clone();
                given.insert(k.clone(), x * scale);
                self.solver().solve(&given, &self.want).ok().filter(|f| f.conflicts.is_empty())
            };
            // Several values, because one may be impossible for the other givens.
            let Some((x, a)) = [1.0, 0.3, 10.0].into_iter().find_map(|x| Some((x, attempt(x)?))) else { continue };
            helps.push(k.clone());
            // From far below to far above: a small effect is still an effect.
            let others: Vec<solve::Found> = (-6..=6).filter_map(|p| attempt(3.7 * x * 10f64.powi(5 * p))).collect();
            let same = others.len() > 6
                && others.iter().all(|b| {
                    a.solutions.len() == b.solutions.len()
                        && a.solutions.iter().zip(&b.solutions).all(|(s, t)| {
                            self.want.iter().all(|w| (s.values[w] - t.values[w]).abs() <= 1e-7 * s.values[w].abs())
                        })
                });
            if same {
                self.given.insert(k.clone(), x * scale);
                self.dropped.push(k);
                return (Some(a), helps);
            }
        }
        (None, helps)
    }

    fn quantity(&self, k: &str, x: f64) -> Value {
        let v = &self.vars[k];
        let y = x / v.scale.factor;
        json!({
            "key": k,
            "symbol": v.symbol,
            "name": names(&v.en, &v.tr),
            "unit": v.unit,
            "value": y,
            "si": x,
            "text": with_unit(y, &v.unit, 5),
            "also": also(x, v),
        })
    }

    fn formula(&self, e: &Expr) -> Value {
        json!({"text": e.text(), "latex": e.latex(&|n| self.symbol(n)), "tree": e.tree()})
    }

    fn symbol(&self, n: &str) -> String {
        if n.ends_with('°') {
            return n.replace('°', "^{\\circ}");
        }
        self.vars.get(n).map_or_else(|| n.to_string(), |v| v.symbol.clone())
    }

    fn equation(&self, i: usize) -> Value {
        let e = &self.equations[i];
        let mut v = self.pair(&e.left, &e.right);
        v["note"] = names(&e.en, &e.tr);
        v
    }

    fn pair(&self, l: &Expr, r: &Expr) -> Value {
        json!({
            "text": format!("{} = {}", l.text(), r.text()),
            "latex": format!("{} = {}", l.latex(&|n| self.symbol(n)), r.latex(&|n| self.symbol(n))),
            "tree": ["=", l.tree(), r.tree()],
        })
    }

    /// The formula with the values, in SI units; angles in degrees inside sin, cos and tan.
    fn numbers(&self, e: &Expr, values: &BTreeMap<String, f64>) -> Expr {
        let value = |k: &str| values.get(k).copied();
        let angle = |k: &str| self.vars.get(k).is_some_and(|v| v.unit == "deg");
        match e {
            Expr::Call(f, a) if matches!(*f, "sin" | "cos" | "tan") => {
                let mut names = Vec::new();
                a.variables(&mut names);
                let whole = names.iter().all(|k| angle(k)) && a.count("pi") == 0;
                let put = |k: &str| {
                    let x = value(k)?;
                    if !whole {
                        return Some(Expr::Num(x));
                    }
                    let t = Expr::Var(format!("{}°", digits(x.abs().to_degrees(), 5)));
                    Some(if x < 0.0 { Expr::Neg(Box::new(t)) } else { t })
                };
                Expr::Call(f, Box::new(a.replace(&put)))
            }
            Expr::Num(_) => e.clone(),
            Expr::Var(k) => value(k).map_or_else(|| e.clone(), Expr::Num),
            Expr::Neg(a) => Expr::Neg(Box::new(self.numbers(a, values))),
            Expr::Call(f, a) => Expr::Call(f, Box::new(self.numbers(a, values))),
            Expr::Add(a, b) => Expr::Add(Box::new(self.numbers(a, values)), Box::new(self.numbers(b, values))),
            Expr::Sub(a, b) => Expr::Sub(Box::new(self.numbers(a, values)), Box::new(self.numbers(b, values))),
            Expr::Mul(a, b) => Expr::Mul(Box::new(self.numbers(a, values)), Box::new(self.numbers(b, values))),
            Expr::Div(a, b) => Expr::Div(Box::new(self.numbers(a, values)), Box::new(self.numbers(b, values))),
            Expr::Pow(a, b) => Expr::Pow(Box::new(self.numbers(a, values)), Box::new(self.numbers(b, values))),
        }
    }

    fn solution(&self, s: &Solution) -> Value {
        let steps: Vec<Value> = s
            .steps
            .iter()
            .map(|step| {
                json!({
                    "equations": step.uses.iter().map(|&i| self.equation(i)).collect::<Vec<_>>(),
                    "eliminated": step.away.iter().map(|(k, f)| {
                        let mut v = self.formula(f);
                        v["symbol"] = json!(self.symbol(k));
                        v["key"] = json!(k);
                        v
                    }).collect::<Vec<_>>(),
                    "joined": step.joined.as_ref().map(|(l, r)| self.pair(l, r)),
                    "formula": step.formula.as_ref().map(|f| self.formula(f)),
                    "numbers": step.formula.as_ref().map(|f| self.formula(&self.numbers(f, &s.values))),
                    "result": self.quantity(&step.var, s.values[&step.var]),
                })
            })
            .collect();
        json!({
            "answers": self.want.iter().map(|w| self.quantity(w, s.values[w])).collect::<Vec<_>>(),
            "steps": steps,
        })
    }

    fn output(&self, found: &solve::Found) -> Value {
        // Givens on which no solution rests.
        let used = |k: &str| found.solutions.iter().any(|s| s.steps.iter().any(|t| t.needs.iter().any(|n| n == k)));
        let list = |assumed: bool| -> Vec<Value> {
            self.given
                .iter()
                .filter(|(k, _)| !self.dropped.contains(k) && self.assumed.contains(k) == assumed && (!assumed || used(k)))
                .map(|(k, x)| {
                    let mut q = self.quantity(k, *x);
                    q["text"] = json!(with_unit(x / self.vars[k].scale.factor, &self.vars[k].unit, 8));
                    q
                })
                .collect()
        };
        json!({
            "topics": self.topics.iter().map(|t| json!({"id": t.id, "title": names(&t.en, &t.tr)})).collect::<Vec<_>>(),
            "given": list(false),
            "assumed": list(true),
            "dropped": self.dropped.iter().map(|k| self.quantity(k, self.given[k])).collect::<Vec<_>>(),
            "unused": self.given.keys().filter(|k| !self.dropped.contains(k) && !self.assumed.contains(k) && !used(k)).collect::<Vec<_>>(),
            "solutions": found.solutions.iter().map(|s| self.solution(s)).collect::<Vec<_>>(),
            "conflicts": found.conflicts.iter().map(|(i, gap)| json!({"equation": self.equation(*i), "relative": gap})).collect::<Vec<_>>(),
        })
    }
}

fn with_unit(x: f64, unit: &str, n: usize) -> String {
    match unit {
        "" => digits(x, n),
        "deg" => format!("{}°", digits(x, n)),
        u => format!("{} {u}", digits(x, n)),
    }
}

/// The value once more where another unit is easier to read.
fn also(x: f64, v: &Var) -> Option<String> {
    if v.absolute {
        return Some(format!("{} °C", digits(x - 273.15, 5)));
    }
    let y = (x / v.scale.factor).abs();
    if x == 0.0 || (1e-3..1e4).contains(&y) {
        return None;
    }
    if v.unit == "s" && y >= 1e4 {
        let (f, u) = [(31_557_600.0, "yr"), (86_400.0, "d"), (3600.0, "h")].into_iter().find(|(f, _)| y >= *f)?;
        return Some(format!("{} {u}", digits(x / f, 5)));
    }
    if !["m", "s", "N", "J", "W", "Pa", "Hz", "C", "V", "ohm", "F", "H", "T", "A", "Bq", "eV"].contains(&v.unit.as_str()) {
        return None;
    }
    let steps = [(1e-15, "f"), (1e-12, "p"), (1e-9, "n"), (1e-6, "µ"), (1e-3, "m"), (1e3, "k"), (1e6, "M"), (1e9, "G"), (1e12, "T")];
    let (f, p) = steps.into_iter().rev().find(|(f, _)| y >= *f).filter(|(f, _)| y < 1e3 * f)?;
    if v.unit == "m" && f > 1e3 {
        return Some(format!("{} km", digits(x / 1e3, 5)));
    }
    Some(format!("{} {p}{}", digits(x / v.scale.factor / f, 5), v.unit))
}

fn topics_of(text: &str) -> Result<Vec<&'static Topic>> {
    text.split('+').map(str::trim).filter(|t| !t.is_empty()).map(find).collect()
}

fn read(text: &str) -> Result<Ask> {
    let text = text.trim();
    if text.starts_with('{') {
        serde_json::from_str(text).map_err(|e| Error(format!("cannot read the problem: {e}")))
    } else {
        toml::from_str(text).map_err(|e| Error(format!("cannot read the problem: {}", e.message())))
    }
}

/// Topics that contain all givens and what is asked, solved with these givens; shortest way first.
fn fitting(ask: &Ask) -> Vec<(Ready, solve::Found)> {
    let mut out: Vec<(Ready, solve::Found)> = Vec::new();
    for t in &collection().topics {
        if let Ok(mut r) = Ready::new(ask, vec![t]) {
            if let Ok(f) = r.solve() {
                if f.conflicts.is_empty() {
                    out.push((r, f));
                }
            }
        }
    }
    let unused = |r: &Ready, f: &solve::Found| {
        r.given.keys().filter(|k| !r.assumed.contains(k) && !f.solutions.iter().any(|s| s.steps.iter().any(|t| t.needs.contains(k)))).count()
    };
    out.sort_by_key(|(r, f)| (r.dropped.len(), unused(r, f), f.solutions[0].steps.len(), r.equations.len()));
    out
}

/// Solve a problem given as JSON or TOML.
pub fn solve(text: &str) -> Result<Value> {
    let ask = read(text)?;
    if ask.find.list().is_empty() {
        return err("say what is asked, as in find = \"t\"");
    }
    if ask.topic.trim().is_empty() && ask.equations.is_empty() {
        let mut all = fitting(&ask);
        if all.is_empty() {
            return err("no topic leads from these givens to what is asked; name a topic, or add an equation");
        }
        let (ready, found) = all.remove(0);
        let mut out = ready.output(&found);
        out["others"] = all.iter().map(|(r, _)| json!({"id": r.topics[0].id, "title": names(&r.topics[0].en, &r.topics[0].tr)})).collect();
        return Ok(out);
    }
    let mut ready = Ready::new(&ask, topics_of(&ask.topic)?)?;
    let found = ready.solve()?;
    Ok(ready.output(&found))
}

/// The answers while one given goes from `from` to `to`.
pub fn vary(text: &str, name: &str, from: f64, to: f64, points: usize) -> Result<Value> {
    let ask = read(text)?;
    let mut ready = Ready::new(&ask, topics_of(&ask.topic)?)?;
    let k = key(name, &names_of(&ready.equations))?;
    if !ready.given.contains_key(&k) {
        return err(format!("{k} is not given, so it cannot be varied"));
    }
    if !(from.is_finite() && to.is_finite() && from != to) {
        return err("the range needs two different ends");
    }
    // The constants that give way do so for the whole curve.
    ready.solve()?;
    let n = points.clamp(2, 400);
    let scale = ready.vars[&k].scale.factor;
    let target = ready.want[0].clone();
    let out = ready.vars[&target].scale.factor;
    let rows: Vec<Value> = (0..n)
        .map(|i| {
            let x = from + (to - from) * i as f64 / (n - 1) as f64;
            let mut given = ready.given.clone();
            given.insert(k.clone(), x * scale);
            let y: Vec<f64> = if ready.vars[&k].allows(x * scale) {
                let found = ready.solver().solve(&given, &ready.want);
                found.map(|f| if f.conflicts.is_empty() { f.solutions.iter().map(|s| s.values[&target] / out).collect() } else { Vec::new() }).unwrap_or_default()
            } else {
                Vec::new()
            };
            json!([x, y])
        })
        .collect();
    let (x, y) = (&ready.vars[&k], &ready.vars[&target]);
    let axis = |k: &str, v: &Var| json!({"key": k, "symbol": v.symbol, "name": names(&v.en, &v.tr), "unit": v.unit});
    Ok(json!({"x": axis(&k, x), "y": axis(&target, y), "points": rows}))
}

/// A problem of a topic with numbers of its own, and its solution.
pub fn practice(topic: &str, seed: u64) -> Result<Value> {
    let t = find(topic)?;
    let vars = &collection().vars;
    for attempt in 0..200 {
        let mut rng = Rng::new(seed, attempt);
        let pick = |rng: &mut Rng, n: usize| ((rng.uniform() * n as f64) as usize).min(n - 1);
        let (givens, answer) = &t.examples[pick(&mut rng, t.examples.len())];
        let mut pairs: Vec<(String, f64)> = Vec::new();
        for (k, v) in givens {
            pairs.push((k.clone(), vars[k].read(v)?));
        }
        // Ask for one of the givens now and then.
        let mut target = answer.0.clone();
        let base: BTreeMap<String, f64> = pairs.iter().cloned().collect();
        let swap = rng.uniform() < 0.5 && !pairs.is_empty();
        let chosen = pick(&mut rng, pairs.len().max(1));
        let last = attempt > 150;
        let mut ask = Ask { topic: t.id.clone(), ..Ask::default() };
        for (k, x) in &mut pairs {
            let v = &vars[k];
            let fixed = *x == 0.0 || v.whole || v.scale.dim == Dim::NONE && v.unit.is_empty() || last || constant_like(k, *x);
            if !fixed {
                *x *= 0.6 + rng.uniform();
                if v.absolute {
                    *x = base[k] + (rng.uniform() - 0.5) * 40.0;
                }
                *x = round(*x / v.scale.factor, if v.absolute { 4 } else { 2 }) * v.scale.factor;
            }
        }
        for (k, x) in &pairs {
            let number = format!("{:?}", clean(x / vars[k].scale.factor));
            let usual = format!("{} {}", number.trim_end_matches(".0"), vars[k].unit).trim().to_string();
            // 240 nm rather than 2.4e-7 m.
            ask.given.insert(k.clone(), json!(also(*x, &vars[k]).filter(|_| !vars[k].absolute).unwrap_or(usual)));
        }
        ask.find = Names::One(target.clone());
        let solved = |ask: &Ask| -> Option<(Ready, solve::Found)> {
            let mut r = Ready::new(ask, vec![t]).ok()?;
            let f = r.solve().ok()?;
            let sound = f.conflicts.is_empty() && f.solutions.iter().all(|s| r.want.iter().all(|w| s.values[w] != 0.0));
            sound.then_some((r, f))
        };
        let Some((mut ready, mut found)) = solved(&ask) else { continue };
        if swap && !last && found.solutions.len() == 1 {
            // What was the answer becomes a given.
            let (k, _) = pairs[chosen].clone();
            let v = &vars[&target];
            let x = clean(round(found.solutions[0].values[&target] / v.scale.factor, 3));
            let mut other = ask.clone();
            other.given.remove(&k);
            other.given.insert(target.clone(), json!(format!("{x:?} {}", v.unit).trim().to_string()));
            other.find = Names::One(k.clone());
            if let Some((r, f)) = solved(&other) {
                if f.solutions.len() == 1 && !constant_like(&k, base[&k]) {
                    (ready, found, ask, target) = (r, f, other, k);
                }
            }
        }
        let out = ready.output(&found);
        return Ok(json!({
            "topic": t.id,
            "title": names(&t.en, &t.tr),
            "seed": seed,
            "given": ask.given,
            "find": target,
            "solution": out,
        }));
    }
    err(format!("no problem was found for {}", t.id))
}

/// Masses and charges of particles keep their values in exercises.
fn constant_like(k: &str, x: f64) -> bool {
    (k.starts_with('m') && x > 0.0 && x < 1e-24) || (k.starts_with('q') && x != 0.0 && x.abs() < 1e-16)
}

fn round(x: f64, n: usize) -> f64 {
    format!("{x:.*e}", n - 1).parse().unwrap_or(x)
}

fn clean(x: f64) -> f64 {
    round(x, 12)
}

/// All topics, or those with the words in the title, the name or a quantity.
pub fn topics(words: &str) -> Value {
    let c = collection();
    let words: Vec<String> = fold(words).split_whitespace().map(Into::into).collect();
    c.topics
        .iter()
        .filter(|t| {
            let names = t.variables().iter().filter_map(|k| c.vars.get(k)).map(|v| format!("{} {} ", v.en, v.tr)).collect::<String>();
            let p = CHAPTERS[part(&t.chapter)];
            let all = fold(&format!("{} {} {} {} {} {names}", t.id, t.en, t.tr, p.1, p.2));
            words.iter().all(|w| all.contains(w.as_str()))
        })
        .map(|t| {
            let p = part(&t.chapter);
            json!({"id": t.id, "title": names(&t.en, &t.tr), "part": p, "chapter": names(CHAPTERS[p].1, CHAPTERS[p].2)})
        })
        .collect()
}

/// Small letters, so that İ and I, ı and i are the same when searching.
fn fold(text: &str) -> String {
    text.replace(['İ', 'I', 'ı'], "i").to_lowercase()
}

/// One topic with its equations, quantities and examples.
pub fn topic(id: &str) -> Result<Value> {
    let list = topics_of(id)?;
    if list.is_empty() {
        return err("name a topic");
    }
    let r = Ready::new(&Ask::default(), list)?;
    let quantities: Vec<Value> = names_of(&r.equations)
        .iter()
        .map(|k| {
            let v = &r.vars[k];
            json!({
                "key": k, "symbol": v.symbol, "plain": plain(&v.symbol), "name": names(&v.en, &v.tr), "unit": v.unit,
                "usual": v.usual.map(|x| x / v.scale.factor), "temperature": v.absolute,
            })
        })
        .collect();
    let examples: Vec<Value> = r
        .topics
        .iter()
        .flat_map(|t| &t.examples)
        .map(|(g, a)| {
            let given: Map<String, Value> = g.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
            json!({"given": given, "find": a.0, "answer": a.1})
        })
        .collect();
    Ok(json!({
        "id": r.topics.iter().map(|t| t.id.as_str()).collect::<Vec<_>>().join("+"),
        "title": names(&r.topics[0].en, &r.topics[0].tr),
        "equations": (0..r.equations.len()).map(|i| r.equation(i)).collect::<Vec<_>>(),
        "quantities": quantities,
        "examples": examples,
    }))
}
