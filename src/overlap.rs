//! Problems that more than one core can solve. The cores reach their answers in different ways,
//! so agreement checks both. A release is held back if one of these fails.

use crate::core::error::{Error, Result};
use crate::core::scenario::Scenario;
use crate::core::sim::Run;
use crate::core::validate::Check;

struct Overlap {
    name: &'static str,
    model: &'static str,
    parameters: &'static str,
    setup: &'static str,
    duration: &'static str,
    /// Pairs that must be equal: a value of the assembly and the same from the model.
    same: fn(&At, &At) -> Vec<(f64, f64)>,
    tolerance: f64,
}

/// One row of a result.
struct At<'a>(&'a Run, usize);

impl At<'_> {
    fn get(&self, name: &str) -> f64 {
        let column = self.0.columns.iter().find(|c| c.name == name);
        column.unwrap_or_else(|| panic!("no column {name}")).values[self.1]
    }
}

const OVERLAPS: &[Overlap] = &[
    Overlap {
        name: "thrown ball with drag and wind",
        model: "projectile",
        parameters: "speed = '30 m/s'\ndrag_coefficient = 0.4\nwind = '-5 m/s'\nheight = '10 m'",
        setup: "body = [{ id = 'b', mass = '0.145 kg', position = ['0 m', '10 m'],
                  velocity = ['21.213203435596427 m/s', '21.213203435596427 m/s'] }]
                drag = [{ id = 'air', body = 'b', drag_coefficient = 0.4, area = '0.0042 m^2', wind = ['-5 m/s', '0 m/s'] }]",
        duration: "3 s",
        same: |a, m| ["x", "y", "vx", "vy"].map(|c| (a.get(&format!("b.{c}")), m.get(c))).to_vec(),
        tolerance: 1e-6,
    },
    Overlap {
        name: "block up and down a slope",
        model: "incline",
        parameters: "angle = '30 deg'",
        setup: "surface = [{ id = 's', from = ['0 m', '0 m'], to = ['34.64101615137755 m', '20 m'] }]
                body = [{ id = 'b', mass = '2 kg', size = ['0.4 m', '0.1 m'], on = 's', along = '20 m',
                  velocity = ['4.330127018922193 m/s', '2.5 m/s'] }]
                contact = [{ between = ['b', 's'], static_friction = 0.3, kinetic_friction = 0.2 }]",
        duration: "3 s",
        same: |a, m| {
            let c = 0.75f64.sqrt();
            // The centre starts 20 m along and 5 cm above the slope.
            let s = a.get("b.x") * c + a.get("b.y") * 0.5 - 20.0;
            vec![(s, m.get("s")), (a.get("b.vx") * c + a.get("b.vy") * 0.5, m.get("v"))]
        },
        tolerance: 1e-6,
    },
    Overlap {
        name: "bouncing ball",
        model: "bouncing_ball",
        parameters: "restitution = 0.8",
        setup: "surface = [{ id = 'floor', from = ['-1 m', '0 m'], to = ['1 m', '0 m'] }]
                restitution = 0.8
                body = [{ id = 'b', mass = '1 kg', radius = '0.1 m', position = ['0 m', '1.1 m'] }]",
        duration: "3 s",
        same: |a, m| vec![(a.get("b.y") - 0.1, m.get("y")), (1.0, 1.0)],
        tolerance: 1e-6,
    },
    Overlap {
        name: "driven oscillator with damping",
        model: "oscillator",
        parameters: "damping = '0.5 kg/s'\nforce = '2 N'\ndrive_frequency = '3 rad/s'",
        setup: "gravity = '0 m/s^2'
                body = [{ id = 'b', mass = '1 kg', position = ['2.1 m', '0 m'] }]
                spring = [{ id = 's', from = ['0 m', '0 m'], to = 'b', length = '2 m', stiffness = '10 N/m', damping = '0.5 kg/s' }]
                force = [{ id = 'f', on = 'b', force = ['2 N', '0 N'], frequency = '3 rad/s' }]",
        duration: "20 s",
        same: |a, m| vec![(a.get("b.x") - 2.0, m.get("x")), (a.get("b.vx"), m.get("v"))],
        tolerance: 1e-6,
    },
    Overlap {
        name: "two masses between three springs",
        model: "coupled_oscillators",
        parameters: "mass_2 = '3 kg'\ncoupling = '7 N/m'\nvelocity_2 = '0.4 m/s'",
        setup: "gravity = '0 m/s^2'
                body = [
                  { id = 'a', mass = '1 kg', position = ['1.1 m', '0 m'] },
                  { id = 'b', mass = '3 kg', position = ['2 m', '0 m'], velocity = ['0.4 m/s', '0 m/s'] },
                ]
                spring = [
                  { id = 'l', from = ['0 m', '0 m'], to = 'a', length = '1 m', stiffness = '10 N/m' },
                  { id = 'm', from = 'a', to = 'b', length = '1 m', stiffness = '7 N/m' },
                  { id = 'r', from = 'b', to = ['3 m', '0 m'], length = '1 m', stiffness = '10 N/m' },
                ]",
        duration: "20 s",
        same: |a, m| vec![(a.get("a.x") - 1.0, m.get("x1")), (a.get("b.x") - 2.0, m.get("x2"))],
        tolerance: 1e-6,
    },
    Overlap {
        name: "pendulum over the top",
        model: "pendulum",
        parameters: "angular_velocity = '8 rad/s'\nangle = '0 deg'",
        setup: "body = [{ id = 'b', mass = '1 kg', position = ['0 m', '-1 m'], velocity = ['8 m/s', '0 m/s'] }]
                rod = [{ id = 'rod', from = ['0 m', '0 m'], to = 'b' }]",
        duration: "10 s",
        same: |a, m| vec![(a.get("b.x"), m.get("x")), (a.get("b.y"), m.get("y"))],
        // Four turns add up the error of the solver; it falls with rtol.
        tolerance: 1e-5,
    },
    Overlap {
        name: "double pendulum",
        model: "double_pendulum",
        parameters: "angle_1 = '90 deg'\nangle_2 = '0 deg'\nmass_2 = '2 kg'",
        setup: "body = [
                  { id = 'a', mass = '1 kg', position = ['1 m', '0 m'] },
                  { id = 'b', mass = '2 kg', position = ['1 m', '-1 m'] },
                ]
                rod = [{ id = 'r', from = ['0 m', '0 m'], to = 'a' }, { id = 's', from = 'a', to = 'b' }]",
        duration: "5 s",
        same: |a, m| ["x", "y"].iter().flat_map(|c| {
            [(a.get(&format!("a.{c}")), m.get(&format!("{c}1"))), (a.get(&format!("b.{c}")), m.get(&format!("{c}2")))]
        }).collect(),
        tolerance: 1e-5,
    },
];

pub fn validate() -> Result<Vec<Check>> {
    #[allow(unused_mut)]
    let mut checks: Vec<Check> = OVERLAPS.iter().map(check).collect::<Result<_>>()?;
    #[cfg(feature = "problems")]
    checks.extend(FORMULAS.iter().map(formula).collect::<Result<Vec<_>>>()?);
    #[cfg(all(feature = "problems", feature = "circuit"))]
    checks.extend(CIRCUITS.iter().map(formula).collect::<Result<Vec<_>>>()?);
    Ok(checks)
}

/// A textbook formula and a simulation that must lead to the same number.
#[cfg(feature = "problems")]
struct Formula {
    name: &'static str,
    /// The textbook problem as TOML.
    problem: &'static str,
    /// The scenario, and the column whose last value is compared.
    scenario: &'static str,
    column: &'static str,
}

#[cfg(feature = "problems")]
const FORMULAS: &[Formula] = &[
    Formula {
        name: "weights over a pulley",
        problem: "topic = 'atwood+acceleration'\nfind = 'v'\ngiven = { m1 = '3 kg', m2 = '2 kg', v0 = '0 m/s', t = '0.5 s' }",
        scenario: "format = 1\nmodel = 'assembly.planar'\n[setup]
            body = [
              { id = 'a', mass = '3 kg', position = ['0 m', '0 m'] }, { id = 'b', mass = '2 kg', position = ['1 m', '0 m'] },
            ]
            rope = [{ id = 'r', from = 'a', to = 'b', over = [['0 m', '5 m'], ['1 m', '5 m']] }]
            [solver]\nduration = '0.5 s'",
        column: "b.vy",
    },
    Formula {
        name: "block sliding down a slope",
        problem: "topic = 'incline+acceleration'\nfind = 'v'\ngiven = { theta = '30 deg', mu_k = 0.2, v0 = '0 m/s', t = '1 s' }",
        scenario: "format = 1\nmodel = 'incline'\n[parameters]\nangle = '30 deg'\nspeed = '0 m/s'\nkinetic_friction = 0.2\nstatic_friction = 0.3\n[solver]\nduration = '1 s'",
        column: "v",
    },
    Formula {
        name: "spring and mass",
        problem: "topic = 'shm+shm_time'\nfind = 'x'\ngiven = { m = '1 kg', k = '10 N/m', A = '0.1 m', ph = '0 rad', t = '2 s' }",
        scenario: "format = 1\nmodel = 'oscillator'\n[solver]\nduration = '2 s'",
        column: "x",
    },
    Formula {
        name: "ball thrown from a height",
        problem: "topic = 'projectile_height'\nfind = 'vy'\ngiven = { v0 = '20 m/s', theta0 = '45 deg', t = '2 s' }",
        scenario: "format = 1\nmodel = 'projectile'\n[parameters]\nspeed = '20 m/s'\nangle = '45 deg'\nheight = '30 m'\n[solver]\nduration = '2 s'",
        column: "vy",
    },
];

/// The same for circuits.
#[cfg(all(feature = "problems", feature = "circuit"))]
const CIRCUITS: &[Formula] = &[
    Formula {
        name: "capacitor on a battery",
        problem: "topic = 'rc_charge'\nfind = 'Ie'\ngiven = { emf = '12 V', C = '5 uF', Re_ = '8e5 ohm', t = '4 s' }",
        scenario: "format = 1\nmodel = 'circuit.lumped'\n[setup]\nbattery = [{ id = 'U', plus = 'a', minus = 'ground', voltage = '12 V' }]\nresistor = [{ id = 'R', from = 'a', to = 'b', resistance = '8e5 ohm' }]\ncapacitor = [{ id = 'C', from = 'b', to = 'ground', capacitance = '5 uF' }]\n[solver]\nduration = '4 s'",
        column: "R.current",
    },
    Formula {
        name: "coil on a battery",
        problem: "topic = 'rl'\nfind = 'Ie'\ngiven = { emf = '12 V', Lm = '30 mH', Re_ = '6 ohm', t = '2 ms' }",
        scenario: "format = 1\nmodel = 'circuit.lumped'\n[setup]\nbattery = [{ id = 'U', plus = 'a', minus = 'ground', voltage = '12 V' }]\nresistor = [{ id = 'R', from = 'a', to = 'b', resistance = '6 ohm' }]\ncoil = [{ id = 'L', from = 'b', to = 'ground', inductance = '30 mH' }]\n[solver]\nduration = '2 ms'",
        column: "L.current",
    },
    Formula {
        name: "battery with a load",
        problem: "topic = 'battery'\nfind = 'P_out'\ngiven = { emf = '12 V', r_in = '0.05 ohm', Re_ = '3 ohm' }",
        scenario: "format = 1\nmodel = 'circuit.lumped'\n[setup]\nbattery = [{ id = 'U', plus = 'a', minus = 'ground', voltage = '12 V', resistance = '0.05 ohm' }]\nresistor = [{ id = 'R', from = 'a', to = 'ground', resistance = '3 ohm' }]\n[solver]\nduration = '1 s'",
        column: "R.power",
    },
    Formula {
        name: "two batteries in two loops",
        problem: "topic = 'kirchhoff'\nfind = 'Ie3'\ngiven = { emf1 = '10 V', emf2 = '20 V', R1 = '2 ohm', R2 = '4 ohm', R3 = '6 ohm' }",
        scenario: "format = 1\nmodel = 'circuit.lumped'\n[setup]\nbattery = [{ id = 'U1', plus = 'a', minus = 'ground', voltage = '10 V', resistance = '2 ohm' }, { id = 'U2', plus = 'a', minus = 'ground', voltage = '20 V', resistance = '4 ohm' }]\nresistor = [{ id = 'R', from = 'a', to = 'ground', resistance = '6 ohm' }]\n[solver]\nduration = '1 s'",
        column: "R.current",
    },
];

#[cfg(feature = "problems")]
fn formula(f: &Formula) -> Result<Check> {
    let s = Scenario::parse(f.scenario)?;
    let p = crate::problem(&s)?;
    let run = p.run(&p.values(), &s.settings()?)?;
    let y = At(&run, run.columns[0].values.len() - 1).get(f.column).abs();
    let solved = crate::problems::solve(f.problem)?;
    let x = solved["solutions"][0]["answers"][0]["si"].as_f64().unwrap_or(f64::NAN).abs();
    let error = (x - y).abs() / y.max(1e-300);
    Ok(Check {
        model: crate::problems::CORE.id.into(),
        case: f.name.into(),
        against: run.model.into(),
        error,
        tolerance: 1e-6,
        passed: error <= 1e-6,
    })
}

fn check(o: &Overlap) -> Result<Check> {
    let run = |model: &str, body: &str| {
        // The same samples on both sides, whether or not the run could end early.
        let text = format!("format = 1\nmodel = \"{model}\"\n{body}\n[solver]\nduration = \"{}\"", o.duration);
        let s = Scenario::parse(&text)?;
        let p = crate::problem(&s)?;
        p.run(&p.values(), &s.settings()?)
    };
    let a = run(crate::assembly::ID, &format!("[setup]\n{}", o.setup))?;
    let m = run(o.model, &format!("[parameters]\n{}", o.parameters))?;
    if a.columns[0].values.len() != m.columns[0].values.len() {
        return Err(Error(format!("overlap '{}': the runs differ in length", o.name)));
    }
    let (mut size, mut worst) = (Vec::new(), Vec::new());
    for k in 0..m.columns[0].values.len() {
        let time = (a.columns[0].values[k], m.columns[0].values[k]);
        for (i, (x, y)) in std::iter::once(time).chain((o.same)(&At(&a, k), &At(&m, k))).enumerate() {
            if i == size.len() {
                size.push(0.0f64);
                worst.push(0.0f64);
            }
            size[i] = size[i].max(y.abs());
            worst[i] = worst[i].max((x - y).abs());
        }
    }
    let error = worst.iter().zip(&size).map(|(w, s)| w / s.max(1e-300)).fold(0.0, f64::max);
    Ok(Check {
        model: crate::assembly::ID.into(),
        case: o.name.into(),
        against: m.model.into(),
        error,
        tolerance: o.tolerance,
        passed: error <= o.tolerance,
    })
}
