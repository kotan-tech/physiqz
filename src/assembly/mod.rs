//! Problems assembled from parts: rigid bodies in a plane, joined by springs, rods, ropes,
//! pulleys, hinges, sliders, gears and motors, touching and rubbing against each other.
//!
//! The equations are not written by hand for each problem. Every connection states one relation
//! between velocities ([`links`]); its Jacobian and its acceleration term follow by automatic
//! differentiation. Contacts are not smoothed: each is open, sticking or sliding ([`modes`]), the
//! equations are smooth in between, and every change is located in time ([`run`]).

mod geometry;
mod linear;
mod links;
mod modes;
mod run;
mod setup;
mod world;

use crate::core::problem::Problem;
use crate::core::registry::{CoreInfo, Role};
use crate::core::error::Result;
use crate::core::scenario::Scenario;

pub const ID: &str = "assembly.planar";

pub const CORE: CoreInfo = CoreInfo {
    id: "assembly",
    title: "Assemblies of rigid bodies in a plane",
    role: Role::Core,
    owns: &[
        "motion of rigid bodies in a plane",
        "uniform gravity",
        "linear springs and dampers",
        "quadratic and linear drag of a body",
        "inextensible ropes and ideal pulleys",
        "joints, gears and belts",
        "dry friction (Coulomb)",
        "impact with restitution (Newton)",
    ],
    validity: &[
        "bodies do not deform; impacts take no time",
        "motion in one plane",
        "speeds below 1 % of the speed of light",
        "ropes, rods and springs have no mass",
    ],
};

/// The problem described by the [setup] of a scenario.
pub fn problem(scenario: &Scenario) -> Result<Box<dyn Problem>> {
    Ok(Box::new(setup::SetupProblem::new(scenario)?))
}

/// A commented example to start from.
pub const TEMPLATE: &str = include_str!("template.toml");
