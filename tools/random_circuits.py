"""Throws random circuits at the circuit core and reports what goes wrong.

    python3 tools/random_circuits.py target/release/pqz 0 1000
"""
import json
import pathlib
import random
import subprocess
import sys
import tempfile
import time


def circuit(seed):
    r = random.Random(seed)
    nodes = ["ground", "a", "b", "c", "d", "e"][: r.randint(2, 6)]
    parts = {}

    def add(kind, /, **f):
        n = sum(map(len, parts.values()))
        parts.setdefault(kind, []).append({"id": f"{kind[0].upper()}{n}", **f})

    def two():
        return r.sample(nodes, 2)

    def log(a, b):
        return 10 ** r.uniform(a, b)

    p, m = two()
    if r.random() < 0.5:
        add("battery", plus=p, minus=m, voltage=f"{r.uniform(1, 24):.3g} V", resistance=f"{log(-2, 1):.3g} ohm")
    else:
        add("source", plus=p, minus=m, voltage=f"{log(0, 2):.3g} V", frequency=f"{log(0, 2):.3g} Hz", resistance=f"{log(-2, 1):.3g} ohm",
            shape=r.choice(["sine", "sine", "square", "triangle", "sawtooth"]))
    for _ in range(r.randint(1, 9)):
        a, b = two()
        k = r.choice("RRRCCLDDSHMTFAQ")
        if k == "R":
            add("resistor", **{"from": a, "to": b}, resistance=f"{log(0, 5):.3g} ohm")
        elif k == "C":
            add("capacitor", **{"from": a, "to": b}, capacitance=f"{log(-8, -3):.3g} F", voltage=f"{r.choice([0, r.uniform(-9, 9)]):.3g} V")
        elif k == "L":
            add("coil", **{"from": a, "to": b}, inductance=f"{log(-4, 0):.3g} H", resistance=f"{r.choice([0, 1, 10])} ohm")
        elif k == "D":
            add("diode", **{"from": a, "to": b}, voltage=f"{r.choice([0.7, 0.7, 2.0])} V", **({"breakdown": "5.1 V"} if r.random() < 0.3 else {}))
        elif k == "S":
            add("switch", **{"from": a, "to": b}, closed=r.random() < 0.5, at=[f"{r.uniform(0.01, 0.2):.3g} s" for _ in range(r.randint(0, 3))])
        elif k == "H":
            add("lamp", **{"from": a, "to": b}, voltage="12 V", power=f"{log(-1, 1.5):.3g} W")
        elif k == "M":
            add("motor", **{"from": a, "to": b}, resistance="2 ohm", constant="0.05 V s/rad", inertia="1e-4 kg m^2", load=f"{r.choice([0, 0.02, 0.3])} N m")
        elif k == "F":
            add("fuse", **{"from": a, "to": b}, current=f"{log(-2, 1):.3g} A", resistance="0.01 ohm", response="20 ms")
        elif k in "TQA" and len(nodes) > 2:
            x, y, z = r.sample(nodes, 3)
            if k == "T":
                add("transistor", base=x, collector=y, emitter=z, kind=r.choice(["npn", "pnp"]))
            elif k == "Q":
                add("mosfet", gate=x, drain=y, source=z, kind=r.choice(["n", "p"]))
            elif "ground" != z:
                add("amplifier", plus=x, minus=y, out=z)
    return {"format": 1, "model": "circuit", "setup": parts, "solver": {"duration": "0.2 s", "rtol": 1e-7}}


def main():
    program, first, last = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
    good = shorted = 0
    times = []
    file = pathlib.Path(tempfile.mkdtemp()) / "circuit.json"
    for seed in range(first, last):
        begin = time.time()
        file.write_text(json.dumps(circuit(seed)))
        try:
            p = subprocess.run([program, "run", str(file), "--json"], capture_output=True, text=True, timeout=60)
        except subprocess.TimeoutExpired:
            print(seed, "takes more than 60 s")
            continue
        times.append((time.time() - begin, seed))
        if p.returncode:
            if "no single solution" in p.stderr:
                shorted += 1
            else:
                print(seed, p.stderr.strip()[:200])
            continue
        drift = json.loads(p.stdout)["checks"]["conserved"][0]["max_relative_drift"]
        if drift > 1e-4:
            print(seed, f"energy off by {drift:.1e}")
        else:
            good += 1
    times.sort()
    print(f"{good} good, {shorted} without a single solution, of {last - first}; median {times[len(times) // 2][0]:.3f} s, slowest {times[-1]}")


if __name__ == "__main__":
    main()
