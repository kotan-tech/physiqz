//! Moves the world through time. Between events the contacts keep their modes and the equations
//! are smooth; at an event the bodies may collide and the modes are found anew.

use super::geometry::{place, v};
use super::links::Link;
use super::modes::{Answer, Mode, Question, Row, Touch};
use super::world::*;
use crate::core::error::{err, hint, Error, Result};
use crate::core::model::Scalar;
use crate::core::ode::{Method, Segment, Stepper};
use crate::core::ports::Ledger;
use crate::core::registry::NEWTONIAN_SPEED;
use crate::core::sim::{Checks, Column, Drift, EventRecord, Run, Settings, Stats};

const DURATION: f64 = 10.0;
const MAX_STEPS: usize = 2_000_000;
const MAX_EVENTS: usize = 20_000;
/// Rebounds slower than this share of the greatest speed so far count as rest.
const REST: f64 = 1e-4;
const PROBES: usize = 16;
/// Lengths below this share of the extent of the setup count as zero.
const LENGTH: f64 = 1e-11;
/// Overlaps up to this many such lengths are put right, deeper ones are not contacts.
const DEEP: f64 = 1e5;

/// What can be plotted, measured or stopped at.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Read {
    /// Index into the state.
    State(usize),
    Stretch(usize),
    Pull(usize),
    Rod(usize),
    Rope(usize),
    Joint(usize),
    Torque(usize),
    Normal(usize),
    Friction(usize),
    Kinetic,
    Potential,
    Heat,
    Supplied,
}

struct Definition {
    name: String,
    unit: &'static str,
    about: &'static str,
    read: Read,
}

fn definitions(w: &World) -> Vec<Definition> {
    let mut out = Vec::new();
    let mut add = |name: String, unit, about, read| out.push(Definition { name, unit, about, read });
    let n = 3 * w.bodies.len();
    for (i, b) in w.bodies.iter().enumerate().filter(|(_, b)| !b.fixed) {
        add(format!("{}.x", b.id), "m", "horizontal position", Read::State(3 * i));
        add(format!("{}.y", b.id), "m", "height", Read::State(3 * i + 1));
        if b.turns {
            add(format!("{}.angle", b.id), "rad", "angle, counter-clockwise", Read::State(3 * i + 2));
        }
        add(format!("{}.vx", b.id), "m/s", "horizontal velocity", Read::State(n + 3 * i));
        add(format!("{}.vy", b.id), "m/s", "vertical velocity", Read::State(n + 3 * i + 1));
        if b.turns {
            add(format!("{}.omega", b.id), "rad/s", "angular velocity", Read::State(n + 3 * i + 2));
        }
    }
    for (i, r) in w.ropes.iter().enumerate() {
        add(format!("{}.tension", r.id), "N", "tension", Read::Rope(i));
    }
    for (i, p) in w.pulls.iter().enumerate() {
        if matches!(p.item, Pull::Spring { .. }) {
            add(format!("{}.length", p.id), "m", "length", Read::Stretch(i));
            add(format!("{}.tension", p.id), "N", "tension, negative if it pushes", Read::Pull(i));
        }
    }
    for (i, l) in w.links.iter().enumerate() {
        match &l.item {
            Link::Distance { .. } => add(format!("{}.tension", l.id), "N", "tension, negative if it pushes", Read::Rod(i)),
            Link::Together { axis: 0, .. } => add(format!("{}.force", l.id), "N", "size of the force it carries", Read::Joint(i)),
            Link::Line { .. } => add(format!("{}.normal", l.id), "N", "force across the line", Read::Torque(i)),
            Link::Angles { ca, cb, .. } if *ca == 1.0 && *cb == -1.0 => {
                add(format!("{}.torque", l.id), "N m", "torque on the first body", Read::Torque(i));
            }
            _ => {}
        }
    }
    for (i, p) in w.pairs.iter().enumerate() {
        let name = format!("{}|{}", w.bodies[p.a].id, w.bodies[p.b].id);
        add(format!("{name}.normal"), "N", "contact force across the surface", Read::Normal(i));
        if w.candidates[p.first].material.rest > 0.0 {
            add(format!("{name}.friction"), "N", "contact force along the surface", Read::Friction(i));
        }
    }
    add("energy.kinetic".into(), "J", "kinetic energy", Read::Kinetic);
    add("energy.potential".into(), "J", "energy of height and springs, 0 at the start", Read::Potential);
    add("energy.heat".into(), "J", "energy turned into heat", Read::Heat);
    add("energy.supplied".into(), "J", "energy fed in from outside", Read::Supplied);
    out
}

fn definition(w: &World, name: &str) -> Result<Definition> {
    let all = definitions(w);
    let names: Vec<String> = all.iter().map(|d| d.name.clone()).collect();
    all.into_iter()
        .find(|d| d.name == name)
        .ok_or_else(|| Error(format!("there is no quantity '{name}'{}", hint(name, names.iter().map(String::as_str)))))
}

pub fn unit_of_column(w: &World, name: &str) -> Result<&'static str> {
    Ok(definition(w, name)?.unit)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Watch {
    /// A candidate that is open comes together.
    Gap(usize),
    /// A closed one: its force reaches zero, its friction the limit, its sliding stops, or its
    /// two features no longer face each other.
    Force(usize),
    Grip(usize),
    Slide(usize),
    Held(usize),
    Face(usize),
    /// A connection reaches its strength.
    Rope(usize),
    Spring(usize),
    Rod(usize),
    /// A tight rope, by its contact, is pulled in until an end is at a pulley.
    Jam(usize),
    Stop(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Status {
    closed: bool,
    sliding: bool,
}

struct Sim<'w> {
    w: &'w World,
    n: usize,
    inverse_mass: Vec<f64>,
    /// Sizes that count as zero.
    length: f64,
    speed: f64,
    acceleration: f64,
    force: f64,
    fastest: f64,
    pulls: Vec<bool>,
    links: Vec<bool>,
    ropes: Vec<bool>,
    modes: Vec<Mode>,
    /// Length of a piece of rope, by contact, at which its end counts as being at the pulley.
    jam: Vec<f64>,
    height: f64,
    unique: bool,
    events: Vec<EventRecord>,
    warnings: Vec<String>,
}

pub fn check(w: &World) -> Result<()> {
    let mut sim = Sim::new(w)?;
    let (mut q, mut u) = (w.q.clone(), w.u.clone());
    sim.start(&mut q, &mut u).map(|_| ())
}

pub fn run(w: &World, s: &Settings) -> Result<Run> {
    if s.method != Method::Dopri5 {
        return err("setups are solved with dopri5; remove 'method' from [solver]");
    }
    let end = s.duration.unwrap_or(DURATION);
    let (run, stopped) = simulate(w, s, end, end)?;
    let last = run.columns[0].values.last().copied().unwrap_or(0.0);
    // Ended early: spread the samples over the real time.
    if stopped && last > 0.0 { Ok(simulate(w, s, end, last)?.0) } else { Ok(run) }
}

impl<'w> Sim<'w> {
    fn new(w: &'w World) -> Result<Self> {
        let n = 3 * w.bodies.len();
        let extent = w.extent();
        let inverse_mass = w.inverse_mass();
        let pulls = vec![true; w.pulls.len()];
        let (f, _) = w.forces(&w.q, &w.u, 0.0, &pulls);
        let quick = |x: &[f64]| (0..w.bodies.len()).map(|i| v(x[3 * i], x[3 * i + 1]).norm()).fold(0.0, f64::max);
        let turning = (0..w.bodies.len()).map(|i| w.u[3 * i + 2].abs() * w.bodies[i].size.max(extent)).fold(0.0, f64::max);
        let start = quick(&w.u).max(turning);
        let a: Vec<f64> = f.iter().zip(&inverse_mass).map(|(f, m)| f * m).collect();
        let mut acceleration = quick(&a).max(w.gravity.abs()).max(start * start / extent);
        for p in &w.pulls {
            if let Pull::Force { on, force, .. } = &p.item {
                acceleration = acceleration.max(force.norm() * inverse_mass[3 * on.body]);
            }
            if let Pull::Torque { a, b, torque } = &p.item {
                acceleration = acceleration.max(torque.abs() * inverse_mass[3 * a + 2].max(inverse_mass[3 * b + 2]) * extent);
            }
        }
        if acceleration == 0.0 {
            acceleration = 1.0;
        }
        let fastest = start.max((acceleration * extent).sqrt());
        let mass: f64 = w.bodies.iter().filter(|b| !b.fixed).map(|b| b.mass).sum();
        let mut sim = Sim {
            w,
            n,
            inverse_mass,
            length: LENGTH * extent,
            speed: 1e-9 * fastest,
            acceleration: 1e-8 * acceleration,
            force: 1e-8 * mass * acceleration,
            fastest,
            pulls,
            links: vec![true; w.links.len()],
            ropes: vec![true; w.ropes.len()],
            modes: vec![Mode::Open; w.candidates.len()],
            jam: w.candidates.iter().map(|c| (1e-3 * extent).min(0.5 * c.gap.shortest_piece(&w.q))).collect(),
            height: 0.0,
            unique: true,
            events: vec![],
            warnings: vec![],
        };
        sim.height = w.potential(&w.q, &sim.pulls);
        for l in &w.links {
            let off = l.item.value(&w.q, 0.0).abs();
            if off > DEEP * sim.length {
                return err(format!("'{}' does not fit the positions of its bodies", l.id));
            }
        }
        for p in &w.pairs {
            if w.behind(p, sim.length) {
                continue;
            }
            for i in p.first..p.first + p.count {
                if w.gap(i, &w.q, sim.length).is_some_and(|g| g < -DEEP * sim.length) {
                    let (a, b) = (&w.bodies[p.a].id, &w.bodies[p.b].id);
                    return err(format!("'{a}' and '{b}' overlap at the start; move one, or add a [[setup.contact]] with ignore = true"));
                }
            }
        }
        Ok(sim)
    }

    /// Make the initial velocities agree with the connections and find the first modes.
    fn start(&mut self, q: &mut [f64], u: &mut Vec<f64>) -> Result<Powers> {
        let rows = self.fixed_rows(q, |l| l.item.drive());
        if !rows.is_empty() {
            let off = rows.iter().map(|r| (dot(&r.row, u) - r.target).abs()).fold(0.0, f64::max);
            if off > self.speed {
                let question = Question { inverse_mass: &self.inverse_mass, free: u, fixed: &rows, touches: &[], small_x: self.speed, small_force: self.force };
                let a = question.solve(&[]);
                if a.residual > 1e3 * self.speed {
                    return err("the connections contradict each other: no motion satisfies all of them");
                }
                let given = u.iter().any(|x| *x != 0.0);
                *u = a.x;
                // Without given velocities the connections are free to set them.
                if given {
                    self.warnings.push("the initial velocities did not fit the connections and were adjusted".into());
                }
            }
        }
        let impact = self.settle(q, u, 0.0)?;
        self.correct(q, u, 0.0);
        Ok(impact)
    }

    fn fixed_rows(&self, q: &[f64], target: impl Fn(&Named<Link>) -> f64) -> Vec<Row> {
        let whole = self.w.links.iter().zip(&self.links).filter(|(_, w)| **w);
        whole.map(|(l, _)| Row { row: l.item.jacobian(q), target: target(l) }).collect()
    }

    fn closed(&self) -> Vec<usize> {
        (0..self.modes.len()).filter(|i| self.modes[*i] != Mode::Open).collect()
    }

    /// Contacts `which` as the solver sees them while the bodies move.
    fn touches(&self, which: &[usize], q: &[f64], u: &[f64]) -> Vec<Touch> {
        let make = |i: &usize| {
            let c = &self.w.candidates[*i];
            let along = c.slip.as_ref().map(|s| Row { row: s.jacobian(q), target: -s.bias(q, u) });
            let slip = along.as_ref().map(|r| dot(&r.row, u));
            Touch {
                normal: Row { row: c.gap.jacobian(q), target: -c.gap.bias(q, u) },
                along,
                rest_friction: c.material.rest,
                slide_friction: c.material.slide,
                sliding: slip.filter(|s| s.abs() > self.speed).map(f64::signum),
            }
        };
        which.iter().map(make).collect()
    }

    /// Accelerations and forces for the present modes.
    fn solve(&self, q: &[f64], u: &[f64], t: f64) -> (Answer, Powers) {
        let (f, mut powers) = self.w.forces(q, u, t, &self.pulls);
        let free: Vec<f64> = f.iter().zip(&self.inverse_mass).map(|(f, m)| f * m).collect();
        let fixed = self.fixed_rows(q, |l| -l.item.bias(q, u));
        let closed = self.closed();
        let touches = self.touches(&closed, q, u);
        let modes: Vec<Mode> = closed.iter().map(|i| self.modes[*i]).collect();
        let question = Question { inverse_mass: &self.inverse_mass, free: &free, fixed: &fixed, touches: &touches, small_x: self.acceleration, small_force: self.force };
        let a = question.solve(&modes);
        for (k, t) in touches.iter().enumerate() {
            if let (Mode::Slip(_), Some(along)) = (modes[k], &t.along) {
                powers.heat -= a.along[k] * dot(&along.row, u);
            }
        }
        let whole = self.w.links.iter().zip(&self.links).filter(|(_, w)| **w);
        for ((l, _), force) in whole.zip(&a.fixed) {
            powers.supplied += force * l.item.drive();
        }
        (a, powers)
    }

    fn status(&self) -> Vec<Status> {
        let pairs = self.w.pairs.iter().map(|p| {
            let modes = &self.modes[p.first..p.first + p.count];
            Status {
                closed: modes.iter().any(|m| *m != Mode::Open),
                sliding: modes.iter().any(|m| matches!(m, Mode::Slip(_))),
            }
        });
        let ropes = self.w.candidates.iter().zip(&self.modes).filter(|(c, _)| c.rope.is_some());
        pairs.chain(ropes.map(|(_, m)| Status { closed: *m != Mode::Open, sliding: false })).collect()
    }

    fn log(&mut self, t: f64, kind: &'static str, parts: &[&str]) {
        let name = match (kind, parts) {
            ("hit", [a, b]) => format!("{a} hits {b}"),
            ("leave", [a, b]) => format!("{a} leaves {b}"),
            ("slide", [a, b]) => format!("{a} starts to slide on {b}"),
            ("hold", [a, b]) => format!("{a} stops sliding on {b}"),
            ("tighten", [a]) => format!("{a} tightens"),
            ("slacken", [a]) => format!("{a} goes slack"),
            ("break", [a]) => format!("{a} breaks"),
            ("jam", [a]) => format!("{a} is pulled in up to a pulley"),
            (_, [a, ..]) => format!("{a} reached"),
            _ => kind.into(),
        };
        let parts = parts.iter().map(|p| p.to_string()).collect();
        self.events.push(EventRecord { name: name.into(), t, kind: Some(kind), parts });
    }

    /// Let bodies that run into each other collide, then find the modes. Returns the heat of the
    /// impacts and the work motors did during them.
    fn settle(&mut self, q: &[f64], u: &mut Vec<f64>, t: f64) -> Result<Powers> {
        let w = self.w;
        let mut total = Powers::default();
        for round in 0.. {
            let near: Vec<usize> = (0..w.candidates.len())
                .filter(|i| w.candidates[*i].rope.is_none_or(|r| self.ropes[r]))
                .filter(|i| w.gap(*i, q, self.length).is_some_and(|g| g.abs() <= DEEP * self.length && g <= 10.0 * self.length))
                .collect();
            let closing: Vec<f64> = near.iter().map(|i| dot(&w.candidates[*i].gap.jacobian(q), u)).collect();
            if closing.iter().all(|c| *c >= -self.speed) {
                // Something that parts so slowly that it falls back within the smallest length has
                // not parted at all, provided a force presses it on.
                let slow = (2.0 * self.length * self.acceleration / 1e-8).sqrt().max(self.speed);
                let slower = |limit: f64| -> Vec<(usize, f64)> {
                    near.iter().copied().zip(closing.iter().copied()).filter(|(_, c)| *c <= limit).collect()
                };
                let mut touching = slower(slow);
                if touching.iter().any(|(_, c)| *c > self.speed) {
                    let which: Vec<usize> = touching.iter().map(|x| x.0).collect();
                    self.choose(&which, q, u, t)?;
                    let (a, _) = self.solve(q, u, t);
                    let pressed: Vec<usize> =
                        self.closed().into_iter().zip(&a.normal).filter(|(_, f)| **f > 10.0 * self.force).map(|(i, _)| i).collect();
                    touching.retain(|(i, c)| *c <= self.speed || pressed.contains(i));
                }
                let which: Vec<usize> = touching.iter().map(|x| x.0).collect();
                self.choose(&which, q, u, t)?;
                if touching.iter().any(|(_, c)| *c > self.speed) {
                    let before = w.kinetic(u);
                    self.correct(&mut q.to_vec(), u, t);
                    total.heat += before - w.kinetic(u);
                }
                return Ok(total);
            }
            if round > 50 {
                return err(format!("the impacts at t = {t:.6} s do not come to an end"));
            }
            let fixed = self.fixed_rows(q, |l| l.item.drive());
            let touches: Vec<Touch> = near
                .iter()
                .zip(&closing)
                .map(|(i, c)| {
                    let m = w.candidates[*i].material;
                    let bounce = if -c > REST * self.fastest { m.restitution } else { 0.0 };
                    Touch {
                        normal: Row { row: w.candidates[*i].gap.jacobian(q), target: if *c < 0.0 { -bounce * c } else { 0.0 } },
                        along: w.candidates[*i].slip.as_ref().map(|s| Row { row: s.jacobian(q), target: 0.0 }),
                        rest_friction: m.rest,
                        slide_friction: m.slide,
                        sliding: None,
                    }
                })
                .collect();
            let mass = self.force / self.acceleration;
            let question = Question { inverse_mass: &self.inverse_mass, free: u, fixed: &fixed, touches: &touches, small_x: 0.1 * self.speed, small_force: 0.1 * mass * self.speed };
            let drives: Vec<f64> =
                w.links.iter().zip(&self.links).filter(|(_, w)| **w).map(|(l, _)| l.item.drive()).collect();
            let before = w.kinetic(u);
            let work = |a: &Answer| drives.iter().zip(&a.fixed).map(|(d, f)| d * f).sum::<f64>();
            let loss = |a: &Answer| before - w.kinetic(&a.x) + work(a);
            let found = question.answer(None).map(|(_, a)| a).filter(|a| loss(a) >= -1e-12 * before);
            let (a, other_law) = match found {
                Some(a) => (a, false),
                None => self.squeeze(&question, &near, &closing, u, t)?,
            };
            total.heat += loss(&a).max(0.0);
            total.supplied += work(&a);
            *u = a.x;
            if other_law {
                self.warn("in some impacts Newton's law would have created energy; Poisson's law was used for them");
            }
            for (k, i) in near.iter().enumerate() {
                if closing[k] < -self.speed {
                    self.impact(*i, t);
                }
            }
        }
        unreachable!("the loop returns")
    }

    /// Newton's law of impact can create energy where friction acts at a slant. Then the bodies
    /// first come to rest against each other, which never gains energy, and the rebound repeats
    /// the share `restitution` of the same impulses, which does not either.
    fn squeeze(&self, q: &Question, near: &[usize], closing: &[f64], u: &[f64], t: f64) -> Result<(Answer, bool)> {
        let soft: Vec<Touch> = q
            .touches
            .iter()
            .map(|x| Touch { normal: Row { row: x.normal.row.clone(), target: 0.0 }, ..x.clone() })
            .collect();
        let Some((_, mut a)) = (Question { touches: &soft, ..*q }).answer(None) else {
            return err(format!("no impact at t = {t:.6} s obeys the laws of impact and friction together"));
        };
        let hard = near.iter().zip(closing).filter(|(_, c)| -**c > REST * self.fastest);
        let bounce = hard.map(|(i, _)| self.w.candidates[*i].material.restitution).fold(1.0, f64::min);
        let slow = !closing.iter().any(|c| -*c > REST * self.fastest);
        if bounce > 0.0 && !slow {
            for (x, u) in a.x.iter_mut().zip(u) {
                *x += bounce * (*x - u);
            }
            a.fixed.iter_mut().for_each(|f| *f *= 1.0 + bounce);
        }
        Ok((a, bounce > 0.0 && !slow))
    }

    fn warn(&mut self, text: &str) {
        if !self.warnings.iter().any(|w| w == text) {
            self.warnings.push(text.into());
        }
    }

    fn impact(&mut self, i: usize, t: f64) {
        let w = self.w;
        let c = &w.candidates[i];
        let (kind, parts) = match (c.pair, c.rope) {
            (Some(p), _) => ("hit", vec![w.bodies[w.pairs[p].a].id.as_str(), w.bodies[w.pairs[p].b].id.as_str()]),
            (_, Some(r)) => ("tighten", vec![w.ropes[r].id.as_str()]),
            _ => return,
        };
        // Several corners of one body hit together.
        let same = |e: &EventRecord| e.t == t && e.kind == Some(kind) && e.parts == parts;
        if !self.events.iter().rev().take(8).any(same) {
            self.log(t, kind, &parts);
        }
    }

    fn choose(&mut self, touching: &[usize], q: &[f64], u: &[f64], t: f64) -> Result<()> {
        let (f, _) = self.w.forces(q, u, t, &self.pulls);
        let free: Vec<f64> = f.iter().zip(&self.inverse_mass).map(|(f, m)| f * m).collect();
        let fixed = self.fixed_rows(q, |l| -l.item.bias(q, u));
        let touches = self.touches(touching, q, u);
        let guess: Vec<Mode> = touching
            .iter()
            .zip(&touches)
            .map(|(i, t)| match (self.modes[*i], t.sliding, &t.along) {
                (_, _, None) => Mode::Smooth,
                (_, Some(s), _) => Mode::Slip(s),
                (m @ Mode::Limit(_), None, _) => m,
                _ => Mode::Stick,
            })
            .collect();
        let question = Question { inverse_mass: &self.inverse_mass, free: &free, fixed: &fixed, touches: &touches, small_x: 0.1 * self.acceleration, small_force: 0.1 * self.force };
        let Some((modes, a)) = question.answer(Some(&guess)) else {
            return err(format!("at t = {t:.6} s no forces obey all connections and Coulomb's law of friction together (Painlevé's paradox, or connections that contradict each other)"));
        };
        self.unique &= a.unique || touching.is_empty();
        self.modes = vec![Mode::Open; self.modes.len()];
        for (i, m) in touching.iter().zip(modes) {
            self.modes[*i] = m;
        }
        Ok(())
    }

    /// Remove the small error a step leaves in positions and velocities.
    fn correct(&self, q: &mut [f64], u: &mut [f64], t: f64) {
        let closed = self.closed();
        let whole = || self.w.links.iter().zip(&self.links).filter(|(_, w)| **w).map(|(l, _)| &l.item);
        let project = |rows: Vec<Row>, x: &mut [f64]| {
            let still = vec![0.0; self.n];
            let question = Question { inverse_mass: &self.inverse_mass, free: &still, fixed: &rows, touches: &[], small_x: 1.0, small_force: 1.0 };
            for (x, d) in x.iter_mut().zip(question.solve(&[]).x) {
                *x += d;
            }
        };
        for _ in 0..2 {
            let gaps = closed.iter().map(|i| &self.w.candidates[*i].gap);
            let rows: Vec<Row> = whole().chain(gaps).map(|l| Row { row: l.jacobian(q), target: -l.value(q, t) }).collect();
            if rows.is_empty() {
                return;
            }
            project(rows, q);
        }
        let gaps = closed.iter().map(|i| &self.w.candidates[*i].gap);
        let stuck = closed.iter().filter(|i| matches!(self.modes[**i], Mode::Stick | Mode::Limit(_)));
        let stuck = stuck.filter_map(|i| self.w.candidates[*i].slip.as_ref());
        let rows = whole().chain(gaps).chain(stuck).map(|l| {
            let row = l.jacobian(q);
            let target = l.drive() - dot(&row, u);
            Row { row, target }
        });
        project(rows.collect(), u);
    }

    fn watches(&self) -> Vec<Watch> {
        let w = self.w;
        let mut out = Vec::new();
        for (i, mode) in self.modes.iter().enumerate() {
            if w.candidates[i].rope.is_some_and(|r| !self.ropes[r]) {
                continue;
            }
            match mode {
                Mode::Open => out.push(Watch::Gap(i)),
                m => {
                    out.push(Watch::Force(i));
                    if w.candidates[i].rope.is_some() {
                        out.push(Watch::Jam(i));
                    }
                    if w.candidates[i].pair.is_some() {
                        out.push(Watch::Face(i));
                    }
                    match m {
                        Mode::Stick => out.push(Watch::Grip(i)),
                        Mode::Slip(_) => out.push(Watch::Slide(i)),
                        Mode::Limit(_) => out.push(Watch::Held(i)),
                        _ => {}
                    }
                }
            }
        }
        let weak = |s: f64| s.is_finite();
        out.extend((0..w.ropes.len()).filter(|i| self.ropes[*i] && weak(w.ropes[*i].strength)).map(Watch::Rope));
        out.extend((0..w.pulls.len()).filter(|i| self.pulls[*i] && weak(w.pulls[*i].strength)).map(Watch::Spring));
        out.extend((0..w.links.len()).filter(|i| self.links[*i] && weak(w.links[*i].strength)).map(Watch::Rod));
        out.extend((0..w.stops.len()).map(Watch::Stop));
        out
    }

    /// Positive while nothing happens. The answer holds the forces at this moment.
    fn measure(&self, watch: Watch, y: &[f64], t: f64, a: &Answer, stops: &[Read]) -> f64 {
        let w = self.w;
        let (q, u) = (&y[..self.n], &y[self.n..2 * self.n]);
        let at = |i: usize| self.closed().iter().position(|c| *c == i).expect("a closed contact");
        match watch {
            Watch::Gap(i) => w.gap(i, q, self.length).unwrap_or(f64::MAX),
            Watch::Force(i) => a.normal[at(i)] + self.force,
            Watch::Grip(i) => {
                let k = at(i);
                w.candidates[i].material.rest * a.normal[k] - a.along[k].abs() + self.force
            }
            Watch::Slide(i) => {
                let Mode::Slip(s) = self.modes[i] else { return 1.0 };
                s * dot(&w.candidates[i].slip.as_ref().expect("friction").jacobian(q), u)
            }
            Watch::Held(i) => {
                let slip = w.candidates[i].slip.as_ref().expect("friction");
                10.0 * self.acceleration - (dot(&slip.jacobian(q), &a.x) + slip.bias(q, u)).abs()
            }
            Watch::Face(i) => if w.gap(i, q, 1e3 * self.length).is_some() { 1.0 } else { -1.0 },
            Watch::Rope(i) => w.ropes[i].strength - self.read(Read::Rope(i), y, t, a),
            Watch::Spring(i) => w.pulls[i].strength - self.read(Read::Pull(i), y, t, a),
            Watch::Rod(i) => w.links[i].strength - self.read(Read::Rod(i), y, t, a),
            Watch::Jam(i) => w.candidates[i].gap.shortest_piece(q) - self.jam[i],
            Watch::Stop(i) => {
                let d = self.read(stops[i], y, t, a) - w.stops[i].level;
                if w.stops[i].falling { d } else { -d }
            }
        }
    }

    /// Size below which a watched value is no sign of an event by itself.
    fn slack(&self, watch: Watch) -> f64 {
        match watch {
            Watch::Gap(_) => self.length,
            Watch::Slide(_) => self.speed,
            _ => 0.0,
        }
    }

    fn read(&self, what: Read, y: &[f64], _t: f64, a: &Answer) -> f64 {
        let w = self.w;
        let (q, u) = (&y[..self.n], &y[self.n..2 * self.n]);
        let link = |i: usize| -> f64 {
            if !self.links[i] {
                return 0.0;
            }
            a.fixed[(0..i).filter(|k| self.links[*k]).count()]
        };
        let closed = |f: &dyn Fn(&Candidate) -> bool, of: &[f64]| -> f64 {
            self.closed().iter().zip(of).filter(|(i, _)| f(&w.candidates[**i])).map(|(_, x)| x).sum()
        };
        match what {
            // Rounding of a body at rest is no velocity.
            Read::State(i) if i >= self.n && y[i].abs() < 1e-14 * self.fastest => 0.0,
            Read::State(i) => y[i],
            Read::Stretch(i) => match &w.pulls[i].item {
                Pull::Spring { a, b, .. } => (place(q, a.body, a.at) - place(q, b.body, b.at)).norm(),
                _ => 0.0,
            },
            Read::Pull(i) => if self.pulls[i] { w.spring(&w.pulls[i].item, q, u).0 } else { 0.0 },
            Read::Rod(i) => -link(i),
            Read::Joint(i) => link(i).hypot(link(i + 1)),
            Read::Torque(i) => link(i),
            Read::Rope(r) => closed(&|c| c.rope == Some(r), &a.normal),
            Read::Normal(p) => closed(&|c| c.pair == Some(p), &a.normal),
            Read::Friction(p) => closed(&|c| c.pair == Some(p), &a.along),
            Read::Kinetic => w.kinetic(u),
            Read::Potential => w.potential(q, &self.pulls) - self.height,
            Read::Heat => y[2 * self.n],
            Read::Supplied => y[2 * self.n + 1],
        }
    }

    fn ledger(&self, y: &[f64]) -> Ledger {
        Ledger {
            kinetic: self.w.kinetic(&y[self.n..2 * self.n]),
            potential: self.w.potential(&y[..self.n], &self.pulls) - self.height,
            heat: y[2 * self.n],
            supplied: y[2 * self.n + 1],
        }
    }

    /// Log what changed between two states of the contacts.
    fn compare(&mut self, before: &[Status], t: f64) {
        let w = self.w;
        for (k, (b, now)) in before.iter().zip(self.status()).enumerate() {
            if let Some(p) = w.pairs.get(k) {
                let parts = [w.bodies[p.a].id.as_str(), w.bodies[p.b].id.as_str()];
                match (b.closed, now.closed) {
                    (true, false) => self.log(t, "leave", &parts),
                    (true, true) if !b.sliding && now.sliding => self.log(t, "slide", &parts),
                    (true, true) if b.sliding && !now.sliding => self.log(t, "hold", &parts),
                    _ => {}
                }
            } else if b.closed && !now.closed {
                let r = k - w.pairs.len();
                if self.ropes[r] {
                    self.log(t, "slacken", &[w.ropes[r].id.as_str()]);
                }
            }
        }
    }
}

struct Tracked {
    at: At,
    read: Read,
    scalar: Scalar,
}

fn simulate(w: &World, s: &Settings, end: f64, span: f64) -> Result<(Run, bool)> {
    let mut sim = Sim::new(w)?;
    let n = sim.n;
    let defs = definitions(w);
    let stops: Vec<Read> = w.stops.iter().map(|x| definition(w, &x.of).map(|d| d.read)).collect::<Result<_>>()?;
    let (mut q, mut u) = (w.q.clone(), w.u.clone());
    let lost = sim.start(&mut q, &mut u)?;
    let mut y = [q, u, vec![lost.heat, lost.supplied]].concat();
    let baseline = sim.ledger(&y).balance();
    let mut tracked = measures(w)?;
    let (a, _) = sim.solve(&y[..n], &y[n..2 * n], 0.0);
    for m in &mut tracked {
        m.scalar.value = sim.read(m.read, &y, 0.0, &a);
    }

    let mut stepper = Stepper::new(s.method, s.rtol, end, &y);
    let energy = sim.force / 1e-8 * sim.length / LENGTH;
    let floor: Vec<f64> = (0..y.len())
        .map(|i| match i {
            i if i < n => sim.length / LENGTH,
            i if i < 2 * n => sim.fastest,
            _ => energy,
        })
        .collect();
    stepper.at_least(&floor);
    if let Some(step) = s.step {
        stepper.h_max = stepper.h_max.min(step);
    }
    // A step must not carry a body through another one unseen.
    let thin = w.bodies.iter().filter(|b| !b.fixed && b.size > 0.0).map(|b| b.size).fold(f64::INFINITY, f64::min);
    let usual = stepper.h_max;

    let sample = |k: usize| span * k as f64 / (s.samples - 1) as f64;
    let mut times = Vec::new();
    let mut values: Vec<Vec<f64>> = vec![Vec::new(); defs.len()];
    let mut record = |sim: &Sim, t: f64, y: &[f64], times: &mut Vec<f64>| {
        let (a, _) = sim.solve(&y[..n], &y[n..2 * n], t);
        times.push(t);
        for (d, v) in defs.iter().zip(&mut values) {
            v.push(sim.read(d.read, y, t, &a));
        }
    };
    record(&sim, 0.0, &y, &mut times);

    // At rest no energy moves; rounding is then compared with what the setup could move.
    let (mut t, mut drift, mut turnover) = (0.0, 0.0f64, 1e-6 * energy);
    let (mut stopped, mut crowd, mut last_event) = (false, 0, f64::NEG_INFINITY);
    let mut watches = sim.watches();
    let (mut armed, mut levels) = arm(&sim, &watches, &y, t, &stops);
    let mut muted = vec![false; watches.len()];
    let mut f0 = Vec::new();
    while t < end {
        if thin.is_finite() {
            let fast = (0..w.bodies.len()).map(|i| v(y[n + 3 * i], y[n + 3 * i + 1]).norm()).fold(0.0, f64::max);
            stepper.h_max = usual.min(4.0 * thin / fast.max(0.05 * sim.fastest));
        }
        let rhs = |t: f64, y: &[f64], dy: &mut [f64]| {
            let (a, p) = sim.solve(&y[..n], &y[n..2 * n], t);
            dy[..n].copy_from_slice(&y[n..2 * n]);
            dy[n..2 * n].copy_from_slice(&a.x);
            dy[2 * n] = p.heat;
            dy[2 * n + 1] = p.supplied;
        };
        if f0.is_empty() {
            f0 = stepper.eval(&rhs, t, &y);
        }
        let seg = stepper.step(&rhs, t, &y, &f0, end - t)?;
        if stepper.steps > MAX_STEPS {
            return err(format!("more than {MAX_STEPS} steps are needed; shorten the duration"));
        }
        let found = first(&sim, &watches, &levels, &mut armed, &mut muted, &seg, &stops);
        let upto = found.map_or(1.0, |f| f.0);
        while times.len() < s.samples {
            let ts = sample(times.len());
            let x = (ts - seg.t0) / seg.h;
            if x > upto + 1e-9 {
                break;
            }
            record(&sim, ts, &seg.at(if x > 1.0 - 1e-9 { 1.0 } else { x }), &mut times);
        }
        for m in &mut tracked {
            follow(&sim, m, &seg, upto);
        }
        y = seg.at(upto);
        t = if upto >= 1.0 && end - (seg.t0 + seg.h) < 1e-13 * end { end } else { seg.t0 + upto * seg.h };
        let (mut q, mut u) = (y[..n].to_vec(), y[n..2 * n].to_vec());
        sim.correct(&mut q, &mut u, t);
        for i in 0..w.bodies.len() {
            sim.fastest = sim.fastest.max(v(u[3 * i], u[3 * i + 1]).norm());
        }
        f0.clear();
        if let Some((_, k)) = found {
            if let Watch::Stop(_) | Watch::Jam(_) = watches[k] {
                match watches[k] {
                    Watch::Stop(i) => sim.log(t, "stop", &[w.stops[i].of.as_str()]),
                    Watch::Jam(i) => sim.log(t, "jam", &[w.ropes[w.candidates[i].rope.expect("a rope")].id.as_str()]),
                    _ => {}
                }
                y[..n].copy_from_slice(&q);
                y[n..2 * n].copy_from_slice(&u);
                stopped = true;
            } else {
                crowd = if t - last_event < 1e-11 * end { crowd + 1 } else { 0 };
                last_event = t;
                if crowd > 60 || sim.events.len() > MAX_EVENTS {
                    return err(format!("too many events around t = {t:.6} s; the contacts do not settle"));
                }
                let before = sim.status();
                match watches[k] {
                    Watch::Rope(i) => {
                        sim.ropes[i] = false;
                        sim.log(t, "break", &[w.ropes[i].id.as_str()]);
                    }
                    Watch::Spring(i) => {
                        // What the spring had stored is lost as sound and heat.
                        y[2 * n] += w.stored(i, &q);
                        sim.pulls[i] = false;
                        sim.log(t, "break", &[w.pulls[i].id.as_str()]);
                    }
                    Watch::Rod(i) => {
                        sim.links[i] = false;
                        sim.log(t, "break", &[w.links[i].id.as_str()]);
                    }
                    _ => {}
                }
                let impact = sim.settle(&q, &mut u, t)?;
                y[2 * n] += impact.heat;
                y[2 * n + 1] += impact.supplied;
                sim.compare(&before, t);
                watches = sim.watches();
                y[..n].copy_from_slice(&q);
                y[n..2 * n].copy_from_slice(&u);
                (armed, levels) = arm(&sim, &watches, &y, t, &stops);
                muted = vec![false; watches.len()];
            }
        } else {
            y[..n].copy_from_slice(&q);
            y[n..2 * n].copy_from_slice(&u);
        }
        let ledger = sim.ledger(&y);
        drift = drift.max((ledger.balance() - baseline).abs());
        turnover = turnover.max(ledger.turnover());
        if stopped {
            if t > times[times.len() - 1] * (1.0 + 1e-12) {
                record(&sim, t, &y, &mut times);
            }
            break;
        }
    }

    let (a, _) = sim.solve(&y[..n], &y[n..2 * n], t);
    for m in tracked.iter_mut().filter(|m| m.at == At::End) {
        m.scalar.value = sim.read(m.read, &y, t, &a);
    }
    if !sim.unique {
        sim.warn("the split of forces among several supports is not determined for rigid bodies; the most even one is shown");
    }
    if sim.fastest > NEWTONIAN_SPEED {
        sim.warn("speeds above 1 % of the speed of light: relativistic effects are not included");
    }
    let drift = drift / turnover;
    if drift > 1e-3 {
        sim.warn("the energy account is off by more than 0.1 %; tighten the solver settings");
    }
    let mut columns = vec![Column { name: "t".into(), unit: "s".into(), description: "time".into(), values: times }];
    columns.extend(defs.iter().zip(values).map(|(d, values)| Column {
        name: d.name.clone().into(),
        unit: d.unit.into(),
        description: d.about.into(),
        values,
    }));
    let mut summary = vec![Scalar { name: "end_time".into(), value: t, unit: "s".into(), description: "end of the run".into() }];
    summary.extend(tracked.into_iter().map(|m| m.scalar));
    let run = Run {
        model: super::ID,
        columns,
        summary,
        events: sim.events,
        checks: Checks {
            exact_solution_error: None,
            conserved: vec![Drift { name: "energy account".into(), max_relative_drift: drift }],
        },
        warnings: sim.warnings,
        solver: Stats {
            method: s.method,
            steps: stepper.steps,
            rejected_steps: stepper.rejected,
            evaluations: stepper.evaluations,
        },
    };
    Ok((run, stopped))
}

/// The measures of the setup, or if there are none the final places and the greatest tensions.
fn measures(w: &World) -> Result<Vec<Tracked>> {
    let make = |name: String, d: &Definition, at: At| Tracked {
        at,
        read: d.read,
        scalar: Scalar { name: name.into(), value: 0.0, unit: d.unit.into(), description: d.about.into() },
    };
    if !w.measures.is_empty() {
        return w.measures.iter().map(|m| Ok(make(m.name.clone(), &definition(w, &m.of)?, m.at))).collect();
    }
    let mut out = Vec::new();
    for d in definitions(w) {
        match d.read {
            Read::State(i) if i < 3 * w.bodies.len() && i % 3 < 2 => out.push(make(format!("final {}", d.name), &d, At::End)),
            Read::Rope(_) | Read::Rod(_) | Read::Pull(_) => out.push(make(format!("max {}", d.name), &d, At::Max)),
            _ => {}
        }
    }
    Ok(out)
}

/// Follow a greatest or smallest value through a step, independent of the samples.
fn follow(sim: &Sim, m: &mut Tracked, seg: &Segment, upto: f64) {
    let sign = match m.at {
        At::Max => 1.0,
        At::Min => -1.0,
        _ => return,
    };
    let value = |x: f64| {
        let (y, t) = (seg.at(x), seg.t0 + x * seg.h);
        let a = match m.read {
            Read::State(_) | Read::Stretch(_) | Read::Pull(_) => Answer::default(),
            _ => sim.solve(&y[..sim.n], &y[sim.n..2 * sim.n], t).0,
        };
        sign * sim.read(m.read, &y, t, &a)
    };
    let grid = 8;
    let at = |k: usize| upto * k as f64 / grid as f64;
    let (k, best) = (0..=grid).map(|k| (k, value(at(k)))).max_by(|a, b| a.1.total_cmp(&b.1)).expect("a grid");
    let mut top = best;
    // Only a peak that can beat the present one is worth refining.
    if best >= sign * m.scalar.value - best.abs() * 0.1 {
        let point = |x: f64| (x, value(x));
        let (lo, hi) = (at(k.saturating_sub(1)), at((k + 1).min(grid)));
        let middle = if k == 0 || k == grid { point((lo + hi) / 2.0) } else { (at(k), best) };
        let mut three = [point(lo), middle, point(hi)];
        // Towards the peak of the parabola through three points, again and again.
        for _ in 0..12 {
            let [(x0, f0), (x1, f1), (x2, f2)] = three;
            let (left, right) = ((f1 - f0) / (x1 - x0), (f2 - f1) / (x2 - x1));
            let bend = (right - left) / (x2 - x0);
            let peak = (x0 + x1) / 2.0 - left / (2.0 * bend);
            if !(bend < 0.0 && peak > x0 && peak < x2) || (peak - x1).abs() < 1e-9 * (x2 - x0) {
                break;
            }
            let new = point(peak);
            let gain = new.1 - top;
            top = top.max(new.1);
            if gain.abs() <= 1e-14 * top.abs() {
                break;
            }
            three = match (peak < x1, new.1 > f1) {
                (true, true) => [three[0], new, three[1]],
                (true, false) => [new, three[1], three[2]],
                (false, true) => [three[1], new, three[2]],
                (false, false) => [three[0], three[1], new],
            };
        }
    }
    m.scalar.value = sign * (sign * m.scalar.value).max(top);
}

/// Which watches may report the next fall through zero, and the level below which the others do:
/// zero less the slack, or less than that if the value is negative from the start.
fn arm(sim: &Sim, watches: &[Watch], y: &[f64], t: f64, stops: &[Read]) -> (Vec<bool>, Vec<f64>) {
    let (a, _) = sim.solve(&y[..sim.n], &y[sim.n..2 * sim.n], t);
    let one = |w: &Watch| {
        let (value, slack) = (sim.measure(*w, y, t, &a, stops), sim.slack(*w));
        (value > slack, if slack > 0.0 { value.min(0.0) - slack } else { 0.0 })
    };
    watches.iter().map(one).unzip()
}

/// The earliest event in a step: its place in the step and its index.
fn first(sim: &Sim, watches: &[Watch], levels: &[f64], armed: &mut [bool], muted: &mut [bool], seg: &Segment, stops: &[Read]) -> Option<(f64, usize)> {
    // The forces are only needed if something depends on them.
    let forces = !watches.iter().all(|w| matches!(w, Watch::Gap(_) | Watch::Slide(_) | Watch::Face(_) | Watch::Jam(_)));
    let state = |x: f64| {
        let (y, t) = (seg.at(x), seg.t0 + x * seg.h);
        let a = if forces { sim.solve(&y[..sim.n], &y[sim.n..2 * sim.n], t).0 } else { Answer::default() };
        (y, t, a)
    };
    let mut left = 0.0;
    for k in 1..=PROBES {
        let x = k as f64 / PROBES as f64;
        let (y, t, a) = state(x);
        let mut found: Option<(f64, usize)> = None;
        for (i, w) in watches.iter().enumerate() {
            let g = sim.measure(*w, &y, t, &a, stops);
            let slack = sim.slack(*w);
            if g > slack {
                armed[i] = true;
                muted[i] = false;
            }
            // A stop level already passed at the start waits until it is crossed again.
            let waits = matches!(w, Watch::Stop(_)) && !armed[i];
            if muted[i] || waits || !(g < levels[i] || (armed[i] && g < 0.0)) {
                continue;
            }
            let level = if armed[i] { 0.0 } else { levels[i] };
            let (mut lo, mut hi) = (left, x);
            for _ in 0..60 {
                let mid = (lo + hi) / 2.0;
                if mid <= lo || mid >= hi {
                    break;
                }
                let (y, t, a) = state(mid);
                if sim.measure(*w, &y, t, &a, stops) < level { hi = mid } else { lo = mid }
            }
            if let Watch::Gap(_) = w {
                // The two came to face each other when one was behind the other already.
                let (y, t, a) = state(hi);
                if sim.measure(*w, &y, t, &a, stops) < -DEEP * sim.length {
                    muted[i] = true;
                    armed[i] = false;
                    continue;
                }
            }
            if found.is_none_or(|f| hi < f.0) {
                found = Some((hi, i));
            }
        }
        if found.is_some() {
            return found;
        }
        left = x;
    }
    None
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}
