use crate::core::error::{err, Result};
use crate::core::model::*;
use std::f64::consts::FRAC_PI_2;

/// Phases of the motion.
const UP: u32 = 0;
const DOWN: u32 = 1;
const REST: u32 = 2;

pub struct Incline;

static INFO: Info = Info {
    id: "mechanics.incline",
    title: "Block on an inclined plane with dry friction",
    equations: &[
        "sliding: s'' = -g (sin(angle) + sign(v) mu_k cos(angle))",
        "at rest: stays if tan(angle) <= mu_s",
    ],
    assumptions: &["Coulomb friction, independent of speed", "a plane of unlimited length", "the block does not tip over"],
    references: &["J. R. Taylor, Classical Mechanics (2005), ch. 1"],
    params: &[
        Param { name: "angle", default: "30 deg", range: Range::Between(0.0, FRAC_PI_2), doc: "slope of the plane" },
        Param { name: "speed", default: "5 m/s", range: Range::NonNegative, doc: "initial speed up the plane" },
        Param { name: "static_friction", default: "0.3", range: Range::NonNegative, doc: "coefficient of static friction" },
        Param { name: "kinetic_friction", default: "0.2", range: Range::NonNegative, doc: "coefficient of kinetic friction" },
        Param { name: "gravity", default: "9.80665 m/s^2", range: Range::Positive, doc: "gravitational acceleration" },
    ],
    states: &[Field("s", "m", "distance up the plane"), Field("v", "m/s", "velocity up the plane")],
    derived: &[Field("a", "m/s^2", "acceleration up the plane")],
    renamed: &[],
    cases: &[
        Case { name: "slides back", set: &[], tolerance: 1e-12 },
        Case { name: "comes to rest", set: &[("static_friction", "0.8"), ("kinetic_friction", "0.6")], tolerance: 1e-12 },
        Case { name: "released from rest", set: &[("speed", "0 m/s")], tolerance: 1e-12 },
    ],
};

fn acceleration(p: &[f64], phase: u32) -> f64 {
    let (sin, cos) = p[0].sin_cos();
    match phase {
        UP => -p[4] * (sin + p[3] * cos),
        DOWN => -p[4] * (sin - p[3] * cos),
        _ => 0.0,
    }
}

fn after_stopping(p: &[f64]) -> u32 {
    if p[0].sin() <= p[2] * p[0].cos() { REST } else { DOWN }
}

impl Model for Incline {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn check(&self, p: &[f64]) -> Result<()> {
        if p[3] > p[2] {
            return err("kinetic_friction must not exceed static_friction");
        }
        if p[1] > 0.0 && acceleration(p, UP) == 0.0 {
            return err("a level plane without friction never stops the block; give a slope or friction");
        }
        Ok(())
    }

    fn initial(&self, p: &[f64]) -> (Vec<f64>, u32) {
        (vec![0.0, p[1]], if p[1] > 0.0 { UP } else { after_stopping(p) })
    }

    fn rhs(&self, p: &[f64], phase: u32, _: f64, y: &[f64], dy: &mut [f64]) {
        dy.copy_from_slice(&[y[1], acceleration(p, phase)]);
    }

    fn duration(&self, p: &[f64]) -> f64 {
        if p[1] > 0.0 { 3.0 * p[1] / -acceleration(p, UP) } else { 2.0 }
    }

    fn derived(&self, p: &[f64], phase: u32, _: f64, _: &[f64]) -> Vec<f64> {
        vec![acceleration(p, phase)]
    }

    fn events(&self) -> &'static [&'static str] {
        &["highest point"]
    }

    fn event(&self, _: &[f64], phase: u32, _: usize, _: f64, y: &[f64]) -> f64 {
        if phase == UP { y[1] } else { 1.0 }
    }

    fn on_event(&self, p: &[f64], _: u32, _: usize, _: f64, y: &[f64]) -> Action {
        Action::Reset(vec![y[0], 0.0], after_stopping(p))
    }

    fn exact(&self, p: &[f64], t: f64) -> Option<Vec<f64>> {
        let up = acceleration(p, UP);
        let stop = if p[1] > 0.0 { p[1] / -up } else { 0.0 };
        if t <= stop {
            return Some(vec![p[1] * t + up * t * t / 2.0, p[1] + up * t]);
        }
        let (a, t) = (acceleration(p, after_stopping(p)), t - stop);
        Some(vec![p[1] * stop / 2.0 + a * t * t / 2.0, a * t])
    }

    fn summary(&self, p: &[f64], tr: &Trajectory) -> Vec<Scalar> {
        let mut out = vec![scalar("friction_angle", p[2].atan(), "rad", "steepest slope on which the block stays at rest")];
        if let Some(e) = tr.event(0) {
            out.push(scalar("distance_up", e.y[0], "m", "greatest distance up the plane"));
            out.push(scalar("time_up", e.t, "s", "time to the highest point"));
            if after_stopping(p) == DOWN {
                let v = p[1] * (acceleration(p, DOWN) / acceleration(p, UP)).sqrt();
                out.push(scalar("return_speed", v, "m/s", "speed when it passes the start on the way down"));
            }
        }
        out
    }
}
