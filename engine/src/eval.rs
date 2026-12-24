//! Evaluator: executes statements against an environment of variables and
//! functions. Values are complex quantities or matrices with SI units; unit
//! rules are checked on every operation.
//!
//! Programming blocks (`line`, `for`, `while`) and solvers (`solve`,
//! `integral`, `diff`, `sum(f, i, a, b)`) are evaluated lazily here because
//! they bind variables; everything else goes through [`builtins::call_value`].

use crate::ast::{BinOp, Expr, ExprKind, Stmt, UnOp};
use crate::builtins::{self, make_range};
use crate::error::{MathError, Result, Span};
use crate::numeric;
use crate::units::{Dim, dim_div, dim_mul, lookup_unit};
use crate::value::{MAX_ELEMENTS, Matrix, Scalar, Value, unit_name};
use std::collections::HashMap;
use std::f64::consts::{E, PI};

/// Maximum user-function call depth (protects against infinite recursion).
pub const MAX_CALL_DEPTH: usize = 100;
/// Maximum iterations of one `for`/`while` loop or `sum`/`product`.
pub const MAX_ITERATIONS: usize = 1_000_000;

#[derive(Debug, Clone, PartialEq)]
pub struct UserFn {
    pub params: Vec<String>,
    pub body: Expr,
}

/// Unit requested for display, e.g. `M = kN*m`.
#[derive(Debug, Clone, PartialEq)]
pub struct DisplayUnit {
    /// Size of one display unit in SI units.
    pub factor: f64,
    pub text: String,
}

/// What executing one statement produced.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Defined {
        name: String,
        value: Value,
    },
    FunctionDefined {
        name: String,
        params: Vec<String>,
    },
    Value {
        value: Value,
        unit: Option<DisplayUnit>,
    },
    /// `expr →`: the simplified expression
    Symbolic {
        expr: Expr,
    },
    /// `unit tonf := 9.80665 kN`
    UnitDefined {
        name: String,
        value: Value,
    },
    /// `given`: a solve block starts
    Given,
    /// an equation or inequality of a `given` block, kept for `find`
    Condition,
}

/// Variables and user functions visible to the worksheet, in definition order.
#[derive(Debug, Clone)]
pub struct Env {
    vars: HashMap<String, Value>,
    funcs: HashMap<String, UserFn>,
    /// Names given a value or a function by the worksheet so far.
    defined: std::collections::HashSet<String>,
    /// Units the worksheet defined (`unit tonf := 9.80665 kN`), by name.
    units: HashMap<String, crate::units::Quantity>,
    /// Strict naming: defining a name already in use is an error, not a warning.
    pub strict_names: bool,
    /// Folder of the worksheet file: `READCSV("data.csv")` reads from here.
    pub base_dir: Option<std::path::PathBuf>,
    /// The worksheet being calculated and those that include it, outermost first.
    pub(crate) include_chain: Vec<std::path::PathBuf>,
    /// Values of included variables as they are written for substitution.
    pub(crate) included_values: HashMap<String, String>,
    /// The conditions of an open `given` block, in order (`None`: no block).
    given: Option<Vec<Expr>>,
}

/// Names that [`Env::new`] starts with.
const CONSTANTS: &[&str] = &["π", "pi", "e", "i", "NaN"];

impl Default for Env {
    fn default() -> Self {
        Self::new()
    }
}

/// Local variables: function parameters and names assigned inside line/for/while.
type Frame = Vec<(String, Value)>;

/// `A =` with no variable `A`: since 0.2.0 a name on its own asks for a
/// variable, so a unit alone is "not defined". Older worksheets may hold such
/// regions; the error says why, and the worksheet offers `1 A =` as a fix
/// (`worksheet::lone_unit_fix`).
fn lone_unit_error(name: &str, span: Span) -> MathError {
    let what = crate::units::unit_long_name(name)
        .map(|n| format!(" the {n}"))
        .unwrap_or_else(|| " a".to_string());

    err(
        format!(
            "'{name}' is not defined ({name} is{what} unit; since 0.2.0, write 1 {name} = to see it)"
        ),
        span,
    )
}

fn err(msg: impl Into<String>, span: Span) -> MathError {
    MathError::new(msg, span)
}

fn var_name(e: &Expr, what: &str) -> Result<String> {
    match &e.kind {
        ExprKind::Var(n) => Ok(n.clone()),
        _ => Err(err(format!("{what} must be a variable name"), e.span)),
    }
}

/// A 1-based index from a value.
fn to_index(v: &Value, span: Span) -> Result<usize> {
    match v.quantity() {
        Some(q)
            if q.is_dimensionless()
                && q.value >= 1.0
                && q.value.fract() == 0.0
                && q.value <= 1e9 =>
        {
            Ok(q.value as usize)
        }
        _ => Err(err("an index must be a whole number from 1", span)),
    }
}

fn index_get(v: &Value, idx: &[usize], span: Span) -> Result<Value> {
    let Value::Matrix(m) = v else {
        return Err(err(
            format!("cannot index {} (only matrices and vectors)", v.describe()),
            span,
        ));
    };
    let (r, c) = match idx {
        [i] if m.cols == 1 => (*i, 1),
        [i] if m.rows == 1 => (1, *i),
        [_] => return Err(err("use A[row, column] for a matrix", span)),
        [i, j] => (*i, *j),
        _ => return Err(err("an index needs one or two numbers", span)),
    };
    if r > m.rows || c > m.cols {
        return Err(err(
            format!(
                "index [{r}, {c}] is outside the {}×{} matrix",
                m.rows, m.cols
            ),
            span,
        ));
    }
    Ok(Value::Scalar(m.get(r - 1, c - 1)))
}

/// `old` with element `idx` set to `s`, growing the matrix (with zeros) as needed.
fn index_set(old: Option<Value>, idx: &[usize], s: Scalar, span: Span) -> Result<Value> {
    let m = match old {
        Some(Value::Matrix(m)) => m,
        _ => Matrix::new(0, 0, Vec::new()),
    };
    let (r, c) = match idx {
        [_] if m.rows > 1 && m.cols > 1 => {
            return Err(err("use A[row, column] for a matrix", span));
        }
        [i] if m.rows == 1 && m.cols > 1 => (1, *i),
        [i] => (*i, 1),
        [i, j] => (*i, *j),
        _ => return Err(err("an index needs one or two numbers", span)),
    };
    let rows = m.rows.max(r);
    let cols = m.cols.max(c);
    if rows * cols > MAX_ELEMENTS {
        return Err(err("matrix is too large", span));
    }
    let zero = Scalar::new(0.0, 0.0, s.dim);
    let mut data = vec![zero; rows * cols];
    for i in 0..m.rows {
        for j in 0..m.cols {
            data[i * cols + j] = m.get(i, j);
        }
    }
    data[(r - 1) * cols + (c - 1)] = s;
    Ok(Value::Matrix(Matrix::new(rows, cols, data)))
}

fn real(v: &Value, what: &str, span: Span) -> Result<Scalar> {
    match v.scalar() {
        Some(s) if s.is_real() => Ok(s),
        Some(_) => Err(err(
            format!("{what} must be a real number, not complex"),
            span,
        )),
        None => Err(err(
            format!("{what} must be a number, not {}", v.describe()),
            span,
        )),
    }
}

fn truth(v: &Value, span: Span) -> Result<bool> {
    Ok(real(v, "a condition", span)?.re != 0.0)
}

impl Env {
    /// A fresh environment with the constants `π`, `pi`, `e` and the imaginary unit `i`.
    pub fn new() -> Self {
        let mut vars = HashMap::new();
        vars.insert("π".to_string(), Value::number(PI));
        vars.insert("pi".to_string(), Value::number(PI));
        vars.insert("e".to_string(), Value::number(E));
        vars.insert("i".to_string(), Value::Scalar(Scalar::complex(0.0, 1.0)));
        // "not a number": a point [NaN, NaN] breaks a plotted line
        vars.insert("NaN".to_string(), Value::number(f64::NAN));
        Self {
            vars,
            funcs: HashMap::new(),
            defined: Default::default(),
            units: HashMap::new(),
            strict_names: false,
            base_dir: None,
            include_chain: Vec::new(),
            included_values: HashMap::new(),
            given: None,
        }
    }

    /// What `name` already means, if a definition of it would replace something.
    /// A variable can replace an earlier variable, a constant or a unit; a
    /// function (a separate namespace) an earlier or a built-in function.
    pub fn name_in_use(&self, name: &str, function: bool) -> Option<String> {
        let earlier = if function {
            self.funcs.contains_key(name)
        } else {
            self.defined.contains(name) && self.vars.contains_key(name)
        };
        if earlier {
            Some(format!(
                "'{name}' is already defined above; this replaces it"
            ))
        } else if function && builtins::is_builtin(name) {
            Some(format!(
                "'{name}' is a built-in function; this replaces it from here on"
            ))
        } else if function {
            None
        } else if CONSTANTS.contains(&name) {
            Some(format!(
                "'{name}' is a built-in constant; this replaces it from here on"
            ))
        } else {
            // a unit of the same name is fine: after a number ("5 A") and in a
            // display unit it stays the unit, elsewhere the name is the variable
            None
        }
    }

    /// What a unit definition of `name` would replace, if anything. A built-in
    /// unit cannot be redefined (results everywhere would change meaning).
    pub fn unit_name_in_use(&self, name: &str) -> std::result::Result<Option<String>, String> {
        if lookup_unit(name).is_some() {
            return Err(format!(
                "'{name}' is a built-in unit; choose another name for your unit"
            ));
        }
        if self.units.contains_key(name) {
            return Ok(Some(format!(
                "unit '{name}' is already defined above; this replaces it"
            )));
        }
        Ok(None)
    }

    /// A unit by name: the worksheet's own units, then the built-in ones.
    pub fn unit(&self, name: &str) -> Option<crate::units::Quantity> {
        self.units.get(name).copied().or_else(|| lookup_unit(name))
    }

    /// True when `name` is a unit here (built-in or defined by the worksheet).
    pub fn is_unit(&self, name: &str) -> bool {
        self.unit(name).is_some()
    }

    /// The worksheet's own units in force, sorted by name.
    pub fn user_units(&self) -> Vec<(String, crate::units::Quantity)> {
        let mut v: Vec<_> = self.units.iter().map(|(n, q)| (n.clone(), *q)).collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }

    /// Note that the worksheet defines unit `name`, without its size (see
    /// [`crate::Worksheet::names_before`]).
    pub fn declare_unit(&mut self, name: impl Into<String>) {
        self.units
            .insert(name.into(), crate::units::Quantity::number(f64::NAN));
    }

    /// True when `name` means something here (variable, function, constant or unit).
    pub fn is_known(&self, name: &str) -> bool {
        self.units.contains_key(name)
            || self.vars.contains_key(name)
            || self.funcs.contains_key(name)
            || self.defined.contains(name)
            || builtins::is_builtin(name)
            || lookup_unit(name).is_some()
    }

    /// True when `name` is a variable, function or constant here. Units do not
    /// count: a unit name at the start of a region is a new variable.
    pub fn is_defined(&self, name: &str) -> bool {
        self.vars.contains_key(name)
            || self.funcs.contains_key(name)
            || self.defined.contains(name)
            || builtins::is_builtin(name)
    }

    /// The names the worksheet has defined so far (variables and functions).
    pub fn defined_names(&self) -> impl Iterator<Item = &String> {
        self.defined.iter()
    }

    /// Note that the worksheet defines `name`, without a value (see
    /// [`crate::Worksheet::names_before`]).
    pub fn declare(&mut self, name: impl Into<String>) {
        self.defined.insert(name.into());
    }

    /// Names of this worksheet that `other`, included here, would change.
    pub(crate) fn replaced_by(&self, other: &Env) -> Vec<String> {
        let mut out: Vec<String> = other
            .defined
            .iter()
            .filter(|n| {
                let changes = |a: Option<bool>| a == Some(true);
                (self.defined.contains(*n)
                    && changes(
                        self.vars
                            .get(*n)
                            .map(|v| other.vars.get(*n).is_some_and(|o| o != v)),
                    ))
                    || changes(
                        self.funcs
                            .get(*n)
                            .map(|f| other.funcs.get(*n).is_some_and(|o| o != f)),
                    )
            })
            .cloned()
            .collect();
        for (n, q) in &other.units {
            if self.units.get(n).is_some_and(|own| own != q) {
                out.push(n.clone());
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// Take over the definitions of an included worksheet.
    pub(crate) fn absorb(&mut self, other: Env) {
        for name in other.defined {
            if let Some(v) = other.vars.get(&name) {
                self.vars.insert(name.clone(), v.clone());
            }
            if let Some(f) = other.funcs.get(&name) {
                self.funcs.insert(name.clone(), f.clone());
            }
            self.defined.insert(name);
        }
        self.units.extend(other.units);
    }

    pub fn var(&self, name: &str) -> Option<&Value> {
        self.vars.get(name)
    }

    pub fn function(&self, name: &str) -> Option<&UserFn> {
        self.funcs.get(name)
    }

    pub fn set_var(&mut self, name: impl Into<String>, value: Value) {
        self.vars.insert(name.into(), value);
    }

    /// Execute one statement, updating the environment for `:=`.
    pub fn exec(&mut self, stmt: &Stmt) -> Result<Outcome> {
        // inside a `given` block an equation or inequality is a condition
        if let (
            Some(list),
            Stmt::Eval {
                expr,
                explicit: false,
                unit: None,
            },
        ) = (&mut self.given, stmt)
            && expr.is_condition()
        {
            list.push(expr.clone());
            return Ok(Outcome::Condition);
        }
        let out = self.exec_inner(stmt);
        // `find(x, y)` ends the block, whether it solved or not
        let expr = match stmt {
            Stmt::Assign { expr, .. } | Stmt::Eval { expr, .. } => Some(expr),
            _ => None,
        };
        if self.given.is_some() && expr.is_some_and(|e| self.block_find(e)) {
            self.given = None;
        }
        out
    }

    /// Does `e` call `find` with names only (`find(x, y)`, the end of a `given` block)?
    fn block_find(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Call { name, args } => {
                (name == "find" && is_block_find(args)) || args.iter().any(|a| self.block_find(a))
            }
            ExprKind::Matrix { items, .. } => items.iter().any(|a| self.block_find(a)),
            ExprKind::Index { target, indices } => {
                self.block_find(target) || indices.iter().any(|a| self.block_find(a))
            }
            ExprKind::Assign { value, .. } => self.block_find(value),
            ExprKind::Unary { expr, .. } => self.block_find(expr),
            ExprKind::Binary { lhs, rhs, .. } => self.block_find(lhs) || self.block_find(rhs),
            _ => false,
        }
    }

    fn exec_inner(&mut self, stmt: &Stmt) -> Result<Outcome> {
        match stmt {
            // the worksheet does it: it knows the files and the number format
            Stmt::Include { span, .. } => Err(err("include works in a worksheet only", *span)),
            Stmt::Given => {
                self.given = Some(Vec::new());
                Ok(Outcome::Given)
            }
            Stmt::Assign { name, expr } => {
                let value = self.eval(expr)?;
                self.vars.insert(name.clone(), value.clone());
                self.defined.insert(name.clone());
                Ok(Outcome::Defined {
                    name: name.clone(),
                    value,
                })
            }
            Stmt::FnDef { name, params, body } => {
                if name == "if" {
                    return Err(err("'if' is reserved", body.span));
                }
                self.funcs.insert(
                    name.clone(),
                    UserFn {
                        params: params.clone(),
                        body: body.clone(),
                    },
                );
                self.defined.insert(name.clone());
                Ok(Outcome::FunctionDefined {
                    name: name.clone(),
                    params: params.clone(),
                })
            }
            // `v[2] := 5` at worksheet level sets one element of a global
            Stmt::Eval {
                expr:
                    Expr {
                        kind: ExprKind::Assign { target, value },
                        ..
                    },
                ..
            } => {
                let ExprKind::Index {
                    target: inner,
                    indices,
                } = &target.kind
                else {
                    return Err(err("use name := value", target.span));
                };
                let name = var_name(inner, "the matrix")?;
                let mut frame = Frame::new();
                let s = self.eval_in(value, &mut frame, 0, false)?;
                let s = s
                    .scalar()
                    .ok_or_else(|| err("a matrix element must be a number", value.span))?;
                let idx = self.indices(indices, &mut frame, 0)?;
                let new = index_set(self.vars.get(&name).cloned(), &idx, s, target.span)?;
                self.vars.insert(name.clone(), new.clone());
                Ok(Outcome::Defined { name, value: new })
            }
            Stmt::Symbolic { expr } => Ok(Outcome::Symbolic {
                expr: crate::symbolic::evaluate(self, expr)?,
            }),
            Stmt::UnitDef { name, expr } => {
                if let Err(m) = self.unit_name_in_use(name) {
                    return Err(err(m, expr.span));
                }
                let value = self.eval(expr)?;
                let q = match value.quantity() {
                    Some(q) if q.value != 0.0 => q,
                    Some(_) => return Err(err("a unit cannot be zero", expr.span)),
                    None => {
                        return Err(err(
                            format!(
                                "a unit must be a real number with a unit, like 9.80665 kN (got {})",
                                value.describe()
                            ),
                            expr.span,
                        ));
                    }
                };
                self.units.insert(name.clone(), q);
                Ok(Outcome::UnitDefined {
                    name: name.clone(),
                    value,
                })
            }
            Stmt::Eval { expr, unit, .. } => {
                // "A =" asks for a variable: a unit on its own is not shown as one
                if let ExprKind::Var(name) = &expr.kind
                    && !self.vars.contains_key(name)
                {
                    if lookup_unit(name).is_some() {
                        return Err(lone_unit_error(name, expr.span));
                    }
                    if self.units.contains_key(name) {
                        return Err(err(
                            format!(
                                "'{name}' is not defined ({name} is a unit of this worksheet; write 1 {name} = to see it)"
                            ),
                            expr.span,
                        ));
                    }
                }
                let value = self.eval(expr)?;
                let Some(unit) = unit else {
                    return Ok(Outcome::Value { value, unit: None });
                };
                let target = self.eval_in(unit, &mut Frame::new(), 0, true)?;
                let target = target
                    .quantity()
                    .ok_or_else(|| err("the display unit must be a unit like kN*m", unit.span))?;
                match value.dim() {
                    Some(d) if d == target.dim => {}
                    Some(d) => {
                        return Err(err(
                            format!(
                                "units do not match: the result is in {} but '{}' is {}",
                                unit_name(&d),
                                unit,
                                unit_name(&target.dim)
                            ),
                            unit.span,
                        ));
                    }
                    None => return Err(err("the matrix elements have different units", unit.span)),
                }
                if target.value == 0.0 {
                    return Err(err("the display unit is zero", unit.span));
                }
                Ok(Outcome::Value {
                    value,
                    unit: Some(DisplayUnit {
                        factor: target.value,
                        text: unit.to_string(),
                    }),
                })
            }
        }
    }

    /// Evaluate an expression with the current definitions.
    pub fn eval(&self, expr: &Expr) -> Result<Value> {
        self.eval_in(expr, &mut Frame::new(), 0, false)
    }

    /// The size of a unit given as text, like `kN*m`.
    pub fn unit_value(&self, src: &str) -> std::result::Result<crate::units::Quantity, String> {
        let expr = crate::parser::parse_expression(src.trim()).map_err(|e| e.message)?;
        let value = self
            .eval_in(&expr, &mut Frame::new(), 0, true)
            .map_err(|e| e.message)?;
        match value.quantity() {
            Some(q) if q.value > 0.0 && q.value.is_finite() => Ok(q),
            _ => Err(format!("'{}' is not a unit like kN*m", src.trim())),
        }
    }

    /// Evaluate `body` with the local variable `var` set to `value` (used by plots).
    pub fn eval_with(&self, body: &Expr, var: &str, value: Value) -> Result<Value> {
        self.with_var(body, var, value, &mut Frame::new(), 0)
    }

    /// The same with several local variables (`x` and `y` of a surface).
    pub fn eval_with_all(&self, body: &Expr, vars: &[(&str, Value)]) -> Result<Value> {
        let mut frame: Frame = (vars.iter())
            .map(|(name, v)| (name.to_string(), v.clone()))
            .collect();
        self.eval_in(body, &mut frame, 0, false)
    }

    fn indices(&self, indices: &[Expr], frame: &mut Frame, depth: usize) -> Result<Vec<usize>> {
        indices
            .iter()
            .map(|i| to_index(&self.eval_in(i, frame, depth, false)?, i.span))
            .collect()
    }

    /// `units_first`: resolve names as units before variables (for `5 m` and `= kN*m`).
    fn eval_in(
        &self,
        e: &Expr,
        frame: &mut Frame,
        depth: usize,
        units_first: bool,
    ) -> Result<Value> {
        if crate::stop::requested() {
            return Err(err(crate::stop::MESSAGE, e.span));
        }
        let v = match &e.kind {
            ExprKind::Num(v) => Value::number(*v),
            ExprKind::Imag(v) => Value::Scalar(Scalar::complex(0.0, *v)),
            ExprKind::Var(name) => self.lookup(name, frame, units_first, e.span)?,
            ExprKind::Text(_) => {
                return Err(err(
                    "text is only used for a file name, as in READCSV(\"data.csv\")",
                    e.span,
                ));
            }
            ExprKind::Matrix { rows, cols, items } => {
                let mut data = Vec::with_capacity(items.len());
                for it in items {
                    match self.eval_in(it, frame, depth, units_first)? {
                        Value::Scalar(s) => data.push(s),
                        Value::Matrix(_) => {
                            return Err(err("a matrix element must be a number", it.span));
                        }
                    }
                }
                Value::Matrix(Matrix::new(*rows, *cols, data))
            }
            ExprKind::Index { target, indices } => {
                let v = self.eval_in(target, frame, depth, units_first)?;
                let idx = self.indices(indices, frame, depth)?;
                index_get(&v, &idx, e.span)?
            }
            ExprKind::Assign { target, value } => {
                let v = self.eval_in(value, frame, depth, units_first)?;
                self.assign(target, v.clone(), frame, depth)?;
                v
            }
            ExprKind::Unary {
                op: UnOp::Neg,
                expr,
            } => self.eval_in(expr, frame, depth, units_first)?.neg(),
            ExprKind::Unary {
                op: UnOp::Unit,
                expr,
            } => self.eval_in(expr, frame, depth, true)?,
            ExprKind::Unary {
                op: UnOp::Factorial,
                expr,
            } => {
                let v = self.eval_in(expr, frame, depth, units_first)?;
                let n = match v.quantity() {
                    Some(q) if q.is_dimensionless() && q.value >= 0.0 && q.value.fract() == 0.0 => {
                        q.value
                    }
                    _ => return Err(err("factorial needs a non-negative whole number", e.span)),
                };
                Value::number((1..=(n.min(171.0) as u64)).fold(1.0, |acc, k| acc * k as f64))
            }
            // A^T transposes, unless T is defined
            ExprKind::Binary {
                op: BinOp::Pow,
                lhs,
                rhs,
            } if matches!(&rhs.kind, ExprKind::Var(t) if t == "T")
                && self.current("T", frame).is_none() =>
            {
                match self.eval_in(lhs, frame, depth, units_first)? {
                    Value::Matrix(m) => Value::Matrix(m.transpose()),
                    _ => {
                        return Err(err(
                            "'T' is not defined (A^T transposes a matrix)",
                            rhs.span,
                        ));
                    }
                }
            }
            ExprKind::Binary { op, lhs, rhs } => {
                let a = self.eval_in(lhs, frame, depth, units_first)?;
                let b = self.eval_in(rhs, frame, depth, units_first)?;
                binary(*op, &a, &b, e.span, rhs.span)?
            }
            ExprKind::Call { name, args } => {
                self.call(name, args, e.span, frame, depth, units_first)?
            }
        };
        // the constant NaN itself (a gap marker for plotted point lists)
        if matches!(&e.kind, ExprKind::Var(n) if n == "NaN") {
            return Ok(v);
        }
        check_finite(v, e.span)
    }

    /// `x := v` or `A[i] := v` inside a block: writes a local variable.
    fn assign(&self, target: &Expr, v: Value, frame: &mut Frame, depth: usize) -> Result<()> {
        let (name, new) = match &target.kind {
            ExprKind::Var(name) => (name.clone(), v),
            ExprKind::Index {
                target: inner,
                indices,
            } => {
                let name = var_name(inner, "the matrix")?;
                let idx = self.indices(indices, frame, depth)?;
                let s = v
                    .scalar()
                    .ok_or_else(|| err("a matrix element must be a number", target.span))?;
                (
                    name.clone(),
                    index_set(self.current(&name, frame), &idx, s, target.span)?,
                )
            }
            _ => {
                return Err(err(
                    "left side of ':=' must be a name or an element like v[i]",
                    target.span,
                ));
            }
        };
        match frame.iter_mut().rev().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = new,
            None => frame.push((name, new)),
        }
        Ok(())
    }

    fn lookup(&self, name: &str, frame: &Frame, units_first: bool, span: Span) -> Result<Value> {
        if units_first && let Some(u) = self.unit(name) {
            return Ok(u.into());
        }
        if let Some(v) = self.current(name, frame) {
            return Ok(v);
        }
        if let Some(u) = self.unit(name) {
            return Ok(u.into());
        }
        if self.funcs.contains_key(name) || builtins::is_builtin(name) {
            return Err(err(
                format!("'{name}' is a function — call it like {name}(x)"),
                span,
            ));
        }
        Err(err(format!("'{name}' is not defined"), span))
    }

    /// Current value of `name` (local first), if any.
    fn current(&self, name: &str, frame: &Frame) -> Option<Value> {
        frame
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
            .or_else(|| self.vars.get(name).cloned())
    }

    /// Evaluate `body` with `var` bound to `val`, then forget the binding.
    fn with_var(
        &self,
        body: &Expr,
        var: &str,
        val: Value,
        frame: &mut Frame,
        depth: usize,
    ) -> Result<Value> {
        let mark = frame.len();
        frame.push((var.to_string(), val));
        let r = self.eval_in(body, frame, depth, false);
        frame.truncate(mark);
        r
    }

    /// `body` as a real function of `var` (with unit `dim`). For `lhs == rhs` it is lhs − rhs.
    /// The function's unit is stored in `out_dim`.
    fn real_fn<'s>(
        &'s self,
        body: &'s Expr,
        var: &'s str,
        dim: Dim,
        frame: &'s mut Frame,
        depth: usize,
        out_dim: &'s mut Option<Dim>,
    ) -> impl FnMut(f64) -> std::result::Result<f64, String> + 's {
        move |t: f64| {
            let x = Value::Scalar(Scalar::new(t, 0.0, dim));
            let v = match &body.kind {
                ExprKind::Binary {
                    op: BinOp::Eq,
                    lhs,
                    rhs,
                } => {
                    let a = self
                        .with_var(lhs, var, x.clone(), frame, depth)
                        .map_err(|e| e.message)?;
                    let b = self
                        .with_var(rhs, var, x, frame, depth)
                        .map_err(|e| e.message)?;
                    a.sub(&b)?
                }
                _ => self
                    .with_var(body, var, x, frame, depth)
                    .map_err(|e| e.message)?,
            };
            let s = v
                .scalar()
                .filter(Scalar::is_real)
                .ok_or("the function must give a real number")?;
            match out_dim {
                Some(d) if *d != s.dim => return Err("the function's unit changes".into()),
                Some(_) => {}
                None => *out_dim = Some(s.dim),
            }
            Ok(s.re)
        }
    }

    fn call(
        &self,
        name: &str,
        args: &[Expr],
        span: Span,
        frame: &mut Frame,
        depth: usize,
        units_first: bool,
    ) -> Result<Value> {
        if crate::symbolic::SYMBOLIC_ONLY.contains(&name) && !self.funcs.contains_key(name) {
            return self.algebra_numeric(name, args, span, frame, depth, units_first);
        }
        // User functions win over built-ins, so users can redefine e.g. `log`.
        if let Some(f) = self.funcs.get(name) {
            if f.params.len() != args.len() {
                return Err(err(
                    format!(
                        "{name} takes {} argument(s) but got {}",
                        f.params.len(),
                        args.len()
                    ),
                    span,
                ));
            }
            if depth >= MAX_CALL_DEPTH {
                return Err(err(
                    format!("{name}: too many nested calls (infinite recursion?)"),
                    span,
                ));
            }
            let mut inner = Frame::with_capacity(args.len());
            for (p, a) in f.params.iter().zip(args) {
                inner.push((p.clone(), self.eval_in(a, frame, depth, units_first)?));
            }
            return self.eval_in(&f.body, &mut inner, depth + 1, false);
        }

        let usage = |sig: &str| err(format!("usage: {sig}"), span);
        let limit = |n: usize| {
            if n > MAX_ITERATIONS {
                Err(err("the loop ran too long (endless loop?)", span))
            } else {
                Ok(())
            }
        };
        match (name, args) {
            // `if` is lazy so recursive definitions like fact(n) := if(n<=1, 1, n*fact(n-1)) terminate.
            ("if", [c, a, b]) => {
                let c = self.eval_in(c, frame, depth, units_first)?;
                let branch = if truth(&c, span)? { a } else { b };
                return self.eval_in(branch, frame, depth, units_first);
            }
            ("if", _) => return Err(usage("if(cond, a, b)")),
            ("line", steps) if !steps.is_empty() => {
                let mut last = Value::number(0.0);
                for s in steps {
                    last = self.eval_in(s, frame, depth, units_first)?;
                }
                return Ok(last);
            }
            ("line", _) => return Err(usage("line(step1, step2, …)")),
            ("for", [var, range, body]) => {
                let var_expr =
                    Expr::new(ExprKind::Var(var_name(var, "the loop variable")?), var.span);
                let values = match self.eval_in(range, frame, depth, units_first)? {
                    Value::Matrix(m) => m.data,
                    Value::Scalar(s) => vec![s],
                };
                let mut last = Value::number(0.0);
                for v in values {
                    self.assign(&var_expr, Value::Scalar(v), frame, depth)?;
                    last = self.eval_in(body, frame, depth, units_first)?;
                }
                return Ok(last);
            }
            ("for", [init, cond, step, body]) => {
                self.eval_in(init, frame, depth, units_first)?;
                let mut last = Value::number(0.0);
                let mut n = 0;
                while truth(&self.eval_in(cond, frame, depth, units_first)?, cond.span)? {
                    n += 1;
                    limit(n)?;
                    last = self.eval_in(body, frame, depth, units_first)?;
                    self.eval_in(step, frame, depth, units_first)?;
                }
                return Ok(last);
            }
            ("for", _) => return Err(usage("for(i, 1..n, body) or for(init, cond, step, body)")),
            ("while", [cond, body]) => {
                let mut last = Value::number(0.0);
                let mut n = 0;
                while truth(&self.eval_in(cond, frame, depth, units_first)?, cond.span)? {
                    n += 1;
                    limit(n)?;
                    last = self.eval_in(body, frame, depth, units_first)?;
                }
                return Ok(last);
            }
            ("while", _) => return Err(usage("while(cond, body)")),
            ("solve", [f, x, rest @ ..]) if rest.is_empty() || rest.len() == 2 => {
                return self.solve(f, x, rest, span, frame, depth);
            }
            ("solve", _) => return Err(usage("solve(f, x) or solve(f, x, a, b)")),
            ("find", names)
                if is_block_find(names) && (self.given.is_some() || names.len() != 2) =>
            {
                return self.find_block(names, span, frame, depth);
            }
            ("find", [eqs, xs]) => return self.find(eqs, xs, span, frame, depth),
            ("READCSV", [file]) => return self.read_csv(file),
            ("READCSV", _) => return Err(usage("READCSV(\"file.csv\")")),
            ("find", _) => {
                return Err(usage(
                    "find([eq1; eq2], [x; y]), or find(x, y) after 'given'",
                ));
            }
            ("odesolve", [f, t, y, y0, t0, t1, rest @ ..]) if rest.len() <= 1 => {
                return self.ode(
                    false,
                    [f, t, y, y0, t0, t1],
                    rest.first(),
                    span,
                    frame,
                    depth,
                );
            }
            ("odesolve", _) => {
                return Err(usage(
                    "odesolve(f, t, y, y0, t0, t1) or odesolve(f, t, y, y0, t0, t1, n)",
                ));
            }
            ("rkfixed", [f, t, y, y0, t0, t1, n]) => {
                return self.ode(true, [f, t, y, y0, t0, t1], Some(n), span, frame, depth);
            }
            ("rkfixed", _) => return Err(usage("rkfixed(f, t, y, y0, t0, t1, n)")),
            ("integral", [f, x, a, b]) => {
                let var = var_name(x, "the integration variable")?;
                let a = real(
                    &self.eval_in(a, frame, depth, false)?,
                    "the lower limit",
                    span,
                )?;
                let b = real(
                    &self.eval_in(b, frame, depth, false)?,
                    "the upper limit",
                    span,
                )?;
                if a.dim != b.dim {
                    return Err(err("the limits need the same unit", span));
                }
                let mut fdim = None;
                let v = {
                    let mut g = self.real_fn(f, &var, a.dim, frame, depth, &mut fdim);
                    numeric::integrate(&mut g, a.re, b.re).map_err(|m| err(m, span))?
                };
                let dim = dim_mul(fdim.unwrap_or_default(), a.dim);
                return Ok(Value::Scalar(Scalar::new(v, 0.0, dim)));
            }
            ("integral", [_, _]) => {
                return Err(err(
                    "integral(f, x) gives the antiderivative symbolically: end the line with → (type ->)",
                    span,
                ));
            }
            ("integral", _) => return Err(usage("integral(f, x, a, b)")),
            ("diff", [f, x, at @ ..]) if at.len() <= 1 => {
                let var = var_name(x, "the variable")?;
                let at = match at {
                    [a] => self.eval_in(a, frame, depth, false)?,
                    _ => self.current(&var, frame).ok_or_else(|| {
                        err(format!("'{var}' has no value — use diff(f, {var}, at) (symbolic diff comes later)"), span)
                    })?,
                };
                let at = real(&at, "the point", span)?;
                let mut fdim = None;
                let v = {
                    let mut g = self.real_fn(f, &var, at.dim, frame, depth, &mut fdim);
                    numeric::derivative(&mut g, at.re).map_err(|m| err(m, span))?
                };
                return Ok(Value::Scalar(Scalar::new(
                    v,
                    0.0,
                    dim_div(fdim.unwrap_or_default(), at.dim),
                )));
            }
            ("diff", _) => return Err(usage("diff(f, x) or diff(f, x, at)")),
            ("sum" | "product", [f, i, a, b]) => {
                let var = var_name(i, "the index")?;
                let a = real(&self.eval_in(a, frame, depth, false)?, "the start", span)?;
                let b = real(&self.eval_in(b, frame, depth, false)?, "the end", span)?;
                if !a.is_dimensionless()
                    || !b.is_dimensionless()
                    || a.re.fract() != 0.0
                    || b.re.fract() != 0.0
                {
                    return Err(err("the index range must be whole numbers", span));
                }
                if b.re - a.re >= MAX_ITERATIONS as f64 {
                    return Err(err("the index range is too long", span));
                }
                let mut acc: Option<Value> = None;
                let mut k = a.re;
                while k <= b.re {
                    let v = self.with_var(f, &var, Value::number(k), frame, depth)?;
                    acc = Some(match acc {
                        None => v,
                        Some(prev) if name == "sum" => prev.add(&v).map_err(|m| err(m, f.span))?,
                        Some(prev) => prev.mul(&v).map_err(|m| err(m, f.span))?,
                    });
                    k += 1.0;
                }
                return Ok(
                    acc.unwrap_or_else(|| Value::number(if name == "sum" { 0.0 } else { 1.0 }))
                );
            }
            _ => {}
        }

        let mut values = Vec::with_capacity(args.len());
        for a in args {
            values.push(self.eval_in(a, frame, depth, units_first)?);
        }
        match builtins::call_value(name, &values) {
            Some(Ok(v)) => Ok(v),
            Some(Err(msg)) => Err(err(msg, span)),
            None if self.current(name, frame).is_some() => {
                Err(err(format!("'{name}' is a variable, not a function"), span))
            }
            None => Err(err(format!("function '{name}' is not defined"), span)),
        }
    }

    /// With '=' the algebra functions give the value: expand((x + 1)^2) at
    /// the x defined above; with symbols left over, the error points to '→'.
    #[inline(never)]
    fn algebra_numeric(
        &self,
        name: &str,
        args: &[Expr],
        span: Span,
        frame: &mut Frame,
        depth: usize,
        units_first: bool,
    ) -> Result<Value> {
        let hint = |e: MathError| {
            if e.message.contains("is not defined") {
                err(
                    format!(
                        "{} — {name}(…) with symbols works with → (type ->) instead of =",
                        e.message
                    ),
                    e.span.unwrap_or(span),
                )
            } else {
                e
            }
        };
        match (name, args) {
            ("expand" | "factor" | "simplify", [f]) => {
                self.eval_in(f, frame, depth, units_first).map_err(hint)
            }
            ("substitute", [f, x, v]) => {
                let var = var_name(x, "the second argument")?;
                let v = self.eval_in(v, frame, depth, units_first)?;
                self.with_var(f, &var, v, frame, depth).map_err(hint)
            }
            ("substitute", _) => Err(err("usage: substitute(f, x, value)", span)),
            _ => Err(err(format!("usage: {name}(f)"), span)),
        }
    }

    /// `find([x^2 + y^2 == 25; y == x + 1], [x; y])`: a system of equations,
    /// solved from the values the unknowns have above (or 1).
    /// `odesolve(f, t, y, y0, t0, t1, n)`: y' = f(t, y) from y(t0) = y0 to t1.
    /// y is a number or a vector (a system); the result is a table with a row
    /// per time: t, then y. `fixed`: classic RK4 with n steps (`rkfixed`);
    /// otherwise adaptive Dormand–Prince, reported at n + 1 times (n = 100).
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn ode(
        &self,
        fixed: bool,
        [f, t, y, y0, t0, t1]: [&Expr; 6],
        n: Option<&Expr>,
        span: Span,
        frame: &mut Frame,
        depth: usize,
    ) -> Result<Value> {
        let name = if fixed { "rkfixed" } else { "odesolve" };
        let tvar = var_name(t, "the time variable")?;
        let yvar = var_name(y, "the unknown")?;
        if tvar == yvar {
            return Err(err("t and y must be different names", y.span));
        }
        let (start, vector) = match self.eval_in(y0, frame, depth, false)? {
            Value::Scalar(s) => (vec![s], false),
            Value::Matrix(m) if m.cols == 1 || m.rows == 1 => (m.data.clone(), true),
            Value::Matrix(_) => {
                return Err(err("y0 must be a number or a vector", y0.span));
            }
        };
        if start.iter().any(|s| !s.is_real()) {
            return Err(err("y0 must hold real numbers", y0.span));
        }
        let ta = real(&self.eval_in(t0, frame, depth, false)?, "t0", t0.span)?;
        let tb = real(&self.eval_in(t1, frame, depth, false)?, "t1", t1.span)?;
        if ta.dim != tb.dim {
            return Err(err("t0 and t1 need the same unit", t1.span));
        }
        if ta.re == tb.re {
            return Err(err("t1 must differ from t0", t1.span));
        }
        let steps = match n {
            Some(n) => match self.eval_in(n, frame, depth, false)?.quantity() {
                Some(q)
                    if q.is_dimensionless()
                        && q.value >= 1.0
                        && q.value.fract() == 0.0
                        && q.value <= 100_000.0 =>
                {
                    q.value as usize
                }
                _ => return Err(err("n must be a whole number from 1 to 100000", n.span)),
            },
            None => 100,
        };
        let dims: Vec<Dim> = start.iter().map(|s| s.dim).collect();
        let want: Vec<Dim> = dims.iter().map(|d| dim_div(*d, ta.dim)).collect();
        let k = dims.len();
        let mut rhs = |tv: f64, yv: &[f64]| -> std::result::Result<Vec<f64>, String> {
            let yval = if vector {
                Value::Matrix(Matrix::column(
                    yv.iter()
                        .zip(&dims)
                        .map(|(v, d)| Scalar::new(*v, 0.0, *d))
                        .collect(),
                ))
            } else {
                Value::Scalar(Scalar::new(yv[0], 0.0, dims[0]))
            };
            let mark = frame.len();
            frame.push((tvar.clone(), Value::Scalar(Scalar::new(tv, 0.0, ta.dim))));
            frame.push((yvar.clone(), yval));
            let out = self.eval_in(f, frame, depth, false);
            frame.truncate(mark);
            let out = match out.map_err(|e| e.message)? {
                Value::Scalar(s) => vec![s],
                Value::Matrix(m) if m.cols == 1 || m.rows == 1 => m.data,
                Value::Matrix(_) => return Err("f must give a number or a vector".into()),
            };
            if out.len() != k {
                return Err(format!("f gives {} values but y has {k}", out.len()));
            }
            for (j, s) in out.iter().enumerate() {
                if !s.is_real() {
                    return Err("f must give real numbers".into());
                }
                if s.dim != want[j] {
                    return Err(format!(
                        "units do not match: dy/dt{} should be in {} (y per t) but f gives {}",
                        if vector {
                            format!("[{}]", j + 1)
                        } else {
                            String::new()
                        },
                        unit_name(&want[j]),
                        unit_name(&s.dim)
                    ));
                }
            }
            Ok(out.iter().map(|s| s.re).collect())
        };
        let y0v: Vec<f64> = start.iter().map(|s| s.re).collect();
        let first = rhs(ta.re, &y0v).map_err(|m| err(format!("{name}: {m}"), f.span))?;
        let points = if fixed {
            numeric::rk4(&mut rhs, ta.re, &y0v, tb.re, steps)
        } else {
            let scale: Vec<f64> = y0v
                .iter()
                .zip(&first)
                .map(|(y, d)| y.abs().max(d.abs() * (tb.re - ta.re).abs()).max(1e-300))
                .collect();
            numeric::dopri(&mut rhs, ta.re, &y0v, tb.re, steps, &scale)
        }
        .map_err(|m| err(format!("{name}: {m}"), span))?;
        let mut data = Vec::with_capacity(points.len() * (k + 1));
        for (tv, yv) in &points {
            data.push(Scalar::new(*tv, 0.0, ta.dim));
            data.extend(yv.iter().zip(&dims).map(|(v, d)| Scalar::new(*v, 0.0, *d)));
        }
        Ok(Value::Matrix(Matrix::new(points.len(), k + 1, data)))
    }

    #[inline(never)]
    fn read_csv(&self, file: &Expr) -> Result<Value> {
        let ExprKind::Text(path) = &file.kind else {
            return Err(err(
                "READCSV needs the file name in quotes: READCSV(\"data.csv\")",
                file.span,
            ));
        };
        crate::csv::read(path, self.base_dir.as_deref())
            .map(Value::Matrix)
            .map_err(|m| err(m, file.span))
    }

    #[inline(never)]
    fn find(
        &self,
        eqs: &Expr,
        unknowns: &Expr,
        span: Span,
        frame: &mut Frame,
        depth: usize,
    ) -> Result<Value> {
        let list = |e: &Expr| -> Vec<Expr> {
            match &e.kind {
                ExprKind::Matrix { items, .. } => items.clone(),
                _ => vec![e.clone()],
            }
        };
        let eqs = list(eqs);
        let names = list(unknowns)
            .iter()
            .map(|x| var_name(x, "each unknown"))
            .collect::<Result<Vec<String>>>()?;
        self.find_with(eqs, names, unknowns.span, span, frame, depth)
    }

    /// `find(x, y)` at the end of a `given` block.
    #[inline(never)]
    fn find_block(
        &self,
        names: &[Expr],
        span: Span,
        frame: &mut Frame,
        depth: usize,
    ) -> Result<Value> {
        let Some(conditions) = &self.given else {
            return Err(err(
                "find(x, y) solves the equations of a 'given' block: write 'given' in a region above, then the equations (x + y == 3)",
                span,
            ));
        };
        if conditions.is_empty() {
            return Err(err(
                "the 'given' block above has no equations: write each in a region between 'given' and find, as x + y == 3",
                span,
            ));
        }
        let names: Vec<String> = names
            .iter()
            .map(|n| var_name(n, "each unknown"))
            .collect::<Result<_>>()?;
        self.find_with(conditions.clone(), names, span, span, frame, depth)
    }

    /// Solve `eqs` (equations, inequalities or expressions that should be 0)
    /// for the unknowns `names`, from their values above.
    #[inline(never)]
    fn find_with(
        &self,
        eqs: Vec<Expr>,
        names: Vec<String>,
        names_span: Span,
        span: Span,
        frame: &mut Frame,
        depth: usize,
    ) -> Result<Value> {
        let unknowns_span = names_span;
        // `0 < x < 5` is two conditions
        let eqs: Vec<Expr> = eqs.iter().flat_map(Expr::links).collect();
        if let Some(i) = (1..names.len()).find(|&i| names[..i].contains(&names[i])) {
            return Err(err(
                format!("'{}' is listed twice", names[i]),
                unknowns_span,
            ));
        }
        // inequalities narrow the answer down; only equations pin it
        let equations = eqs.iter().filter(|e| !is_inequality(e)).count();
        if equations < names.len() {
            return Err(err(
                format!(
                    "find needs as many equations as unknowns ({} equations, {} unknowns)",
                    equations,
                    names.len()
                ),
                span,
            ));
        }
        // start values: what the unknowns hold above, with their units
        let mut start = Vec::with_capacity(names.len());
        for n in &names {
            let q = match self.current(n, frame) {
                Some(v) => match v.scalar() {
                    Some(s) if s.is_real() => s,
                    _ => {
                        return Err(err(
                            format!("the start value of '{n}' must be a real number"),
                            unknowns_span,
                        ));
                    }
                },
                None => Scalar::number(1.0),
            };
            start.push(q);
        }
        let dims: Vec<Dim> = start.iter().map(|s| s.dim).collect();
        // residual i: lhs − rhs (with the size of the terms), or the expression itself
        let eval_eqs = |x: &[f64], frame: &mut Frame| -> Result<Vec<(Scalar, f64)>> {
            let mark = frame.len();
            for (j, n) in names.iter().enumerate() {
                frame.push((n.clone(), Value::Scalar(Scalar::new(x[j], 0.0, dims[j]))));
            }
            let mut out = Vec::with_capacity(eqs.len());
            let mut res = Ok(());
            for e in &eqs {
                let r = match &e.kind {
                    ExprKind::Binary {
                        op: op @ (BinOp::Eq | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge),
                        lhs,
                        rhs,
                    } => (|| {
                        let a = real(
                            &self.eval_in(lhs, frame, depth, false)?,
                            "each side",
                            e.span,
                        )?;
                        let b = real(
                            &self.eval_in(rhs, frame, depth, false)?,
                            "each side",
                            e.span,
                        )?;
                        let mut d = a
                            .sub(b)
                            .map_err(|m| err(format!("{m} (in this equation)"), e.span))?;
                        // an inequality that holds counts as 0; else by how much it fails
                        d.re = match op {
                            BinOp::Lt | BinOp::Le => d.re.max(0.0),
                            BinOp::Gt | BinOp::Ge => d.re.min(0.0),
                            _ => d.re,
                        };
                        Ok((d, a.re.abs().max(b.re.abs())))
                    })(),
                    _ => real(
                        &self.eval_in(e, frame, depth, false)?,
                        "each equation",
                        e.span,
                    )
                    .map(|s| (s, 0.0)),
                };
                match r {
                    Ok(r) => out.push(r),
                    Err(e) => {
                        res = Err(e);
                        break;
                    }
                }
            }
            frame.truncate(mark);
            res.map(|_| out)
        };
        let x0: Vec<f64> = start.iter().map(|s| s.re).collect();
        let first = eval_eqs(&x0, frame).map_err(|mut e| {
            if e.message.contains("units do not match") && start.iter().any(|s| s.dim == [0; 7]) {
                e.message.push_str(
                    " — give each unknown a start value with its unit above, e.g. x := 1 m",
                );
            }
            e
        })?;
        let res_dims: Vec<Dim> = first.iter().map(|(s, _)| s.dim).collect();
        let scale: Vec<f64> = first
            .iter()
            .map(|(s, t)| {
                let v = s.re.abs().max(*t);
                if v > 0.0 && v.is_finite() { v } else { 1.0 }
            })
            .collect();
        let typical: Vec<f64> = x0.iter().map(|x| x.abs().max(1e-6)).collect();
        let mut residual = |x: &[f64]| -> std::result::Result<Vec<f64>, String> {
            let r = eval_eqs(x, frame).map_err(|e| e.message)?;
            if r.iter().zip(&res_dims).any(|((s, _), d)| s.dim != *d) {
                return Err("an equation's unit changes".into());
            }
            Ok(r.iter().zip(&scale).map(|((s, _), k)| s.re / k).collect())
        };
        // start points: the values above; with inequalities, when that start
        // leads to an answer they rule out, also mirrored and scaled copies
        let mut starts = vec![x0.clone()];
        if eqs.iter().any(is_inequality) {
            let n = x0.len().min(4);
            for factor in [1.0, 10.0, 0.1] {
                for signs in 0..(1u32 << n) {
                    let x: Vec<f64> = x0
                        .iter()
                        .enumerate()
                        .map(|(j, v)| {
                            let v = if *v == 0.0 { 1.0 } else { *v } * factor;
                            if j < n && signs & (1 << j) != 0 {
                                -v
                            } else {
                                v
                            }
                        })
                        .collect();
                    if !starts.contains(&x) {
                        starts.push(x);
                    }
                }
            }
        }
        // the first start that solves everything wins; else the first answer
        let mut found = None;
        let mut last_err = None;
        for start in &starts {
            match numeric::solve_system(&mut residual, start, &typical) {
                Ok(x) => {
                    let exact = residual(&x).is_ok_and(|r| r.iter().all(|v| v.abs() <= 1e-9));
                    if exact {
                        found = Some(x);
                        break;
                    }
                    found.get_or_insert(x);
                }
                Err(m) => last_err = Some(m),
            }
        }
        drop(residual);
        let x = match (found, last_err) {
            (Some(x), _) => x,
            (None, Some(m)) => return Err(err(m, span)),
            (None, None) => {
                return Err(err(
                    "no solution found: try other start values (define the unknowns above find)",
                    span,
                ));
            }
        };
        let at = eval_eqs(&x, frame)?;
        let solved = at.iter().zip(&scale).all(|((s, t), k)| {
            let size = if *t > 0.0 { *t } else { *k };
            s.re.abs() <= 1e-9 * size.max(1e-300) || s.re == 0.0
        });
        if !solved {
            return Err(err(
                "no solution found: try other start values (define the unknowns above find)",
                span,
            ));
        }
        let vals: Vec<Scalar> = x
            .iter()
            .zip(&dims)
            .map(|(v, d)| Scalar::new(*v, 0.0, *d).cleaned())
            .collect();
        Ok(match vals.as_slice() {
            [one] => Value::Scalar(*one),
            _ => Value::Matrix(Matrix::column(vals)),
        })
    }

    #[inline(never)]
    fn solve(
        &self,
        f: &Expr,
        x: &Expr,
        bounds: &[Expr],
        span: Span,
        frame: &mut Frame,
        depth: usize,
    ) -> Result<Value> {
        let var = var_name(x, "the unknown")?;
        let (bounds, guess, dim) = match bounds {
            [a, b] => {
                let a = real(
                    &self.eval_in(a, frame, depth, false)?,
                    "the lower bound",
                    span,
                )?;
                let b = real(
                    &self.eval_in(b, frame, depth, false)?,
                    "the upper bound",
                    span,
                )?;
                if a.dim != b.dim {
                    return Err(err("the bounds need the same unit", span));
                }
                (Some((a.re, b.re)), 0.0, a.dim)
            }
            _ => {
                let q = self.current(&var, frame).and_then(|v| v.quantity());
                (
                    None,
                    q.map_or(1.0, |q| q.value),
                    q.map(|q| q.dim).unwrap_or_default(),
                )
            }
        };
        let mut fdim = None;
        let mut g = self.real_fn(f, &var, dim, frame, depth, &mut fdim);
        let roots = match bounds {
            Some((a, b)) => numeric::roots_in(&mut g, a, b, 400),
            None => {
                // report a real error (undefined name, unit mismatch) instead of "no solution"
                g(guess).map_err(|m| err(m, span))?;
                numeric::root_near(&mut g, guess).into_iter().collect()
            }
        };
        let to_scalar = |r: f64| Scalar::new(r, 0.0, dim);
        match roots.as_slice() {
            [] if bounds.is_some() => Err(err("no solution found between the bounds", span)),
            [] => Err(err(
                "no solution found (try solve(f, x, a, b) with bounds)",
                span,
            )),
            [r] => Ok(Value::Scalar(to_scalar(*r))),
            many => Ok(Value::Matrix(Matrix::column(
                many.iter().map(|r| to_scalar(*r)).collect(),
            ))),
        }
    }
}

fn binary(op: BinOp, a: &Value, b: &Value, span: Span, rhs_span: Span) -> Result<Value> {
    let wrap = |r: std::result::Result<Value, String>| {
        r.map_err(|m| {
            if m.starts_with("division by zero") && op == BinOp::Div {
                err(m, rhs_span)
            } else {
                err(m, span)
            }
        })
    };
    let cmp = |f: fn(f64, f64, f64) -> bool| -> Result<Value> {
        let (x, y) = (
            real(a, "a compared value", span)?,
            real(b, "a compared value", span)?,
        );
        if x.dim != y.dim {
            return Err(err(
                format!(
                    "units do not match: {} and {}",
                    unit_name(&x.dim),
                    unit_name(&y.dim)
                ),
                span,
            ));
        }
        let tol = 1e-12 * x.re.abs().max(y.re.abs()).max(1.0);
        Ok(Value::number(if f(x.re, y.re, tol) { 1.0 } else { 0.0 }))
    };
    match op {
        BinOp::Add => wrap(a.add(b)),
        BinOp::Sub => wrap(a.sub(b)),
        BinOp::Mul => wrap(a.mul(b)),
        BinOp::Div => wrap(a.div(b)),
        BinOp::Pow => wrap(a.pow(b)),
        BinOp::Range => wrap(make_range(a, b, None)),
        // both sides are comparisons (a chain `a < b < c`)
        BinOp::And => Ok(Value::number(a.as_f64().min(b.as_f64()))),
        BinOp::Eq => match (a.scalar(), b.scalar()) {
            // complex numbers can be tested for equality, not ordered
            (Some(x), Some(y)) if !x.is_real() || !y.is_real() => {
                let d = x.sub(y).map_err(|m| err(m, span))?;
                Ok(Value::number(if d.abs() <= 1e-12 * x.abs().max(1.0) {
                    1.0
                } else {
                    0.0
                }))
            }
            _ => cmp(|x, y, t| (x - y).abs() <= t),
        },
        BinOp::Ne => cmp(|x, y, t| (x - y).abs() > t),
        BinOp::Lt => cmp(|x, y, _| x < y),
        BinOp::Le => cmp(|x, y, t| x <= y + t),
        BinOp::Gt => cmp(|x, y, _| x > y),
        BinOp::Ge => cmp(|x, y, t| x + t >= y),
    }
}

fn check_finite(v: Value, span: Span) -> Result<Value> {
    if v.is_finite() {
        return Ok(v);
    }
    // NaN inside a matrix is allowed: a [NaN, NaN] row breaks a plotted line
    if let Value::Matrix(m) = &v
        && m.data
            .iter()
            .all(|s| s.re.is_nan() || s.im.is_nan() || (s.re.is_finite() && s.im.is_finite()))
    {
        return Ok(v);
    }
    let nan = match &v {
        Value::Scalar(s) => s.re.is_nan() || s.im.is_nan(),
        Value::Matrix(m) => m.data.iter().any(|s| s.re.is_nan() || s.im.is_nan()),
    };
    if nan {
        Err(err("result is undefined (not a number)", span))
    } else {
        Err(err("result is too large (overflow)", span))
    }
}

/// `find(x, y)`: every argument a plain name (the end of a `given` block).
fn is_block_find(args: &[Expr]) -> bool {
    !args.is_empty() && args.iter().all(|a| matches!(a.kind, ExprKind::Var(_)))
}

/// `a < b`, `a >= b`…: a condition that narrows the answer, not an equation.
fn is_inequality(e: &Expr) -> bool {
    matches!(
        &e.kind,
        ExprKind::Binary {
            op: BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge,
            ..
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_statement;
    use crate::worksheet::split_statements;

    fn outcome(src: &str) -> Result<Outcome> {
        let mut env = Env::new();
        let mut last = None;
        for part in split_statements(src) {
            if let Some(stmt) = parse_statement(part)? {
                last = Some(env.exec(&stmt)?);
            }
        }
        Ok(last.expect("no statements"))
    }

    /// Run statements, return the last outcome's number (in the display unit).
    fn run(src: &str) -> Result<f64> {
        match outcome(src)? {
            Outcome::Value { value: v, unit } => Ok(v.as_f64() / unit.map_or(1.0, |u| u.factor)),
            Outcome::Defined { value: v, .. } => Ok(v.as_f64()),
            _ => panic!("no value"),
        }
    }

    /// Run statements, return the last value as text (number and SI unit).
    fn show(src: &str) -> String {
        match outcome(src).unwrap_or_else(|e| panic!("{src}: {e}")) {
            Outcome::Value { value, .. } | Outcome::Defined { value, .. } => value.to_string(),
            _ => panic!("no value"),
        }
    }

    fn approx(src: &str, want: f64) {
        let got = run(src).unwrap_or_else(|e| panic!("{src}: {e}"));
        assert!(
            (got - want).abs() <= 1e-9 * want.abs().max(1.0),
            "{src}: got {got}, want {want}"
        );
    }

    #[test]
    fn arithmetic() {
        let cases: &[(&str, f64)] = &[
            ("2+3*4", 14.0),
            ("(2+3)*4", 20.0),
            ("2^3^2", 512.0),
            ("-2^2", -4.0),
            ("(-2)^2", 4.0),
            ("10/4", 2.5),
            ("7-2-1", 4.0),
            ("2^-1", 0.5),
            ("5!", 120.0),
            ("0!", 1.0),
            ("1.5e3 + .5", 1500.5),
            ("2*π", 2.0 * PI),
            ("e", E),
            ("--3", 3.0),
            ("+4", 4.0),
        ];
        for (s, w) in cases {
            approx(s, *w);
        }
    }

    #[test]
    fn comparisons() {
        approx("1 < 2", 1.0);
        approx("2 <= 1", 0.0);
        approx("0.1 + 0.2 == 0.3", 1.0);
        approx("3 != 3", 0.0);
        approx("2 ≥ 2", 1.0);
    }

    #[test]
    fn builtins_work() {
        approx("sqrt(16)", 4.0);
        approx("sin(π/2)", 1.0);
        approx("cos(0)", 1.0);
        approx("ln(e^2)", 2.0);
        approx("log(1000)", 3.0);
        approx("log(8, 2)", 3.0);
        approx("abs(-3.5)", 3.5);
        approx("max(1, 7, 3)", 7.0);
        approx("min(4, -2)", -2.0);
        approx("mod(-7, 3)", 2.0);
        approx("round(1.23456, 2)", 1.23);
        approx("root(-27, 3)", -3.0);
        approx("deg(π)", 180.0);
        approx("atan2(1, 1)", PI / 4.0);
        approx("hypot(3, 4)", 5.0);
    }

    #[test]
    fn variables_and_functions() {
        approx("x := 5; y := x*2; y + 1", 11.0);
        approx("f(x) := x^2 + 1; f(3)", 10.0);
        approx("g(a, b) := a*b - a; g(4, 3)", 8.0);
        approx("x := 10; f(x) := x + 1; f(2)", 3.0); // parameter shadows global
        approx("k := 3; f(x) := k*x; f(2)", 6.0); // globals visible in body
        approx("fact(n) := if(n <= 1, 1, n*fact(n-1)); fact(10)", 3628800.0);
        approx(
            "fib(n) := if(n < 2, n, fib(n-1) + fib(n-2)); fib(15)",
            610.0,
        );
        approx("x := 1; x := x + 1; x", 2.0);
    }

    #[test]
    fn errors() {
        let msg = |s: &str| run(s).unwrap_err().message;
        assert!(msg("1/0").contains("division by zero"));
        assert!(msg("y + 1").contains("'y' is not defined"));
        assert!(msg("foo(1)").contains("not defined"));
        assert!(msg("f(x) := x; f(1, 2)").contains("takes 1 argument"));
        // on the stack the programs give it: that of a test thread is too small on macOS
        let deep = std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn(|| run("f(n) := f(n+1); f(1)").unwrap_err().message)
            .unwrap();
        assert!(deep.join().unwrap().contains("too many nested calls"));
        assert!(msg("sin").contains("is a function"));
        assert!(msg("x := 2; x(3)").contains("is a variable"));
        assert!(msg("10^400").contains("overflow"));
        assert!(msg("(-1)!").contains("factorial"));
        assert!(msg("sin(1, 2)").contains("usage: sin(x)"));
    }

    #[test]
    fn units() {
        approx("12 kN", 12000.0);
        approx("F := 12 kN; L := 5 m; F*L/4 = kN*m", 15.0);
        approx("1500 mm + 2 m = m", 3.5);
        approx("10 kN/(2 m^2) = kPa", 5.0);
        approx("10 kN/2 m = kN/m", 5.0); // number-unit pairs bind tightly
        approx("sqrt(9 m^2) = m", 3.0);
        approx("sin(30 deg)", 0.5);
        approx("sin(30°)", 0.5);
        approx("1 h = min", 60.0);
        approx("1 ft = mm", 304.8);
        approx("abs(-3 m) = m", 3.0);
        approx("max(1 m, 120 cm) = cm", 120.0);
        approx("2 m < 3 m", 1.0);
        approx("m := 4; m*2", 8.0); // a variable hides the unit
        approx("m := 4; 3 m = m", 3.0); // ...but not after a number or in the display unit
        approx("x := 2; 3 x", 6.0); // not a unit: falls back to the variable
        approx("f(x) := x^2; f(3 m) = m^2", 9.0);
    }

    #[test]
    fn unit_errors() {
        let msg = |s: &str| run(s).unwrap_err().message;
        assert!(
            msg("1 m + 1 s").contains("units do not match"),
            "{}",
            msg("1 m + 1 s")
        );
        assert!(msg("5 kN = m").contains("units do not match"));
        assert!(msg("sin(2 m)").contains("must not have a unit"));
        assert!(msg("2^(1 m)").contains("exponent"));
        assert!(msg("sqrt(2 m)").contains("root"));
        assert!(msg("1 m < 2").contains("units do not match"));
        assert!(msg("max(1 m, 2 s)").contains("same units"));
    }

    #[test]
    fn complex_numbers() {
        assert_eq!(show("sqrt(-4)"), "2i");
        assert_eq!(show("(3 + 4i)*(3 - 4i)"), "25");
        assert_eq!(show("abs(3 + 4i)"), "5");
        assert_eq!(show("i^2"), "-1");
        assert_eq!(show("(1 + 2i)/(3 - 4i)"), "-0.2 + 0.4i");
        assert_eq!(show("conj(2 - i)"), "2 + i");
        assert_eq!(show("e^(i*π)"), "-1");
        assert_eq!(show("ln(-1)"), "3.141593i");
        assert_eq!(show("(-8)^(1/3)"), "1 + 1.732051i");
        assert_eq!(show("Z := 3 Ω + 4i*Ω; abs(Z)"), "5 Ω");
        approx("re(5 - 2i)", 5.0);
        approx("im(5 - 2i)", -2.0);
        assert!(run("2i < 3").unwrap_err().message.contains("complex"));
    }

    #[test]
    fn matrices() {
        assert_eq!(show("A := [1, 2; 3, 4]; A*A"), "[7, 10; 15, 22]");
        assert_eq!(show("A := [1, 2; 3, 4]; A^T"), "[1, 3; 2, 4]");
        assert_eq!(show("A := [4, 7; 2, 6]; A^-1*A"), "[1, 0; 0, 1]");
        assert_eq!(show("[1, 2, 3] + [10, 20, 30]"), "[11, 22, 33]");
        assert_eq!(show("v := [1; 2; 3]; 2*v"), "[2; 4; 6]");
        assert_eq!(show("v := [1; 2; 3]; v*v"), "14"); // scalar product
        assert_eq!(show("[1; 2] m + [3; 4] m"), "[4; 6] m");
        assert_eq!(show("v := [1; 2; 3]; v[2]"), "2");
        assert_eq!(show("A := [1, 2; 3, 4]; A[2, 1]"), "3");
        assert_eq!(show("v[3] := 7; v"), "[0; 0; 7]");
        assert_eq!(show("1..4"), "[1; 2; 3; 4]");
        assert_eq!(show("range(0, 1, 0.25)"), "[0; 0.25; 0.5; 0.75; 1]");
        assert_eq!(show("sin([0; π/2])"), "[0; 1]");
        assert_eq!(show("max([3; 9; 2])"), "9");
        assert_eq!(show("lsolve([2, 1; 1, 3], [3; 5])"), "[0.8; 1.4]");
        assert_eq!(show("augment([1; 2], [3; 4])"), "[1, 3; 2, 4]");
        assert_eq!(show("stack([1, 2], [3, 4])"), "[1, 2; 3, 4]");
        assert_eq!(show("cross([1; 0; 0], [0; 1; 0])"), "[0; 0; 1]");
        assert_eq!(show("[1 m, 2 m]"), "[1, 2] m");
        assert_eq!(show("[1 m, 2 s]"), "[1 m, 2 s]");
        assert_eq!(show("det([2 m, 0 m; 0 m, 3 m])"), "6 m^2");
        approx("det([1, 2; 3, 4])", -2.0);
        approx("sum(1..100)", 5050.0);
        approx("norm([3; 4])", 5.0);
        approx("rows([1, 2; 3, 4; 5, 6])", 3.0);
        let msg = |s: &str| run(s).unwrap_err().message;
        assert!(
            msg("[1, 2] * [3, 4]").contains("cannot multiply"),
            "{}",
            msg("[1, 2] * [3, 4]")
        );
        assert!(msg("[1, 2] + 1").contains("cannot add"));
        assert!(msg("v := [1; 2]; v[3]").contains("outside"));
        assert!(msg("inverse([1, 2; 2, 4])").contains("singular"));
        assert!(msg("[1, 2] + [1, 2, 3]").contains("sizes do not match"));
    }

    #[test]
    fn programming() {
        approx(
            "s(n) := line(t := 0, for(k, 1..n, t := t + k), t); s(10)",
            55.0,
        );
        approx(
            "g(x) := line(n := 0, while(x > 1, line(x := x/2, n := n + 1)), n); g(1024)",
            10.0,
        );
        approx(
            "fib(n) := line(a := 0, b := 1, for(k, 1..n, line(c := a + b, a := b, b := c)), a); fib(30)",
            832040.0,
        );
        assert_eq!(
            show("sq(n) := line(for(k, 1..n, v[k] := k^2), v); sq(4)"),
            "[1; 4; 9; 16]"
        );
        approx(
            "f(n) := line(t := 0, for(k := 1, k <= n, k := k + 1, t := t + k), t); f(4)",
            10.0,
        );
        approx("x := 3; line(x := 10, x*2)", 20.0);
        approx("x := 3; line(x := 10, 0); x", 3.0); // the block's x is local
        assert!(run("while(1, 0)").unwrap_err().message.contains("too long"));
    }

    #[test]
    fn solvers() {
        approx("solve(x^2 - 2, x, 0, 3)", 2f64.sqrt());
        approx("solve(cos(x) == x, x)", 0.739_085_133_215_160_6);
        approx("x := 3; solve(x^2 - 2, x)", 2f64.sqrt()); // starts from x's value
        assert_eq!(show("solve(x^2 - 1, x, -2, 2)"), "[-1; 1]");
        assert_eq!(show("solve(5 kN - 2 kN/m*x, x, 0 m, 10 m)"), "2.5 m");
        approx("integral(x^2, x, 0, 3)", 9.0);
        approx("integral(sin(t), t, 0, π)", 2.0);
        assert_eq!(show("integral(2 kN/m, x, 0 m, 3 m)"), "6000 N");
        approx("diff(x^3, x, 2)", 12.0);
        approx("x := 2; diff(x^3, x)", 12.0);
        approx("sum(k^2, k, 1, 10)", 385.0);
        approx("product(k, k, 1, 5)", 120.0);
        assert_eq!(show("polyroots([2; -3; 1])"), "[1; 2]");
        assert_eq!(show("polyroots([1; 0; 1])"), "[-i; i]");
        assert!(
            run("solve(x^2 + 1, x, -5, 5)")
                .unwrap_err()
                .message
                .contains("no solution")
        );
        assert!(
            run("diff(y^2, y)")
                .unwrap_err()
                .message
                .contains("has no value")
        );
    }

    #[test]
    fn systems_of_equations() {
        assert_eq!(
            show("x := 1; y := 1; find([x + y == 3; x - y == 1], [x; y])"),
            "[2; 1]"
        );
        // a circle and a line, from a start near the positive root
        assert_eq!(
            show("x := 1; y := 2; find([x^2 + y^2 == 25; y == x + 1], [x; y])"),
            "[3; 4]"
        );
        assert_eq!(
            show("x := -4; y := -3; find([x^2 + y^2 == 25; y == x + 1], [x; y])"),
            "[-4; -3]"
        );
        // units kept: two forces and a length
        assert_eq!(
            show("a := 1 m; F := 1 kN; find([F*a == 12 kN*m; F + 2 kN/m*a == 10 kN], [F; a])"),
            "[6000 N; 2 m]"
        );
        // one unknown, a plain expression = 0
        approx("t := 1; find(cos(t) - t, t)", 0.739_085_133_215_160_6);
        approx("find(exp(z) == 3, z)", 3f64.ln());
        let msg = |s: &str| run(s).unwrap_err().message;
        assert!(msg("find([x + y == 1], [x; y])").contains("as many equations"));
        assert!(msg("x := 1; find([x^2 + 1 == 0], [x])").contains("no solution"));
        assert!(msg("find([x == 2 m], [x])").contains("start value with its unit"));
        assert!(msg("find([x == 1; y == 2], [x; x])").contains("twice"));
    }

    #[test]
    fn given_find_blocks() {
        // the block form of the circle and the line
        assert_eq!(
            show("x := 1; y := 2; given; x^2 + y^2 == 25; y == x + 1; find(x, y)"),
            "[3; 4]"
        );
        // an inequality picks the other root from the same start
        assert_eq!(
            show("x := 1; y := 2; given; x^2 + y^2 == 25; y == x + 1; x < 0; find(x, y)"),
            "[-4; -3]"
        );
        // Given (capital) and one unknown with a unit; the answer can be defined
        assert_eq!(
            show("L := 1 m; Given; L^2 == 4 m^2; Lsol := find(L); Lsol"),
            "2 m"
        );
        // find ends the block: an equation after it is evaluated again
        assert_eq!(show("x := 1; given; x == 3; s := find(x); x == 1"), "1");
        // a second block starts fresh
        assert_eq!(
            show("x := 1; given; x == 3; a := find(x); given; x == 5; find(x)"),
            "5"
        );
        let msg = |s: &str| run(s).unwrap_err().message;
        // two names with no block open: the function form, as before
        assert!(msg("E := 5; X := 2; find(E, X)").contains("no solution"));
        assert!(msg("x := 1; find(x)").contains("'given'"));
        assert!(msg("x := 1; given; find(x)").contains("no equations"));
        assert!(msg("x := 1; y := 1; given; x + y == 2; find(x, y)").contains("as many equations"));
        assert!(msg("x := 1; given; x == 3; x > 5; find(x)").contains("no solution"));
    }

    #[test]
    fn algebra_functions_with_equals() {
        approx("x := 2; expand((x + 1)^2)", 9.0);
        approx("simplify(2*3 + 1)", 7.0);
        approx("substitute(t^2 + 1, t, 3)", 10.0);
        assert_eq!(show("substitute(2*L, L, 3 m)"), "6 m");
        let msg = |s: &str| run(s).unwrap_err().message;
        assert!(msg("expand((y + 1)^2)").contains("works with →"));
        assert!(msg("factor(1, 2)").contains("usage"));
    }

    #[test]
    fn differential_equations() {
        // y' = −y, y(0) = 1: y(1) = 1/e
        let last = |src: &str, col: usize| -> f64 {
            match outcome(src).unwrap_or_else(|e| panic!("{src}: {e}")) {
                Outcome::Value {
                    value: Value::Matrix(m),
                    ..
                }
                | Outcome::Defined {
                    value: Value::Matrix(m),
                    ..
                } => m.get(m.rows - 1, col).re,
                o => panic!("{src}: {o:?}"),
            }
        };
        let e1 = (-1f64).exp();
        assert!((last("odesolve(-y, t, y, 1, 0, 1)", 1) - e1).abs() < 1e-8);
        assert!((last("rkfixed(-y, t, y, 1, 0, 1, 100)", 1) - e1).abs() < 1e-8);
        assert_eq!(last("odesolve(-y, t, y, 1, 0, 1, 10)", 0), 1.0);
        // a system: x'' = −x as [x; v]; after a full period it is back at the start
        let p = "odesolve([v; -x], t, u, [1; 0], 0, 2*π)";
        let p = p.replace("[v; -x]", "[u[2]; -u[1]]");
        assert!((last(&p, 1) - 1.0).abs() < 1e-7);
        assert!(last(&p, 2).abs() < 1e-7);
        // units: v' = g − c·v (m/s per s); v(10 s) close to the terminal speed g/c
        let src = "g := 9.81 m/s^2; c := 0.5/s; odesolve(g - c*v, t, v, 0 m/s, 0 s, 10 s)";
        let v = last(src, 1);
        let exact = 9.81 / 0.5 * (1.0 - (-5f64).exp());
        assert!((v - exact).abs() < 1e-6, "{v} vs {exact}");
        assert_eq!(
            show(
                "g := 9.81 m/s^2; c := 0.5/s; S := odesolve(g - c*v, t, v, 0 m/s, 0 s, 10 s); S[1, 1]"
            ),
            "0 s"
        );
        let msg = |s: &str| run(s).unwrap_err().message;
        assert!(msg("odesolve(-y, t, y, 1 m, 0 s, 1 s)").contains("units do not match"));
        assert!(msg("odesolve([1; 2], t, y, 1, 0, 1)").contains("gives 2 values"));
        assert!(msg("odesolve(-y, t, y, 1, 0, 0)").contains("t1 must differ"));
        assert!(msg("rkfixed(-y, t, y, 1, 0, 1, 0)").contains("whole number"));
    }

    #[test]
    fn user_units() {
        approx("unit tonf := 9.80665 kN; 2 tonf = kN", 19.6133);
        approx("unit tonf := 9.80665 kN; F := 19.6133 kN; F = tonf", 2.0);
        approx("unit kips := 1 kip; 3 kips*2 ft = kip*ft", 6.0);
        // a variable of the same name: the unit after a number, the variable elsewhere
        approx("unit u := 2 m; u := 5; 3 u = m", 6.0);
        approx("unit u := 2 m; u := 5; u*2", 10.0);
        approx("unit unit := 3 s; 2 unit = s", 6.0);
        approx("unit := 4; unit*2", 8.0); // `unit` alone is still a variable name
        let msg = |s: &str| run(s).unwrap_err().message;
        assert!(msg("unit kN := 1000 N").contains("built-in unit"));
        assert!(msg("unit z := 0 m").contains("cannot be zero"));
        assert!(msg("unit z := [1; 2] m").contains("real number with a unit"));
        assert!(msg("unit tonf := 9.80665 kN; tonf =").contains("unit of this worksheet"));
    }

    #[test]
    fn error_span_points_at_problem() {
        let e = run("1 + y").unwrap_err();
        assert_eq!(e.span, Some(Span::new(4, 5)));
    }
}
