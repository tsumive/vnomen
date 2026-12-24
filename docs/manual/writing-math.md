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
| `\sum`, `\prod` | Σ, Π with their bounds: Space goes to the next place |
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

- **Suggestions while you type a name:** a list under the caret shows the variables defined above
  (badge **VAR**), the functions — built-in ones like `sin(x)` and your own `f(x)` (badge **FUNC**) —
  and the units (badge **UNIT**, in the unit colour) that start with what you typed, with the chosen
  one's value, definition or meaning beside it. A function goes in with its `(`, so `sqrt` and `abs`
  become the 2-D root and |x|. **↑ ↓** choose, **Tab** inserts, **Esc** hides
  the list.
- **A result in grey:** while you are still typing a region, the result vNomen adds after `=` is
  grey, so you can tell it from what you typed. It turns black when you finish the region (Enter,
  Esc or a click elsewhere).
- **What is defined so far:** Units → **Variables & units** (F3) lists every variable with its
  value; click one to go to it.
- **Getting a plain `=` instead:** if you wanted `=` after a new name, type `=` once more right after the automatic `:=`.
- **Reading order:** regions are calculated top to bottom, then left to right. A name used before it is defined shows `'x' is not defined`.
- **Reusing a name:** defining a name again below gives it a new value from there on. With **Strict names** on (File → Settings), redefining a name that is already in use is an error. That includes built-in names such as `e` and `sin`; a unit name such as `m` may be a variable ([Units](units.md)).

## Selecting part of a formula

While you type in a math region you can select a piece of it:

- **Shift+← / Shift+→** select as the caret moves, **Shift+Home / Shift+End** to the start or end.
  **Shift+↑** selects the fraction, root or matrix around the caret, then the whole formula;
  **Ctrl+A** selects the whole formula.
- **Mouse:** drag across the formula, double-click a name or number, triple-click for the whole
  formula, Shift+click to extend. (To move the region you are typing in, press Esc first and drag it.)
- A selection is always whole pieces: reaching into a fraction, root, power or matrix takes all of
  it, and part of a name with a subscript (`b_t` of `b_top`) takes the whole name. Inside one slot
  (a denominator, a matrix cell, the `top` of `b_top`) you can select just part of it.
- **Typing** replaces the selection; **Backspace / Delete** remove it. **`/`** makes it the top of a
  fraction, **`^`** the base of a power, **`(`** puts brackets round it, **`\`** (or √) a root over
  it, **`|`** an absolute value. **Esc** only drops the selection.
- **Ctrl+C / Ctrl+X / Ctrl+V** copy, cut and paste the selection. A pasted piece keeps its
  structure (a fraction stays a fraction), so you can move parts between regions. With nothing
  selected, Ctrl+C copies the whole formula, as before. Cut, paste and typing over a selection are
  each one undo step.
- The grey result after `=` and the Substitution and Answer lines are not part of what you typed,
  so they cannot be selected.

## Checks: OK or NOT OK

A comparison shown as a result is a **check**. Type `M_u <= φM_n =` and vNomen writes
`M_u ≤ φM_n = OK` in green, or **NOT OK** in red.

- Use `<`, `<=`, `>`, `>=`, `==` (equal) or `!=` (not equal). A chain such as `0.01 <= ρ <= 0.08 =`
  checks both sides.
- The status bar counts the checks that fail. Click the count to go through them.
- When both sides look the same after rounding (`1 ≤ 1` and NOT OK), the check shows the digits that differ.
- In a formula a comparison is still 1 (true) or 0 (false), as in `if(x > 0, 1, 2)`.
- Checks print and export with the page, and work in [tables](text-and-layout.md#tables).

## Natural view

View → **Natural view** shows definitions the way they read in a report: `:=` is drawn as `=`, and
results are drawn in blue. The worksheet itself does not change.

## Formula – Substitution – Answer

![Turning Formula – Substitution – Answer on for every calculation](img/fsa.gif)

Home → **FSA** shows every calculation three times, with the `=` signs lined up:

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
