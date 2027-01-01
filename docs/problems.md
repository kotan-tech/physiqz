# Textbook problems

A run answers "what happens?" by simulating. The commands here answer "how large is it?": you write
down what is given and what is asked, and get the way from one to the other.

```text
$ pqz problem projectile -g "v0=20 m/s" -g "theta0=30 deg" -f t
Projectile that lands at the same height

Given
  theta0 = 30°  launch angle
  v0 = 20 m/s  starting velocity
  g = 9.80665 m/s^2  free-fall acceleration (usual value)

Asked
  t  time

Solution
  1. starting vertical velocity
       v0y = v0*sin(theta0)
       v0y = 20*sin(30°)
       v0y = 10 m/s
  2. time (time of flight)
       t = 2*v0y/g
       t = 2*10/9.80665
       t = 2.0394 s

  → t = 2.0394 s
```

The formulas with numbers are in SI units; angles inside sin, cos and tan are in degrees.

## Topics

There are more than 300 topics, from constant velocity to radioactive decay: mechanics, waves and
sound, heat, electricity and magnetism, light, modern physics, and further topics such as random
walks, waveguides and two-state systems.

```bash
pqz topics                  # all of them
pqz topics lens             # equations, quantities and examples of one
pqz topics spring force     # search in names and quantities
pqz topics --lang tr        # English and Turkish
```

Nothing is programmed for a single question. A topic is a list of equations, and any of its
quantities can be given or asked. Without a topic, `pqz problem -g "h=20 m" -g "v0=0 m/s" -f v`
looks for one that fits. `incline+work` joins two topics, and `-e "F = m*a"` adds an equation of
your own; the units of new quantities follow from it.

## What the solver does

- It looks for a chain of equations and turns each one round, including quadratic equations. Where
  no single equation is enough it takes several together and puts one into the other. Where no
  formula can be written down, it searches for the value and says so.
- It gives every solution that the signs allow, for example both launch angles for one range.
- Constants such as g are filled in and named. Give `g=1.62 m/s^2` for the Moon.
- A quantity that cancels need not be given: it says that the mass drops out.
- If something is missing, it names the quantities that would do. If the givens contradict each
  other by more than 0.5 %, it names the equation.

It does not read a question written in words, and it does not do proofs or derivations.

## Files, exercises, curves

```bash
pqz problem lens -g "fo=10 cm" -g "po=30 cm" -f qi -f mag -o lens.md   # or .tex, .json
pqz problem decay -g "T_half=8 d" -g "Act0=800 Bq" -g "Act=100 Bq" -f "t in d"
pqz practice rlc --seed 7              # an exercise with new numbers
pqz practice rlc --seed 7 --solution   # with its solution
```

```python
p = physiqz.problem("lens", {"fo": "10 cm", "po": "30 cm"}, "qi")
p["solutions"][0]["answers"][0]["text"]          # '0.15 m'
p["solutions"][0]["steps"][0]["formula"]["latex"]
physiqz.curve("lens", {"fo": "10 cm", "po": "30 cm"}, "qi", over="po", start=0.11, stop=1)
physiqz.practice("rlc", seed=7)
```

In JavaScript: `engine.problem({ topic, given, find })`, `engine.curve`, `engine.practice`,
`engine.topics`.

## How it is checked

Both sides of every equation must have the same units. Every topic has an example whose answer was
worked out separately. Each example is then turned round: the answer is given, and every given in
turn is asked and must come out again. With one given taken away, no answer may appear unless the
missing one really cancels. Four formulas are also held against the simulations in `pqz validate`.
