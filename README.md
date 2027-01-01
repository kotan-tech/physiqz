# physiqz

A physics simulation engine for teaching and research. The core is written in Rust; you use it from
the command line, from Python, from JavaScript, or as a Rust library.

*[Türkçe](#türkçe)*

- **Units are checked.** `speed = "20 kg"` is an error, `"72 km/h"` is not.
- **Every run is checked.** Results come with their difference from the exact solution, where one
  exists, and with the drift of conserved quantities.
- **Every run can be repeated.** One scenario file holds the whole experiment, and every result
  carries its scenario and the version that produced it.

It simulates classical mechanics, including setups that you build from parts: bodies, slopes, ropes
and pulleys, springs, hinges, gears and motors; and electric circuits with sources, capacitors,
coils, lamps, diodes, transistors, amplifiers and motors. It solves textbook problems step by step in more
than 300 topics: mechanics, waves, heat, electricity and magnetism, light and modern physics.
Simulations of the other branches are planned.

## Install

```bash
pip install physiqz      # command line and Python
cargo install physiqz    # command line only
npm install physiqz      # JavaScript, in Node.js and browsers
npm install -g physiqz   # command line only
```

`pqz update` brings it up to date, whichever way it was installed, and `pqz shortcut` puts it into the menu
and on the desktop.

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
pqz new setup -o my.toml                     # build a problem from parts
pqz new circuit -o my.toml                   # the same for electric circuits
pqz solve projectile --find "angle=0 deg..90 deg" --target "range=30 m"
pqz optimize projectile --maximize range --find "angle=5 deg..85 deg"
pqz map scenarios/slide_or_stay.toml -o map.svg         # what happens where
pqz fit oscillator --data measured.csv --find "stiffness=1 N/m..100 N/m"
pqz lyapunov double_pendulum --duration "400 s"          # how chaotic is it?
pqz questions scenarios/quiz_projectile.toml -o quiz.xml # exercises: .md, .tex, Moodle .xml
pqz plot pendulum --y theta -o figure.svg    # or .tex
pqz topics                                   # textbook problems: the topics
pqz problem lens -g "fo=10 cm" -g "po=30 cm" -f qi       # solved step by step
pqz practice lens                            # an exercise with new numbers
pqz validate                                 # check every core
pqz cores                                    # which core answers for which law
pqz quantities                               # names, units and signs used everywhere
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

Solving for unknowns, optimising, state maps, fitting, chaos and exercises are described in
[Studies](https://github.com/bayramkotan/physiqz/blob/main/docs/studies.md).

## Textbook problems

```text
$ pqz problem -g "lam=300 nm" -g "phi_w=2.46 eV" -f K_m
Photoelectric effect
  ...
  1. frequency
       c = lam*f
       f = c/lam
       f = 2.99792e8/3e-7
       f = 9.9931e14 Hz
  2. greatest energy of the electrons
       K_m = h_P*f - phi_w
       K_m = 6.62607e-34*9.99308e14 - 3.94135e-19
       K_m = 1.6728 eV
```

Any quantity of a topic can be given or asked, and you can add your own equations. See
[Textbook problems](https://github.com/bayramkotan/physiqz/blob/main/docs/problems.md).

## Build an electric circuit

```toml
format = 1
model = "circuit"

[setup]
battery = [{ id = "battery", plus = "a", minus = "ground", voltage = "9 V" }]
resistor = [{ id = "R", from = "a", to = "b", resistance = "1 kohm" }]
capacitor = [{ id = "C", from = "b", to = "ground", capacitance = "100 uF" }]

[solver]
duration = "0.5 s"
```

Parts meet where their nodes have the same name. See
[Circuits](https://github.com/bayramkotan/physiqz/blob/main/docs/circuits.md).

## Build your own setup

A block on a slope, pulled by a weight that hangs over a pulley:

```toml
format = 1
model = "assembly.planar"

[parameters]
load = "3 kg"

[setup]
friction = 0.2
surface = [{ id = "slope", from = ["0 m", "0 m"], to = ["3.4641 m", "2 m"] }]
body = [
  { id = "block", mass = "3 kg", size = ["0.4 m", "0.2 m"], on = "slope", along = "1.5 m" },
  { id = "weight", mass = "$load", position = ["3.8 m", "1 m"] },
]
rope = [{ id = "rope", from = "block", to = "weight", over = [["3.4 m", "2.07846 m"], ["3.8 m", "2.07846 m"]] }]

[solver]
duration = "0.9 s"
```

The engine derives the equations, decides what sticks, slides, lifts off, tips or breaks, and keeps
an account of the energy. All parts are described in
[Setups](https://github.com/bayramkotan/physiqz/blob/main/docs/setups.md).

## Python

```python
import physiqz

r = physiqz.run("projectile", speed="45 m/s", drag_coefficient=0.35)
r.summary["range"]          # metres
r["x"], r["y"]              # columns as lists; also r.to_numpy() and r.to_pandas()

s = physiqz.sweep("projectile", over="angle", start="10 deg", stop="80 deg", steps=71)
u = physiqz.uncertainty("projectile", speed="20 +/- 0.1 m/s", samples=10000, seed=1)
u["range"]["std_dev"]

physiqz.solve("projectile", {"angle": ("0 deg", "90 deg")}, {"range": "30 m"}, speed="20 m/s")
physiqz.fit("oscillator", {"t": t, "x": x}, {"stiffness": ("1 N/m", "100 N/m")})
physiqz.problem("lens", {"fo": "10 cm", "po": "30 cm"}, "qi")      # step by step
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
engine.solve("projectile", { find: { angle: ["0 deg", "90 deg"] }, target: { range: "30 m" }, parameters: { speed: "20 m/s" } });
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
method = "dopri5"      # or rk4, verlet, yoshida4, radau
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

The assembly core is checked against textbook problems, and against seven of these models wherever
both can solve the same problem. Every textbook topic has an example with a separately calculated
answer, and each example is also solved backwards.

## Structure

`src/core` knows no branch of physics. Each core is a module that depends on `src/core` only; a test
enforces this. The cores must not contradict each other: every quantity has one name, unit and sign,
every law belongs to one core, and where two cores can solve the same problem they must agree. All front ends use the same JSON interface (`src/api.rs`).

## Türkçe

Eğitim ve araştırma için fizik simülasyon motoru. Çekirdek Rust ile yazıldı; komut satırından,
Python'dan, JavaScript'ten ya da Rust kütüphanesi olarak kullanılır.

- **Birimler denetlenir.** `speed = "20 kg"` hatadır, `"72 km/h"` değildir.
- **Her hesap denetlenir.** Sonuçla birlikte, varsa kesin çözümden farkı ve korunan niceliklerdeki
  kayma verilir.
- **Her hesap tekrarlanabilir.** Deneyin tamamı tek bir senaryo dosyasındadır; her sonuç kendi
  senaryosunu ve sürümünü taşır.

Klasik mekaniği simüle eder; cisimler, eğik düzlemler, ipler ve makaralar, yaylar, menteşeler,
dişliler ve motorlarla kendi düzeneğinizi de kurabilirsiniz. Ders kitabı sorularını 300'den çok konuda
adım adım çözer: mekanik, dalgalar, ısı, elektrik ve manyetizma, ışık ve modern fizik. Öteki alanların
simülasyonları planlanıyor.

```bash
pip install physiqz      # komut satırı ve Python
cargo install physiqz    # yalnız komut satırı
npm install physiqz      # JavaScript (Node.js ve tarayıcı)

pqz models                               # modeller
pqz run pendulum --set angle="90 deg"    # simülasyon
pqz new projectile -o atis.toml          # düzenlenecek senaryo dosyası
pqz run atis.toml -o atis.csv            # veriyi kaydet
pqz new setup -o duzenek.toml            # parçalardan düzenek kur
pqz solve projectile --find "angle=0 deg..90 deg" --target "range=30 m"   # bilinmeyeni bul
pqz map scenarios/slide_or_stay.toml -o harita.svg        # nerede ne olur
pqz questions scenarios/quiz_projectile.toml -o soru.xml  # soru hazırla (.md, .tex, Moodle)
pqz topics --lang tr                     # soru konuları
pqz problem lens -g "fo=10 cm" -g "po=30 cm" -f qi --lang tr   # adım adım çözüm
pqz practice lens --lang tr              # yeni sayılarla alıştırma
pqz validate                             # bütün çekirdekleri denetle
pqz update                               # güncelle
pqz new circuit -o devre.toml            # elektrik devresi kur
pqz shortcut                             # menüye ve masaüstüne kısayol oluştur
```

## License

MIT
