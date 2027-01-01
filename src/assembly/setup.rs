//! Reads the [setup] section and builds the world from it.

use super::geometry::{place, v, V};
use super::links::{departure, Anchor, Link, Node};
use super::run;
use super::world::*;
use crate::core::constants::G_N;
use crate::core::error::{err, hint, Error, Result};
use crate::core::model::Range;
use crate::core::problem::{Parameter, Problem};
use crate::core::scenario::{Scenario, Value};
use crate::core::sim::{Run, Settings};
use crate::core::units::{parse_quantity, parse_unit, Dim, Quantity};
use serde::Deserialize;

type Point = [Value; 2];

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum Place {
    /// Centre of a body.
    Body(String),
    /// A point fixed in space.
    Space(Point),
    /// A point of a body, in its own frame.
    On { body: String, at: Point },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum End {
    Wound { wound_on: String, winds: Winds },
    Place(Place),
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Winds {
    Clockwise,
    Counterclockwise,
}

macro_rules! section {
    ($name:ident { $($(#[$m:meta])* $field:ident : $type:ty,)* }) => {
        #[derive(Debug, Clone, Deserialize)]
        #[serde(deny_unknown_fields)]
        struct $name { $($(#[$m])* $field: $type,)* }
    };
}

section!(SetupText {
    gravity: Option<Value>,
    friction: Option<Value>,
    static_friction: Option<Value>,
    kinetic_friction: Option<Value>,
    restitution: Option<Value>,
    #[serde(default)] body: Vec<BodyText>,
    #[serde(default)] surface: Vec<SurfaceText>,
    #[serde(default)] spring: Vec<SpringText>,
    #[serde(default)] rod: Vec<RodText>,
    #[serde(default)] rope: Vec<RopeText>,
    #[serde(default)] hinge: Vec<HingeText>,
    #[serde(default)] weld: Vec<WeldText>,
    #[serde(default)] slider: Vec<SliderText>,
    #[serde(default)] gear: Vec<GearText>,
    #[serde(default)] belt: Vec<GearText>,
    #[serde(default)] torsion: Vec<TorsionText>,
    #[serde(default)] motor: Vec<MotorText>,
    #[serde(default)] force: Vec<ForceText>,
    #[serde(default)] drag: Vec<DragText>,
    #[serde(default)] contact: Vec<ContactText>,
    #[serde(default)] stop: Vec<StopText>,
    #[serde(default)] measure: Vec<MeasureText>,
});
section!(BodyText {
    id: String,
    mass: Option<Value>,
    inertia: Option<Value>,
    radius: Option<Value>,
    #[serde(default)] hollow: bool,
    size: Option<Point>,
    length: Option<Value>,
    position: Option<Point>,
    angle: Option<Value>,
    on: Option<String>,
    along: Option<Value>,
    velocity: Option<Point>,
    angular_velocity: Option<Value>,
    #[serde(default)] fixed: bool,
});
section!(SurfaceText { id: String, from: Point, to: Point, });
section!(SpringText {
    id: String,
    from: Place,
    to: Place,
    stiffness: Option<Value>,
    damping: Option<Value>,
    length: Option<Value>,
    #[serde(default)] pull_only: bool,
    strength: Option<Value>,
});
section!(RodText { id: String, from: Place, to: Place, strength: Option<Value>, });
section!(RopeText {
    id: String,
    from: End,
    to: End,
    #[serde(default)] over: Vec<Place>,
    length: Option<Value>,
    strength: Option<Value>,
});
section!(HingeText { id: String, bodies: Vec<String>, at: Point, });
section!(WeldText { id: String, bodies: [String; 2], });
section!(SliderText {
    id: String,
    body: String,
    #[serde(default)] on: Option<String>,
    direction: Value,
    #[serde(default)] turns: bool,
});
section!(GearText { id: String, bodies: [String; 2], });
section!(TorsionText {
    id: String,
    bodies: Vec<String>,
    stiffness: Option<Value>,
    damping: Option<Value>,
    angle: Option<Value>,
});
section!(MotorText { id: String, bodies: Vec<String>, torque: Option<Value>, speed: Option<Value>, });
section!(ForceText {
    id: String,
    on: Place,
    force: Point,
    frequency: Option<Value>,
    phase: Option<Value>,
});
section!(DragText {
    id: String,
    body: String,
    damping: Option<Value>,
    drag_coefficient: Option<Value>,
    area: Option<Value>,
    density: Option<Value>,
    wind: Option<Point>,
});
section!(ContactText {
    between: [String; 2],
    friction: Option<Value>,
    static_friction: Option<Value>,
    kinetic_friction: Option<Value>,
    restitution: Option<Value>,
    #[serde(default)] ignore: bool,
});
section!(StopText { when: String, below: Option<Value>, above: Option<Value>, });
section!(MeasureText { name: String, of: String, at: At, });

pub struct SetupProblem {
    title: String,
    parameters: Vec<Parameter>,
    text: SetupText,
}

/// Values of the named parameters while a world is built.
struct Values<'a> {
    parameters: &'a [Parameter],
    p: &'a [f64],
}

const M: &str = "m";

impl Values<'_> {
    fn get(&self, value: &Value, unit: &str, what: &str) -> Result<f64> {
        let want = parse_unit(unit).expect("a unit of the engine").dim;
        let (x, dim) = match value {
            Value::Text(s) if s.contains('$') => {
                let s = s.trim();
                let (sign, name) = s.strip_prefix("-$").map_or((1.0, s.trim_start_matches('$')), |n| (-1.0, n));
                let names = || self.parameters.iter().map(|p| p.name.as_ref());
                match self.parameters.iter().position(|p| p.name == name) {
                    Some(i) => (sign * self.p[i], self.parameters[i].dim),
                    None => return err(format!("{what}: '{s}' is not a parameter{}", hint(name, names()))),
                }
            }
            _ => {
                let q = parse_quantity(&value.text()).map_err(|e| Error(format!("{what}: {e}")))?;
                if q.sigma > 0.0 {
                    return err(format!("{what}: give uncertain values a name in [parameters]"));
                }
                (q.value, q.dim)
            }
        };
        // A bare 0 is the same in every unit.
        if dim != want && !(x == 0.0 && dim == Dim::NONE) {
            return err(format!("{what}: '{}' has the dimension {}, expected {}", value.text(), dim.si(), want.si()));
        }
        Ok(x)
    }

    fn or(&self, value: &Option<Value>, unit: &str, default: f64, what: &str) -> Result<f64> {
        value.as_ref().map_or(Ok(default), |x| self.get(x, unit, what))
    }

    /// A value that must be greater than 0 (`strict`) or at least 0.
    fn positive(&self, value: &Value, unit: &str, strict: bool, what: &str) -> Result<f64> {
        let x = self.get(value, unit, what)?;
        if x < 0.0 || (strict && x == 0.0) {
            return err(format!("{what} must be {}", if strict { "greater than 0" } else { "0 or greater" }));
        }
        Ok(x)
    }

    fn not_negative(&self, value: &Option<Value>, unit: &str, default: f64, what: &str) -> Result<f64> {
        value.as_ref().map_or(Ok(default), |x| self.positive(x, unit, false, what))
    }

    fn vector(&self, p: &Point, unit: &str, what: &str) -> Result<V> {
        Ok(v(self.get(&p[0], unit, what)?, self.get(&p[1], unit, what)?))
    }
}

impl SetupProblem {
    pub fn new(scenario: &Scenario) -> Result<Self> {
        let Some(setup) = &scenario.setup else {
            return err(format!("{} needs a [setup] section; see 'physiqz new setup'", super::ID));
        };
        let text: SetupText =
            serde_json::from_value(setup.clone()).map_err(|e| Error(format!("setup: {e}")))?;
        let mut parameters = Vec::new();
        for (name, value) in &scenario.parameters {
            if !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                return err(format!("parameter '{name}': use letters, digits and _ only"));
            }
            let q: Quantity =
                parse_quantity(&value.text()).map_err(|e| Error(format!("parameter '{name}': {e}")))?;
            parameters.push(Parameter {
                name: name.clone().into(),
                unit: unit_of(&value.text(), q.dim),
                dim: q.dim,
                value: q.value,
                sigma: q.sigma,
                range: Range::Any,
                doc: "".into(),
            });
        }
        let problem = SetupProblem {
            title: scenario.title.clone().unwrap_or_else(|| super::CORE.title.into()),
            parameters,
            text,
        };
        problem.build(&problem.values())?;
        Ok(problem)
    }

    fn build(&self, p: &[f64]) -> Result<World> {
        Builder { n: Values { parameters: &self.parameters, p }, s: &self.text }.build()
    }
}

/// SI unit for display: as written where that is SI already.
fn unit_of(text: &str, dim: Dim) -> String {
    let unit = text.trim_start_matches(|c: char| !c.is_alphabetic() && c != '%');
    match parse_unit(unit) {
        Ok(u) if !unit.is_empty() && u.factor == 1.0 && u.dim == dim => unit.into(),
        Ok(_) if unit == "deg" => "rad".into(),
        _ => dim.si(),
    }
}

impl Problem for SetupProblem {
    fn id(&self) -> &'static str {
        super::ID
    }
    fn title(&self) -> &str {
        &self.title
    }
    fn parameters(&self) -> &[Parameter] {
        &self.parameters
    }
    fn check(&self, p: &[f64]) -> Result<()> {
        run::check(&self.build(p)?)
    }
    fn run(&self, p: &[f64], settings: &Settings) -> Result<Run> {
        run::run(&self.build(p)?, settings)
    }
}

struct Builder<'a> {
    n: Values<'a>,
    s: &'a SetupText,
}

const GROUND: usize = 0;

impl Builder<'_> {
    fn build(self) -> Result<World> {
        let (n, s) = (&self.n, self.s);
        let ground = Body {
            id: "ground".into(),
            mass: 1.0,
            inertia: 1.0,
            fixed: true,
            turns: false,
            rounds: vec![],
            sides: vec![],
            size: 0.0,
        };
        let mut w = World {
            bodies: vec![ground],
            gravity: n.or(&s.gravity, "m/s^2", G_N, "gravity")?,
            links: vec![],
            pulls: vec![],
            ropes: vec![],
            candidates: vec![],
            pairs: vec![],
            stops: vec![],
            measures: vec![],
            q: vec![0.0; 3],
            u: vec![0.0; 3],
        };
        for x in &s.surface {
            let (a, b) = (n.vector(&x.from, M, &x.id)?, n.vector(&x.to, M, &x.id)?);
            let length = (b - a).norm();
            if length == 0.0 {
                return err(format!("surface '{}' has no length", x.id));
            }
            let normal = (b - a).times(1.0 / length).left();
            w.bodies.push(Body {
                id: self.fresh(&w, &x.id)?,
                rounds: vec![(a, 0.0), (b, 0.0)],
                sides: vec![(a, normal, length)],
                ..w.bodies[GROUND].clone()
            });
            w.q.extend([0.0; 3]);
            w.u.extend([0.0; 3]);
        }
        for x in &s.body {
            self.body(&mut w, x)?;
        }
        if w.bodies.iter().all(|b| b.fixed) {
            return err("the setup has no body that can move; add a [[setup.body]]");
        }
        self.connections(&mut w)?;
        self.contacts(&mut w)?;
        for x in &s.stop {
            let unit = run::unit_of_column(&w, &x.when)?;
            let what = format!("stop at '{}'", x.when);
            let (level, falling) = match (&x.below, &x.above) {
                (Some(b), None) => (n.get(b, unit, &what)?, true),
                (None, Some(a)) => (n.get(a, unit, &what)?, false),
                _ => return err(format!("{what}: give either 'below' or 'above'")),
            };
            w.stops.push(Stop { of: x.when.clone(), level, falling });
        }
        for x in &s.measure {
            run::unit_of_column(&w, &x.of)?;
            w.measures.push(Measure { name: x.name.clone(), of: x.of.clone(), at: x.at });
        }
        Ok(w)
    }

    /// Ids are used in the names of results and must be different.
    fn fresh(&self, w: &World, id: &str) -> Result<String> {
        if id.is_empty() || id.chars().any(|c| c.is_whitespace() || c.is_control() || ".@|<>=$'\"{}[],;#".contains(c)) {
            return err(format!("'{id}' is no valid id: no spaces and none of . @ | < > = $ ' \" {{ }} [ ] , ; #"));
        }
        let taken = w.bodies.iter().map(|b| &b.id).chain(w.links.iter().map(|l| &l.id));
        let taken = taken.chain(w.pulls.iter().map(|l| &l.id)).chain(w.ropes.iter().map(|l| &l.id));
        if id == "energy" || taken.into_iter().any(|t| t == id) {
            return err(format!("the id '{id}' is used twice or reserved"));
        }
        Ok(id.into())
    }

    fn find(&self, w: &World, id: &str, what: &str) -> Result<usize> {
        w.bodies.iter().position(|b| b.id == id).ok_or_else(|| {
            Error(format!("{what}: there is no body '{id}'{}", hint(id, w.bodies.iter().map(|b| b.id.as_str()))))
        })
    }

    fn anchor(&self, w: &World, p: &Place, what: &str) -> Result<Anchor> {
        Ok(match p {
            Place::Body(id) => Anchor { body: self.find(w, id, what)?, at: v(0.0, 0.0) },
            Place::Space(p) => Anchor { body: GROUND, at: self.n.vector(p, M, what)? },
            Place::On { body, at } => {
                let body = self.find(w, body, what)?;
                let at = self.n.vector(at, M, what)?;
                if !w.bodies[body].turns && !w.bodies[body].fixed && at.norm() > 0.0 {
                    return err(format!("{what}: '{}' is a point and has no other points", w.bodies[body].id));
                }
                Anchor { body, at }
            }
        })
    }

    /// The point of `body` that is at `p` in space now.
    fn pin(&self, w: &World, body: usize, p: V) -> Anchor {
        let d = p - v(w.q[3 * body], w.q[3 * body + 1]);
        Anchor { body, at: d.turned(-w.q[3 * body + 2]) }
    }

    fn body(&self, w: &mut World, x: &BodyText) -> Result<()> {
        let n = &self.n;
        let id = self.fresh(w, &x.id)?;
        let say = |part: &str| format!("body '{id}', {part}");
        let mass = match &x.mass {
            Some(m) => n.positive(m, "kg", true, &say("mass"))?,
            None if x.fixed => 1.0,
            None => return err(say("mass is missing")),
        };
        let shapes = [x.radius.is_some(), x.size.is_some(), x.length.is_some()];
        if shapes.iter().filter(|s| **s).count() > 1 {
            return err(say("give only one of radius, size and length"));
        }
        let mut b = Body {
            id: id.clone(),
            mass,
            inertia: 0.0,
            fixed: x.fixed,
            turns: true,
            rounds: vec![(v(0.0, 0.0), 0.0)],
            sides: vec![],
            size: 0.0,
        };
        let mut lift = 0.0;
        if let Some(r) = &x.radius {
            let r = n.positive(r, M, true, &say("radius"))?;
            b.inertia = mass * r * r * if x.hollow { 1.0 } else { 0.5 };
            b.rounds = vec![(v(0.0, 0.0), r)];
            b.size = 2.0 * r;
            lift = r;
        } else if let Some([width, height]) = &x.size {
            let (a, h) = (n.positive(width, M, true, &say("size"))?, n.positive(height, M, true, &say("size"))?);
            b.inertia = mass * (a * a + h * h) / 12.0;
            let c = [v(-a / 2.0, h / 2.0), v(a / 2.0, h / 2.0), v(a / 2.0, -h / 2.0), v(-a / 2.0, -h / 2.0)];
            b.rounds = c.iter().map(|p| (*p, 0.0)).collect();
            b.sides = vec![
                (c[0], v(0.0, 1.0), a),
                (c[1], v(1.0, 0.0), h),
                (c[2], v(0.0, -1.0), a),
                (c[3], v(-1.0, 0.0), h),
            ];
            b.size = a.min(h);
            lift = h / 2.0;
        } else if let Some(l) = &x.length {
            let l = n.positive(l, M, true, &say("length"))?;
            b.inertia = mass * l * l / 12.0;
            b.rounds = vec![(v(-l / 2.0, 0.0), 0.0), (v(l / 2.0, 0.0), 0.0)];
            b.size = l;
        } else {
            b.turns = false;
        }
        if let Some(i) = &x.inertia {
            b.inertia = n.positive(i, "kg m^2", true, &say("inertia"))?;
            b.turns = true;
        }
        let mut angle = n.or(&x.angle, "rad", 0.0, &say("angle"))?;
        let position = match (&x.position, &x.on) {
            (Some(p), None) => n.vector(p, M, &say("position"))?,
            (None, Some(surface)) => {
                let i = self.find(w, surface, &say("on"))?;
                let Some((start, normal, _)) = w.bodies[i].sides.first().copied() else {
                    return err(say(&format!("'{surface}' has no flat side to rest on")));
                };
                if !w.bodies[i].fixed {
                    return err(say("'on' needs a surface or a fixed box"));
                }
                let normal = normal.turned(w.q[3 * i + 2]);
                let along = n.or(&x.along, M, 0.0, &say("along"))?;
                angle -= normal.x.atan2(normal.y);
                place(&w.q, i, start) - normal.left().times(along) + normal.times(lift)
            }
            _ => return err(say("give either 'position' or 'on'")),
        };
        if x.along.is_some() && x.on.is_none() {
            return err(say("'along' goes with 'on'"));
        }
        let speed = x.velocity.as_ref().map_or(Ok(v(0.0, 0.0)), |p| n.vector(p, "m/s", &say("velocity")))?;
        let spin = n.or(&x.angular_velocity, "rad/s", 0.0, &say("angular_velocity"))?;
        if spin != 0.0 && !b.turns {
            return err(say("a point cannot turn; give it an extent or an inertia"));
        }
        if x.fixed && (speed.norm() > 0.0 || spin != 0.0) {
            return err(say("a fixed body cannot have a velocity"));
        }
        w.q.extend([position.x, position.y, angle]);
        w.u.extend([speed.x, speed.y, spin]);
        w.bodies.push(b);
        Ok(())
    }

    /// One or two bodies; with one, the other is the ground.
    fn two(&self, w: &World, ids: &[String], what: &str) -> Result<(usize, usize)> {
        let pair = match ids {
            [a] => (self.find(w, a, what)?, GROUND),
            [a, b] => (self.find(w, a, what)?, self.find(w, b, what)?),
            _ => return err(format!("{what}: name one or two bodies")),
        };
        if pair.0 == pair.1 {
            return err(format!("{what}: the two bodies must be different"));
        }
        Ok(pair)
    }

    fn turning(&self, w: &World, pair: (usize, usize), what: &str) -> Result<()> {
        for b in [pair.0, pair.1] {
            if !w.bodies[b].turns && !w.bodies[b].fixed {
                return err(format!("{what}: '{}' is a point and cannot turn", w.bodies[b].id));
            }
        }
        Ok(())
    }

    fn strength(&self, x: &Option<Value>, what: &str) -> Result<f64> {
        x.as_ref().map_or(Ok(f64::INFINITY), |x| self.n.positive(x, "N", true, &format!("{what}, strength")))
    }

    fn connections(&self, w: &mut World) -> Result<()> {
        let (n, s) = (&self.n, self.s);
        let q = w.q.clone();
        for x in &s.spring {
            let id = self.fresh(w, &x.id)?;
            let what = format!("spring '{id}'");
            let (a, b) = (self.anchor(w, &x.from, &what)?, self.anchor(w, &x.to, &what)?);
            let now = (place(&q, a.body, a.at) - place(&q, b.body, b.at)).norm();
            let item = Pull::Spring {
                a,
                b,
                stiffness: n.not_negative(&x.stiffness, "N/m", 0.0, &format!("{what}, stiffness"))?,
                damping: n.not_negative(&x.damping, "kg/s", 0.0, &format!("{what}, damping"))?,
                length: n.not_negative(&x.length, M, now, &format!("{what}, length"))?,
                pull_only: x.pull_only,
            };
            w.pulls.push(Named { id, item, strength: self.strength(&x.strength, &what)? });
        }
        for x in &s.rod {
            let id = self.fresh(w, &x.id)?;
            let what = format!("rod '{id}'");
            let (a, b) = (self.anchor(w, &x.from, &what)?, self.anchor(w, &x.to, &what)?);
            let length = (place(&q, a.body, a.at) - place(&q, b.body, b.at)).norm();
            if length == 0.0 {
                return err(format!("{what}: its ends are at the same place; use a hinge"));
            }
            w.links.push(Named { id, item: Link::Distance { a, b, length }, strength: self.strength(&x.strength, &what)? });
        }
        for x in &s.rope {
            self.rope(w, x)?;
        }
        for x in &s.hinge {
            let id = self.fresh(w, &x.id)?;
            let what = format!("hinge '{id}'");
            let (a, b) = self.two(w, &x.bodies, &what)?;
            let p = n.vector(&x.at, M, &what)?;
            for body in [a, b] {
                let d = (p - v(q[3 * body], q[3 * body + 1])).norm();
                if !w.bodies[body].turns && !w.bodies[body].fixed && d > 1e-9 {
                    return err(format!("{what}: '{}' is a point and is not at this place", w.bodies[body].id));
                }
            }
            let (a, b) = (self.pin(w, a, p), self.pin(w, b, p));
            for axis in [0, 1] {
                w.links.push(Named { id: id.clone(), item: Link::Together { a, b, axis }, strength: f64::INFINITY });
            }
        }
        for x in &s.weld {
            let id = self.fresh(w, &x.id)?;
            let (a, b) = self.two(w, &x.bodies, &format!("weld '{id}'"))?;
            let p = v(q[3 * a], q[3 * a + 1]);
            let (pa, pb) = (self.pin(w, a, p), self.pin(w, b, p));
            for axis in [0, 1] {
                let item = Link::Together { a: pa, b: pb, axis };
                w.links.push(Named { id: id.clone(), item, strength: f64::INFINITY });
            }
            if w.bodies[a].turns || w.bodies[b].turns {
                let offset = q[3 * a + 2] - q[3 * b + 2];
                let item = Link::Angles { a, b, ca: 1.0, cb: -1.0, offset, speed: 0.0 };
                w.links.push(Named { id, item, strength: f64::INFINITY });
            }
        }
        for x in &s.slider {
            let id = self.fresh(w, &x.id)?;
            let what = format!("slider '{id}'");
            let a = self.find(w, &x.body, &what)?;
            let b = x.on.as_ref().map_or(Ok(GROUND), |b| self.find(w, b, &what))?;
            let angle = n.get(&x.direction, "rad", &format!("{what}, direction"))?;
            let normal = v(1.0, 0.0).turned(angle).left().turned(-q[3 * b + 2]);
            let on = self.pin(w, b, v(q[3 * a], q[3 * a + 1]));
            let item = Link::Line { a: Anchor { body: a, at: v(0.0, 0.0) }, on, normal };
            w.links.push(Named { id: id.clone(), item, strength: f64::INFINITY });
            if !x.turns && w.bodies[a].turns {
                let offset = q[3 * a + 2] - q[3 * b + 2];
                let item = Link::Angles { a, b, ca: 1.0, cb: -1.0, offset, speed: 0.0 };
                w.links.push(Named { id, item, strength: f64::INFINITY });
            }
        }
        for (x, sign, kind) in s.gear.iter().map(|x| (x, 1.0, "gear")).chain(s.belt.iter().map(|x| (x, -1.0, "belt"))) {
            let id = self.fresh(w, &x.id)?;
            let what = format!("{kind} '{id}'");
            let (a, b) = self.two(w, &x.bodies, &what)?;
            let radius = |i: usize| match w.bodies[i].rounds[..] {
                [(_, r)] if r > 0.0 => Ok(r),
                _ => err(format!("{what}: '{}' is no disc", w.bodies[i].id)),
            };
            let (ca, cb) = (radius(a)?, sign * radius(b)?);
            let offset = ca * q[3 * a + 2] + cb * q[3 * b + 2];
            w.links.push(Named { id, item: Link::Angles { a, b, ca, cb, offset, speed: 0.0 }, strength: f64::INFINITY });
        }
        for x in &s.torsion {
            let id = self.fresh(w, &x.id)?;
            let what = format!("torsion spring '{id}'");
            let (a, b) = self.two(w, &x.bodies, &what)?;
            self.turning(w, (a, b), &what)?;
            let item = Pull::Torsion {
                a,
                b,
                stiffness: n.not_negative(&x.stiffness, "N m/rad", 0.0, &format!("{what}, stiffness"))?,
                damping: n.not_negative(&x.damping, "N m s/rad", 0.0, &format!("{what}, damping"))?,
                angle: n.or(&x.angle, "rad", q[3 * a + 2] - q[3 * b + 2], &format!("{what}, angle"))?,
            };
            w.pulls.push(Named { id, item, strength: f64::INFINITY });
        }
        for x in &s.motor {
            let id = self.fresh(w, &x.id)?;
            let what = format!("motor '{id}'");
            let (a, b) = self.two(w, &x.bodies, &what)?;
            self.turning(w, (a, b), &what)?;
            match (&x.torque, &x.speed) {
                (Some(t), None) => {
                    let item = Pull::Torque { a, b, torque: n.get(t, "N m", &format!("{what}, torque"))? };
                    w.pulls.push(Named { id, item, strength: f64::INFINITY });
                }
                (None, Some(speed)) => {
                    let speed = n.get(speed, "rad/s", &format!("{what}, speed"))?;
                    let offset = q[3 * a + 2] - q[3 * b + 2];
                    let item = Link::Angles { a, b, ca: 1.0, cb: -1.0, offset, speed };
                    w.links.push(Named { id, item, strength: f64::INFINITY });
                }
                _ => return err(format!("{what}: give either 'torque' or 'speed'")),
            }
        }
        for x in &s.force {
            let id = self.fresh(w, &x.id)?;
            let what = format!("force '{id}'");
            let item = Pull::Force {
                on: self.anchor(w, &x.on, &what)?,
                force: n.vector(&x.force, "N", &what)?,
                frequency: n.or(&x.frequency, "rad/s", 0.0, &format!("{what}, frequency"))?,
                phase: n.or(&x.phase, "rad", 0.0, &format!("{what}, phase"))?,
            };
            w.pulls.push(Named { id, item, strength: f64::INFINITY });
        }
        for x in &s.drag {
            let id = self.fresh(w, &x.id)?;
            let what = format!("drag '{id}'");
            let body = self.find(w, &x.body, &what)?;
            let cd = n.not_negative(&x.drag_coefficient, "1", 0.0, &format!("{what}, drag_coefficient"))?;
            let area = n.not_negative(&x.area, "m^2", 0.0, &format!("{what}, area"))?;
            let density = n.not_negative(&x.density, "kg/m^3", 1.225, &format!("{what}, density"))?;
            let item = Pull::Drag {
                body,
                linear: n.not_negative(&x.damping, "kg/s", 0.0, &format!("{what}, damping"))?,
                quadratic: density * cd * area / 2.0,
                wind: x.wind.as_ref().map_or(Ok(v(0.0, 0.0)), |p| n.vector(p, "m/s", &format!("{what}, wind")))?,
            };
            w.pulls.push(Named { id, item, strength: f64::INFINITY });
        }
        Ok(())
    }

    fn rope(&self, w: &mut World, x: &RopeText) -> Result<()> {
        let id = self.fresh(w, &x.id)?;
        let what = format!("rope '{id}'");
        let q = w.q.clone();
        let over = x.over.iter().map(|p| self.anchor(w, p, &what).map(Node::Point)).collect::<Result<Vec<_>>>()?;
        let plain = |e: &End| -> Result<Option<Node>> {
            Ok(match e {
                End::Place(p) => Some(Node::Point(self.anchor(w, p, &what)?)),
                End::Wound { .. } => None,
            })
        };
        let (first, last) = (plain(&x.from)?, plain(&x.to)?);
        // The end of a wound part is its neighbour on the way.
        let wound = |e: &End, next: Option<Node>| -> Result<Node> {
            let End::Wound { wound_on, winds } = e else { unreachable!("a plain end is known") };
            let body = self.find(w, wound_on, &what)?;
            let [(_, radius)] = w.bodies[body].rounds[..] else {
                return err(format!("{what}: '{wound_on}' is no disc"));
            };
            let Some(Node::Point(next)) = next.filter(|_| radius > 0.0) else {
                return err(format!("{what}: a rope wound on a disc must lead to a point or pulley"));
            };
            let (centre, e) = (v(q[3 * body], q[3 * body + 1]), place(&q, next.body, next.at));
            if (e - centre).norm() <= radius {
                return err(format!("{what}: its end lies inside '{wound_on}'"));
            }
            let sense = if *winds == Winds::Counterclockwise { 1.0 } else { -1.0 };
            Ok(Node::Wound { body, radius, sense, start: departure(centre, radius, sense, e) })
        };
        let first_node = match first {
            Some(a) => a,
            None => wound(&x.from, over.first().copied().or(last))?,
        };
        let last_node = match last {
            Some(a) => a,
            None => wound(&x.to, over.last().copied().or(first))?,
        };
        let path: Vec<Node> = std::iter::once(first_node).chain(over).chain([last_node]).collect();
        for pair in path.windows(2) {
            if let [Node::Point(a), Node::Point(b)] = pair {
                if (place(&q, a.body, a.at) - place(&q, b.body, b.at)).norm() == 0.0 {
                    return err(format!("{what}: two of its points are at the same place"));
                }
            }
        }
        let now = Link::Slack { path: path.clone(), length: 0.0 }.path_length(&q);
        let length = match &x.length {
            Some(l) => self.n.positive(l, M, true, &format!("{what}, length"))?,
            None => now,
        };
        if length < now * (1.0 - 1e-9) {
            return err(format!("{what} is {length} m long but has to reach {now} m"));
        }
        let none = Material { rest: 0.0, slide: 0.0, restitution: 0.0 };
        let rope = Some(w.ropes.len());
        w.candidates.push(Candidate { gap: Link::Slack { path, length }, slip: None, material: none, pair: None, rope });
        w.ropes.push(Named { id, item: (), strength: self.strength(&x.strength, &what)? });
        Ok(())
    }

    fn material(&self, all: &Option<Value>, rest: &Option<Value>, slide: &Option<Value>, bounce: &Option<Value>, base: Material, what: &str) -> Result<Material> {
        let n = &self.n;
        let both = all.as_ref().map(|x| n.positive(x, "1", false, &format!("{what}, friction"))).transpose()?;
        let m = Material {
            rest: n.not_negative(rest, "1", both.unwrap_or(base.rest), &format!("{what}, static_friction"))?,
            slide: n.not_negative(slide, "1", both.unwrap_or(base.slide), &format!("{what}, kinetic_friction"))?,
            restitution: n.not_negative(bounce, "1", base.restitution, &format!("{what}, restitution"))?,
        };
        if m.slide > m.rest {
            return err(format!("{what}: kinetic_friction must not exceed static_friction"));
        }
        if m.restitution > 1.0 {
            return err(format!("{what}: restitution must be from 0 to 1"));
        }
        Ok(m)
    }

    fn contacts(&self, w: &mut World) -> Result<()> {
        let s = self.s;
        let none = Material { rest: 0.0, slide: 0.0, restitution: 0.0 };
        let base = self.material(&s.friction, &s.static_friction, &s.kinetic_friction, &s.restitution, none, "setup")?;
        let mut special = Vec::new();
        for x in &s.contact {
            let what = format!("contact of '{}' and '{}'", x.between[0], x.between[1]);
            let (a, b) = self.two(w, &x.between, &what)?;
            let m = self.material(&x.friction, &x.static_friction, &x.kinetic_friction, &x.restitution, base, &what)?;
            special.push((a.min(b), a.max(b), (!x.ignore).then_some(m)));
        }
        // Bodies joined at a point overlap there by construction.
        let mut joined: Vec<(usize, usize)> = Vec::new();
        for l in &w.links {
            if let Link::Together { a, b, .. } = &l.item {
                joined.push((a.body.min(b.body), a.body.max(b.body)));
            }
        }
        for i in 1..w.bodies.len() {
            for j in i + 1..w.bodies.len() {
                if w.bodies[i].fixed && w.bodies[j].fixed {
                    continue;
                }
                let chosen = special.iter().rev().find(|x| (x.0, x.1) == (i, j)).map(|x| x.2);
                let material = match chosen {
                    Some(None) => continue,
                    Some(Some(m)) => m,
                    None if joined.contains(&(i, j)) => continue,
                    None => base,
                };
                // The later body is the first partner: it usually rests on the earlier one.
                self.pair(w, j, i, material);
            }
        }
        Ok(())
    }

    fn pair(&self, w: &mut World, a: usize, b: usize, material: Material) {
        let (pair, first) = (w.pairs.len(), w.candidates.len());
        let rub = material.rest > 0.0;
        for (one, two) in [(a, b), (b, a)] {
            for (at, radius) in w.bodies[one].rounds.clone() {
                for (start, normal, _) in w.bodies[two].sides.clone() {
                    let (round, side) = (Anchor { body: one, at }, Anchor { body: two, at: start });
                    let gap = Link::GapSide { round, radius, side, normal };
                    let slip = rub.then_some(Link::SlipSide { round, radius, side, normal });
                    w.candidates.push(Candidate { gap, slip, material, pair: Some(pair), rope: None });
                }
            }
        }
        for (pa, ra) in w.bodies[a].rounds.clone() {
            for (pb, rb) in w.bodies[b].rounds.clone() {
                // Two sharp corners never meet squarely.
                if ra + rb > 0.0 {
                    let (one, two) = (Anchor { body: a, at: pa }, Anchor { body: b, at: pb });
                    let gap = Link::GapRound { a: one, ra, b: two, rb };
                    let slip = rub.then_some(Link::SlipRound { a: one, ra, b: two, rb });
                    w.candidates.push(Candidate { gap, slip, material, pair: Some(pair), rope: None });
                }
            }
        }
        let count = w.candidates.len() - first;
        if count > 0 {
            w.pairs.push(Pair { a, b, first, count });
        }
    }
}
