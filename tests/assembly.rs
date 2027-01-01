//! The assembly core against textbook results and against the independent single models.
#![cfg(all(feature = "assembly", feature = "mechanics"))]

use physiqz::api;
use serde_json::Value;

const G: f64 = 9.80665;

fn near(what: &str, a: f64, b: f64, tolerance: f64) {
    assert!((a - b).abs() <= tolerance * b.abs().max(1e-3), "{what}: {a} is not {b}");
}

fn setup(body: &str) -> Value {
    let text = format!("format = 1\nmodel = \"assembly.planar\"\n{body}");
    let r = api::run(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    for c in r["checks"]["conserved"].as_array().unwrap() {
        let drift = c["max_relative_drift"].as_f64().unwrap();
        assert!(drift < 1e-6, "energy account off by {drift}\n{text}");
    }
    r
}

fn refuse(body: &str) -> String {
    api::run(&format!("format = 1\nmodel = \"assembly.planar\"\n{body}")).expect_err("must be refused").to_string()
}

fn column(r: &Value, name: &str) -> Vec<f64> {
    let all = r["columns"].as_array().unwrap();
    let c = all.iter().find(|c| c["name"] == name).unwrap_or_else(|| panic!("no column {name}"));
    c["values"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()
}

fn last(r: &Value, name: &str) -> f64 {
    *column(r, name).last().unwrap()
}

fn mid(r: &Value, name: &str) -> f64 {
    let c = column(r, name);
    c[c.len() / 2]
}

fn kinds(r: &Value) -> Vec<String> {
    r["events"].as_array().unwrap().iter().map(|e| e["kind"].as_str().unwrap().into()).collect()
}

#[test]
fn block_on_slope_with_hanging_weight() {
    let r = api::run(&api::template("setup").unwrap()).unwrap();
    let a = G * (3.0 - 3.0 * (0.5 + 0.2 * 0.75f64.sqrt())) / 6.0;
    near("time", last(&r, "t"), (1.6 / a).sqrt(), 1e-4);
    near("tension", mid(&r, "rope.tension"), 3.0 * (G - a), 1e-4);
    assert_eq!(kinds(&r).last().unwrap(), "stop");
}

#[test]
fn atwood_with_a_massive_pulley() {
    // The rope sticks to the pulley: two ropes wound on it.
    let r = setup(
        r#"[setup]
        body = [
          { id = "pulley", mass = "4 kg", radius = "0.5 m", position = ["0 m", "0 m"] },
          { id = "a", mass = "3 kg", position = ["-0.5 m", "-2 m"] },
          { id = "b", mass = "1 kg", position = ["0.5 m", "-2 m"] },
        ]
        hinge = [{ id = "axle", bodies = ["pulley"], at = ["0 m", "0 m"] }]
        rope = [
          { id = "left", from = { wound_on = "pulley", winds = "clockwise" }, to = "a" },
          { id = "right", from = { wound_on = "pulley", winds = "counterclockwise" }, to = "b" },
        ]
        [solver]
        duration = "0.5 s""#,
    );
    let a = 2.0 * G / (3.0 + 1.0 + 2.0);
    near("a", last(&r, "a.vy"), -a * 0.5, 1e-6);
    near("b", last(&r, "b.vy"), a * 0.5, 1e-6);
    near("left", mid(&r, "left.tension"), 3.0 * (G - a), 1e-6);
    near("right", mid(&r, "right.tension"), G + a, 1e-6);
    near("axle", mid(&r, "axle.force"), 4.0 * G + 3.0 * (G - a) + G + a, 1e-6);
}

#[test]
fn movable_pulley() {
    let r = setup(
        r#"[setup]
        body = [
          { id = "load", mass = "3 kg", position = ["1 m", "-2 m"] },
          { id = "weight", mass = "2 kg", position = ["3 m", "-1 m"] },
        ]
        rope = [{ id = "rope", from = ["1 m", "0 m"], over = ["load", ["1 m", "0 m"], ["3 m", "0 m"]], to = "weight" }]
        [solver]
        duration = "0.5 s""#,
    );
    // The weight moves twice as far: 2 kg balances 4 kg.
    let a = (4.0 - 3.0) * G / (3.0 + 4.0 * 2.0);
    near("load", last(&r, "load.vy"), a * 0.5, 1e-6);
    near("tension", mid(&r, "rope.tension"), 3.0 * (G + a) / 2.0, 1e-6);
}

fn disc_on_slope(friction: f64, angle: f64) -> Value {
    setup(&format!(
        r#"[setup]
        friction = {friction}
        surface = [{{ id = "slope", from = ["0 m", "0 m"], to = ["{} m", "{} m"] }}]
        body = [{{ id = "disc", mass = "2 kg", radius = "0.2 m", on = "slope", along = "15 m" }}]
        [solver]
        duration = "1 s""#,
        20.0 * angle.cos(),
        20.0 * angle.sin()
    ))
}

#[test]
fn disc_rolls_or_slides_down_a_slope() {
    let angle: f64 = 0.5;
    let speed = |r: &Value| last(r, "disc.vx").hypot(last(r, "disc.vy"));
    // Rolling needs a friction of tan(angle) / 3 = 0.182.
    let r = disc_on_slope(0.19, angle);
    near("rolling", speed(&r), 2.0 / 3.0 * G * angle.sin(), 1e-6);
    near("friction", mid(&r, "disc|slope.friction").abs(), 2.0 * G * angle.sin() / 3.0, 1e-6);
    near("no heat", last(&r, "energy.heat"), 0.0, 1e-6);
    let r = disc_on_slope(0.1, angle);
    near("sliding", speed(&r), G * (angle.sin() - 0.1 * angle.cos()), 1e-6);
    near("spin", last(&r, "disc.omega").abs(), 2.0 * 0.1 * G * angle.cos() / 0.2, 1e-6);
}

#[test]
fn sliding_disc_begins_to_roll() {
    let r = setup(
        r#"[setup]
        friction = 0.2
        surface = [{ id = "floor", from = ["0 m", "0 m"], to = ["50 m", "0 m"] }]
        body = [{ id = "ball", mass = "1 kg", radius = "0.1 m", on = "floor", along = "1 m", velocity = ["6 m/s", "0 m/s"] }]
        [solver]
        duration = "3 s""#,
    );
    near("speed", last(&r, "ball.vx"), 4.0, 1e-6);
    near("time", r["events"][0]["t"].as_f64().unwrap(), 6.0 / (3.0 * 0.2 * G), 1e-6);
    assert_eq!(kinds(&r), ["hold"]);
    near("heat", last(&r, "energy.heat"), 6.0, 1e-6);
}

#[test]
fn friction_holds_up_to_its_limit() {
    let push = |force: f64| {
        setup(&format!(
            r#"[setup]
            static_friction = 0.5
            kinetic_friction = 0.3
            surface = [{{ id = "floor", from = ["-50 m", "0 m"], to = ["50 m", "0 m"] }}]
            body = [{{ id = "box", mass = "2 kg", size = ["1 m", "0.2 m"], on = "floor", along = "50 m" }}]
            force = [{{ id = "push", on = "box", force = ["{force} N", "0 N"] }}]
            [solver]
            duration = "1 s""#
        ))
    };
    near("held", last(&push(0.5 * 2.0 * G - 0.01), "box.x"), 0.0, 1e-9);
    let f = 0.5 * 2.0 * G + 0.01;
    near("slides", last(&push(f), "box.vx"), f / 2.0 - 0.3 * G, 1e-6);
}

#[test]
fn tall_box_tips_and_a_low_one_slides() {
    let on = |height: f64| {
        let angle: f64 = 0.5;
        setup(&format!(
            r#"[setup]
            friction = 0.4
            surface = [{{ id = "slope", from = ["0 m", "0 m"], to = ["{} m", "{} m"] }}]
            body = [{{ id = "box", mass = "1 kg", size = ["0.2 m", "{height} m"], on = "slope", along = "15 m" }}]
            [solver]
            duration = "0.3 s""#,
            20.0 * angle.cos(),
            20.0 * angle.sin()
        ))
    };
    // tan(0.5) = 0.546 lets both slide; the pull of friction tips a box taller than 0.2 m / 0.4.
    near("low", last(&on(0.45), "box.angle"), 0.5, 1e-6);
    assert!((last(&on(0.6), "box.angle") - 0.5).abs() > 0.05);
}

#[test]
fn block_on_a_sliding_board() {
    let r = setup(
        r#"[setup]
        surface = [{ id = "floor", from = ["-50 m", "0 m"], to = ["50 m", "0 m"] }]
        body = [
          { id = "board", mass = "4 kg", size = ["3 m", "0.1 m"], position = ["0 m", "0.05 m"] },
          { id = "block", mass = "1 kg", size = ["0.2 m", "0.2 m"], position = ["-1 m", "0.2 m"], velocity = ["2 m/s", "0 m/s"] },
        ]
        contact = [{ between = ["block", "board"], friction = 0.3 }]
        [solver]
        duration = "2 s""#,
    );
    near("together", last(&r, "block.vx"), 0.4, 1e-6);
    near("together", last(&r, "board.vx"), 0.4, 1e-6);
    near("slip", last(&r, "block.x") - last(&r, "board.x") + 1.0, 2.0 * 2.0 * 0.8 / (2.0 * 0.3 * G), 1e-6);
}

#[test]
fn elastic_collision_of_discs() {
    let r = setup(
        r#"[setup]
        gravity = "0 m/s^2"
        restitution = 1.0
        body = [
          { id = "a", mass = "1 kg", radius = "0.1 m", position = ["0 m", "0 m"], velocity = ["3 m/s", "0 m/s"] },
          { id = "b", mass = "2 kg", radius = "0.1 m", position = ["1 m", "0.12 m"] },
        ]
        [solver]
        duration = "1 s""#,
    );
    // Contact normal: sin = 0.12 / 0.2.
    let (s, c) = (0.6, 0.8);
    let along = 3.0 * c;
    let (na, nb) = (-along / 3.0, 2.0 * along / 3.0);
    near("a.vx", last(&r, "a.vx"), na * c + 3.0 * s * s, 1e-6);
    near("a.vy", last(&r, "a.vy"), na * s - 3.0 * s * c, 1e-6);
    near("b.vx", last(&r, "b.vx"), nb * c, 1e-6);
    near("b.vy", last(&r, "b.vy"), nb * s, 1e-6);
    assert_eq!(kinds(&r), ["hit"]);
}

#[test]
fn newtons_cradle_needs_gaps() {
    let r = setup(
        r#"[setup]
        gravity = "0 m/s^2"
        restitution = 1.0
        body = [
          { id = "a", mass = "1 kg", radius = "0.1 m", position = ["0 m", "0 m"], velocity = ["1 m/s", "0 m/s"] },
          { id = "b", mass = "1 kg", radius = "0.1 m", position = ["0.5 m", "0 m"] },
          { id = "c", mass = "1 kg", radius = "0.1 m", position = ["0.701 m", "0 m"] },
        ]
        [solver]
        duration = "1 s""#,
    );
    near("a", last(&r, "a.vx"), 0.0, 1e-9);
    near("b", last(&r, "b.vx"), 0.0, 1e-9);
    near("c", last(&r, "c.vx"), 1.0, 1e-9);
}

#[test]
fn gears_and_belts() {
    let with = |kind: &str| {
        setup(&format!(
            r#"[setup]
            gravity = "0 m/s^2"
            body = [
              {{ id = "small", mass = "1 kg", radius = "0.1 m", position = ["0 m", "0 m"] }},
              {{ id = "large", mass = "8 kg", radius = "0.3 m", position = ["0.4 m", "0 m"] }},
            ]
            hinge = [
              {{ id = "p", bodies = ["small"], at = ["0 m", "0 m"] }},
              {{ id = "q", bodies = ["large"], at = ["0.4 m", "0 m"] }},
            ]
            contact = [{{ between = ["small", "large"], ignore = true }}]
            {kind} = [{{ id = "drive", bodies = ["small", "large"] }}]
            motor = [{{ id = "m", bodies = ["small"], torque = "0.2 N m" }}]
            [solver]
            duration = "1 s""#
        ))
    };
    let a = 0.2 / (0.005 + 0.36 / 9.0);
    let r = with("gear");
    near("small", last(&r, "small.omega"), a, 1e-6);
    near("large", last(&r, "large.omega"), -a / 3.0, 1e-6);
    near("belt", last(&with("belt"), "large.omega"), a / 3.0, 1e-6);
}

#[test]
fn driven_crank_and_slider() {
    let r = setup(
        r#"[setup]
        body = [
          { id = "crank", mass = "1 kg", length = "0.2 m", position = ["0.1 m", "0 m"] },
          { id = "piston", mass = "2 kg", position = ["0.7 m", "0 m"] },
        ]
        hinge = [{ id = "axle", bodies = ["crank"], at = ["0 m", "0 m"] }]
        rod = [{ id = "link", from = { body = "crank", at = ["0.1 m", "0 m"] }, to = "piston" }]
        slider = [{ id = "bore", body = "piston", direction = "0 deg" }]
        motor = [{ id = "motor", bodies = ["crank"], speed = "10 rad/s" }]
        contact = [{ between = ["piston", "crank"], ignore = true }]
        [solver]
        duration = "1 s""#,
    );
    let phi: f64 = 10.0;
    let x = 0.2 * phi.cos() + (0.25 - (0.2 * phi.sin()).powi(2)).sqrt();
    near("piston", last(&r, "piston.x"), x, 1e-7);
}

#[test]
fn four_bar_linkage_keeps_its_energy() {
    let r = setup(
        r#"[setup]
        body = [
          { id = "a", mass = "1 kg", length = "0.5 m", position = ["0 m", "0.25 m"], angle = "90 deg" },
          { id = "b", mass = "2 kg", length = "1 m", position = ["0.5 m", "0.5 m"], angular_velocity = "1 rad/s" },
          { id = "c", mass = "1 kg", length = "0.5 m", position = ["1 m", "0.25 m"], angle = "90 deg" },
        ]
        hinge = [
          { id = "p", bodies = ["a"], at = ["0 m", "0 m"] },
          { id = "q", bodies = ["a", "b"], at = ["0 m", "0.5 m"] },
          { id = "r", bodies = ["b", "c"], at = ["1 m", "0.5 m"] },
          { id = "s", bodies = ["c"], at = ["1 m", "0 m"] },
        ]
        force = [{ id = "kick", on = "b", force = ["1 N", "0 N"] }]
        contact = [{ between = ["a", "c"], ignore = true }]
        [solver]
        duration = "0.5 s""#,
    );
    // A parallelogram: the coupler does not turn.
    near("coupler", last(&r, "b.angle"), 0.0, 1e-7);
    assert!(!r["warnings"].as_array().unwrap().is_empty());
}

#[test]
fn rope_goes_slack_tightens_and_breaks() {
    let r = setup(
        r#"[setup]
        body = [{ id = "stone", mass = "1 kg", position = ["0 m", "-0.5 m"] }]
        rope = [{ id = "rope", from = ["0 m", "0 m"], to = "stone", length = "1 m" }]
        [solver]
        duration = "1 s""#,
    );
    assert_eq!(kinds(&r), ["tighten"]);
    near("heat", last(&r, "energy.heat"), G * 0.5, 1e-6);
    near("tension", last(&r, "rope.tension"), G, 1e-6);
    // Swinging down from the side, the tension grows to three weights.
    let r = setup(
        r#"[setup]
        body = [{ id = "stone", mass = "1 kg", position = ["1 m", "0 m"] }]
        rope = [{ id = "rope", from = ["0 m", "0 m"], to = "stone", strength = "20 N" }]
        [solver]
        duration = "0.8 s""#,
    );
    assert_eq!(kinds(&r), ["break"]);
    let t = column(&r, "t");
    let i = t.iter().rposition(|t| *t < r["events"][0]["t"].as_f64().unwrap()).unwrap();
    // Height at which 3 m g cos = 20 N.
    assert!(column(&r, "stone.y")[i] > -20.0 / (3.0 * G) && column(&r, "stone.y")[i + 1] < -20.0 / (3.0 * G));
}

#[test]
fn nonsense_is_refused() {
    let apart = r#"[setup]
        body = [{ id = "a", mass = "1 kg", radius = "1 m", position = ["0 m", "0 m"] },
                { id = "b", mass = "1 kg", radius = "1 m", position = ["1 m", "0 m"] }]"#;
    assert!(refuse(apart).contains("overlap"));
    let body = r#"[setup]
        body = [{ id = "a", mass = "1 kg", position = ["0 m", "1 m"] }]"#;
    for (more, says) in [
        (r#"rod = [{ id = "r", from = "a", to = "c" }]"#, "no body 'c'"),
        (r#"rope = [{ id = "r", from = "a", to = ["0 m", "0 m"], length = "0.5 m" }]"#, "has to reach"),
        (r#"spring = [{ id = "r", from = "a", to = ["0 m", "0 m"], stiffness = "3 kg" }]"#, "dimension"),
        (r#"spring = [{ id = "a", from = "a", to = ["0 m", "0 m"] }]"#, "used twice"),
        (r#"stop = [{ when = "a.z", below = 0 }]"#, "no quantity"),
        (r#"sprong = []"#, "sprong"),
        (r#"gravity = "$g""#, "not a parameter"),
    ] {
        let e = refuse(&format!("{body}\n{more}"));
        assert!(e.contains(says), "{e}");
    }
    assert!(refuse("[setup]").contains("no body"));
    assert!(refuse("").contains("[setup]"));
}

/// Wherever two cores can solve the same problem they must agree.
#[test]
fn overlapping_cores_agree() {
    let checks = physiqz::validate().unwrap();
    let overlaps: Vec<_> = checks.iter().filter(|c| c.model == "assembly.planar").collect();
    assert!(overlaps.len() >= 7);
    for c in overlaps {
        assert!(c.passed, "{}: {} differs by {}", c.case, c.against, c.error);
    }
}

/// A weight pulled up to its pulley ends the run there; beyond it the straight piece of rope
/// would have no length and no direction.
#[test]
fn rope_pulled_in_up_to_its_pulley() {
    let r = setup(
        r#"
        [setup]
        [[setup.body]]
        id = "light"
        mass = "1 kg"
        position = ["0 m", "-1 m"]
        [[setup.body]]
        id = "heavy"
        mass = "3 kg"
        position = ["1 m", "-1 m"]
        [[setup.rope]]
        id = "rope"
        from = "light"
        to = "heavy"
        over = [["0 m", "0 m"], ["1 m", "0 m"]]
        "#,
    );
    assert_eq!(kinds(&r), ["jam"]);
    let y = last(&r, "light.y");
    assert!(y < 0.0 && y > -4e-3, "{y}");
    near("time", last(&r, "t"), (2.0 * (1.0 + y) / (9.80665 / 2.0)).sqrt(), 1e-9);
}
