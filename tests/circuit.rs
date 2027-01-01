//! Circuits against closed-form solutions.

use physiqz::api;
use serde_json::Value;
use std::f64::consts::{PI, SQRT_2, TAU};

const VT: f64 = 0.025_851_999_786_435_6;

fn run(setup: &str, solver: &str) -> Value {
    attempt(setup, solver).unwrap_or_else(|e| panic!("{e}\n{setup}"))
}

fn attempt(setup: &str, solver: &str) -> Result<Value, String> {
    let r = api::run(&format!("format = 1\nmodel = 'circuit'\n[setup]\n{setup}\n[solver]\n{solver}")).map_err(|e| e.0)?;
    let drift = r["checks"]["conserved"][0]["max_relative_drift"].as_f64().unwrap();
    assert!(drift < 1e-6, "energy is off by {drift}\n{setup}");
    Ok(r)
}

fn column(r: &Value, name: &str) -> Vec<f64> {
    let all = r["columns"].as_array().unwrap();
    let c = all.iter().find(|c| c["name"] == name).unwrap_or_else(|| panic!("no column {name}"));
    c["values"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect()
}

fn last(r: &Value, name: &str) -> f64 {
    *column(r, name).last().unwrap()
}

fn summary(r: &Value, name: &str) -> f64 {
    r["summary"].as_array().unwrap().iter().find(|s| s["name"] == name).unwrap()["value"].as_f64().unwrap()
}

fn close(a: f64, b: f64, tolerance: f64, what: &str) {
    assert!((a - b).abs() <= tolerance * b.abs().max(1e-12), "{what}: {a} instead of {b}");
}

/// Compare a column with a function of time, relative to its greatest value.
fn follows(r: &Value, name: &str, tolerance: f64, f: impl Fn(f64) -> f64) {
    let (t, y) = (column(r, "t"), column(r, name));
    let most = y.iter().fold(0.0f64, |m, y| m.max(y.abs()));
    for (t, y) in t.iter().zip(&y) {
        assert!((y - f(*t)).abs() <= tolerance * most, "{name} at {t}: {y} instead of {}", f(*t));
    }
}

const BATTERY: &str = "battery = [{ id = 'U', plus = 'a', minus = 'ground', voltage = '12 V' }]\n";

#[test]
fn a_capacitor_is_charged() {
    let r = run(
        &format!("{BATTERY}resistor = [{{ id = 'R', from = 'a', to = 'b', resistance = '1 kohm' }}]
        capacitor = [{{ id = 'C', from = 'b', to = 'ground', capacitance = '100 uF', voltage = '-3 V' }}]"),
        "duration = '0.5 s'",
    );
    follows(&r, "C.voltage", 1e-8, |t| 12.0 - 15.0 * (-t / 0.1).exp());
    follows(&r, "R.current", 1e-6, |t| 0.015 * (-t / 0.1).exp());
    let heat = 0.5 * 1e-4 * 15.0 * 15.0 * (1.0 - (-10.0f64).exp());
    close(last(&r, "energy.heat"), heat, 1e-7, "heat");
}

#[test]
fn a_coil_delays_the_current_and_sparks_when_cut_off() {
    let r = run(
        &format!("{BATTERY}switch = [{{ id = 'S', from = 'a', to = 'b', closed = true, at = ['0.2 s'] }}]
        coil = [{{ id = 'L', from = 'b', to = 'ground', inductance = '0.5 H', resistance = '10 ohm' }}]"),
        "duration = '0.4 s'",
    );
    let i = 1.2 * (1.0 - (-0.2f64 * 20.0).exp());
    follows(&r, "L.current", 1e-8, |t| if t <= 0.2 { 1.2 * (1.0 - (-t * 20.0).exp()) } else { 0.0 });
    assert_eq!(r["events"][0]["kind"], "open");
    let spark = r["events"][1]["parts"][0].as_str().unwrap();
    close(spark.trim_end_matches(" J").parse().unwrap(), 0.25 * i * i, 1e-3, "spark");
}

#[test]
fn a_diode_saves_the_coil_from_sparking() {
    let r = run(
        &format!("{BATTERY}switch = [{{ id = 'S', from = 'a', to = 'b', closed = true, at = ['0.3 s'] }}]
        coil = [{{ id = 'L', from = 'b', to = 'ground', inductance = '0.5 H', resistance = '10 ohm' }}]
        diode = [{{ id = 'D', from = 'ground', to = 'b' }}]"),
        "duration = '1 s'",
    );
    assert_eq!(r["events"].as_array().unwrap().len(), 1, "{}", r["events"]);
    let (t, i) = (column(&r, "t"), column(&r, "L.current"));
    let k = t.iter().position(|t| *t > 0.3).unwrap();
    assert!(i[k] > 1.0 && *i.last().unwrap() < 1e-3);
}

#[test]
fn a_damped_circuit_rings() {
    let r = run(
        "capacitor = [{ id = 'C', from = 'a', to = 'ground', capacitance = '1 uF', voltage = '5 V' }]
        coil = [{ id = 'L', from = 'a', to = 'b', inductance = '10 mH' }]
        resistor = [{ id = 'R', from = 'b', to = 'ground', resistance = '20 ohm' }]",
        "duration = '3 ms'",
    );
    let (d, w) = (1000.0, (1e8f64 - 1e6).sqrt());
    follows(&r, "C.voltage", 1e-6, |t| 5.0 * (-d * t).exp() * ((w * t).cos() + d / w * (w * t).sin()));
    follows(&r, "L.current", 1e-6, |t| 5.0 / (w * 0.01) * (-d * t).exp() * (w * t).sin());
}

#[test]
fn alternating_current_meets_an_impedance() {
    let r = run(
        "source = [{ id = 'U', plus = 'a', minus = 'ground', voltage = '325 V', frequency = '50 Hz' }]
        resistor = [{ id = 'R', from = 'a', to = 'b', resistance = '30 ohm' }]
        coil = [{ id = 'L', from = 'b', to = 'c', inductance = '0.2 H' }]
        capacitor = [{ id = 'C', from = 'c', to = 'ground', capacitance = '100 uF' }]",
        "duration = '1 s'\nsamples = 2001",
    );
    let w = TAU * 50.0;
    let x = w * 0.2 - 1.0 / (w * 1e-4);
    let (z, phase) = (30f64.hypot(x), (x / 30.0).atan());
    let (t, i) = (column(&r, "t"), column(&r, "R.current"));
    for k in 1900..2001 {
        assert!((i[k] - 325.0 / z * (w * t[k] - phase).sin()).abs() < 1e-5 * 325.0 / z);
    }
}

#[test]
fn what_is_written_in_hertz_counts_cycles() {
    let with = |f: &str| {
        let r = run(
            &format!("source = [{{ id = 'U', plus = 'a', minus = 'ground', voltage = '1 V', frequency = '{f}' }}]
            resistor = [{{ id = 'R', from = 'a', to = 'ground', resistance = '1 ohm' }}]"),
            "duration = '0.1 s'",
        );
        column(&r, "R.current")
    };
    for (a, b) in with("10 Hz").iter().zip(with("62.83185307179586 rad/s")) {
        assert!((a - b).abs() < 1e-9);
    }
}

#[test]
fn measures_see_what_the_samples_miss() {
    let r = run(
        "source = [{ id = 'U', plus = 'a', minus = 'ground', voltage = '10 V', frequency = '50 Hz' }]
        resistor = [{ id = 'R', from = 'a', to = 'ground', resistance = '5 ohm' }]
        measure = [{ name = 'rms', of = 'R.voltage', at = 'rms' }, { name = 'mean', of = 'R.power', at = 'mean' },
          { name = 'max', of = 'R.current', at = 'max' }, { name = 'min', of = 'R.current', at = 'min' }]",
        "duration = '0.2 s'\nsamples = 2",
    );
    close(summary(&r, "rms"), 10.0 / SQRT_2, 1e-6, "rms");
    close(summary(&r, "mean"), 10.0, 1e-6, "mean power");
    close(summary(&r, "max"), 2.0, 1e-5, "max");
    close(summary(&r, "min"), -2.0, 1e-5, "min");
}

#[test]
fn capacitors_share_their_charge() {
    let r = run(
        "capacitor = [{ id = 'A', from = 'a', to = 'ground', capacitance = '2 uF', voltage = '9 V' },
          { id = 'B', from = 'b', to = 'ground', capacitance = '1 uF' }]
        switch = [{ id = 'S', from = 'a', to = 'b', at = ['0.5 s'] }]",
        "duration = '1 s'",
    );
    close(last(&r, "A.voltage"), 6.0, 1e-9, "voltage");
    close(last(&r, "B.voltage"), 6.0, 1e-9, "voltage");
    close(last(&r, "energy.heat"), 81e-6 - 54e-6, 1e-6, "heat of the spark");
}

#[test]
fn a_square_wave_charges_and_discharges() {
    let r = run(
        "source = [{ id = 'U', plus = 'a', minus = 'ground', voltage = '1 V', frequency = '10 Hz', shape = 'square' }]
        resistor = [{ id = 'R', from = 'a', to = 'b', resistance = '1 kohm' }]
        capacitor = [{ id = 'C', from = 'b', to = 'ground', capacitance = '20 uF' }]",
        "duration = '0.3 s'\nsamples = 301",
    );
    let f = |t: f64| {
        let (mut v, mut up, mut left) = (0.0, 1.0, t);
        while left > 0.05 + 1e-12 {
            v = up + (v - up) * (-0.05f64 / 0.02).exp();
            up = -up;
            left -= 0.05;
        }
        up + (v - up) * (-left / 0.02f64).exp()
    };
    follows(&r, "C.voltage", 1e-7, f);
}

#[test]
fn triangles_and_ramps_have_the_right_size() {
    for (shape, rms) in [("triangle", 1.0 / 3f64.sqrt()), ("sawtooth", 1.0 / 3f64.sqrt()), ("square", 1.0)] {
        let r = run(
            &format!("source = [{{ id = 'U', plus = 'a', minus = 'ground', voltage = '1 V', frequency = '7 Hz', shape = '{shape}' }}]
            resistor = [{{ id = 'R', from = 'a', to = 'ground', resistance = '1 ohm' }}]
            measure = [{{ name = 'rms', of = 'R.voltage', at = 'rms' }}, {{ name = 'mean', of = 'R.voltage', at = 'mean' }}]"),
            "duration = '1 s'",
        );
        close(summary(&r, "rms"), rms, 1e-6, shape);
        assert!(summary(&r, "mean").abs() < 1e-7, "{shape}");
    }
}

#[test]
fn a_bridge_of_resistors() {
    // Wheatstone, unbalanced: compared with the solution of the three node equations by hand.
    let r = run(
        "battery = [{ id = 'U', plus = 'a', minus = 'ground', voltage = '10 V' }]
        resistor = [{ id = 'R1', from = 'a', to = 'b', resistance = '1 ohm' }, { id = 'R2', from = 'b', to = 'ground', resistance = '2 ohm' },
          { id = 'R3', from = 'a', to = 'c', resistance = '3 ohm' }, { id = 'R4', from = 'c', to = 'ground', resistance = '4 ohm' },
          { id = 'R5', from = 'b', to = 'c', resistance = '5 ohm' }]",
        "duration = '1 s'",
    );
    // b (1 + 1/2 + 1/5) - c/5 = 10; c (1/3 + 1/4 + 1/5) - b/5 = 10/3
    let (p, q, s) = (1.7, 0.2, 1.0 / 3.0 + 0.25 + 0.2);
    let d = p * s - q * q;
    close(last(&r, "b.voltage"), (10.0 * s + q * 10.0 / 3.0) / d, 1e-12, "b");
    close(last(&r, "c.voltage"), (p * 10.0 / 3.0 + q * 10.0) / d, 1e-12, "c");
}

#[test]
fn a_tap_divides_the_voltage_even_at_its_ends() {
    for at in [0.0, 0.3, 1.0] {
        let r = run(
            &format!("{BATTERY}potentiometer = [{{ id = 'P', from = 'a', to = 'ground', tap = 't', resistance = '100 ohm', position = {at} }}]
            voltmeter = [{{ id = 'V', from = 't', to = 'ground' }}]"),
            "duration = '1 s'",
        );
        assert!((last(&r, "V.voltage") - 12.0 * (1.0 - at)).abs() < 1e-9, "{at}");
    }
}

#[test]
fn a_diode_follows_shockley() {
    let r = run(
        "battery = [{ id = 'U', plus = 'a', minus = 'ground', voltage = '5 V' }]
        resistor = [{ id = 'R', from = 'a', to = 'b', resistance = '220 ohm' }]
        diode = [{ id = 'D', from = 'b', to = 'ground', voltage = '2 V', current = '20 mA', ideality = 2 }]",
        "duration = '1 ms'",
    );
    let (v, i) = (last(&r, "D.voltage"), last(&r, "D.current"));
    let s = 0.02 / ((1.0 / VT).exp() - 1.0);
    close(i, s * ((v / (2.0 * VT)).exp() - 1.0), 1e-6, "current");
    close(i, (5.0 - v) / 220.0, 1e-9, "loop");
}

#[test]
fn a_zener_diode_holds_its_voltage() {
    let at = |u: f64| {
        let r = run(
            &format!("battery = [{{ id = 'U', plus = 'a', minus = 'ground', voltage = '{u} V' }}]
            resistor = [{{ id = 'R', from = 'a', to = 'b', resistance = '100 ohm' }}]
            diode = [{{ id = 'D', from = 'ground', to = 'b', breakdown = '5.1 V' }}]"),
            "duration = '1 ms'",
        );
        last(&r, "b.voltage")
    };
    assert!((at(9.0) - 5.1).abs() < 0.2 && (at(15.0) - at(9.0)).abs() < 0.05);
    close(at(3.0), 3.0, 1e-3, "below its voltage it blocks");
}

#[test]
fn a_rectifier_smooths() {
    let r = run(
        "source = [{ id = 'U', plus = 'a', minus = 'b', voltage = '17 V', frequency = '50 Hz' }]
        diode = [{ id = 'D1', from = 'a', to = 'p', current = '1 A', voltage = '0.9 V' }, { id = 'D2', from = 'b', to = 'p', current = '1 A', voltage = '0.9 V' },
          { id = 'D3', from = 'ground', to = 'a', current = '1 A', voltage = '0.9 V' }, { id = 'D4', from = 'ground', to = 'b', current = '1 A', voltage = '0.9 V' }]
        capacitor = [{ id = 'C', from = 'p', to = 'ground', capacitance = '2.2 mF' }]
        resistor = [{ id = 'R', from = 'p', to = 'ground', resistance = '100 ohm' }]",
        "duration = '0.2 s'\nrtol = 1e-7",
    );
    let v = column(&r, "p.voltage");
    let (low, high) = v[150..].iter().fold((99.0f64, 0.0f64), |m, v| (m.0.min(*v), m.1.max(*v)));
    assert!(high < 16.0 && low > 14.0, "{low} {high}");
}

#[test]
fn a_transistor_amplifies() {
    for (kind, u) in [("npn", 12.0), ("pnp", -12.0)] {
        let r = run(
            &format!("battery = [{{ id = 'U', plus = 'a', minus = 'ground', voltage = '{u} V' }}]
            resistor = [{{ id = 'RB', from = 'a', to = 'b', resistance = '1 Mohm' }}, {{ id = 'RC', from = 'a', to = 'c', resistance = '1 kohm' }}]
            transistor = [{{ id = 'T', base = 'b', collector = 'c', emitter = 'ground', kind = '{kind}', gain = 200 }}]"),
            "duration = '1 ms'",
        );
        let (c, b) = (last(&r, "T.current"), last(&r, "T.base.current"));
        close(c / b, 200.0, 1e-3, "gain");
        assert_eq!(c > 0.0, kind == "npn");
        assert!((b.abs() - 11.35e-6).abs() < 0.1e-6, "{b}");
    }
}

#[test]
fn a_mosfet_switches_a_lamp() {
    let r = run(
        &format!("{BATTERY}lamp = [{{ id = 'H', from = 'a', to = 'd', voltage = '12 V', power = '6 W' }}]
        source = [{{ id = 'G', plus = 'g', minus = 'ground', voltage = '5 V', offset = '5 V', frequency = '1 Hz', shape = 'square' }}]
        mosfet = [{{ id = 'M', gate = 'g', drain = 'd', source = 'ground', steepness = '10 A/V^2' }}]"),
        "duration = '1 s'\nsamples = 101",
    );
    let (i, k) = (column(&r, "H.current"), column(&r, "H.temperature"));
    close(i[49], 0.5, 5e-3, "on");
    assert!(i[0] > 5.0, "a cold filament takes more: {}", i[0]);
    assert!(i[99].abs() < 1e-8 && k[49] > 2650.0 && k[99] < 1500.0);
}

#[test]
fn a_lamp_has_its_rated_power() {
    let r = run(&format!("{BATTERY}lamp = [{{ id = 'H', from = 'a', to = 'ground', voltage = '12 V', power = '21 W' }}]"), "duration = '2 s'");
    close(last(&r, "H.power"), 21.0, 1e-7, "power");
    close(last(&r, "H.temperature"), 2700.0, 1e-7, "temperature");
}

#[test]
fn an_amplifier_inverts_adds_and_limits() {
    let circuit = |u: f64| {
        let r = run(
            &format!("battery = [{{ id = 'U', plus = 'in', minus = 'ground', voltage = '{u} V' }}]
            resistor = [{{ id = 'R1', from = 'in', to = 'n', resistance = '1 kohm' }}, {{ id = 'R2', from = 'n', to = 'out', resistance = '10 kohm' }}]
            amplifier = [{{ id = 'A', plus = 'ground', minus = 'n', out = 'out' }}]"),
            "duration = '10 ms'",
        );
        last(&r, "out.voltage")
    };
    close(circuit(0.5), -5.0, 2e-4, "ten times");
    close(circuit(3.0), -12.0, 1e-6, "limit");
}

#[test]
fn a_transformer_changes_the_voltage() {
    let r = run(
        "source = [{ id = 'U', plus = 'a', minus = 'ground', voltage = '325 V', frequency = '50 Hz', phase = '90 deg' }]
        transformer = [{ id = 'T', primary = ['a', 'ground'], secondary = ['s', 'z'], ratio = 0.05, coupling = 1 }]
        resistor = [{ id = 'R', from = 's', to = 'z', resistance = '8 ohm' }]
        measure = [{ name = 'u', of = 'R.voltage', at = 'max' }, { name = 'i', of = 'T.secondary.current', at = 'max' }]",
        "duration = '0.1 s'",
    );
    close(summary(&r, "u"), 16.25, 1e-5, "secondary voltage");
    close(summary(&r, "i"), 16.25 / 8.0, 1e-5, "secondary current");
    follows(&r, "R.voltage", 1e-6, |t| 16.25 * (TAU * 50.0 * t).cos());
}

#[test]
fn a_fuse_blows_in_time() {
    let r = run(
        &format!("{BATTERY}fuse = [{{ id = 'F', from = 'a', to = 'b', current = '2 A', response = '0.1 s' }}]
        resistor = [{{ id = 'R', from = 'b', to = 'ground', resistance = '3 ohm' }}]"),
        "duration = '1 s'",
    );
    assert_eq!(r["events"][0]["kind"], "blow");
    close(r["events"][0]["t"].as_f64().unwrap(), 0.1 * (4.0f64 / 3.0).ln(), 1e-7, "time");
    assert_eq!(last(&r, "R.current"), 0.0);
}

#[test]
fn a_motor_runs_up_to_its_speed() {
    let r = run(
        &format!("{BATTERY}motor = [{{ id = 'M', from = 'a', to = 'ground', resistance = '2 ohm', constant = '0.05 V s/rad', inertia = '1e-4 kg m^2', damping = '1e-5 N m s/rad' }}]"),
        "duration = '0.3 s'",
    );
    let (k, rr, b, j) = (0.05, 2.0, 1e-5, 1e-4);
    let rate = (b + k * k / rr) / j;
    follows(&r, "M.omega", 1e-7, |t| 12.0 * k / rr / (j * rate) * (1.0 - (-rate * t).exp()));
}

#[test]
fn a_loaded_motor_starts_stays_and_never_turns_backwards() {
    let with = |load: &str| {
        run(
            &format!("{BATTERY}motor = [{{ id = 'M', from = 'a', to = 'ground', resistance = '2 ohm', inductance = '1 mH', constant = '0.05 V s/rad', inertia = '1e-4 kg m^2', load = '{load}' }}]"),
            "duration = '3 s'",
        )
    };
    close(last(&with("0.1 N m"), "M.omega"), (12.0 - 2.0 * 2.0) / 0.05, 1e-6, "speed");
    let stuck = with("0.5 N m");
    assert!(last(&stuck, "M.omega").abs() < 0.01);
    close(last(&stuck, "M.current"), 6.0, 1e-3, "current at rest");
}

#[test]
fn an_ideal_circuit_rings_for_long() {
    let r = run(
        "capacitor = [{ id = 'C', from = 'a', to = 'ground', capacitance = '1 uF', voltage = '5 V' }]
        coil = [{ id = 'L', from = 'a', to = 'ground', inductance = '1 mH' }]",
        "duration = '20 ms'",
    );
    follows(&r, "C.voltage", 1e-4, |t| 5.0 * (t / 1e-9f64.sqrt()).cos());
}

#[test]
fn a_circuit_may_start_settled() {
    let r = run(
        &format!("start = 'steady'\n{BATTERY}resistor = [{{ id = 'R', from = 'a', to = 'b', resistance = '4 ohm' }}]
        coil = [{{ id = 'L', from = 'b', to = 'c', inductance = '1 H', resistance = '2 ohm' }}]
        capacitor = [{{ id = 'C', from = 'b', to = 'ground', capacitance = '1 mF' }}]
        lamp = [{{ id = 'H', from = 'c', to = 'ground', voltage = '6 V', power = '6 W' }}]"),
        "duration = '1 s'",
    );
    follows(&r, "H.current", 1e-8, |_| 1.0);
    follows(&r, "C.voltage", 1e-8, |_| 8.0);
}

#[test]
fn circuits_without_common_ground() {
    // Two loops that touch nowhere, and one that a switch cuts off.
    let r = run(
        "battery = [{ id = 'U', plus = 'a', minus = 'b', voltage = '4 V' }, { id = 'V', plus = 'c', minus = 'd', voltage = '6 V' }]
        resistor = [{ id = 'R', from = 'a', to = 'b', resistance = '2 ohm' }, { id = 'Q', from = 'c', to = 'e', resistance = '2 ohm' }]
        switch = [{ id = 'S', from = 'e', to = 'd', closed = true, at = ['0.5 s'] }]",
        "duration = '1 s'",
    );
    close(last(&r, "R.current"), 2.0, 1e-12, "first loop");
    close(column(&r, "Q.current")[50], 3.0, 1e-12, "second loop");
    assert!(last(&r, "Q.current").abs() < 1e-12);
    close(last(&r, "S.voltage"), 6.0, 1e-9, "across the open switch");
}

#[test]
fn a_run_can_end_at_a_level() {
    let r = run(
        &format!("{BATTERY}resistor = [{{ id = 'R', from = 'a', to = 'b', resistance = '1 kohm' }}]
        capacitor = [{{ id = 'C', from = 'b', to = 'ground', capacitance = '1 mF' }}]
        stop = [{{ when = 'C.voltage', above = '6 V' }}]"),
        "duration = '10 s'",
    );
    close(last(&r, "t"), 2f64.ln(), 1e-8, "time");
    close(last(&r, "C.voltage"), 6.0, 1e-8, "voltage");
}

#[test]
fn an_oscillator_of_transistors_blinks() {
    // Astable multivibrator: each half takes about ln 2 R C.
    let r = run(
        "battery = [{ id = 'U', plus = 'p', minus = 'ground', voltage = '9 V' }]
        resistor = [{ id = 'R1', from = 'p', to = 'c1', resistance = '1 kohm' }, { id = 'R2', from = 'p', to = 'b2', resistance = '47 kohm' },
          { id = 'R3', from = 'p', to = 'b1', resistance = '47 kohm' }, { id = 'R4', from = 'p', to = 'c2', resistance = '1 kohm' }]
        capacitor = [{ id = 'C1', from = 'c1', to = 'b2', capacitance = '10 uF', voltage = '1 V' }, { id = 'C2', from = 'c2', to = 'b1', capacitance = '10 uF' }]
        transistor = [{ id = 'T1', base = 'b1', collector = 'c1', emitter = 'ground' }, { id = 'T2', base = 'b2', collector = 'c2', emitter = 'ground' }]",
        "duration = '5 s'\nsamples = 2001\nrtol = 1e-7",
    );
    let v = column(&r, "c1.voltage");
    let rises = v.windows(2).filter(|w| w[0] < 4.5 && w[1] >= 4.5).count() as f64;
    let expected = 5.0 / (2.0 * 2f64.ln() * 0.47);
    assert!((rises - expected).abs() < 1.5, "{rises} instead of {expected}");
}

#[test]
fn a_trigger_of_an_amplifier_oscillates() {
    let r = run(
        "amplifier = [{ id = 'A', plus = 'p', minus = 'n', out = 'o', limit = '10 V' }]
        resistor = [{ id = 'R1', from = 'o', to = 'p', resistance = '10 kohm' }, { id = 'R2', from = 'p', to = 'ground', resistance = '10 kohm' },
          { id = 'R', from = 'o', to = 'n', resistance = '10 kohm' }]
        capacitor = [{ id = 'C', from = 'n', to = 'ground', capacitance = '1 uF', voltage = '0.1 V' }]",
        "duration = '0.2 s'\nsamples = 2001\nrtol = 1e-7",
    );
    let v = column(&r, "o.voltage");
    let rises = v.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f64;
    let expected = 0.2 / (2.0 * 0.01 * 3f64.ln());
    assert!((rises - expected).abs() < 1.5, "{rises} instead of {expected}");
}

#[test]
fn mistakes_are_explained() {
    let wrong = |setup: &str, word: &str| {
        let e = attempt(setup, "duration = '1 s'").unwrap_err();
        assert!(e.contains(word), "{e}");
    };
    wrong("battery = [{ id = 'U', plus = 'a', minus = 'a', voltage = '4 V' }]", "short-circuited");
    wrong(&format!("{BATTERY}switch = [{{ id = 'S', from = 'a', to = 'ground', closed = true }}]"), "short-circuited");
    wrong("current_source = [{ id = 'I', from = 'a', to = 'ground', current = '1 A' }]", "no way");
    wrong(&format!("{BATTERY}resistor = [{{ id = 'U', from = 'a', to = 'ground', resistance = '1 ohm' }}]"), "twice");
    wrong(&format!("{BATTERY}resistor = [{{ id = 'R', from = 'a', to = 'ground', resistance = '1 V' }}]"), "dimension");
    wrong(&format!("{BATTERY}measure = [{{ name = 'x', of = 'U.curent', at = 'max' }}]"), "U.current");
    wrong("", "no parts");
    // A short circuit that comes later is found as well.
    wrong(&format!("{BATTERY}switch = [{{ id = 'S', from = 'a', to = 'ground', at = ['0.5 s'] }}]"), "t = 0.5");
}

#[test]
fn circuits_can_be_studied() {
    let text = "format = 1\nmodel = 'circuit.lumped'\n[parameters]\nR = '100 ohm'\n[setup]
        battery = [{ id = 'U', plus = 'a', minus = 'ground', voltage = '10 V', resistance = '50 ohm' }]
        resistor = [{ id = 'L', from = 'a', to = 'ground', resistance = '$R' }]
        measure = [{ name = 'power', of = 'L.power', at = 'end' }]
        [optimum]\nquantity = 'power'\ngoal = 'maximize'\nunknowns = [{ parameter = 'R', from = '1 ohm', to = '1 kohm' }]\n[solver]\nduration = '1 ms'\nsamples = 2";
    let r = api::optimize(text).unwrap_or_else(|e| panic!("{e}"));
    let text = r.to_string();
    let _ = PI;
    assert!(text.contains("49.9") || text.contains("50.0"), "{text}");
}
