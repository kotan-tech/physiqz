# Studies

A run answers "what happens?". The commands here turn the question round. They work for every model
and for every setup, from the command line, Python and JavaScript, or as a section of a scenario.

A **quantity** is a name from the summary (`range`), or a column with a moment: `block.vy@end`,
`@start`, `@min`, `@max`. An **unknown** is a parameter with the range in which it is sought.

## Find a value

Which launch angles reach 30 m, without rising above 8 m?

```bash
pqz solve projectile -s speed="20 m/s" -s height="0 m" \
    --find "angle=0 deg..90 deg" --target "range=30 m" --require "max_height < 8 m"
```

```toml
[solve]
unknowns = [{ parameter = "angle", from = "0 deg", to = "90 deg" }]
targets = [{ quantity = "range", equals = "30 m" }]
require = ["max_height < 8 m"]
points = 48                  # places searched first; narrow solutions need more
```

With one unknown every solution in the range is found that is wider than the spacing of `points`.
If there is none, the answer says which values the quantity does reach. Up to six unknowns are
possible, with at least as many targets; the search then starts from many places, and a solution it
does not find is not proven absent.

## Find the best value

```bash
pqz optimize projectile -s speed="45 m/s" -s drag_coefficient=0.35 --maximize range --find "angle=5 deg..85 deg"
```

The section is `[optimum]` with `goal = "maximize"` or `"minimize"`, `quantity`, `unknowns`,
`require` and `points`.

## State map

What happens where, over two parameters? Regions differ in the events of their runs, and the lines
between them are located between the cells.

```bash
pqz map scenarios/slide_or_stay.toml -o map.svg
```

The section is `[map]` with `x`, `y`, `steps` and, if the sign of a result should separate regions
too, `quantity`.

## Fit measured data

```bash
pqz fit oscillator --data measured.csv --find "stiffness=1 N/m..100 N/m" --find "damping=0 kg/s..3 kg/s"
```

The file has a column `t` and columns named as in a run, with units in brackets: `x [cm]`. Empty
cells are skipped. The result gives each parameter with its standard error, R² and the remaining
scatter. The errors assume independent scatter of equal size in each column.

## Chaos

```bash
pqz lyapunov double_pendulum --duration "400 s"
```

gives the largest Lyapunov exponent: positive if neighbouring starts separate exponentially, with
the time in which a small difference grows tenfold. Models whose state jumps (a bouncing ball) and
setups are refused.

## Exercises

```bash
pqz questions projectile --text "A ball is thrown at {speed} and {angle}. How far does it fly?" \
    --vary "speed=10 m/s..30 m/s..1 m/s" --vary "angle=20 deg..70 deg..5 deg" --ask range -o quiz.xml
```

`.md` and `.tex` hold the exercises and an answer key, `.xml` is imported by Moodle as numerical
questions. The text may be in any language. The same `seed` gives the same numbers.

## Figures

`pqz plot pendulum --y theta -o figure.svg` draws columns; `.tex` gives a pgfplots figure.

## Stiff problems

`method = "radau"` in `[solver]` (or `--method radau`) is an implicit method of order 5 for models
with very strong damping, where dopri5 would need tiny steps. Setups always use dopri5.
