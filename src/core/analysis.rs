//! Many runs of one scenario: parameter sweeps and Monte Carlo uncertainty propagation.

use super::error::{err, Error, Result};
use super::model::Scalar;
use super::problem::{Name, Problem};
use super::rng::Rng;
use super::scenario::Scenario;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Series {
    pub name: Name,
    pub unit: Name,
    pub description: Name,
    /// NaN (null in JSON) where a run does not produce this quantity.
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SweepResult {
    pub model: &'static str,
    pub parameter: Series,
    pub summary: Vec<Series>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Spread {
    pub name: Name,
    pub unit: Name,
    pub description: Name,
    /// Result at the central parameter values.
    pub nominal: f64,
    pub mean: f64,
    pub std_dev: f64,
    /// 2.5 % and 97.5 % quantiles.
    pub low: f64,
    pub high: f64,
    /// Runs that produced this quantity.
    pub count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct UncertaintyResult {
    pub model: &'static str,
    pub samples: usize,
    pub seed: u64,
    pub summary: Vec<Spread>,
    pub warnings: Vec<String>,
}

pub fn sweep(problem: &dyn Problem, scenario: &Scenario) -> Result<SweepResult> {
    let p = problem.values();
    let settings = scenario.settings()?;
    let (index, values) = scenario.sweep_values(problem)?;
    let spec = &problem.parameters()[index];
    let runs = parallel(values.len(), |k| {
        let mut p = p.clone();
        p[index] = values[k];
        problem.run(&p, &settings)
            .map_err(|e| Error(format!("at {} = {} (SI): {e}", spec.name, values[k])))
    })?;
    let mut warnings: Vec<String> = Vec::new();
    for w in runs.iter().flat_map(|r| &r.warnings) {
        if !warnings.contains(w) && warnings.len() < 20 {
            warnings.push(w.clone());
        }
    }
    let summaries: Vec<Vec<Scalar>> = runs.into_iter().map(|r| r.summary).collect();
    Ok(SweepResult {
        model: problem.id(),
        parameter: Series {
            name: spec.name.clone(),
            unit: spec.unit.clone().into(),
            description: spec.doc.clone(),
            values,
        },
        summary: collect(&summaries)
            .into_iter()
            .map(|(s, values)| Series {
                name: s.name,
                unit: s.unit,
                description: s.description,
                values,
            })
            .collect(),
        warnings,
    })
}

pub fn uncertainty(problem: &dyn Problem, scenario: &Scenario) -> Result<UncertaintyResult> {
    let p = problem.values();
    let sigma: Vec<f64> = problem.parameters().iter().map(|s| s.sigma).collect();
    let settings = scenario.settings()?;
    let spec = scenario.uncertainty.clone().unwrap_or_default();
    if !(10..=1_000_000).contains(&spec.samples) {
        return err("uncertainty 'samples' must be from 10 to 1000000");
    }
    if sigma.iter().all(|s| *s == 0.0) {
        return err("no parameter has an uncertainty; write one like \"20 +/- 0.1 m/s\"");
    }
    let nominal = problem.run(&p, &settings)?.summary;
    let runs = parallel(spec.samples, |k| {
        let mut rng = Rng::new(spec.seed, k as u64);
        let mut redrawn = 0usize;
        // A draw outside the allowed range of a parameter is not physical and is drawn again.
        let mut q = p.clone();
        for attempt in 0.. {
            for i in 0..p.len() {
                q[i] = if sigma[i] > 0.0 { p[i] + sigma[i] * rng.normal() } else { p[i] };
            }
            let ok = problem.parameters().iter().zip(&q).all(|(s, v)| s.range.contains(*v));
            if ok && problem.check(&q).is_ok() {
                break;
            }
            redrawn += 1;
            if attempt == 1000 {
                return err("the uncertainties are too large: almost every draw is outside the model's range");
            }
        }
        Ok((problem.run(&q, &settings)?.summary, redrawn))
    })?;
    let redrawn: usize = runs.iter().map(|r| r.1).sum();
    let summaries: Vec<Vec<Scalar>> = runs.into_iter().map(|r| r.0).collect();
    let mut warnings = Vec::new();
    if redrawn > 0 {
        warnings.push(format!(
            "{redrawn} draws were outside the allowed parameter range and were drawn again; \
             the input distributions are truncated"
        ));
    }
    let summary = collect(&summaries)
        .into_iter()
        .map(|(s, values)| {
            let mut v: Vec<f64> = values.into_iter().filter(|x| x.is_finite()).collect();
            v.sort_by(f64::total_cmp);
            let n = v.len() as f64;
            // Running mean: exact when all values are equal.
            let mean = v.iter().enumerate().fold(0.0, |m, (k, x)| m + (x - m) / (k + 1) as f64);
            let var = v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0);
            if v.len() < spec.samples {
                warnings.push(format!("'{}' exists in {} of {} runs only", s.name, v.len(), spec.samples));
            }
            let nominal = nominal.iter().find(|x| x.name == s.name).map_or(f64::NAN, |x| x.value);
            Spread {
                name: s.name,
                unit: s.unit,
                description: s.description,
                nominal,
                mean,
                std_dev: var.sqrt(),
                low: quantile(&v, 0.025),
                high: quantile(&v, 0.975),
                count: v.len(),
            }
        })
        .collect();
    Ok(UncertaintyResult { model: problem.id(), samples: spec.samples, seed: spec.seed, summary, warnings })
}

/// Linear interpolation between order statistics (the default of NumPy and R).
fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let x = q * (sorted.len() - 1) as f64;
    let (i, f) = (x.floor() as usize, x.fract());
    sorted[i] + f * (sorted[(i + 1).min(sorted.len() - 1)] - sorted[i])
}

/// One series per summary quantity seen in any run.
fn collect(runs: &[Vec<Scalar>]) -> Vec<(Scalar, Vec<f64>)> {
    let mut out: Vec<(Scalar, Vec<f64>)> = Vec::new();
    for (k, run) in runs.iter().enumerate() {
        for s in run {
            let at = out.iter().position(|(o, _)| o.name == s.name).unwrap_or_else(|| {
                out.push((s.clone(), vec![f64::NAN; runs.len()]));
                out.len() - 1
            });
            out[at].1[k] = s.value;
        }
    }
    out
}

/// Evaluate `f(0..n)` on all cores; the order, and the error reported, do not depend on timing.
pub(crate) fn parallel<T: Send>(n: usize, f: impl Fn(usize) -> Result<T> + Sync) -> Result<Vec<T>> {
    let threads = if cfg!(target_family = "wasm") {
        1
    } else {
        std::thread::available_parallelism().map_or(1, |c| c.get()).min(n)
    };
    if threads <= 1 {
        return (0..n).map(f).collect();
    }
    let chunk = n.div_ceil(threads);
    let f = &f;
    let parts: Vec<Result<Vec<T>>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..n)
            .step_by(chunk)
            .map(|start| scope.spawn(move || (start..(start + chunk).min(n)).map(f).collect()))
            .collect();
        handles.into_iter().map(|h| h.join().expect("a worker thread panicked")).collect()
    });
    let mut out = Vec::with_capacity(n);
    for part in parts {
        out.extend(part?);
    }
    Ok(out)
}
