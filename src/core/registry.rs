//! Which core answers for what. A law of nature has exactly one owner; every other core that
//! needs it asks through the common ground, so that two cores cannot disagree about it.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Computes with laws it owns.
    Core,
    /// Solves single problems on its own, as an independent check of the cores.
    Reference,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct CoreInfo {
    pub id: &'static str,
    pub title: &'static str,
    pub role: Role,
    /// Laws this core is the only one to implement.
    pub owns: &'static [&'static str],
    /// Where its results hold.
    pub validity: &'static [&'static str],
}

/// Above this share of the speed of light, Newtonian cores refer to relativity.
pub const NEWTONIAN_SPEED: f64 = 0.01 * 299_792_458.0;

/// Laws claimed by more than one core; must be empty.
pub fn conflicts(cores: &[CoreInfo]) -> Vec<String> {
    let mut seen: Vec<(&str, &str)> = Vec::new();
    let mut out = Vec::new();
    for core in cores {
        for law in core.owns {
            if let Some((_, first)) = seen.iter().find(|(l, _)| l == law) {
                out.push(format!("'{law}' is owned by {first} and {}", core.id));
            }
            seen.push((law, core.id));
        }
    }
    out
}
