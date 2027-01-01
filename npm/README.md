# physiqz

A physics simulation engine for teaching and research, written in Rust. Units are checked, every
run is compared with exact solutions and conservation laws where they exist, and every result
carries the scenario that produced it. It simulates classical mechanics and solves textbook problems
step by step in more than 300 topics, from constant velocity to radioactive decay.

```bash
npm install physiqz
```

The engine runs as WebAssembly, in Node.js 20 or later and in browsers.

```js
import { load } from "physiqz";

const engine = await load();
const r = engine.run("projectile", { speed: "45 m/s", drag_coefficient: 0.35 });
r.summary.range;            // metres
r.columns.x;                // Float64Array

engine.sweep("projectile", { over: "angle", from: "10 deg", to: "80 deg", steps: 71 });
engine.uncertainty("projectile", { samples: 1000, seed: 1, parameters: { speed: "20 +/- 0.1 m/s" } });

engine.worked({ topic: "lens", given: { fo: "10 cm", po: "30 cm" }, find: "qi" });   // every step
```

Sweeps and Monte Carlo runs use one processor core here and all cores elsewhere.

## Command line

```bash
npx physiqz models
npx physiqz run pendulum --set angle="90 deg"
npx physiqz new projectile -o throw.toml
npx physiqz run throw.toml -o throw.csv
npx physiqz solve projectile --find "angle=0 deg..90 deg" --target "range=30 m"
npx physiqz problem lens -g "fo=10 cm" -g "po=30 cm" -f qi
```

The models, the scenario format and the Python and Rust packages are described at
[github.com/bayramkotan/physiqz](https://github.com/bayramkotan/physiqz).

MIT
