# Changelog

## 0.0.2

- npm package: the same engine compiled to WebAssembly, for Node.js and browsers, with type
  definitions and the `physiqz` / `pqz` command.

## 0.0.1

First release.

- Rust engine: units with dimension checks, CODATA 2022 constants, four integrators
  (Dormand-Prince 5(4), RK4, velocity Verlet, Yoshida 4), events and phases.
- Scenario files (format 1) in TOML or JSON.
- Mechanics: projectile with drag, inclined plane, bouncing ball, rocket, oscillator, coupled
  oscillators, pendulum, double pendulum, Kepler orbit, free rigid body.
- Parameter sweeps and Monte Carlo uncertainty propagation.
- Command line `physiqz` (short: `pqz`) and Python package.
- Validation of every model against exact solutions and conservation laws.
