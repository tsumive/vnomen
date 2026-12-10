# Writing math

You type in a line, as on a calculator, and vNomen builds the 2-D formula as you go.

![Fractions, powers, roots and Greek letters while typing](img/typing-math.gif)

## What typing does

| You type | You get |
|---|---|
| `/` | a fraction: what is before the cursor goes on top, the cursor moves to the bottom |
| `^` | a power (superscript) |
| `sqrt(` or `\sqrt` | a square root |
| `abs(` or <code>&#124;</code> | absolute value bars |
| `[` | a matrix, or an index after a name (`A[2]`) |
| `_` in a name | a subscript: `F_max` shows as F<sub>max</sub> |
| `\pi`, `\alpha`, `\Delta`, … | the Greek letter π, α, Δ, … |
| `->` or **Ctrl+.** | the symbolic arrow → |
| **Space** or **→** | leaves the fraction, power or root you are in |
| **←** **→** **↑** **↓** **Home** **End** | move the cursor through the formula |
| **Enter** | finish the region; Enter again starts a new one below |
| **Esc** | finish the region and stay |

The Math tab has buttons for the same things (root, fraction, power, factorial, π, Greek letters,
functions), which is handy while learning.

## Definitions and results

| Write | Meaning |
|---|---|
| `x := 5` | define `x` (type `x=5`: for a **new** name `=` turns into `:=`) |
| `x =` | show the value of `x` |
| `x + 2 =` | calculate and show |
| `y := 2*x = ` | define **and** show in one region |
| `f(x) := x^2 + 1` | define a function |
| `diff(x^3, x) →` | symbolic result: `3·x²` |

- **Getting a plain `=` instead:** if you wanted `=` after a new name, type `=` once more right after the automatic `:=`.
- **Reading order:** regions are calculated top to bottom, then left to right. A name used before it is defined shows `'x' is not defined`.
- **Reusing a name:** defining a name again below gives it a new value from there on. With **Strict names** on (File → Settings), redefining a name that is already in use is an error. That includes built-in names such as `e`, `sin` and `m`.

## Natural view

View → **Natural view** shows definitions the way they read in a report: `:=` is drawn as `=`, and
results are drawn in blue. The worksheet itself does not change.

## Formula – Substitution – Answer

![Turning Formula – Substitution – Answer on for every calculation](img/fsa.gif)

Math → **FSA** shows every calculation three times, with the `=` signs lined up:

```
M := F·L/4
   = 12 kN · 5 m / 4
   = 15 kN·m
```

This is what a checker wants to see. Right-click one calculation to switch only that one.

## Numbers

- **Decimal places:** set them in File → Settings. They are saved with the worksheet.
- **Big and small numbers:** very large or very small results switch to powers of ten.
- **Complex numbers:** write them as `3 + 4i`.
- **Constants:** `π`, `e` and `i` are built in.

Next: [Units](units.md).
