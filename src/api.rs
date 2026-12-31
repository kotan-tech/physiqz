//! JSON in, JSON out: the one entrance every front end uses.
//!
//! A scenario may be given as TOML or JSON text. Numbers that do not exist are `null`.

use crate::core::error::{Error, Result};
use crate::core::model::{find, Model};
use crate::core::scenario::{template as scenario_template, Scenario};
use crate::core::{analysis, constants, sim, units, validate as checks};
use crate::{models, VERSION};
use serde::Serialize;
use serde_json::{json, Value};

fn value(x: impl Serialize) -> Result<Value> {
    serde_json::to_value(x).map_err(|e| Error(e.to_string()))
}

pub fn load(text: &str) -> Result<(Scenario, &'static dyn Model)> {
    let mut scenario = Scenario::parse(text)?;
    let model = find(&models(), &scenario.model)?;
    scenario.model = model.info().id.into();
    Ok((scenario, model))
}

fn describe(model: &dyn Model) -> Value {
    let i = model.info();
    let fields = |list: &[crate::core::model::Field]| -> Vec<Value> {
        list.iter().map(|f| json!({"name": f.0, "unit": f.1, "description": f.2})).collect()
    };
    json!({
        "id": i.id,
        "title": i.title,
        "equations": i.equations,
        "assumptions": i.assumptions,
        "references": i.references,
        "parameters": i.params.iter().map(|p| json!({
            "name": p.name,
            "default": p.default,
            "unit": p.si_unit(),
            "range": p.range.describe(),
            "description": p.doc,
        })).collect::<Vec<_>>(),
        "states": fields(i.states),
        "derived": fields(i.derived),
        "events": model.events(),
    })
}

pub fn list_models() -> Value {
    models().iter().map(|m| describe(*m)).collect()
}

pub fn model(id: &str) -> Result<Value> {
    Ok(describe(find(&models(), id)?))
}

pub fn template(id: &str) -> Result<String> {
    Ok(scenario_template(find(&models(), id)?.info()))
}

/// The version and the full scenario travel with every result, so that it can be repeated.
fn with_origin(scenario: &Scenario, result: Value) -> Result<Value> {
    let mut out = json!({"physiqz": VERSION, "scenario": value(scenario)?});
    if let (Value::Object(out), Value::Object(result)) = (&mut out, result) {
        out.extend(result);
    }
    Ok(out)
}

pub fn run(text: &str) -> Result<Value> {
    let (scenario, model) = load(text)?;
    let (p, _) = scenario.resolve(model.info())?;
    with_origin(&scenario, value(sim::run(model, &p, &scenario.settings()?)?)?)
}

pub fn sweep(text: &str) -> Result<Value> {
    let (scenario, model) = load(text)?;
    with_origin(&scenario, value(analysis::sweep(model, &scenario)?)?)
}

pub fn uncertainty(text: &str) -> Result<Value> {
    let (scenario, model) = load(text)?;
    with_origin(&scenario, value(analysis::uncertainty(model, &scenario)?)?)
}

/// Check a scenario without running it; returns it in its normal form.
pub fn check(text: &str) -> Result<Value> {
    let (scenario, model) = load(text)?;
    let (p, _) = scenario.resolve(model.info())?;
    model.check(&p)?;
    scenario.settings()?;
    if scenario.sweep.is_some() {
        scenario.sweep_values(model.info())?;
    }
    value(&scenario)
}

pub fn validate() -> Result<Value> {
    value(checks::validate(&models())?)
}

pub fn constants() -> Result<Value> {
    value(constants::CONSTANTS)
}

pub fn convert(quantity: &str, unit: &str) -> Result<f64> {
    units::convert(quantity, unit)
}
