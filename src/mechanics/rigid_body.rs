use super::mean_interval;
use crate::core::error::{err, Result};
use crate::core::model::*;

pub struct RigidBody;

static INFO: Info = Info {
    id: "mechanics.rigid_body",
    title: "Free rotation of a rigid body",
    equations: &[
        "I1 w1' = (I2 - I3) w2 w3 and cyclic permutations (Euler)",
        "q' = q (0, w) / 2, orientation as a unit quaternion",
    ],
    assumptions: &["no torque", "angular velocity given along the principal axes of the body"],
    references: &["L. D. Landau and E. M. Lifshitz, Mechanics, sections 36-37", "M. S. Ashbaugh et al., J. Dyn. Differ. Equ. 3, 67 (1991)"],
    params: &[
        Param { name: "inertia_1", default: "1 kg m^2", range: Range::Positive, doc: "first principal moment of inertia" },
        Param { name: "inertia_2", default: "2 kg m^2", range: Range::Positive, doc: "second principal moment of inertia" },
        Param { name: "inertia_3", default: "3 kg m^2", range: Range::Positive, doc: "third principal moment of inertia" },
        Param { name: "omega_1", default: "0.01 rad/s", range: Range::Any, doc: "initial angular velocity about axis 1" },
        Param { name: "omega_2", default: "5 rad/s", range: Range::Any, doc: "initial angular velocity about axis 2" },
        Param { name: "omega_3", default: "0.01 rad/s", range: Range::Any, doc: "initial angular velocity about axis 3" },
    ],
    states: &[
        Field("w1", "rad/s", "angular velocity about axis 1"),
        Field("w2", "rad/s", "angular velocity about axis 2"),
        Field("w3", "rad/s", "angular velocity about axis 3"),
        Field("q0", "1", "orientation quaternion, scalar part"),
        Field("q1", "1", "orientation quaternion, x"),
        Field("q2", "1", "orientation quaternion, y"),
        Field("q3", "1", "orientation quaternion, z"),
    ],
    derived: &[],
    renamed: &[],
    cases: &[
        Case { name: "tennis racket", set: &[], tolerance: 1e-5 },
        Case { name: "symmetric top", set: &[("inertia_1", "2 kg m^2"), ("omega_1", "1 rad/s"), ("omega_3", "6 rad/s")], tolerance: 1e-6 },
    ],
};

/// Rotate `v` from the body frame to the laboratory frame.
fn rotate(q: &[f64], v: [f64; 3]) -> [f64; 3] {
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
    };
    let u = [q[1], q[2], q[3]];
    let t = cross(u, v).map(|c| 2.0 * c);
    let w = cross(u, t);
    std::array::from_fn(|i| v[i] + q[0] * t[i] + w[i])
}

impl Model for RigidBody {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn check(&self, p: &[f64]) -> Result<()> {
        let sum: f64 = p[..3].iter().sum();
        if p[..3].iter().any(|i| *i > (sum - i) * (1.0 + 1e-9)) {
            return err("no body has these moments of inertia: none may exceed the sum of the other two");
        }
        if p[3..6].iter().all(|w| *w == 0.0) {
            return err("the body does not rotate; give an angular velocity");
        }
        Ok(())
    }

    fn initial(&self, p: &[f64]) -> (Vec<f64>, u32) {
        (vec![p[3], p[4], p[5], 1.0, 0.0, 0.0, 0.0], 0)
    }

    fn rhs(&self, p: &[f64], _: u32, _: f64, y: &[f64], dy: &mut [f64]) {
        let (a, b, c) = (y[0], y[1], y[2]);
        let (q0, q1, q2, q3) = (y[3], y[4], y[5], y[6]);
        dy[0] = (p[1] - p[2]) / p[0] * b * c;
        dy[1] = (p[2] - p[0]) / p[1] * c * a;
        dy[2] = (p[0] - p[1]) / p[2] * a * b;
        dy[3] = (-q1 * a - q2 * b - q3 * c) / 2.0;
        dy[4] = (q0 * a + q2 * c - q3 * b) / 2.0;
        dy[5] = (q0 * b + q3 * a - q1 * c) / 2.0;
        dy[6] = (q0 * c + q1 * b - q2 * a) / 2.0;
    }

    fn duration(&self, p: &[f64]) -> f64 {
        100.0 / p[3].hypot(p[4]).hypot(p[5])
    }

    fn events(&self) -> &'static [&'static str] {
        &["axis 2 turns over"]
    }

    fn event(&self, _: &[f64], _: u32, _: usize, _: f64, y: &[f64]) -> f64 {
        y[1]
    }

    fn invariants(&self, p: &[f64], _: f64, y: &[f64]) -> Vec<(&'static str, f64, f64)> {
        let l = [p[0] * y[0], p[1] * y[1], p[2] * y[2]];
        let energy = (l[0] * y[0] + l[1] * y[1] + l[2] * y[2]) / 2.0;
        let size = l[0].hypot(l[1]).hypot(l[2]);
        let lab = rotate(&y[3..], l);
        let norm = y[3..].iter().map(|q| q * q).sum::<f64>().sqrt();
        vec![
            ("energy", energy, energy),
            ("angular momentum, lab x", lab[0], size),
            ("angular momentum, lab y", lab[1], size),
            ("angular momentum, lab z", lab[2], size),
            ("quaternion norm", norm, 1.0),
        ]
    }

    fn exact(&self, p: &[f64], t: f64) -> Option<Vec<f64>> {
        if p[0] != p[1] {
            return None;
        }
        let (s, c) = ((p[2] - p[0]) / p[0] * p[5] * t).sin_cos();
        let mut out = vec![f64::NAN; 7];
        out[..3].copy_from_slice(&[p[3] * c - p[4] * s, p[3] * s + p[4] * c, p[5]]);
        Some(out)
    }

    fn summary(&self, p: &[f64], tr: &Trajectory) -> Vec<Scalar> {
        let inv = self.invariants(p, 0.0, &tr.y[0]);
        let mut out = vec![
            scalar("energy", inv[0].1, "J", "rotational energy"),
            scalar("angular_momentum", inv[1].2, "kg m^2/s", "magnitude of the angular momentum"),
        ];
        if p[0] == p[1] {
            let rate = ((p[2] - p[0]) / p[0] * p[5]).abs();
            out.push(scalar("body_precession_rate", rate, "rad/s", "precession of the rotation axis in the body"));
        }
        if let Some(t) = mean_interval(&tr.event_times(0)) {
            out.push(scalar("tumbling_period", t, "s", "time between two turnovers of axis 2 in the same sense"));
        }
        out
    }
}
