//! Runs a model: steps, samples, events, and the comparison with exact results.

use super::error::{err, Error, Result};
use super::model::{Action, Event, Model, Scalar, Trajectory};
use super::ode::{Method, Segment, Stepper};
use super::problem::Name;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub method: Method,
    pub rtol: f64,
    pub step: Option<f64>,
    /// None: the model's own choice.
    pub duration: Option<f64>,
    pub samples: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { method: Method::Dopri5, rtol: 1e-9, step: None, duration: None, samples: 201 }
    }
}

const MAX_STEPS: usize = 20_000_000;
const MAX_EVENTS: usize = 100_000;

#[derive(Debug, Clone, Serialize)]
pub struct Column {
    pub name: Name,
    pub unit: Name,
    pub description: Name,
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EventRecord {
    pub name: Name,
    pub t: f64,
    /// Kind of event and who takes part, for front ends that say it in another language.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Drift {
    pub name: Name,
    /// Largest departure from the initial value, relative to the natural scale of the quantity.
    pub max_relative_drift: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Checks {
    /// Largest difference from the closed-form solution, relative to the largest value of each
    /// column; absent if the model has none for these parameters.
    pub exact_solution_error: Option<f64>,
    pub conserved: Vec<Drift>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Stats {
    pub method: Method,
    pub steps: usize,
    pub rejected_steps: usize,
    pub evaluations: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Run {
    pub model: &'static str,
    pub columns: Vec<Column>,
    pub summary: Vec<Scalar>,
    pub events: Vec<EventRecord>,
    pub checks: Checks,
    pub warnings: Vec<String>,
    pub solver: Stats,
}

pub fn run(model: &dyn Model, p: &[f64], settings: &Settings) -> Result<Run> {
    let info = model.info();
    model.check(p).map_err(|e| Error(format!("{}: {e}", info.id)))?;
    let end = settings.duration.unwrap_or_else(|| model.duration(p));
    let (mut tr, mut phases, mut solver) = integrate(model, p, settings, end, end)?;
    if settings.duration.is_none() && tr.stopped {
        // The model could only estimate when it would stop; spread the samples over the real time.
        let stop = tr.t[tr.t.len() - 1];
        if stop > 0.0 {
            (tr, phases, solver) = integrate(model, p, settings, end, stop)?;
        }
    }

    let mut columns = vec![Column {
        name: "t".into(),
        unit: "s".into(),
        description: "time".into(),
        values: tr.t.clone(),
    }];
    let states = info.states.iter().enumerate().map(|(i, f)| (f, tr.y.iter().map(|y| y[i]).collect()));
    let rows: Vec<Vec<f64>> =
        (0..tr.t.len()).map(|k| model.derived(p, phases[k], tr.t[k], &tr.y[k])).collect();
    let derived = info.derived.iter().enumerate().map(|(i, f)| (f, rows.iter().map(|r| r[i]).collect()));
    columns.extend(states.chain(derived).map(|(f, values)| Column {
        name: f.0.into(),
        unit: f.1.into(),
        description: f.2.into(),
        values,
    }));

    let mut warnings = model.warnings(p, &tr);
    let checks = checks(model, p, &tr);
    if checks.conserved.iter().any(|d| d.max_relative_drift > 1e-3) {
        warnings.push("a conserved quantity drifts by more than 0.1 %; tighten the solver settings".into());
    }
    Ok(Run {
        model: info.id,
        summary: model.summary(p, &tr),
        events: tr
            .events
            .iter()
            .map(|e| EventRecord { name: model.events()[e.index].into(), t: e.t, kind: None, parts: vec![] })
            .collect(),
        columns,
        checks,
        warnings,
        solver,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct Lyapunov {
    pub model: &'static str,
    /// Rate at which neighbouring starts separate, in 1/s; greater than 0 in chaos.
    pub exponent: f64,
    /// Half the change of the estimate over the second half of the run.
    pub error: f64,
    /// Time in which a small difference grows tenfold, if it grows.
    pub tenfold_time: Option<f64>,
    pub t: Vec<f64>,
    pub estimate: Vec<f64>,
}

/// Largest Lyapunov exponent after Benettin: a small difference is carried along with the motion
/// and shortened again and again, and its growth is added up.
pub fn lyapunov(model: &dyn Model, p: &[f64], settings: &Settings) -> Result<Lyapunov> {
    let info = model.info();
    model.check(p).map_err(|e| Error(format!("{}: {e}", info.id)))?;
    let (y0, phase) = model.initial(p);
    let n = y0.len();
    let end = settings.duration.unwrap_or_else(|| model.duration(p) * 20.0);
    // Sizes of the components, to weigh metres against metres per second.
    let plain = Settings { duration: Some(end.min(model.duration(p) * 5.0)), samples: 2001, ..settings.clone() };
    let tr = integrate(model, p, &plain, plain.duration.unwrap_or(end), plain.duration.unwrap_or(end))?.0;
    if tr.events.iter().any(|e| !matches!(model.on_event(p, phase, e.index, e.t, &e.y), Action::Continue)) {
        return err("the Lyapunov exponent needs a motion without impacts or stops");
    }
    let size: Vec<f64> = (0..n).map(|i| tr.y.iter().fold(1e-300f64, |m, y| m.max(y[i].abs()))).collect();
    let norm = |d: &[f64]| d.iter().zip(&size).map(|(d, s)| (d / s).powi(2)).sum::<f64>().sqrt();
    let rhs = |t: f64, z: &[f64], dz: &mut [f64]| {
        let (y, d) = z.split_at(n);
        let (dy, dd) = dz.split_at_mut(n);
        model.rhs(p, phase, t, y, dy);
        let e = 1e-6 / norm(d).max(1e-300);
        let shift = |s: f64| -> Vec<f64> { y.iter().zip(d).map(|(y, d)| y + s * e * d).collect() };
        let (mut a, mut b) = (vec![0.0; n], vec![0.0; n]);
        model.rhs(p, phase, t, &shift(1.0), &mut a);
        model.rhs(p, phase, t, &shift(-1.0), &mut b);
        for (o, (a, b)) in dd.iter_mut().zip(a.iter().zip(&b)) {
            *o = (a - b) / (2.0 * e);
        }
    };
    let pieces = 2000;
    let mut z = y0;
    z.extend(size.iter().enumerate().map(|(i, s)| s * (1.0 + 0.3 * i as f64)));
    let (mut t, mut sum, mut from) = (0.0, 0.0, 0.0);
    let (mut times, mut estimate) = (Vec::new(), Vec::new());
    let mut stepper = Stepper::new(Method::Dopri5, settings.rtol.max(1e-10), end, &z);
    for k in 1..=pieces {
        let stop = end * k as f64 / pieces as f64;
        let d = norm(&z[n..]);
        z[n..].iter_mut().for_each(|v| *v /= d);
        stepper.at_least(&[size.clone(), size.clone()].concat());
        let mut f0 = stepper.eval(&rhs, t, &z);
        while stop - t > 1e-13 * end {
            let seg = stepper.step(&rhs, t, &z, &f0, stop - t)?;
            (t, z, f0) = (seg.t0 + seg.h, seg.y1, seg.f1);
        }
        t = stop;
        // The first tenth only turns the difference into the direction of fastest growth.
        if k <= pieces / 10 {
            from = t;
            continue;
        }
        sum += norm(&z[n..]).ln();
        times.push(t);
        estimate.push(sum / (t - from));
    }
    let exponent = estimate[estimate.len() - 1];
    let late = &estimate[estimate.len() / 2..];
    let (a, b) = late.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    let error = (b - a) / 2.0;
    Ok(Lyapunov {
        model: info.id,
        exponent,
        error,
        tenfold_time: (exponent > 3.0 * error).then_some(std::f64::consts::LN_10 / exponent),
        t: times,
        estimate,
    })
}

fn checks(model: &dyn Model, p: &[f64], tr: &Trajectory) -> Checks {
    let n = tr.y[0].len();
    let mut scale = vec![0.0f64; n];
    let mut worst = vec![0.0f64; n];
    let mut any = false;
    for (t, y) in tr.t.iter().zip(&tr.y) {
        let Some(exact) = model.exact(p, *t) else { continue };
        for i in 0..n {
            if !exact[i].is_nan() {
                any = true;
                scale[i] = scale[i].max(exact[i].abs());
                worst[i] = worst[i].max((y[i] - exact[i]).abs());
            }
        }
    }
    let error = worst
        .iter()
        .zip(&scale)
        .map(|(w, s)| if *s > 0.0 { w / s } else { *w })
        .fold(0.0, f64::max);

    let start = model.invariants(p, tr.t[0], &tr.y[0]);
    let mut drift = vec![(0.0f64, 0.0f64); start.len()];
    for (t, y) in tr.t.iter().zip(&tr.y) {
        for ((d, s), (now, first)) in
            drift.iter_mut().zip(model.invariants(p, *t, y).iter().zip(&start))
        {
            *d = d.max((now.1 - first.1).abs());
            *s = s.max(now.2);
        }
    }
    Checks {
        exact_solution_error: any.then_some(error),
        conserved: start
            .iter()
            .zip(drift)
            .map(|(i, (d, s))| Drift {
                name: i.0.into(),
                max_relative_drift: if s > 0.0 { d / s } else { d },
            })
            .collect(),
    }
}

/// Integrate up to `end` with the samples spread evenly over `span`.
fn integrate(
    model: &dyn Model,
    p: &[f64],
    s: &Settings,
    end: f64,
    span: f64,
) -> Result<(Trajectory, Vec<u32>, Stats)> {
    if !(end.is_finite() && end > 0.0) {
        return err("the duration must be greater than 0");
    }
    if !s.method.adaptive() && s.step.is_none() {
        return err("this method has a fixed step; set 'step' in [solver], for example \"1 ms\"");
    }
    if s.method.symplectic() && !model.separable(p) {
        return err("symplectic methods need forces that do not depend on velocity; use dopri5 or rk4");
    }
    if let Some(step) = s.step {
        if !(step > 0.0 && end / step <= MAX_STEPS as f64) {
            return err(format!("'step' must be greater than 0 and give at most {MAX_STEPS} steps"));
        }
    }

    let (mut y, mut phase) = model.initial(p);
    let mut t = 0.0;
    let mut stepper = Stepper::new(s.method, s.rtol, end, &y);
    if let (true, Some(step)) = (s.method.adaptive(), s.step) {
        stepper.h_max = stepper.h_max.min(step);
    }
    let sample_time = |k: usize| span * k as f64 / (s.samples - 1) as f64;
    let n_events = model.events().len();
    let signs = |phase: u32, t: f64, y: &[f64]| -> Vec<bool> {
        (0..n_events).map(|i| model.event(p, phase, i, t, y) >= 0.0).collect()
    };
    let mut armed = signs(phase, t, &y);
    let mut tr = Trajectory { t: vec![0.0], y: vec![y.clone()], events: vec![], stopped: false };
    let mut phases = vec![phase];
    let mut f0 = stepper.eval(&|t, y, dy| model.rhs(p, phase, t, y, dy), t, &y);

    'outer: while t < end {
        let next = tr.t.len();
        let limit = match s.step {
            Some(step) if !s.method.adaptive() => {
                // Steps end on the samples, so that no interpolation error enters them.
                let gap = if next < s.samples { sample_time(next).min(end) } else { end } - t;
                gap / (gap / step * (1.0 - 1e-12)).ceil().max(1.0)
            }
            // The interpolant of radau is less exact than its steps.
            _ if s.method == Method::Radau && next < s.samples => (sample_time(next).min(end) - t).max(1e-12 * end).min(end - t),
            _ => end - t,
        };
        let rhs = |t: f64, y: &[f64], dy: &mut [f64]| model.rhs(p, phase, t, y, dy);
        let seg = stepper.step(&rhs, t, &y, &f0, limit)?;
        if stepper.steps > MAX_STEPS {
            return err(format!("more than {MAX_STEPS} steps are needed; shorten the duration"));
        }

        let mut from = 0.0;
        let mut cut = None;
        while let Some((x, i)) = first_event(model, p, phase, &seg, from, &mut armed) {
            let te = seg.t0 + x * seg.h;
            let ye = seg.at(x);
            tr.events.push(Event { index: i, t: te, y: ye.clone() });
            if tr.events.len() > MAX_EVENTS {
                return err(format!("more than {MAX_EVENTS} events; shorten the duration"));
            }
            match model.on_event(p, phase, i, te, &ye) {
                Action::Continue => {
                    armed[i] = false;
                    from = x;
                }
                action => {
                    cut = Some((x, te, ye, i, action));
                    break;
                }
            }
        }

        let upto = cut.as_ref().map_or(1.0, |c| c.0);
        while tr.t.len() < s.samples {
            let ts = sample_time(tr.t.len());
            let x = (ts - seg.t0) / seg.h;
            if x > upto + 1e-9 {
                break;
            }
            tr.t.push(ts);
            tr.y.push(seg.at(if x > 1.0 - 1e-9 { 1.0 } else { x }));
            phases.push(phase);
        }

        match cut {
            None => {
                // Rounding must not leave a sliver of time at the end.
                t = seg.t0 + seg.h;
                if end - t < 1e-13 * end {
                    t = end;
                }
                y = seg.y1;
                f0 = seg.f1;
            }
            Some((_, te, ye, i, action)) => {
                t = te;
                match action {
                    Action::Reset(state, new_phase) => {
                        y = state;
                        phase = new_phase;
                        armed = signs(phase, t, &y);
                        armed[i] = true;
                        f0 = stepper.eval(&|t, y, dy| model.rhs(p, phase, t, y, dy), t, &y);
                    }
                    _ => {
                        if te > tr.t[tr.t.len() - 1] * (1.0 + 1e-12) {
                            tr.t.push(te);
                            tr.y.push(ye);
                            phases.push(phase);
                        }
                        tr.stopped = true;
                        break 'outer;
                    }
                }
            }
        }
    }
    let stats = Stats {
        method: s.method,
        steps: stepper.steps,
        rejected_steps: stepper.rejected,
        evaluations: stepper.evaluations,
    };
    Ok((tr, phases, stats))
}

/// The earliest fall through zero after the fraction `from` of the step. An event is armed while
/// its function is positive; right after a reset it counts as positive although it reads zero.
fn first_event(
    model: &dyn Model,
    p: &[f64],
    phase: u32,
    seg: &Segment,
    from: f64,
    armed: &mut [bool],
) -> Option<(f64, usize)> {
    const PROBES: usize = 8;
    let value = |i: usize, x: f64| model.event(p, phase, i, seg.t0 + x * seg.h, &seg.at(x));
    let mut found: Option<(f64, usize)> = None;
    let mut after = armed.to_vec();
    for (i, armed) in after.iter_mut().enumerate() {
        let mut left = from;
        for k in 1..=PROBES {
            let x = k as f64 / PROBES as f64;
            if x <= from {
                continue;
            }
            let g = value(i, x);
            if *armed && g < 0.0 {
                let (mut lo, mut hi) = (left, x);
                for _ in 0..60 {
                    let mid = (lo + hi) / 2.0;
                    if value(i, mid) < 0.0 { hi = mid } else { lo = mid }
                }
                if hi - from < 1e-15 {
                    hi = from;
                }
                if found.is_none_or(|(best, _)| hi < best) {
                    found = Some((hi, i));
                }
                break;
            }
            if g > 0.0 {
                *armed = true;
            }
            left = x;
        }
    }
    // With an event inside the step the arming beyond it is not known yet.
    if found.is_none() {
        armed.copy_from_slice(&after);
    }
    found
}
