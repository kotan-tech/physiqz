//! The scenario file: a complete, versioned description of an experiment, in TOML or JSON.

use super::error::{err, Error, Result};
use super::model::{resolve, Info};
use super::problem::Problem;
use super::ode::Method;
use super::{question, study};
use super::sim::Settings;
use super::units::parse_quantity;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Raised only when an old file could no longer be read as it was meant.
pub const FORMAT: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Number(f64),
    Text(String),
}

impl Value {
    pub fn text(&self) -> String {
        match self {
            Value::Number(n) => n.to_string(),
            Value::Text(s) => s.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub format: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub model: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parameters: BTreeMap<String, Value>,
    /// Bodies and connections, for the cores that assemble a problem from parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<serde_json::Value>,
    #[serde(default)]
    pub solver: Solver,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sweep: Option<Sweep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncertainty: Option<Uncertainty>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solve: Option<study::Solve>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optimum: Option<study::Optimum>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<study::Map>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<study::Fit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<question::Question>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Solver {
    pub method: Method,
    pub rtol: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<String>,
    pub samples: usize,
}

impl Default for Solver {
    fn default() -> Self {
        let s = Settings::default();
        Solver { method: s.method, rtol: s.rtol, step: None, duration: None, samples: s.samples }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Spacing {
    #[default]
    Linear,
    Log,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sweep {
    pub parameter: String,
    pub from: Value,
    pub to: Value,
    pub steps: usize,
    #[serde(default)]
    pub spacing: Spacing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Uncertainty {
    pub samples: usize,
    pub seed: u64,
}

impl Default for Uncertainty {
    fn default() -> Self {
        Uncertainty { samples: 1000, seed: 1 }
    }
}

impl Scenario {
    /// Read TOML, or JSON if the text starts with `{`.
    pub fn parse(text: &str) -> Result<Scenario> {
        let text = text.trim_start_matches('\u{feff}');
        let scenario: Scenario = if text.trim_start().starts_with('{') {
            serde_json::from_str(text).map_err(|e| Error(format!("scenario: {e}")))?
        } else {
            toml::from_str(text).map_err(|e| Error(format!("scenario: {}", e.to_string().trim_end())))?
        };
        if scenario.format != FORMAT {
            return err(format!(
                "scenario format {} is not supported; this version reads format {FORMAT}",
                scenario.format
            ));
        }
        Ok(scenario)
    }

    pub fn to_toml(&self) -> Result<String> {
        toml::to_string_pretty(self).map_err(|e| Error(format!("scenario: {e}")))
    }

    pub fn resolve(&self, info: &Info) -> Result<(Vec<f64>, Vec<f64>)> {
        let texts: Vec<(&str, String)> =
            self.parameters.iter().map(|(k, v)| (k.as_str(), v.text())).collect();
        resolve(info, texts.iter().map(|(k, v)| (*k, v.as_str())))
    }

    pub fn settings(&self) -> Result<Settings> {
        let time = |name: &str, text: &Option<String>| -> Result<Option<f64>> {
            let Some(text) = text else { return Ok(None) };
            let q = parse_quantity(text).map_err(|e| Error(format!("solver '{name}': {e}")))?;
            if q.dim.0 != [0, 0, 1, 0, 0, 0, 0] || q.value <= 0.0 {
                return err(format!("solver '{name}' must be a time greater than 0, for example '10 s'"));
            }
            Ok(Some(q.value))
        };
        let s = &self.solver;
        if !(1e-13..=1e-2).contains(&s.rtol) {
            return err("solver 'rtol' must be from 1e-13 to 1e-2");
        }
        if !(2..=1_000_000).contains(&s.samples) {
            return err("solver 'samples' must be from 2 to 1000000");
        }
        Ok(Settings {
            method: s.method,
            rtol: s.rtol,
            step: time("step", &s.step)?,
            duration: time("duration", &s.duration)?,
            samples: s.samples,
        })
    }

    /// Index of the swept parameter and its SI values.
    pub fn sweep_values(&self, problem: &dyn Problem) -> Result<(usize, Vec<f64>)> {
        let Some(sweep) = &self.sweep else {
            return err("the scenario has no [sweep] section");
        };
        let index = problem.index(&sweep.parameter)?;
        let spec = &problem.parameters()[index];
        let bound = |v: &Value| -> Result<f64> {
            let q = parse_quantity(&v.text()).map_err(|e| Error(format!("sweep: {e}")))?;
            if q.dim != spec.dim {
                return err(format!("sweep: '{}' has the dimension {}, expected {}", v.text(), q.dim.si(), spec.dim.si()));
            }
            if !spec.range.contains(q.value) {
                return err(format!("sweep: '{}' must be {}", spec.name, spec.range.describe()));
            }
            Ok(q.value)
        };
        let (a, b) = (bound(&sweep.from)?, bound(&sweep.to)?);
        if !(2..=100_000).contains(&sweep.steps) {
            return err("sweep 'steps' must be from 2 to 100000");
        }
        let log = sweep.spacing == Spacing::Log;
        if log && (a <= 0.0 || b <= 0.0) {
            return err("a logarithmic sweep needs bounds greater than 0");
        }
        let last = sweep.steps - 1;
        let values = (0..=last).map(|k| match k {
            0 => a,
            k if k == last => b,
            k if log => a * (b / a).powf(k as f64 / last as f64),
            k => a + (b - a) * k as f64 / last as f64,
        });
        Ok((index, values.collect()))
    }
}

/// A commented starting point for `info`, with every parameter at its default.
pub fn template(info: &Info) -> String {
    let mut out = format!(
        "format = {FORMAT}\ntitle = \"{}\"\nmodel = \"{}\"\n\n[parameters]\n",
        info.title, info.id
    );
    let pad = info.params.iter().map(|p| p.name.len() + p.default.len()).max().unwrap_or(0);
    for p in info.params {
        let gap = " ".repeat(pad - p.name.len() - p.default.len());
        out += &format!("{} = \"{}\"{gap}  # {}\n", p.name, p.default, p.doc);
    }
    out + "\n[solver]\nmethod = \"dopri5\"  # dopri5, rk4, verlet, yoshida4, radau\nrtol = 1e-9\nsamples = 201\n\
           # duration = \"10 s\"\n# step = \"1 ms\"        # required by rk4, verlet and yoshida4\n"
}
