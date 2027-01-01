//! The parts and their laws, as one system `M x' = f(x, t)`.
//!
//! The unknowns are the voltages of the nodes against the reference, and for every part its
//! current and whatever else it needs. The current of a part runs through it from its first to
//! its second node; that of a source is the one it delivers.

use std::f64::consts::TAU;

/// A node; None is the reference.
pub type Node = Option<usize>;

/// Voltage of one electron against thermal motion at 300 K.
pub const VT: f64 = 0.025_851_999_786_435_6;
/// Leakage of semiconductors that block, so that nothing behind them floats.
const LEAK: f64 = 1e-10;
/// A filament glows at this temperature when it has its rated voltage.
pub const HOT: f64 = 2700.0;
pub const ROOM: f64 = 293.15;
/// Below this speed the friction of a load fades out, so that it cannot turn a motor backwards.
const CREEP: f64 = 0.01;
/// How firmly the supply of an amplifier holds its output.
const STOP: f64 = 1e5;

#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    Constant,
    Sine,
    Square,
    Triangle,
    Sawtooth,
}

/// A voltage over time.
#[derive(Debug, Clone)]
pub struct Wave {
    pub shape: Shape,
    pub offset: f64,
    pub height: f64,
    /// Angular.
    pub frequency: f64,
    pub phase: f64,
    /// Share of a cycle a square wave is up.
    pub duty: f64,
}

impl Wave {
    /// Value at `t`, which lies in the same smooth piece as `inside`.
    fn at(&self, t: f64, inside: f64) -> f64 {
        if self.shape == Shape::Constant {
            return self.offset;
        }
        if self.shape == Shape::Sine {
            return self.offset + self.height * (self.frequency * t + self.phase).sin();
        }
        let cycles = |t: f64| (self.frequency * t + self.phase) / TAU;
        let whole = cycles(inside).floor();
        let (x, piece) = (cycles(t) - whole, cycles(inside) - whole);
        let y = match self.shape {
            Shape::Square => if piece < self.duty { 1.0 } else { -1.0 },
            Shape::Triangle if piece < 0.25 => 4.0 * x,
            Shape::Triangle if piece < 0.75 => 2.0 - 4.0 * x,
            Shape::Triangle => 4.0 * x - 4.0,
            _ => 2.0 * x - 1.0,
        };
        self.offset + self.height * y
    }

    /// The next moment after `t` at which the wave jumps or bends.
    pub fn next_edge(&self, t: f64) -> f64 {
        let edges: &[f64] = match self.shape {
            Shape::Constant | Shape::Sine => return f64::INFINITY,
            Shape::Square => &[self.duty, 1.0],
            Shape::Triangle => &[0.25, 0.75],
            Shape::Sawtooth => &[1.0],
        };
        if self.frequency == 0.0 {
            return f64::INFINITY;
        }
        let now = (self.frequency * t + self.phase) / TAU;
        let least = now.floor() - 1.0;
        let all = (0..4).flat_map(|k| edges.iter().map(move |e| least + k as f64 + e));
        let next = all.filter(|c| *c > now + 1e-9).fold(f64::INFINITY, f64::min);
        (next * TAU - self.phase) / self.frequency
    }
}

#[derive(Debug, Clone)]
pub enum Kind {
    /// Between plus and minus.
    Source { wave: Wave, r: f64 },
    Current { i: f64 },
    Resistor { r: f64 },
    /// Two resistors with a tap.
    Divider { r: f64, at: f64, tap: Node },
    Capacitor { c: f64, start: f64 },
    Coil { l: f64, r: f64, start: f64 },
    /// Two coupled coils; the second lies between its own two nodes.
    Transformer { l: [f64; 2], m: f64, r: [f64; 2], other: [Node; 2] },
    Switch { closed: bool, at: Vec<f64> },
    Fuse { r: f64, rated: f64, response: f64, blown: bool },
    Lamp { r: f64, power: f64, response: f64 },
    Diode { saturation: f64, n: f64, r: f64, breakdown: f64 },
    /// Nodes: collector, emitter. `sign` is -1 for pnp.
    /// `c` is the capacitance of each junction; without it a flip-flop could not tip over.
    Transistor { base: Node, sign: f64, saturation: f64, gain: f64, c: f64 },
    /// Nodes: drain, source. `sign` is -1 for a p channel.
    Mosfet { gate: Node, sign: f64, threshold: f64, steepness: f64, c: f64 },
    /// Nodes: output, reference.
    Amplifier { inputs: [Node; 2], gain: f64, limit: f64, band: f64 },
    Motor { r: f64, l: f64, k: f64, inertia: f64, damping: f64, load: f64 },
    Ammeter,
    Voltmeter { r: f64 },
}

#[derive(Debug, Clone)]
pub struct Part {
    pub id: String,
    pub a: Node,
    pub b: Node,
    pub kind: Kind,
    /// First of its own unknowns; that one is the current.
    pub k: usize,
}

#[derive(Debug, Clone)]
pub struct Net {
    pub nodes: Vec<String>,
    pub parts: Vec<Part>,
    /// Number of unknowns.
    pub n: usize,
    /// Nodes held at 0 V because no conductor joins them to the reference.
    pub held: Vec<usize>,
}

/// What a storage keeps: a sum of unknowns, and its energy.
pub struct Store {
    pub sum: Vec<(usize, f64)>,
    /// Below this size nobody asks for its digits.
    pub floor: f64,
}

/// `f(x, t)` and its derivatives.
pub struct Laws {
    pub n: usize,
    pub f: Vec<f64>,
    pub j: Vec<f64>,
}

impl Laws {
    pub fn new(n: usize) -> Laws {
        Laws { n, f: vec![0.0; n], j: vec![0.0; n * n] }
    }
    fn add(&mut self, row: usize, value: f64) {
        self.f[row] += value;
    }
    fn d(&mut self, row: usize, column: usize, slope: f64) {
        self.j[row * self.n + column] += slope;
    }
    fn dv(&mut self, row: usize, node: Node, slope: f64) {
        if let Some(c) = node {
            self.d(row, c, slope);
        }
    }
    /// The unknown current `k`, times `s`, runs from `a` to `b`.
    fn flow(&mut self, a: Node, b: Node, k: usize, s: f64, x: &[f64]) {
        for (node, s) in [(a, -s), (b, s)] {
            if let Some(row) = node {
                self.add(row, s * x[k]);
                self.d(row, k, s);
            }
        }
    }
}

/// An exponential that goes on as a straight line where no real current can be.
fn exp(x: f64) -> (f64, f64) {
    const END: f64 = 100.0;
    if x > END {
        let e = END.exp();
        (e * (1.0 + x - END), e)
    } else {
        (x.exp(), x.exp())
    }
}

/// Current of a junction and its slope.
fn junction(v: f64, saturation: f64, nvt: f64) -> (f64, f64) {
    let (e, s) = exp(v / nvt);
    (saturation * (e - 1.0) + LEAK * v, saturation * s / nvt + LEAK)
}

fn over(x: &[f64], node: Node) -> f64 {
    node.map_or(0.0, |i| x[i])
}

impl Part {
    /// How many unknowns a part of this kind adds.
    pub fn unknowns(kind: &Kind) -> usize {
        match kind {
            Kind::Divider { .. } | Kind::Transformer { .. } | Kind::Fuse { .. } | Kind::Lamp { .. } => 2,
            Kind::Diode { .. } | Kind::Amplifier { .. } | Kind::Motor { .. } | Kind::Mosfet { .. } => 2,
            Kind::Transistor { .. } => 4,
            _ => 1,
        }
    }

    pub fn voltage(&self, x: &[f64]) -> f64 {
        over(x, self.a) - over(x, self.b)
    }

    /// For a transistor that of the collector, for a transformer that of the first coil.
    pub fn current(&self, x: &[f64]) -> f64 {
        x[self.k]
    }

    /// Resistance of a filament, relative to the hot one, and its slope over the temperature.
    fn filament(u: f64) -> (f64, f64) {
        let u = u.max(1e-3);
        (u.powf(1.2), 1.2 * u.powf(0.2))
    }

    /// Power taken in: (turned into heat or light, fed in from outside).
    pub fn power(&self, x: &[f64]) -> (f64, f64) {
        let (v, i) = (self.voltage(x), self.current(x));
        match &self.kind {
            Kind::Source { r, .. } => (r * i * i, (v + r * i) * i),
            Kind::Current { .. } => (0.0, -v * i),
            Kind::Divider { r, at, .. } => (r * at * i * i + r * (1.0 - at) * x[self.k + 1].powi(2), 0.0),
            Kind::Capacitor { .. } => (0.0, 0.0),
            Kind::Coil { r, .. } => (r * i * i, 0.0),
            Kind::Transformer { r, .. } => (r[0] * i * i + r[1] * x[self.k + 1].powi(2), 0.0),
            Kind::Transistor { saturation, gain, .. } => {
                let (be, bc) = (x[self.k + 2], x[self.k + 3]);
                let (f, r) = (junction(be, *saturation, VT).0, junction(bc, *saturation, VT).0);
                ((be - bc) * (f - 2.0 * r) + be * (f / gain + r), 0.0)
            }
            // Its energy comes from a supply that is not drawn.
            Kind::Amplifier { .. } => (0.0, v * i),
            Kind::Motor { r, damping, load, .. } => {
                let w = x[self.k + 1];
                (r * i * i + damping * w * w + load * (w / CREEP).tanh() * w, 0.0)
            }
            _ => (v * i, 0.0),
        }
    }

    /// Energy of its field and of its motion.
    pub fn stored(&self, x: &[f64]) -> (f64, f64) {
        let i = self.current(x);
        match &self.kind {
            Kind::Capacitor { c, .. } => (c * self.voltage(x).powi(2) / 2.0, 0.0),
            Kind::Coil { l, .. } => (l * i * i / 2.0, 0.0),
            Kind::Transformer { l, m, .. } => {
                let o = x[self.k + 1];
                ((l[0] * i * i + l[1] * o * o) / 2.0 + m * i * o, 0.0)
            }
            Kind::Transistor { c, .. } => (c * (x[self.k + 2].powi(2) + x[self.k + 3].powi(2)) / 2.0, 0.0),
            Kind::Mosfet { gate, c, .. } => (c * (over(x, *gate) - over(x, self.b)).powi(2) / 2.0, 0.0),
            Kind::Motor { l, inertia, .. } => (l * i * i / 2.0, inertia * x[self.k + 1].powi(2) / 2.0),
            _ => (0.0, 0.0),
        }
    }

    /// Torque of the motor on its shaft.
    pub fn torque(&self, x: &[f64]) -> f64 {
        if let Kind::Motor { k, .. } = self.kind { k * x[self.k] } else { 0.0 }
    }

    /// Nodes between which this part conducts, as it is now.
    fn joins(&self) -> Vec<(Node, Node)> {
        match &self.kind {
            Kind::Switch { closed: false, .. } | Kind::Fuse { blown: true, .. } => vec![],
            Kind::Voltmeter { r } if r.is_infinite() => vec![],
            Kind::Divider { tap, .. } => vec![(self.a, *tap), (self.b, *tap)],
            Kind::Transformer { other, .. } => vec![(self.a, self.b), (other[0], other[1])],
            Kind::Transistor { base, .. } => vec![(self.a, self.b), (self.b, *base)],
            Kind::Mosfet { gate, .. } => vec![(self.a, self.b), (self.b, *gate)],
            _ => vec![(self.a, self.b)],
        }
    }
}

impl Net {
    /// Whether the laws are straight lines, so that their slopes never change.
    pub fn linear(&self) -> bool {
        !self.parts.iter().any(|p| match p.kind {
            Kind::Fuse { .. } | Kind::Lamp { .. } | Kind::Diode { .. } | Kind::Transistor { .. } => true,
            Kind::Mosfet { .. } | Kind::Amplifier { .. } => true,
            Kind::Motor { load, .. } => load != 0.0,
            _ => false,
        })
    }

    /// Find the nodes that no conductor joins to the reference, and hold one of each group.
    pub fn hold(&mut self) {
        let count = self.nodes.len();
        let mut group: Vec<usize> = (0..=count).collect();
        fn root(g: &mut [usize], mut i: usize) -> usize {
            while g[i] != i {
                g[i] = g[g[i]];
                i = g[i];
            }
            i
        }
        for p in &self.parts {
            for (a, b) in p.joins() {
                let (a, b) = (root(&mut group, a.unwrap_or(count)), root(&mut group, b.unwrap_or(count)));
                group[a.min(b)] = a.max(b);
            }
        }
        self.held = (0..count).filter(|i| root(&mut group, *i) == *i).collect();
    }

    /// Entries (row, column, value) of M.
    pub fn mass(&self) -> Vec<(usize, usize, f64)> {
        let mut out = Vec::new();
        for p in &self.parts {
            let k = p.k;
            match &p.kind {
                Kind::Capacitor { c, .. } => {
                    out.extend(p.a.map(|a| (k, a, *c)));
                    out.extend(p.b.map(|b| (k, b, -c)));
                }
                Kind::Coil { l, .. } => out.push((k, k, *l)),
                Kind::Transformer { l, m, .. } => {
                    out.extend([(k, k, l[0]), (k, k + 1, *m), (k + 1, k, *m), (k + 1, k + 1, l[1])]);
                }
                Kind::Fuse { response, .. } => out.push((k + 1, k + 1, *response)),
                // The heat a filament holds, by how fast it cools.
                Kind::Lamp { power, response, .. } => out.push((k + 1, k + 1, 4.0 * power * response)),
                Kind::Amplifier { band, .. } => out.push((k + 1, k + 1, 1.0 / band)),
                Kind::Transistor { sign, c, .. } => {
                    out.extend([(k, k + 3, sign * c), (k + 1, k + 2, -sign * c), (k + 1, k + 3, -sign * c)]);
                }
                Kind::Mosfet { gate, c, .. } => {
                    out.extend(gate.map(|g| (k + 1, g, *c)));
                    out.extend(p.b.map(|b| (k + 1, b, -c)));
                }
                Kind::Motor { l, inertia, .. } => out.extend([(k, k, *l), (k + 1, k + 1, *inertia)]),
                _ => {}
            }
        }
        out.retain(|e| e.2 != 0.0);
        out
    }

    /// `M x` at the start.
    pub fn start(&self) -> Vec<f64> {
        let mut m = vec![0.0; self.n];
        for p in &self.parts {
            match &p.kind {
                Kind::Capacitor { c, start } => m[p.k] = c * start,
                Kind::Coil { l, start, .. } => m[p.k] = l * start,
                Kind::Lamp { power, response, .. } => m[p.k + 1] = 4.0 * power * response * ROOM / HOT,
                _ => {}
            }
        }
        m
    }

    /// The greatest voltage a source or a charged capacitor brings in.
    pub fn voltage(&self) -> f64 {
        let each = self.parts.iter().map(|p| match &p.kind {
            Kind::Source { wave, .. } => wave.offset.abs() + wave.height.abs(),
            Kind::Capacitor { start, .. } => start.abs(),
            Kind::Amplifier { limit, .. } => *limit,
            _ => 0.0,
        });
        each.fold(1e-3, f64::max)
    }

    /// What the error of a step is measured on, in a run over the time `span`.
    pub fn stores(&self, span: f64) -> Vec<Store> {
        let mut out = Vec::new();
        let little = 1e-6 * self.voltage();
        let between = |a: Node, b: Node| -> Vec<(usize, f64)> {
            a.map(|a| (a, 1.0)).into_iter().chain(b.map(|b| (b, -1.0))).collect()
        };
        for p in &self.parts {
            let mut one = |k: usize, floor: f64| out.push(Store { sum: vec![(k, 1.0)], floor });
            match &p.kind {
                Kind::Coil { l, r, .. } => one(p.k, little / (r + l / span)),
                Kind::Transformer { l, r, .. } => {
                    one(p.k, little / (r[0] + l[0] / span));
                    one(p.k + 1, little / (r[1] + l[1] / span));
                }
                Kind::Fuse { .. } => one(p.k + 1, 1e-2),
                Kind::Lamp { .. } => one(p.k + 1, 1e-1),
                Kind::Amplifier { .. } => one(p.k + 1, little),
                Kind::Mosfet { gate, .. } => out.push(Store { sum: between(*gate, p.b), floor: little.max(1e-3) }),
                Kind::Transistor { .. } => {
                    one(p.k + 2, 0.1);
                    one(p.k + 3, 0.1);
                }
                Kind::Motor { l, r, k, .. } => {
                    one(p.k + 1, little / k);
                    if *l > 0.0 {
                        one(p.k, little / (r + l / span));
                    }
                }
                Kind::Capacitor { .. } => out.push(Store { sum: between(p.a, p.b), floor: little }),
                _ => {}
            }
        }
        out
    }

    /// Unknown voltages of junctions, with the voltage by which their current grows e-fold, and
    /// where the breakdown begins.
    pub fn junctions(&self) -> Vec<(usize, f64, f64)> {
        let mut out = Vec::new();
        for p in &self.parts {
            match p.kind {
                Kind::Diode { n, breakdown, .. } => out.push((p.k + 1, n * VT, breakdown)),
                Kind::Transistor { .. } => out.extend([(p.k + 2, VT, f64::INFINITY), (p.k + 3, VT, f64::INFINITY)]),
                _ => {}
            }
        }
        out
    }

    /// Temperatures of filaments, which must stay above zero.
    pub fn filaments(&self) -> Vec<usize> {
        self.parts.iter().filter(|p| matches!(p.kind, Kind::Lamp { .. })).map(|p| p.k + 1).collect()
    }

    /// The law of every part at `x` and `t`; `inside` is a moment within the present smooth piece.
    pub fn laws(&self, x: &[f64], t: f64, inside: f64, out: &mut Laws) {
        out.f.fill(0.0);
        out.j.fill(0.0);
        for p in &self.parts {
            let (a, b, k) = (p.a, p.b, p.k);
            let (v, i) = (p.voltage(x), x[k]);
            let across = |o: &mut Laws, sign: f64| {
                o.add(k, sign * v);
                o.dv(k, a, sign);
                o.dv(k, b, -sign);
            };
            match &p.kind {
                Kind::Source { wave, r } => {
                    out.flow(a, b, k, -1.0, x);
                    across(out, 1.0);
                    out.add(k, r * i - wave.at(t, inside));
                    out.d(k, k, *r);
                }
                Kind::Current { i: fixed } => {
                    out.flow(a, b, k, 1.0, x);
                    out.add(k, i - fixed);
                    out.d(k, k, 1.0);
                }
                Kind::Resistor { r } => {
                    out.flow(a, b, k, 1.0, x);
                    across(out, 1.0);
                    out.add(k, -r * i);
                    out.d(k, k, -r);
                }
                Kind::Divider { r, at, tap } => {
                    for (row, from, to, r) in [(k, a, *tap, r * at), (k + 1, *tap, b, r * (1.0 - at))] {
                        out.flow(from, to, row, 1.0, x);
                        out.add(row, over(x, from) - over(x, to) - r * x[row]);
                        out.dv(row, from, 1.0);
                        out.dv(row, to, -1.0);
                        out.d(row, row, -r);
                    }
                }
                Kind::Capacitor { .. } => {
                    out.flow(a, b, k, 1.0, x);
                    out.add(k, i);
                    out.d(k, k, 1.0);
                }
                Kind::Coil { r, .. } => {
                    out.flow(a, b, k, 1.0, x);
                    across(out, 1.0);
                    out.add(k, -r * i);
                    out.d(k, k, -r);
                }
                Kind::Transformer { r, other, .. } => {
                    for (row, from, to, r) in [(k, a, b, r[0]), (k + 1, other[0], other[1], r[1])] {
                        out.flow(from, to, row, 1.0, x);
                        out.add(row, over(x, from) - over(x, to) - r * x[row]);
                        out.dv(row, from, 1.0);
                        out.dv(row, to, -1.0);
                        out.d(row, row, -r);
                    }
                }
                Kind::Switch { closed, .. } => {
                    out.flow(a, b, k, 1.0, x);
                    if *closed {
                        across(out, 1.0);
                    } else {
                        out.add(k, i);
                        out.d(k, k, 1.0);
                    }
                }
                Kind::Ammeter => {
                    out.flow(a, b, k, 1.0, x);
                    across(out, 1.0);
                }
                Kind::Voltmeter { r } => {
                    out.flow(a, b, k, 1.0, x);
                    across(out, 1.0 / r);
                    out.add(k, -i);
                    out.d(k, k, -1.0);
                }
                Kind::Fuse { r, rated, blown, .. } => {
                    out.flow(a, b, k, 1.0, x);
                    if *blown {
                        out.add(k, i);
                        out.d(k, k, 1.0);
                    } else {
                        across(out, 1.0);
                        out.add(k, -r * i);
                        out.d(k, k, -r);
                    }
                    // Its warmth: 1 where it melts.
                    out.add(k + 1, (i / rated).powi(2) - x[k + 1]);
                    out.d(k + 1, k, 2.0 * i / (rated * rated));
                    out.d(k + 1, k + 1, -1.0);
                }
                Kind::Lamp { r, power, .. } => {
                    out.flow(a, b, k, 1.0, x);
                    across(out, 1.0);
                    let u = x[k + 1];
                    let (rel, slope) = Part::filament(u);
                    out.add(k, -r * rel * i);
                    out.d(k, k, -r * rel);
                    out.d(k, k + 1, -r * slope * i);
                    // Current heats the filament, light cools it.
                    let cold = (ROOM / HOT).powi(4);
                    out.add(k + 1, r * rel * i * i - power * (u.powi(4) - cold) / (1.0 - cold));
                    out.d(k + 1, k, 2.0 * r * rel * i);
                    out.d(k + 1, k + 1, r * slope * i * i - power * 4.0 * u.powi(3) / (1.0 - cold));
                }
                Kind::Diode { saturation, n, r, breakdown } => {
                    out.flow(a, b, k, 1.0, x);
                    across(out, 1.0);
                    let inner = x[k + 1];
                    out.add(k, -r * i - inner);
                    out.d(k, k, -r);
                    out.d(k, k + 1, -1.0);
                    let (mut c, mut s) = junction(inner, *saturation, n * VT);
                    if breakdown.is_finite() {
                        // 1 mA at the breakdown voltage.
                        let (e, d) = exp(-(inner + breakdown) / (n * VT));
                        c -= 1e-3 * e;
                        s += 1e-3 * d / (n * VT);
                    }
                    out.add(k + 1, c - i);
                    out.d(k + 1, k + 1, s);
                    out.d(k + 1, k, -1.0);
                }
                Kind::Transistor { base, sign, saturation, gain, .. } => {
                    // Unknowns: collector current, base current, and both junction voltages.
                    let (ib, be, bc) = (k + 1, k + 2, k + 3);
                    out.flow(a, b, k, 1.0, x);
                    out.flow(*base, b, ib, 1.0, x);
                    for (row, other) in [(be, b), (bc, a)] {
                        out.add(row, sign * (over(x, *base) - over(x, other)) - x[row]);
                        out.dv(row, *base, *sign);
                        out.dv(row, other, -sign);
                        out.d(row, row, -1.0);
                    }
                    let (f, df) = junction(x[be], *saturation, VT);
                    let (r, dr) = junction(x[bc], *saturation, VT);
                    // Used backwards it amplifies once.
                    out.add(k, sign * (f - 2.0 * r) - i);
                    out.d(k, be, sign * df);
                    out.d(k, bc, -sign * 2.0 * dr);
                    out.d(k, k, -1.0);
                    out.add(ib, sign * (f / gain + r) - x[ib]);
                    out.d(ib, be, sign * df / gain);
                    out.d(ib, bc, sign * dr);
                    out.d(ib, ib, -1.0);
                }
                Kind::Mosfet { gate, sign, threshold, steepness, .. } => {
                    out.flow(a, b, k, 1.0, x);
                    // What charges the gate.
                    out.flow(*gate, b, k + 1, 1.0, x);
                    out.add(k + 1, x[k + 1]);
                    out.d(k + 1, k + 1, 1.0);
                    // Of its two ends the lower one is the source.
                    let turned = sign * v < 0.0;
                    let (drain, source) = if turned { (b, a) } else { (a, b) };
                    let ds = (sign * v).abs();
                    let gs = sign * (over(x, *gate) - over(x, source));
                    let open = (gs - threshold).max(0.0);
                    let (c, by_gate, by_drain) = if ds < open {
                        (steepness * (open - ds / 2.0) * ds, steepness * ds, steepness * (open - ds))
                    } else {
                        (steepness * open * open / 2.0, steepness * open, 0.0)
                    };
                    let (c, by_drain) = (c + LEAK * ds, by_drain + LEAK);
                    let way = sign * if turned { -1.0 } else { 1.0 };
                    out.add(k, way * c - i);
                    out.d(k, k, -1.0);
                    let w = way * sign;
                    out.dv(k, *gate, w * by_gate);
                    out.dv(k, drain, w * by_drain);
                    out.dv(k, source, -w * (by_gate + by_drain));
                }
                Kind::Amplifier { inputs, gain, limit, .. } => {
                    out.flow(a, b, k, -1.0, x);
                    across(out, 1.0);
                    out.add(k, -x[k + 1]);
                    out.d(k, k + 1, -1.0);
                    // The output runs after the difference of the inputs, at most as fast as 1 V
                    // of it drives it, until the supply stops it.
                    let u = (over(x, inputs[0]) - over(x, inputs[1])).tanh();
                    let y = x[k + 1];
                    let (stop, steep) = if y.abs() > *limit { (STOP * (y - limit * y.signum()), STOP) } else { (0.0, 0.0) };
                    out.add(k + 1, u - y / gain - stop);
                    out.d(k + 1, k + 1, -1.0 / gain - steep);
                    out.dv(k + 1, inputs[0], 1.0 - u * u);
                    out.dv(k + 1, inputs[1], u * u - 1.0);
                }
                Kind::Motor { r, k: c, damping, load, .. } => {
                    out.flow(a, b, k, 1.0, x);
                    across(out, 1.0);
                    let w = x[k + 1];
                    out.add(k, -r * i - c * w);
                    out.d(k, k, -r);
                    out.d(k, k + 1, -c);
                    let u = (w / CREEP).tanh();
                    out.add(k + 1, c * i - damping * w - load * u);
                    out.d(k + 1, k, *c);
                    out.d(k + 1, k + 1, -damping - load * (1.0 - u * u) / CREEP);
                }
            }
        }
        for row in &self.held {
            out.f[*row] = -x[*row];
            out.j[row * self.n..(row + 1) * self.n].fill(0.0);
            out.j[row * self.n + row] = -1.0;
        }
    }
}
