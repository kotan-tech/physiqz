//! What every engine core offers to the analyses and front ends: something with parameters that
//! can be run. Sweeps, uncertainty and whatever follows are written once, against this.

use super::error::{err, hint, Error, Result};
use super::model::{self, Model, Range};
use super::scenario::Scenario;
use super::sim::{self, Run, Settings};
use super::units::Dim;
use std::borrow::Cow;

/// A name known when the engine was built, or one the user chose.
pub type Name = Cow<'static, str>;

#[derive(Debug, Clone)]
pub struct Parameter {
    pub name: Name,
    /// SI unit for display.
    pub unit: String,
    pub dim: Dim,
    pub value: f64,
    pub sigma: f64,
    pub range: Range,
    pub doc: Name,
}

pub trait Problem: Sync {
    fn id(&self) -> &'static str;
    fn title(&self) -> &str;
    fn parameters(&self) -> &[Parameter];
    /// Conditions beyond the range of each parameter.
    fn check(&self, p: &[f64]) -> Result<()>;
    fn run(&self, p: &[f64], settings: &Settings) -> Result<Run>;

    fn values(&self) -> Vec<f64> {
        self.parameters().iter().map(|p| p.value).collect()
    }

    fn lyapunov(&self, _p: &[f64], _settings: &Settings) -> Result<sim::Lyapunov> {
        err(format!("the Lyapunov exponent is not available for {} yet", self.id()))
    }

    fn index(&self, name: &str) -> Result<usize> {
        self.parameters().iter().position(|p| p.name == name).ok_or_else(|| {
            let names = self.parameters().iter().map(|p| p.name.as_ref());
            Error(format!("{} has no parameter '{name}'{}", self.id(), hint(name, names)))
        })
    }
}

/// A closed model with the parameters of a scenario.
pub struct ModelProblem {
    model: &'static dyn Model,
    parameters: Vec<Parameter>,
}

impl ModelProblem {
    pub fn new(model: &'static dyn Model, scenario: &Scenario) -> Result<Self> {
        let info = model.info();
        if scenario.setup.is_some() {
            return err(format!("{} is a complete model and takes no [setup]", info.id));
        }
        let (values, sigmas) = scenario.resolve(info)?;
        let parameters = info
            .params
            .iter()
            .zip(values.into_iter().zip(sigmas))
            .map(|(p, (value, sigma))| Parameter {
                name: p.name.into(),
                unit: p.si_unit(),
                dim: p.dim(),
                value,
                sigma,
                range: p.range,
                doc: p.doc.into(),
            })
            .collect();
        Ok(ModelProblem { model, parameters })
    }
}

impl Problem for ModelProblem {
    fn id(&self) -> &'static str {
        self.model.info().id
    }
    fn title(&self) -> &str {
        self.model.info().title
    }
    fn parameters(&self) -> &[Parameter] {
        &self.parameters
    }
    fn check(&self, p: &[f64]) -> Result<()> {
        self.model.check(p)
    }
    fn run(&self, p: &[f64], settings: &Settings) -> Result<Run> {
        sim::run(self.model, p, settings)
    }
    fn lyapunov(&self, p: &[f64], settings: &Settings) -> Result<sim::Lyapunov> {
        sim::lyapunov(self.model, p, settings)
    }
    fn index(&self, name: &str) -> Result<usize> {
        model::param_index(self.model.info(), name)
    }
}
