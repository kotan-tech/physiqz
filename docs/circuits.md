# Electric circuits

A scenario with `model = "circuit"` and a `[setup]` section describes parts and the nodes they join.
Start from the example with `pqz new circuit -o my.toml`.

Parts meet where their nodes have the same name. The node `ground` is at 0 V; without one, it is the
minus pole of the first source. Every value carries its unit. A value given a name in `[parameters]`
is used as `"$name"`, and can then be swept, varied with `--set`, fitted, and given an uncertainty.

## Parts

Every part has an `id`. Fields in brackets may be left out.

| Section | Fields |
|---|---|
| `battery` | `plus`, `minus`, `voltage`, [`resistance`] |
| `source` | `plus`, `minus`, `voltage` (peak), `frequency`, [`shape`: `sine`, `square`, `triangle`, `sawtooth`; `offset`, `phase`, `duty`, `resistance`] |
| `current_source` | `from`, `to`, `current` |
| `resistor` | `from`, `to`, `resistance` |
| `potentiometer` | `from`, `to`, `tap`, `resistance`, [`position` 0 to 1: share between `from` and `tap`] |
| `lamp` | `from`, `to`, `voltage` and `power` (rated), [`response`: time in which the filament cools, 30 ms] |
| `capacitor` | `from`, `to`, `capacitance`, [`voltage` at the start] |
| `coil` | `from`, `to`, `inductance`, [`resistance`, `current` at the start] |
| `transformer` | `primary = [a, b]`, `secondary = [c, d]`, `ratio` (secondary to primary), [`inductance` of the primary 10 H, `coupling` 0.999, `resistance = [primary, secondary]`] |
| `switch` | `from`, `to`, [`closed`, `at = [times]`: changes over at each of them] |
| `fuse` | `from`, `to`, `current` (rated), [`resistance`, `response`: 0.1 s] |
| `diode` | `from`, `to`, [`voltage` at `current`: 0.7 V at 10 mA; `ideality`, `resistance`, `breakdown`]. A light-emitting diode has about 2 V, a Zener diode a `breakdown` |
| `transistor` | `base`, `collector`, `emitter`, [`kind`: `npn`, `pnp`; `gain` 100, `saturation`, `capacitance`] |
| `mosfet` | `gate`, `drain`, `source`, [`kind`: `n`, `p`; `threshold` 2 V, `steepness` 0.5 A/V², `capacitance`] |
| `amplifier` | `plus`, `minus`, `out`, [`gain` 1e5, `limit` 12 V, `bandwidth` 1 MHz] |
| `motor` | `from`, `to`, `resistance`, `constant` (V s/rad), `inertia`, [`inductance`, `damping`, `load`: torque that brakes it] |
| `ammeter`, `voltmeter` | `from`, `to` |

`frequency`, `phase` and `bandwidth`: in Hz they count cycles, in rad/s radians.

`start = "steady"` begins with everything settled; otherwise capacitors and coils start as given.

## Results

`node.voltage`; for each part `.voltage`, `.current` and `.power` (taken in; negative for a part that
delivers); `lamp.temperature`, `motor.omega`, `motor.torque`, `transistor.base.current`,
`transformer.secondary.current`; `energy.kinetic`, `.potential`, `.heat`, `.supplied`. Current is
positive from the first to the second node; that of a source is the one it delivers.

- `measure`: `name`, `of` (a column), `at` = `"start"`, `"end"`, `"min"`, `"max"`, `"mean"` or `"rms"`.
- `stop`: `when` (a column) with `below` or `above` ends the run at that moment.

Events: `open`, `close`, `blow` (a fuse), `spark`, `stop`.

## What it can be trusted with

- Kirchhoff's laws and the laws of the parts are solved together and implicitly (Radau IIA, order
  5). A switch may cut off a coil or join two charged capacitors: charge and flux are conserved, and
  the energy lost in the spark is reported.
- Every run keeps an account: kinetic + potential + heat − supplied must not change.
- Wires have no resistance. An ideal source that is short-circuited has no solution and ends with an
  error; give it a `resistance`.
- Semiconductors are those of the textbooks: Shockley, Ebers-Moll and the square law, at 300 K. They
  block with a leak of 10 GΩ.
- A filament has the resistance of tungsten, and cools by radiation.
- Coils do not saturate.
