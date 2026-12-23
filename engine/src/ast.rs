//! Abstract syntax tree. The same `Expr` type will later be used by the
//! symbolic engine (simplify, diff, solve) and by the 2-D math renderer.

use crate::error::Span;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    /// `a..b`
    Range,
    /// A chain, `a < b < c`, held as `a < b` and `b < c` (written by the parser only:
    /// the right side is always a comparison that starts where the left side ends).
    And,
}

impl BinOp {
    /// Precedence level, higher binds tighter (used by the pretty printer).
    pub fn precedence(self) -> u8 {
        match self {
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => 1,
            BinOp::And => 1,
            BinOp::Range => 2,
            BinOp::Add | BinOp::Sub => 3,
            BinOp::Mul | BinOp::Div => 5,
            BinOp::Pow => 9,
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => " + ",
            BinOp::Sub => " - ",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Pow => "^",
            BinOp::Eq => " == ",
            BinOp::Ne => " != ",
            BinOp::Lt => " < ",
            BinOp::Le => " <= ",
            BinOp::Gt => " > ",
            BinOp::Ge => " >= ",
            BinOp::Range => "..",
            BinOp::And => " and ",
        }
    }

    /// `==`, `!=`, `<`, `<=`, `>` or `>=`.
    pub fn is_comparison(self) -> bool {
        matches!(
            self,
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
        )
    }

    /// Does a left operand of precedence `lhs` need parentheses? A comparison
    /// does inside another one: `(a < b) == 1` is not the chain `a < b == 1`.
    pub fn wraps_left(self, lhs: u8) -> bool {
        lhs < self.precedence() || (self.is_comparison() && lhs == self.precedence())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Factorial,
    /// The name part of `5 m`: names inside are looked up as units first.
    Unit,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Num(f64),
    /// `4i`
    Imag(f64),
    Var(String),
    /// `"data.csv"`: text (a file name for `READCSV`)
    Text(String),
    /// `[1, 2; 3, 4]`, row-major
    Matrix {
        rows: usize,
        cols: usize,
        items: Vec<Expr>,
    },
    /// `A[i]`, `A[i, j]` (1-based)
    Index {
        target: Box<Expr>,
        indices: Vec<Expr>,
    },
    /// `x := v` or `A[i] := v` inside `line(...)`, `for(...)` and `while(...)`
    Assign {
        target: Box<Expr>,
        value: Box<Expr>,
    },
    Unary {
        op: UnOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Call {
        name: String,
        args: Vec<Expr>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

impl Expr {
    pub fn new(kind: ExprKind, span: Span) -> Self {
        Self { kind, span }
    }

    /// True if any variable/unit name occurs in the expression.
    pub fn has_names(&self) -> bool {
        match &self.kind {
            ExprKind::Num(_) | ExprKind::Imag(_) | ExprKind::Text(_) => false,
            ExprKind::Var(_) => true,
            ExprKind::Matrix { items, .. } => items.iter().any(Expr::has_names),
            ExprKind::Index { .. } | ExprKind::Assign { .. } => true,
            ExprKind::Unary { expr, .. } => expr.has_names(),
            ExprKind::Binary { lhs, rhs, .. } => lhs.has_names() || rhs.has_names(),
            ExprKind::Call { args, .. } => args.iter().any(Expr::has_names),
        }
    }

    fn precedence(&self) -> u8 {
        match &self.kind {
            ExprKind::Num(_)
            | ExprKind::Imag(_)
            | ExprKind::Text(_)
            | ExprKind::Var(_)
            | ExprKind::Call { .. }
            | ExprKind::Matrix { .. }
            | ExprKind::Index { .. } => 100,
            ExprKind::Assign { .. } => 0,
            ExprKind::Unary { op: UnOp::Neg, .. } => 7,
            ExprKind::Unary {
                op: UnOp::Factorial,
                ..
            } => 11,
            ExprKind::Unary {
                op: UnOp::Unit,
                expr,
            } => expr.precedence(),
            ExprKind::Binary { op, .. } => op.precedence(),
        }
    }
}

/// One line/region of a worksheet.
#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    /// `x := expr`
    Assign { name: String, expr: Expr },
    /// `f(a, b) := expr`
    FnDef {
        name: String,
        params: Vec<String>,
        body: Expr,
    },
    /// `expr =` (explicit display), just `expr`, or `expr = kN*m` (display in a unit)
    Eval {
        expr: Expr,
        explicit: bool,
        unit: Option<Expr>,
    },
    /// `expr →`: simplify symbolically
    Symbolic { expr: Expr },
    /// `unit tonf := 9.80665 kN`: a unit of the worksheet's own
    UnitDef { name: String, expr: Expr },
    /// `include "materials.vnomen"`: the definitions of another worksheet
    Include { file: String, span: Span },
    /// `given`: the equations below it, up to `find(x, y)`, are conditions
    Given,
}

impl Expr {
    /// `a == b`, `a < b`, `a >= b`…: a condition of a `given` block (not `!=`).
    pub fn is_condition(&self) -> bool {
        matches!(
            &self.kind,
            ExprKind::Binary {
                op: BinOp::Eq | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::And,
                ..
            }
        )
    }

    /// `sum(f, k, a, b)` or `product(…)`, written with a Σ or Π:
    /// (the sign, the term, the index, from, to).
    pub fn big_operator(&self) -> Option<(char, [&Expr; 4])> {
        let ExprKind::Call { name, args } = &self.kind else {
            return None;
        };
        let sign = match name.as_str() {
            "sum" => '∑',
            "product" => '∏',
            _ => return None,
        };
        match args.as_slice() {
            [f, k, a, b] => Some((sign, [f, k, a, b])),
            _ => None,
        }
    }

    /// Is a Σ or Π at the right end as it is written (`2·Σ k`)? What follows
    /// would read as part of its term, so it gets brackets there.
    pub fn ends_in_big_operator(&self) -> bool {
        match &self.kind {
            ExprKind::Binary {
                op: BinOp::Mul,
                rhs,
                ..
            } => rhs.ends_in_big_operator(),
            ExprKind::Unary {
                op: UnOp::Neg,
                expr,
            } => expr.ends_in_big_operator(),
            _ => self.big_operator().is_some(),
        }
    }

    /// Does this term of a Σ or Π need brackets (`Σ (a + b)`)?
    pub fn is_open_term(&self) -> bool {
        match &self.kind {
            ExprKind::Unary { op: UnOp::Neg, .. } | ExprKind::Assign { .. } => true,
            ExprKind::Binary { op, .. } => op.precedence() < BinOp::Mul.precedence(),
            _ => false,
        }
    }

    /// The last link of a chain `a < b < c`: its operator and right side.
    /// The rest of the chain is the left side of the `And`.
    pub fn chain_link(&self) -> Option<(&Expr, BinOp, &Expr)> {
        let ExprKind::Binary {
            op: BinOp::And,
            lhs,
            rhs,
        } = &self.kind
        else {
            return None;
        };
        match &rhs.kind {
            ExprKind::Binary { op, rhs: last, .. } => Some((lhs, *op, last)),
            _ => None,
        }
    }

    /// The comparisons of a chain, `a < b` and `b < c` of `a < b < c`
    /// (any other expression: itself).
    pub fn links(&self) -> Vec<Expr> {
        match &self.kind {
            ExprKind::Binary {
                op: BinOp::And,
                lhs,
                rhs,
            } => {
                let mut v = lhs.links();
                v.push((**rhs).clone());
                v
            }
            _ => vec![self.clone()],
        }
    }

    /// A comparison or a chain of them: its value is a yes or a no.
    pub fn is_check(&self) -> bool {
        matches!(&self.kind, ExprKind::Binary { op, .. } if op.is_comparison() || *op == BinOp::And)
    }
}

/// `5 m`: a number with its unit.
fn is_quantity(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Binary { op: BinOp::Mul, lhs, rhs }
        if matches!(lhs.kind, ExprKind::Num(_)) && matches!(rhs.kind, ExprKind::Unary { op: UnOp::Unit, .. }))
}

fn write_child(f: &mut fmt::Formatter<'_>, child: &Expr, parens: bool) -> fmt::Result {
    if parens {
        write!(f, "({child})")
    } else {
        write!(f, "{child}")
    }
}

/// Prints a minimal-parentheses, re-parseable ASCII form, e.g. `2*(x + 1)^2`.
impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ExprKind::Num(v) => write!(f, "{v}"),
            ExprKind::Imag(v) => write!(f, "{v}i"),
            ExprKind::Text(t) => write!(f, "\"{t}\""),
            ExprKind::Matrix { rows, cols, items } => {
                write!(f, "[")?;
                for r in 0..*rows {
                    if r > 0 {
                        write!(f, "; ")?;
                    }
                    for c in 0..*cols {
                        if c > 0 {
                            write!(f, ", ")?;
                        }
                        write!(f, "{}", items[r * cols + c])?;
                    }
                }
                write!(f, "]")
            }
            ExprKind::Index { target, indices } => {
                write_child(f, target, target.precedence() < 100)?;
                write!(f, "[")?;
                for (i, a) in indices.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{a}")?;
                }
                write!(f, "]")
            }
            ExprKind::Assign { target, value } => write!(f, "{target} := {value}"),
            ExprKind::Var(name) => write!(f, "{name}"),
            ExprKind::Call { name, args } => {
                write!(f, "{name}(")?;
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{a}")?;
                }
                write!(f, ")")
            }
            ExprKind::Unary {
                op: UnOp::Neg,
                expr,
            } => {
                write!(f, "-")?;
                // -(a·b) = (-a)·b and -(a/b) = (-a)/b, so products need no parentheses
                write_child(f, expr, expr.precedence() < 5)
            }
            ExprKind::Unary {
                op: UnOp::Factorial,
                expr,
            } => {
                write_child(f, expr, expr.precedence() < 100)?;
                write!(f, "!")
            }
            // a compound unit keeps its brackets: "2400 (N/m)"
            ExprKind::Unary {
                op: UnOp::Unit,
                expr,
            } => match &expr.kind {
                ExprKind::Var(_) => write!(f, "{expr}"),
                ExprKind::Binary {
                    op: BinOp::Pow,
                    lhs,
                    ..
                } if matches!(lhs.kind, ExprKind::Var(_)) => write!(f, "{expr}"),
                _ => write!(f, "({expr})"),
            },
            // "5 m": number and unit, written without '*'
            ExprKind::Binary {
                op: BinOp::Mul,
                lhs,
                rhs,
            } if matches!(lhs.kind, ExprKind::Num(_) | ExprKind::Matrix { .. })
                && matches!(rhs.kind, ExprKind::Unary { op: UnOp::Unit, .. }) =>
            {
                write!(f, "{lhs} {rhs}")
            }
            ExprKind::Binary { op, lhs, rhs } => {
                if let Some((first, op, last)) = self.chain_link() {
                    write!(f, "{first}{}", op.symbol())?;
                    return write_child(f, last, last.precedence() <= 1);
                }
                let p = op.precedence();
                let (lp, rp) = if *op == BinOp::Pow {
                    // right-associative: (a^b)^c needs parens on the left, -a needs them too
                    (lhs.precedence() <= p, rhs.precedence() < p)
                } else if *op == BinOp::Mul && is_quantity(rhs) {
                    // "12 kN*5 m" reads back as a product of two quantities
                    (lhs.precedence() < p, false)
                } else {
                    (op.wraps_left(lhs.precedence()), rhs.precedence() <= p)
                };
                write_child(f, lhs, lp)?;
                write!(f, "{}", op.symbol())?;
                write_child(f, rhs, rp)
            }
        }
    }
}
