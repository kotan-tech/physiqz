//! The collection of topics and its solver.

use physiqz::problems::data::{check_units, collection, dims};
use physiqz::problems::report::{render, Form, Language};
use physiqz::problems::{practice, solve, topic, topics, vary};
use serde_json::{json, Value};

fn ask(topic: &str, given: &[(&str, &str)], find: &str) -> Result<Value, String> {
    let given: serde_json::Map<String, Value> = given.iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
    solve(&json!({"topic": topic, "given": given, "find": find}).to_string()).map_err(|e| e.0)
}

fn answers(v: &Value) -> Vec<f64> {
    v["solutions"].as_array().unwrap().iter().map(|s| s["answers"][0]["si"].as_f64().unwrap()).collect()
}

fn near(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance * a.abs().max(b.abs()).max(1e-300)
}

#[test]
fn every_equation_has_the_same_units_on_both_sides() {
    let c = collection();
    let mut bad = Vec::new();
    for t in &c.topics {
        for v in t.variables() {
            if !c.vars.contains_key(&v) {
                bad.push(format!("{}: unknown quantity {v}", t.id));
            }
        }
        for e in &t.equations {
            if let Err(e) = check_units(e, &|n| c.vars.get(n).map(|v| dims(&v.scale))) {
                bad.push(format!("{}: {e}", t.id));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn topics_are_unique_and_have_examples() {
    let c = collection();
    let mut seen = std::collections::HashSet::new();
    for t in &c.topics {
        assert!(seen.insert(&t.id), "{} twice", t.id);
        assert!(!t.examples.is_empty(), "{} has no example", t.id);
        assert!(!t.tr.is_empty() && !t.en.is_empty());
    }
}

/// The answers of the examples were worked out independently of the solver.
#[test]
fn every_example_has_its_answer() {
    let c = collection();
    let mut bad = Vec::new();
    for t in &c.topics {
        for (given, (find, answer)) in &t.examples {
            let g: Vec<(&str, &str)> = given.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
            let want = match c.vars[find].read(answer) {
                Ok(x) => x,
                Err(e) => {
                    bad.push(format!("{}: {e}", t.id));
                    continue;
                }
            };
            match ask(&t.id, &g, find) {
                Err(e) => bad.push(format!("{}: {e}", t.id)),
                Ok(v) => {
                    if !v["conflicts"].as_array().unwrap().is_empty() {
                        bad.push(format!("{}: contradicts itself: {}", t.id, v["conflicts"]));
                    }
                    if !answers(&v).iter().any(|x| near(*x, want, 2e-4)) {
                        bad.push(format!("{}: {find} = {:?}, not {want} ({answer})", t.id, answers(&v)));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} wrong\n{}", bad.len(), bad.join("\n"));
}

/// Give the answer and take one of the givens away: the solver must find it again.
#[test]
fn every_problem_can_be_turned_round() {
    let c = collection();
    let (mut bad, mut n, mut free) = (Vec::new(), 0, 0);
    for t in &c.topics {
        for (given, (find, _)) in &t.examples {
            let g: Vec<(&str, &str)> = given.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
            let Ok(v) = ask(&t.id, &g, find) else { continue };
            for s in v["solutions"].as_array().unwrap() {
                let x = s["answers"][0]["value"].as_f64().unwrap();
                if x == 0.0 {
                    continue; // any factor of a product that is zero
                }
                let text = format!("{x:?} {}", c.vars[find].unit);
                for (k, _) in given.iter().filter(|(k, _)| c.vars[k].usual.is_none()) {
                    // Only givens on which the answer rests. Forces in balance say nothing of the charge.
                    if v["unused"].as_array().unwrap().iter().any(|u| u == k) || (t.id == "three_charges" && k == "q3") {
                        continue;
                    }
                    let mut h: Vec<(&str, &str)> = g.iter().copied().filter(|(a, _)| a != k).collect();
                    h.push((find, &text));
                    let want = c.vars[k].read(&given.iter().find(|(a, _)| a == k).unwrap().1).unwrap();
                    n += 1;
                    match ask(&t.id, &h, k) {
                        Ok(back) if answers(&back).iter().any(|y| near(*y, want, 1e-5) || (*y - want).abs() < 1e-6 * c.vars[k].scale.factor) => {}
                        Ok(back) => bad.push(format!("{}: {k} from {find}={text}: {:?}, not {want}", t.id, answers(&back))),
                        Err(e) if e.contains("drops out") || e.contains("not enough") => free += 1,
                        Err(e) => bad.push(format!("{}: {k} from {find}={text}: {e}", t.id)),
                    }
                }
            }
        }
    }
    println!("{n} turned round, {free} of them without an answer");
    assert!(free < n / 30, "{free} drop out");
    assert!(bad.is_empty(), "{} of {n}\n{}", bad.len(), bad.join("\n"));
}

/// Too little is given in every topic: no answer may come out of rounding errors.
#[test]
fn nothing_is_made_up() {
    let c = collection();
    let (mut n, mut answered) = (0, Vec::new());
    for t in &c.topics {
        for (given, (find, _)) in &t.examples {
            for (k, _) in given.iter().filter(|(k, _)| c.vars[k].usual.is_none()) {
                let g: Vec<(&str, &str)> = given.iter().filter(|(a, _)| a != k).map(|(a, b)| (a.as_str(), b.as_str())).collect();
                n += 1;
                if let Ok(v) = ask(&t.id, &g, find) {
                    // Right only if the missing one drops out or is not needed.
                    let all: Vec<(&str, &str)> = given.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
                    let whole = answers(&ask(&t.id, &all, find).unwrap());
                    if !answers(&v).iter().all(|x| whole.iter().any(|y| near(*x, *y, 1e-6))) {
                        answered.push(format!("{}: {find} without {k}: {:?}, not {whole:?}", t.id, answers(&v)));
                    }
                }
            }
        }
    }
    println!("{n} problems with a gap");
    assert!(answered.is_empty(), "{}", answered.join("\n"));
}

/// Problems of the usual kinds; the answers were calculated separately from the formulas by hand.
/// Angles in rad, energies of particles in eV or MeV, everything else in SI units.
#[rustfmt::skip]
const BANK: &[(&str, &str, &str, f64)] = &[
    ("", "v0=72 km/h; v=0 m/s; t=5 s", "a", -4.0),
    ("acceleration", "v0=10 m/s; v=30 m/s; a=2.5 m/s^2", "x", 160.0),
    ("free_fall", "t_up=1.5 s", "h_max", 11.03248125),
    ("projectile", "h_max=5 m; theta0=40 deg", "range", 23.8350718518842),
    ("projectile", "range=40 m; t=3 s", "v0", 19.853491941681263),
    ("projectile_height", "v0=12 m/s; theta0=35 deg; H=15 m; h=0 m", "x", 25.424579588360025),
    ("incline", "theta=25 deg; mu_k=0.15; v0=0 m/s; d=6 m", "v", 5.808228185122881),
    ("atwood", "m1=5 kg; m2=3 kg", "Ft", 36.7749375),
    ("slope_pulley", "m1=4 kg; m2=5 kg; theta=30 deg; mu_k=0", "a", 3.268883333333333),
    ("banked", "speed=20 m/s; r=80 m", "theta", 0.47150295643494905),
    ("flat_curve", "mu_s=0.6; r=50 m", "v_max", 17.152244751052265),
    ("spring_launch", "k=500 N/m; dx=0.1 m; m=0.05 kg", "v0", 10.0),
    ("ballistic", "m1=10 g; m2=2 kg; h=12 cm", "v1i", 308.3628252497372),
    ("elastic", "m1=2 kg; m2=1 kg; v1i=3 m/s; v2i=-3 m/s", "v1f", -1.0),
    ("atwood_mass", "m1=2 kg; m2=3 kg; M=4 kg; r=0.1 m", "a", -1.40095),
    ("rolling", "beta_I=0.5; theta=20 deg", "a", 2.236047892363113),
    ("orbit", "M=5.972e24 kg; Tp=86164 s", "r", 42163743.56774351),
    ("kepler", "r_near=8.8e10 m; r_far=5.25e12 m; M=1.989e30 kg", "Tp", 2377839163.2378206),
    ("floating", "rho_o=917 kg/m^3; rho_f=1030 kg/m^3", "frac", 0.8902912621359224),
    ("shm", "m=0.5 kg; k=200 N/m; v_max=2 m/s", "A", 0.1),
    ("pendulum", "Tp=2 s", "L", 0.9936213855661317),
    ("pendulum", "L=0.248 m; Tp=0.99868 s", "g", 9.816546143349084),
    ("doppler", "f_s=500 Hz; f_o=460 Hz; v_o=0 m/s", "v_src", -29.82608695652172),
    ("sound_level", "level=85; r=5 m", "P", 0.09934588265796102),
    ("closed_pipe", "f=256 Hz; n_h=1", "L", 0.3349609375),
    ("mixing", "m1=0.2 kg; c1=900 J/(kg K); T1=100 °C; m2=0.5 kg; c2=4186 J/(kg K); T2=20 °C", "Tf", 299.48523977122744),
    ("gas_change", "pr1=100 kPa; V1=2 L; T1=27 °C; pr2=150 kPa; T2=127 °C", "V2", 0.0017775556666111392),
    ("engine", "T_h=600 K; T_c=300 K; Q_h=1000 J", "eff_C", 0.5),
    ("coulomb", "q1=2 uC; q2=3 uC; F_e=1.5 N", "r", 0.18960539851175126),
    ("three_charges", "q1=4 uC; q2=1 uC; q3=1 uC; d=0.3 m; F_e=0 N", "r1", 0.2),
    ("accelerate", "q=1.602176634e-19 C; m=9.1093837139e-31 kg; speed=1e7 m/s", "dV_e", 284.2815055652597),
    ("plates", "kap=1; area=100 cm^2; gap=2 mm; dV_e=50 V", "q", 2.2135469547e-09),
    ("battery", "emf=9 V; r_in=1 ohm; P_out=8 W", "Re_", 8.0),
    ("battery", "emf=9 V; r_in=1 ohm; P_out=8 W", "Re_", 0.125),
    ("mixed", "R1=4 ohm; R2=6 ohm; R3=12 ohm; dV_e=24 V", "Ie1", 3.0),
    ("rc_charge", "Re_=10 kohm; C=100 uF; emf=5 V; q=0.3 mC", "t", 0.9162907318741551),
    ("cyclotron", "q=1.602176634e-19 C; m=1.67262192595e-27 kg; B=0.5 T; r=0.3 m", "K", 1.7265355473038577e-13),
    ("faraday", "Nt=50; area=0.02 m^2; dB=0.3 T; t=0.1 s; theta1=60 deg; Re_=5 ohm", "Ie", 0.3),
    ("rlc", "Re_=30 ohm; XL=80 ohm; XC=40 ohm; V_rms=100 V", "P", 120.0),
    ("rlc", "Re_=30 ohm; XL=80 ohm; XC=40 ohm", "phz", 0.9272952180016122),
    ("transformer", "Vd1=240 V; Vd2=12 V; Ie2=5 A", "Ie1", 0.25),
    ("snell", "n1=1; n2=1.33; th2=30 deg", "th1", 0.727493818001415),
    ("lens", "po=20 cm; qi=-60 cm", "fo", 0.30000000000000004),
    ("two_lenses", "fo1=10 cm; fo2=20 cm; d=20 cm; po1=30 cm", "mag", -0.6666666666666666),
    ("double_slit", "d_s=0.2 mm; Ls=1 m; dy=2.5 mm", "lam", 5e-07),
    ("grating", "lines=5000 1/cm; lam=550 nm; order=2", "theta", 0.5823642378687435),
    ("dilation", "t_l=5 s; t_p=3 s", "speed", 239833966.4),
    ("relativistic_energy", "m=9.1093837139e-31 kg; K_r=0.511 MeV", "speed", 259627973.3460914),
    ("photoelectric", "lam=400 nm; V_stop=0.9 V", "phi_w", 2.199604960830007),
    ("compton", "lam1=0.1 nm; th_s=90 deg", "lam2", 1.0242631023538032e-10),
    ("well", "m=9.1093837139e-31 kg; L=1 nm; nq1=1; nq2=2", "lam", 1.0990625303316477e-06),
    ("spectrum", "Zq=1; nq1=1; lam=121.5 nm", "nq2", 2.0000561360116595),
    ("decay", "Act0=800 Bq; Act=100 Bq; t=30 d", "T_half", 864000.0),
    ("binding", "Zq=2; Nn=2; Ma=4.002603 u", "Eb", 28.29589943879688),
];

#[test]
fn usual_problems() {
    let mut bad = Vec::new();
    for (id, given, find, want) in BANK {
        let given: Vec<(&str, &str)> = given.split("; ").filter_map(|g| g.split_once('=')).collect();
        match ask(id, &given, find) {
            Err(e) => bad.push(format!("{id} {find}: {e}")),
            Ok(v) => {
                let fits = v["solutions"].as_array().unwrap().iter().any(|s| {
                    let a = &s["answers"][0];
                    near(a["si"].as_f64().unwrap(), *want, 2e-5) || near(a["value"].as_f64().unwrap(), *want, 2e-5)
                });
                if !fits {
                    bad.push(format!("{id} {find}: {:?}, not {want}", answers(&v)));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn practice_in_every_topic() {
    for t in &collection().topics {
        for seed in 1..4 {
            let p = practice(&t.id, seed).unwrap_or_else(|e| panic!("{}: {e}", t.id));
            assert_eq!(p, practice(&t.id, seed).unwrap(), "{}", t.id);
            // What is printed as the exercise gives the printed answer.
            let again = solve(&json!({"topic": t.id, "given": p["given"], "find": p["find"]}).to_string()).unwrap();
            assert_eq!(again["solutions"], p["solution"]["solutions"], "{}", t.id);
            for form in [Form::Text, Form::Markdown, Form::Latex] {
                let whole = render(&p["solution"], form, Language::Tr, true);
                let short = render(&p["solution"], form, Language::En, false);
                assert!(whole.len() > short.len() && !whole.contains("null"), "{}: {whole}", t.id);
            }
        }
    }
}

#[test]
fn finds_a_topic_and_uses_own_equations() {
    let v = ask("", &[("lam", "300 nm"), ("phi_w", "2.46 eV")], "K_m").unwrap();
    assert_eq!(v["topics"][0]["id"], "photoelectric");
    let own = json!({"equations": ["F = m*a", "P = F*reach/t"], "given": {"m": "2 kg", "a": 3, "P": "12 W", "t": "2 s"}, "find": "reach"});
    let v = solve(&own.to_string()).unwrap();
    assert_eq!(v["solutions"][0]["answers"][0]["text"], "4 m");
    let v = ask("incline+work", &[("theta", "30 deg"), ("m", "2 kg"), ("mu_k", "0"), ("d", "3 m"), ("v0", "0 m/s")], "v").unwrap();
    assert!(near(answers(&v)[0], (2.0 * 9.80665 * 1.5f64).sqrt(), 1e-9));
    assert!(topics("yay").as_array().unwrap().len() > 3);
    assert_eq!(topic("lens").unwrap()["equations"][0]["text"], "1/fo = 1/po + 1/qi");
}

#[test]
fn says_what_is_wrong() {
    let wrong = |t: &str, g: &[(&str, &str)], f: &str, part: &str| {
        let e = ask(t, g, f).expect_err(part);
        assert!(e.contains(part), "{e}");
    };
    wrong("projectle", &[], "t", "did you mean 'projectile'");
    wrong("projectile", &[("v0", "3 kg")], "t", "needs a unit like m/s");
    wrong("projectile", &[("v0", "3 m/s")], "t", "one of these would do");
    wrong("projectile", &[("q", "3 C")], "t", "is not a quantity");
    wrong("static_slope", &[("mu_s", "-1")], "theta", "cannot be negative");
    wrong("projectile", &[("v0", "3 m/s")], "v0", "given and asked");
    wrong("free_fall", &[("v0", "1 m/s"), ("h", "10 m")], "t", "no solution");
    let own = json!({"equations": ["F = m*v"], "given": {"m": "2 kg", "v": "3 m/s"}, "find": "F"});
    assert!(solve(&own.to_string()).unwrap_err().0.contains("different units"));
    // Contradicting givens are told.
    let v = ask("uniform", &[("x", "10 m"), ("v", "5 m/s"), ("t", "3 s")], "x");
    assert!(v.is_err());
    let v = ask("acceleration", &[("v0", "0 m/s"), ("a", "2 m/s^2"), ("t", "3 s"), ("x", "50 m")], "v").unwrap();
    assert!(!v["conflicts"].as_array().unwrap().is_empty());
}

#[test]
fn curves() {
    let text = json!({"topic": "projectile", "given": {"v0": "20 m/s", "theta0": "30 deg"}, "find": "range"}).to_string();
    let v = vary(&text, "theta0", 0.0, 90.0, 91).unwrap();
    let points = v["points"].as_array().unwrap();
    assert_eq!(points.len(), 91);
    assert!(near(points[45][1][0].as_f64().unwrap(), 400.0 / 9.80665, 1e-9));
    assert_eq!(v["y"]["unit"], "m");
    assert!(vary(&text, "range", 0.0, 1.0, 9).is_err());
}
