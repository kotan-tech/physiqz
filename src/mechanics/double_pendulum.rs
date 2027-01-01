use crate::core::model::*;
use std::f64::consts::PI;

pub struct DoublePendulum;

static INFO: Info = Info {
    id: "mechanics.double_pendulum",
    title: "Double pendulum",
    equations: &[
        "L = (m1 + m2) L1^2 w1^2 / 2 + m2 L2^2 w2^2 / 2 + m2 L1 L2 w1 w2 cos(a1 - a2)",
        "    + (m1 + m2) g L1 cos(a1) + m2 g L2 cos(a2)",
    ],
    assumptions: &["point masses on rigid, massless rods in one plane", "no friction"],
    references: &["T. Shinbrot et al., Am. J. Phys. 60, 491 (1992)"],
    params: &[
        Param { name: "mass_1", default: "1 kg", range: Range::Positive, doc: "upper mass" },
        Param { name: "mass_2", default: "1 kg", range: Range::Positive, doc: "lower mass" },
        Param { name: "length_1", default: "1 m", range: Range::Positive, doc: "upper rod" },
        Param { name: "length_2", default: "1 m", range: Range::Positive, doc: "lower rod" },
        Param { name: "angle_1", default: "120 deg", range: Range::Between(-PI, PI), doc: "initial angle of the upper rod from the vertical" },
        Param { name: "angle_2", default: "-10 deg", range: Range::Between(-PI, PI), doc: "initial angle of the lower rod from the vertical" },
        Param { name: "angular_velocity_1", default: "0 rad/s", range: Range::Any, doc: "initial angular velocity of the upper rod" },
        Param { name: "angular_velocity_2", default: "0 rad/s", range: Range::Any, doc: "initial angular velocity of the lower rod" },
        Param { name: "gravity", default: "9.80665 m/s^2", range: Range::Positive, doc: "gravitational acceleration" },
    ],
    states: &[
        Field("theta1", "rad", "angle of the upper rod"),
        Field("theta2", "rad", "angle of the lower rod"),
        Field("omega1", "rad/s", "angular velocity of the upper rod"),
        Field("omega2", "rad/s", "angular velocity of the lower rod"),
    ],
    derived: &[
        Field("x1", "m", "horizontal position of the upper mass"),
        Field("y1", "m", "height of the upper mass relative to the pivot"),
        Field("x2", "m", "horizontal position of the lower mass"),
        Field("y2", "m", "height of the lower mass relative to the pivot"),
    ],
    renamed: &[],
    cases: &[
        Case { name: "chaotic", set: &[], tolerance: 1e-6 },
        Case { name: "small swing", set: &[("angle_1", "2 deg"), ("angle_2", "-1 deg")], tolerance: 1e-6 },
    ],
};

impl Model for DoublePendulum {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn initial(&self, p: &[f64]) -> (Vec<f64>, u32) {
        (p[4..8].to_vec(), 0)
    }

    fn rhs(&self, p: &[f64], _: u32, _: f64, y: &[f64], dy: &mut [f64]) {
        let (m1, m2, l1, l2, g) = (p[0], p[1], p[2], p[3], p[8]);
        let (a1, a2, w1, w2) = (y[0], y[1], y[2], y[3]);
        let (s, c) = (a1 - a2).sin_cos();
        let den = m1 + m2 * s * s;
        dy[0] = w1;
        dy[1] = w2;
        dy[2] = (-m2 * s * (l1 * w1 * w1 * c + l2 * w2 * w2) - g * ((m1 + m2) * a1.sin() - m2 * a2.sin() * c))
            / (l1 * den);
        dy[3] = (s * ((m1 + m2) * l1 * w1 * w1 + m2 * l2 * w2 * w2 * c)
            + (m1 + m2) * g * (a1.sin() * c - a2.sin()))
            / (l2 * den);
    }

    fn duration(&self, p: &[f64]) -> f64 {
        20.0 * ((p[2] + p[3]) / p[8]).sqrt()
    }

    fn derived(&self, p: &[f64], _: u32, _: f64, y: &[f64]) -> Vec<f64> {
        let (x1, y1) = (p[2] * y[0].sin(), -p[2] * y[0].cos());
        vec![x1, y1, x1 + p[3] * y[1].sin(), y1 - p[3] * y[1].cos()]
    }

    fn invariants(&self, p: &[f64], _: f64, y: &[f64]) -> Vec<(&'static str, f64, f64)> {
        let (m1, m2, l1, l2, g) = (p[0], p[1], p[2], p[3], p[8]);
        let (u, v) = (l1 * y[2], l2 * y[3]);
        let kinetic = ((m1 + m2) * u * u + m2 * v * v) / 2.0 + m2 * u * v * (y[0] - y[1]).cos();
        // Potential energy above the lowest position, never negative.
        let lift = |a: f64| 2.0 * (a / 2.0).sin().powi(2);
        let e = kinetic + g * ((m1 + m2) * l1 * lift(y[0]) + m2 * l2 * lift(y[1]));
        vec![("energy", e, e)]
    }

    fn summary(&self, p: &[f64], tr: &Trajectory) -> Vec<Scalar> {
        let y = tr.last();
        vec![
            scalar("energy", self.invariants(p, 0.0, &tr.y[0])[0].1, "J", "energy above the lowest position"),
            scalar("final_theta1", y[0], "rad", "angle of the upper rod at the end"),
            scalar("final_theta2", y[1], "rad", "angle of the lower rod at the end"),
        ]
    }

    fn warnings(&self, p: &[f64], _: &Trajectory) -> Vec<String> {
        if p[4].abs().max(p[5].abs()) > PI / 3.0 {
            return vec!["large swings are chaotic: compare runs at two tolerances before trusting late times".into()];
        }
        Vec::new()
    }
}
