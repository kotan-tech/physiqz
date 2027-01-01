//! Carries a circuit through time: smooth steps, and the jumps between them.

use super::dae::{Failure, Solver, Step, WEIGHTS};
use super::net::{Kind, Net, Shape, HOT, ROOM};
use crate::core::error::{err, hint, Error, Result};
use crate::core::model::Scalar;
use crate::core::ode::Method;
use crate::core::ports::Ledger;
use crate::core::sim::{Checks, Column, Drift, EventRecord, Run, Settings, Stats};
use std::f64::consts::TAU;

/// Something that can be read off at any moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Read {
    Node(usize),
    Voltage(usize),
    Current(usize),
    Power(usize),
    /// Another unknown of a part, times a factor.
    Own(usize, f64),
    Torque(usize),
    Kinetic,
    Potential,
    Heat,
    Supplied,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum At {
    Start,
    End,
    Min,
    Max,
    /// Average over the run, and root of the average square.
    Mean,
    Rms,
}

pub struct Stop {
    pub of: String,
    pub read: Read,
    pub level: f64,
    pub falling: bool,
}

pub struct Measure {
    pub name: String,
    pub of: String,
    pub read: Read,
    pub unit: &'static str,
    pub at: At,
}

pub struct Task {
    pub net: Net,
    pub steady: bool,
    pub stops: Vec<Stop>,
    pub measures: Vec<Measure>,
}

struct Definition {
    name: String,
    unit: &'static str,
    about: &'static str,
    read: Read,
}

fn definitions(net: &Net) -> Vec<Definition> {
    let mut out = Vec::new();
    let mut add = |name: String, unit, about, read| out.push(Definition { name, unit, about, read });
    for (i, n) in net.nodes.iter().enumerate() {
        add(format!("{n}.voltage"), "V", "voltage of a node against the reference", Read::Node(i));
    }
    for (i, p) in net.parts.iter().enumerate() {
        add(format!("{}.voltage", p.id), "V", "voltage from the first to the second end", Read::Voltage(i));
        let about = match p.kind {
            Kind::Source { .. } | Kind::Amplifier { .. } => "current it delivers",
            Kind::Transistor { .. } => "current into the collector",
            Kind::Mosfet { .. } => "current into the drain",
            Kind::Divider { .. } => "current from the first end to the tap",
            Kind::Transformer { .. } => "current in the primary coil",
            _ => "current from the first to the second end",
        };
        add(format!("{}.current", p.id), "A", about, Read::Current(i));
        add(format!("{}.power", p.id), "W", "power taken in, negative if it delivers", Read::Power(i));
        let own = |k: usize| Read::Own(p.k + k, 1.0);
        match p.kind {
            Kind::Lamp { .. } => add(format!("{}.temperature", p.id), "K", "temperature of the filament", Read::Own(p.k + 1, HOT)),
            Kind::Motor { .. } => {
                add(format!("{}.omega", p.id), "rad/s", "angular velocity of the shaft", own(1));
                add(format!("{}.torque", p.id), "N m", "torque on the shaft", Read::Torque(i));
            }
            Kind::Transistor { .. } => add(format!("{}.base.current", p.id), "A", "current into the base", own(1)),
            Kind::Transformer { .. } => add(format!("{}.secondary.current", p.id), "A", "current the secondary coil delivers", own(1)),
            Kind::Divider { .. } => add(format!("{}.second.current", p.id), "A", "current from the tap to the second end", own(1)),
            _ => {}
        }
    }
    add("energy.kinetic".into(), "J", "energy of turning motors", Read::Kinetic);
    add("energy.potential".into(), "J", "energy in capacitors and coils", Read::Potential);
    add("energy.heat".into(), "J", "turned into heat, light and friction", Read::Heat);
    add("energy.supplied".into(), "J", "fed in by sources and amplifiers", Read::Supplied);
    out
}

pub fn find(net: &Net, name: &str) -> Result<(Read, &'static str)> {
    let all = definitions(net);
    match all.iter().find(|d| d.name == name) {
        Some(d) => Ok((d.read, d.unit)),
        None => err(format!("the circuit has no quantity '{name}'{}", hint(name, all.iter().map(|d| d.name.as_str())))),
    }
}

struct State<'a> {
    net: &'a Net,
    x: &'a [f64],
    heat: f64,
    supplied: f64,
}

impl State<'_> {
    fn read(&self, r: Read) -> f64 {
        let (net, x) = (self.net, self.x);
        match r {
            Read::Node(i) => x[i],
            Read::Voltage(i) => net.parts[i].voltage(x),
            Read::Current(i) => net.parts[i].current(x),
            Read::Power(i) => {
                let p = &net.parts[i];
                match &p.kind {
                    Kind::Source { .. } | Kind::Amplifier { .. } => -p.voltage(x) * p.current(x),
                    Kind::Divider { .. } | Kind::Transistor { .. } => p.power(x).0,
                    Kind::Transformer { other, .. } => {
                        let v = |n: Option<usize>| n.map_or(0.0, |i| x[i]);
                        p.voltage(x) * p.current(x) + (v(other[0]) - v(other[1])) * x[p.k + 1]
                    }
                    _ => p.voltage(x) * p.current(x),
                }
            }
            Read::Own(k, s) => s * x[k],
            Read::Torque(i) => net.parts[i].torque(x),
            Read::Kinetic => net.parts.iter().map(|p| p.stored(x).1).sum(),
            Read::Potential => net.parts.iter().map(|p| p.stored(x).0).sum(),
            Read::Heat => self.heat,
            Read::Supplied => self.supplied,
        }
    }
    fn ledger(&self) -> Ledger {
        Ledger { kinetic: self.read(Read::Kinetic), potential: self.read(Read::Potential), heat: self.heat, supplied: self.supplied }
    }
}

fn power(net: &Net, x: &[f64]) -> (f64, f64) {
    net.parts.iter().map(|p| p.power(x)).fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1))
}

fn explain(f: Failure, t: f64) -> Error {
    Error(match f {
        Failure::Singular => format!(
            "the circuit has no single solution at t = {t:.6} s: an ideal source is short-circuited, sources work against \
             each other, or the current of a source has no way; give the source or a part in its loop a resistance"
        ),
        Failure::Lost => format!("no solution of the circuit was found at t = {t:.6} s"),
    })
}

/// What the circuit looks like once charge and flux have been shared out at the moment `t`.
struct Jump {
    x: Vec<f64>,
    supplied: f64,
}

fn jump(net: &Net, solver: &mut Solver, hold: &[f64], guess: &[f64], t: f64, grain: f64) -> std::result::Result<Jump, Failure> {
    solver.forget();
    let short = 1e-10 * grain;
    let after = t + grain * 1e-3;
    let x = solver.euler(net, hold, guess, short, t, after)?;
    let supplied = power(net, &x).1 * short;
    // The same stores a little later show the currents without the lightning of the jump.
    let hold = solver.held_by(&x);
    let little = 1e-6 * grain;
    let y = solver.euler(net, &hold, &x, little, t, after)?;
    let later = solver.held_by(&y);
    let latest = {
        let z = solver.euler(net, &later, &y, little, t, after)?;
        solver.held_by(&z)
    };
    let fast = hold.iter().zip(&later).zip(&latest).any(|((h, l), z)| {
        let change = (l - h).abs();
        change > 1e-6 * h.abs().max(l.abs()) && (z - l).abs() < 0.5 * change
    });
    if fast {
        // Something is so fast that it is over already; then this is where the run goes on.
        let supplied = supplied + power(net, &y).1 * little;
        return Ok(Jump { x: y, supplied });
    }
    // By what the stores have changed meanwhile, they start earlier.
    let back: Vec<f64> = hold.iter().zip(&later).map(|(h, l)| 2.0 * h - l).collect();
    let x = solver.euler(net, &back, &y, little, t, after)?;
    Ok(Jump { x, supplied })
}

/// Where the search for the first state begins.
fn guess(net: &Net) -> Vec<f64> {
    let mut x = vec![0.0; net.n];
    for k in net.filaments() {
        x[k] = ROOM / HOT;
    }
    x
}

/// Let everything settle with the sources as they are at the start.
fn settle(net: &Net, solver: &mut Solver, grain: f64) -> std::result::Result<Vec<f64>, Failure> {
    let (mut hold, mut x) = (net.start(), guess(net));
    let mut h = 1e-9 * grain;
    for _ in 0..500 {
        let new = match solver.euler(net, &hold, &x, h, 0.0, grain * 1e-3) {
            Ok(new) => new,
            Err(Failure::Lost) if h > 1e-15 * grain => {
                h /= 10.0;
                continue;
            }
            Err(f) => return Err(f),
        };
        let most = new.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        let change = new.iter().zip(&x).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        hold = solver.held_by(&new);
        x = new;
        if h > 1e6 * grain && change <= 1e-12 * most {
            break;
        }
        h = (h * 3.0).min(1e9 * grain.max(1.0));
    }
    Ok(x)
}

pub fn check(mut task: Task) -> Result<()> {
    let net = &mut task.net;
    net.hold();
    let mut solver = Solver::new(net, 1e-9, 1.0);
    let (hold, zero) = (net.start(), guess(net));
    jump(net, &mut solver, &hold, &zero, 0.0, 1e-3).map_err(|f| explain(f, 0.0))?;
    Ok(())
}

/// Five cycles of the slowest source, or 1 s.
fn usual_duration(net: &Net) -> f64 {
    let slowest = net.parts.iter().filter_map(|p| match &p.kind {
        Kind::Source { wave, .. } if wave.shape != Shape::Constant && wave.frequency > 0.0 => Some(TAU / wave.frequency),
        _ => None,
    });
    let cycle = slowest.fold(0.0, f64::max);
    if cycle > 0.0 { 5.0 * cycle } else { 1.0 }
}

struct Tracked<'a> {
    m: &'a Measure,
    value: f64,
}

const MAX_STEPS: usize = 1_000_000;
const MAX_EVENTS: usize = 100_000;

pub fn run(task: Task, settings: &Settings) -> Result<Run> {
    let Task { mut net, steady, stops, measures } = task;
    let end = settings.duration.unwrap_or_else(|| usual_duration(&net));
    let samples = settings.samples.max(2);
    let grain = end / (samples - 1) as f64;
    let defs = definitions(&net);
    net.hold();
    let mut solver = Solver::new(&net, settings.rtol, end);
    let first = if steady {
        settle(&net, &mut solver, end).map(|x| Jump { x, supplied: 0.0 })
    } else {
        jump(&net, &mut solver, &net.start(), &guess(&net), 0.0, grain)
    };
    let Jump { mut x, .. } = first.map_err(|f| explain(f, 0.0))?;
    solver.accept(&x);

    let (mut heat, mut supplied, mut t) = (0.0, 0.0, 0.0);
    // No wave may be stepped over.
    let fastest = net.parts.iter().filter_map(|p| match &p.kind {
        Kind::Source { wave, .. } if wave.shape != Shape::Constant => Some(wave.frequency),
        _ => None,
    });
    let longest = TAU / 20.0 / fastest.fold(TAU / 20.0 / end, f64::max);
    let mut h = (grain * 1e-3).min(longest);

    let mut times = Vec::new();
    let mut values: Vec<Vec<f64>> = vec![Vec::with_capacity(samples); defs.len()];
    let mut events: Vec<EventRecord> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let (mut steps, mut rejected) = (0, 0);
    let mut tracked: Vec<Tracked> = measures.iter().map(|m| Tracked { m, value: f64::NAN }).collect();

    macro_rules! now {
        () => {
            State { net: &net, x: &x, heat, supplied }
        };
    }
    let base = now!().ledger().balance();
    // A millionth of a microampere is not worth an account.
    let least = 1e-12 * net.voltage().powi(2) * end;
    let (mut drift, mut turnover) = (0.0f64, now!().ledger().turnover().max(least));
    macro_rules! look {
        () => {{
            let s = now!();
            for m in tracked.iter_mut() {
                let v = s.read(m.m.read);
                match m.m.at {
                    At::Start if m.value.is_nan() => m.value = v,
                    At::Min => m.value = m.value.min(v),
                    At::Max => m.value = m.value.max(v),
                    At::Mean | At::Rms if m.value.is_nan() => m.value = 0.0,
                    _ => {}
                }
            }
        }};
    }
    macro_rules! record {
        () => {{
            let s = now!();
            times.push(t);
            for (d, v) in defs.iter().zip(&mut values) {
                v.push(s.read(d.read));
            }
        }};
    }
    look!();
    record!();
    let mut below: Vec<bool> = stops.iter().map(|s| passed(s, now!().read(s.read))).collect();
    let mut last: Option<Step> = None;
    let mut row = 1;
    let mut stopped = false;
    while !stopped && row < samples {
        let sample = if row == samples - 1 { end } else { grain * row as f64 };
        let edge = next_edge(&net, t);
        let target = sample.min(edge);
        // A whole number of equal steps, so that the matrices can be kept.
        let rest = target - t;
        let count = (rest / h.min(longest) * (1.0 - 1e-9)).ceil().max(1.0);
        let length = rest / count;
        if steps + rejected > MAX_STEPS {
            return err("the circuit needs too many steps: something in it rings far faster than the run is long; give it a resistance, \
                 shorten the duration or loosen 'rtol'");
        }
        let tried = match solver.step(&net, &x, t, length, last.as_ref()) {
            Ok(s) if s.error <= 1.0 && balanced(&net, &s, solver.tolerance * 100.0 * turnover) => s,
            Ok(s) if s.error <= 1.0 && length > 1e-9 * grain => {
                // Something faster than the step has passed; its heat must not be lost.
                rejected += 1;
                h = length * 0.25;
                last = None;
                continue;
            }
            Ok(s) if s.error <= 1.0 => s,
            other => {
                rejected += 1;
                h = length * match &other {
                    Ok(s) => (0.9 * s.error.powf(-0.25)).clamp(0.1, 0.9),
                    Err(_) => 0.25,
                };
                last = None;
                if h < 1e-15 * end.max(t) {
                    return Err(match other {
                        Err(f) => explain(f, t),
                        Ok(_) => Error(format!("the steps became too short at t = {t:.6} s; loosen 'rtol'")),
                    });
                }
                continue;
            }
        };
        // Something that happens within the step cuts it short.
        let mut step = tried;
        let mut broke = None;
        if let Some((s, what)) = happens(&net, &stops, &below, &step, heat, supplied) {
            let cut = (s * step.h).max(1e-12 * step.h);
            if s < 1.0 - 1e-9 {
                step = solver.step(&net, &x, t, cut, None).map_err(|f| explain(f, t))?;
            }
            broke = Some(what);
        }
        steps += 1;
        let grown = length * (0.9 * step.error.max(1e-8).powf(-0.25)).clamp(0.2, 5.0);
        // Small changes are not worth a new matrix.
        h = if grown > h && grown < 1.3 * h { h } else { grown };
        for m in tracked.iter_mut() {
            follow(&net, m, &step, heat, supplied);
        }
        for (w, stage) in WEIGHTS.iter().zip(&step.stages) {
            let p = power(&net, stage);
            heat += w * step.h * p.0;
            supplied += w * step.h * p.1;
        }
        x.copy_from_slice(step.end());
        t = if broke.is_none() && count == 1.0 { target } else { t + step.h };
        solver.accept(&x);
        let l = now!().ledger();
        drift = drift.max((l.balance() - base).abs());
        turnover = turnover.max(l.turnover());
        last = Some(step);
        for (s, b) in stops.iter().zip(&mut below) {
            if !passed(s, now!().read(s.read)) {
                *b = false;
            }
        }
        if t == sample && broke.is_none() {
            record!();
            row += 1;
        }
        let mut log = |kind: &'static str, name: String, part: &str| {
            events.push(EventRecord { name: name.into(), t, kind: Some(kind), parts: vec![part.into()] });
        };
        let mut change = false;
        match broke {
            Some(Happening::Stop(i)) => {
                log("stop", format!("stop: {} reached", stops[i].of), &stops[i].of);
                stopped = true;
            }
            Some(Happening::Blow(i)) => {
                let p = &mut net.parts[i];
                log("blow", format!("{} blows", p.id), &p.id);
                if let Kind::Fuse { blown, .. } = &mut p.kind {
                    *blown = true;
                }
                change = true;
            }
            None if t == edge => {
                change = true;
                for p in net.parts.iter_mut() {
                    if let Kind::Switch { closed, at } = &mut p.kind {
                        if at.contains(&t) {
                            *closed = !*closed;
                            let (kind, word) = if *closed { ("close", "closes") } else { ("open", "opens") };
                            log(kind, format!("{} {word}", p.id), &p.id);
                        }
                    }
                }
            }
            None => {}
        }
        if events.len() > MAX_EVENTS {
            return err(format!("too many events up to t = {t:.6} s"));
        }
        if change {
            net.hold();
            let before = now!().ledger();
            let hold = solver.held_by(&x);
            let j = jump(&net, &mut solver, &hold, &x, t, grain).map_err(|f| explain(f, t))?;
            x = j.x;
            supplied += j.supplied;
            let after = now!().ledger();
            // What the fields lost without anyone taking it went into a spark.
            let spark = before.balance() - after.balance();
            heat += spark.max(0.0);
            let parted = events.iter().rev().take_while(|e| e.t == t).count() > 0;
            if parted && spark > 1e-6 && spark > 1e-3 * (before.potential + before.kinetic) {
                events.push(EventRecord { name: format!("spark of {spark:.3e} J").into(), t, kind: Some("spark"), parts: vec![format!("{spark:.3e} J")] });
            }
            let l = now!().ledger();
            drift = drift.max((l.balance() - base).abs());
            solver.accept(&x);
            look!();
            last = None;
            h = (grain * 1e-3).min(longest);
        }
    }
    if stopped && t > times[times.len() - 1] {
        record!();
    }

    let fin = now!();
    let scalar = |name: String, value: f64, unit: &'static str, about: &str| Scalar {
        name: name.into(),
        value,
        unit: unit.into(),
        description: about.to_string().into(),
    };
    let mut summary = vec![scalar("end_time".into(), t, "s", "end of the run")];
    for m in &tracked {
        let value = match m.m.at {
            At::End => fin.read(m.m.read),
            At::Mean => m.value / t.max(f64::MIN_POSITIVE),
            At::Rms => (m.value / t.max(f64::MIN_POSITIVE)).sqrt(),
            _ => m.value,
        };
        summary.push(scalar(m.m.name.clone(), value, m.m.unit, &m.m.of));
    }
    if measures.is_empty() {
        for d in &defs {
            if let Read::Current(i) | Read::Voltage(i) = d.read {
                if !matches!(net.parts[i].kind, Kind::Switch { .. }) {
                    summary.push(scalar(format!("final {}", d.name), fin.read(d.read), d.unit, d.about));
                }
            }
        }
    }
    let drift = if turnover > 0.0 { drift / turnover } else { 0.0 };
    if drift > 1e-3 {
        warnings.push("the energy account is off by more than 0.1 %; tighten the solver settings".into());
    }
    for (i, p) in net.parts.iter().enumerate() {
        if let Kind::Lamp { .. } = p.kind {
            let hottest = defs.iter().position(|d| d.read == Read::Own(p.k + 1, HOT)).map_or(0.0, |c| values[c].iter().fold(0.0f64, |m, x| m.max(*x)));
            if hottest > 3400.0 {
                warnings.push(format!("the filament of '{}' would melt: it reaches {hottest:.0} K", net.parts[i].id));
            }
        }
    }
    let mut columns = vec![Column { name: "t".into(), unit: "s".into(), description: "time".into(), values: times }];
    columns.extend(defs.into_iter().zip(values).map(|(d, values)| Column {
        name: d.name.into(),
        unit: d.unit.into(),
        description: d.about.into(),
        values,
    }));
    Ok(Run {
        model: super::ID,
        columns,
        summary,
        events,
        checks: Checks {
            exact_solution_error: None,
            conserved: vec![Drift { name: "energy account".into(), max_relative_drift: drift }],
        },
        warnings,
        solver: Stats { method: Method::Radau, steps, rejected_steps: rejected, evaluations: solver.evaluations },
    })
}

/// Whether a step keeps its energy together to within `allowed`.
fn balanced(net: &Net, step: &Step, allowed: f64) -> bool {
    let stored = |x: &[f64]| net.parts.iter().map(|p| p.stored(x)).map(|s| s.0 + s.1).sum::<f64>();
    let gained: f64 = WEIGHTS.iter().zip(&step.stages).map(|(w, x)| (power(net, x), w)).map(|(p, w)| w * step.h * (p.1 - p.0)).sum();
    (stored(step.end()) - stored(&step.x0) - gained).abs() <= allowed
}

fn next_edge(net: &Net, t: f64) -> f64 {
    net.parts
        .iter()
        .map(|p| match &p.kind {
            Kind::Source { wave, .. } => wave.next_edge(t),
            Kind::Switch { at, .. } => at.iter().copied().find(|a| *a > t).unwrap_or(f64::INFINITY),
            _ => f64::INFINITY,
        })
        .fold(f64::INFINITY, f64::min)
}

#[derive(Clone, Copy)]
enum Happening {
    Stop(usize),
    Blow(usize),
}

fn passed(s: &Stop, value: f64) -> bool {
    if s.falling { value <= s.level } else { value >= s.level }
}

/// The first thing to happen within a step, and at which share of it.
fn happens(net: &Net, stops: &[Stop], below: &[bool], step: &Step, heat: f64, supplied: f64) -> Option<(f64, Happening)> {
    let mut first: Option<(f64, Happening)> = None;
    let mut look = |what: Happening, met: &dyn Fn(&[f64]) -> bool| {
        const GRID: usize = 8;
        let Some(k) = (1..=GRID).find(|k| met(&step.at(*k as f64 / GRID as f64))) else { return };
        let (mut lo, mut hi) = ((k - 1) as f64 / GRID as f64, k as f64 / GRID as f64);
        for _ in 0..50 {
            let mid = (lo + hi) / 2.0;
            if met(&step.at(mid)) { hi = mid } else { lo = mid }
        }
        if first.is_none_or(|f| hi < f.0) {
            first = Some((hi, what));
        }
    };
    for (i, s) in stops.iter().enumerate() {
        // A level passed from the start waits until it is crossed again.
        if !below[i] {
            look(Happening::Stop(i), &|x| passed(s, State { net, x, heat, supplied }.read(s.read)));
        }
    }
    for (i, p) in net.parts.iter().enumerate() {
        if let Kind::Fuse { blown: false, .. } = p.kind {
            look(Happening::Blow(i), &|x| x[p.k + 1] >= 1.0);
        }
    }
    first
}

/// Follow a measure through a step, independent of the samples.
fn follow(net: &Net, m: &mut Tracked, step: &Step, heat: f64, supplied: f64) {
    let read = |x: &[f64]| State { net, x, heat, supplied }.read(m.m.read);
    let sign = match m.m.at {
        At::Max => 1.0,
        At::Min => -1.0,
        At::Mean | At::Rms => {
            for (w, x) in WEIGHTS.iter().zip(&step.stages) {
                let v = read(x);
                m.value += w * step.h * if m.m.at == At::Mean { v } else { v * v };
            }
            return;
        }
        _ => return,
    };
    let value = |s: f64| sign * read(&step.at(s));
    const GRID: usize = 8;
    let at = |k: usize| k as f64 / GRID as f64;
    let all: Vec<f64> = (0..=GRID).map(|k| value(at(k))).collect();
    let k = (0..=GRID).max_by(|a, b| all[*a].total_cmp(&all[*b])).unwrap_or(0);
    let mut top = all[k];
    if k > 0 && k < GRID {
        let (l, r) = (all[k - 1], all[k + 1]);
        let bend = l - 2.0 * top + r;
        if bend < 0.0 {
            top = top.max(value(at(k) + 0.5 * (l - r) / bend / GRID as f64));
        }
    }
    m.value = sign * (sign * m.value).max(top);
}
