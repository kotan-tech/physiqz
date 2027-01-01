use super::mean_interval;
use crate::core::model::*;
use std::f64::consts::PI;

pub struct Oscillator;

static INFO: Info = Info {
    id: "mechanics.oscillator",
    title: "Damped, driven harmonic oscillator",
    equations: &["m x'' + c x' + k x = F cos(w t)"],
    assumptions: &["a linear spring and damping proportional to velocity"],
    references: &["J. R. Taylor, Classical Mechanics (2005), ch. 5"],
    params: &[
        Param { name: "mass", default: "1 kg", range: Range::Positive, doc: "mass" },
        Param { name: "stiffness", default: "10 N/m", range: Range::Positive, doc: "spring constant k" },
        Param { name: "damping", default: "0 kg/s", range: Range::NonNegative, doc: "damping constant c" },
        Param { name: "force", default: "0 N", range: Range::Any, doc: "amplitude of the driving force F" },
        Param { name: "drive_frequency", default: "1 rad/s", range: Range::NonNegative, doc: "angular frequency of the driving force" },
        Param { name: "position", default: "0.1 m", range: Range::Any, doc: "initial displacement" },
        Param { name: "velocity", default: "0 m/s", range: Range::Any, doc: "initial velocity" },
    ],
    states: &[Field("x", "m", "displacement"), Field("v", "m/s", "velocity")],
    derived: &[
        Field("kinetic", "J", "kinetic energy"),
        Field("potential", "J", "energy of the spring"),
    ],
    renamed: &[],
    cases: &[
        Case { name: "undamped", set: &[], tolerance: 1e-6 },
        Case { name: "underdamped", set: &[("damping", "0.5 kg/s")], tolerance: 1e-6 },
        Case { name: "critically damped", set: &[("damping", "4 kg/s"), ("stiffness", "4 N/m")], tolerance: 1e-6 },
        Case { name: "overdamped", set: &[("damping", "50 kg/s")], tolerance: 1e-6 },
        Case { name: "driven", set: &[("damping", "0.5 kg/s"), ("force", "2 N"), ("drive_frequency", "3 rad/s")], tolerance: 1e-6 },
        Case { name: "resonance without damping", set: &[("stiffness", "9 N/m"), ("force", "1 N"), ("drive_frequency", "3 rad/s")], tolerance: 1e-6 },
    ],
};

/// Natural frequency w0, decay rate b = c / 2m, driving acceleration.
fn rates(p: &[f64]) -> (f64, f64, f64) {
    ((p[1] / p[0]).sqrt(), p[2] / (2.0 * p[0]), p[3] / p[0])
}

impl Model for Oscillator {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn initial(&self, p: &[f64]) -> (Vec<f64>, u32) {
        (vec![p[5], p[6]], 0)
    }

    fn rhs(&self, p: &[f64], _: u32, t: f64, y: &[f64], dy: &mut [f64]) {
        let a = (p[3] * (p[4] * t).cos() - p[2] * y[1] - p[1] * y[0]) / p[0];
        dy.copy_from_slice(&[y[1], a]);
    }

    fn duration(&self, p: &[f64]) -> f64 {
        20.0 * PI / rates(p).0
    }

    fn derived(&self, p: &[f64], _: u32, _: f64, y: &[f64]) -> Vec<f64> {
        vec![p[0] * y[1] * y[1] / 2.0, p[1] * y[0] * y[0] / 2.0]
    }

    fn separable(&self, p: &[f64]) -> bool {
        p[2] == 0.0
    }

    fn events(&self) -> &'static [&'static str] {
        &["downward zero crossing"]
    }

    fn event(&self, _: &[f64], _: u32, _: usize, _: f64, y: &[f64]) -> f64 {
        y[0]
    }

    fn invariants(&self, p: &[f64], _: f64, y: &[f64]) -> Vec<(&'static str, f64, f64)> {
        if p[2] != 0.0 || p[3] != 0.0 {
            return vec![];
        }
        let e = (p[0] * y[1] * y[1] + p[1] * y[0] * y[0]) / 2.0;
        vec![("energy", e, e)]
    }

    fn exact(&self, p: &[f64], t: f64) -> Option<Vec<f64>> {
        let (w0, b, f) = rates(p);
        let w = p[4];
        let (sin, cos) = (w * t).sin_cos();
        // Particular solution (x, v) at t and at 0.
        let d = (w0 * w0 - w * w).powi(2) + (2.0 * b * w).powi(2);
        let (xp, vp, xp0, vp0) = if f == 0.0 {
            (0.0, 0.0, 0.0, 0.0)
        } else if d < 1e-24 * w0.powi(4) {
            let a = f / (2.0 * w0);
            (a * t * sin, a * (sin + w0 * t * cos), 0.0, 0.0)
        } else {
            let (ac, as_) = (f * (w0 * w0 - w * w) / d, f * 2.0 * b * w / d);
            (ac * cos + as_ * sin, w * (as_ * cos - ac * sin), ac, w * as_)
        };
        let (x0, v0) = (p[5] - xp0, p[6] - vp0);
        let disc = b * b - w0 * w0;
        let (x, v) = if disc.abs() < 1e-12 * w0 * w0 {
            let (e, s) = ((-b * t).exp(), v0 + b * x0);
            (e * (x0 + s * t), e * (s - b * (x0 + s * t)))
        } else if disc < 0.0 {
            let wd = (-disc).sqrt();
            let (e, s, (sn, cs)) = ((-b * t).exp(), (v0 + b * x0) / wd, (wd * t).sin_cos());
            (e * (x0 * cs + s * sn), e * ((s * wd - b * x0) * cs - (x0 * wd + b * s) * sn))
        } else {
            let fast = -b - disc.sqrt();
            let slow = w0 * w0 / fast;
            let c1 = (v0 - fast * x0) / (slow - fast);
            let (e1, e2) = (c1 * (slow * t).exp(), (x0 - c1) * (fast * t).exp());
            (e1 + e2, slow * e1 + fast * e2)
        };
        Some(vec![x + xp, v + vp])
    }

    fn summary(&self, p: &[f64], tr: &Trajectory) -> Vec<Scalar> {
        let (w0, b, f) = rates(p);
        let w = p[4];
        let mut out = vec![
            scalar("natural_frequency", w0, "rad/s", "undamped angular frequency"),
            scalar("damping_ratio", b / w0, "1", "1 is critical damping"),
        ];
        if b > 0.0 {
            out.push(scalar("quality_factor", w0 / (2.0 * b), "1", "Q"));
        }
        if b < w0 {
            out.push(scalar("free_period", 2.0 * PI / (w0 * w0 - b * b).sqrt(), "s", "period of the free oscillation"));
        }
        if f == 0.0 {
            if let Some(t) = mean_interval(&tr.event_times(0)) {
                out.push(scalar("measured_period", t, "s", "mean time between downward zero crossings"));
            }
        } else if b > 0.0 {
            let (re, im) = (w0 * w0 - w * w, 2.0 * b * w);
            out.push(scalar("steady_amplitude", f.abs() / re.hypot(im), "m", "amplitude once the transient has died out"));
            out.push(scalar("steady_phase_lag", im.atan2(re), "rad", "lag of the displacement behind the force"));
            if w0 * w0 > 2.0 * b * b {
                let wr = (w0 * w0 - 2.0 * b * b).sqrt();
                out.push(scalar("resonance_frequency", wr, "rad/s", "driving frequency of the greatest amplitude"));
            }
        }
        out
    }
}
