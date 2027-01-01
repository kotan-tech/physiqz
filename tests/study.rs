//! Solving for unknowns, optimising, state maps, fitting, chaos, exercises, figures.
#![cfg(all(feature = "assembly", feature = "mechanics"))]

use physiqz::api;
use serde_json::{json, Value};

const G: f64 = 9.80665;

fn near(a: f64, b: f64, tolerance: f64) {
    assert!((a - b).abs() <= tolerance * b.abs().max(1e-6), "{a} is not {b}");
}

fn ask(f: fn(&str) -> physiqz::core::error::Result<Value>, scenario: Value) -> Value {
    f(&scenario.to_string()).unwrap_or_else(|e| panic!("{e}"))
}

fn found(r: &Value) -> Vec<Vec<f64>> {
    let list = |s: &Value| s["parameters"].as_array().unwrap().iter().map(|p| p["value"].as_f64().unwrap()).collect();
    r["solutions"].as_array().unwrap().iter().map(list).collect()
}

fn throw(targets: Value, unknowns: Value) -> Value {
    json!({"format": 1, "model": "projectile", "parameters": {"speed": "20 m/s", "height": "0 m"},
           "solve": {"unknowns": unknowns, "targets": targets}})
}

#[test]
fn both_angles_reach_the_target() {
    let angle = json!([{"parameter": "angle", "from": "0 deg", "to": "90 deg"}]);
    let r = ask(api::solve, throw(json!([{"quantity": "range", "equals": "30 m"}]), angle.clone()));
    let exact = (30.0 * G / 400.0).asin() / 2.0;
    let s = found(&r);
    assert_eq!(s.len(), 2);
    near(s[0][0], exact, 1e-9);
    near(s[1][0], std::f64::consts::FRAC_PI_2 - exact, 1e-9);
    // Too far: no solution, and the reason.
    let r = ask(api::solve, throw(json!([{"quantity": "range", "equals": "50 m"}]), angle.clone()));
    assert!(found(&r).is_empty() && r["notes"][0].as_str().unwrap().contains("40.788"), "{}", r["notes"]);
    // The greatest range is touched, not crossed.
    let most = 400.0 / G;
    let r = ask(api::solve, throw(json!([{"quantity": "range", "equals": format!("{most} m")}]), angle.clone()));
    near(found(&r)[0][0], std::f64::consts::FRAC_PI_4, 1e-3);
    // A condition removes the high throw.
    let mut s = throw(json!([{"quantity": "range", "equals": "30 m"}]), angle);
    s["solve"]["require"] = json!(["max_height < 8 m"]);
    let r = ask(api::solve, s);
    assert_eq!((found(&r).len(), r["notes"].as_array().unwrap().len()), (1, 1));
}

#[test]
fn two_unknowns() {
    let u = json!([{"parameter": "angle", "from": "1 deg", "to": "89 deg"}, {"parameter": "speed", "from": "5 m/s", "to": "60 m/s"}]);
    let r = ask(api::solve, throw(json!([{"quantity": "range", "equals": "30 m"}, {"quantity": "max_height", "equals": "10 m"}]), u));
    let s = found(&r);
    assert_eq!(s.len(), 1, "{s:?}");
    // tan = 4 h / r
    near(s[0][0], (40.0f64 / 30.0).atan(), 1e-7);
    near(s[0][1], (2.0 * G * 10.0).sqrt() / (40.0f64 / 30.0).atan().sin(), 1e-7);
}

#[test]
fn wrong_questions_are_explained() {
    let angle = json!([{"parameter": "angle", "from": "0 deg", "to": "90 deg"}]);
    let fails = |s: Value| api::solve(&s.to_string()).unwrap_err().to_string();
    assert!(fails(throw(json!([{"quantity": "rang", "equals": "30 m"}]), angle.clone())).contains("did you mean 'range'"));
    assert!(fails(throw(json!([{"quantity": "range", "equals": "30 s"}]), angle.clone())).contains("measured in m"));
    assert!(fails(throw(json!([{"quantity": "x@last", "equals": "30 m"}]), angle)).contains("start, end, min, max"));
    assert!(fails(throw(json!([{"quantity": "range", "equals": "30 m"}]), json!([{"parameter": "angle", "from": "9 deg", "to": "3 deg"}]))).contains("smaller"));
}

#[test]
fn best_throw() {
    let s = json!({"format": 1, "model": "projectile", "parameters": {"speed": "20 m/s", "height": "2 m"},
        "optimum": {"goal": "maximize", "quantity": "range", "unknowns": [{"parameter": "angle", "from": "0 deg", "to": "90 deg"}]}});
    // tan = v / sqrt(v^2 + 2 g h)
    near(found(&ask(api::optimize, s))[0][0], (20.0 / (400.0 + 4.0 * G).sqrt()).atan(), 1e-4);
    // Lightest rope-breaking limit: the greatest angle a 25 N rope can swing a 1 kg stone from.
    let s = json!({"format": 1, "model": "assembly.planar", "parameters": {"v": "1 m/s"},
        "setup": {"body": [{"id": "s", "mass": "1 kg", "position": ["0 m", "-1 m"], "velocity": ["$v", "0 m/s"]}],
                  "rope": [{"id": "r", "from": ["0 m", "0 m"], "to": "s"}]},
        "solver": {"duration": "2 s"},
        "optimum": {"goal": "maximize", "quantity": "s.y@max", "require": ["r.tension@max < 25 N"],
                    "unknowns": [{"parameter": "v", "from": "0.1 m/s", "to": "4 m/s"}]}});
    near(found(&ask(api::optimize, s))[0][0], (25.0 - G).sqrt(), 1e-4);
}

#[test]
fn map_of_a_block_on_a_slope() {
    let s = json!({"format": 1, "model": "assembly.planar", "parameters": {"mu": 0.3, "h": "1 m"},
        "setup": {"friction": "$mu",
            "surface": [{"id": "s", "from": ["0 m", "0 m"], "to": ["4 m", "$h"]}],
            "body": [{"id": "b", "mass": "1 kg", "size": ["0.4 m", "0.1 m"], "on": "s", "along": "3 m"}]},
        "solver": {"duration": "0.2 s", "samples": 11},
        "map": {"x": {"parameter": "mu", "from": 0, "to": 1}, "y": {"parameter": "h", "from": "0.1 m", "to": "4 m"}, "steps": 9}});
    let r = ask(api::map, s);
    assert_eq!(r["regions"].as_array().unwrap().len(), 2, "{}", r["regions"]);
    // It slides where the slope is steeper than the friction.
    for b in r["borders"].as_array().unwrap() {
        near(b[1].as_f64().unwrap() / 4.0, b[0].as_f64().unwrap(), 2e-2);
    }
    assert!(r["borders"].as_array().unwrap().len() > 5);
}

#[test]
fn fit_recovers_the_parameters() {
    let p = json!({"stiffness": "12.5 N/m", "damping": "0.35 kg/s", "position": "0.2 m"});
    let run = ask(api::run, json!({"format": 1, "model": "oscillator", "parameters": p, "solver": {"duration": "6 s", "samples": 61}}));
    let column = |n: &str| run["columns"].as_array().unwrap().iter().find(|c| c["name"] == n).unwrap()["values"].clone();
    // A ripple instead of noise, so that the test always gives the same.
    let x: Vec<f64> = column("x").as_array().unwrap().iter().enumerate().map(|(i, v)| v.as_f64().unwrap() + 1e-3 * (7.0 * i as f64).sin()).collect();
    let mut x = json!(x);
    x[7] = Value::Null;
    let s = json!({"format": 1, "model": "oscillator", "parameters": {"position": "0.2 m"},
        "fit": {"data": {"t": column("t"), "x": x},
                "unknowns": [{"parameter": "stiffness", "from": "1 N/m", "to": "100 N/m"}, {"parameter": "damping", "from": "0 kg/s", "to": "3 kg/s"}]}});
    let r = ask(api::fit, s);
    for (i, exact) in [12.5, 0.35].into_iter().enumerate() {
        let p = &r["parameters"][i];
        let (v, e) = (p["value"].as_f64().unwrap(), p["error"].as_f64().unwrap());
        assert!((v - exact).abs() < 4.0 * e && e < 0.02 * exact, "{v} +/- {e}, not {exact}");
    }
    assert!(r["r_squared"].as_f64().unwrap() > 0.999);
}

#[test]
fn lyapunov_exponents() {
    let l = |m: &str, p: Value, end: &str| ask(api::lyapunov, json!({"format": 1, "model": m, "parameters": p, "solver": {"duration": end}}));
    // A damped oscillator forgets its start at the rate c / 2m.
    let r = l("oscillator", json!({"mass": "2 kg", "damping": "0.4 kg/s"}), "300 s");
    near(r["exponent"].as_f64().unwrap(), -0.1, 0.02);
    assert!(r["tenfold_time"].is_null());
    let r = l("double_pendulum", json!({}), "400 s");
    assert!(r["exponent"].as_f64().unwrap() > 0.3 && !r["tenfold_time"].is_null());
    // The driven pendulum of Baker and Gollub, q = 2, drive 1.5, frequency 2/3: 0.16 per unit of time.
    let p = json!({"length": "9.80665 m", "gravity": "9.80665 m/s^2", "damping_rate": "0.5 1/s", "drive": "1.5 rad/s^2", "drive_frequency": "0.6666666666666666 rad/s"});
    let e = l("pendulum", p, "6000 s")["exponent"].as_f64().unwrap();
    assert!(e > 0.08 && e < 0.25, "{e}");
    assert!(api::lyapunov("{\"format\":1,\"model\":\"bouncing_ball\"}").is_err());
}

#[test]
fn stiff_solver() {
    let run = |m: &str, p: Value, method: &str| ask(api::run, json!({"format": 1, "model": m, "parameters": p, "solver": {"method": method}}));
    let heavy = json!({"damping": "1e5 kg/s"});
    let (a, b) = (run("oscillator", heavy.clone(), "radau"), run("oscillator", heavy, "dopri5"));
    assert!(a["checks"]["exact_solution_error"].as_f64().unwrap() < 1e-6);
    assert!(a["solver"]["evaluations"].as_u64().unwrap() * 50 < b["solver"]["evaluations"].as_u64().unwrap());
    // With events and resets.
    let r = run("bouncing_ball", json!({}), "radau");
    assert!(r["checks"]["exact_solution_error"].as_f64().is_none_or(|e| e < 1e-6));
}

#[test]
fn exercises() {
    let s = json!({"format": 1, "model": "projectile", "parameters": {"height": "0 m"},
        "question": {"text": "Bir top {speed} hızla {angle} açıyla atılıyor. Menzil?", "count": 5, "seed": 3,
            "vary": [{"parameter": "speed", "from": "10 m/s", "to": "30 m/s", "step": "2 m/s"}, {"parameter": "angle", "from": "20 deg", "to": "70 deg", "step": "5 deg"}],
            "ask": [{"quantity": "range", "unit": "cm"}]}});
    let r = ask(api::questions, s.clone());
    let list = r["exercises"].as_array().unwrap();
    assert_eq!(list.len(), 5);
    for e in list {
        let n = |i: usize| e["given"][i][1].as_str().unwrap().split(' ').next().unwrap().parse::<f64>().unwrap();
        near(e["answers"][0]["value"].as_f64().unwrap(), 100.0 * n(0).powi(2) * (2.0 * n(1).to_radians()).sin() / G, 1e-7);
        assert!(!e["text"].as_str().unwrap().contains('{'));
    }
    assert_eq!(r, ask(api::questions, s));
}
