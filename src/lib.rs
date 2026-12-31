//! physiqz: a physics simulation engine.
//!
//! Layers, from the bottom up:
//!
//! * [`core`]: units, constants, solvers, scenarios and analyses. Knows no physics branch.
//! * One module per branch of physics (now [`mechanics`]). A branch depends on `core` only,
//!   never on another branch.
//! * [`api`]: JSON in, JSON out. Every front end (CLI, Python, web, phone) goes through it.

pub mod api;
#[cfg(feature = "cli")]
pub mod cli;
pub mod core;
#[cfg(feature = "mechanics")]
pub mod mechanics;

use crate::core::model::Model;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Every model of every enabled branch. A new branch is registered here and nowhere else.
pub fn models() -> Vec<&'static dyn Model> {
    #[allow(unused_mut)]
    let mut all: Vec<&'static dyn Model> = Vec::new();
    #[cfg(feature = "mechanics")]
    all.extend(mechanics::models());
    all
}
