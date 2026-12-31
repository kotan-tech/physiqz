//! Classical mechanics.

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
