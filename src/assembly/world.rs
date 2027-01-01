//! The assembled problem in numbers: bodies, connections, forces and possible contacts.

use super::geometry::{place, point, v, V};
use super::links::{Anchor, Link};

#[derive(Debug, Clone)]
pub struct Body {
    pub id: String,
    pub mass: f64,
    pub inertia: f64,
    pub fixed: bool,
    /// A body without extent does not turn.
    pub turns: bool,
    /// Round corners and discs: place and radius.
    pub rounds: Vec<(V, f64)>,
    /// Flat sides: start, outward normal, length. The side runs to the right of the normal.
    pub sides: Vec<(V, V, f64)>,
    /// Smallest extent, 0 for a point.
    pub size: f64,
}

/// Forces that depend on positions and velocities.
#[derive(Debug, Clone)]
pub enum Pull {
    Spring { a: Anchor, b: Anchor, stiffness: f64, damping: f64, length: f64, pull_only: bool },
    Torsion { a: usize, b: usize, stiffness: f64, damping: f64, angle: f64 },
    /// Outside force, constant or swinging.
    Force { on: Anchor, force: V, frequency: f64, phase: f64 },
    /// Outside torque on `a`, with the opposite one on `b`.
    Torque { a: usize, b: usize, torque: f64 },
    /// Linear and quadratic resistance of the surrounding medium.
    Drag { body: usize, linear: f64, quadratic: f64, wind: V },
}

#[derive(Debug, Clone)]
pub struct Named<T> {
    pub id: String,
    pub item: T,
    /// Tension at which it breaks.
    pub strength: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct Material {
    pub rest: f64,
    pub slide: f64,
    pub restitution: f64,
}

/// Something that can be open or closed: a contact, or a rope that is slack or tight.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub gap: Link,
    pub slip: Option<Link>,
    pub material: Material,
    /// Index into `pairs`, or None for a rope.
    pub pair: Option<usize>,
    /// Index into `ropes`.
    pub rope: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct Pair {
    pub a: usize,
    pub b: usize,
    pub first: usize,
    pub count: usize,
}

#[derive(Debug, Clone)]
pub struct Stop {
    pub of: String,
    pub level: f64,
    pub falling: bool,
}

#[derive(Debug, Clone)]
pub struct Measure {
    pub name: String,
    pub of: String,
    pub at: At,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum At {
    Start,
    End,
    Min,
    Max,
}

#[derive(Debug, Clone)]
pub struct World {
    pub bodies: Vec<Body>,
    pub gravity: f64,
    /// Connections that always hold; those of one connection share an id.
    pub links: Vec<Named<Link>>,
    pub pulls: Vec<Named<Pull>>,
    pub ropes: Vec<Named<()>>,
    pub candidates: Vec<Candidate>,
    pub pairs: Vec<Pair>,
    pub stops: Vec<Stop>,
    pub measures: Vec<Measure>,
    /// Initial positions and velocities.
    pub q: Vec<f64>,
    pub u: Vec<f64>,
}

/// Rate at which the forces turn energy into heat, and at which the outside feeds it in.
#[derive(Debug, Clone, Copy, Default)]
pub struct Powers {
    pub heat: f64,
    pub supplied: f64,
}

impl World {
    pub fn inverse_mass(&self) -> Vec<f64> {
        self.bodies
            .iter()
            .flat_map(|b| {
                let m = if b.fixed { 0.0 } else { 1.0 / b.mass };
                let i = if b.fixed || !b.turns { 0.0 } else { 1.0 / b.inertia };
                [m, m, i]
            })
            .collect()
    }

    /// Generalised forces, without those of connections and contacts.
    pub fn forces(&self, q: &[f64], u: &[f64], t: f64, whole: &[bool]) -> (Vec<f64>, Powers) {
        let mut f = vec![0.0; q.len()];
        let mut powers = Powers::default();
        for (i, b) in self.bodies.iter().enumerate() {
            if !b.fixed {
                f[3 * i + 1] -= b.mass * self.gravity;
            }
        }
        let push = |f: &mut Vec<f64>, a: Anchor, force: V| {
            let arm = a.at.turned(q[3 * a.body + 2]);
            f[3 * a.body] += force.x;
            f[3 * a.body + 1] += force.y;
            f[3 * a.body + 2] += arm.cross(force);
        };
        for (pull, _) in self.pulls.iter().zip(whole).filter(|(_, w)| **w) {
            match &pull.item {
                Pull::Spring { a, b, .. } => {
                    let (force, dissipated) = self.spring(&pull.item, q, u);
                    let d = place(q, b.body, b.at) - place(q, a.body, a.at);
                    let n = d.norm();
                    if n > 0.0 {
                        push(&mut f, *a, d.times(force / n));
                        push(&mut f, *b, d.times(-force / n));
                    }
                    powers.heat += dissipated;
                }
                Pull::Torsion { a, b, stiffness, damping, angle } => {
                    let (turn, rate) = (q[3 * a + 2] - q[3 * b + 2], u[3 * a + 2] - u[3 * b + 2]);
                    let torque = -stiffness * (turn - angle) - damping * rate;
                    f[3 * a + 2] += torque;
                    f[3 * b + 2] -= torque;
                    powers.heat += damping * rate * rate;
                }
                Pull::Force { on, force, frequency, phase } => {
                    let now = force.times((frequency * t + phase).cos());
                    push(&mut f, *on, now);
                    powers.supplied += now.dot(point(q, u, on.body, on.at).1);
                }
                Pull::Torque { a, b, torque } => {
                    f[3 * a + 2] += torque;
                    f[3 * b + 2] -= torque;
                    powers.supplied += torque * (u[3 * a + 2] - u[3 * b + 2]);
                }
                Pull::Drag { body, linear, quadratic, wind } => {
                    let speed = v(u[3 * body], u[3 * body + 1]);
                    let through = speed - *wind;
                    let force = through.times(-(linear + quadratic * through.norm()));
                    f[3 * body] += force.x;
                    f[3 * body + 1] += force.y;
                    // Against still air all of it is heat; a wind also does work on the body.
                    powers.heat -= force.dot(through);
                    powers.supplied += force.dot(*wind);
                }
            }
        }
        (f, powers)
    }

    /// Pull of a spring on its ends, and the power its damper takes out.
    pub fn spring(&self, pull: &Pull, q: &[f64], u: &[f64]) -> (f64, f64) {
        let Pull::Spring { a, b, stiffness, damping, length, pull_only } = pull else { return (0.0, 0.0) };
        let ((pa, va), (pb, vb)) = (point(q, u, a.body, a.at), point(q, u, b.body, b.at));
        let d = pb - pa;
        let n = d.norm();
        if *pull_only && n <= *length {
            return (0.0, 0.0);
        }
        let rate = if n > 0.0 { d.dot(vb - va) / n } else { 0.0 };
        (stiffness * (n - length) + damping * rate, damping * rate * rate)
    }

    pub fn stored(&self, i: usize, q: &[f64]) -> f64 {
        match &self.pulls[i].item {
            Pull::Spring { a, b, stiffness, length, pull_only, .. } => {
                let n = (place(q, a.body, a.at) - place(q, b.body, b.at)).norm();
                if *pull_only && n <= *length { 0.0 } else { stiffness * (n - length).powi(2) / 2.0 }
            }
            Pull::Torsion { a, b, stiffness, angle, .. } => {
                stiffness * (q[3 * a + 2] - q[3 * b + 2] - angle).powi(2) / 2.0
            }
            _ => 0.0,
        }
    }

    pub fn kinetic(&self, u: &[f64]) -> f64 {
        let each = |(i, b): (usize, &Body)| {
            let speed = v(u[3 * i], u[3 * i + 1]);
            (b.mass * speed.dot(speed) + b.inertia * u[3 * i + 2].powi(2)) / 2.0
        };
        self.bodies.iter().enumerate().filter(|(_, b)| !b.fixed).map(each).sum()
    }

    /// Energy of height and of the springs that are whole.
    pub fn potential(&self, q: &[f64], whole: &[bool]) -> f64 {
        let height: f64 = self
            .bodies
            .iter()
            .enumerate()
            .filter(|(_, b)| !b.fixed)
            .map(|(i, b)| b.mass * self.gravity * q[3 * i + 1])
            .sum();
        height + (0..self.pulls.len()).filter(|i| whole[*i]).map(|i| self.stored(i, q)).sum::<f64>()
    }

    /// Room left at a candidate, or None where its two features do not face each other.
    pub fn gap(&self, i: usize, q: &[f64], small: f64) -> Option<f64> {
        let c = &self.candidates[i];
        let value = c.gap.value(q, 0.0);
        let Some(pair) = c.pair else { return Some(value) };
        let pair = &self.pairs[pair];
        match &c.gap {
            Link::GapSide { round, side, normal, .. } => {
                let (best, length) = self.facing(pair, side, *normal, q)?;
                let run = self.along(round, side, *normal, q);
                (best <= small && run >= -small && run <= length + small).then_some(value)
            }
            Link::GapRound { a, b, .. } => {
                // Over a flat side the side itself is what is touched.
                let covered = |disc: &Anchor, corner: &Anchor| {
                    let sides = &self.bodies[corner.body].sides;
                    sides.iter().any(|(start, n, length)| {
                        let side = Anchor { body: corner.body, at: *start };
                        let run = self.along(disc, &side, *n, q);
                        run > small && run < length - small && self.height(disc, &side, *n, q) > 0.0
                    })
                };
                (!covered(a, b) && !covered(b, a)).then_some(value)
            }
            _ => Some(value),
        }
    }

    fn along(&self, p: &Anchor, side: &Anchor, normal: V, q: &[f64]) -> f64 {
        let d = place(q, p.body, p.at) - place(q, side.body, side.at);
        -normal.turned(q[3 * side.body + 2]).left().dot(d)
    }

    fn height(&self, p: &Anchor, side: &Anchor, normal: V, q: &[f64]) -> f64 {
        let d = place(q, p.body, p.at) - place(q, side.body, side.at);
        normal.turned(q[3 * side.body + 2]).dot(d)
    }

    /// Two bodies meet at the side that separates them best. Returns by how much this side falls
    /// short of the best one, and its length.
    fn facing(&self, pair: &Pair, side: &Anchor, normal: V, q: &[f64]) -> Option<(f64, f64)> {
        let mut best = f64::NEG_INFINITY;
        let mut own = None;
        for (body, other) in [(pair.a, pair.b), (pair.b, pair.a)] {
            for (start, n, length) in &self.bodies[body].sides {
                let at = Anchor { body, at: *start };
                let apart = self.bodies[other]
                    .rounds
                    .iter()
                    .map(|(p, r)| self.height(&Anchor { body: other, at: *p }, &at, *n, q) - r)
                    .fold(f64::INFINITY, f64::min);
                best = best.max(apart);
                if body == side.body && *start == side.at && *n == normal {
                    own = Some((apart, *length));
                }
            }
        }
        own.map(|(apart, length)| (best - apart, length))
    }

    /// A surface is a line that is solid from one side only; a body may start wholly behind it.
    pub fn behind(&self, pair: &Pair, small: f64) -> bool {
        [(pair.a, pair.b), (pair.b, pair.a)].iter().any(|(surface, other)| {
            let [(start, n, _)] = self.bodies[*surface].sides[..] else { return false };
            let side = Anchor { body: *surface, at: start };
            self.bodies[*other]
                .rounds
                .iter()
                .all(|(p, r)| self.height(&Anchor { body: *other, at: *p }, &side, n, &self.q) + r < -small)
        })
    }

    /// Total length scale of the problem.
    pub fn extent(&self) -> f64 {
        let mut far = 0.0f64;
        let moving = |i: usize| !self.bodies[i].fixed;
        for i in (0..self.bodies.len()).filter(|i| moving(*i)) {
            far = far.max(self.bodies[i].size);
            for j in (0..self.bodies.len()).filter(|j| moving(*j)) {
                let d = v(self.q[3 * i] - self.q[3 * j], self.q[3 * i + 1] - self.q[3 * j + 1]);
                far = far.max(d.norm());
            }
        }
        for l in &self.links {
            if let Link::Distance { length, .. } = l.item {
                far = far.max(length);
            }
        }
        for c in &self.candidates {
            if let Link::Slack { length, .. } = c.gap {
                far = far.max(length);
            }
        }
        for p in &self.pulls {
            if let Pull::Spring { a, b, length, .. } = &p.item {
                far = far.max(*length).max((place(&self.q, a.body, a.at) - place(&self.q, b.body, b.at)).norm());
            }
        }
        for (i, b) in self.bodies.iter().enumerate().filter(|(_, b)| !b.fixed) {
            let h = v(self.q[3 * i], self.q[3 * i + 1]).norm();
            if far == 0.0 {
                far = h.max(b.size);
            }
        }
        if far > 0.0 { far } else { 1.0 }
    }
}
