//! From what is given to what is asked: find the chain of equations, and every solution.

use super::data::{collection, own, Equation, Kind, Var};
use super::expr::{isolate, Expr};
use crate::core::error::{err, Result};
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::PI;

type Values = BTreeMap<String, f64>;
/// Values that fulfil an equation, with the formula where there is one.
type Roots = Vec<(f64, Option<Expr>)>;
/// Equations to go through, each with the quantity it gives.
type Plan = Vec<(usize, String)>;
type Sides = (Expr, Expr);

/// How one quantity was found.
#[derive(Debug, Clone)]
pub struct Step {
    /// Places in the list of equations; more than one for a system.
    pub uses: Vec<usize>,
    pub var: String,
    /// The formula solved for the quantity; none if the value was searched for.
    pub formula: Option<Expr>,
    pub needs: Vec<String>,
    /// Quantities put away on the way, each as a formula of the rest, and the equation that is left.
    pub away: Vec<(String, Expr)>,
    pub joined: Option<(Expr, Expr)>,
}

/// Several equations taken together.
struct System {
    var: String,
    uses: Vec<usize>,
    roots: Roots,
    away: Vec<(String, Expr)>,
    joined: Option<Sides>,
}

#[derive(Debug, Clone)]
pub struct Solution {
    pub values: Values,
    pub steps: Vec<Step>,
}

pub struct Found {
    pub solutions: Vec<Solution>,
    /// Equations that the givens contradict, with the relative error.
    pub conflicts: Vec<(usize, f64)>,
}

#[derive(Clone)]
struct State {
    values: Values,
    steps: Vec<Step>,
    worst: f64,
    conflicts: Vec<(usize, f64)>,
    forked: bool,
    /// No other quantity becomes impossible.
    sound: bool,
}

pub struct Solver<'a> {
    pub equations: &'a [Equation],
    pub vars: &'a HashMap<String, Var>,
}

const EXACT: f64 = 1e-6;
/// Givens are rounded; below this they do not contradict each other.
const ROUNDED: f64 = 5e-3;
/// Two sides below this share of their largest term are both zero.
const SMALL: f64 = 1e-6;
const MOST: usize = 12;
const SAMPLES: [f64; 5] = [0.3, 0.7, 1.1, 0.01, 1.4];

impl Solver<'_> {
    fn var(&self, v: &str) -> Var {
        self.vars.get(v).or_else(|| collection().vars.get(v)).cloned().unwrap_or_else(|| own(v))
    }

    fn unknowns(&self, e: &Equation, values: &Values) -> Vec<String> {
        let mut all = Vec::new();
        e.left.variables(&mut all);
        e.right.variables(&mut all);
        all.retain(|v| !values.contains_key(v));
        all
    }

    /// Difference of the two sides, relative to their size.
    fn gap(&self, e: &Equation, values: &Values) -> f64 {
        let get = |v: &str| look(values, v);
        let (l, r) = (e.left.eval(&get), e.right.eval(&get));
        if l == r { 0.0 } else { (l - r) / (l.abs() + r.abs()).max(SMALL * finite(e.left.size(&get))).max(SMALL * finite(e.right.size(&get))) }
    }

    /// Every value of `v` that fulfils the equation, with the formula if there is one.
    fn roots(&self, e: &Equation, v: &str, values: &Values) -> Roots {
        let var = self.var(v);
        let formulas = isolate(&e.left, &e.right, v);
        if !formulas.is_empty() {
            let mut out: Roots = Vec::new();
            for f in formulas {
                let get = |n: &str| look(values, n);
                let mut x = f.eval(&get);
                // A difference that should be zero.
                if x.abs() < 1e-13 * finite(f.size(&get)) || x == 0.0 {
                    x = 0.0;
                }
                if var.kind == Kind::Turn && x.is_finite() {
                    x = turn(x);
                }
                if x.is_finite() {
                    let mut with = values.clone();
                    with.insert(v.into(), x);
                    // A root may have been added on the way, as with a square root.
                    if self.gap(e, &with).abs() > 1e-7 {
                        continue;
                    }
                }
                let x = clean(x, &var);
                if var.allows(x) && !out.iter().any(|(y, _)| close(*y, x)) {
                    out.push((x, Some(f)));
                }
            }
            return out;
        }
        let g = |x: f64| {
            let mut with = values.clone();
            with.insert(v.into(), x);
            self.gap(e, &with)
        };
        search(&g, &var).into_iter().map(|x| (x, None)).collect()
    }

    pub fn solve(&self, given: &Values, want: &[String]) -> Result<Found> {
        let start = State { values: given.clone(), steps: Vec::new(), worst: 0.0, conflicts: Vec::new(), forked: false, sound: true };
        let mut open = vec![start];
        let mut done: Vec<State> = Vec::new();
        let mut stuck: Option<String> = None;
        while let Some(state) = open.pop() {
            match self.advance(state, want) {
                Next::Done(s) => done.push(s),
                Next::More(states) => open.extend(states),
                Next::Dead => {}
                Next::Stuck(why) => stuck = Some(why),
            }
            if done.len() + open.len() > MOST {
                open.truncate(MOST);
            }
        }
        if done.iter().any(|s| s.sound) {
            done.retain(|s| s.sound);
        }
        // Roots that do not fit the other equations are not solutions.
        let best = done.iter().map(|s| s.worst).fold(f64::INFINITY, f64::min);
        done.retain(|s| s.worst <= EXACT || (best > EXACT && s.worst <= best * 1.0001));
        let conflicts = done.first().map(|s| s.conflicts.clone()).unwrap_or_default();
        let mut solutions: Vec<Solution> = Vec::new();
        for s in done {
            let fresh = !solutions.iter().any(|o: &Solution| want.iter().all(|w| match (o.values.get(w), s.values.get(w)) {
                (Some(a), Some(b)) => close(*a, *b),
                (a, b) => a.is_none() && b.is_none(),
            }));
            if fresh {
                solutions.push(Solution { steps: needed(&s.steps, want), values: s.values });
            }
        }
        if solutions.is_empty() {
            return err(stuck.unwrap_or_else(|| "no value fulfils the equations with these givens; check the numbers and the signs".into()));
        }
        solutions.sort_by(|a, b| {
            let key = |s: &Solution| want.iter().find_map(|w| s.values.get(w).copied()).unwrap_or(0.0);
            key(b).total_cmp(&key(a))
        });
        Ok(Found { solutions, conflicts })
    }

    fn advance(&self, mut s: State, want: &[String]) -> Next {
        loop {
            let mut ready: Vec<(usize, String, usize)> = Vec::new();
            for (i, e) in self.equations.iter().enumerate() {
                let open = self.unknowns(e, &s.values);
                if let [v] = &open[..] {
                    ready.push((i, v.clone(), e.left.count(v) + e.right.count(v)));
                }
            }
            if want.iter().all(|w| s.values.contains_key(w)) {
                return Next::Done(self.finish(s));
            }
            // What is asked comes first, then plain formulas.
            ready.sort_by_key(|(_, v, n)| (!want.contains(v), *n > 1));
            let mut moved = false;
            let mut forks: Option<(usize, String, Roots)> = None;
            let before = s.values.clone();
            for (i, v, _) in ready {
                if s.values.contains_key(&v) {
                    continue;
                }
                let roots = self.roots(&self.equations[i], &v, &before);
                match roots.len() {
                    0 => return if s.forked { Next::Dead } else { Next::Stuck(self.impossible(i, &v, &before)) },
                    1 => {
                        let (x, f) = roots.into_iter().next().expect("one root");
                        self.put(&mut s, i, &v, x, f);
                        moved = true;
                    }
                    // What is asked, straight from a formula: no way round through other quantities.
                    _ if want.contains(&v) && roots[0].1.is_some() => {
                        forks = Some((i, v, roots));
                        moved = false;
                        break;
                    }
                    _ => {
                        if forks.as_ref().is_none_or(|f| f.2.len() > roots.len()) {
                            forks = Some((i, v, roots));
                        }
                    }
                }
            }
            if moved {
                continue;
            }
            if let Some((i, v, roots)) = forks {
                return Next::More(
                    roots
                        .into_iter()
                        .map(|(x, f)| {
                            let mut t = s.clone();
                            t.forked = true;
                            self.put(&mut t, i, &v, x, f);
                            t
                        })
                        .collect(),
                );
            }
            // No equation with one unknown is left: several at once.
            match self.system(&s.values, want) {
                Some(System { var: v, uses, roots, away, joined }) if !roots.is_empty() => {
                    return Next::More(
                        roots
                            .into_iter()
                            .map(|(x, formula)| {
                                let mut t = s.clone();
                                t.forked = true;
                                let mut needs = Vec::new();
                                for &i in &uses {
                                    self.equations[i].left.variables(&mut needs);
                                    self.equations[i].right.variables(&mut needs);
                                }
                                needs.retain(|n| s.values.contains_key(n));
                                t.steps.push(Step { uses: uses.clone(), var: v.clone(), formula, needs, away: away.clone(), joined: joined.clone() });
                                t.values.insert(v.clone(), x);
                                t
                            })
                            .collect(),
                    );
                }
                Some(y) if y.uses.is_empty() && !s.forked => return Next::Stuck(self.drops_out(&y.var)),
                Some(_) => return if s.forked { Next::Dead } else { Next::Stuck("no value fulfils all the equations with these givens; check the numbers and the signs".into()) },
                None => return Next::Stuck(self.missing(&s.values, want)),
            }
        }
    }

    fn put(&self, s: &mut State, i: usize, v: &str, x: f64, formula: Option<Expr>) {
        let e = &self.equations[i];
        let mut needs = Vec::new();
        e.left.variables(&mut needs);
        e.right.variables(&mut needs);
        needs.retain(|n| n != v);
        s.steps.push(Step { uses: vec![i], var: v.into(), formula, needs, away: Vec::new(), joined: None });
        s.values.insert(v.into(), x);
    }

    fn finish(&self, mut s: State) -> State {
        let mut rest = s.values.clone();
        s.sound = self.complete(&mut rest, 0);
        for (i, e) in self.equations.iter().enumerate() {
            if self.unknowns(e, &rest).is_empty() {
                let gap = self.gap(e, &rest).abs();
                if gap.is_finite() && gap > EXACT {
                    s.worst = s.worst.max(gap);
                    if gap > ROUNDED {
                        s.conflicts.push((i, gap));
                    }
                }
            }
        }
        s
    }

    /// Work out what else follows, to see that no other quantity becomes impossible,
    /// such as a time before the start.
    fn complete(&self, values: &mut Values, deep: usize) -> bool {
        loop {
            let before = values.len();
            for e in self.equations {
                let open = self.unknowns(e, values);
                let [v] = &open[..] else { continue };
                // Only what can be solved for; a search would take too long here.
                if isolate(&e.left, &e.right, v).is_empty() {
                    continue;
                }
                let roots = self.roots(e, v, values);
                match roots.len() {
                    0 if self.drops(e, v, values) => {}
                    0 => return false,
                    1 => {
                        values.insert(v.clone(), roots[0].0);
                    }
                    _ if deep < 3 => {
                        return roots.iter().any(|(x, _)| {
                            let mut with = values.clone();
                            with.insert(v.clone(), *x);
                            let fine = self.complete(&mut with, deep + 1) && self.equations.iter().all(|e| !self.unknowns(e, &with).is_empty() || self.gap(e, &with).abs() < ROUNDED);
                            if fine {
                                *values = with;
                            }
                            fine
                        });
                    }
                    _ => return true,
                }
            }
            if values.len() == before {
                return true;
            }
        }
    }

    /// Whether the equation holds for every value of `v`.
    fn drops(&self, e: &Equation, v: &str, values: &Values) -> bool {
        idle(&SAMPLES.map(|x| {
            let mut with = values.clone();
            with.insert(v.into(), x);
            self.gap(e, &with)
        }))
    }

    /// Try a value for one unknown, follow the other equations, and look where the last one fits.
    fn system(&self, values: &Values, want: &[String]) -> Option<System> {
        let mut open: Vec<String> = Vec::new();
        for e in self.equations {
            for v in self.unknowns(e, values) {
                if !open.contains(&v) {
                    open.push(v);
                }
            }
        }
        open.sort_by_key(|v| !want.contains(v));
        let mut plans: Vec<(String, Plan, usize)> = Vec::new();
        for z in &open {
            let mut known: Values = values.clone();
            known.insert(z.clone(), 1.0);
            let mut plan: Vec<(usize, String)> = Vec::new();
            let close = loop {
                let mut next = None;
                let mut end = None;
                for (i, e) in self.equations.iter().enumerate() {
                    if plan.iter().any(|(j, _)| *j == i) {
                        continue;
                    }
                    let free = self.unknowns(e, &known);
                    let touched = self.unknowns(e, values);
                    match &free[..] {
                        [] if !touched.is_empty() => end = end.or(Some(i)),
                        [v] if next.is_none() && e.left.count(v) + e.right.count(v) == 1 => next = Some((i, v.clone())),
                        _ => {}
                    }
                }
                if end.is_some() {
                    break end;
                }
                let Some((i, v)) = next else { break None };
                known.insert(v.clone(), 1.0);
                plan.push((i, v));
            };
            if let Some(last) = close {
                plans.push((z.clone(), trim(self, plan, last, values), last));
            }
        }
        plans.sort_by_key(|(z, p, _)| (p.len(), !want.contains(z)));
        let mut first = None;
        let mut free = false;
        for (z, plan, last) in plans.into_iter().take(6) {
            let var = self.var(&z);
            let chain: Vec<(&String, Var, Vec<Expr>)> = plan
                .iter()
                .map(|(i, v)| (v, self.var(v), isolate(&self.equations[*i].left, &self.equations[*i].right, v)))
                .collect();
            // A root on the way has two signs, an arcus sine two angles: each choice is a way of its own.
            let ways = chain.iter().map(|c| c.2.len().max(1)).product::<usize>().min(16);
            let along = |mut way: usize, x: f64| -> (f64, f64) {
                let mut with = values.clone();
                with.insert(z.clone(), x);
                let mut errors: Values = with.iter().map(|(k, x)| (k.clone(), f64::EPSILON * x.abs())).collect();
                for (v, var, formulas) in &chain {
                    let f = &formulas[way % formulas.len().max(1)];
                    way /= formulas.len().max(1);
                    let get = |n: &str| look(&with, n);
                    let (y, error) = f.bounded(&|n| (get(n), errors.get(n).copied().unwrap_or(0.0)));
                    let y = if y.abs() < 1e-13 * finite(f.size(&get)) { f.eval(&get) * 0.0 } else { y };
                    let y = if var.kind == Kind::Turn { turn(y) } else { y };
                    if !var.allows(y) {
                        return (f64::NAN, 0.0);
                    }
                    with.insert((*v).clone(), y);
                    errors.insert((*v).clone(), error);
                }
                let e = &self.equations[last];
                let get = |n: &str| (look(&with, n), errors.get(n).copied().unwrap_or(0.0));
                let ((l, d), (r, f)) = (e.left.bounded(&get), e.right.bounded(&get));
                let whole = [l.abs() + r.abs(), SMALL * e.left.size(&|n| look(&with, n)), SMALL * e.right.size(&|n| look(&with, n))].into_iter().filter(|x| x.is_finite()).fold(f64::MIN_POSITIVE, f64::max);
                ((l - r) / whole, (d + f) / whole)
            };
            // Zero where only rounding keeps the two sides apart.
            let certain = |way: usize, x: f64| {
                let (y, error) = along(way, x);
                if y.is_finite() && y.abs() <= 4.0 * error + 1e-14 { 0.0 } else { y }
            };
            // The way that fits best.
            let g = |x: f64| {
                let fits = (0..ways).map(|w| certain(w, x)).filter(|y| y.is_finite());
                fits.min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(f64::NAN)
            };
            let mut uses: Vec<usize> = plan.iter().map(|(i, _)| *i).collect();
            uses.push(last);
            uses.sort_unstable();
            // The equations say the same thing twice, or this quantity drops out of them.
            if empty(&g, &var) {
                free |= want.contains(&z);
                continue;
            }
            let (away, joined) = self.eliminate(&plan, last);
            let mut roots: Roots = Vec::new();
            if let Some((l, r)) = &joined {
                for f in isolate(l, r, &z).into_iter().filter(|f| f.text().len() < 120) {
                    let x = clean(f.eval(&|n| look(values, n)), &var);
                    if var.allows(x) && g(x).abs() < 1e-7 && !roots.iter().any(|(y, _)| close(*y, x)) {
                        roots.push((x, Some(f)));
                    }
                }
            }
            if roots.is_empty() {
                for w in 0..ways {
                    let h = |x: f64| along(w, x).0;
                    for x in search(&h, &var) {
                        // At the far ends of the range everything is small, which is no solution.
                        let real = x == 0.0 || [0.99, 1.01].iter().any(|f| certain(w, x * f).abs() > 1e-7);
                        if real && !roots.iter().any(|(y, _)| close(*y, x)) {
                            roots.push((x, None));
                        }
                    }
                }
            }
            if !roots.is_empty() {
                return Some(System { var: z, uses, roots, away, joined });
            }
            first = first.or(Some(System { var: z, uses, roots, away, joined }));
        }
        if free { Some(System { var: want[0].clone(), uses: Vec::new(), roots: Vec::new(), away: Vec::new(), joined: None }) } else { first }
    }

    /// Put the quantities of the plan one after another into the last equation.
    fn eliminate(&self, plan: &[(usize, String)], last: usize) -> (Vec<(String, Expr)>, Option<Sides>) {
        let mut away: Vec<(String, Expr)> = Vec::new();
        for (i, v) in plan {
            let e = &self.equations[*i];
            let mut formulas = isolate(&e.left, &e.right, v);
            // A root with a minus is no second way where the quantity cannot be negative.
            if matches!(self.var(v).kind, Kind::Positive | Kind::NotNegative) && formulas.len() == 2 && matches!(formulas[1], Expr::Neg(_)) {
                formulas.truncate(1);
            }
            let [f] = &formulas[..] else { return (Vec::new(), None) };
            let f = f.replace(&|n| away.iter().find(|(k, _)| k == n).map(|(_, f)| f.clone()));
            away.push((v.clone(), f));
        }
        let put = |n: &str| away.iter().find(|(k, _)| k == n).map(|(_, f)| f.clone());
        let e = &self.equations[last];
        let joined = (e.left.replace(&put), e.right.replace(&put));
        if joined.0.text().len() + joined.1.text().len() > 160 {
            return (Vec::new(), None);
        }
        (away, Some(joined))
    }

    fn drops_out(&self, v: &str) -> String {
        format!("with these givens {v} ({}) drops out of the equations: every value fits, so it cannot be found", self.var(v).en)
    }

    fn impossible(&self, i: usize, v: &str, values: &Values) -> String {
        let e = &self.equations[i];
        if self.drops(e, v, values) {
            return self.drops_out(v);
        }
        let var = self.var(v);
        // Say which value the formula gives if it is only the sign that does not fit.
        let x = isolate(&e.left, &e.right, v).iter().map(|f| f.eval(&|n| look(values, n))).find(|x| x.is_finite());
        let extra = match x {
            Some(x) => format!("; it gives {} = {}, which cannot be {}", v, super::expr::digits(x / var.scale.factor, 4), var.en),
            None => String::new(),
        };
        format!("with these givens {} = {} has no solution for {v}{extra}", e.left.text(), e.right.text())
    }

    fn missing(&self, values: &Values, want: &[String]) -> String {
        let asked: Vec<&String> = want.iter().filter(|w| !values.contains_key(*w)).collect();
        // One more given that would do.
        let mut open: Vec<String> = Vec::new();
        for e in self.equations {
            for v in self.unknowns(e, values) {
                if !open.contains(&v) && !want.contains(&v) {
                    open.push(v);
                }
            }
        }
        let helps: Vec<String> = open
            .into_iter()
            .filter(|v| self.reaches(values, v, want))
            .map(|v| {
                let en = self.var(&v).en;
                format!("{v} ({en})")
            })
            .collect();
        let name = asked.iter().map(|v| v.as_str()).collect::<Vec<_>>().join(", ");
        if helps.is_empty() {
            format!("the givens are not enough to find {name}")
        } else {
            format!("the givens are not enough to find {name}; one of these would do: {}", helps.join(", "))
        }
    }

    /// Whether `want` could be found if `extra` were given as well, going by the equations only.
    fn reaches(&self, values: &Values, extra: &str, want: &[String]) -> bool {
        let mut known = values.clone();
        known.insert(extra.into(), 1.0);
        loop {
            if want.iter().all(|w| known.contains_key(w)) {
                return true;
            }
            let n = known.len();
            for e in self.equations {
                if let [v] = &self.unknowns(e, &known)[..] {
                    known.insert(v.clone(), 1.0);
                }
            }
            if known.len() == n {
                return false;
            }
        }
    }
}

enum Next {
    Done(State),
    More(Vec<State>),
    Dead,
    Stuck(String),
}

/// Leave out the equations of a plan on which the last one does not depend.
fn trim(s: &Solver, plan: Vec<(usize, String)>, last: usize, values: &Values) -> Vec<(usize, String)> {
    let mut wanted = s.unknowns(&s.equations[last], values);
    let mut out: Vec<(usize, String)> = Vec::new();
    for (i, v) in plan.into_iter().rev() {
        if wanted.contains(&v) {
            wanted.extend(s.unknowns(&s.equations[i], values));
            out.push((i, v));
        }
    }
    out.reverse();
    out
}

/// Only the steps on which the answer rests.
fn needed(steps: &[Step], want: &[String]) -> Vec<Step> {
    let mut wanted: Vec<String> = want.to_vec();
    let mut out: Vec<Step> = Vec::new();
    for s in steps.iter().rev() {
        if wanted.contains(&s.var) {
            wanted.extend(s.needs.iter().cloned());
            out.push(s.clone());
        }
    }
    out.reverse();
    out
}

fn look(values: &Values, v: &str) -> f64 {
    if v == "pi" { PI } else { values.get(v).copied().unwrap_or(f64::NAN) }
}

fn finite(x: f64) -> f64 {
    if x.is_finite() { x } else { 0.0 }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-7 * a.abs().max(b.abs()) || (a - b).abs() < 1e-300
}

fn turn(x: f64) -> f64 {
    let y = (x + PI).rem_euclid(2.0 * PI) - PI;
    if y <= -PI + 1e-12 { y + 2.0 * PI } else { y }
}

/// Whether an equation fits at most places where it can be worked out.
fn idle(f: &[f64]) -> bool {
    let (fits, all) = f.iter().filter(|y| y.is_finite()).fold((0, 0), |(n, m), y| (n + usize::from(y.abs() < 1e-9), m + 1));
    10 * fits > 9 * all
}

/// Whether `g` is zero all over, so that it says nothing about the quantity.
fn empty(g: &dyn Fn(f64) -> f64, var: &Var) -> bool {
    let places: Vec<f64> = match var.kind {
        Kind::Quarter | Kind::Half | Kind::Lean | Kind::Turn => (1..40).flat_map(|i| [0.0787 * f64::from(i), -0.0787 * f64::from(i)]).filter(|x| var.allows(*x)).collect(),
        _ => (-60..=60).flat_map(|i| [1.3 * 10f64.powf(f64::from(i) / 3.0), -1.3 * 10f64.powf(f64::from(i) / 3.0)]).filter(|x| var.allows(*x)).collect(),
    };
    idle(&places.iter().map(|x| g(*x)).collect::<Vec<_>>())
}

/// Zero instead of the remainder of rounding, and whole numbers where only those make sense.
fn clean(x: f64, var: &Var) -> f64 {
    if var.whole && (x - x.round()).abs() < 1e-6 * x.abs().max(1.0) {
        return x.round();
    }
    match var.kind {
        Kind::Quarter | Kind::Half | Kind::Lean | Kind::Turn if x.abs() < 1e-14 => 0.0,
        _ => x,
    }
}

/// Every zero of `g` over the values that the quantity may have.
fn search(g: &dyn Fn(f64) -> f64, var: &Var) -> Vec<f64> {
    let mut places: Vec<f64> = Vec::new();
    let even = |places: &mut Vec<f64>, to: f64, n: usize| places.extend((0..=n).map(|i| to * i as f64 / n as f64));
    match var.kind {
        Kind::Quarter => even(&mut places, PI / 2.0, 720),
        Kind::Half => even(&mut places, PI, 1440),
        Kind::Turn | Kind::Lean => {
            let to = if var.kind == Kind::Turn { PI } else { PI / 2.0 };
            even(&mut places, to, 1440);
            places.extend((1..=1440).map(|i| -to * f64::from(i) / 1440.0));
            places.sort_by(f64::total_cmp);
        }
        _ => {
            const EACH: i32 = 24;
            let grid = (-40 * EACH..=40 * EACH).map(|i| 10f64.powf(f64::from(i) / f64::from(EACH)));
            if var.kind == Kind::Any {
                places.extend(grid.clone().rev().map(|x| -x));
            }
            if var.kind != Kind::Positive {
                places.push(0.0);
            }
            places.extend(grid);
        }
    }
    let f: Vec<f64> = places.iter().map(|&x| g(x)).collect();
    // If it fits nearly everywhere, the quantity drops out and cannot be found.
    if idle(&f) {
        return Vec::new();
    }
    let mut out: Vec<f64> = Vec::new();
    let mut add = |x: f64| {
        let x = clean(x, var);
        // At a pole the sign changes as well.
        let smooth = x == 0.0 || [1.0 - 1e-9, 1.0 + 1e-9].iter().any(|f| g(x * f).abs() < 1e-2);
        if smooth && g(x).abs() < 1e-7 && var.allows(x) && !out.iter().any(|y| close(*y, x)) {
            out.push(x);
        }
    };
    for k in 0..places.len() {
        if places[k] == 0.0 && f[k].abs() < 1e-8 {
            add(0.0);
            continue;
        }
        if f[k] == 0.0 {
            // Level at zero where the quantity does not matter is no solution.
            let level = k > 0 && k + 1 < f.len() && f[k - 1] == 0.0 && f[k + 1] == 0.0;
            if !level {
                add(places[k]);
            }
            continue;
        }
        if k + 1 < places.len() && f[k] * f[k + 1] < 0.0 && f[k].abs().max(f[k + 1].abs()) > 1e-9 {
            let (mut a, mut b, fa) = (places[k], places[k + 1], f[k]);
            for _ in 0..200 {
                let m = a + (b - a) / 2.0;
                if m == a || m == b {
                    break;
                }
                let fm = g(m);
                if fm == 0.0 {
                    a = m;
                    b = m;
                    break;
                }
                if (fm < 0.0) == (fa < 0.0) { a = m } else { b = m }
            }
            add(if g(a).abs() < g(b).abs() { a } else { b });
        } else if k > 0 && k + 1 < places.len() && f[k].abs() < f[k - 1].abs() && f[k].abs() < f[k + 1].abs() && f[k].abs() < 0.05 {
            // The curve may touch zero.
            let (mut a, mut b) = (places[k - 1], places[k + 1]);
            for _ in 0..120 {
                let (m, n) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
                if g(m).abs() < g(n).abs() { b = n } else { a = m }
            }
            let x = a + (b - a) / 2.0;
            if g(x).abs() < 1e-9 {
                add(x);
            }
        }
    }
    out
}
