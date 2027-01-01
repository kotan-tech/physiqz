use super::mean_interval;
use crate::core::constants::G;
use crate::core::model::*;
use crate::core::special::kepler_e;
use std::f64::consts::PI;

pub struct Kepler;

static INFO: Info = Info {
    id: "mechanics.kepler",
    title: "Two bodies under gravity (elliptic orbit)",
    equations: &["r'' = -G (m1 + m2) r / |r|^3", "E - e sin(E) = 2 pi t / T"],
    assumptions: &["point masses, Newtonian gravity, no other bodies", "the motion is that of body 2 relative to body 1"],
    references: &["C. D. Murray and S. F. Dermott, Solar System Dynamics (1999), ch. 2"],
    params: &[
        Param { name: "mass_1", default: "1.98841e30 kg", range: Range::Positive, doc: "mass of the central body" },
        Param { name: "mass_2", default: "5.9722e24 kg", range: Range::NonNegative, doc: "mass of the orbiting body" },
        Param { name: "semi_major_axis", default: "1 AU", range: Range::Positive, doc: "semi-major axis of the relative orbit" },
        Param { name: "eccentricity", default: "0.0167", range: Range::Between(0.0, 0.99), doc: "eccentricity" },
    ],
    states: &[
        Field("x", "m", "position along the line of apsides"),
        Field("y", "m", "position across it"),
        Field("vx", "m/s", "velocity along x"),
        Field("vy", "m/s", "velocity along y"),
    ],
    derived: &[Field("r", "m", "separation"), Field("speed", "m/s", "relative speed")],
    renamed: &[],
    cases: &[
        Case { name: "Earth", set: &[], tolerance: 1e-6 },
        Case { name: "circular", set: &[("eccentricity", "0")], tolerance: 1e-6 },
        Case { name: "comet, e = 0.9", set: &[("eccentricity", "0.9"), ("semi_major_axis", "10 AU")], tolerance: 1e-4 },
        Case { name: "low Earth satellite", set: &[("mass_1", "5.9722e24 kg"), ("mass_2", "500 kg"), ("semi_major_axis", "6778 km"), ("eccentricity", "0.001")], tolerance: 1e-6 },
    ],
};

fn mu(p: &[f64]) -> f64 {
    G * (p[0] + p[1])
}

fn period(p: &[f64]) -> f64 {
    2.0 * PI * p[2] * (p[2] / mu(p)).sqrt()
}

fn state(p: &[f64], anomaly: f64) -> Vec<f64> {
    let (a, e) = (p[2], p[3]);
    let (s, c) = anomaly.sin_cos();
    let b = (1.0 - e * e).sqrt();
    let rate = (mu(p) / a).sqrt() / (1.0 - e * c);
    vec![a * (c - e), a * b * s, -rate * s, rate * b * c]
}

impl Model for Kepler {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn initial(&self, p: &[f64]) -> (Vec<f64>, u32) {
        (state(p, 0.0), 0)
    }

    fn rhs(&self, p: &[f64], _: u32, _: f64, y: &[f64], dy: &mut [f64]) {
        let r = y[0].hypot(y[1]);
        let k = -mu(p) / (r * r * r);
        dy.copy_from_slice(&[y[2], y[3], k * y[0], k * y[1]]);
    }

    fn duration(&self, p: &[f64]) -> f64 {
        2.2 * period(p)
    }

    fn derived(&self, _: &[f64], _: u32, _: f64, y: &[f64]) -> Vec<f64> {
        vec![y[0].hypot(y[1]), y[2].hypot(y[3])]
    }

    fn separable(&self, _: &[f64]) -> bool {
        true
    }

    fn events(&self) -> &'static [&'static str] {
        &["periapsis"]
    }

    fn event(&self, p: &[f64], _: u32, _: usize, _: f64, y: &[f64]) -> f64 {
        // A circular orbit has no periapsis; its radial velocity is rounding noise.
        if p[3] < 1e-6 { 1.0 } else { -(y[0] * y[2] + y[1] * y[3]) }
    }

    fn invariants(&self, p: &[f64], _: f64, y: &[f64]) -> Vec<(&'static str, f64, f64)> {
        let (kinetic, potential) = ((y[2] * y[2] + y[3] * y[3]) / 2.0, -mu(p) / y[0].hypot(y[1]));
        let l = y[0] * y[3] - y[1] * y[2];
        vec![
            ("specific energy", kinetic + potential, kinetic - potential),
            ("specific angular momentum", l, l.abs()),
        ]
    }

    fn exact(&self, p: &[f64], t: f64) -> Option<Vec<f64>> {
        Some(state(p, kepler_e(2.0 * PI * t / period(p), p[3])))
    }

    fn summary(&self, p: &[f64], tr: &Trajectory) -> Vec<Scalar> {
        let (a, e) = (p[2], p[3]);
        let v = (mu(p) / a).sqrt();
        let mut out = vec![
            scalar("period", period(p), "s", "orbital period from Kepler's third law"),
            scalar("periapsis", a * (1.0 - e), "m", "smallest separation"),
            scalar("apoapsis", a * (1.0 + e), "m", "greatest separation"),
            scalar("periapsis_speed", v * ((1.0 + e) / (1.0 - e)).sqrt(), "m/s", "speed at the smallest separation"),
            scalar("apoapsis_speed", v * ((1.0 - e) / (1.0 + e)).sqrt(), "m/s", "speed at the greatest separation"),
        ];
        if let Some(t) = mean_interval(&tr.event_times(0)) {
            out.push(scalar("measured_period", t, "s", "mean time between passages through periapsis"));
        }
        out
    }

    fn warnings(&self, p: &[f64], _: &Trajectory) -> Vec<String> {
        let fastest = (mu(p) / p[2] * (1.0 + p[3]) / (1.0 - p[3])).sqrt();
        if fastest > 0.01 * 299_792_458.0 {
            return vec!["speeds above 1 % of the speed of light: relativistic effects are not included".into()];
        }
        Vec::new()
    }
}
