use crate::core::error::{err, Result};
use crate::core::model::*;

const COAST: u32 = 0;
const BURN: u32 = 1;

pub struct Rocket;

static INFO: Info = Info {
    id: "mechanics.rocket",
    title: "Single-stage rocket, vertical flight",
    equations: &["m v' = u q - m g while burning,  m' = -q", "delta v = u ln(m0 / m_dry) - g t_burn"],
    assumptions: &[
        "constant exhaust velocity u and burn rate q",
        "uniform gravity and no air resistance",
        "vertical flight in one dimension; set gravity to 0 for free space",
    ],
    references: &["K. E. Tsiolkovsky (1903)", "G. P. Sutton and O. Biblarz, Rocket Propulsion Elements, ch. 4"],
    params: &[
        Param { name: "dry_mass", default: "100 kg", range: Range::Positive, doc: "mass without propellant" },
        Param { name: "propellant_mass", default: "300 kg", range: Range::Positive, doc: "propellant at launch" },
        Param { name: "exhaust_velocity", default: "2500 m/s", range: Range::Positive, doc: "effective exhaust velocity" },
        Param { name: "burn_rate", default: "10 kg/s", range: Range::Positive, doc: "propellant burnt per unit of time" },
        Param { name: "gravity", default: "9.80665 m/s^2", range: Range::NonNegative, doc: "gravitational acceleration" },
    ],
    states: &[Field("h", "m", "height"), Field("v", "m/s", "velocity, positive upwards"), Field("m", "kg", "mass")],
    derived: &[Field("thrust", "N", "thrust")],
    renamed: &[],
    cases: &[
        Case { name: "flight and fall", set: &[], tolerance: 1e-7 },
        Case { name: "free space", set: &[("gravity", "0 m/s^2")], tolerance: 1e-7 },
    ],
};

fn burn_time(p: &[f64]) -> f64 {
    p[1] / p[3]
}

fn burning(p: &[f64], t: f64) -> [f64; 3] {
    let m0 = p[0] + p[1];
    let m = m0 - p[3] * t;
    let log = (m0 / m).ln();
    [p[2] * (t - m / p[3] * log) - p[4] * t * t / 2.0, p[2] * log - p[4] * t, m]
}

impl Model for Rocket {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn check(&self, p: &[f64]) -> Result<()> {
        if p[2] * p[3] <= p[4] * (p[0] + p[1]) {
            return err("the thrust is not greater than the weight, so the rocket does not lift off");
        }
        Ok(())
    }

    fn initial(&self, p: &[f64]) -> (Vec<f64>, u32) {
        (vec![0.0, 0.0, p[0] + p[1]], BURN)
    }

    fn rhs(&self, p: &[f64], phase: u32, _: f64, y: &[f64], dy: &mut [f64]) {
        let q = if phase == BURN { p[3] } else { 0.0 };
        dy.copy_from_slice(&[y[1], p[2] * q / y[2] - p[4], -q]);
    }

    fn duration(&self, p: &[f64]) -> f64 {
        let t = burn_time(p);
        if p[4] == 0.0 {
            return 1.5 * t;
        }
        let [h, v, _] = burning(p, t);
        t + 1.01 * (v + (v * v + 2.0 * p[4] * h).sqrt()) / p[4]
    }

    fn derived(&self, p: &[f64], phase: u32, _: f64, _: &[f64]) -> Vec<f64> {
        vec![if phase == BURN { p[2] * p[3] } else { 0.0 }]
    }

    fn events(&self) -> &'static [&'static str] {
        &["burnout", "highest point", "landing"]
    }

    fn event(&self, p: &[f64], phase: u32, i: usize, _: f64, y: &[f64]) -> f64 {
        match i {
            0 if phase == BURN => y[2] - p[0],
            1 if phase == COAST && p[4] > 0.0 => y[1],
            2 if phase == COAST => y[0],
            _ => 1.0,
        }
    }

    fn on_event(&self, p: &[f64], _: u32, i: usize, _: f64, y: &[f64]) -> Action {
        match i {
            0 => Action::Reset(vec![y[0], y[1], p[0]], COAST),
            1 => Action::Continue,
            _ => Action::Stop,
        }
    }

    fn exact(&self, p: &[f64], t: f64) -> Option<Vec<f64>> {
        let tb = burn_time(p);
        let [h, v, m] = burning(p, t.min(tb));
        let c = (t - tb).max(0.0);
        Some(vec![h + v * c - p[4] * c * c / 2.0, v - p[4] * c, m])
    }

    fn summary(&self, p: &[f64], tr: &Trajectory) -> Vec<Scalar> {
        let mut out = vec![
            scalar("ideal_delta_v", p[2] * ((p[0] + p[1]) / p[0]).ln(), "m/s", "velocity gain without gravity (Tsiolkovsky)"),
            scalar("thrust", p[2] * p[3], "N", "thrust while burning"),
        ];
        if p[4] > 0.0 {
            out.push(scalar("thrust_to_weight", p[2] * p[3] / (p[4] * (p[0] + p[1])), "1", "at lift-off"));
        }
        if let Some(e) = tr.event(0) {
            out.push(scalar("burnout_time", e.t, "s", "time of burnout"));
            out.push(scalar("burnout_speed", e.y[1], "m/s", "speed at burnout"));
            out.push(scalar("burnout_height", e.y[0], "m", "height at burnout"));
        }
        if let Some(e) = tr.event(1) {
            out.push(scalar("max_height", e.y[0], "m", "greatest height"));
        }
        if let Some(e) = tr.event(2) {
            out.push(scalar("flight_time", e.t, "s", "time of landing"));
        }
        out
    }

    fn warnings(&self, p: &[f64], tr: &Trajectory) -> Vec<String> {
        let top = tr.y.iter().map(|y| y[0]).fold(0.0, f64::max);
        let mut out = Vec::new();
        if p[4] > 0.0 && top > 6e4 {
            out.push("heights above 60 km: gravity is weaker there by more than 2 %".into());
        }
        if p[4] > 0.0 && tr.y.iter().any(|y| y[1].abs() > 100.0 && y[0] < 2e4) {
            out.push("fast flight through the lower atmosphere: real air resistance would matter".into());
        }
        out
    }
}
