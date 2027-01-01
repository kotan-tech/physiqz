"""Throws random piles of bodies at the assembly core and reports what goes wrong.

    cargo build --release
    python3 tools/random_setups.py target/release/pqz 0 1200
"""

import collections
import json
import pathlib
import random
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor


def scenario(seed):
    r = random.Random(seed)
    n = r.randint(1, 5)
    friction, bounce = r.choice([0, .1, .3, .6, 1]), r.choice([0, 0, .3, .7, 1])
    a = r.choice([0, 0, .2, .5])
    s = f"format=1\nmodel='assembly.planar'\n[setup]\nfriction={friction}\nrestitution={bounce}\n"
    s += f"surface=[{{id='floor',from=['-30 m','{-30 * a} m'],to=['30 m','{30 * a} m']}},"
    s += f"{{id='wall',from=['30 m','50 m'],to=['30 m','{30 * a} m']}}]\nbody=[\n"
    y = 1
    for i in range(n):
        y += r.uniform(1.3, 2)
        kind = r.choice(["box", "disc", "rod", "point", "box"])
        shape = {
            "box": f"size=['{r.uniform(.3, 1.2)} m','{r.uniform(.3, .9)} m'],",
            "disc": f"radius='{r.uniform(.2, .5)} m',",
            "rod": f"length='{r.uniform(.5, 1)} m',",
            "point": "",
        }[kind]
        turn = "" if kind == "point" else (
            f"angle='{r.choice([0, 0, r.uniform(-3, 3)])} rad',"
            f"angular_velocity='{r.choice([0, r.uniform(-5, 5)])} rad/s',")
        s += (f"{{id='b{i}',mass='{r.uniform(.5, 5)} kg',{shape}{turn}"
              f"position=['{r.uniform(-.3, .3)} m','{y} m'],velocity=['{r.uniform(-2, 2)} m/s','0 m/s']}},\n")
    s += "]\n"
    if n > 1 and r.random() < .4:
        s += "rope=[{id='rope',from='b0',to='b1',length='3 m'}]\n"
    if n > 2 and r.random() < .4:
        s += "spring=[{id='sp',from='b1',to='b2',stiffness='40 N/m',damping='0.5 kg/s'}]\n"
    return s + "[solver]\nduration='4 s'\n", a


def judge(program, folder, seed):
    text, slope = scenario(seed)
    file = pathlib.Path(folder, f"{seed}.toml")
    file.write_text(text)
    try:
        p = subprocess.run([program, "run", file, "--json"], capture_output=True, text=True, timeout=60)
    except subprocess.TimeoutExpired:
        return "longer than a minute"
    if p.returncode:
        return re.sub(r"[\d.]+", "#", p.stderr.strip())[:110]
    result = json.loads(p.stdout)
    c = {c["name"]: c["values"] for c in result["columns"]}
    heat = c["energy.heat"]
    if any(b < a - 1e-6 * max(1, a) for a, b in zip(heat, heat[1:])):
        return "heat falls"
    if result["checks"]["conserved"][0]["max_relative_drift"] > 1e-5:
        return "energy account off"
    for name in c:
        if name.startswith("b") and name.endswith(".x"):
            if any(y - slope * x < -1e-6 for x, y in zip(c[name], c[name[:-1] + "y"]) if abs(x) < 29):
                return "a body sinks into the floor"
    return "ok"


def main():
    program, start, stop = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
    seen = collections.defaultdict(list)
    with tempfile.TemporaryDirectory() as folder, ThreadPoolExecutor() as pool:
        seeds = range(start, stop)
        for seed, verdict in zip(seeds, pool.map(lambda s: judge(program, folder, s), seeds)):
            seen[verdict].append(seed)
    for verdict, seeds in sorted(seen.items(), key=lambda x: -len(x[1])):
        print(len(seeds), verdict, "" if verdict == "ok" else seeds[:10])


if __name__ == "__main__":
    main()
