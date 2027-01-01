use crate::core::model::*;

pub struct BouncingBall;

/// Rebounds slower than this fraction of the first impact count as rest.
const REST: f64 = 1e-4;

static INFO: Info = Info {
    id: "mechanics.bouncing_ball",
    title: "Bouncing ball",
    equations: &["y'' = -g between bounces", "v -> -e v at every bounce"],
    assumptions: &[
        "instantaneous impacts with a constant coefficient of restitution e",
        "no air resistance and no spin",
        "the infinitely many last bounces are cut off once the rebound is below 1e-4 of the first impact",
    ],
    references: &["N. Falcon et al., Eur. Phys. J. B 3, 45 (1998)"],
    params: &[
        Param { name: "height", default: "1 m", range: Range::Positive, doc: "initial height" },
        Param { name: "speed", default: "0 m/s", range: Range::Any, doc: "initial upward velocity" },
        Param { name: "restitution", default: "0.8", range: Range::Between(0.0, 1.0), doc: "coefficient of restitution" },
        Param { name: "gravity", default: "9.80665 m/s^2", range: Range::Positive, doc: "gravitational acceleration" },
    ],
    states: &[Field("y", "m", "height"), Field("v", "m/s", "velocity, positive upwards")],
    derived: &[],
    renamed: &[],
    cases: &[
        Case { name: "inelastic", set: &[], tolerance: 1e-9 },
        Case { name: "elastic", set: &[("restitution", "1")], tolerance: 1e-9 },
    ],
};

fn impact(p: &[f64]) -> f64 {
    (p[1] * p[1] + 2.0 * p[3] * p[0]).sqrt()
}

/// Time at which all bouncing ends; infinite for an elastic ball.
fn rest_time(p: &[f64]) -> f64 {
    let v = impact(p);
    (p[1] + v) / p[3] + 2.0 * v * p[2] / (p[3] * (1.0 - p[2]))
}

impl Model for BouncingBall {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn initial(&self, p: &[f64]) -> (Vec<f64>, u32) {
        (vec![p[0], p[1]], 0)
    }

    fn rhs(&self, p: &[f64], _: u32, _: f64, y: &[f64], dy: &mut [f64]) {
        dy.copy_from_slice(&[y[1], -p[3]]);
    }

    fn duration(&self, p: &[f64]) -> f64 {
        (1.01 * rest_time(p)).min(20.0 * impact(p) / p[3])
    }

    fn separable(&self, _: &[f64]) -> bool {
        true
    }

    fn events(&self) -> &'static [&'static str] {
        &["bounce"]
    }

    fn event(&self, _: &[f64], _: u32, _: usize, _: f64, y: &[f64]) -> f64 {
        y[0]
    }

    fn on_event(&self, p: &[f64], _: u32, _: usize, _: f64, y: &[f64]) -> Action {
        let v = -p[2] * y[1];
        if v < REST * impact(p) { Action::Stop } else { Action::Reset(vec![0.0, v], 0) }
    }

    fn invariants(&self, p: &[f64], _: f64, y: &[f64]) -> Vec<(&'static str, f64, f64)> {
        if p[2] < 1.0 {
            return vec![];
        }
        let e = y[1] * y[1] / 2.0 + p[3] * y[0];
        vec![("specific energy", e, e)]
    }

    fn exact(&self, p: &[f64], t: f64) -> Option<Vec<f64>> {
        let flight = |y: f64, v: f64, t: f64| Some(vec![y + v * t - p[3] * t * t / 2.0, v - p[3] * t]);
        let mut v = impact(p);
        let mut left = t - (p[1] + v) / p[3];
        if left <= 0.0 {
            return flight(p[0], p[1], t);
        }
        loop {
            v *= p[2];
            if v < REST * impact(p) {
                return None;
            }
            let hop = 2.0 * v / p[3];
            if left <= hop {
                // At a bounce the velocity jumps, and rounding decides on which side a sample falls.
                let edge = left.min(hop - left) < 1e-9 * hop;
                return flight(0.0, v, left).map(|y| if edge { vec![y[0], f64::NAN] } else { y });
            }
            left -= hop;
        }
    }

    fn summary(&self, p: &[f64], tr: &Trajectory) -> Vec<Scalar> {
        let v = impact(p);
        let mut out = vec![
            scalar("bounces", tr.events.len() as f64, "1", "bounces simulated"),
            scalar("first_impact_speed", v, "m/s", "speed at the first impact"),
            scalar("first_rebound_height", (p[2] * v).powi(2) / (2.0 * p[3]), "m", "height after the first bounce"),
        ];
        if p[2] < 1.0 {
            out.push(scalar("time_to_rest", rest_time(p), "s", "time at which the infinite series of bounces ends"));
        }
        out
    }
}
