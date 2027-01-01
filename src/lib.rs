//! physiqz: a physics simulation engine.
//!
//! Layers, from the bottom up:
//!
//! * [`core`]: units, constants, solvers, scenarios and analyses. Knows no branch of physics.
//! * Cores: one module each, now [`assembly`], [`circuit`] and the single problems in [`mechanics`]. A core
//!   depends on `core` only, never on another one. Each law of nature belongs to one of them; what
//!   they exchange goes through `core::ports` in the units and signs of `core::quantities`.
//! * [`problems`]: formulas of every branch as data, and a solver that shows each step.
//! * `overlap`: problems that several cores can solve, to hold them against each other.
//! * [`api`]: JSON in, JSON out. Every front end (CLI, Python, web, phone) goes through it.

pub mod api;
#[cfg(feature = "assembly")]
pub mod assembly;
#[cfg(feature = "circuit")]
pub mod circuit;
#[cfg(feature = "cli")]
pub mod cli;
pub mod core;
#[cfg(feature = "mechanics")]
pub mod mechanics;
#[cfg(all(feature = "assembly", feature = "mechanics"))]
mod overlap;
#[cfg(feature = "problems")]
pub mod problems;

use crate::core::error::{hint, Error, Result};
use crate::core::model::Model;
use crate::core::problem::{ModelProblem, Problem};
use crate::core::registry::CoreInfo;
use crate::core::scenario::Scenario;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Every model of every enabled branch. A new branch is registered here and nowhere else.
pub fn models() -> Vec<&'static dyn Model> {
    #[allow(unused_mut)]
    let mut all: Vec<&'static dyn Model> = Vec::new();
    #[cfg(feature = "mechanics")]
    all.extend(mechanics::models());
    all
}

/// Check every core against exact solutions, conservation laws and the other cores.
pub fn validate() -> Result<Vec<core::validate::Check>> {
    #[allow(unused_mut)]
    let mut checks = core::validate::validate(&models())?;
    #[cfg(all(feature = "assembly", feature = "mechanics"))]
    checks.extend(overlap::validate()?);
    Ok(checks)
}

/// Every enabled core, with the laws it owns.
pub fn cores() -> Vec<CoreInfo> {
    vec![
        #[cfg(feature = "mechanics")]
        mechanics::CORE,
        #[cfg(feature = "assembly")]
        assembly::CORE,
        #[cfg(feature = "circuit")]
        circuit::CORE,
        #[cfg(feature = "problems")]
        problems::CORE,
    ]
}

/// The problem a scenario describes, whichever core solves it.
pub fn problem(scenario: &Scenario) -> Result<Box<dyn Problem>> {
    #[cfg(feature = "assembly")]
    if scenario.model == assembly::ID || scenario.model == "assembly" {
        return assembly::problem(scenario);
    }
    #[cfg(feature = "circuit")]
    if scenario.model == circuit::ID || scenario.model == "circuit" {
        return circuit::problem(scenario);
    }
    let all = models();
    match core::model::find(&all, &scenario.model) {
        Ok(m) => Ok(Box::new(ModelProblem::new(m, scenario)?)),
        Err(Error(e)) if !e.contains("mean") => {
            Err(Error(format!("{e}{}", hint(&scenario.model, cores().iter().filter(|c| c.id != "problems").map(|c| c.id)))))
        }
        Err(e) => Err(e),
    }
}
