//! Tests of the foundation: units, constants, integrators, scenarios, events, analyses.

use physiqz::api;
use physiqz::core::constants::{find, CONSTANTS};
use physiqz::core::ode::Method;
use physiqz::core::scenario::Scenario;
use physiqz::core::sim::{run, Settings};
use physiqz::core::special::{ellip_k, jacobi, kepler_e};
use physiqz::core::units::{convert, parse_quantity, parse_unit};
use physiqz::core::{model, validate::validate};
use physiqz::models;
use serde_json::Value;
use std::f64::consts::PI;

fn near(a: f64, b: f64, rel: f64) {
    assert!((a - b).abs() <= rel * b.abs().max(1e-300), "{a} is not {b}");
}

fn summary(result: &Value, name: &str) -> f64 {
    let all = result["summary"].as_array().unwrap();
    all.iter().find(|s| s["name"] == name).unwrap_or_else(|| panic!("no {name}"))["value"].as_f64().unwrap()
}

fn simulate(model: &str, parameters: &str) -> Value {
    api::run(&format!("format = 1\nmodel = \"{model}\"\n[parameters]\n{parameters}")).unwrap()
}

#[test]
fn units() {
    let angle = &model::find(&models(), "pendulum").unwrap().info().params;
    let units: Vec<String> = angle.iter().map(|p| p.si_unit()).collect();
    assert_eq!(units, ["m", "m/s^2", "rad", "rad/s", "1/s", "rad/s^2", "rad/s"]);
    for (q, to, want) in [
        ("90 km/h", "m/s", 25.0),
        ("1 kWh", "J", 3.6e6),
        ("180 deg", "rad", PI),
        ("1 J/(kg K)", "m^2/(s^2 K)", 1.0),
        ("1 J/kg/K", "m²·s⁻²/K", 1.0),
        ("5eV", "J", 5.0 * 1.602_176_634e-19),
        ("1 min", "s", 60.0),
        ("1 pc", "ly", 3.261_563_777),
        ("-3.5e2 cm", "m", -3.5),
        ("1 mm^2", "m^2", 1e-6),
        ("7 µs", "us", 7.0),
        ("1 1/s", "Hz", 1.0),
        ("50 %", "1", 0.5),
        ("60 rpm", "rad/s", 2.0 * PI),
    ] {
        near(convert(q, to).unwrap_or_else(|e| panic!("{q}: {e}")), want, 1e-9);
    }
    let q = parse_quantity("20 +/- 0.1 km").unwrap();
    assert_eq!((q.value, q.sigma), (20_000.0, 100.0));
    assert_eq!(parse_quantity("20±1").unwrap().sigma, 1.0);
    for bad in ["", "m", "5 foo", "1 m/", "1 m//s", "1 (m", "1 m)", "nan", "inf m", "1 m^99", "1 m^", "1 kdeg",
                "20 °C", "1 +/- -2 m", "1 m^2.5", "1e999 m", "1 +/- m"] {
        assert!(parse_quantity(bad).is_err(), "'{bad}' was accepted");
    }
    assert!(convert("1 m", "s").is_err());
    assert!(parse_unit(&"(".repeat(5000)).is_err());
}

#[test]
fn constants_agree_with_each_other() {
    let v = |s: &str| find(s).unwrap().value;
    near(v("mu_0") * v("eps_0") * v("c").powi(2), 1.0, 1e-9);
    near(v("e").powi(2) / (2.0 * v("eps_0") * v("h") * v("c")), v("alpha"), 1e-9);
    near(v("alpha").powi(2) * v("m_e") * v("c") / (2.0 * v("h")), v("R_inf"), 1e-9);
    near(v("hbar") / (v("m_e") * v("c") * v("alpha")), v("a_0"), 1e-9);
    near(v("e") * v("hbar") / (2.0 * v("m_e")), v("mu_B"), 1e-9);
    near(2.0 * PI.powi(5) * v("k_B").powi(4) / (15.0 * v("h").powi(3) * v("c").powi(2)), v("sigma_SB"), 1e-9);
    near(v("R"), 8.314_462_618, 1e-9);
    for c in CONSTANTS {
        parse_unit(c.unit).unwrap_or_else(|e| panic!("{}: {e}", c.symbol));
    }
}

#[test]
fn special_functions() {
    near(ellip_k(0.0), PI / 2.0, 1e-15);
    near(ellip_k(0.5f64.sqrt()), 1.854_074_677_301_372, 1e-14);
    let k = 0.8;
    let (sn, cn, _) = jacobi(ellip_k(k), k);
    near(sn, 1.0, 1e-14);
    assert!(cn.abs() < 1e-12);
    for e in [0.0, 0.3, 0.99] {
        for i in 0..200 {
            let m = i as f64 * 0.0314;
            let x = kepler_e(m, e);
            assert!((x - e * x.sin() - m).abs() < 1e-13, "e = {e}, M = {m}");
        }
    }
}

/// Error of an undamped oscillator against the exact solution.
fn oscillator_error(method: Method, step: f64) -> f64 {
    let m = model::find(&models(), "oscillator").unwrap();
    let (p, _) = model::resolve(m.info(), []).unwrap();
    let s = Settings { method, step: Some(step), duration: Some(4.0), samples: 5, ..Settings::default() };
    run(m, &p, &s).unwrap().checks.exact_solution_error.unwrap()
}

#[test]
fn fixed_step_methods_have_their_order() {
    for (method, order) in [(Method::Rk4, 4.0), (Method::Verlet, 2.0), (Method::Yoshida4, 4.0)] {
        let ratio = oscillator_error(method, 0.02) / oscillator_error(method, 0.01);
        assert!((ratio.log2() - order).abs() < 0.15, "{method:?}: order {}", ratio.log2());
    }
}

#[test]
fn symplectic_energy_does_not_drift() {
    let m = model::find(&models(), "kepler").unwrap();
    let (p, _) = model::resolve(m.info(), [("eccentricity", "0.3")]).unwrap();
    let year = 3.156e7;
    // Ten samples a year: the step is the same for both durations.
    let drift = |years: f64| {
        let s = Settings {
            method: Method::Verlet,
            step: Some(year / 500.0),
            duration: Some(years * year),
            samples: (years * 10.0) as usize + 1,
            ..Settings::default()
        };
        run(m, &p, &s).unwrap().checks.conserved[0].max_relative_drift
    };
    near(drift(200.0), drift(5.0), 0.05);
}

#[test]
fn every_model_passes_validation() {
    for c in validate(&models()).unwrap() {
        assert!(c.passed, "{c:?}");
    }
}

#[test]
fn every_model_is_documented_and_consistent() {
    for m in models() {
        let i = m.info();
        assert!(!i.equations.is_empty() && !i.assumptions.is_empty() && !i.references.is_empty(), "{}", i.id);
        assert!(!i.cases.is_empty(), "{} has no validation case", i.id);
        let (p, _) = model::resolve(i, []).unwrap();
        let (y, phase) = m.initial(&p);
        assert_eq!(y.len(), i.states.len(), "{}", i.id);
        assert_eq!(m.derived(&p, phase, 0.0, &y).len(), i.derived.len(), "{}", i.id);
        for f in i.states.iter().chain(i.derived) {
            parse_unit(f.1).unwrap();
        }
        let r = api::run(&api::template(i.id).unwrap()).unwrap();
        for s in r["summary"].as_array().unwrap() {
            parse_unit(s["unit"].as_str().unwrap()).unwrap();
        }
        if m.separable(&p) {
            let step = m.duration(&p) / 20_000.0;
            let s = Settings { method: Method::Verlet, step: Some(step), ..Settings::default() };
            let e = run(m, &p, &s).unwrap().checks.exact_solution_error;
            assert!(e.is_none_or(|e| e < 1e-3), "{}: {e:?}", i.id);
        }
    }
}

#[test]
fn known_results() {
    // Pendulum released at 90 degrees: T / T0 = 1.18034 (tables of K).
    let r = simulate("pendulum", "angle = \"90 deg\"");
    near(summary(&r, "measured_period") / summary(&r, "small_angle_period"), 1.180_340_6, 1e-6);
    // Earth: one sidereal year.
    near(summary(&simulate("kepler", ""), "measured_period"), 365.256 * 86400.0, 2e-4);
    // Tsiolkovsky, in free space.
    let r = simulate("rocket", "gravity = \"0 m/s^2\"");
    near(summary(&r, "burnout_speed"), 2500.0 * 4f64.ln(), 1e-8);
    // Terminal speed is reached in a long fall.
    let r = simulate("projectile", "height = \"3 km\"\nspeed = 0\ndrag_coefficient = 0.5".replace("speed = 0", "speed = \"0 m/s\"").as_str());
    near(summary(&r, "impact_speed"), summary(&r, "terminal_speed"), 1e-4);
    // An elastic ball bounces for ever, at the same interval.
    let r = simulate("bouncing_ball", "restitution = 1");
    let t: Vec<f64> = r["events"].as_array().unwrap().iter().map(|e| e["t"].as_f64().unwrap()).collect();
    near(t[1] - t[0], 2.0 * (2.0f64 / 9.80665).sqrt(), 1e-12);
    near(t[9] - t[8], t[1] - t[0], 1e-10);
}

#[test]
fn many_bounces_are_all_found() {
    let r = simulate("bouncing_ball", "restitution = 0.95\n[solver]\nduration = \"60 s\"");
    // Bounces until e^n < 1e-4.
    assert_eq!(summary(&r, "bounces"), (1e-4f64.ln() / 0.95f64.ln()).ceil());
    let last = r["columns"][0]["values"].as_array().unwrap().last().unwrap().as_f64().unwrap();
    assert!(last < summary(&r, "time_to_rest"));
}

#[test]
fn block_that_grips_stays() {
    let r = simulate("incline", "static_friction = 0.9\nkinetic_friction = 0.5\nspeed = \"0 m/s\"");
    assert!(r["columns"][1]["values"].as_array().unwrap().iter().all(|s| s.as_f64() == Some(0.0)));
}

#[test]
fn scenarios_are_checked() {
    let bad = |text: &str, part: &str| {
        let e = api::check(text).unwrap_err().to_string();
        assert!(e.contains(part), "'{e}' does not mention '{part}'");
    };
    bad("format = 2\nmodel = \"pendulum\"", "format 2");
    bad("model = \"pendulum\"", "format");
    bad("format = 1\nmodel = \"pendulm\"", "did you mean 'pendulum'");
    bad("format = 1\nmodel = \"pendulum\"\ntypo = 1", "typo");
    bad("format = 1\nmodel = \"pendulum\"\n[parameters]\nlenght = \"1 m\"", "did you mean 'length'");
    bad("format = 1\nmodel = \"pendulum\"\n[parameters]\nlength = 1", "expected m");
    bad("format = 1\nmodel = \"pendulum\"\n[parameters]\nlength = \"-1 m\"", "greater than 0");
    bad("format = 1\nmodel = \"pendulum\"\n[solver]\nsamples = 1", "samples");
    bad("format = 1\nmodel = \"pendulum\"\n[solver]\nduration = \"0 s\"", "duration");
    bad("format = 1\nmodel = \"rigid_body\"\n[parameters]\ninertia_3 = \"9 kg m^2\"", "moments of inertia");
    bad("format = 1\nmodel = \"pendulum\"\n[sweep]\nparameter = \"angle\"\nfrom = 0\nto = \"1 m\"\nsteps = 3", "sweep");
    let e = api::run("format = 1\nmodel = \"pendulum\"\n[parameters]\ndamping = \"1 1/s\"\n[solver]\nmethod = \"verlet\"\nstep = \"1 ms\"");
    assert!(e.unwrap_err().to_string().contains("symplectic"));
    let e = api::run("format = 1\nmodel = \"pendulum\"\n[solver]\nmethod = \"rk4\"");
    assert!(e.unwrap_err().to_string().contains("fixed step"));
}

#[test]
fn toml_and_json_mean_the_same() {
    let toml = "format = 1\nmodel = \"kepler\"\n[parameters]\neccentricity = 0.2\n[solver]\nsamples = 11";
    let json = r#"{"format": 1, "model": "kepler", "parameters": {"eccentricity": 0.2}, "solver": {"samples": 11}}"#;
    assert_eq!(api::run(toml).unwrap(), api::run(json).unwrap());
    let s = Scenario::parse(toml).unwrap();
    assert_eq!(Scenario::parse(&s.to_toml().unwrap()).unwrap(), s);
}

#[test]
fn the_same_seed_gives_the_same_answer() {
    let text = |seed: u64| {
        format!("format = 1\nmodel = \"projectile\"\n[parameters]\nspeed = \"20 +/- 0.5 m/s\"\n[uncertainty]\nsamples = 500\nseed = {seed}")
    };
    let once = api::uncertainty(&text(3)).unwrap();
    assert_eq!(once, api::uncertainty(&text(3)).unwrap());
    assert_ne!(once["summary"], api::uncertainty(&text(4)).unwrap()["summary"]);
    assert!(api::uncertainty("format = 1\nmodel = \"projectile\"").is_err());
}

#[test]
fn summary_does_not_depend_on_sampling() {
    for m in models() {
        let with = |n: usize| {
            api::run(&format!("format = 1\nmodel = \"{}\"\n[solver]\nsamples = {n}", m.info().id)).unwrap()["summary"].clone()
        };
        assert_eq!(with(2), with(777), "{}", m.info().id);
    }
}

#[test]
fn renamed_parameters_still_work() {
    let end = |p: &str| simulate("pendulum", p)["columns"][1]["values"][200].as_f64().unwrap();
    assert_eq!(end("damping = \"0.3 1/s\""), end("damping_rate = \"0.3 1/s\""));
}

#[test]
fn shipped_scenarios_run() {
    let mut count = 0;
    for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/scenarios")).unwrap() {
        let path = file.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let s = Scenario::parse(&text).unwrap();
        let r = if s.sweep.is_some() {
            api::sweep(&text)
        } else if s.uncertainty.is_some() {
            api::uncertainty(&text)
        } else {
            api::run(&text)
        };
        r.unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        count += 1;
    }
    assert!(count >= 5);
}
