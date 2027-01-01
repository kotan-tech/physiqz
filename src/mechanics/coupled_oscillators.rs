use crate::core::error::{err, Result};
use crate::core::model::*;
use std::f64::consts::PI;

pub struct CoupledOscillators;

static INFO: Info = Info {
    id: "mechanics.coupled_oscillators",
    title: "Two masses coupled by springs",
    equations: &["m1 x1'' = -k1 x1 + kc (x2 - x1)", "m2 x2'' = -k2 x2 - kc (x2 - x1)"],
    assumptions: &["linear springs, no damping, motion along one line"],
    references: &["J. R. Taylor, Classical Mechanics (2005), ch. 11"],
    params: &[
        Param { name: "mass_1", default: "1 kg", range: Range::Positive, doc: "first mass" },
        Param { name: "mass_2", default: "1 kg", range: Range::Positive, doc: "second mass" },
        Param { name: "stiffness_1", default: "10 N/m", range: Range::NonNegative, doc: "spring from the wall to the first mass" },
        Param { name: "coupling", default: "1 N/m", range: Range::NonNegative, doc: "spring between the masses" },
        Param { name: "stiffness_2", default: "10 N/m", range: Range::NonNegative, doc: "spring from the second mass to the wall" },
        Param { name: "position_1", default: "0.1 m", range: Range::Any, doc: "initial displacement of the first mass" },
        Param { name: "position_2", default: "0 m", range: Range::Any, doc: "initial displacement of the second mass" },
        Param { name: "velocity_1", default: "0 m/s", range: Range::Any, doc: "initial velocity of the first mass" },
        Param { name: "velocity_2", default: "0 m/s", range: Range::Any, doc: "initial velocity of the second mass" },
    ],
    states: &[
        Field("x1", "m", "displacement of the first mass"),
        Field("x2", "m", "displacement of the second mass"),
        Field("v1", "m/s", "velocity of the first mass"),
        Field("v2", "m/s", "velocity of the second mass"),
    ],
    derived: &[
        Field("energy_1", "J", "kinetic energy of the first mass and energy of its wall spring"),
        Field("energy_2", "J", "kinetic energy of the second mass and energy of its wall spring"),
    ],
    renamed: &[],
    cases: &[
        Case { name: "beats", set: &[], tolerance: 1e-6 },
        Case { name: "unequal", set: &[("mass_2", "3 kg"), ("coupling", "7 N/m"), ("velocity_2", "0.4 m/s")], tolerance: 1e-6 },
        Case { name: "free molecule", set: &[("stiffness_1", "0 N/m"), ("stiffness_2", "0 N/m"), ("velocity_1", "0.2 m/s")], tolerance: 1e-6 },
    ],
};

struct Modes {
    /// Angular frequencies, slow then fast.
    w: [f64; 2],
    /// Mass-weighted, orthonormal mode vectors.
    v: [[f64; 2]; 2],
}

fn modes(p: &[f64]) -> Modes {
    let (a, d) = ((p[2] + p[3]) / p[0], (p[4] + p[3]) / p[1]);
    let b = -p[3] / (p[0] * p[1]).sqrt();
    let (mid, half) = ((a + d) / 2.0, ((a - d) / 2.0).hypot(b));
    let fast = mid + half;
    // The product of the eigenvalues avoids the cancellation in mid - half.
    let det = (p[2] * p[4] + p[3] * (p[2] + p[4])) / (p[0] * p[1]);
    let (s, c) = ((2.0 * b).atan2(a - d) / 2.0).sin_cos();
    Modes { w: [(det / fast).sqrt(), fast.sqrt()], v: [[-s, c], [c, s]] }
}

impl Model for CoupledOscillators {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn check(&self, p: &[f64]) -> Result<()> {
        if p[2] + p[3] + p[4] == 0.0 {
            return err("at least one spring must have a stiffness greater than 0");
        }
        Ok(())
    }

    fn initial(&self, p: &[f64]) -> (Vec<f64>, u32) {
        (p[5..9].to_vec(), 0)
    }

    fn rhs(&self, p: &[f64], _: u32, _: f64, y: &[f64], dy: &mut [f64]) {
        let c = p[3] * (y[1] - y[0]);
        dy.copy_from_slice(&[y[2], y[3], (c - p[2] * y[0]) / p[0], (-c - p[4] * y[1]) / p[1]]);
    }

    fn duration(&self, p: &[f64]) -> f64 {
        let [slow, fast] = modes(p).w;
        (4.0 * PI / (fast - slow)).clamp(10.0 * PI / fast, 100.0 * PI / fast)
    }

    fn derived(&self, p: &[f64], _: u32, _: f64, y: &[f64]) -> Vec<f64> {
        vec![
            (p[0] * y[2] * y[2] + p[2] * y[0] * y[0]) / 2.0,
            (p[1] * y[3] * y[3] + p[4] * y[1] * y[1]) / 2.0,
        ]
    }

    fn separable(&self, _: &[f64]) -> bool {
        true
    }

    fn invariants(&self, p: &[f64], t: f64, y: &[f64]) -> Vec<(&'static str, f64, f64)> {
        let e = self.derived(p, 0, t, y).iter().sum::<f64>() + p[3] * (y[1] - y[0]).powi(2) / 2.0;
        vec![("energy", e, e)]
    }

    fn exact(&self, p: &[f64], t: f64) -> Option<Vec<f64>> {
        let m = modes(p);
        let root = [p[0].sqrt(), p[1].sqrt()];
        let mut out = vec![0.0; 4];
        for (w, v) in m.w.iter().zip(m.v) {
            let q = v[0] * root[0] * p[5] + v[1] * root[1] * p[6];
            let u = v[0] * root[0] * p[7] + v[1] * root[1] * p[8];
            let (qt, ut) = if *w == 0.0 {
                (q + u * t, u)
            } else {
                let (s, c) = (w * t).sin_cos();
                (q * c + u / w * s, u * c - q * w * s)
            };
            for i in 0..2 {
                out[i] += v[i] * qt / root[i];
                out[i + 2] += v[i] * ut / root[i];
            }
        }
        Some(out)
    }

    fn summary(&self, p: &[f64], _: &Trajectory) -> Vec<Scalar> {
        let m = modes(p);
        let ratio = |v: [f64; 2]| (v[1] / p[1].sqrt()) / (v[0] / p[0].sqrt());
        let mut out = vec![
            scalar("slow_mode_frequency", m.w[0], "rad/s", "angular frequency of the slow normal mode"),
            scalar("fast_mode_frequency", m.w[1], "rad/s", "angular frequency of the fast normal mode"),
        ];
        if p[3] > 0.0 {
            out.push(scalar("slow_mode_ratio", ratio(m.v[0]), "1", "x2 / x1 in the slow mode"));
            out.push(scalar("fast_mode_ratio", ratio(m.v[1]), "1", "x2 / x1 in the fast mode"));
        }
        if m.w[1] > m.w[0] {
            out.push(scalar("beat_period", 2.0 * PI / (m.w[1] - m.w[0]), "s", "time in which the energy goes over and back"));
        }
        out
    }
}
