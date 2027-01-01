//! Classical mechanics: single problems, each solved on its own from its textbook equations and
//! checked against a closed solution. They are the independent references for the cores.

mod bouncing_ball;
mod coupled_oscillators;
mod double_pendulum;
mod incline;
mod kepler;
mod oscillator;
mod pendulum;
mod projectile;
mod rigid_body;
mod rocket;

use crate::core::model::Model;
use crate::core::registry::{CoreInfo, Role};

pub const CORE: CoreInfo = CoreInfo {
    id: "mechanics",
    title: "Single problems of classical mechanics",
    role: Role::Reference,
    owns: &[],
    validity: &["as each model states", "speeds below 1 % of the speed of light"],
};

pub fn models() -> Vec<&'static dyn Model> {
    vec![
        &projectile::Projectile,
        &incline::Incline,
        &bouncing_ball::BouncingBall,
        &rocket::Rocket,
        &oscillator::Oscillator,
        &coupled_oscillators::CoupledOscillators,
        &pendulum::Pendulum,
        &double_pendulum::DoublePendulum,
        &kepler::Kepler,
        &rigid_body::RigidBody,
    ]
}

/// Mean time between the first and last of several equally spaced events.
fn mean_interval(times: &[f64]) -> Option<f64> {
    (times.len() >= 2).then(|| (times[times.len() - 1] - times[0]) / (times.len() - 1) as f64)
}
