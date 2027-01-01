//! Solves `M x' = f(x, t)` with a singular M: Radau IIA of order 5, whose last stage satisfies
//! the algebraic laws exactly (Hairer and Wanner, Solving Ordinary Differential Equations II).

use super::net::{Laws, Net, Store};

const S6: f64 = 2.449_489_742_783_178;
pub const NODES: [f64; 3] = [(4.0 - S6) / 10.0, (4.0 + S6) / 10.0, 1.0];
pub const WEIGHTS: [f64; 3] = [(16.0 - S6) / 36.0, (16.0 + S6) / 36.0, 1.0 / 9.0];
const A: [[f64; 3]; 3] = [
    [(88.0 - 7.0 * S6) / 360.0, (296.0 - 169.0 * S6) / 1800.0, (-2.0 + 3.0 * S6) / 225.0],
    [(296.0 + 169.0 * S6) / 1800.0, (88.0 + 7.0 * S6) / 360.0, (-2.0 - 3.0 * S6) / 225.0],
    [(16.0 - S6) / 36.0, (16.0 + S6) / 36.0, 1.0 / 9.0],
];
/// The real eigenvalue of the inverse of A, and the weights of the error estimate.
const REAL: f64 = 3.637_834_252_744_496;
const E: [f64; 3] = [-(13.0 + 7.0 * S6) / 3.0, (-13.0 + 7.0 * S6) / 3.0, -1.0 / 3.0];

/// A matrix split into triangles, its rows scaled.
#[derive(Clone)]
struct Split {
    n: usize,
    m: Vec<f64>,
    order: Vec<usize>,
    scale: Vec<f64>,
}

impl Split {
    /// None if the matrix is singular to working accuracy.
    fn new(mut m: Vec<f64>, n: usize) -> Option<Split> {
        let mut scale = vec![0.0; n];
        for (i, s) in scale.iter_mut().enumerate() {
            let row = &mut m[i * n..(i + 1) * n];
            let most = row.iter().fold(0.0f64, |a, x| a.max(x.abs()));
            if !(most > 0.0 && most.is_finite()) {
                return None;
            }
            *s = 1.0 / most;
            row.iter_mut().for_each(|x| *x *= *s);
        }
        let mut order: Vec<usize> = (0..n).collect();
        for k in 0..n {
            let p = (k..n).max_by(|a, b| m[a * n + k].abs().total_cmp(&m[b * n + k].abs()))?;
            if m[p * n + k].abs() < 1e-14 {
                return None;
            }
            if p != k {
                order.swap(p, k);
                for j in 0..n {
                    m.swap(p * n + j, k * n + j);
                }
            }
            let (top, rest) = m.split_at_mut((k + 1) * n);
            let pivot = &top[k * n..];
            for row in rest.chunks_exact_mut(n) {
                if row[k] != 0.0 {
                    let f = row[k] / pivot[k];
                    row[k] = f;
                    for (x, p) in row[k + 1..].iter_mut().zip(&pivot[k + 1..]) {
                        *x -= f * p;
                    }
                }
            }
        }
        Some(Split { n, m, order, scale })
    }

    fn solve(&self, b: &[f64]) -> Vec<f64> {
        let n = self.n;
        let mut x: Vec<f64> = self.order.iter().map(|i| b[*i] * self.scale[*i]).collect();
        for i in 1..n {
            x[i] -= (0..i).map(|j| self.m[i * n + j] * x[j]).sum::<f64>();
        }
        for i in (0..n).rev() {
            let s: f64 = (i + 1..n).map(|j| self.m[i * n + j] * x[j]).sum();
            x[i] = (x[i] - s) / self.m[i * n + i];
        }
        x
    }
}

/// An accepted or refused step.
pub struct Step {
    pub t0: f64,
    pub h: f64,
    pub x0: Vec<f64>,
    /// State at the three stages; the last one ends the step.
    pub stages: [Vec<f64>; 3],
    /// Relative to the tolerance.
    pub error: f64,
}

impl Step {
    pub fn end(&self) -> &[f64] {
        &self.stages[2]
    }

    /// The state at the share `s` of the step, on the curve through its four known points.
    pub fn at(&self, s: f64) -> Vec<f64> {
        let c = [0.0, NODES[0], NODES[1], NODES[2]];
        let w: Vec<f64> = (0..4)
            .map(|i| (0..4).filter(|j| *j != i).map(|j| (s - c[j]) / (c[i] - c[j])).product())
            .collect();
        (0..self.x0.len())
            .map(|k| w[0] * self.x0[k] + w[1] * self.stages[0][k] + w[2] * self.stages[1][k] + w[3] * self.stages[2][k])
            .collect()
    }
}

#[derive(Debug, PartialEq)]
pub enum Failure {
    /// The laws contradict each other or leave something open.
    Singular,
    /// No solution was found from here; a shorter step may find it.
    Lost,
}

pub struct Solver {
    inverse: [[f64; 3]; 3],
    mass: Vec<(usize, usize, f64)>,
    stores: Vec<Store>,
    junctions: Vec<(usize, f64, f64)>,
    filaments: Vec<usize>,
    linear: bool,
    pub tolerance: f64,
    /// Greatest value of every store so far, and of voltages and currents.
    size: Vec<f64>,
    /// Kept between steps of equal length as long as nothing changes.
    kept: Option<(f64, Split, Split)>,
    laws: Laws,
    pub evaluations: usize,
}

impl Solver {
    pub fn new(net: &Net, rtol: f64, span: f64) -> Solver {
        let stores = net.stores(span);
        Solver {
            inverse: inverse(A),
            mass: net.mass(),
            junctions: net.junctions(),
            filaments: net.filaments(),
            linear: net.linear(),
            // The estimate belongs to a method of order 3.
            tolerance: 0.1 * rtol.powf(2.0 / 3.0),
            size: stores.iter().map(|s| s.floor).collect(),
            stores,
            kept: None,
            laws: Laws::new(net.n),
            evaluations: 0,
        }
    }

    /// To be called when the circuit has changed.
    pub fn forget(&mut self) {
        self.kept = None;
    }

    pub fn held_by(&self, x: &[f64]) -> Vec<f64> {
        let mut m = vec![0.0; x.len()];
        for (r, c, v) in &self.mass {
            m[*r] += v * x[*c];
        }
        m
    }

    fn law(&mut self, net: &Net, x: &[f64], t: f64, inside: f64) {
        self.evaluations += 1;
        net.laws(x, t, inside, &mut self.laws);
    }

    /// Junctions are let forward a little at a time; true if one was held back.
    fn limit(&self, old: &[f64], new: &mut [f64]) -> bool {
        let mut held = false;
        for k in &self.filaments {
            let (low, high) = (old[*k] / 2.0, old[*k] * 2.0);
            if new[*k] < low || new[*k] > high {
                new[*k] = new[*k].clamp(low, high);
                held = true;
            }
        }
        for (k, nvt, breakdown) in &self.junctions {
            let mut one = |old: f64, new: &mut f64, zero: f64| {
                // From here on the exponential is steeper than any step can follow.
                let (o, n) = (old - zero, *new - zero);
                if n > 0.0 && (n - o).abs() > 2.0 * nvt {
                    let by = if o > 0.0 {
                        let arg = 1.0 + (n - o) / nvt;
                        if arg > 0.0 { o + nvt * arg.ln() } else { o / 2.0 }
                    } else {
                        nvt * (n / nvt).max(1.0).ln().max(0.5)
                    };
                    if (by - n).abs() > 1e-3 * nvt {
                        *new = by + zero;
                        held = true;
                    }
                }
            };
            one(old[*k], &mut new[*k], 0.3);
            if breakdown.is_finite() {
                let mut mirrored = -new[*k];
                one(-old[*k], &mut mirrored, *breakdown);
                new[*k] = -mirrored;
            }
        }
        held
    }

    /// One implicit Euler step from what the stores hold. Over a vanishing time this is the jump
    /// that conserves charge and flux.
    pub fn euler(&mut self, net: &Net, hold: &[f64], guess: &[f64], h: f64, t: f64, inside: f64) -> Result<Vec<f64>, Failure> {
        let n = net.n;
        let mut x = guess.to_vec();
        let mut before = f64::INFINITY;
        for round in 0..400 {
            self.law(net, &x, t, inside);
            let mut m: Vec<f64> = self.laws.j.iter().map(|j| -j).collect();
            let mut r = self.laws.f.clone();
            for (row, c, v) in &self.mass {
                m[row * n + c] += v / h;
                r[*row] -= v * x[*c] / h;
            }
            for (r, hold) in r.iter_mut().zip(hold) {
                *r += hold / h;
            }
            let d = Split::new(m, n).ok_or(Failure::Singular)?.solve(&r);
            let mut new: Vec<f64> = x.iter().zip(&d).map(|(x, d)| x + d).collect();
            if new.iter().any(|x| !x.is_finite()) {
                return Err(Failure::Lost);
            }
            let held = self.limit(&x, &mut new);
            // Late and still restless: go half the way.
            if round > 60 {
                new.iter_mut().zip(&x).for_each(|(n, x)| *n = (*n + x) / 2.0);
            }
            let change = difference(net, &x, &new);
            x = new;
            if !held && (change < 1e-13 || (change < 1e-6 && change >= before)) {
                return Ok(x);
            }
            if self.linear && round > 1 {
                return Ok(x);
            }
            before = change;
        }
        if before < 1e-5 { Ok(x) } else { Err(Failure::Lost) }
    }

    /// One step of length `h` from `x0`.
    pub fn step(&mut self, net: &Net, x0: &[f64], t: f64, h: f64, last: Option<&Step>) -> Result<Step, Failure> {
        let (n, inside) = (net.n, t + h / 2.0);
        let mut stages: [Vec<f64>; 3] = match last {
            // The curve of the last step, drawn on, is a good first guess.
            Some(l) if (l.t0 + l.h - t).abs() < 1e-9 * h && h <= 3.0 * l.h => {
                let shift = l.end().iter().zip(x0).map(|(e, x)| x - e).collect::<Vec<_>>();
                NODES.map(|c| l.at(1.0 + c * h / l.h).iter().zip(&shift).map(|(x, s)| x + s).collect())
            }
            _ => [x0.to_vec(), x0.to_vec(), x0.to_vec()],
        };
        let reuse = self.linear && self.kept.as_ref().is_some_and(|k| (k.0 / h - 1.0).abs() < 1e-12);
        let big = 3 * n;
        let mut before = f64::INFINITY;
        let mut done = false;
        for round in 0..30 {
            let mut r = vec![0.0; big];
            let mut m = if reuse || (self.linear && round > 0) { Vec::new() } else { vec![0.0; big * big] };
            for i in 0..3 {
                self.law(net, &stages[i], t + NODES[i] * h, inside);
                r[i * n..(i + 1) * n].copy_from_slice(&self.laws.f);
                if !m.is_empty() {
                    for row in 0..n {
                        let at = (i * n + row) * big + i * n;
                        for (m, j) in m[at..at + n].iter_mut().zip(&self.laws.j[row * n..]) {
                            *m = -j;
                        }
                    }
                }
                for j in 0..3 {
                    let w = self.inverse[i][j] / h;
                    for (row, c, v) in &self.mass {
                        r[i * n + row] -= w * v * (stages[j][*c] - x0[*c]);
                        if !m.is_empty() {
                            m[(i * n + row) * big + j * n + c] += w * v;
                        }
                    }
                }
            }
            if !m.is_empty() {
                let all = Split::new(m, big).ok_or(Failure::Singular)?;
                if self.kept.as_ref().is_none_or(|k| round == 0 || k.0 != h) {
                    // For the error estimate the slopes at the start will do.
                    self.law(net, x0, t, inside);
                    let mut one: Vec<f64> = self.laws.j.iter().map(|j| -j).collect();
                    for (row, c, v) in &self.mass {
                        one[row * n + c] += REAL / h * v;
                    }
                    self.kept = Some((h, all, Split::new(one, n).ok_or(Failure::Singular)?));
                } else if let Some(k) = &mut self.kept {
                    k.1 = all;
                }
            }
            let Some((_, all, _)) = &self.kept else { return Err(Failure::Singular) };
            let d = all.solve(&r);
            let (mut change, mut held) = (0.0f64, false);
            for i in 0..3 {
                let mut new: Vec<f64> = stages[i].iter().zip(&d[i * n..]).map(|(x, d)| x + d).collect();
                if new.iter().any(|x| !x.is_finite()) {
                    return Err(Failure::Lost);
                }
                held |= self.limit(&stages[i], &mut new);
                change = change.max(difference(net, &stages[i], &new));
                stages[i] = new;
            }
            // A straight law is met at once; the second round removes rounding.
            if (self.linear && round > 0) || (!held && (change < 1e-12 || (change < 1e-6 && change >= before))) {
                done = true;
                break;
            }
            before = change;
        }
        if !done && before > 1e-6 {
            return Err(Failure::Lost);
        }
        self.law(net, x0, t, inside);
        let mut r = self.laws.f.clone();
        for (row, c, v) in &self.mass {
            r[*row] += (0..3).map(|i| E[i] * (stages[i][*c] - x0[*c])).sum::<f64>() * v / h;
        }
        // Algebraic laws hold at both ends and say nothing about the error.
        for (row, r) in r.iter_mut().enumerate() {
            if !self.mass.iter().any(|e| e.0 == row) {
                *r = 0.0;
            }
        }
        let e = self.kept.as_ref().expect("set above").2.solve(&r);
        let mut error = 0.0f64;
        for (s, size) in self.stores.iter().zip(&self.size) {
            let sum = |x: &[f64]| s.sum.iter().map(|(k, w)| w * x[*k]).sum::<f64>().abs();
            let most = size.max(sum(x0)).max(sum(&stages[2]));
            if most > 0.0 {
                error = error.max(sum(&e) / (self.tolerance * most));
            }
        }
        Ok(Step { t0: t, h, x0: x0.to_vec(), stages, error })
    }

    /// Remember how large the stores have been.
    pub fn accept(&mut self, x: &[f64]) {
        for (s, size) in self.stores.iter().zip(&mut self.size) {
            *size = size.max(s.sum.iter().map(|(k, w)| w * x[*k]).sum::<f64>().abs());
        }
    }
}

/// Largest change of a voltage or current, relative to the largest of its sort.
fn difference(net: &Net, a: &[f64], b: &[f64]) -> f64 {
    let nodes = net.nodes.len();
    let part = |r: std::ops::Range<usize>| {
        let most = b[r.clone()].iter().fold(1e-12f64, |m, x| m.max(x.abs()));
        r.map(|i| (a[i] - b[i]).abs()).fold(0.0, f64::max) / most
    };
    part(0..nodes).max(part(nodes..a.len()))
}

fn inverse(a: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let c = |i: usize, j: usize| {
        let (p, q) = ((i + 1) % 3, (i + 2) % 3);
        let (r, s) = ((j + 1) % 3, (j + 2) % 3);
        a[p][r] * a[q][s] - a[p][s] * a[q][r]
    };
    let det: f64 = (0..3).map(|j| a[0][j] * c(0, j)).sum();
    std::array::from_fn(|i| std::array::from_fn(|j| c(j, i) / det))
}
