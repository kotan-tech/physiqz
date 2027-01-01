//! Integrators for y' = f(t, y): adaptive Dormand-Prince 5(4) with dense output, classical RK4,
//! the implicit Radau IIA 5 for stiff equations, and the symplectic velocity-Verlet and Yoshida-4 schemes.

use super::error::{err, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    #[default]
    Dopri5,
    Rk4,
    Verlet,
    Yoshida4,
    /// Implicit, for stiff equations: fast decay beside slow motion.
    Radau,
}

impl Method {
    pub fn adaptive(self) -> bool {
        matches!(self, Method::Dopri5 | Method::Radau)
    }
    /// Needs y = [positions, velocities] and forces that do not depend on velocity.
    pub fn symplectic(self) -> bool {
        matches!(self, Method::Verlet | Method::Yoshida4)
    }
}

pub type Rhs<'a> = dyn Fn(f64, &[f64], &mut [f64]) + 'a;

/// One accepted step with an interpolant over it.
pub struct Segment {
    pub t0: f64,
    pub h: f64,
    pub y1: Vec<f64>,
    pub f1: Vec<f64>,
    r: [Vec<f64>; 5],
}

impl Segment {
    fn new(t0: f64, h: f64, y0: &[f64], f0: &[f64], y1: Vec<f64>, f1: Vec<f64>, r5: Vec<f64>) -> Self {
        let n = y0.len();
        let diff: Vec<f64> = (0..n).map(|i| y1[i] - y0[i]).collect();
        let bspl: Vec<f64> = (0..n).map(|i| h * f0[i] - diff[i]).collect();
        let r4 = (0..n).map(|i| diff[i] - h * f1[i] - bspl[i]).collect();
        Segment { t0, h, y1, f1, r: [y0.to_vec(), diff, bspl, r4, r5] }
    }

    /// State at the fraction `x` (0..=1) of the step.
    pub fn at(&self, x: f64) -> Vec<f64> {
        if x >= 1.0 {
            return self.y1.clone();
        }
        let z = 1.0 - x;
        let [a, b, c, d, e] = &self.r;
        (0..a.len())
            .map(|i| a[i] + x * (b[i] + z * (c[i] + x * (d[i] + z * e[i]))))
            .collect()
    }
}

const C: [f64; 6] = [0.2, 0.3, 0.8, 8.0 / 9.0, 1.0, 1.0];
const A: [[f64; 6]; 6] = [
    [0.2, 0.0, 0.0, 0.0, 0.0, 0.0],
    [3.0 / 40.0, 9.0 / 40.0, 0.0, 0.0, 0.0, 0.0],
    [44.0 / 45.0, -56.0 / 15.0, 32.0 / 9.0, 0.0, 0.0, 0.0],
    [19372.0 / 6561.0, -25360.0 / 2187.0, 64448.0 / 6561.0, -212.0 / 729.0, 0.0, 0.0],
    [9017.0 / 3168.0, -355.0 / 33.0, 46732.0 / 5247.0, 49.0 / 176.0, -5103.0 / 18656.0, 0.0],
    [35.0 / 384.0, 0.0, 500.0 / 1113.0, 125.0 / 192.0, -2187.0 / 6784.0, 11.0 / 84.0],
];
const ERR: [f64; 7] = [
    71.0 / 57600.0,
    0.0,
    -71.0 / 16695.0,
    71.0 / 1920.0,
    -17253.0 / 339200.0,
    22.0 / 525.0,
    -1.0 / 40.0,
];
const DENSE: [f64; 7] = [
    -12715105075.0 / 11282082432.0,
    0.0,
    87487479700.0 / 32700410799.0,
    -10690763975.0 / 1880347072.0,
    701980252875.0 / 199316789632.0,
    -1453857185.0 / 822651844.0,
    69997945.0 / 29380423.0,
];

pub struct Stepper {
    pub method: Method,
    pub rtol: f64,
    /// Next step for the adaptive method.
    pub h: f64,
    pub h_max: f64,
    /// Largest magnitude of each component so far; the error is measured against it, so the
    /// tolerance means the same thing for an atom and for a planet.
    scale: Vec<f64>,
    pub steps: usize,
    pub rejected: usize,
    pub evaluations: usize,
}

impl Stepper {
    pub fn new(method: Method, rtol: f64, duration: f64, y0: &[f64]) -> Self {
        Stepper {
            method,
            rtol,
            h: duration * 1e-4,
            h_max: duration / 20.0,
            scale: y0.iter().map(|v| v.abs()).collect(),
            steps: 0,
            rejected: 0,
            evaluations: 0,
        }
    }

    /// Smallest scale of each component, for those that start at zero.
    pub fn at_least(&mut self, floor: &[f64]) {
        for (s, f) in self.scale.iter_mut().zip(floor) {
            *s = s.max(*f);
        }
    }

    pub fn eval(&mut self, f: &Rhs, t: f64, y: &[f64]) -> Vec<f64> {
        self.evaluations += 1;
        let mut dy = vec![0.0; y.len()];
        f(t, y, &mut dy);
        dy
    }

    /// Advance by at most `limit` (adaptive) or by exactly `limit` (fixed-step methods).
    pub fn step(&mut self, f: &Rhs, t: f64, y: &[f64], f0: &[f64], limit: f64) -> Result<Segment> {
        let seg = match self.method {
            Method::Dopri5 => self.dopri5(f, t, y, f0, limit)?,
            Method::Radau => self.radau(f, t, y, f0, limit)?,
            Method::Rk4 => self.rk4(f, t, y, f0, limit),
            Method::Verlet => self.symplectic(f, t, y, f0, limit, &[1.0]),
            Method::Yoshida4 => {
                let w = 1.0 / (2.0 - 2f64.cbrt());
                self.symplectic(f, t, y, f0, limit, &[w, 1.0 - 2.0 * w, w])
            }
        };
        if seg.y1.iter().any(|v| !v.is_finite()) {
            return err(format!("the solution is no longer finite at t = {t:.6e} s"));
        }
        for (s, v) in self.scale.iter_mut().zip(&seg.y1) {
            *s = s.max(v.abs());
        }
        self.steps += 1;
        Ok(seg)
    }

    fn dopri5(&mut self, f: &Rhs, t: f64, y: &[f64], f0: &[f64], limit: f64) -> Result<Segment> {
        let n = y.len();
        loop {
            let wanted = self.h.min(self.h_max);
            let h = wanted.min(limit);
            if h <= 1e-15 * t.abs().max(1e-300) {
                return err(format!("the step size became too small at t = {t:.6e} s"));
            }
            let mut k = vec![f0.to_vec()];
            let mut y1 = Vec::new();
            for (row, c) in A.iter().zip(C) {
                y1 = (0..n)
                    .map(|i| y[i] + h * k.iter().zip(row).map(|(kj, a)| a * kj[i]).sum::<f64>())
                    .collect::<Vec<f64>>();
                k.push(self.eval(f, t + c * h, &y1));
            }
            let combine = |w: &[f64; 7], i: usize| -> f64 {
                h * k.iter().zip(w).map(|(kj, a)| a * kj[i]).sum::<f64>()
            };
            let mut sum = 0.0;
            for i in 0..n {
                let scale = self.scale[i].max(y1[i].abs()) * self.rtol + 1e-300;
                sum += (combine(&ERR, i) / scale).powi(2);
            }
            let error = (sum / n as f64).sqrt();
            if error <= 1.0 {
                let factor = if error == 0.0 { 5.0 } else { (0.9 * error.powf(-0.2)).clamp(0.2, 5.0) };
                // A step shortened only to land on `limit` must not shrink the next one.
                self.h = if h < wanted { wanted.max(h * factor) } else { h * factor };
                let r5 = (0..n).map(|i| combine(&DENSE, i)).collect();
                let f1 = k.pop().expect("seven stages");
                return Ok(Segment::new(t, h, y, f0, y1, f1, r5));
            }
            self.rejected += 1;
            self.h = h * if error.is_finite() { (0.9 * error.powf(-0.2)).clamp(0.2, 0.9) } else { 0.2 };
        }
    }

    /// Three-stage Radau IIA (E. Hairer, G. Wanner, Solving Ordinary Differential Equations II,
    /// sec. IV.8), with a full Newton iteration on all stages.
    fn radau(&mut self, f: &Rhs, t: f64, y: &[f64], f0: &[f64], limit: f64) -> Result<Segment> {
        let n = y.len();
        let s6 = 6f64.sqrt();
        let c = [(4.0 - s6) / 10.0, (4.0 + s6) / 10.0, 1.0];
        let a = [
            [(88.0 - 7.0 * s6) / 360.0, (296.0 - 169.0 * s6) / 1800.0, (-2.0 + 3.0 * s6) / 225.0],
            [(296.0 + 169.0 * s6) / 1800.0, (88.0 + 7.0 * s6) / 360.0, (-2.0 - 3.0 * s6) / 225.0],
            [(16.0 - s6) / 36.0, (16.0 + s6) / 36.0, 1.0 / 9.0],
        ];
        let e = [(-13.0 - 7.0 * s6) / 3.0, (-13.0 + 7.0 * s6) / 3.0, -1.0 / 3.0];
        let real = 3.0 + 3f64.powf(2.0 / 3.0) - 3f64.cbrt();
        // Jacobian by differences, one column for each component.
        let mut jac = vec![vec![0.0; n]; n];
        for k in 0..n {
            let d = 1e-7 * self.scale[k].max(y[k].abs()).max(1e-10);
            let mut z = y.to_vec();
            z[k] += d;
            let d = z[k] - y[k];
            for (row, (p, q)) in jac.iter_mut().zip(self.eval(f, t, &z).iter().zip(f0)) {
                row[k] = (p - q) / d;
            }
        }
        loop {
            let wanted = self.h.min(self.h_max);
            let h = wanted.min(limit);
            if h <= 1e-15 * t.abs().max(1e-300) {
                return err(format!("the step size became too small at t = {t:.6e} s"));
            }
            let scale: Vec<f64> = (0..n).map(|i| self.scale[i].max(y[i].abs()) * self.rtol + 1e-300).collect();
            let size = |v: &[f64]| (v.iter().zip(scale.iter().cycle()).map(|(v, s)| (v / s).powi(2)).sum::<f64>() / v.len() as f64).sqrt();
            // (1 - h A x J) dz = -(z - h A f(y + z))
            let m: Vec<Vec<f64>> = (0..3 * n)
                .map(|r| {
                    (0..3 * n)
                        .map(|k| f64::from(u8::from(r == k)) - h * a[r / n][k / n] * jac[r % n][k % n])
                        .collect()
                })
                .collect();
            let (Some(stages), Some(outer)) = (
                Lu::new(m),
                Lu::new((0..n).map(|r| (0..n).map(|k| if r == k { real / h } else { 0.0 } - jac[r][k]).collect()).collect()),
            ) else {
                self.rejected += 1;
                self.h = h * 0.5;
                continue;
            };
            let mut z = vec![0.0; 3 * n];
            let (mut before, mut done) = (f64::INFINITY, false);
            for _ in 0..12 {
                let k: Vec<Vec<f64>> = (0..3)
                    .map(|s| {
                        let at: Vec<f64> = (0..n).map(|i| y[i] + z[s * n + i]).collect();
                        self.eval(f, t + c[s] * h, &at)
                    })
                    .collect();
                let rest = (0..3 * n).map(|r| h * (0..3).map(|s| a[r / n][s] * k[s][r % n]).sum::<f64>() - z[r]).collect();
                let d = stages.solve(rest);
                let change = size(&d);
                for (z, d) in z.iter_mut().zip(&d) {
                    *z += d;
                }
                if !change.is_finite() || change > 2.0 * before {
                    break;
                }
                if change < 1e-3 {
                    done = true;
                    break;
                }
                before = change;
            }
            if !done {
                self.rejected += 1;
                self.h = h * 0.4;
                continue;
            }
            let ze: Vec<f64> = (0..n).map(|i| (0..3).map(|s| e[s] * z[s * n + i]).sum::<f64>() / h).collect();
            let y1: Vec<f64> = (0..n).map(|i| y[i] + z[2 * n + i]).collect();
            let mut d = outer.solve(f0.iter().zip(&ze).map(|(f, z)| f + z).collect());
            let mut error = size(&d);
            if error > 1.0 {
                // The first estimate is too great for very stiff parts.
                let at: Vec<f64> = y.iter().zip(&d).map(|(y, d)| y + d).collect();
                let f1 = self.eval(f, t, &at);
                d = outer.solve(f1.iter().zip(&ze).map(|(f, z)| f + z).collect());
                error = size(&d);
            }
            let factor = if error == 0.0 { 8.0 } else { 0.9 * error.powf(-0.25) };
            if error <= 1.0 {
                let factor = factor.clamp(0.2, 8.0);
                self.h = if h < wanted { wanted.max(h * factor) } else { h * factor };
                let f1 = self.eval(f, t + h, &y1);
                return Ok(Segment::new(t, h, y, f0, y1, f1, vec![0.0; n]));
            }
            self.rejected += 1;
            self.h = h * if error.is_finite() { factor.clamp(0.2, 0.9) } else { 0.2 };
        }
    }

    fn rk4(&mut self, f: &Rhs, t: f64, y: &[f64], k1: &[f64], h: f64) -> Segment {
        let shift = |k: &[f64], s: f64| y.iter().zip(k).map(|(a, b)| a + s * b).collect::<Vec<_>>();
        let k2 = self.eval(f, t + h / 2.0, &shift(k1, h / 2.0));
        let k3 = self.eval(f, t + h / 2.0, &shift(&k2, h / 2.0));
        let k4 = self.eval(f, t + h, &shift(&k3, h));
        let y1: Vec<f64> = (0..y.len())
            .map(|i| y[i] + h / 6.0 * (k1[i] + 2.0 * (k2[i] + k3[i]) + k4[i]))
            .collect();
        let f1 = self.eval(f, t + h, &y1);
        Segment::new(t, h, y, k1, y1, f1, vec![0.0; y.len()])
    }

    fn symplectic(&mut self, f: &Rhs, t: f64, y: &[f64], f0: &[f64], h: f64, w: &[f64]) -> Segment {
        let half = y.len() / 2;
        let (mut time, mut z, mut dz) = (t, y.to_vec(), f0.to_vec());
        for part in w {
            let dt = part * h;
            for i in half..z.len() {
                z[i] += dt / 2.0 * dz[i];
            }
            for i in 0..half {
                z[i] += dt * z[i + half];
            }
            time += dt;
            dz = self.eval(f, time, &z);
            for i in half..z.len() {
                z[i] += dt / 2.0 * dz[i];
            }
        }
        dz[..half].copy_from_slice(&z[half..]);
        Segment::new(t, h, y, f0, z, dz, vec![0.0; y.len()])
    }
}

/// LU decomposition with row exchanges.
struct Lu {
    m: Vec<Vec<f64>>,
    order: Vec<usize>,
}

impl Lu {
    fn new(mut m: Vec<Vec<f64>>) -> Option<Lu> {
        let n = m.len();
        let mut order: Vec<usize> = (0..n).collect();
        for c in 0..n {
            let p = (c..n).max_by(|i, j| m[*i][c].abs().total_cmp(&m[*j][c].abs()))?;
            m.swap(c, p);
            order.swap(c, p);
            if m[c][c] == 0.0 || !m[c][c].is_finite() {
                return None;
            }
            let (head, tail) = m.split_at_mut(c + 1);
            for row in tail {
                let k = row[c] / head[c][c];
                row[c] = k;
                if k != 0.0 {
                    for j in c + 1..n {
                        row[j] -= k * head[c][j];
                    }
                }
            }
        }
        Some(Lu { m, order })
    }

    fn solve(&self, b: Vec<f64>) -> Vec<f64> {
        let n = b.len();
        let mut x: Vec<f64> = self.order.iter().map(|i| b[*i]).collect();
        for i in 0..n {
            x[i] -= (0..i).map(|j| self.m[i][j] * x[j]).sum::<f64>();
        }
        for i in (0..n).rev() {
            x[i] = (x[i] - (i + 1..n).map(|j| self.m[i][j] * x[j]).sum::<f64>()) / self.m[i][i];
        }
        x
    }
}
