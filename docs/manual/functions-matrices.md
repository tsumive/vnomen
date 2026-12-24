# Functions, matrices and solving

![A function and a matrix with its inverse](img/functions-matrices.gif)

## Your own functions

```
f(x) := x^2 - 3*x          f(5) =        →  10
A_req(M) := M/(φ*f_y*0.9*d)
```

Functions can have several arguments and call each other. They can also recurse:
`fact(n) := if(n <= 1, 1, n*fact(n - 1))`.

## Conditions

- **Comparisons:** `a == b`, `a < b`, `a <= b` and `a != b` give 1 (true) or 0 (false).
- **Choosing a value:** `if(c, a, b)` gives `a` when `c` is true and `b` otherwise. Only the branch it needs is calculated.
- **Largest and smallest:** `max(a, b, …)` and `min(a, b, …)` keep units, which suits code limits such as `s := min(d/4, 6*d_b, 150 mm)`.

## Matrices and vectors

| Write | Meaning |
|---|---|
| `[1, 2; 3, 4]` | a matrix: `,` next column, `;` next row (or **Ctrl+M** for an empty 2×2) |
| `A[2, 1]` | element in row 2, column 1 (counting from 1) |
| `A^T`, `A^-1`, `det(A)` | transpose, inverse, determinant |
| `A*B`, `A*v` | matrix products |
| `lsolve(A, b)` | solve the linear system A·x = b |
| `1..10`, `range(0, 1, 0.1)` | column vectors of values |
| `stack(A, B)` | A on top of B |
| `READCSV("loads.csv")` | a matrix from a CSV file (see below) |

Elements may have different units; each is then shown with its own.

While editing a matrix, the Matrix tab adds or removes the row or column at the cursor.

## Programming

- `line(a := 1, b := a + 2, a*b)` runs its steps in order, and its value is the last one.
- `for(i, 1..n, body)` and `while(cond, body)` repeat.

Inside `line`, `:=` makes local values. Together these build anything from a sum over bar layers to
a list of points for a drawing (see the RC examples).

## Tables: interpolation and look-up

Design codes are full of tables. Put the column of keys in one vector (ascending) and the values in
another, with units if they have them:

```
h := [0; 100; 200; 300] mm        k := [1.0; 0.9; 0.85; 0.8]
```

| Write | Gives |
|---|---|
| `linterp(h, k, 150 mm)` | straight-line interpolation: 0.875 |
| `cspline(h, k, 150 mm)` | smooth interpolation (a natural cubic spline through the points) |
| `lookup(150 mm, h, k)` | the band the value falls in: k of the last h ≤ 150 mm, 0.9 |
| `vlookup(x, T, j)` | column j of the row of table T whose first cell is the last ≤ x |
| `linterp2(vx, vy, M, x, y)` | a two-way table: M[i, j] belongs to vx[i] and vy[j] |

`linterp`, `cspline` and `lookup` also take a vector of x values and give one result per value.
Interpolation never reaches past the ends of a table: a value outside it is an error that says so, since
reading a design table past its last row is usually a mistake.

## Statistics

`mean(v)`, `median(v)`, `stdev(v)` and `var(v)` (sample, n − 1), `percentile(v, p)` (p from 0 to 100) and
`count(v)` (elements that are numbers, NaN not counted). Units carry through: `stdev` of lengths is a length,
`var` an area.

## Reading a CSV file

```
T := READCSV("pile-tests.csv")
```

- The file name is in quotes and is found next to the worksheet; a full path works too. Spaces in
  the name are fine (`"pile tests 2024.csv"`). Save a new worksheet first, so vNomen knows its folder.
- The separator is found from the file: comma, semicolon or tab. In a file separated by semicolons a
  comma is the decimal point (`1,5`), as many spreadsheets write it.
- Heading rows at the top are skipped, an empty cell is NaN, and a cell may carry a unit (`12 kN`).
- The file is read again at every recalculation, so a changed file shows at once (press F9).

## Definitions from another worksheet

Keep what several calculations share, such as material properties, in one worksheet and bring it in:

```
include "materials.vnomen"
```

Insert → **Include** picks the file for you. The variables, functions and units of that worksheet can
then be used below, under their own names. The region shows how many it brought in, and they are listed
in Variables & units (F3).

- The path is relative to the worksheet's folder, so save the worksheet first.
- **Double-click** the region to open the shared worksheet in a new window. When you save a change there,
  this worksheet recalculates by itself.
- A name that replaces one of yours gives a warning, or an error with **Strict names** on.
- An error in the shared worksheet shows here too, with its file name. So does a check there that fails.
- Worksheets may include others, but not each other in a circle.

## Solving and calculus (numbers)

| Write | Gives |
|---|---|
| `solve(f(x), x, a, b)` | the x between a and b where f(x) = 0 (also `lhs == rhs`) |
| `find([eq1; eq2], [x; y])` | the x and y that satisfy all the equations (see below) |
| `odesolve(f, t, y, y0, t0, t1)` | the solution of y′ = f(t, y): a table of t and y (see below) |
| `polyroots([c0, c1, c2])` | all roots of a polynomial |
| `integral(f(x), x, a, b)` | definite integral |
| `diff(f(x), x, at)` | derivative at a point |
| `\sum`, `\prod` | Σ and Π: type the index, Space, the first and the last value, and the term, each where it stands. In a script: `sum(f(i), i, 1, n)`, `product(…)` |

Units work in all of them: `solve(M_n(c) - M_u, c, 10 mm, 500 mm)` gives a depth in mm.

### Several equations at once

`find` solves a system of equations, linear or not. Give the start values above it, with their units;
`find` starts there and gives the solution as a vector:

```
x := 1 m       N := 100 kN
find([N*x == 30 kN*m; N + 200 kN/m*x == 160 kN], [N; x]) =   →  [100000 N; 0.3 m]
```

Each equation is `lhs == rhs`, or an expression that should be 0. A different start can lead to a
different solution; when no solution is found, try other start values.

The same system can be written as a **solve block**, one equation per region, which reads better in a
report:

```
x := 1      y := 2          start values
given
x^2 + y^2 == 25
y == x + 1
x < 0
find(x, y) =        →  [−4; −3]
```

- `given` alone in a region opens the block (`Given` works too).
- Each equation (`==`) or inequality (`<`, `>`, `<=`, `>=`) below it, up to `find`, is a condition.
  Conditions show no result of their own.
- `find(x, y)` names the unknowns and ends the block: `sol := find(x, y)` keeps the answer.
- Inequalities pick between solutions: above, `x < 0` chooses the second crossing of the circle and
  the line. They do not count as equations, so a block needs as many equations as unknowns.
- A second `given` further down starts a new block.

### Differential equations

`odesolve(f, t, y, y0, t0, t1)` solves y′ = f(t, y) from y(t0) = y0 up to t1. The result is a table with
101 rows: t in the first column, y in the next. Add a last argument for another number of steps.

```
g := 9.81 m/s^2     c := 0.5/s
S := odesolve(g - c*v, t, v, 0 m/s, 0 s, 10 s)
linterp(col(S, 1), col(S, 2), 4 s) =      →  16.965 m/s
```

- For a system, make y a vector and f a vector: `odesolve([u[2]; -ω^2*u[1]], t, u, [x0; v0], 0 s, 5 s)`.
- `odesolve` adapts its step to the accuracy needed; `rkfixed(f, t, y, y0, t0, t1, n)` takes exactly n
  Runge–Kutta (RK4) steps.
- Units are checked: f must be in the unit of y per unit of t.

## Symbolic math (→)

End a formula with `→` (type `->` or Ctrl+.) to get an exact result instead of a number:

```
diff(x^3, x) →           3·x²
expand((a + b)^2) →      a² + 2·a·b + b²
factor(x^2 - 1) →        (x − 1)·(x + 1)
solve(x^2 - 4, x) →      [−2; 2]
integral(x^2, x) →       x³/3
```

- **Polynomials up to degree 4** are solved exactly: `solve(x^3 - 2, x) →` gives the cube root of 2 and two
  complex roots. Three real roots of a cubic come in the form `2·cos(…)`. When the exact roots of a quartic
  would fill several lines, they are given as decimals instead.
- **Linear systems:** `solve([2*x + y == 5; x - y == 1], [x; y]) →` gives `[2; 1]`, with symbols too
  (`solve([a*x + y == 1; x - y == 0], [x; y]) →` gives `[1/(a + 1); 1/(a + 1)]`).
- **Matrices:** `→` works with matrices of symbols: `[a, b; c, d]^T`, products, powers, `det`,
  `inverse`, `trace`. For example `det([a, b; c, d]) →` gives `a·d − b·c`. Symbolic determinants go up
  to 6×6 and inverses up to 5×5.
- `expand`, `factor`, `simplify` and `substitute` with `=` instead of `→` give the value, using the
  variables defined above: `x := 2`, `expand((x + 1)^2) =` gives 9.

The **Solve** tab has buttons for these.

Every built-in function, with an example: [Function reference](functions.md). In the app: Help → **Syntax** (Shift+F1).

Next: [Text, tables, sections and pages](text-and-layout.md).
