//! JSON in, JSON out: the one entrance every front end uses.
//!
//! A scenario may be given as TOML or JSON text. Numbers that do not exist are `null`.

use crate::core::error::{Error, Result};
use crate::core::model::{find, Model};
use crate::core::scenario::{template as scenario_template, Scenario};
use crate::core::problem::Problem;
use crate::core::{analysis, constants, quantities, question, study, units};
use crate::{models, VERSION};
use serde::Serialize;
use serde_json::{json, Value};

fn value(x: impl Serialize) -> Result<Value> {
    serde_json::to_value(x).map_err(|e| Error(e.to_string()))
}

pub fn load(text: &str) -> Result<(Scenario, Box<dyn Problem>)> {
    let mut scenario = Scenario::parse(text)?;
    let problem = crate::problem(&scenario)?;
    scenario.model = problem.id().into();
    Ok((scenario, problem))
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

/// A scenario file to start from, for a model or, with `setup` or `circuit`, for something put together from parts.
pub fn template(id: &str) -> Result<String> {
    #[cfg(feature = "assembly")]
    if ["setup", "assembly", crate::assembly::ID].contains(&id) {
        return Ok(crate::assembly::TEMPLATE.into());
    }
    #[cfg(feature = "circuit")]
    if ["circuit", crate::circuit::ID].contains(&id) {
        return Ok(crate::circuit::TEMPLATE.into());
    }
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
    let (scenario, problem) = load(text)?;
    with_origin(&scenario, value(problem.run(&problem.values(), &scenario.settings()?)?)?)
}

pub fn sweep(text: &str) -> Result<Value> {
    let (scenario, problem) = load(text)?;
    with_origin(&scenario, value(analysis::sweep(problem.as_ref(), &scenario)?)?)
}

pub fn uncertainty(text: &str) -> Result<Value> {
    let (scenario, problem) = load(text)?;
    with_origin(&scenario, value(analysis::uncertainty(problem.as_ref(), &scenario)?)?)
}

/// Check a scenario without running it; returns it in its normal form.
pub fn check(text: &str) -> Result<Value> {
    let (scenario, problem) = load(text)?;
    problem.check(&problem.values())?;
    scenario.settings()?;
    if scenario.sweep.is_some() {
        scenario.sweep_values(problem.as_ref())?;
    }
    value(&scenario)
}

/// Values of the unknowns that reach the targets of [solve].
pub fn solve(text: &str) -> Result<Value> {
    let (scenario, problem) = load(text)?;
    with_origin(&scenario, value(study::solve(problem.as_ref(), &scenario)?)?)
}

/// Values of the unknowns that are best for the goal of [optimum].
pub fn optimize(text: &str) -> Result<Value> {
    let (scenario, problem) = load(text)?;
    with_origin(&scenario, value(study::optimize(problem.as_ref(), &scenario)?)?)
}

/// What happens where over the two parameters of [map].
pub fn map(text: &str) -> Result<Value> {
    let (scenario, problem) = load(text)?;
    with_origin(&scenario, value(study::map(problem.as_ref(), &scenario)?)?)
}

/// Values of the unknowns that fit the data of [fit].
pub fn fit(text: &str) -> Result<Value> {
    let (scenario, problem) = load(text)?;
    with_origin(&scenario, value(study::fit(problem.as_ref(), &scenario)?)?)
}

pub fn lyapunov(text: &str) -> Result<Value> {
    let (scenario, problem) = load(text)?;
    with_origin(&scenario, value(problem.lyapunov(&problem.values(), &scenario.settings()?)?)?)
}

/// Exercises with answers after [question].
pub fn questions(text: &str) -> Result<Value> {
    let (scenario, problem) = load(text)?;
    with_origin(&scenario, value(question::paper(problem.as_ref(), &scenario)?)?)
}

/// The scenario in TOML.
pub fn to_toml(text: &str) -> Result<String> {
    load(text)?.0.to_toml()
}

/// Topics of textbook problems, all or those that fit the words.
#[cfg(feature = "problems")]
pub fn topics(words: &str) -> Value {
    crate::problems::topics(words)
}

/// One topic: equations, quantities, examples. Several are joined with `+`.
#[cfg(feature = "problems")]
pub fn topic(id: &str) -> Result<Value> {
    crate::problems::topic(id)
}

/// Solve a textbook problem: {"topic", "given", "find", "equations"}.
#[cfg(feature = "problems")]
pub fn problem(text: &str) -> Result<Value> {
    let mut out = json!({"physiqz": VERSION});
    if let (Value::Object(out), Value::Object(result)) = (&mut out, crate::problems::solve(text)?) {
        out.extend(result);
    }
    Ok(out)
}

/// A solved problem written out: as `text`, `markdown` or `latex`, in `en` or `tr`.
#[cfg(feature = "problems")]
pub fn worked(text: &str, form: &str, language: &str) -> Result<String> {
    use crate::problems::report::{render, Form, Language};
    let form = match form {
        "text" => Form::Text,
        "markdown" => Form::Markdown,
        "latex" => Form::Latex,
        _ => return crate::core::error::err(format!("unknown form '{form}'; there are text, markdown and latex")),
    };
    Ok(render(&crate::problems::solve(text)?, form, Language::new(language)?, true))
}

/// The answer of a problem as a curve over one of its givens.
#[cfg(feature = "problems")]
pub fn curve(text: &str, name: &str, from: f64, to: f64, points: usize) -> Result<Value> {
    crate::problems::vary(text, name, from, to, points)
}

/// An exercise with its solution; the same seed gives the same numbers.
#[cfg(feature = "problems")]
pub fn practice(topic: &str, seed: u64) -> Result<Value> {
    crate::problems::practice(topic, seed)
}

pub fn validate() -> Result<Value> {
    value(crate::validate()?)
}

/// The cores and the laws each of them owns.
pub fn cores() -> Result<Value> {
    value(crate::cores())
}

/// The common dictionary of quantities.
pub fn quantities() -> Result<Value> {
    value(quantities::QUANTITIES)
}

pub fn constants() -> Result<Value> {
    value(constants::CONSTANTS)
}

pub fn convert(quantity: &str, unit: &str) -> Result<f64> {
    units::convert(quantity, unit)
}
