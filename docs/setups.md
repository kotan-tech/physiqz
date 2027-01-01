# Setups: problems built from parts

A scenario with `model = "assembly.planar"` and a `[setup]` section describes bodies in a vertical
plane and what connects them. The engine derives the equations, finds which contacts hold, slide or
let go, and locates every impact in time. Start from the example with `pqz new setup -o my.toml`.

Conventions: x points right, y up, angles are counter-clockwise from the x axis. A place is
`["x", "y"]` in space, the id of a body (its centre), or `{ body = "id", at = ["x", "y"] }` in the
frame of that body. Every value carries its unit. A value given a name in `[parameters]` is used as
`"$name"` or `"-$name"`, and can then be swept, varied with `--set`, and given an uncertainty.

## `[setup]`

`gravity` (9.80665 m/s² downwards), and as defaults for all contacts `friction`, or
`static_friction` and `kinetic_friction`, and `restitution` (all 0).

## Bodies

| Section | Fields |
|---|---|
| `[[setup.body]]` | `id`, `mass`; one of `radius` (disc; `hollow = true` for a ring), `size = [width, height]` (box), `length` (thin rod along its own x axis), or none (point); `inertia` to replace the computed one; `position` and `angle`, or `on = "surface"` with `along`; `velocity`, `angular_velocity`; `fixed = true` |
| `[[setup.surface]]` | `id`, `from`, `to`. A straight, immovable surface. Walking from `from` to `to`, it is solid on the right-hand side |

## Connections

| Section | Fields |
|---|---|
| `[[setup.rope]]` | `id`, `from`, `to`, `over = [places]` (ideal pulleys, fixed or on a body), `length` (default: taut), `strength`. An end `{ wound_on = "disc", winds = "clockwise" }` unrolls from a disc and turns it |
| `[[setup.rod]]` | `id`, `from`, `to`, `strength`. Rigid, without mass |
| `[[setup.spring]]` | `id`, `from`, `to`, `stiffness`, `damping`, `length` (default: relaxed at the start), `pull_only`, `strength` |
| `[[setup.hinge]]` | `id`, `bodies` (one: hinged to the ground), `at` |
| `[[setup.weld]]` | `id`, `bodies` (two) |
| `[[setup.slider]]` | `id`, `body`, `on` (default: ground), `direction`, `turns` |
| `[[setup.gear]]`, `[[setup.belt]]` | `id`, `bodies` (two discs); a belt keeps the sense of rotation |
| `[[setup.torsion]]` | `id`, `bodies`, `stiffness`, `damping`, `angle` (of rest) |
| `[[setup.motor]]` | `id`, `bodies`, `torque` or `speed` |
| `[[setup.force]]` | `id`, `on` (place), `force = [x, y]`, `frequency`, `phase`: force × cos(frequency × t + phase) |
| `[[setup.drag]]` | `id`, `body`, `damping`, `drag_coefficient`, `area`, `density` (1.225 kg/m³), `wind` |

A connection with a `strength` breaks when its tension reaches it.

## Contacts

All bodies collide with each other and with surfaces, except where a hinge or weld joins them.
`[[setup.contact]]` changes one pair: `between = [a, b]` with `friction`, `static_friction`,
`kinetic_friction`, `restitution`, or `ignore = true`.

## Results

Columns are named `body.x`, `.y`, `.angle`, `.vx`, `.vy`, `.omega`; `rope.tension`,
`spring.length`, `spring.tension`, `rod.tension`, `hinge.force`, `slider.normal`, `motor.torque`;
`a|b.normal`, `a|b.friction`; `energy.kinetic`, `.potential`, `.heat`, `.supplied`.

- `[[setup.measure]]`: `name`, `of` (a column), `at` = `"start"`, `"end"`, `"min"` or `"max"`.
  Extremes are found between the output rows too. Measures are what sweeps and uncertainties report.
- `[[setup.stop]]`: `when` (a column) with `below` or `above` ends the run at that moment.

Events carry a machine-readable `kind`: `hit`, `leave`, `slide`, `hold`, `tighten`, `slacken`,
`break`, `stop`, `jam`. A `jam` ends the run: an end of a tight rope has been pulled in up to its
pulley.

## What it can be trusted with

- Bodies are rigid and stay in the plane. Ropes, rods and springs have no mass, and a rope passes
  through bodies; only the pulleys named in `over` bend it.
- A disc that rolls has no rolling resistance. Friction follows Coulomb, impacts follow Newton's law
  of restitution. Where Newton's law would create energy, Poisson's law is used and a warning says so.
- With more supports than equations (a table on four legs, a wide pile) rigid bodies do not
  determine how the load is shared. The motion is right; the shown split is the most even one, and a
  warning says so.
- Sharp corners do not collide with sharp corners; a corner collides with a flat side.
- Every run keeps an account of energy: kinetic + potential + heat − supplied must not change.
- Some arrangements with much friction have no solution for rigid bodies (Painlevé). They end with
  an error, not with a wrong number.
