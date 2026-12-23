//! Symbolic algebra: the `→` operator.
//!
//! `expr →` converts the expression to a [`Sym`] (defined variables are
//! replaced by their values, undefined names stay as symbols, user functions
//! are inlined), simplifies it, and converts the result back to an [`Expr`]
//! for display. `expand`, `factor`, `diff`, `integral`, `solve` and
//! `substitute` work on the symbolic form.

pub mod exact;
pub mod matrix;
pub mod number;
pub mod ops;
pub mod sym;

use crate::ast::{BinOp, Expr, ExprKind, UnOp};
use crate::error::{MathError, Span};
use crate::eval::Env;
use crate::value::{Scalar, Value};
use number::Number;
use std::collections::HashMap;
pub use sym::Sym;
use sym::{add, div, func, mul, neg, pow, sub};

type Result<T> = std::result::Result<T, MathError>;

/// Functions that only make sense symbolically (with `→`).
pub const SYMBOLIC_ONLY: [&str; 4] = ["expand", "factor", "simplify", "substitute"];

const BASE_UNITS: [&str; 7] = ["m", "kg", "s", "A", "K", "mol", "cd"];
const MAX_DEPTH: usize = 64;

/// Evaluate `expr →`: the simplified symbolic result, ready to display.
pub fn evaluate(env: &Env, expr: &Expr) -> Result<Expr> {
    let conv = Converter { env };
    if conv.has_matrix(expr) {
        return match conv.value(expr, 0)? {
            SV::S(s) => Ok(to_expr(&complex_arithmetic(&s), expr.span)),
            SV::M(m) => Ok(Expr::new(
                ExprKind::Matrix {
                    rows: m.rows,
                    cols: m.cols,
                    items: m
                        .data
                        .iter()
                        .map(|s| to_expr(&complex_arithmetic(s), expr.span))
                        .collect(),
                },
                expr.span,
            )),
        };
    }
    Ok(to_expr(&evaluate_sym(env, expr)?, expr.span))
}

/// A value under `→` with matrices: an expression or a matrix of them.
enum SV {
    S(Sym),
    M(matrix::SymMatrix),
}

/// The symbolic result as a [`Sym`].
pub fn evaluate_sym(env: &Env, expr: &Expr) -> Result<Sym> {
    let s = Converter { env }.convert(expr, &HashMap::new(), 0)?;
    Ok(complex_arithmetic(&s))
}

/// Multiply out products of complex constants: `(2 + 3i)·(1 − i) → 5 + i`.
fn complex_arithmetic(s: &Sym) -> Sym {
    ops::map_sym(s, &|n| {
        (matches!(n, Sym::Mul(_) | Sym::Pow(..))
            && ops::free_vars(n).is_empty()
            && !ops::free_of(n, "i"))
        .then(|| ops::expand(n))
        .filter(|e| e != n)
    })
}

struct Converter<'a> {
    env: &'a Env,
}

type Locals = HashMap<String, Sym>;

fn err(msg: impl Into<String>, span: Span) -> MathError {
    MathError::new(msg, span)
}

fn scalar_sym(s: &Scalar) -> Sym {
    let num = |v: f64| Sym::Num(Number::from_f64(v));
    let value = if s.im == 0.0 {
        num(s.re)
    } else {
        add(vec![num(s.re), mul(vec![num(s.im), Sym::var("i")])])
    };
    if s.dim == crate::units::DIMENSIONLESS {
        return value;
    }
    // the unit by its usual name (N*m, Pa), else in base units
    let named = crate::parser::parse_expression(&crate::units::dim_text(&s.dim))
        .ok()
        .and_then(|e| units_as_symbols(&e).ok());
    let unit = named.unwrap_or_else(|| {
        mul(BASE_UNITS
            .iter()
            .zip(s.dim)
            .filter(|(_, p)| *p != 0)
            .map(|(name, p)| pow(Sym::var(name), Sym::int(p as i128)))
            .collect())
    });
    mul(vec![value, unit])
}

fn var_of(e: &Expr, what: &str) -> Result<String> {
    match &e.kind {
        ExprKind::Var(n) => Ok(n.clone()),
        _ => Err(err(
            format!("{what} must be a variable name, like x"),
            e.span,
        )),
    }
}

impl Converter<'_> {
    fn convert(&self, e: &Expr, locals: &Locals, depth: usize) -> Result<Sym> {
        if depth > MAX_DEPTH {
            return Err(err(
                "functions call each other too deeply to simplify",
                e.span,
            ));
        }
        let c = |x: &Expr| self.convert(x, locals, depth);
        Ok(match &e.kind {
            ExprKind::Num(v) => Sym::Num(Number::from_f64(*v)),
            ExprKind::Imag(v) => mul(vec![Sym::Num(Number::from_f64(*v)), Sym::var("i")]),
            ExprKind::Var(name) => self.name(name, locals, e.span)?,
            ExprKind::Text(_) => {
                return Err(err("text has no value to simplify", e.span));
            }
            ExprKind::Unary {
                op: UnOp::Neg,
                expr,
            } => neg(c(expr)?),
            // `5 m`: unit names stay as symbols
            ExprKind::Unary {
                op: UnOp::Unit,
                expr,
            } => units_as_symbols(expr)?,
            ExprKind::Unary {
                op: UnOp::Factorial,
                expr,
            } => {
                let x = c(expr)?;
                match x.num().and_then(Number::as_integer) {
                    Some(n) if (0..=30).contains(&n) => Sym::int((1..=n).product()),
                    _ => func("fact", vec![x]),
                }
            }
            ExprKind::Binary { op, lhs, rhs } => {
                let (a, b) = (c(lhs)?, c(rhs)?);
                match op {
                    BinOp::Add => add(vec![a, b]),
                    BinOp::Sub => sub(a, b),
                    BinOp::Mul => mul(vec![a, b]),
                    BinOp::Div if b.is_zero() => return Err(err("division by zero", rhs.span)),
                    BinOp::Div => div(a, b),
                    BinOp::Pow => pow(a, b),
                    BinOp::Eq => func("eq", vec![a, b]),
                    _ => {
                        return Err(err(
                            format!("'{}' cannot be simplified symbolically", op.symbol().trim()),
                            e.span,
                        ));
                    }
                }
            }
            ExprKind::Call { name, args } => self.call(name, args, locals, depth, e.span)?,
            ExprKind::Matrix { .. } | ExprKind::Index { .. } => {
                return Err(err(
                    "a matrix cannot be used here with '→' (sums, products, powers, ^T, det, inverse and trace work) — use '='",
                    e.span,
                ));
            }
            ExprKind::Assign { .. } => return Err(err("':=' cannot be used with '→'", e.span)),
        })
    }

    fn name(&self, name: &str, locals: &Locals, span: Span) -> Result<Sym> {
        if let Some(s) = locals.get(name) {
            return Ok(s.clone());
        }
        match name {
            "π" | "pi" => return Ok(Sym::var("π")),
            "e" | "i" => return Ok(Sym::var(name)),
            _ => {}
        }
        match self.env.var(name) {
            Some(Value::Scalar(s)) => Ok(scalar_sym(s)),
            Some(Value::Matrix(_)) => Err(err(
                format!("'{name}' is a matrix; '→' works with numbers and symbols"),
                span,
            )),
            None => Ok(Sym::var(name)),
        }
    }

    /// Does `e` use a matrix (a literal, a matrix variable, an index)?
    fn has_matrix(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Matrix { .. } | ExprKind::Index { .. } => true,
            ExprKind::Var(n) => matches!(self.env.var(n), Some(Value::Matrix(_))),
            // `solve([…], [x; y])` is a linear system: its own path in `call`
            ExprKind::Call { name, .. } if name == "solve" => false,
            ExprKind::Call { args, .. } => args.iter().any(|a| self.has_matrix(a)),
            ExprKind::Unary { expr, .. } => self.has_matrix(expr),
            ExprKind::Binary { lhs, rhs, .. } => self.has_matrix(lhs) || self.has_matrix(rhs),
            _ => false,
        }
    }

    /// `→` with matrices: transpose, products, det, inverse, powers.
    fn value(&self, e: &Expr, depth: usize) -> Result<SV> {
        if depth > MAX_DEPTH {
            return Err(err("the expression is nested too deeply", e.span));
        }
        if !self.has_matrix(e) {
            return Ok(SV::S(self.convert(e, &HashMap::new(), depth)?));
        }
        let v = |x: &Expr| self.value(x, depth + 1);
        let scalar = |x: SV, what: &str, span: Span| match x {
            SV::S(s) => Ok(s),
            SV::M(_) => Err(err(
                format!("{what} must be a number or symbol, not a matrix"),
                span,
            )),
        };
        let mat = |x: SV, what: &str, span: Span| match x {
            SV::M(m) => Ok(m),
            SV::S(_) => Err(err(format!("{what} needs a matrix"), span)),
        };
        let fail = |m: String| err(m, e.span);
        Ok(match &e.kind {
            ExprKind::Matrix { rows, cols, items } => {
                let data = items
                    .iter()
                    .map(|it| scalar(v(it)?, "a matrix element", it.span))
                    .collect::<Result<Vec<_>>>()?;
                SV::M(matrix::SymMatrix::new(*rows, *cols, data))
            }
            ExprKind::Var(n) => match self.env.var(n) {
                Some(Value::Matrix(m)) => SV::M(matrix::SymMatrix::new(
                    m.rows,
                    m.cols,
                    m.data.iter().map(scalar_sym).collect(),
                )),
                _ => SV::S(self.name(n, &HashMap::new(), e.span)?),
            },
            ExprKind::Index { target, indices } => {
                let m = mat(v(target)?, "an index", target.span)?;
                let idx = indices
                    .iter()
                    .map(|i| {
                        let q = self.env.eval(i).ok().and_then(|x| x.quantity());
                        match q {
                            Some(q)
                                if q.is_dimensionless()
                                    && q.value >= 1.0
                                    && q.value.fract() == 0.0 =>
                            {
                                Ok(q.value as usize)
                            }
                            _ => Err(err("an index must be a whole number from 1", i.span)),
                        }
                    })
                    .collect::<Result<Vec<_>>>()?;
                let (r, c) = match idx[..] {
                    [i] if m.cols == 1 => (i, 1),
                    [i] if m.rows == 1 => (1, i),
                    [i, j] => (i, j),
                    _ => return Err(fail("use A[row, column] for a matrix".into())),
                };
                if r > m.rows || c > m.cols {
                    return Err(fail(format!(
                        "index [{r}, {c}] is outside the {}×{} matrix",
                        m.rows, m.cols
                    )));
                }
                SV::S(m.get(r - 1, c - 1).clone())
            }
            ExprKind::Unary {
                op: UnOp::Neg,
                expr,
            } => match v(expr)? {
                SV::S(s) => SV::S(neg(s)),
                SV::M(m) => SV::M(m.map(|x| neg(x.clone()))),
            },
            // A^T transposes (unless T is defined)
            ExprKind::Binary {
                op: BinOp::Pow,
                lhs,
                rhs,
            } if matches!(&rhs.kind, ExprKind::Var(t) if t == "T")
                && self.env.var("T").is_none() =>
            {
                SV::M(mat(v(lhs)?, "A^T", lhs.span)?.transpose())
            }
            ExprKind::Binary { op, lhs, rhs } => {
                let (a, b) = (v(lhs)?, v(rhs)?);
                match (op, a, b) {
                    (BinOp::Add, SV::M(a), SV::M(b)) => {
                        SV::M(a.zip(&b, "add", |x, y| add(vec![x, y])).map_err(fail)?)
                    }
                    (BinOp::Sub, SV::M(a), SV::M(b)) => {
                        SV::M(a.zip(&b, "subtract", sub).map_err(fail)?)
                    }
                    (BinOp::Mul, SV::S(s), SV::M(m)) | (BinOp::Mul, SV::M(m), SV::S(s)) => {
                        SV::M(m.map(|x| ops::expand(&mul(vec![s.clone(), x.clone()]))))
                    }
                    (BinOp::Mul, SV::M(a), SV::M(b)) => {
                        // two columns of the same length: the scalar product, as with '='
                        if a.cols == 1 && b.cols == 1 && a.rows == b.rows && a.rows > 1 {
                            SV::S(a.transpose().matmul(&b).map_err(fail)?.data[0].clone())
                        } else {
                            SV::M(a.matmul(&b).map_err(fail)?)
                        }
                    }
                    (BinOp::Div, SV::M(m), SV::S(s)) => SV::M(m.map(|x| div(x.clone(), s.clone()))),
                    (BinOp::Pow, SV::M(m), SV::S(k)) => match k
                        .num()
                        .and_then(number::Number::as_integer)
                    {
                        Some(k) => SV::M(m.power(k).map_err(fail)?),
                        None => return Err(fail("a matrix power must be a whole number".into())),
                    },
                    (BinOp::Add | BinOp::Sub, _, _) => {
                        return Err(fail("cannot add a matrix and a number".into()));
                    }
                    (BinOp::Div, _, SV::M(_)) => {
                        return Err(fail(
                            "cannot divide by a matrix (use inverse(A) or A^-1)".into(),
                        ));
                    }
                    _ => {
                        return Err(fail(format!(
                            "'{}' does not work on matrices with '→'",
                            op.symbol().trim()
                        )));
                    }
                }
            }
            ExprKind::Call { name, args } => {
                let one = |what: &str| -> Result<matrix::SymMatrix> {
                    match args.as_slice() {
                        [a] => mat(v(a)?, what, a.span),
                        _ => Err(fail(format!("use {what}(A)"))),
                    }
                };
                match name.as_str() {
                    "det" => SV::S(one("det")?.det().map_err(fail)?),
                    "inverse" => SV::M(one("inverse")?.inverse().map_err(fail)?),
                    "transpose" => SV::M(one("transpose")?.transpose()),
                    "trace" => SV::S(one("trace")?.trace().map_err(fail)?),
                    "rows" => SV::S(Sym::int(one("rows")?.rows as i128)),
                    "cols" => SV::S(Sym::int(one("cols")?.cols as i128)),
                    "expand" => SV::M(one("expand")?.map(ops::expand)),
                    "simplify" => SV::M(one("simplify")?),
                    "factor" => SV::M(one("factor")?.map(ops::factor)),
                    _ => {
                        return Err(fail(format!(
                            "{name}(…) does not take a matrix with '→' — use '='"
                        )));
                    }
                }
            }
            _ => SV::S(self.convert(e, &HashMap::new(), depth)?),
        })
    }

    /// The expression with `x` kept as a symbol (for diff, integral, solve).
    fn with_symbol(&self, e: &Expr, x: &str, locals: &Locals, depth: usize) -> Result<Sym> {
        let mut inner = locals.clone();
        inner.insert(x.to_string(), Sym::var(x));
        self.convert(e, &inner, depth)
    }

    fn call(
        &self,
        name: &str,
        args: &[Expr],
        locals: &Locals,
        depth: usize,
        span: Span,
    ) -> Result<Sym> {
        let arity = |n: usize, sig: &str| -> Result<()> {
            if args.len() == n {
                Ok(())
            } else {
                Err(err(format!("use {sig}"), span))
            }
        };
        let c = |x: &Expr| self.convert(x, locals, depth);
        let fail = |m: String| err(m, span);
        match name {
            "expand" => {
                arity(1, "expand(f)")?;
                return Ok(ops::expand(&c(&args[0])?));
            }
            "simplify" => {
                arity(1, "simplify(f)")?;
                return c(&args[0]);
            }
            "factor" => {
                arity(1, "factor(f)")?;
                return Ok(ops::factor(&c(&args[0])?));
            }
            "substitute" => {
                arity(3, "substitute(f, x, value)")?;
                let x = var_of(&args[1], "the second argument")?;
                let f = self.with_symbol(&args[0], &x, locals, depth)?;
                return Ok(ops::substitute(&f, &x, &c(&args[2])?));
            }
            "diff" if matches!(args.len(), 2 | 3) => {
                let x = var_of(&args[1], "the variable")?;
                let f = self.with_symbol(&args[0], &x, locals, depth)?;
                let d = ops::diff(&f, &x).map_err(fail)?;
                // diff(f, x, at): the derivative at a point, like the numeric diff
                return Ok(match args.get(2) {
                    Some(at) => ops::substitute(&d, &x, &c(at)?),
                    None => d,
                });
            }
            "integral" if matches!(args.len(), 2 | 4) => {
                let x = var_of(&args[1], "the variable")?;
                let f = self.with_symbol(&args[0], &x, locals, depth)?;
                let big_f = ops::integrate(&f, &x).map_err(fail)?;
                if args.len() == 2 {
                    return Ok(big_f);
                }
                let (a, b) = (c(&args[2])?, c(&args[3])?);
                return Ok(sub(
                    ops::substitute(&big_f, &x, &b),
                    ops::substitute(&big_f, &x, &a),
                ));
            }
            // solve([eq1; eq2], [x; y]): a linear system, solved exactly
            "solve"
                if args.len() == 2
                    && matches!(args[0].kind, ExprKind::Matrix { .. })
                    && matches!(args[1].kind, ExprKind::Matrix { .. }) =>
            {
                let (ExprKind::Matrix { items: eqs, .. }, ExprKind::Matrix { items: xs, .. }) =
                    (&args[0].kind, &args[1].kind)
                else {
                    unreachable!("checked above")
                };
                let vars = xs
                    .iter()
                    .map(|x| var_of(x, "each unknown"))
                    .collect::<Result<Vec<_>>>()?;
                let mut inner = locals.clone();
                for v in &vars {
                    inner.insert(v.clone(), Sym::var(v));
                }
                let fs = eqs
                    .iter()
                    .map(|q| {
                        let s = self.convert(q, &inner, depth)?;
                        Ok(match s {
                            Sym::Func(n, a) if n == "eq" && a.len() == 2 => {
                                sub(a[0].clone(), a[1].clone())
                            }
                            s => s,
                        })
                    })
                    .collect::<Result<Vec<_>>>()?;
                let roots = matrix::solve_linear(&fs, &vars).map_err(fail)?;
                return Ok(Sym::Func("list".into(), roots));
            }
            "solve" if args.len() == 2 => {
                let x = var_of(&args[1], "the variable")?;
                let f = self.with_symbol(&args[0], &x, locals, depth)?;
                let roots = ops::solve(&f, &x).map_err(fail)?;
                return Ok(match roots.len() {
                    0 => return Err(fail("no solution found".into())),
                    1 => roots.into_iter().next().expect("one root"),
                    _ => Sym::Func("list".into(), roots),
                });
            }
            "sqrt" => {
                arity(1, "sqrt(x)")?;
                return Ok(pow(c(&args[0])?, Sym::rat(1, 2)));
            }
            "root" => {
                arity(2, "root(x, n)")?;
                return Ok(pow(c(&args[0])?, div(Sym::int(1), c(&args[1])?)));
            }
            "exp" => {
                arity(1, "exp(x)")?;
                return Ok(pow(Sym::var("e"), c(&args[0])?));
            }
            _ => {}
        }
        if let Some(f) = self.env.function(name) {
            if f.params.len() != args.len() {
                return Err(fail(format!(
                    "{name} takes {} argument(s), not {}",
                    f.params.len(),
                    args.len()
                )));
            }
            let mut inner = Locals::new();
            for (p, a) in f.params.iter().zip(args) {
                inner.insert(p.clone(), c(a)?);
            }
            return self.convert(&f.body, &inner, depth + 1);
        }
        let args = args.iter().map(c).collect::<Result<Vec<_>>>()?;
        Ok(func(name, args))
    }
}

/// `5 m`, `kN/m^2`: names are units and stay symbolic.
fn units_as_symbols(e: &Expr) -> Result<Sym> {
    Ok(match &e.kind {
        ExprKind::Num(v) => Sym::Num(Number::from_f64(*v)),
        ExprKind::Var(n) => Sym::var(n),
        ExprKind::Unary {
            op: UnOp::Neg,
            expr,
        } => neg(units_as_symbols(expr)?),
        ExprKind::Unary { expr, .. } => units_as_symbols(expr)?,
        ExprKind::Binary {
            op: BinOp::Mul,
            lhs,
            rhs,
        } => mul(vec![units_as_symbols(lhs)?, units_as_symbols(rhs)?]),
        ExprKind::Binary {
            op: BinOp::Div,
            lhs,
            rhs,
        } => div(units_as_symbols(lhs)?, units_as_symbols(rhs)?),
        ExprKind::Binary {
            op: BinOp::Pow,
            lhs,
            rhs,
        } => pow(units_as_symbols(lhs)?, units_as_symbols(rhs)?),
        _ => return Err(err("this unit cannot be simplified symbolically", e.span)),
    })
}

// ---------------------------------------------------------------- display

fn ex(kind: ExprKind, span: Span) -> Expr {
    Expr::new(kind, span)
}

fn bin(op: BinOp, a: Expr, b: Expr) -> Expr {
    let span = a.span;
    ex(
        ExprKind::Binary {
            op,
            lhs: Box::new(a),
            rhs: Box::new(b),
        },
        span,
    )
}

fn num_expr(n: Number, span: Span) -> Expr {
    match n {
        Number::Rat(p, 1) if p < 0 => ex(
            ExprKind::Unary {
                op: UnOp::Neg,
                expr: Box::new(num_expr(Number::int(-p), span)),
            },
            span,
        ),
        Number::Rat(p, 1) => ex(ExprKind::Num(p as f64), span),
        Number::Rat(p, q) if p < 0 => ex(
            ExprKind::Unary {
                op: UnOp::Neg,
                expr: Box::new(num_expr(Number::rat(-p, q), span)),
            },
            span,
        ),
        Number::Rat(p, q) => bin(
            BinOp::Div,
            ex(ExprKind::Num(p as f64), span),
            ex(ExprKind::Num(q as f64), span),
        ),
        Number::Float(f) if f < 0.0 => ex(
            ExprKind::Unary {
                op: UnOp::Neg,
                expr: Box::new(num_expr(Number::Float(-f), span)),
            },
            span,
        ),
        // 12 significant digits hide rounding noise from numeric steps
        Number::Float(f) => ex(
            ExprKind::Num(format!("{f:.11e}").parse().unwrap_or(f)),
            span,
        ),
    }
}

/// Total whole-number power of the symbols in a term (for ordering a sum by degree).
fn degree(s: &Sym) -> f64 {
    match s {
        Sym::Num(_) => 0.0,
        // real part before imaginary part: -1 - 2i
        Sym::Var(v) if v == "i" => -0.5,
        Sym::Var(v) if v == "π" || v == "e" => 0.0,
        Sym::Var(_) | Sym::Func(..) | Sym::Add(_) => 1.0,
        Sym::Pow(b, e) => degree(b) * e.num().map_or(1.0, Number::to_f64),
        Sym::Mul(fs) => fs.iter().map(degree).sum(),
    }
}

/// Power of the symbol `v` in a term: `3·a²·b` → 2 for `a`.
fn power_of(t: &Sym, v: &str) -> f64 {
    match t {
        Sym::Var(x) if x == v => 1.0,
        Sym::Pow(b, e) if matches!(&**b, Sym::Var(x) if x == v) => {
            e.num().map_or(0.0, Number::to_f64)
        }
        Sym::Mul(fs) => fs.iter().map(|f| power_of(f, v)).sum(),
        _ => 0.0,
    }
}

/// Is the term printed with a leading minus? (negative coefficient)
fn negative(s: &Sym) -> bool {
    match s {
        Sym::Num(n) => n.is_negative(),
        Sym::Mul(fs) => fs
            .first()
            .and_then(Sym::num)
            .is_some_and(Number::is_negative),
        _ => false,
    }
}

/// Convert a simplified [`Sym`] to an [`Expr`] for display: descending powers,
/// `a - b` instead of `a + (-1)·b`, fractions instead of negative exponents.
pub fn to_expr(s: &Sym, span: Span) -> Expr {
    match s {
        Sym::Num(n) => num_expr(*n, span),
        Sym::Var(v) => ex(ExprKind::Var(v.clone()), span),
        Sym::Add(ts) => {
            let mut ts: Vec<&Sym> = ts.iter().collect();
            // graded order: by degree, then by powers of a, b, c, … (a³ + 3a²b + 3ab² + b³)
            let mut vars = ops::free_vars(s);
            vars.sort();
            let powers = |t: &Sym| -> Vec<f64> { vars.iter().map(|v| power_of(t, v)).collect() };
            ts.sort_by(|a, b| {
                degree(b)
                    .total_cmp(&degree(a))
                    .then_with(|| {
                        powers(b)
                            .partial_cmp(&powers(a))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .then_with(|| negative(a).cmp(&negative(b)))
            });
            let mut out = to_expr(ts[0], span);
            for t in &ts[1..] {
                out = if negative(t) {
                    bin(BinOp::Sub, out, to_expr(&neg((*t).clone()), span))
                } else {
                    bin(BinOp::Add, out, to_expr(t, span))
                };
            }
            out
        }
        Sym::Mul(fs) => {
            let mut coef = Number::ONE;
            let (mut top, mut bottom) = (Vec::new(), Vec::new());
            for f in fs {
                match f {
                    Sym::Num(n) => coef = coef.mul(*n),
                    Sym::Pow(b, e) if e.num().is_some_and(Number::is_negative) => {
                        bottom.push(pow((**b).clone(), neg((**e).clone())));
                    }
                    f => top.push(f.clone()),
                }
            }
            // symbols and their powers first, then functions and sums: x²·sin(x)
            let kind = |f: &Sym| match f {
                Sym::Var(_) => 0,
                Sym::Pow(b, _) if matches!(**b, Sym::Var(_)) => 0,
                Sym::Add(_) => 2,
                _ => 1,
            };
            let name = |f: &Sym| match f {
                Sym::Var(v) => v.clone(),
                Sym::Pow(b, _) => match &**b {
                    Sym::Var(v) => v.clone(),
                    _ => String::new(),
                },
                _ => String::new(),
            };
            top.sort_by(|a, b| kind(a).cmp(&kind(b)).then_with(|| name(a).cmp(&name(b))));
            let minus = coef.is_negative();
            let coef = coef.abs();
            let (p, q) = match coef {
                Number::Rat(p, q) => (Number::int(p), Number::int(q)),
                f => (f, Number::ONE),
            };
            let product = |mut parts: Vec<Expr>| -> Expr {
                let first = parts.remove(0);
                parts.into_iter().fold(first, |a, b| bin(BinOp::Mul, a, b))
            };
            let mut num: Vec<Expr> = Vec::new();
            if !p.is_one() || top.is_empty() {
                num.push(num_expr(p, span));
            }
            num.extend(top.iter().map(|f| to_expr(f, span)));
            let mut den: Vec<Expr> = Vec::new();
            if !q.is_one() {
                den.push(num_expr(q, span));
            }
            den.extend(bottom.iter().map(|f| to_expr(f, span)));
            let mut out = product(num);
            if !den.is_empty() {
                out = bin(BinOp::Div, out, product(den));
            }
            if minus {
                out = ex(
                    ExprKind::Unary {
                        op: UnOp::Neg,
                        expr: Box::new(out),
                    },
                    span,
                );
            }
            out
        }
        Sym::Pow(b, e) => {
            let call = |name: &str, args: Vec<Expr>| {
                ex(
                    ExprKind::Call {
                        name: name.into(),
                        args,
                    },
                    span,
                )
            };
            match e.num() {
                Some(n) if n.is_negative() => bin(
                    BinOp::Div,
                    ex(ExprKind::Num(1.0), span),
                    to_expr(&pow((**b).clone(), neg((**e).clone())), span),
                ),
                Some(Number::Rat(1, 2)) => call("sqrt", vec![to_expr(b, span)]),
                Some(Number::Rat(1, q)) => call(
                    "root",
                    vec![to_expr(b, span), ex(ExprKind::Num(q as f64), span)],
                ),
                _ if **b == Sym::var("e") => call("exp", vec![to_expr(e, span)]),
                _ => bin(BinOp::Pow, to_expr(b, span), to_expr(e, span)),
            }
        }
        Sym::Func(name, args) if name == "eq" && args.len() == 2 => {
            bin(BinOp::Eq, to_expr(&args[0], span), to_expr(&args[1], span))
        }
        Sym::Func(name, args) if name == "list" => ex(
            ExprKind::Matrix {
                rows: args.len(),
                cols: 1,
                items: args.iter().map(|a| to_expr(a, span)).collect(),
            },
            span,
        ),
        Sym::Func(name, args) => ex(
            ExprKind::Call {
                name: name.clone(),
                args: args.iter().map(|a| to_expr(a, span)).collect(),
            },
            span,
        ),
    }
}

#[cfg(test)]
mod tests {
    use crate::ast::Stmt;
    use crate::eval::Env;
    use crate::parser::parse_statement;

    /// Run `defs` (separated by ';' at top level is not allowed in matrices, so use '\n'),
    /// then simplify `src` and print the result.
    fn sym(defs: &str, src: &str) -> String {
        let mut env = Env::new();
        for line in defs.lines().filter(|l| !l.trim().is_empty()) {
            let st = parse_statement(line).unwrap().unwrap();
            env.exec(&st).unwrap();
        }
        let Some(Stmt::Eval { expr, .. }) = parse_statement(src).unwrap() else {
            panic!("not an expression")
        };
        match super::evaluate(&env, &expr) {
            Ok(e) => e.to_string(),
            Err(e) => format!("error: {}", e.message),
        }
    }

    #[test]
    fn simplifies() {
        assert_eq!(sym("", "2*x + 3*x - y"), "5*x - y");
        assert_eq!(sym("", "x*x^2/x"), "x^2");
        assert_eq!(sym("", "1/3 + 1/6"), "1/2");
        assert_eq!(sym("", "0.1 + 0.2"), "3/10");
        assert_eq!(sym("", "sqrt(8)"), "2*sqrt(2)");
        assert_eq!(sym("", "(a*b)^2/a"), "a*b^2");
        assert_eq!(sym("a := 3", "a*x + a"), "3*x + 3");
        assert_eq!(sym("f(t) := t^2 + 1", "f(x + 1) - 1"), "(x + 1)^2");
        assert_eq!(sym("", "sin(π) + cos(0) + ln(e)"), "2");
        assert_eq!(sym("", "i^2 + 1"), "0");
    }

    #[test]
    fn algebra() {
        assert_eq!(sym("", "expand((x + 1)^2)"), "x^2 + 2*x + 1");
        assert_eq!(sym("", "expand((a - b)*(a + b))"), "a^2 - b^2");
        assert_eq!(
            sym("", "expand((a + b)^3)"),
            "a^3 + 3*a^2*b + 3*a*b^2 + b^3"
        );
        assert_eq!(sym("", "factor(x^2 - 5*x + 6)"), "(x - 3)*(x - 2)");
        assert_eq!(sym("", "factor(2*a*x + 4*a)"), "2*a*(x + 2)");
        assert_eq!(sym("", "substitute(x^2 + y, x, 3)"), "y + 9");
    }

    #[test]
    fn calculus() {
        assert_eq!(sym("", "diff(x^3, x)"), "3*x^2");
        assert_eq!(sym("", "diff(sin(2*x), x)"), "2*cos(2*x)");
        assert_eq!(sym("", "diff(x^3, x, 2)"), "12");
        assert_eq!(sym("", "diff(diff(x^3, x), x)"), "6*x");
        assert_eq!(sym("x := 5", "diff(x^2, x)"), "2*x");
        assert_eq!(sym("", "integral(3*x^2 + 1, x)"), "x^3 + x");
        assert_eq!(sym("", "integral(x^2, x, 0, 3)"), "9");
        assert_eq!(sym("", "integral(1/x, x)"), "ln(x)");
        assert!(sym("", "integral(exp(x^2), x)").starts_with("error"));
    }

    #[test]
    fn solving() {
        assert_eq!(sym("", "solve(x^2 - 5*x + 6, x)"), "[2; 3]");
        assert_eq!(sym("", "solve(2*x + 1 == 4, x)"), "3/2");
        assert_eq!(sym("", "solve(a*x + b, x)"), "-b/a");
        assert_eq!(sym("", "solve(x^2 - 2, x)"), "[-sqrt(2); sqrt(2)]");
        assert_eq!(sym("", "solve(x^2 + 1, x)"), "[-i; i]");
        assert_eq!(sym("", "solve(x^3 - 6*x^2 + 11*x - 6, x)"), "[1; 2; 3]");
    }

    #[test]
    fn matrices() {
        assert_eq!(sym("", "[a, b; c, d]^T"), "[a, c; b, d]");
        assert_eq!(sym("", "det([a, b; c, d])"), "a*d - b*c");
        assert_eq!(sym("", "[a, 0; 0, b]*[x; y]"), "[a*x; b*y]");
        assert_eq!(sym("", "inverse([a, 0; 0, b])"), "[1/a, 0; 0, 1/b]");
        assert_eq!(sym("", "[k, -k; -k, k]*2"), "[2*k, -2*k; -2*k, 2*k]");
        assert_eq!(sym("", "det([1, 2; 3, 4])"), "-2");
        assert_eq!(sym("", "[1, 1; 0, 1]^3"), "[1, 3; 0, 1]");
        assert_eq!(sym("A := [1, 2; 3, 4]", "A^T*A"), "[10, 14; 14, 20]");
        assert_eq!(sym("", "trace([a, b; c, d])"), "a + d");
        assert_eq!(sym("", "[x; y]*[x; y]"), "x^2 + y^2");
        assert_eq!(sym("", "[a, b; c, d][2, 1]"), "c");
        let inv = sym("", "inverse([a, b; c, d])");
        assert!(inv.contains("d/(a*d - b*c)"), "{inv}");
        assert!(sym("", "inverse([a, a; a, a])").contains("singular"));
        assert!(sym("", "[a, b] + 1").contains("cannot add"));
    }

    #[test]
    fn linear_systems() {
        assert_eq!(sym("", "solve([x + y == 3; x - y == 1], [x; y])"), "[2; 1]");
        assert_eq!(
            sym("", "solve([a*x + y == 1; x - y == 0], [x; y])"),
            "[1/(a + 1); 1/(a + 1)]"
        );
        assert!(sym("", "solve([x*y == 1; x == 2], [x; y])").contains("not linear"));
        assert!(
            sym("", "solve([x + y == 1; 2*x + 2*y == 2], [x; y])").contains("no single solution")
        );
    }

    #[test]
    fn exact_cubic_and_quartic() {
        assert_eq!(sym("", "solve(x^3 - 2, x)").matches(';').count(), 2);
        assert!(
            sym("", "solve(x^3 - 2, x)").starts_with("[root(2, 3);"),
            "{}",
            sym("", "solve(x^3 - 2, x)")
        );
        let three = sym("", "solve(x^3 - 3*x + 1, x)");
        assert!(three.contains("cos(") && !three.contains('i'), "{three}");
        let four = sym("", "solve(x^4 - 5*x^2 + 1, x)");
        assert_eq!(four.matches(';').count(), 3, "{four}");
        assert!(!four.contains('.'), "exact, not decimals: {four}");
    }

    #[test]
    fn units_stay_symbolic() {
        assert_eq!(sym("", "2 m + 3 m"), "5*m");
        assert_eq!(sym("F := 10 N", "F*x"), "10*N*x");
        assert_eq!(sym("", "(2 + 3i)*(1 - i)"), "5 + i");
    }
}
