# vnomen-cli — CLI for scripts and AI models

`vnomen-cli` runs the same engine as the vNomen GUI, without a window.

```
cargo run -p cli -- eval "F := 12 kN; L := 5 m; M := F*L/4; M = kN*m"
# M = 15 kN*m
```

## Commands

| Command | What it does |
|---|---|
| `vnomen-cli eval "<statements>"` | Evaluate statements separated by `;` or newlines |
| `vnomen-cli eval -` | Read statements from stdin |
| `vnomen-cli run <file>` | Evaluate a `.vnomen` worksheet or a text script (one statement per line, `#` = comment) |
| `vnomen-cli export <in> <out>` | Convert a worksheet (`.vnomen`, script, or `-` for stdin) to `out.html`, `out.docx` or `out.vnomen` |
| `vnomen-cli repl` | Interactive session; `reset` clears definitions, `quit` exits |
| `vnomen-cli serve --stdio` | JSON-lines server: one request per line, one reply per line (see below) |
| `vnomen-cli serve --mcp` | MCP server, so AI assistants can call vNomen as a tool |
| `vnomen-cli plot "<traces>" [options]` | Plot functions of `x`; save an SVG or print the points |
| `vnomen-cli functions` | List built-in functions |

Flags: `--checks` (with `run`: count the checks and exit with 1 when one is NOT OK), `--json` (machine-readable output), `--all` (also print definitions), `--decimals N`,
`--units SYSTEM` (results without a typed unit in `si`, `kn_m`, `n_mm`, `kip_ft` or `kip_in`; the
default is the worksheet's own setting).

`--timeout SECONDS` stops calculating after that time: what was not done by then has the error "stopped before this was
calculated" (exit code 1). With `repl` it counts for each line, with `serve` for each request. It is off by default.

`READCSV("file.csv")` reads relative to the worksheet's folder; for `eval` and stdin input, relative to
the current folder.

## Syntax

```
x := 5                 define a variable
f(x) := x^2 + 1        define a function
f(3) =                 evaluate and show (also "f(3) = ?" or just "f(3)")
M := F*L/4 = kN*m      define and show the value in one region (optional unit)
fact(n) := if(n <= 1, 1, n*fact(n-1))
```

Statements run top to bottom; a name must be defined before it is used.

A comparison shown as a result is a check: `M_u <= M_n =` prints `OK` or `NOT OK`. `a < b < c` means
`a < b` and `b < c`.

```
include "materials.vnomen"     add the variables, functions and units of another worksheet
```

The path is relative to the worksheet (`.vnomen` may be left out). That worksheet is calculated by
itself, with its own files read from its own folder. An error in it, or worksheets that include each
other, make the `include` an error; what could be calculated is still added.

### Units

```
F := 12 kN             a number followed by a unit (no '*' needed)
A := 20 cm * 30 cm     units multiply and divide
F/A = MPa              show the result in a chosen unit (after '=')
F/A =                  no unit given: SI units (Pa, N, N*m, kg/m^3, …)
1 m + 2 s              error: units do not match: m and s
```

- Values are stored in SI units; `--json` `value` is in the unit named by `unit`.
- SI prefixes T G M k d c m µ/u n p work on SI units: `kN`, `MPa`, `mm`, `µm`, `kWh`.
- Other units: in ft yd mi ha liter mL gal t lb min h day yr rpm kgf tf lbf kip
  bar atm psi ksi Wh cal hp rad deg °, and K, mol, A, cd, Hz, V, Ω.
- Your own variables hide unit names (`m := 4` then `m*2` is 8), except right after a
  number (`3 m`) and in the display unit after `=`.
- `sin(30 deg)`: trig takes plain numbers or angles; `sqrt(9 m^2)` gives `3 m`.
- `unit tonf := 9.80665 kN` defines a unit of the worksheet: `12 tonf`, `F = tonf`. Built-in units
  cannot be redefined; prefixes do not apply to your own units.
- A worksheet's unit system (`format.units`, or `--units`) shows results without a typed unit in
  kN·m (`kn_m`), N·mm (`n_mm`), kip·ft (`kip_ft`) or kip·in (`kip_in`); mass, time and other
  quantities not built from force and length stay in SI.

### Complex numbers

```
z := 3 + 4i            4i is an imaginary literal; i alone is the imaginary unit
abs(z) =               5      (also re, im, conj, arg)
sqrt(-9) =             3i     (negative roots and logs give complex results)
```

### Matrices and vectors

```
A := [4, 7; 2, 6]      ',' separates columns, ';' separates rows
v := [1; 2; 3] m       a column vector with a unit
A[1, 2] =  v[3] =      1-based indexing
v[4] := 9              set (and grow) one element
A^-1 =  A^T =  det(A) =  A*v  2*A  A + A
v*v =                  two vectors of equal length: scalar product
1..5 =                 column vector [1; 2; 3; 4; 5]; range(0, 1, 0.25) for steps
lsolve(A, [1; 2]) =    solve A·x = b
```

Matrix functions: det inverse transpose lsolve identity matrix rows cols length row col submatrix
augment stack trace norm cross sum product mean sort reverse min max. One-argument functions
apply to each element: `sin([0; π/2])`.

```
READCSV("data.csv") =  a matrix from a CSV file (heading rows skipped, cells may have units)
```

### Tables and statistics

```
linterp(vx, vy, x) =           straight-line interpolation (vx ascending; x may be a vector)
cspline(vx, vy, x) =           natural cubic spline through the points
linterp2(vx, vy, M, x, y) =    two-way table, M[i, j] at (vx[i], vy[j])
lookup(x, vx, vy) =            vy of the last vx <= x (a band)
vlookup(x, M, j) =             column j of the last row whose first cell <= x
median(v)  stdev(v)  var(v)  percentile(v, p)  count(v)  mean(v)
```

Interpolation is an error outside the table; `stdev` and `var` are sample values (n − 1).

### Programming

```
s(n) := line(t := 0, for(k, 1..n, t := t + k), t)      line: steps in order, value of the last
g(x) := line(n := 0, while(x > 1, line(x := x/2, n := n + 1)), n)
for(k := 1, k <= n, k := k + 1, body)                  C-style for
```

`:=` inside `line`/`for`/`while` makes local variables (globals are not changed).
Loops stop with an error after 1,000,000 iterations.

### Solvers and calculus (numeric)

```
solve(x^2 - 2, x) =            one root, starting from x's value (or 1)
solve(cos(x) == x, x) =        '==' writes an equation
solve(x^2 - 1, x, -2, 2) =     all roots in [a, b] → [-1; 1]
integral(x^2, x, 0, 3) =       9   (adaptive Gauss–Kronrod)
diff(x^3, x, 2) =              12  (or diff(f, x) at x's current value)
sum(k^2, k, 1, 10) =           385 (also product)
polyroots([2; -3; 1]) =        roots of 2 - 3x + x² → [1; 2]
```

Units flow through: `solve(5 kN - 2 kN/m*x, x, 0 m, 10 m)` gives `2.5 m`.

```
x := 1; y := 2                                         start values (with units if any)
find([x^2 + y^2 == 25; y == x + 1], [x; y]) =          [3; 4]  (Levenberg–Marquardt)
odesolve(-y, t, y, 1, 0, 1) =                          101×2 table of t and y (adaptive RK45)
odesolve(f, t, y, y0, t0, t1, n)                       n steps in the table
rkfixed(f, t, y, y0, t0, t1, n) =                      fixed-step RK4
```

Solve block: `given` alone opens it; each `==`, `<`, `>`, `<=`, `>=` statement below it is a
condition (no result); `find(x, y)` solves them and ends the block. Inequalities choose between
solutions and do not count as equations:

```
x := 1; y := 2
given
x^2 + y^2 == 25
y == x + 1
x < 0
find(x, y) =                                           [-4; -3]
```

`odesolve`/`rkfixed` take a vector y for a system; f must be in y's unit per t's unit.
`expand`, `factor`, `simplify` with `=` give the value of their argument; `substitute(f, x, v) =`
evaluates f with x = v.

### Symbolic algebra (`→`)

End a statement with `→` (or type `->`) instead of `=` to get an exact, symbolic result.
Undefined names stay as symbols; defined variables are replaced by their values; user
functions are expanded; numbers are kept as exact fractions and roots.

```
2*x + 3*x - y ->                       5*x - y
1/3 + 1/6 ->                           1/2
sqrt(8) ->                             2*sqrt(2)
expand((u + v)^3) ->                   u^3 + 3*u^2*v + 3*u*v^2 + v^3
factor(x^3 - 7*x + 6) ->               (x - 2)*(x - 1)*(x + 3)
diff(x^2*sin(x), x) ->                 x^2*cos(x) + 2*x*sin(x)
diff(x^3, x, 2) ->                     12   (derivative at x = 2)
integral(3*x^2 + 2/x, x) ->            x^3 + 2*ln(x)   (antiderivative, no constant)
integral(x^2, x, 0, 3) ->              9
solve(x^2 - 2*x == 1, x) ->            [1 - sqrt(2); 1 + sqrt(2)]
solve(a*x + b, x) ->                   -b/a
substitute(x^2 + y, x, 3) ->           y + 9
(2 + 3i)*(1 - i) ->                    5 + i
```

- `solve(f, x) →` is exact for polynomials (after clearing denominators) up to degree 4
  (cubics by Cardano's formula, or `2·cos(…)` when all three roots are real; quartics as a
  quadratic in x² or by Ferrari's method) and for any degree with rational roots. Quartic roots
  longer than about 600 characters, and higher degrees, are given as decimals. For
  non-polynomial equations use the numeric `solve(f, x, a, b) =`.
- `solve([eq1; eq2], [x; y]) →` solves a linear system exactly (Cramer's rule), with symbols too.
- Matrices work with `→`: `[a, b; c, d]^T`, `A*B`, `A^n`, `det`, `inverse`, `trace`
  (determinants up to 6×6, inverses up to 5×5).
- `integral(f, x) →` handles polynomials, powers, `1/x`, `e^(ax+b)`, `sin`/`cos`/`sinh`/`cosh`
  of a linear argument, and sums of these.
- The 2-argument `integral` only works with `→`.

## Plots

```
vnomen-cli plot "sin(x)" "x^2/10" --from "-2*π" --to "2*π" --svg wave.svg
# sin(x): 241 points in 1 piece(s)
# x^2/10: 241 points in 1 piece(s)
# x from -6.28… to 6.28…, y from -0.24… to 4.18…
# wrote wave.svg
```

- Each argument (or each `;`-separated part) is one trace: an expression in `x`, the name of
  a one-parameter function (`f` means `f(x)`), or a matrix of points — N×2 rows of (x, y),
  or a vector of y values at x = 1, 2, ….
- Arguments containing `:=` are definitions run first: `vnomen-cli plot "f(x) := 1/(x-1)" f`.
- Options: `--from A --to B` (x range, expressions allowed), `--ymin C --ymax D` (fixed y;
  otherwise fitted to the curves, ignoring poles), `--size 600x400`, `--svg FILE`,
  `--json` (the sampled points).
- Sampling is adaptive (more points where the curve bends) and leaves a gap where the
  function is undefined or jumps, so `tan(x)` and `1/x` are drawn correctly.
- In a script for `eval`/`run`, a plot is a line `@plot sin(x); cos(x) | -5, 5` (traces, then
  optionally `| x_min, x_max[, y_min, y_max]`); it sees the definitions above it.
- Exit code 1 if a trace has an error (e.g. an undefined function).

`--surface` or `--contour` draws one function of `x` and `y` (or a matrix of heights: columns along x, rows
along y) in space, or as lines of equal height:

```
vnomen-cli plot --surface "sin(x)*cos(y)" --from -3 --to 3 --floor --svg waves.svg
vnomen-cli plot --contour "x*y" --from -3 --to 3 --levels -4,-2,0,2,4 --svg saddle.svg
```

- `--from`/`--to` is the x range, `--ymin`/`--ymax` the y range (without them as x), `--zmin`/`--zmax` the
  heights shown; `--z-title`, `--z-unit` as for the other axes.
- Surface: `--turn` and `--tilt` in degrees (−60 and 30), `--floor` for contour lines on the floor.
- Contour: `--levels` for the heights of the lines, `--lines` for no colours between them.
- In a script: `@surface x*y | -2, 2, -1, 1` and `@contour …` (x range, then y range).

`--json` output:

```json
{ "traces": [ { "label": "sin(x)", "segments": [[[-6.28, 0.0], [-6.23, 0.05], …]] } ],
  "x_range": [-6.28, 6.28], "y_range": [-1.12, 1.12] }
```

`segments` are the connected pieces of each curve; traces drawn with dots have `"markers": true`,
and a scatter (dots only) also has `"line": false`; a failed trace has `"error"` instead of points.

A plot region's `styles` (in a `.vnomen` file and in `add_region` / `update_region`) sets how each
trace is drawn, in order: `"auto"` (a line; point data of 30 points or fewer also gets dots),
`"line"`, `"dots"` (a scatter plot) or `"both"`. For example
`{"kind": "plot", "traces": ["P", "2*x"], "styles": ["dots"], "x_min": 0, "x_max": 5}`.

A table region has rows of `cells`. A cell is text, or a formula beginning with `=` that uses the names
defined above it; a comparison shows OK or NOT OK. `columns` sets `width` (points) and `align`
(`"left"`, `"center"`, `"right"`) for each column:
`{"kind": "table", "cells": [["Case", "M"], ["LC1", "=M_u = kN*m"]], "columns": [{"width": 90}, {"width": 110, "align": "right"}]}`.

## JSON output

`--json` prints an array with one object per statement:

```json
[
  { "id": 0, "input": "x := 2", "kind": "define", "name": "x", "value": 2.0, "display": "2" },
  { "id": 1, "input": "x^10 =", "kind": "eval", "value": 1024.0, "display": "1024", "text": "x^10 = 1024" },
  { "id": 2, "input": "5 kN/(2 m^2) = kPa", "kind": "eval", "value": 2.5, "display": "2.5",
    "unit": "kPa", "text": "5 kN/(2 m^2) = 2.5 kPa" },
  { "id": 3, "input": "1/0 =", "kind": "error",
    "error": { "message": "division by zero", "span": { "start": 2, "end": 3 } } }
]
```

- `kind`: `define` | `function` | `eval` | `symbolic` | `plot` | `table` | `include` | `empty` | `error`
- `check` is `true` (OK) or `false` (NOT OK) for a comparison; `value` is then 1 or 0.
- `included` lists what an `include` brought in: `name`, `kind` (`variable`, `function`, `unit`), `head`
  and `value`, as text.
- Plot regions (`@plot` lines): `plot` holds the sampled traces and ranges, as above; trace
  errors are also summed up in `error`.
- Symbolic results (`→`): `symbolic` holds the result in input syntax, e.g. `"3*x^2"`;
  several solutions are a column, `"[2; 3]"`.
- `unit`: unit of `value`/`display` in input syntax (absent for plain numbers); `text` is the whole
  result line, ready to quote.
- Complex results: `value` is the real part and `imag` the imaginary part; `display` is `"3 + 4i"`.
- Matrix results: `display` is `"[1, 2; 3, 4]"`, `matrix` holds the numbers row by row (when all
  are real) and `cells` the formatted cells. A shared unit is in `unit`; if the elements have
  different units, each cell carries its own (`"2 m"`) and `unit` is absent.
- `span` gives character positions (0-based) of the problem in `input`.
- `repl --json` prints one JSON object per line (JSON Lines), which suits tool-calling agents.

## Worksheet files (`.vnomen`)

A `.vnomen` file is the worksheet the app saves: pretty-printed JSON, safe to read and write from
scripts. Regions are evaluated top-to-bottom, then left-to-right, by their `y`/`x` position (points).

```json
{
  "app": "vNomen",
  "file_version": 1,
  "regions": [
    { "id": 0, "x": 0.0, "y": 0.0,  "kind": { "type": "math", "source": "F := 12 kN" } },
    { "id": 1, "x": 0.0, "y": 30.0, "kind": { "type": "text", "text": "Beam check" } },
    { "id": 2, "x": 0.0, "y": 60.0, "kind": { "type": "plot", "traces": ["sin(x)"], "x_min": -3.0, "x_max": 3.0,
                                              "y_min": -1.5, "y_max": 1.5, "width": 360.0, "height": 240.0,
                                              "grid": true, "legend": true } }
  ],
  "format": { "decimals": 6, "sci_above": 1e12, "sci_below": 1e-4, "units": "kn_m" }
}
```

`format` and every plot field except `traces`, `x_min`, `x_max` may be left out (no `y_min`/`y_max`
means the y range fits the curves). `format.units` is left out for SI; older versions of vNomen ignore
it and show results in SI.

`file_version` is 2 for a worksheet with a table, or a surface or contour plot, or a plot with axis units or a second y-axis; vNomen
0.3 and older refuse it. All others stay at 1.

A plot may also have `x_title`, `y_title`, `y2_title`, `x_unit`, `y_unit`, `y2_unit`, `x_log`, `y_log`,
`y2_log`, `y2_min`, `y2_max`, `right` (for each trace: `true` reads it on the second y-axis) and `labels`
(for each trace, the names of its points: `"LC1; LC2"`).

`"form": "surface"` or `"contour"` draws the first trace, a function of `x` and `y`, over `x_min` … `y_max`.
`"surface"` then holds, all optional: `z_title`, `z_unit`, `z_min`, `z_max`, `turn`, `tilt`, `zoom`, `mesh`,
`floor`, `fineness` (pieces along each axis), `level_count`, `levels` (`[0, 5, 10]`), `filled`, `labels`,
`scale`. Its result has `"mesh"` instead of segments: `z_range`, and `cells` as lists of corners `[x, y, z]`
(with `serve`, only when it was started with `--plot-points`).
vNomen 0.5 and older show an error in such a plot.

Optional `"report"` is the header and footer:
`{"project": "Bridge 4", "title": "Pier cap", "author": "…", "date": "2026-12-23", "header": ["{project}", "{title}", "{date}"], "footer": ["{author}", "{file}", "page {page} of {pages}"]}`.
Without `date` it is today. `"header_off": true` or `"footer_off": true` keeps the texts without showing
them.

Each region needs an `id` of its own; a second one with the same id gets a new one when the file is read.

Optional `"sections"` split the page with lines at page heights `y` (sorted; the first is at 0):
`[{"y": 0, "title": "Input"}, {"y": 580, "title": "Design", "excluded": true}, {"y": 3850, "collapsed": true}]`.
A region belongs to the last section whose `y` is at or above its own `y`. Regions in an `excluded`
section are not calculated (no results); `collapsed` only folds the section away in the app.

In plot point lists (N×2 matrices) a row `[NaN, NaN]` breaks the line, so one trace can hold several
separate shapes; `examples/rc_beam_smf.vnomen` draws a beam section and its rebar this way. A file with another
`app` or a newer `file_version` is refused with a clear message. The easiest way to make one is
`vnomen-cli export script.txt sheet.vnomen` — script lines are laid out one under another, each as tall
as its math needs.

## HTML export

`vnomen-cli export sheet.vnomen sheet.html` (or File → Export as web page in the app) writes one
self-contained HTML page: math as MathML (2-D fractions, roots, powers, matrices — rendered by any
modern browser), results with units, errors in red, and plots as inline SVG, at the same places as
on the worksheet page. Print it from the browser to get a PDF.

## Word export

`vnomen-cli export sheet.vnomen sheet.docx` (or File → Export as Word document in the app) writes a
Word document that Word, LibreOffice and Google Docs open:

- every formula is a real Office Math equation, editable in Word, with its result
  (Formula – Substitution – Answer regions become lined-up rows);
- a region alone on its line is a paragraph, indented to where it sits; regions side by side
  become a table without borders;
- text keeps its fonts, bold, italic, underline, super/subscript, alignment and line spacing;
- tables are Word tables, with their heading rows repeated on each page;
- the header and footer are Word's own, with page numbers;
- pictures and plots are PNG images (plots at 288 dpi);
- regions in folded sections are left out; paper size, orientation and margins carry over.

Copying regions in the app (Ctrl+C or right-click → Copy) also puts them on the clipboard as
equations: pasted into Word, each formula arrives as an editable equation; other programs get
plain text such as `M := F·L/4 = 15 kN·m`.

## Exit codes

`0` all statements OK · `1` at least one statement had an error · `2` usage error.

## Server mode for programs and AI agents

`vnomen-cli serve` keeps one worksheet in memory between requests, so definitions made earlier stay
visible to later calculations. It reads stdin and writes stdout, one message per line.

### JSON lines (`vnomen-cli serve --stdio`)

Send one JSON object per line; each gets exactly one JSON object back, on one line. `id` is optional
and is echoed (any JSON value). `ok` is `false` when the command failed *or* any statement in it had an
error; `error` then holds the first message.

```text
→ {"id":1,"cmd":"define","expr":"F := 12 kN; L := 5 m"}
← {"id":1,"ok":true,"region_ids":[0,1],"results":[{"id":0,"input":"F := 12 kN","kind":"define","name":"F","value":12000.0,"unit":"N",…},…]}
→ {"id":2,"cmd":"eval","expr":"F*L/4 = kN*m"}
← {"id":2,"ok":true,"result":"15 kN*m","results":[{"kind":"eval","value":15.0,"unit":"kN*m","text":"F*L/4 = 15 kN*m",…}]}
→ {"id":3,"cmd":"eval","expr":"diff(x^3, x) ->"}
← {"id":3,"ok":true,"result":"3*x^2","results":[…]}
→ {"id":4,"cmd":"eval","expr":"F + L ="}
← {"id":4,"ok":false,"error":"F + L =: units do not match: N and m","results":[{"kind":"error","error":{"message":"…","span":{"start":0,"end":5}},…}]}
```

`results` items have the same fields as `--json` output (below). `result` is the value of the last
statement as text: `"15 kN*m"`, `"3*x^2"`, `"[1, 2; 3, 4]"`.

| `cmd` | Parameters | What it does |
|---|---|---|
| `eval` | `expr` | Evaluate statements after the worksheet's definitions. **Nothing is kept.** |
| `define` | `expr` | Append statements to the worksheet (kept); returns `region_ids` and their results |
| `add_region` | `kind`: `math`/`text`/`plot`/`table`; `source` / `text` / `traces`, `x_min`, `x_max`, `y_min?`, `y_max?` / `cells`, `columns?`, `header_rows?`, `borders?`; `x?`, `y?` | Add one region (at the bottom unless `y` is given) |
| `update_region` | `region_id`; `source` (math), `text` (text), plot fields, or for a table its fields or one cell: `row`, `col` (from 1), `text` | Change a region; returns all results |
| `remove_region` | `region_id` | Delete a region; returns all results |
| `list_regions` | — | Every region in evaluation order: `id`, `x`, `y`, `kind` |
| `results` | `region_id?` | Results of the whole worksheet, or of one region |
| `load` | `path` or `text` | Open a `.vnomen` file or script, or parse `text` (script or `.vnomen` JSON). `renumbered` in the reply: how many regions had the id of another one and got a new one |
| `save` | `path?` | Write `.vnomen` (default: the file last loaded or saved) |
| `export` | `path` | Write `.html` (2-D math and plots), `.docx` (Word, editable equations) or `.vnomen` |
| `set_format` | `decimals?`, `sci_above?`, `sci_below?`, `units?` | Number format of results; `units` is `si`, `kn_m`, `n_mm`, `kip_ft` or `kip_in` |
| `set_report` | `project?`, `title?`, `author?`, `date?` (`null`: today), `header?`, `footer?` (`[left, centre, right]`), `standard?` (`true`: the usual texts), `header_off?`, `footer_off?` | Header, footer and project details; only the given fields change |
| `reset` | — | Start an empty worksheet |
| `commands` | — | This list |
| `quit` | — | Answer `{"ok":true}` and exit (end of input also exits) |

Plot results carry labels, ranges and errors but no sampled points; start with
`vnomen-cli serve --stdio --plot-points` to get them.

### MCP (`vnomen-cli serve --mcp`)

The same session as a [Model Context Protocol](https://modelcontextprotocol.io) server (JSON-RPC 2.0
over stdio), so an AI assistant can use vNomen as a tool. Build it once with
`cargo build --release -p cli`, then register `target/release/vnomen-cli` with the arguments
`serve --mcp`. For example, in Claude Code:

```powershell
claude mcp add vnomen -- "C:\path\to\vnomen\target\release\vnomen-cli.exe" serve --mcp
```

or in Claude Desktop's `claude_desktop_config.json`:

```json
{ "mcpServers": { "vnomen": { "command": "C:\path\to\vnomen\target\release\vnomen-cli.exe", "args": ["serve", "--mcp"] } } }
```

Tools: `calculate` (= `eval`), `define`, `worksheet` (= `list_regions`, with each region's result),
`update_region`, `remove_region`, `add_plot`, `add_table`, `load_worksheet`, `save_worksheet`, `export_html`,
`reset`. Each answer has readable text (`F*L/4 = 15 kN*m`) plus the protocol reply as
`structuredContent`; a failed statement sets `isError`. File paths are relative to the folder the
server was started in.
