use super::mean_interval;
use crate::core::model::*;
use crate::core::special::{ellip_k, jacobi};
use std::f64::consts::PI;

pub struct Pendulum;

static INFO: Info = Info {
    id: "mechanics.pendulum",
    title: "Plane pendulum at any amplitude",
    equations: &["theta'' = -(g / L) sin(theta) - b theta' + A cos(w t)"],
    assumptions: &["a point mass on a rigid, massless rod", "damping proportional to angular velocity"],
    references: &[
        "K. Ochs, Eur. J. Phys. 32, 479 (2011)",
        "G. L. Baker and J. P. Gollub, Chaotic Dynamics (1996), ch. 3",
    ],
    params: &[
        Param { name: "length", default: "1 m", range: Range::Positive, doc: "length of the rod" },
        Param { name: "gravity", default: "9.80665 m/s^2", range: Range::Positive, doc: "gravitational acceleration" },
        Param { name: "angle", default: "60 deg", range: Range::Between(-PI, PI), doc: "initial angle from the vertical" },
        Param { name: "angular_velocity", default: "0 rad/s", range: Range::Any, doc: "initial angular velocity" },
        Param { name: "damping_rate", default: "0 1/s", range: Range::NonNegative, doc: "damping rate b" },
        Param { name: "drive", default: "0 rad/s^2", range: Range::Any, doc: "amplitude of the driving angular acceleration A" },
        Param { name: "drive_frequency", default: "2 rad/s", range: Range::NonNegative, doc: "angular frequency of the drive" },
    ],
    states: &[
        Field("theta", "rad", "angle from the vertical"),
        Field("omega", "rad/s", "angular velocity"),
    ],
    derived: &[Field("x", "m", "horizontal position"), Field("y", "m", "height relative to the pivot")],
    renamed: &[("damping", "damping_rate")],
    cases: &[
        Case { name: "small swing", set: &[("angle", "1 deg")], tolerance: 1e-6 },
        Case { name: "60 degrees", set: &[], tolerance: 1e-6 },
        Case { name: "170 degrees", set: &[("angle", "170 deg")], tolerance: 1e-5 },
        Case { name: "over the top", set: &[("angular_velocity", "8 rad/s")], tolerance: 1e-6 },
    ],
};

fn free(p: &[f64]) -> bool {
    p[4] == 0.0 && p[5] == 0.0
}

/// Elliptic modulus: below 1 the pendulum swings, above 1 it goes over the top.
fn modulus(p: &[f64]) -> f64 {
    let w = (p[1] / p[0]).sqrt();
    (p[2] / 2.0).sin().hypot(p[3] / (2.0 * w))
}

impl Model for Pendulum {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn initial(&self, p: &[f64]) -> (Vec<f64>, u32) {
        (vec![p[2], p[3]], 0)
    }

    fn rhs(&self, p: &[f64], _: u32, t: f64, y: &[f64], dy: &mut [f64]) {
        let drive = p[5] * (p[6] * t).cos();
        dy.copy_from_slice(&[y[1], -p[1] / p[0] * y[0].sin() - p[4] * y[1] + drive]);
    }

    fn duration(&self, p: &[f64]) -> f64 {
        10.0 * PI * (p[0] / p[1]).sqrt()
    }

    fn derived(&self, p: &[f64], _: u32, _: f64, y: &[f64]) -> Vec<f64> {
        vec![p[0] * y[0].sin(), -p[0] * y[0].cos()]
    }

    fn separable(&self, p: &[f64]) -> bool {
        p[4] == 0.0
    }

    fn events(&self) -> &'static [&'static str] {
        &["downward zero crossing"]
    }

    fn event(&self, _: &[f64], _: u32, _: usize, _: f64, y: &[f64]) -> f64 {
        y[0]
    }

    fn invariants(&self, p: &[f64], _: f64, y: &[f64]) -> Vec<(&'static str, f64, f64)> {
        if !free(p) {
            return vec![];
        }
        // 1 - cos written so that small angles keep their digits.
        let e = y[1] * y[1] / 2.0 + 2.0 * p[1] / p[0] * (y[0] / 2.0).sin().powi(2);
        vec![("energy / (m L^2)", e, e)]
    }

    fn exact(&self, p: &[f64], t: f64) -> Option<Vec<f64>> {
        if !free(p) || p[3] != 0.0 || p[2].abs() >= PI {
            return None;
        }
        let w = (p[1] / p[0]).sqrt();
        let k = (p[2] / 2.0).sin();
        let (sn, cn, dn) = jacobi(w * t, k.abs());
        // sin(theta / 2) = k cd(w t)
        let s = k * cn / dn;
        let rate = -2.0 * k * w * (1.0 - k * k) * sn / (dn * dn) / (1.0 - s * s).sqrt();
        Some(vec![2.0 * s.asin(), rate])
    }

    fn summary(&self, p: &[f64], tr: &Trajectory) -> Vec<Scalar> {
        let small = 2.0 * PI * (p[0] / p[1]).sqrt();
        let mut out = vec![scalar("small_angle_period", small, "s", "period in the limit of small swings")];
        let k = modulus(p);
        if free(p) && k < 1.0 {
            out.push(scalar("exact_period", small * ellip_k(k) * 2.0 / PI, "s", "period from the elliptic integral K"));
            out.push(scalar("amplitude", 2.0 * k.asin(), "rad", "greatest angle"));
        }
        if p[5] == 0.0 && k < 1.0 {
            if let Some(t) = mean_interval(&tr.event_times(0)) {
                out.push(scalar("measured_period", t, "s", "mean time between downward zero crossings"));
            }
        }
        out
    }

    fn warnings(&self, p: &[f64], _: &Trajectory) -> Vec<String> {
        if p[5] != 0.0 {
            return vec!["a driven pendulum can be chaotic: compare runs at two tolerances before trusting late times".into()];
        }
        Vec::new()
    }
}
