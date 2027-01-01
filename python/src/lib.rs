//! Python binding: passes JSON text through, all logic stays in the engine.

use physiqz::{api, core::error::Error};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

fn text(result: Result<impl ToString, Error>) -> PyResult<String> {
    result.map(|v| v.to_string()).map_err(|e| PyValueError::new_err(e.0))
}

#[pymodule]
mod _physiqz {
    use super::*;

    #[pymodule_export]
    const VERSION: &str = physiqz::VERSION;

    #[pyfunction]
    fn models() -> String {
        api::list_models().to_string()
    }
    #[pyfunction]
    fn model(id: &str) -> PyResult<String> {
        text(api::model(id))
    }
    #[pyfunction]
    fn template(id: &str) -> PyResult<String> {
        text(api::template(id))
    }
    #[pyfunction]
    fn check(py: Python<'_>, scenario: &str) -> PyResult<String> {
        text(py.detach(|| api::check(scenario)))
    }
    #[pyfunction]
    fn run(py: Python<'_>, scenario: &str) -> PyResult<String> {
        text(py.detach(|| api::run(scenario)))
    }
    #[pyfunction]
    fn sweep(py: Python<'_>, scenario: &str) -> PyResult<String> {
        text(py.detach(|| api::sweep(scenario)))
    }
    #[pyfunction]
    fn uncertainty(py: Python<'_>, scenario: &str) -> PyResult<String> {
        text(py.detach(|| api::uncertainty(scenario)))
    }
    #[pyfunction]
    fn solve(py: Python<'_>, scenario: &str) -> PyResult<String> {
        text(py.detach(|| api::solve(scenario)))
    }
    #[pyfunction]
    fn optimize(py: Python<'_>, scenario: &str) -> PyResult<String> {
        text(py.detach(|| api::optimize(scenario)))
    }
    #[pyfunction]
    fn map(py: Python<'_>, scenario: &str) -> PyResult<String> {
        text(py.detach(|| api::map(scenario)))
    }
    #[pyfunction]
    fn fit(py: Python<'_>, scenario: &str) -> PyResult<String> {
        text(py.detach(|| api::fit(scenario)))
    }
    #[pyfunction]
    fn lyapunov(py: Python<'_>, scenario: &str) -> PyResult<String> {
        text(py.detach(|| api::lyapunov(scenario)))
    }
    #[pyfunction]
    fn questions(py: Python<'_>, scenario: &str) -> PyResult<String> {
        text(py.detach(|| api::questions(scenario)))
    }
    #[pyfunction]
    fn to_toml(py: Python<'_>, scenario: &str) -> PyResult<String> {
        text(py.detach(|| api::to_toml(scenario)))
    }
    #[pyfunction]
    fn validate(py: Python<'_>) -> PyResult<String> {
        text(py.detach(api::validate))
    }
    #[pyfunction]
    fn cores() -> PyResult<String> {
        text(api::cores())
    }
    #[pyfunction]
    fn quantities() -> PyResult<String> {
        text(api::quantities())
    }
    #[pyfunction]
    fn constants() -> PyResult<String> {
        text(api::constants())
    }
    #[pyfunction]
    fn convert(quantity: &str, unit: &str) -> PyResult<f64> {
        api::convert(quantity, unit).map_err(|e| PyValueError::new_err(e.0))
    }
    #[pyfunction]
    fn topics(words: &str) -> String {
        api::topics(words).to_string()
    }
    #[pyfunction]
    fn topic(id: &str) -> PyResult<String> {
        text(api::topic(id))
    }
    #[pyfunction]
    fn problem(py: Python<'_>, ask: &str) -> PyResult<String> {
        text(py.detach(|| api::problem(ask)))
    }
    #[pyfunction]
    fn worked(py: Python<'_>, ask: &str, form: &str, language: &str) -> PyResult<String> {
        text(py.detach(|| api::worked(ask, form, language)))
    }
    #[pyfunction]
    fn curve(py: Python<'_>, ask: &str, name: &str, start: f64, stop: f64, points: usize) -> PyResult<String> {
        text(py.detach(|| api::curve(ask, name, start, stop, points)))
    }
    #[pyfunction]
    fn practice(topic: &str, seed: u64) -> PyResult<String> {
        text(api::practice(topic, seed))
    }
    #[pyfunction]
    fn cli(py: Python<'_>, args: Vec<String>) -> i32 {
        py.detach(|| physiqz::cli::run(args))
    }
}
