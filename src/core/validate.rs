//! Checks every model against its closed-form solutions and conservation laws.

use super::error::Result;
use super::model::{resolve, Model};
use super::sim::{run, Settings};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub model: &'static str,
    pub case: &'static str,
    /// "exact solution" or the name of a conserved quantity.
    pub against: &'static str,
    pub error: f64,
    pub tolerance: f64,
    pub passed: bool,
}

pub fn validate(models: &[&'static dyn Model]) -> Result<Vec<Check>> {
    let mut out = Vec::new();
    for model in models {
        let info = model.info();
        for case in info.cases {
            let (p, _) = resolve(info, case.set.iter().copied())?;
            let checks = run(*model, &p, &Settings::default())?.checks;
            let exact = checks.exact_solution_error.map(|e| ("exact solution", e));
            let conserved = checks.conserved.iter().map(|d| (d.name, d.max_relative_drift));
            out.extend(exact.into_iter().chain(conserved).map(|(against, error)| Check {
                model: info.id,
                case: case.name,
                against,
                error,
                tolerance: case.tolerance,
                passed: error <= case.tolerance,
            }));
        }
    }
    Ok(out)
}
