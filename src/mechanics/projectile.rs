use crate::core::error::{err, Result};
use crate::core::model::*;
use std::f64::consts::FRAC_PI_2;

pub struct Projectile;

static INFO: Info = Info {
    id: "mechanics.projectile",
    title: "Projectile with quadratic drag",
    equations: &[
        "x'' = -k |u| ux,  y'' = -g - k |u| uy",
        "u = (vx - wind, vy),  k = rho Cd A / (2 m)",
    ],
    assumptions: &[
        "uniform gravity and air density: heights small compared with the Earth and its atmosphere",
        "constant drag coefficient; no lift, spin or Coriolis force",
        "the ground is flat, at y = 0",
    ],
    references: &["J. R. Taylor, Classical Mechanics (2005), ch. 2"],
    params: &[
        Param { name: "speed", default: "20 m/s", range: Range::NonNegative, doc: "launch speed" },
        Param { name: "angle", default: "45 deg", range: Range::Between(-FRAC_PI_2, FRAC_PI_2), doc: "launch angle above the horizontal" },
        Param { name: "height", default: "0 m", range: Range::NonNegative, doc: "launch height" },
        Param { name: "gravity", default: "9.80665 m/s^2", range: Range::Positive, doc: "gravitational acceleration" },
        Param { name: "mass", default: "0.145 kg", range: Range::Positive, doc: "mass of the projectile" },
        Param { name: "drag_coefficient", default: "0", range: Range::NonNegative, doc: "drag coefficient Cd; 0 means no air" },
        Param { name: "area", default: "0.0042 m^2", range: Range::NonNegative, doc: "frontal area" },
        Param { name: "air_density", default: "1.225 kg/m^3", range: Range::NonNegative, doc: "air density" },
        Param { name: "wind", default: "0 m/s", range: Range::Any, doc: "horizontal wind speed, positive along x" },
    ],
    states: &[
        Field("x", "m", "horizontal position"),
        Field("y", "m", "height"),
        Field("vx", "m/s", "horizontal velocity"),
        Field("vy", "m/s", "vertical velocity"),
    ],
    derived: &[Field("speed", "m/s", "speed over the ground")],
    renamed: &[],
    cases: &[
        Case { name: "ground launch", set: &[], tolerance: 1e-12 },
        Case { name: "from a cliff, downwards", set: &[("height", "100 m"), ("angle", "-30 deg")], tolerance: 1e-12 },
    ],
};

fn drag(p: &[f64]) -> f64 {
    p[7] * p[5] * p[6] / (2.0 * p[4])
}

impl Model for Projectile {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn check(&self, p: &[f64]) -> Result<()> {
        if p[2] == 0.0 && p[0] * p[1].sin() <= 0.0 {
            return err("a launch from the ground must point upwards");
        }
        Ok(())
    }

    fn initial(&self, p: &[f64]) -> (Vec<f64>, u32) {
        (vec![0.0, p[2], p[0] * p[1].cos(), p[0] * p[1].sin()], 0)
    }

    fn rhs(&self, p: &[f64], _: u32, _: f64, y: &[f64], dy: &mut [f64]) {
        let (ux, uy) = (y[2] - p[8], y[3]);
        let k = drag(p) * ux.hypot(uy);
        dy.copy_from_slice(&[y[2], y[3], -k * ux, -p[3] - k * uy]);
    }

    fn duration(&self, p: &[f64]) -> f64 {
        // Rise time without drag, then a fall that is at worst at terminal speed plus the time to
        // approach it. Landing ends the run earlier.
        let (vy, g) = (p[0] * p[1].sin(), p[3]);
        let top = p[2] + vy.max(0.0).powi(2) / (2.0 * g);
        let free = (vy + (vy * vy + 2.0 * g * p[2]).sqrt()) / g;
        let k = drag(p);
        free * 1.01 + if k > 0.0 { top * (k / g).sqrt() + (2.0 * top / g).sqrt() } else { 0.0 }
    }

    fn derived(&self, _: &[f64], _: u32, _: f64, y: &[f64]) -> Vec<f64> {
        vec![y[2].hypot(y[3])]
    }

    fn separable(&self, p: &[f64]) -> bool {
        drag(p) == 0.0
    }

    fn events(&self) -> &'static [&'static str] {
        &["landing", "highest point"]
    }

    fn event(&self, _: &[f64], _: u32, i: usize, _: f64, y: &[f64]) -> f64 {
        if i == 0 { y[1] } else { y[3] }
    }

    fn on_event(&self, _: &[f64], _: u32, i: usize, _: f64, _: &[f64]) -> Action {
        if i == 0 { Action::Stop } else { Action::Continue }
    }

    fn invariants(&self, p: &[f64], _: f64, y: &[f64]) -> Vec<(&'static str, f64, f64)> {
        if drag(p) > 0.0 {
            return vec![];
        }
        let e = p[4] * ((y[2] * y[2] + y[3] * y[3]) / 2.0 + p[3] * y[1]);
        vec![("energy", e, e.abs())]
    }

    fn exact(&self, p: &[f64], t: f64) -> Option<Vec<f64>> {
        let (vx, vy, g) = (p[0] * p[1].cos(), p[0] * p[1].sin(), p[3]);
        (drag(p) == 0.0).then(|| vec![vx * t, p[2] + vy * t - g * t * t / 2.0, vx, vy - g * t])
    }

    fn summary(&self, p: &[f64], tr: &Trajectory) -> Vec<Scalar> {
        let mut out = Vec::new();
        if let Some(e) = tr.event(1) {
            out.push(scalar("max_height", e.y[1], "m", "greatest height"));
            out.push(scalar("time_to_top", e.t, "s", "time of the greatest height"));
        }
        if let Some(e) = tr.event(0) {
            out.push(scalar("range", e.y[0], "m", "horizontal distance at landing"));
            out.push(scalar("flight_time", e.t, "s", "time of landing"));
            out.push(scalar("impact_speed", e.y[2].hypot(e.y[3]), "m/s", "speed at landing"));
            out.push(scalar("impact_angle", (-e.y[3]).atan2(e.y[2].abs()), "rad", "angle of descent below the horizontal"));
        }
        if drag(p) > 0.0 {
            out.push(scalar("terminal_speed", (p[3] / drag(p)).sqrt(), "m/s", "speed at which drag balances weight"));
        }
        out
    }

    fn warnings(&self, _: &[f64], tr: &Trajectory) -> Vec<String> {
        let top = tr.y.iter().map(|y| y[1]).fold(0.0, f64::max);
        let fast = tr.y.iter().map(|y| y[2].hypot(y[3])).fold(0.0, f64::max);
        let mut out = Vec::new();
        if top > 1e4 {
            out.push("heights above 10 km: gravity and air density are not uniform there".into());
        }
        if fast > 240.0 {
            out.push("speeds above about Mach 0.7: the drag coefficient is not constant there".into());
        }
        out
    }
}
