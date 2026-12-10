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

While editing a matrix, the Matrix tab adds or removes the row or column at the cursor.

## Programming

- `line(a := 1, b := a + 2, a*b)` runs its steps in order, and its value is the last one.
- `for(i, 1..n, body)` and `while(cond, body)` repeat.

Inside `line`, `:=` makes local values. Together these build anything from a sum over bar layers to
a list of points for a drawing (see the RC examples).

## Solving and calculus (numbers)

| Write | Gives |
|---|---|
| `solve(f(x), x, a, b)` | the x between a and b where f(x) = 0 (also `lhs == rhs`) |
| `polyroots([c0, c1, c2])` | all roots of a polynomial |
| `integral(f(x), x, a, b)` | definite integral |
| `diff(f(x), x, at)` | derivative at a point |
| `sum(f(i), i, 1, n)`, `product(…)` | sums and products |

Units work in all of them: `solve(M_n(c) - M_u, c, 10 mm, 500 mm)` gives a depth in mm.

## Symbolic math (→)

End a formula with `→` (type `->` or Ctrl+.) to get an exact result instead of a number:

```
diff(x^3, x) →           3·x²
expand((a + b)^2) →      a² + 2·a·b + b²
factor(x^2 - 1) →        (x − 1)·(x + 1)
solve(x^2 - 4, x) →      [−2; 2]
integral(x^2, x) →       x³/3
```

The **Solve** tab has buttons for these.

The full list of built-in functions is in Help → **Syntax** (Shift+F1).

Next: [Text, pictures, sections and pages](text-and-layout.md).
