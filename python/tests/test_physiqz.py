"""The Python package, and the engine against an independent integrator (SciPy)."""

import math
import subprocess
import sys

import numpy as np
import pytest
from scipy.integrate import solve_ivp

import physiqz


def reference(f, y0, t):
    s = solve_ivp(f, (0, t[-1]), y0, method="DOP853", t_eval=t, rtol=1e-12, atol=1e-13)
    assert s.success
    return s.y


def test_projectile_with_drag_and_wind():
    r = physiqz.run("projectile", speed="40 m/s", drag_coefficient=0.35, wind="-5 m/s").to_numpy()
    k = 1.225 * 0.35 * 0.0042 / (2 * 0.145)

    def f(_, y):
        ux, uy = y[2] + 5, y[3]
        u = math.hypot(ux, uy)
        return [y[2], y[3], -k * u * ux, -9.80665 - k * u * uy]

    a = math.radians(45)
    y = reference(f, [0, 0, 40 * math.cos(a), 40 * math.sin(a)], r["t"])
    for i, name in enumerate(("x", "y", "vx", "vy")):
        assert np.abs(r[name] - y[i]).max() < 1e-6


def test_damped_driven_pendulum():
    r = physiqz.run("pendulum", damping_rate="0.3 1/s", drive="1.5 rad/s^2").to_numpy()
    y = reference(
        lambda t, y: [y[1], -9.80665 * math.sin(y[0]) - 0.3 * y[1] + 1.5 * math.cos(2 * t)],
        [math.pi / 3, 0], r["t"])
    assert np.abs(r["theta"] - y[0]).max() < 1e-6


def test_double_pendulum_from_the_lagrangian():
    # Solve the 2x2 mass matrix instead of using the expanded accelerations of the engine.
    m1, m2, l1, l2, g = 2.0, 1.0, 1.0, 0.7, 9.80665
    r = physiqz.run({"model": "double_pendulum", "solver": {"duration": "5 s"}},
                    mass_1="2 kg", length_2="0.7 m").to_numpy()

    def f(_, y):
        a, b, u, v = y
        c, s = math.cos(a - b), math.sin(a - b)
        m = [[(m1 + m2) * l1, m2 * l2 * c], [l1 * c, l2]]
        q = [-m2 * l2 * v * v * s - (m1 + m2) * g * math.sin(a), l1 * u * u * s - g * math.sin(b)]
        return [u, v, *np.linalg.solve(m, q)]

    y = reference(f, [math.radians(120), math.radians(-10), 0, 0], r["t"])
    assert np.abs(r["theta1"] - y[0]).max() < 1e-5
    assert np.abs(r["theta2"] - y[1]).max() < 1e-5


def test_rigid_body_orientation():
    r = physiqz.run("rigid_body").to_numpy()
    i = np.array([1.0, 2.0, 3.0])

    def f(_, y):
        w, m = y[:3], y[3:].reshape(3, 3)
        spin = np.array([[0, -w[2], w[1]], [w[2], 0, -w[0]], [-w[1], w[0], 0]])
        return np.concatenate([np.cross(i * w, w) / i, (m @ spin).ravel()])

    y = reference(f, [0.01, 5, 0.01, *np.eye(3).ravel()], r["t"])
    assert np.abs(r["w2"] - y[1]).max() < 1e-4
    q0, q1, q2, q3 = (r[k] for k in ("q0", "q1", "q2", "q3"))
    assert np.abs(q0**2 + q1**2 - q2**2 - q3**2 - y[3]).max() < 1e-4
    assert np.abs(2 * (q1 * q2 + q0 * q3) - y[6]).max() < 1e-4


def test_sources_and_result(tmp_path):
    path = tmp_path / "a.toml"
    path.write_text(physiqz.template("projectile"), encoding="utf-8")
    by_path, by_text = physiqz.run(path), physiqz.run(path.read_text(encoding="utf-8"))
    by_name = physiqz.run("projectile")
    assert by_path.columns == by_text.columns == by_name.columns
    assert by_path.units["vx"] == "m/s"
    assert by_path.to_pandas().shape == (201, 6)
    # The scenario inside a result repeats it exactly.
    assert physiqz.run(by_path.scenario).columns == by_path.columns


def test_sweep_and_uncertainty():
    s = physiqz.sweep("projectile", over="angle", start="5 deg", stop="85 deg", steps=81)
    best = int(np.argmax(s["range"]))
    assert math.degrees(s["angle"][best]) == pytest.approx(45)
    u = physiqz.uncertainty("projectile", samples=20000, seed=7, speed="20 +/- 0.1 m/s")
    # range = v^2 / g, so sigma = 2 v sigma_v / g
    assert u["range"]["std_dev"] == pytest.approx(2 * 20 * 0.1 / 9.80665, rel=0.03)


def test_errors():
    with pytest.raises(ValueError, match="expected m s\\^-1"):
        physiqz.run("projectile", speed="20 kg")
    with pytest.raises(ValueError, match="did you mean 'pendulum'"):
        physiqz.run("pendulm")


def test_constants_convert_validate():
    assert physiqz.constants()["c"]["value"] == 299792458
    assert physiqz.convert("90 km/h", "m/s") == pytest.approx(25)
    assert all(c["passed"] for c in physiqz.validate())


def test_setup_from_python():
    setup = {
        "body": [
            {"id": "a", "mass": "3 kg", "position": ["0 m", "0 m"]},
            {"id": "b", "mass": "$m", "position": ["1 m", "0 m"]},
        ],
        "rope": [{"id": "rope", "from": "a", "to": "b", "over": [["0 m", "2 m"], ["1 m", "2 m"]]}],
    }
    source = {"model": "assembly.planar", "parameters": {"m": "1 kg"}, "setup": setup,
              "solver": {"duration": "0.5 s"}}
    assert physiqz.run(source)["b.vy"][-1] == pytest.approx(9.80665 / 2 * 0.5)
    assert physiqz.run(source, m="3 kg")["b.vy"][-1] == pytest.approx(0, abs=1e-12)
    assert "[setup]" in physiqz.template("setup")
    assert {c["id"] for c in physiqz.cores()} == {"assembly", "circuit", "mechanics", "problems"}
    assert any(q["name"] == "tension" for q in physiqz.quantities())


def test_studies():
    angles = physiqz.solve("projectile", {"angle": ("0 deg", "90 deg")}, {"range": "30 m"}, speed="20 m/s", height="0 m")
    exact = math.asin(30 * 9.80665 / 400) / 2
    assert [a["angle"] for a in angles] == pytest.approx([exact, math.pi / 2 - exact])
    best = physiqz.optimize("projectile", {"angle": ("0 deg", "90 deg")}, maximize="range", speed="20 m/s", height="0 m")
    assert best["angle"] == pytest.approx(math.pi / 4, abs=1e-4)
    r = physiqz.run("oscillator", stiffness="12 N/m")
    f = physiqz.fit("oscillator", {"t": r["t"], "x": r["x"]}, {"stiffness": ("1 N/m", "90 N/m")})
    assert f["parameters"][0]["value"] == pytest.approx(12)
    m = physiqz.state_map("incline", ("angle", "1 deg", "60 deg"), ("static_friction", 0.3, 1), steps=7)
    assert len(m["cells"]) == 49
    assert physiqz.lyapunov("double_pendulum")["exponent"] > 0
    assert "[parameters]" in physiqz.to_toml("pendulum", angle="30 deg")
    quiz = {"vary": [{"parameter": "speed", "from": "5 m/s", "to": "9 m/s", "step": "1 m/s"}],
            "ask": [{"quantity": "range"}], "count": 3}
    assert len(physiqz.questions({"model": "projectile", "question": quiz})["exercises"]) == 3


def test_textbook_problems():
    given = {"v0": "20 m/s", "theta0": "30 deg"}
    p = physiqz.problem("projectile", given, "range")
    exact = 400 * math.sin(math.radians(60)) / 9.80665
    assert p["solutions"][0]["answers"][0]["value"] == pytest.approx(exact)
    assert p["solutions"][0]["steps"][0]["formula"]["latex"]
    assert physiqz.problem(given={"lam": "300 nm", "phi_w": "2.46 eV"}, find="K_m")["topics"][0]["id"] == "photoelectric"
    assert physiqz.problem(equations=["F = m*a"], given={"m": 2, "a": 3}, find="F")["solutions"][0]["answers"][0]["si"] == 6
    assert r"\frac" in physiqz.worked("lens", {"fo": "10 cm", "po": "30 cm"}, "qi", form="latex", language="tr")
    c = physiqz.curve("projectile", given, "range", "theta0", 0, 90, 91)
    assert max(c["points"], key=lambda q: q[1][0] if q[1] else 0)[0] == pytest.approx(45)
    assert len(physiqz.topics()) > 300 and physiqz.topic("lens")["equations"]
    assert physiqz.practice("lens", 3) == physiqz.practice("lens", 3)
    with pytest.raises(ValueError, match="one of these would do"):
        physiqz.problem("projectile", {"v0": "3 m/s"}, "range")


def test_command_line():
    p = subprocess.run([sys.executable, "-m", "physiqz", "--version"], capture_output=True, text=True)
    assert p.stdout.strip() == f"physiqz {physiqz.__version__}"
    assert subprocess.run([sys.executable, "-m", "physiqz", "run", "nothing"]).returncode == 1
