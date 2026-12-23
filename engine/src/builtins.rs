//! Built-in functions. Angles are in radians (`30 deg` converts).

use crate::units::{DIMENSIONLESS, Dim, Quantity, dim_pow, dim_text};
use crate::value::{MAX_ELEMENTS, Matrix, Scalar, Value, unit_name};

pub struct BuiltinInfo {
    pub name: &'static str,
    pub signature: &'static str,
    pub description: &'static str,
}

/// All built-ins, for help text, palettes and auto-complete.
/// `if` is special (lazy) and is handled in the evaluator.
pub const BUILTINS: &[BuiltinInfo] = &[
    BuiltinInfo {
        name: "if",
        signature: "if(cond, a, b)",
        description: "a when cond ≠ 0, otherwise b (lazy)",
    },
    BuiltinInfo {
        name: "sin",
        signature: "sin(x)",
        description: "sine (radians)",
    },
    BuiltinInfo {
        name: "cos",
        signature: "cos(x)",
        description: "cosine (radians)",
    },
    BuiltinInfo {
        name: "tan",
        signature: "tan(x)",
        description: "tangent (radians)",
    },
    BuiltinInfo {
        name: "asin",
        signature: "asin(x)",
        description: "inverse sine",
    },
    BuiltinInfo {
        name: "acos",
        signature: "acos(x)",
        description: "inverse cosine",
    },
    BuiltinInfo {
        name: "atan",
        signature: "atan(x)",
        description: "inverse tangent",
    },
    BuiltinInfo {
        name: "atan2",
        signature: "atan2(y, x)",
        description: "angle of point (x, y)",
    },
    BuiltinInfo {
        name: "sinh",
        signature: "sinh(x)",
        description: "hyperbolic sine",
    },
    BuiltinInfo {
        name: "cosh",
        signature: "cosh(x)",
        description: "hyperbolic cosine",
    },
    BuiltinInfo {
        name: "tanh",
        signature: "tanh(x)",
        description: "hyperbolic tangent",
    },
    BuiltinInfo {
        name: "sqrt",
        signature: "sqrt(x)",
        description: "square root",
    },
    BuiltinInfo {
        name: "cbrt",
        signature: "cbrt(x)",
        description: "cube root",
    },
    BuiltinInfo {
        name: "root",
        signature: "root(x, n)",
        description: "n-th root",
    },
    BuiltinInfo {
        name: "exp",
        signature: "exp(x)",
        description: "e^x",
    },
    BuiltinInfo {
        name: "ln",
        signature: "ln(x)",
        description: "natural logarithm",
    },
    BuiltinInfo {
        name: "log",
        signature: "log(x) / log(x, b)",
        description: "base-10 or base-b logarithm",
    },
    BuiltinInfo {
        name: "abs",
        signature: "abs(x)",
        description: "absolute value",
    },
    BuiltinInfo {
        name: "sign",
        signature: "sign(x)",
        description: "-1, 0 or 1",
    },
    BuiltinInfo {
        name: "floor",
        signature: "floor(x)",
        description: "round down",
    },
    BuiltinInfo {
        name: "ceil",
        signature: "ceil(x)",
        description: "round up",
    },
    BuiltinInfo {
        name: "round",
        signature: "round(x) / round(x, n)",
        description: "round to n decimals",
    },
    BuiltinInfo {
        name: "trunc",
        signature: "trunc(x)",
        description: "integer part",
    },
    BuiltinInfo {
        name: "fahrenheit",
        signature: "fahrenheit(c)",
        description: "°F from a temperature in °C (plain numbers)",
    },
    BuiltinInfo {
        name: "celsius",
        signature: "celsius(f)",
        description: "°C from a temperature in °F (plain numbers)",
    },
    BuiltinInfo {
        name: "mod",
        signature: "mod(a, b)",
        description: "remainder with the sign of b",
    },
    BuiltinInfo {
        name: "min",
        signature: "min(a, b, ...)",
        description: "smallest argument",
    },
    BuiltinInfo {
        name: "max",
        signature: "max(a, b, ...)",
        description: "largest argument",
    },
    BuiltinInfo {
        name: "hypot",
        signature: "hypot(a, b)",
        description: "sqrt(a² + b²)",
    },
    BuiltinInfo {
        name: "deg",
        signature: "deg(x)",
        description: "radians → degrees",
    },
    BuiltinInfo {
        name: "rad",
        signature: "rad(x)",
        description: "degrees → radians",
    },
    // complex numbers
    BuiltinInfo {
        name: "re",
        signature: "re(z)",
        description: "real part",
    },
    BuiltinInfo {
        name: "im",
        signature: "im(z)",
        description: "imaginary part",
    },
    BuiltinInfo {
        name: "conj",
        signature: "conj(z)",
        description: "complex conjugate",
    },
    BuiltinInfo {
        name: "arg",
        signature: "arg(z)",
        description: "angle of z (radians)",
    },
    // programming (lazy, handled by the evaluator)
    BuiltinInfo {
        name: "line",
        signature: "line(a, b, …)",
        description: "run steps in order, value of the last (x := … allowed)",
    },
    BuiltinInfo {
        name: "for",
        signature: "for(i, 1..n, body)",
        description: "repeat body for each i (value of the last body)",
    },
    BuiltinInfo {
        name: "while",
        signature: "while(cond, body)",
        description: "repeat body while cond ≠ 0",
    },
    // solvers (lazy)
    BuiltinInfo {
        name: "solve",
        signature: "solve(f, x) / solve(f, x, a, b) / solve([eq1; eq2], [x; y]) →",
        description: "x where f = 0 (or lhs == rhs); all roots in [a, b]; with →, exact roots up to degree 4 and linear systems",
    },
    BuiltinInfo {
        name: "find",
        signature: "find([eq1; eq2], [x; y]) / find(x, y) after given",
        description: "solve a system of equations; starts from the values x, y have above. After a region 'given', find(x, y) solves the equations and inequalities written one per region below it",
    },
    BuiltinInfo {
        name: "odesolve",
        signature: "odesolve(f, t, y, y0, t0, t1) / odesolve(f, t, y, y0, t0, t1, n)",
        description: "solve y' = f(t, y) (y a number or a vector): a table of t and y at n + 1 times (adaptive)",
    },
    BuiltinInfo {
        name: "rkfixed",
        signature: "rkfixed(f, t, y, y0, t0, t1, n)",
        description: "solve y' = f(t, y) with n fixed Runge–Kutta (RK4) steps: a table of t and y",
    },
    BuiltinInfo {
        name: "integral",
        signature: "integral(f, x, a, b)",
        description: "definite integral of f over x from a to b",
    },
    BuiltinInfo {
        name: "diff",
        signature: "diff(f, x) / diff(f, x, at)",
        description: "numeric derivative df/dx (at x's value or at 'at')",
    },
    BuiltinInfo {
        name: "sum",
        signature: "sum(v) / sum(f, i, a, b)",
        description: "sum of elements, or of f for i = a..b",
    },
    BuiltinInfo {
        name: "product",
        signature: "product(v) / product(f, i, a, b)",
        description: "product of elements, or of f for i = a..b",
    },
    BuiltinInfo {
        name: "expand",
        signature: "expand(f) →",
        description: "multiply out products and powers (with →; with = the value)",
    },
    BuiltinInfo {
        name: "factor",
        signature: "factor(f) →",
        description: "factor a polynomial (with →; with = the value)",
    },
    BuiltinInfo {
        name: "simplify",
        signature: "simplify(f) →",
        description: "simplify an expression (with →; with = the value)",
    },
    BuiltinInfo {
        name: "substitute",
        signature: "substitute(f, x, v) →",
        description: "replace x by v in f (with →, or the value with =)",
    },
    BuiltinInfo {
        name: "polyroots",
        signature: "polyroots(c)",
        description: "roots of c[1] + c[2]·x + c[3]·x² + …",
    },
    // matrices
    BuiltinInfo {
        name: "READCSV",
        signature: "READCSV(\"file.csv\")",
        description: "a matrix from a CSV file (next to the worksheet); header rows are skipped",
    },
    BuiltinInfo {
        name: "range",
        signature: "range(a, b) / range(a, b, step)",
        description: "column vector a, a+step, …, b (also a..b)",
    },
    BuiltinInfo {
        name: "det",
        signature: "det(A)",
        description: "determinant",
    },
    BuiltinInfo {
        name: "inverse",
        signature: "inverse(A)",
        description: "inverse matrix (also A^-1)",
    },
    BuiltinInfo {
        name: "transpose",
        signature: "transpose(A)",
        description: "transpose (also A^T)",
    },
    BuiltinInfo {
        name: "lsolve",
        signature: "lsolve(A, b)",
        description: "solve the linear system A·x = b",
    },
    BuiltinInfo {
        name: "identity",
        signature: "identity(n)",
        description: "n×n identity matrix",
    },
    BuiltinInfo {
        name: "matrix",
        signature: "matrix(rows, cols)",
        description: "matrix of zeros",
    },
    BuiltinInfo {
        name: "rows",
        signature: "rows(A)",
        description: "number of rows",
    },
    BuiltinInfo {
        name: "cols",
        signature: "cols(A)",
        description: "number of columns",
    },
    BuiltinInfo {
        name: "length",
        signature: "length(A)",
        description: "number of elements",
    },
    BuiltinInfo {
        name: "row",
        signature: "row(A, i)",
        description: "row i as a row vector",
    },
    BuiltinInfo {
        name: "col",
        signature: "col(A, j)",
        description: "column j as a vector",
    },
    BuiltinInfo {
        name: "submatrix",
        signature: "submatrix(A, r1, r2, c1, c2)",
        description: "rows r1..r2, columns c1..c2",
    },
    BuiltinInfo {
        name: "augment",
        signature: "augment(A, B, …)",
        description: "join side by side",
    },
    BuiltinInfo {
        name: "stack",
        signature: "stack(A, B, …)",
        description: "join top to bottom",
    },
    BuiltinInfo {
        name: "trace",
        signature: "trace(A)",
        description: "sum of the diagonal",
    },
    BuiltinInfo {
        name: "norm",
        signature: "norm(v)",
        description: "Euclidean length",
    },
    BuiltinInfo {
        name: "cross",
        signature: "cross(a, b)",
        description: "cross product of 3-vectors",
    },
    BuiltinInfo {
        name: "mean",
        signature: "mean(v)",
        description: "average of the elements",
    },
    BuiltinInfo {
        name: "median",
        signature: "median(v)",
        description: "middle value of the elements",
    },
    BuiltinInfo {
        name: "stdev",
        signature: "stdev(v)",
        description: "sample standard deviation (n − 1)",
    },
    BuiltinInfo {
        name: "var",
        signature: "var(v)",
        description: "sample variance (n − 1)",
    },
    BuiltinInfo {
        name: "percentile",
        signature: "percentile(v, p)",
        description: "p-th percentile (p from 0 to 100), interpolated",
    },
    BuiltinInfo {
        name: "count",
        signature: "count(v)",
        description: "number of elements that are numbers (NaN not counted)",
    },
    // tables
    BuiltinInfo {
        name: "linterp",
        signature: "linterp(vx, vy, x)",
        description: "straight-line interpolation in a table (vx ascending)",
    },
    BuiltinInfo {
        name: "cspline",
        signature: "cspline(vx, vy, x)",
        description: "smooth (natural cubic spline) interpolation in a table",
    },
    BuiltinInfo {
        name: "linterp2",
        signature: "linterp2(vx, vy, M, x, y)",
        description: "interpolation in a 2-D table: M[i, j] at (vx[i], vy[j])",
    },
    BuiltinInfo {
        name: "lookup",
        signature: "lookup(x, vx, vy)",
        description: "vy of the last vx ≤ x (a band of a table)",
    },
    BuiltinInfo {
        name: "vlookup",
        signature: "vlookup(x, M, j)",
        description: "column j of the last row whose first cell ≤ x",
    },
    BuiltinInfo {
        name: "sort",
        signature: "sort(v)",
        description: "elements in ascending order",
    },
    BuiltinInfo {
        name: "reverse",
        signature: "reverse(v)",
        description: "elements in reverse order",
    },
];

/// Call built-in `name` on any values: matrices, complex numbers and real
/// quantities. One-argument functions apply to each element of a matrix
/// (`sin(v)`). Returns `None` if no such built-in exists.
pub fn call_value(name: &str, args: &[Value]) -> Option<Result<Value, String>> {
    is_builtin(name).then(|| call_value_inner(name, args))
}

fn as_matrix(v: &Value) -> Matrix {
    match v {
        Value::Matrix(m) => m.clone(),
        Value::Scalar(s) => Matrix::new(1, 1, vec![*s]),
    }
}

fn count(v: &Value, what: &str) -> Result<usize, String> {
    match v.quantity() {
        Some(q) if q.is_dimensionless() && q.value >= 1.0 && q.value.fract() == 0.0 => {
            Ok(q.value as usize)
        }
        _ => Err(format!("{what} must be a whole number of 1 or more")),
    }
}

/// Elements of a vector (or of any matrix, row by row).
fn elements(v: &Value) -> Vec<Scalar> {
    match v {
        Value::Matrix(m) => m.data.clone(),
        Value::Scalar(s) => vec![*s],
    }
}

/// `a, a+step, …` up to and including `b`.
pub fn make_range(a: &Value, b: &Value, step: Option<&Value>) -> Result<Value, String> {
    let (Some(a), Some(b)) = (a.quantity(), b.quantity()) else {
        return Err("a range needs real numbers: a..b".into());
    };
    if a.dim != b.dim {
        return Err(format!(
            "units do not match: {} and {}",
            unit_name(&a.dim),
            unit_name(&b.dim)
        ));
    }
    let step = match step {
        Some(s) => {
            let s = s.quantity().ok_or("the range step must be a real number")?;
            if s.dim != a.dim {
                return Err("the range step needs the same unit as the range".into());
            }
            s.value
        }
        None => {
            if b.value >= a.value {
                1.0
            } else {
                -1.0
            }
        }
    };
    if step == 0.0 || (b.value - a.value) * step < 0.0 {
        return Err("the range step goes the wrong way (or is zero)".into());
    }
    let n = ((b.value - a.value) / step + 1e-9).floor() + 1.0;
    if n > MAX_ELEMENTS as f64 {
        return Err(format!(
            "range is too long (more than {MAX_ELEMENTS} values)"
        ));
    }
    let data = (0..n as usize)
        .map(|k| Scalar::new(a.value + step * k as f64, 0.0, a.dim))
        .collect();
    Ok(Value::Matrix(Matrix::column(data)))
}

fn sum_of(xs: &[Scalar]) -> Result<Scalar, String> {
    xs.iter().skip(1).try_fold(xs[0], |acc, x| acc.add(*x))
}

fn join(args: &[Value], side_by_side: bool) -> Result<Value, String> {
    let ms: Vec<Matrix> = args.iter().map(as_matrix).collect();
    let mut out = if side_by_side {
        ms[0].clone()
    } else {
        ms[0].transpose()
    };
    for m in &ms[1..] {
        let m = if side_by_side {
            m.clone()
        } else {
            m.transpose()
        };
        if m.rows != out.rows {
            return Err(format!(
                "{} needs matching sizes: {} and {}",
                if side_by_side { "augment" } else { "stack" },
                out.rows,
                m.rows
            ));
        }
        let cols = out.cols + m.cols;
        let mut data = Vec::with_capacity(out.rows * cols);
        for r in 0..out.rows {
            data.extend_from_slice(&out.data[r * out.cols..(r + 1) * out.cols]);
            data.extend_from_slice(&m.data[r * m.cols..(r + 1) * m.cols]);
        }
        out = Matrix::new(out.rows, cols, data);
    }
    Ok(Value::Matrix(if side_by_side {
        out
    } else {
        out.transpose()
    }))
}

fn complex_fn(name: &str, a: &[Scalar]) -> Result<Scalar, String> {
    let unitless = |z: &Scalar| {
        if z.is_dimensionless() {
            Ok(())
        } else {
            Err(format!("{name}: the argument must not have a unit"))
        }
    };
    let ln10 = Scalar::number(std::f64::consts::LN_10);
    match (name, a) {
        ("re", [z]) => Ok(Scalar::new(z.re, 0.0, z.dim)),
        ("im", [z]) => Ok(Scalar::new(z.im, 0.0, z.dim)),
        ("conj", [z]) => Ok(z.conj()),
        ("arg", [z]) => Ok(Scalar::number(z.arg())),
        ("abs", [z]) => Ok(Scalar::new(z.abs(), 0.0, z.dim)),
        ("sqrt", [z]) => z.sqrt(),
        ("exp", [z]) => unitless(z).map(|_| z.exp()),
        ("ln", [z]) => unitless(z).and_then(|_| z.ln()),
        ("log", [z]) => unitless(z).and_then(|_| z.ln()?.div(ln10)),
        ("log", [z, b]) => unitless(z)
            .and_then(|_| unitless(b))
            .and_then(|_| z.ln()?.div(b.ln()?)),
        _ => Err(format!(
            "{name} needs real numbers (it does not accept complex numbers)"
        )),
    }
}

fn call_value_inner(name: &str, args: &[Value]) -> Result<Value, String> {
    let info = BUILTINS
        .iter()
        .find(|b| b.name == name)
        .expect("checked by caller");
    let usage = || {
        format!(
            "wrong number of arguments ({}) — usage: {}",
            args.len(),
            info.signature
        )
    };
    let num = |x: usize| Value::number(x as f64);
    let any_matrix = args.iter().any(|v| matches!(v, Value::Matrix(_)));
    match (name, args) {
        ("det", [a]) => return as_matrix(a).det().map(Value::Scalar),
        ("inverse", [a]) => return as_matrix(a).inverse().map(Value::Matrix),
        ("transpose", [a]) => return Ok(Value::Matrix(as_matrix(a).transpose())),
        ("lsolve", [a, b]) => return as_matrix(a).solve(&as_matrix(b)).map(Value::Matrix),
        ("rows", [a]) => return Ok(num(as_matrix(a).rows)),
        ("cols", [a]) => return Ok(num(as_matrix(a).cols)),
        ("length", [a]) => return Ok(num(as_matrix(a).data.len())),
        ("identity", [n]) => return Matrix::identity(count(n, "n")?).map(Value::Matrix),
        ("matrix", [r, c]) => {
            return Matrix::filled(count(r, "rows")?, count(c, "cols")?, Scalar::number(0.0))
                .map(Value::Matrix);
        }
        ("row", [a, i]) => {
            let m = as_matrix(a);
            let i = count(i, "the row number")?;
            if i > m.rows {
                return Err(format!(
                    "row {i} does not exist (the matrix has {} rows)",
                    m.rows
                ));
            }
            return Ok(Value::Matrix(Matrix::new(
                1,
                m.cols,
                m.data[(i - 1) * m.cols..i * m.cols].to_vec(),
            )));
        }
        ("col", [a, j]) => {
            let m = as_matrix(a);
            let j = count(j, "the column number")?;
            if j > m.cols {
                return Err(format!(
                    "column {j} does not exist (the matrix has {} columns)",
                    m.cols
                ));
            }
            return Ok(Value::Matrix(Matrix::column(
                (0..m.rows).map(|r| m.get(r, j - 1)).collect(),
            )));
        }
        ("submatrix", [a, r1, r2, c1, c2]) => {
            let m = as_matrix(a);
            let (r1, r2) = (count(r1, "r1")?, count(r2, "r2")?);
            let (c1, c2) = (count(c1, "c1")?, count(c2, "c2")?);
            if r1 > r2 || c1 > c2 || r2 > m.rows || c2 > m.cols {
                return Err(format!(
                    "submatrix is outside the {}×{} matrix",
                    m.rows, m.cols
                ));
            }
            let mut data = Vec::new();
            for r in r1 - 1..r2 {
                for c in c1 - 1..c2 {
                    data.push(m.get(r, c));
                }
            }
            return Ok(Value::Matrix(Matrix::new(r2 - r1 + 1, c2 - c1 + 1, data)));
        }
        ("augment", args) if !args.is_empty() => return join(args, true),
        ("stack", args) if !args.is_empty() => return join(args, false),
        ("trace", [a]) => {
            let m = as_matrix(a);
            if m.rows != m.cols {
                return Err("trace needs a square matrix".into());
            }
            let diag: Vec<Scalar> = (0..m.rows).map(|i| m.get(i, i)).collect();
            return sum_of(&diag).map(Value::Scalar);
        }
        ("norm", [a]) => {
            let xs = elements(a);
            let sq: Vec<Scalar> = xs
                .iter()
                .map(|x| Scalar::new(x.abs() * x.abs(), 0.0, crate::units::dim_mul(x.dim, x.dim)))
                .collect();
            return sum_of(&sq)?.sqrt().map(Value::Scalar);
        }
        ("cross", [a, b]) => {
            let (x, y) = (elements(a), elements(b));
            if x.len() != 3 || y.len() != 3 {
                return Err("cross needs two vectors with 3 elements".into());
            }
            let c = |i: usize, j: usize| x[i].mul(y[j]).sub(x[j].mul(y[i]));
            return Ok(Value::Matrix(Matrix::column(vec![
                c(1, 2)?,
                c(2, 0)?,
                c(0, 1)?,
            ])));
        }
        ("sum", [a]) => return sum_of(&elements(a)).map(Value::Scalar),
        ("product", [a]) => {
            let xs = elements(a);
            return Ok(Value::Scalar(
                xs.iter().skip(1).fold(xs[0], |acc, x| acc.mul(*x)),
            ));
        }
        ("mean", [a]) => {
            let xs = elements(a);
            return sum_of(&xs)?
                .div(Scalar::number(xs.len() as f64))
                .map(Value::Scalar);
        }
        ("median" | "stdev" | "var" | "percentile" | "count", _) => {
            return crate::tables::statistic(name, args).unwrap_or_else(|| Err(usage()));
        }
        ("linterp" | "cspline" | "linterp2" | "lookup" | "vlookup", _) => {
            return crate::tables::table_fn(name, args).unwrap_or_else(|| Err(usage()));
        }
        ("sort" | "reverse", [a]) => {
            let m = as_matrix(a);
            let mut xs = m.data.clone();
            if name == "sort" {
                if xs.iter().any(|x| !x.is_real() || x.dim != xs[0].dim) {
                    return Err("sort needs real numbers with the same unit".into());
                }
                xs.sort_by(|p, q| p.re.total_cmp(&q.re));
            } else {
                xs.reverse();
            }
            return Ok(Value::Matrix(Matrix::new(m.rows, m.cols, xs)));
        }
        ("polyroots", [c]) => {
            let xs = elements(c);
            if xs.iter().any(|x| !x.is_dimensionless()) {
                return Err("polyroots needs plain-number coefficients".into());
            }
            return crate::numeric::polyroots(&xs).map(|r| Value::Matrix(Matrix::column(r)));
        }
        ("range", [a, b]) => return make_range(a, b, None),
        ("range", [a, b, s]) => return make_range(a, b, Some(s)),
        ("min" | "max", args) if any_matrix => {
            let xs: Vec<Value> = args.iter().flat_map(elements).map(Value::Scalar).collect();
            return call_value_inner(name, &xs);
        }
        _ => {}
    }
    if matches!(
        name,
        "det"
            | "inverse"
            | "transpose"
            | "lsolve"
            | "rows"
            | "cols"
            | "length"
            | "identity"
            | "matrix"
            | "row"
            | "col"
            | "submatrix"
            | "augment"
            | "stack"
            | "trace"
            | "norm"
            | "cross"
            | "sum"
            | "product"
            | "mean"
            | "sort"
            | "reverse"
            | "polyroots"
            | "range"
    ) {
        return Err(usage());
    }
    if matches!(
        name,
        "line"
            | "for"
            | "while"
            | "solve"
            | "find"
            | "integral"
            | "diff"
            | "odesolve"
            | "rkfixed"
            | "READCSV"
    ) {
        return Err(usage());
    }

    if let Some(sc) = args
        .iter()
        .map(Value::scalar)
        .collect::<Option<Vec<Scalar>>>()
    {
        let complex = matches!(name, "re" | "im" | "conj" | "arg")
            || sc.iter().any(|s| !s.is_real())
            || (matches!(name, "sqrt" | "ln" | "log") && sc.iter().any(|s| s.re < 0.0));
        if complex {
            return complex_fn(name, &sc).map(|z| Value::Scalar(z.cleaned()));
        }
        let qs: Vec<Quantity> = sc.iter().filter_map(Scalar::quantity).collect();
        return call(name, &qs)
            .unwrap_or_else(|| Err(usage()))
            .map(Value::from);
    }
    // apply one-argument functions to each element: sin(v), sqrt(v)
    if let [Value::Matrix(m)] = args {
        return m
            .map(|x| match call_value_inner(name, &[Value::Scalar(x)])? {
                Value::Scalar(s) => Ok(s),
                Value::Matrix(_) => Err(format!("{name} cannot be applied to each element")),
            })
            .map(Value::Matrix);
    }
    let kinds: Vec<String> = args.iter().map(Value::describe).collect();
    Err(format!("{name} cannot take {}", kinds.join(", ")))
}

pub fn is_builtin(name: &str) -> bool {
    BUILTINS.iter().any(|b| b.name == name)
}

/// Call built-in `name` on quantities, checking units. Returns `None` if no
/// such built-in exists.
///
/// `sqrt`, `cbrt`, `root` take roots of units (m^2 → m); `abs`, rounding, `min`,
/// `max`, `mod`, `hypot` keep units; everything else needs unit-free arguments.
pub fn call(name: &str, a: &[Quantity]) -> Option<Result<Quantity, String>> {
    if !is_builtin(name) {
        return None;
    }
    let same = |qs: &[Quantity]| qs.windows(2).all(|w| w[0].dim == w[1].dim);
    let unitless = |q: &Quantity, what: &str| {
        if q.is_dimensionless() {
            Ok(())
        } else {
            Err(format!(
                "{name}: {what} must not have a unit (got {})",
                dim_text(&q.dim)
            ))
        }
    };
    let even =
        |d: Option<Dim>| d.ok_or_else(|| format!("{name}: the unit cannot be taken to this root"));
    let dim: Result<Dim, String> = match (name, a) {
        ("sqrt", [x]) => even(dim_pow(x.dim, 0.5)),
        ("cbrt", [x]) => even(dim_pow(x.dim, 1.0 / 3.0)),
        ("root", [x, n]) => unitless(n, "n").and_then(|_| {
            if n.value == 0.0 {
                Ok(DIMENSIONLESS)
            } else {
                even(dim_pow(x.dim, 1.0 / n.value))
            }
        }),
        ("abs" | "floor" | "ceil" | "trunc" | "round", [x]) => Ok(x.dim),
        ("round", [x, n]) => unitless(n, "the number of decimals").map(|_| x.dim),
        ("sign", [_]) => Ok(DIMENSIONLESS),
        ("fahrenheit" | "celsius", [x]) => {
            unitless(x, "the temperature (a plain number of degrees)").map(|_| DIMENSIONLESS)
        }
        ("min" | "max" | "mod" | "hypot", args) if !args.is_empty() => {
            if same(args) {
                Ok(args[0].dim)
            } else {
                Err(format!("{name}: all arguments need the same units"))
            }
        }
        ("atan2", [y, x]) => {
            if same(&[*y, *x]) {
                Ok(DIMENSIONLESS)
            } else {
                Err("atan2: both arguments need the same units".into())
            }
        }
        (_, args) => args
            .iter()
            .try_for_each(|q| unitless(q, "the argument"))
            .map(|_| DIMENSIONLESS),
    };
    let values: Vec<f64> = a.iter().map(|q| q.value).collect();
    Some(dim.and_then(|d| {
        call_numeric(name, &values)
            .unwrap_or_else(|| Err(format!("{name} cannot be called like this")))
            .map(|value| Quantity { value, dim: d })
    }))
}

/// Numeric part of a built-in (values in SI units).
fn call_numeric(name: &str, a: &[f64]) -> Option<Result<f64, String>> {
    let info = BUILTINS.iter().find(|b| b.name == name)?;
    let domain = |ok: bool, what: &str| {
        if ok {
            Ok(())
        } else {
            Err(format!("{name}: {what}"))
        }
    };
    let r = (|| -> Result<f64, String> {
        Ok(match (name, a) {
            ("sin", [x]) => x.sin(),
            ("cos", [x]) => x.cos(),
            // 90°, 270°, …: not exact in binary, so tan gives a huge number there
            ("tan", [x]) if x.cos().abs() <= f64::EPSILON * x.abs() => {
                return Err("tan has no value at 90° (π/2) and every 180° from there".into());
            }
            ("tan", [x]) => x.tan(),
            ("asin", [x]) => {
                domain(
                    (-1.0..=1.0).contains(x),
                    "argument must be between -1 and 1",
                )?;
                x.asin()
            }
            ("acos", [x]) => {
                domain(
                    (-1.0..=1.0).contains(x),
                    "argument must be between -1 and 1",
                )?;
                x.acos()
            }
            ("atan", [x]) => x.atan(),
            ("atan2", [y, x]) => y.atan2(*x),
            ("sinh", [x]) => x.sinh(),
            ("cosh", [x]) => x.cosh(),
            ("tanh", [x]) => x.tanh(),
            ("sqrt", [x]) => {
                domain(
                    *x >= 0.0,
                    "argument must not be negative (complex numbers are not supported yet)",
                )?;
                x.sqrt()
            }
            ("cbrt", [x]) => x.cbrt(),
            ("root", [x, n]) => {
                domain(*n != 0.0, "n must not be 0")?;
                let odd_int = n.fract() == 0.0 && (*n as i64) % 2 != 0;
                if *x < 0.0 {
                    domain(odd_int, "even root of a negative number")?;
                    -(-x).powf(1.0 / n)
                } else {
                    x.powf(1.0 / n)
                }
            }
            ("exp", [x]) => x.exp(),
            ("ln", [x]) => {
                domain(*x > 0.0, "argument must be positive")?;
                x.ln()
            }
            ("log", [x]) => {
                domain(*x > 0.0, "argument must be positive")?;
                x.log10()
            }
            ("log", [x, b]) => {
                domain(
                    *x > 0.0 && *b > 0.0 && *b != 1.0,
                    "need x > 0 and base > 0, base ≠ 1",
                )?;
                x.log(*b)
            }
            ("abs", [x]) => x.abs(),
            ("sign", [x]) => {
                if *x > 0.0 {
                    1.0
                } else if *x < 0.0 {
                    -1.0
                } else {
                    0.0
                }
            }
            ("floor", [x]) => x.floor(),
            ("fahrenheit", [x]) => x * 9.0 / 5.0 + 32.0,
            ("celsius", [x]) => (x - 32.0) * 5.0 / 9.0,
            ("ceil", [x]) => x.ceil(),
            ("round", [x]) => x.round(),
            ("round", [x, n]) => {
                let f = 10f64.powi(n.round() as i32);
                (x * f).round() / f
            }
            ("trunc", [x]) => x.trunc(),
            ("mod", [x, m]) => {
                domain(*m != 0.0, "division by zero")?;
                x - m * (x / m).floor()
            }
            ("min", args) if !args.is_empty() => args.iter().copied().fold(f64::INFINITY, f64::min),
            ("max", args) if !args.is_empty() => {
                args.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            }
            ("hypot", [x, y]) => x.hypot(*y),
            ("deg", [x]) => x.to_degrees(),
            ("rad", [x]) => x.to_radians(),
            _ => {
                return Err(format!(
                    "wrong number of arguments ({}) — usage: {}",
                    a.len(),
                    info.signature
                ));
            }
        })
    })();
    Some(r)
}
