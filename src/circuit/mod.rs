//! Electric circuits of lumped parts: sources, resistors, capacitors, coils, transformers,
//! switches, fuses, lamps, semiconductors, amplifiers and motors.
//!
//! Every part states its own law and Kirchhoff's current law joins them ([`net`]). Together they
//! are a system of differential and algebraic equations, solved at once and implicitly
//! ([`dae`]), so that a diode or a coil beside a large resistor needs no special care. Where
//! something changes at once, a switch, a blown fuse, the edge of a pulse, charge and magnetic
//! flux are conserved across the change and the energy of the spark is accounted for ([`run`]).

mod dae;
mod net;
mod run;
mod text;

use crate::core::error::Result;
use crate::core::problem::Problem;
use crate::core::registry::{CoreInfo, Role};
use crate::core::scenario::Scenario;

pub const ID: &str = "circuit.lumped";

pub const CORE: CoreInfo = CoreInfo {
    id: "circuit",
    title: "Electric circuits of lumped parts",
    role: Role::Core,
    owns: &[
        "Kirchhoff's laws",
        "resistance (Ohm) and heat of a current (Joule)",
        "capacitors, coils and coupled coils",
        "diodes and transistors (Shockley, Ebers-Moll, square-law MOSFET)",
        "filament lamps and fuses",
        "electric motors: conversion of electric into mechanical power",
    ],
    validity: &[
        "parts are small against the wavelength of the signals",
        "wires have no resistance and no field",
        "semiconductors at 300 K, with a small fixed capacitance",
        "coils and transformers without saturation of the core",
    ],
};

/// The problem described by the [setup] of a scenario.
pub fn problem(scenario: &Scenario) -> Result<Box<dyn Problem>> {
    Ok(Box::new(text::CircuitProblem::new(scenario)?))
}

/// A commented example to start from.
pub const TEMPLATE: &str = include_str!("template.toml");
