# Function reference

Every built-in function, with one example and its result as vNomen gives it. Units go through wherever they make
sense; a function that needs a plain number says so when it gets a unit. The same list is in the app, without the
examples: Help → **Syntax** (Shift+F1).

In the table, `/` separates two ways to write a function, and `…` means "and so on".

## Signs and constants

| Write | Meaning |
|---|---|
| `+` `-` `*` `/` `^` | the usual operations; `*` of two vectors of equal length is their scalar product |
| `n!` | factorial |
| `<` `<=` `>` `>=` `==` `!=` | comparisons: 1 or 0 in a formula, OK or NOT OK as a [check](writing-math.md#checks-ok-or-not-ok) |
| `a..b` | the column vector a, a + 1, … b |
| `[1, 2; 3, 4]` | a matrix: `,` next column, `;` next row |
| `A[i, j]`, `v[i]` | an element, counted from 1; `v[i] := x` sets it |
| `A^T`, `A^-1` | transpose and inverse |
| `π` or `pi`, `e`, `i` | 3.14159…, 2.71828… and the imaginary unit |
| `NaN` | "no number": an empty cell, or a break in a list of points |

## Choosing and comparing

| Function | What it gives | Example | Result |
|---|---|---|---|
| `if(c, a, b)` | `a` when `c` is true, otherwise `b`; only the one it needs is calculated | `if(3 > 2, 10 kN, 20 kN) = kN` | `10 kN` |
| `min(a, b, …)` | the smallest argument, or element of a vector | `min(200 mm, 0.15 m) = mm` | `150 mm` |
| `max(a, b, …)` | the largest argument, or element of a vector | `max([3; 9; 4]) =` | `9` |
| `sign(x)` | −1, 0 or 1 | `sign(-7 kN) =` | `-1` |
| `abs(x)` | absolute value; of a complex number its length | `abs(3 + 4i) =` | `5` |

## Roots, powers and logarithms

| Function | What it gives | Example | Result |
|---|---|---|---|
| `sqrt(x)` | square root; a unit is rooted too | `sqrt(16 m^2) =` | `4 m` |
| `cbrt(x)` | cube root | `cbrt(27) =` | `3` |
| `root(x, n)` | n-th root | `root(16, 4) =` | `2` |
| `hypot(a, b)` | √(a² + b²) | `hypot(3 kN, 4 kN) = kN` | `5 kN` |
| `exp(x)` | e to the power x | `exp(1) =` | `2.718282` |
| `ln(x)` | natural logarithm | `ln(e^2) =` | `2` |
| `log(x)` / `log(x, b)` | logarithm to base 10, or to base b | `log(8, 2) =` | `3` |

## Rounding and remainders

| Function | What it gives | Example | Result |
|---|---|---|---|
| `round(x)` / `round(x, n)` | rounded to a whole number, or to n decimals | `round(2.36, 1) =` | `2.4` |
| `floor(x)` | rounded down | `floor(2.7) =` | `2` |
| `ceil(x)` | rounded up | `ceil(2.1) =` | `3` |
| `trunc(x)` | without its decimals: towards zero | `trunc(-2.7) =` | `-2` |
| `mod(a, b)` | remainder of a/b, with the sign of b | `mod(17, 5) =` | `2` |

## Angles and trigonometry

| Function | What it gives | Example | Result |
|---|---|---|---|
| `sin(x)` | sine; `x` in radians, or with an angle unit | `sin(30 deg) =` | `0.5` |
| `cos(x)` | cosine | `cos(60 deg) =` | `0.5` |
| `tan(x)` | tangent; an error at 90°, where it has no value | `tan(45 deg) =` | `1` |
| `asin(x)` | angle with this sine, in radians | `asin(0.5) = deg` | `30 deg` |
| `acos(x)` | angle with this cosine | `acos(0.5) = deg` | `60 deg` |
| `atan(x)` | angle with this tangent | `atan(1) = deg` | `45 deg` |
| `atan2(y, x)` | angle of the point (x, y), in the right quadrant | `atan2(1, -1) = deg` | `135 deg` |
| `sinh(x)` | hyperbolic sine | `sinh(1) =` | `1.175201` |
| `cosh(x)` | hyperbolic cosine | `cosh(1) =` | `1.543081` |
| `tanh(x)` | hyperbolic tangent | `tanh(1) =` | `0.761594` |
| `deg(x)` | radians to a number of degrees | `deg(π) =` | `180` |
| `rad(x)` | a number of degrees to radians | `rad(180) =` | `3.141593` |

## Temperature

| Function | What it gives | Example | Result |
|---|---|---|---|
| `fahrenheit(c)` | °F from a number of °C | `fahrenheit(20) =` | `68` |
| `celsius(f)` | °C from a number of °F | `celsius(212) =` | `100` |

## Complex numbers

| Function | What it gives | Example | Result |
|---|---|---|---|
| `re(z)` | real part | `re(3 + 4i) =` | `3` |
| `im(z)` | imaginary part | `im(3 + 4i) =` | `4` |
| `conj(z)` | complex conjugate | `conj(3 + 4i) =` | `3 - 4i` |
| `arg(z)` | angle, in radians | `arg(1i) =` | `1.570796` |

## Steps and loops

| Function | What it gives | Example | Result |
|---|---|---|---|
| `line(a, b, …)` | runs its steps in order and gives the last; `:=` inside makes local values | `line(a := 2, b := a + 1, a*b) =` | `6` |
| `for(i, 1..n, body)` | repeats `body` for each `i`, and gives the last value | `line(s := 0, for(i, 1..4, s := s + i), s) =` | `10` |
| `while(cond, body)` | repeats `body` as long as `cond` is true | `line(n := 1, while(n < 100, n := 2*n), n) =` | `128` |

## Sums, derivatives and integrals

| Function | What it gives | Example | Result |
|---|---|---|---|
| `sum(v)` / `sum(f, i, a, b)` | sum of the elements, or of `f` for i = a … b | `sum(k^2, k, 1, 10) =` | `385` |
| `product(v)` / `product(f, i, a, b)` | product of the elements, or of `f` for i = a … b | `product(k, k, 1, 5) =` | `120` |
| `diff(f, x)` / `diff(f, x, at)` | derivative at the value `x` has, or at `at` | `diff(x^3, x, 2) =` | `12` |
| `integral(f, x, a, b)` | definite integral over `x` from a to b | `integral(x^2, x, 0, 3) =` | `9` |

## Equations

| Function | What it gives | Example | Result |
|---|---|---|---|
| `solve(f, x)` / `solve(f, x, a, b)` | the `x` where `f` is 0, or where `lhs == rhs`; with a and b, every root between them | `solve(x^2 == 9, x, 0, 10) =` | `3` |
| `find([eq1; eq2], [x; y])` | the unknowns of several equations, from their values above | `x := 1; y := 1; find([x + y == 5; x - y == 1], [x; y]) =` | `[3; 2]` |
| `polyroots(c)` | roots of c[1] + c[2]·x + c[3]·x² + … | `polyroots([6; -5; 1]) =` | `[2; 3]` |
| `lsolve(A, b)` | the x of the linear system A·x = b | `lsolve([2, 1; 1, 3], [5; 10]) =` | `[1; 3]` |
| `odesolve(f, t, y, y0, t0, t1)` | solves y′ = f(t, y): a table of t and y; a last argument sets the number of steps | `S := odesolve(-y, t, y, 1, 0, 1); S[101, 2] =` | `0.367879` |
| `rkfixed(f, t, y, y0, t0, t1, n)` | the same with n fixed Runge–Kutta steps | `R := rkfixed(-y, t, y, 1, 0, 1, 10); R[11, 2] =` | `0.36788` |

## Algebra (with →)

| Function | What it gives | Example | Result |
|---|---|---|---|
| `expand(f)` | multiplies out | `expand((x + 1)^2) ->` | `x^2 + 2*x + 1` |
| `factor(f)` | factors of a polynomial | `factor(x^2 - 5*x + 6) ->` | `(x - 3)*(x - 2)` |
| `simplify(f)` | a simpler form | `simplify(2*x + 3*x - x) ->` | `4*x` |
| `substitute(f, x, v)` | `f` with `v` in the place of `x` | `substitute(x^2 + y, x, 3) ->` | `y + 9` |

## Making matrices and vectors

| Function | What it gives | Example | Result |
|---|---|---|---|
| `range(a, b)` / `range(a, b, step)` | column vector a, a + step, … b; `a..b` for steps of 1 | `range(0, 1, 0.25) =` | `[0; 0.25; 0.5; 0.75; 1]` |
| `matrix(rows, cols)` | zeros | `matrix(2, 3) =` | `[0, 0, 0; 0, 0, 0]` |
| `identity(n)` | ones on the diagonal, zeros beside it | `identity(2) =` | `[1, 0; 0, 1]` |
| `augment(A, B, …)` | side by side | `augment([1; 2], [3; 4]) =` | `[1, 3; 2, 4]` |
| `stack(A, B, …)` | one on top of the other | `stack([1, 2], [3, 4]) =` | `[1, 2; 3, 4]` |
| `READCSV("file.csv")` | a matrix from a CSV file | `READCSV("loads.csv") =` | `[1, 250000 N; 2, 310000 N]` |

## Parts of a matrix

| Function | What it gives | Example | Result |
|---|---|---|---|
| `rows(A)` | number of rows | `rows([1, 2, 3; 4, 5, 6]) =` | `2` |
| `cols(A)` | number of columns | `cols([1, 2, 3; 4, 5, 6]) =` | `3` |
| `length(A)` | number of elements | `length([1, 2, 3; 4, 5, 6]) =` | `6` |
| `row(A, i)` | row i | `row([1, 2; 3, 4], 2) =` | `[3, 4]` |
| `col(A, j)` | column j, as a vector | `col([1, 2; 3, 4], 2) =` | `[2; 4]` |
| `submatrix(A, r1, r2, c1, c2)` | rows r1 to r2 of columns c1 to c2 | `submatrix([1, 2, 3; 4, 5, 6], 1, 2, 2, 3) =` | `[2, 3; 5, 6]` |
| `sort(v)` | ascending | `sort([3; 1; 2]) =` | `[1; 2; 3]` |
| `reverse(v)` | last element first | `reverse([3; 1; 2]) =` | `[2; 1; 3]` |

## Matrix calculations

| Function | What it gives | Example | Result |
|---|---|---|---|
| `det(A)` | determinant | `det([4, 7; 2, 6]) =` | `10` |
| `inverse(A)` | inverse, also `A^-1` | `inverse([4, 7; 2, 6]) =` | `[0.6, -0.7; -0.2, 0.4]` |
| `transpose(A)` | rows become columns, also `A^T` | `transpose([1, 2; 3, 4]) =` | `[1, 3; 2, 4]` |
| `trace(A)` | sum of the diagonal | `trace([4, 7; 2, 6]) =` | `10` |
| `norm(v)` | length of a vector | `norm([3; 4] m) =` | `5 m` |
| `cross(a, b)` | cross product of two vectors with 3 elements | `cross([1; 0; 0], [0; 1; 0]) =` | `[0; 0; 1]` |

## Statistics

| Function | What it gives | Example | Result |
|---|---|---|---|
| `mean(v)` | average | `mean([2; 4; 9]) =` | `5` |
| `median(v)` | middle value | `median([2; 4; 9]) =` | `4` |
| `stdev(v)` | sample standard deviation (n − 1) | `stdev([2; 4; 9]) =` | `3.605551` |
| `var(v)` | sample variance (n − 1) | `var([2; 4; 9]) =` | `13` |
| `percentile(v, p)` | p-th percentile, p from 0 to 100, interpolated | `percentile([1; 2; 3; 4], 50) =` | `2.5` |
| `count(v)` | how many elements are numbers; NaN is not counted | `count([2; NaN; 9]) =` | `2` |

## Reading tables

| Function | What it gives | Example | Result |
|---|---|---|---|
| `linterp(vx, vy, x)` | straight lines between the points; vx ascending | `linterp([0; 10; 20], [1; 3; 9], 15) =` | `6` |
| `cspline(vx, vy, x)` | a smooth curve through the points (natural cubic spline) | `cspline([0; 10; 20], [1; 3; 9], 15) =` | `5.625` |
| `linterp2(vx, vy, M, x, y)` | between the points of a two-way table, M[i, j] at (vx[i], vy[j]) | `linterp2([0; 1], [0; 1], [1, 2; 3, 4], 0.5, 0.5) =` | `2.5` |
| `lookup(x, vx, vy)` | vy of the last vx that is not above x: a band | `lookup(12, [0; 10; 20], [1; 3; 9]) =` | `3` |
| `vlookup(x, M, j)` | column j of the last row whose first cell is not above x | `vlookup(12, [0, 1; 10, 3; 20, 9], 2) =` | `3` |

More about [solving, tables of values and symbolic math](functions-matrices.md).

Next: [Text, tables, sections and pages](text-and-layout.md).
