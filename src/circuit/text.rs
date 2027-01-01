//! Reads the [setup] section and builds the circuit from it.

use super::net::{Kind, Net, Node, Part, Shape, Wave, VT};
use super::run::{self, At, Measure, Stop, Task};
use crate::core::error::{err, Error, Result};
use crate::core::parts::{self, check_id, Values};
use crate::core::problem::{Parameter, Problem};
use crate::core::scenario::{Scenario, Value};
use crate::core::sim::{Run, Settings};
use serde::Deserialize;
use std::f64::consts::TAU;

macro_rules! section {
    ($name:ident { $($(#[$m:meta])* $field:ident : $type:ty,)* }) => {
        #[derive(Debug, Clone, Deserialize)]
        #[serde(deny_unknown_fields)]
        struct $name { $($(#[$m])* $field: $type,)* }
    };
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Start {
    /// Capacitors and coils as they are given, by default empty.
    #[default]
    Given,
    /// Everything has settled.
    Steady,
}

section!(CircuitText {
    #[serde(default)] start: Start,
    #[serde(default)] battery: Vec<BatteryText>,
    #[serde(default)] source: Vec<SourceText>,
    #[serde(default)] current_source: Vec<CurrentText>,
    #[serde(default)] resistor: Vec<ResistorText>,
    #[serde(default)] potentiometer: Vec<DividerText>,
    #[serde(default)] lamp: Vec<LampText>,
    #[serde(default)] capacitor: Vec<CapacitorText>,
    #[serde(default)] coil: Vec<CoilText>,
    #[serde(default)] transformer: Vec<TransformerText>,
    #[serde(default)] switch: Vec<SwitchText>,
    #[serde(default)] fuse: Vec<FuseText>,
    #[serde(default)] diode: Vec<DiodeText>,
    #[serde(default)] transistor: Vec<TransistorText>,
    #[serde(default)] mosfet: Vec<MosfetText>,
    #[serde(default)] amplifier: Vec<AmplifierText>,
    #[serde(default)] motor: Vec<MotorText>,
    #[serde(default)] ammeter: Vec<MeterText>,
    #[serde(default)] voltmeter: Vec<MeterText>,
    #[serde(default)] stop: Vec<StopText>,
    #[serde(default)] measure: Vec<MeasureText>,
});
section!(BatteryText { id: String, plus: String, minus: String, voltage: Value, resistance: Option<Value>, });
section!(SourceText {
    id: String,
    plus: String,
    minus: String,
    voltage: Value,
    offset: Option<Value>,
    frequency: Value,
    phase: Option<Value>,
    shape: Option<Shape>,
    duty: Option<Value>,
    resistance: Option<Value>,
});
section!(CurrentText { id: String, from: String, to: String, current: Value, });
section!(ResistorText { id: String, from: String, to: String, resistance: Value, });
section!(DividerText { id: String, from: String, to: String, tap: String, resistance: Value, position: Option<Value>, });
section!(LampText { id: String, from: String, to: String, voltage: Value, power: Value, response: Option<Value>, });
section!(CapacitorText { id: String, from: String, to: String, capacitance: Value, voltage: Option<Value>, });
section!(CoilText { id: String, from: String, to: String, inductance: Value, resistance: Option<Value>, current: Option<Value>, });
section!(TransformerText {
    id: String,
    primary: [String; 2],
    secondary: [String; 2],
    inductance: Option<Value>,
    ratio: Value,
    coupling: Option<Value>,
    resistance: Option<[Value; 2]>,
});
section!(SwitchText { id: String, from: String, to: String, #[serde(default)] closed: bool, #[serde(default)] at: Vec<Value>, });
section!(FuseText { id: String, from: String, to: String, current: Value, resistance: Option<Value>, response: Option<Value>, });
section!(DiodeText {
    id: String,
    from: String,
    to: String,
    voltage: Option<Value>,
    current: Option<Value>,
    ideality: Option<Value>,
    resistance: Option<Value>,
    breakdown: Option<Value>,
});
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Polarity {
    #[serde(alias = "n")]
    Npn,
    #[serde(alias = "p")]
    Pnp,
}
section!(TransistorText {
    id: String,
    base: String,
    collector: String,
    emitter: String,
    kind: Option<Polarity>,
    gain: Option<Value>,
    saturation: Option<Value>,
    capacitance: Option<Value>,
});
section!(MosfetText {
    id: String,
    gate: String,
    drain: String,
    source: String,
    kind: Option<Polarity>,
    threshold: Option<Value>,
    steepness: Option<Value>,
    capacitance: Option<Value>,
});
section!(AmplifierText {
    id: String,
    plus: String,
    minus: String,
    out: String,
    gain: Option<Value>,
    limit: Option<Value>,
    bandwidth: Option<Value>,
});
section!(MotorText {
    id: String,
    from: String,
    to: String,
    resistance: Value,
    inductance: Option<Value>,
    constant: Value,
    inertia: Value,
    damping: Option<Value>,
    load: Option<Value>,
});
section!(MeterText { id: String, from: String, to: String, resistance: Option<Value>, });
section!(StopText { when: String, below: Option<Value>, above: Option<Value>, });
section!(MeasureText { name: String, of: String, at: At, });

pub struct CircuitProblem {
    title: String,
    parameters: Vec<Parameter>,
    text: CircuitText,
}

impl CircuitProblem {
    pub fn new(scenario: &Scenario) -> Result<Self> {
        let Some(setup) = &scenario.setup else {
            return err(format!("{} needs a [setup] section; see 'physiqz new circuit'", super::ID));
        };
        let text = serde_json::from_value(setup.clone()).map_err(|e| Error(format!("setup: {e}")))?;
        let problem = CircuitProblem {
            title: scenario.title.clone().unwrap_or_else(|| super::CORE.title.into()),
            parameters: parts::parameters(scenario)?,
            text,
        };
        problem.build(&problem.values())?;
        Ok(problem)
    }

    fn build(&self, p: &[f64]) -> Result<Task> {
        let b = Builder { n: Values { parameters: &self.parameters, p }, names: Vec::new(), parts: Vec::new() };
        b.build(&self.text)
    }
}

impl Problem for CircuitProblem {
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
        run::check(self.build(p)?)
    }
    fn run(&self, p: &[f64], settings: &Settings) -> Result<Run> {
        run::run(self.build(p)?, settings)
    }
}

/// A part that still has to learn the numbers of its nodes.
type Wired = Box<dyn Fn(&dyn Fn(&str) -> Node) -> Kind>;

/// A part whose nodes still have names.
struct Named {
    id: String,
    a: String,
    b: String,
    kind: Wired,
}

struct Builder<'a> {
    n: Values<'a>,
    names: Vec<String>,
    parts: Vec<Named>,
}

impl Builder<'_> {
    fn part(&mut self, id: &str, a: &str, b: &str, kind: impl Fn(&dyn Fn(&str) -> Node) -> Kind + 'static) -> Result<()> {
        check_id(id)?;
        if id == "energy" || self.parts.iter().any(|p| p.id == id) {
            return err(format!("the id '{id}' is used twice or reserved"));
        }
        self.node(a)?;
        self.node(b)?;
        self.parts.push(Named { id: id.into(), a: a.into(), b: b.into(), kind: Box::new(kind) });
        Ok(())
    }

    fn node(&mut self, name: &str) -> Result<()> {
        check_id(name).map_err(|e| Error(format!("node: {e}")))?;
        if !self.names.iter().any(|n| n == name) {
            self.names.push(name.into());
        }
        Ok(())
    }

    fn strict(&self, v: &Value, unit: &str, what: &str) -> Result<f64> {
        self.n.positive(v, unit, true, what)
    }

    fn strict_or(&self, v: &Option<Value>, unit: &str, default: f64, what: &str) -> Result<f64> {
        v.as_ref().map_or(Ok(default), |v| self.strict(v, unit, what))
    }

    fn share(&self, v: &Option<Value>, default: f64, what: &str) -> Result<f64> {
        let x = self.n.or(v, "1", default, what)?;
        if (0.0..=1.0).contains(&x) { Ok(x) } else { err(format!("{what} must be from 0 to 1")) }
    }

    fn build(mut self, s: &CircuitText) -> Result<Task> {
        let say = |id: &str, what: &str| format!("'{id}', {what}");
        for x in &s.battery {
            let offset = self.n.get(&x.voltage, "V", &say(&x.id, "voltage"))?;
            let r = self.n.not_negative(&x.resistance, "ohm", 0.0, &say(&x.id, "resistance"))?;
            let wave = Wave { shape: Shape::Constant, offset, height: 0.0, frequency: 0.0, phase: 0.0, duty: 0.5 };
            self.part(&x.id, &x.plus, &x.minus, move |_| Kind::Source { wave: wave.clone(), r })?;
        }
        for x in &s.source {
            let wave = Wave {
                shape: x.shape.unwrap_or(Shape::Sine),
                offset: self.n.or(&x.offset, "V", 0.0, &say(&x.id, "offset"))?,
                height: self.n.get(&x.voltage, "V", &say(&x.id, "voltage"))?,
                frequency: self.n.frequency(&x.frequency, &say(&x.id, "frequency"))?,
                phase: self.n.or(&x.phase, "rad", 0.0, &say(&x.id, "phase"))?,
                duty: self.share(&x.duty, 0.5, &say(&x.id, "duty"))?,
            };
            if wave.frequency < 0.0 {
                return err(say(&x.id, "frequency must be 0 or greater"));
            }
            let r = self.n.not_negative(&x.resistance, "ohm", 0.0, &say(&x.id, "resistance"))?;
            self.part(&x.id, &x.plus, &x.minus, move |_| Kind::Source { wave: wave.clone(), r })?;
        }
        for x in &s.current_source {
            let i = self.n.get(&x.current, "A", &say(&x.id, "current"))?;
            self.part(&x.id, &x.from, &x.to, move |_| Kind::Current { i })?;
        }
        for x in &s.resistor {
            let r = self.n.positive(&x.resistance, "ohm", false, &say(&x.id, "resistance"))?;
            self.part(&x.id, &x.from, &x.to, move |_| Kind::Resistor { r })?;
        }
        for x in &s.potentiometer {
            let r = self.strict(&x.resistance, "ohm", &say(&x.id, "resistance"))?;
            let at = self.share(&x.position, 0.5, &say(&x.id, "position"))?;
            self.node(&x.tap)?;
            let tap = x.tap.clone();
            self.part(&x.id, &x.from, &x.to, move |f| Kind::Divider { r, at, tap: f(&tap) })?;
        }
        for x in &s.lamp {
            let u = self.strict(&x.voltage, "V", &say(&x.id, "voltage"))?;
            let power = self.strict(&x.power, "W", &say(&x.id, "power"))?;
            let response = self.strict_or(&x.response, "s", 0.03, &say(&x.id, "response"))?;
            self.part(&x.id, &x.from, &x.to, move |_| Kind::Lamp { r: u * u / power, power, response })?;
        }
        for x in &s.capacitor {
            let c = self.strict(&x.capacitance, "F", &say(&x.id, "capacitance"))?;
            let start = self.n.or(&x.voltage, "V", 0.0, &say(&x.id, "voltage"))?;
            self.part(&x.id, &x.from, &x.to, move |_| Kind::Capacitor { c, start })?;
        }
        for x in &s.coil {
            let l = self.strict(&x.inductance, "H", &say(&x.id, "inductance"))?;
            let r = self.n.not_negative(&x.resistance, "ohm", 0.0, &say(&x.id, "resistance"))?;
            let start = self.n.or(&x.current, "A", 0.0, &say(&x.id, "current"))?;
            self.part(&x.id, &x.from, &x.to, move |_| Kind::Coil { l, r, start })?;
        }
        for x in &s.transformer {
            let l = self.strict_or(&x.inductance, "H", 10.0, &say(&x.id, "inductance"))?;
            let ratio = self.strict(&x.ratio, "1", &say(&x.id, "ratio"))?;
            let k = self.share(&x.coupling, 0.999, &say(&x.id, "coupling"))?;
            let r = match &x.resistance {
                None => [0.0; 2],
                Some([p, s]) => {
                    let what = say(&x.id, "resistance");
                    [self.n.positive(p, "ohm", false, &what)?, self.n.positive(s, "ohm", false, &what)?]
                }
            };
            let second = x.secondary.clone();
            self.node(&second[0])?;
            self.node(&second[1])?;
            // The ratio is that of the secondary voltage to the primary one.
            let l = [l, l * ratio * ratio];
            let m = -k * (l[0] * l[1]).sqrt();
            self.part(&x.id, &x.primary[0], &x.primary[1], move |f| Kind::Transformer {
                l,
                m,
                r,
                // Turned round, so that the current of the secondary is the one it delivers.
                other: [f(&second[1]), f(&second[0])],
            })?;
        }
        for x in &s.switch {
            let mut at = Vec::new();
            for t in &x.at {
                at.push(self.strict(t, "s", &say(&x.id, "at"))?);
            }
            at.sort_by(f64::total_cmp);
            let closed = x.closed;
            self.part(&x.id, &x.from, &x.to, move |_| Kind::Switch { closed, at: at.clone() })?;
        }
        for x in &s.fuse {
            let rated = self.strict(&x.current, "A", &say(&x.id, "current"))?;
            let r = self.n.not_negative(&x.resistance, "ohm", 0.0, &say(&x.id, "resistance"))?;
            let response = self.strict_or(&x.response, "s", 0.1, &say(&x.id, "response"))?;
            self.part(&x.id, &x.from, &x.to, move |_| Kind::Fuse { r, rated, response, blown: false })?;
        }
        for x in &s.diode {
            let u = self.strict_or(&x.voltage, "V", 0.7, &say(&x.id, "voltage"))?;
            let i = self.strict_or(&x.current, "A", 0.01, &say(&x.id, "current"))?;
            let n = self.strict_or(&x.ideality, "1", if u > 1.0 { 2.0 } else { 1.5 }, &say(&x.id, "ideality"))?;
            let r = self.n.not_negative(&x.resistance, "ohm", 0.0, &say(&x.id, "resistance"))?;
            let breakdown = self.strict_or(&x.breakdown, "V", f64::INFINITY, &say(&x.id, "breakdown"))?;
            let inner = u - r * i;
            if inner <= 0.0 {
                return err(say(&x.id, "its resistance alone takes more than its voltage"));
            }
            let saturation = i / ((inner / (n * VT)).exp() - 1.0);
            self.part(&x.id, &x.from, &x.to, move |_| Kind::Diode { saturation, n, r, breakdown })?;
        }
        let sign = |k: Option<Polarity>| if k == Some(Polarity::Pnp) { -1.0 } else { 1.0 };
        for x in &s.transistor {
            let gain = self.strict_or(&x.gain, "1", 100.0, &say(&x.id, "gain"))?;
            let saturation = self.strict_or(&x.saturation, "A", 1e-14, &say(&x.id, "saturation"))?;
            let c = self.strict_or(&x.capacitance, "F", 1e-11, &say(&x.id, "capacitance"))?;
            self.node(&x.base)?;
            let (base, sign) = (x.base.clone(), sign(x.kind));
            self.part(&x.id, &x.collector, &x.emitter, move |f| Kind::Transistor { base: f(&base), sign, saturation, gain, c })?;
        }
        for x in &s.mosfet {
            let threshold = self.n.or(&x.threshold, "V", 2.0, &say(&x.id, "threshold"))?;
            let steepness = self.strict_or(&x.steepness, "A/V^2", 0.5, &say(&x.id, "steepness"))?;
            let c = self.strict_or(&x.capacitance, "F", 1e-9, &say(&x.id, "capacitance"))?;
            self.node(&x.gate)?;
            let (gate, sign) = (x.gate.clone(), sign(x.kind));
            self.part(&x.id, &x.drain, &x.source, move |f| Kind::Mosfet { gate: f(&gate), sign, threshold, steepness, c })?;
        }
        for x in &s.amplifier {
            let gain = self.strict_or(&x.gain, "1", 1e5, &say(&x.id, "gain"))?;
            let limit = self.strict_or(&x.limit, "V", 12.0, &say(&x.id, "limit"))?;
            let band = match &x.bandwidth {
                Some(b) => self.n.frequency(b, &say(&x.id, "bandwidth"))?,
                None => 1e6 * TAU,
            };
            if band <= 0.0 {
                return err(say(&x.id, "bandwidth must be greater than 0"));
            }
            self.node(&x.plus)?;
            self.node(&x.minus)?;
            let inputs = [x.plus.clone(), x.minus.clone()];
            self.part(&x.id, &x.out, "ground", move |f| Kind::Amplifier { inputs: [f(&inputs[0]), f(&inputs[1])], gain, limit, band })?;
        }
        for x in &s.motor {
            let kind = Kind::Motor {
                r: self.n.positive(&x.resistance, "ohm", false, &say(&x.id, "resistance"))?,
                l: self.n.not_negative(&x.inductance, "H", 0.0, &say(&x.id, "inductance"))?,
                k: self.strict(&x.constant, "V s/rad", &say(&x.id, "constant"))?,
                inertia: self.strict(&x.inertia, "kg m^2", &say(&x.id, "inertia"))?,
                damping: self.n.not_negative(&x.damping, "N m s/rad", 0.0, &say(&x.id, "damping"))?,
                load: self.n.not_negative(&x.load, "N m", 0.0, &say(&x.id, "load"))?,
            };
            if let Kind::Motor { r: 0.0, l: 0.0, .. } = kind {
                return err(say(&x.id, "a motor needs a resistance or an inductance"));
            }
            self.part(&x.id, &x.from, &x.to, move |_| kind.clone())?;
        }
        for x in &s.ammeter {
            if x.resistance.is_some() {
                return err(say(&x.id, "an ammeter here has no resistance; put a resistor beside it"));
            }
            self.part(&x.id, &x.from, &x.to, |_| Kind::Ammeter)?;
        }
        for x in &s.voltmeter {
            let r = self.strict_or(&x.resistance, "ohm", f64::INFINITY, &say(&x.id, "resistance"))?;
            self.part(&x.id, &x.from, &x.to, move |_| Kind::Voltmeter { r })?;
        }
        self.finish(s)
    }

    fn finish(self, s: &CircuitText) -> Result<Task> {
        if self.parts.is_empty() {
            return err("the circuit has no parts; add a [[setup.battery]] and a [[setup.resistor]]");
        }
        if let Some(p) = self.parts.iter().find(|p| self.names.contains(&p.id)) {
            return err(format!("'{}' is the name of a part and of a node", p.id));
        }
        let first = s.battery.first().map(|b| &b.minus).or(s.source.first().map(|b| &b.minus));
        let reference = match self.names.iter().find(|n| *n == "ground") {
            Some(g) => g.clone(),
            None => first.unwrap_or(&self.parts[0].b).clone(),
        };
        let nodes: Vec<String> = self.names.iter().filter(|n| **n != reference).cloned().collect();
        let find = |name: &str| nodes.iter().position(|n| n == name);
        let mut k = nodes.len();
        let mut parts = Vec::new();
        for p in &self.parts {
            let kind = (p.kind)(&find);
            let count = Part::unknowns(&kind);
            parts.push(Part { id: p.id.clone(), a: find(&p.a), b: find(&p.b), kind, k });
            k += count;
        }
        let net = Net { nodes, parts, n: k, held: vec![] };
        let (mut stops, mut measures) = (Vec::new(), Vec::new());
        for x in &s.stop {
            let (read, unit) = run::find(&net, &x.when)?;
            let what = format!("stop at '{}'", x.when);
            let (level, falling) = match (&x.below, &x.above) {
                (Some(b), None) => (self.n.get(b, unit, &what)?, true),
                (None, Some(a)) => (self.n.get(a, unit, &what)?, false),
                _ => return err(format!("{what}: give either 'below' or 'above'")),
            };
            stops.push(Stop { of: x.when.clone(), read, level, falling });
        }
        for x in &s.measure {
            let (read, unit) = run::find(&net, &x.of)?;
            measures.push(Measure { name: x.name.clone(), of: x.of.clone(), read, unit, at: x.at });
        }
        Ok(Task { net, steady: s.start == Start::Steady, stops, measures })
    }
}
