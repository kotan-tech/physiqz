# physiqz

A physics simulation engine for teaching and research. The core is written in Rust; you use it from
the command line, from Python, from JavaScript, or as a Rust library.

*[Türkçe](#türkçe)*

- **Units are checked.** `speed = "20 kg"` is an error, `"72 km/h"` is not.
- **Every run is checked.** Results come with their difference from the exact solution, where one
  exists, and with the drift of conserved quantities.
- **Every run can be repeated.** One scenario file holds the whole experiment, and every result
  carries its scenario and the version that produced it.

This version covers classical mechanics. Waves, optics, electromagnetism, thermodynamics, fluids,
relativity, quantum physics, astronomy and cosmology are planned.

## Install

```bash
pip install physiqz      # command line and Python
cargo install physiqz    # command line only
npm install physiqz      # JavaScript, in Node.js and browsers
npm install -g physiqz   # command line only
```

## Command line

`pqz` is short for `physiqz`.

```bash
pqz models                                   # list the models
pqz models pendulum                          # equations, parameters, assumptions, references
pqz run pendulum --set angle="90 deg"        # simulate
pqz new projectile -o throw.toml             # write a scenario file to edit
pqz run throw.toml -o throw.csv              # save the data (.csv or .json)
pqz sweep pendulum --over angle --from "1 deg" --to "170 deg" --steps 30
pqz uncertainty pendulum --set length="0.752 +/- 0.001 m"
pqz validate                                 # check every model
pqz constants
pqz convert "90 km/h" m/s
```

```text
$ pqz run pendulum --set angle="90 deg"
Plane pendulum at any amplitude  (mechanics.pendulum)

  small_angle_period  2.0064093  s    period in the limit of small swings
  exact_period        2.3682463  s    period from the elliptic integral K
  amplitude           1.5707963  rad  greatest angle
  measured_period     2.3682463  s    mean time between downward zero crossings

Checks
  difference from exact solution  5.3e-8
  drift of energy / (m L^2)       1.7e-8
```

## Python

```python
import physiqz

r = physiqz.run("projectile", speed="45 m/s", drag_coefficient=0.35)
r.summary["range"]          # metres
r["x"], r["y"]              # columns as lists; also r.to_numpy() and r.to_pandas()

s = physiqz.sweep("projectile", over="angle", start="10 deg", stop="80 deg", steps=71)
u = physiqz.uncertainty("projectile", speed="20 +/- 0.1 m/s", samples=10000, seed=1)
u["range"]["std_dev"]
```

## JavaScript

The engine runs as WebAssembly, in Node.js 20 or later and in browsers.

```js
import { load } from "physiqz";

const engine = await load();
const r = engine.run("projectile", { speed: "45 m/s", drag_coefficient: 0.35 });
r.summary.range;            // metres
r.columns.x;                // Float64Array

engine.sweep("projectile", { over: "angle", from: "10 deg", to: "80 deg", steps: 71 });
engine.uncertainty("projectile", { samples: 1000, seed: 1, parameters: { speed: "20 +/- 0.1 m/s" } });
```

Sweeps and Monte Carlo runs use one processor core here and all cores elsewhere.

## Scenario files

TOML or JSON. Only `format` and `model` are required.

```toml
format = 1
title = "Which launch angle goes farthest with air resistance?"
model = "mechanics.projectile"

[parameters]
speed = "45 m/s"
drag_coefficient = 0.35

[solver]
method = "dopri5"      # or rk4, verlet, yoshida4
rtol = 1e-9
samples = 201

[sweep]
parameter = "angle"
from = "10 deg"
to = "80 deg"
steps = 71
```

More examples are in [`scenarios`](https://github.com/bayramkotan/physiqz/tree/main/scenarios).

## Models

| Model | Checked against |
|---|---|
| `projectile`: drag, wind, launch height | exact solution without drag; energy |
| `incline`: static and kinetic friction | exact solution |
| `bouncing_ball` | exact solution; energy if elastic |
| `rocket` | exact solution (Tsiolkovsky) |
| `oscillator`: damped and driven | exact solution; energy |
| `coupled_oscillators` | normal modes; energy |
| `pendulum`: any amplitude, damped, driven | elliptic functions; energy |
| `double_pendulum` | energy |
| `kepler`: elliptic two-body orbit | Kepler's equation; energy, angular momentum |
| `rigid_body`: free rotation | symmetric top; energy, angular momentum |

Cases without an exact solution are also compared with SciPy in the test suite. The numbers are in
the [validation report](https://github.com/bayramkotan/physiqz/blob/main/docs/validation.md);
`pqz validate` reproduces them. Each model states its assumptions: read them before you rely on a
result.

## Structure

`src/core` knows no branch of physics. Each branch is a module that depends on `core` only; a test
enforces this. All front ends use the same JSON interface (`src/api.rs`).

## Türkçe

Eğitim ve araştırma için fizik simülasyon motoru. Çekirdek Rust ile yazıldı; komut satırından,
Python'dan, JavaScript'ten ya da Rust kütüphanesi olarak kullanılır.

- **Birimler denetlenir.** `speed = "20 kg"` hatadır, `"72 km/h"` değildir.
- **Her hesap denetlenir.** Sonuçla birlikte, varsa kesin çözümden farkı ve korunan niceliklerdeki
  kayma verilir.
- **Her hesap tekrarlanabilir.** Deneyin tamamı tek bir senaryo dosyasındadır; her sonuç kendi
  senaryosunu ve sürümünü taşır.

Bu sürüm klasik mekaniği kapsar. Dalgalar, optik, elektromanyetizma, termodinamik, akışkanlar,
görelilik, kuantum fiziği, astronomi ve kozmoloji planlanıyor.

```bash
pip install physiqz      # komut satırı ve Python
cargo install physiqz    # yalnız komut satırı
npm install physiqz      # JavaScript (Node.js ve tarayıcı)

pqz models                               # modeller
pqz run pendulum --set angle="90 deg"    # simülasyon
pqz new projectile -o atis.toml          # düzenlenecek senaryo dosyası
pqz run atis.toml -o atis.csv            # veriyi kaydet
pqz validate                             # bütün modelleri denetle
```

## License

MIT
