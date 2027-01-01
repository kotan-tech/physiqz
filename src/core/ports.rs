//! How cores exchange energy. In every domain the product of effort and flow is power, so a
//! connection between any two cores can be checked by one rule: what leaves one side arrives at
//! the other.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Domain {
    Translation,
    Rotation,
    Fluid,
    Electric,
    Thermal,
}

impl Domain {
    pub const ALL: [Domain; 5] =
        [Domain::Translation, Domain::Rotation, Domain::Fluid, Domain::Electric, Domain::Thermal];

    /// Units of effort and flow.
    pub fn units(self) -> (&'static str, &'static str) {
        match self {
            Domain::Translation => ("N", "m/s"),
            Domain::Rotation => ("N m", "rad/s"),
            Domain::Fluid => ("Pa", "m^3/s"),
            Domain::Electric => ("V", "A"),
            // Entropy flow, so that the product is power here as well.
            Domain::Thermal => ("K", "W/K"),
        }
    }
}

/// One side of a connection at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Port {
    pub domain: Domain,
    pub effort: f64,
    /// Positive into the core that reports it.
    pub flow: f64,
}

impl Port {
    pub fn power(self) -> f64 {
        self.effort * self.flow
    }
}

/// Where the energy of a run is. Every core that moves energy keeps one.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Ledger {
    pub kinetic: f64,
    pub potential: f64,
    /// Turned into heat since the start.
    pub heat: f64,
    /// Fed in from outside since the start.
    pub supplied: f64,
}

impl Ledger {
    /// Constant over a run if no energy is lost or made up.
    pub fn balance(self) -> f64 {
        self.kinetic + self.potential + self.heat - self.supplied
    }
    /// Size against which a deviation is measured.
    pub fn turnover(self) -> f64 {
        self.kinetic + self.potential.abs() + self.heat + self.supplied.abs()
    }
}
