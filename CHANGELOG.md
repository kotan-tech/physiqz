# Changelog

## 0.0.7

- New core: electric circuits (`model = "circuit"`, `pqz new circuit`). Batteries and alternating,
  square, triangle and sawtooth sources, resistors, potentiometers, capacitors, coils, transformers,
  switches, fuses, filament lamps, diodes, light-emitting and Zener diodes, transistors, MOSFETs,
  operational amplifiers, motors and meters. Each run keeps an account of its energy, sparks
  included. Sweeps, solving, optimising, maps and fitting work on circuits as on everything else.
  See `docs/circuits.md`.
- Measures of a circuit can also be the mean or the rms value over the run.
- `frequency` and other angular values written in Hz now count whole cycles. Before, "50 Hz" was
  taken as 50 rad/s.
- Each branch is a module of its own and can be left out when physiqz is built as a library:
  features `mechanics`, `assembly`, `circuit`, `problems`.

## 0.0.6

- `pqz shortcut` creates a shortcut in the menu and on the desktop, on Linux, Windows and macOS,
  whether physiqz came from PyPI, crates.io, npm or an archive. It opens Physiqz Lab if that is
  installed, otherwise a terminal in which `pqz` is ready. `pqz shortcut --remove` takes it away.

## 0.0.5

- `pqz problem`: textbook problems solved step by step. Write what is given and what is asked; the
  solver finds the equations, turns them round, takes several together where it must and shows each
  step, as text, Markdown or LaTeX. More than 300 topics: mechanics, waves, heat, electricity and
  magnetism, light and modern physics, in English and Turkish. See `docs/problems.md`.
- `pqz topics` lists and searches them, `pqz practice` makes exercises with new numbers.
- Your own equations can be added; units are checked and inferred.
- Python: `problem`, `worked`, `curve`, `practice`, `topics`, `topic`; the same in JavaScript.
- `pqz validate` also holds textbook formulas against the simulations.

## 0.0.4

- `pqz solve`: find the values that give a wanted result, all of them, or learn why there are none.
  `pqz optimize`: the best values, with conditions to keep. `pqz map`: what happens where over two
  parameters. `pqz fit`: parameters from measured data, with their errors. See `docs/studies.md`.
- `pqz lyapunov`: largest Lyapunov exponent. `pqz questions`: exercises with random numbers and
  answers as Markdown, LaTeX or Moodle XML. `pqz plot`: figures as SVG or LaTeX.
- All of these also as sections of a scenario, in Python and in JavaScript.
- `method = "radau"`: implicit solver for very strongly damped models.
- `pqz update` updates physiqz however it was installed. `pqz lab` opens the app Physiqz Lab.
- Setups: a run ends with the event `jam` when a tight rope has pulled an end up to its pulley;
  before, such runs took minutes or failed. Finding extremes is several times faster. Names of parts
  may use any alphabet.

## 0.0.3

- Setups: build a problem from parts (`model = "assembly.planar"`): boxes, discs, rods and points;
  surfaces, ropes, pulleys, springs, rods, hinges, sliders, welds, gears, belts, motors, forces and
  drag; static and kinetic friction, impacts, ropes that go slack, connections that break.
  See `docs/setups.md` and `pqz new setup`.
- Common ground for all cores to come: one dictionary of quantities (`pqz quantities`), one owner
  for each law (`pqz cores`), and checks of cores against each other in `pqz validate`.
- `Problem` is the common interface of models and setups for runs, sweeps and uncertainties.
- Events have a machine-readable `kind` and the `parts` involved.
- Pendulum: `damping` is now `damping_rate`, because `damping` means kg/s everywhere. The old name
  still works.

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
