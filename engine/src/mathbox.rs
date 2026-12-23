//! A formula laid out for export: identifiers, numbers, operators, fractions,
//! powers, roots, brackets, matrices and lined-up rows, built once from the
//! parsed statement and its result, then written as MathML (web pages, the
//! clipboard) or as Office Math (OMML, Word documents).

use crate::ast::{BinOp, Expr, ExprKind, Stmt, UnOp};
use crate::parser::{parse_expression, parse_statement};
use crate::worksheet::{RegionResult, ResultKind};
use std::fmt::Write;

/// One piece of a laid-out formula.
#[derive(Debug, Clone, PartialEq)]
pub enum M {
    /// A name, in italic when it is one letter (MathML's rule).
    Ident(String),
    /// Upright letters: units, `i`, `e`, subscript words.
    Upright(String),
    Num(String),
    Op(String),
    /// Plain text (something that would not parse).
    Text(String),
    /// The small space before a unit.
    ThinSpace,
    /// Pieces side by side.
    Seq(Vec<M>),
    /// Pieces side by side, kept together as a group.
    Row(Vec<M>),
    Frac(Box<M>, Box<M>),
    Sup(Box<M>, Box<M>),
    Sub(Box<M>, Box<M>),
    Sqrt(Box<M>),
    /// Radicand, index.
    Root(Box<M>, Box<M>),
    /// Opening bracket, content, closing bracket (they grow with the content).
    Fence(&'static str, Box<M>, &'static str),
    Table(Vec<Vec<M>>),
    /// A function name and its arguments, `f(a, b)`.
    Func(Box<M>, Vec<M>),
    /// A Σ or Π: the sign, what stands under it and over it, the term.
    Big(char, Box<M>, Box<M>, Box<M>),
    /// The answer of a check, OK (green) or NOT OK (red).
    Verdict(bool),
    /// Rows lined up at an operator: (left part, operator, right part).
    Lines(Vec<(M, String, M)>),
}

impl M {
    fn op(s: &str) -> M {
        M::Op(s.to_string())
    }
}

/// A group: `<mrow>` around the pieces.
fn row(m: M) -> M {
    match m {
        M::Seq(v) => M::Row(v),
        m => M::Row(vec![m]),
    }
}

/// A math region laid out: the formula (`None` if it does not parse), the
/// error to show under it, and roughly how many extra text rows it is tall.
#[derive(Debug, Clone, PartialEq)]
pub struct RegionMath {
    pub math: Option<M>,
    pub error: Option<String>,
    pub rows: usize,
}

/// Lay out a math region as the worksheet shows it: the statement and its
/// result, or Formula – Substitution – Answer when `fsa` is on.
pub fn region(source: &str, result: Option<&RegionResult>, fsa: bool) -> RegionMath {
    let error = result
        .filter(|r| r.kind == ResultKind::Error)
        .and_then(|r| r.error.as_ref())
        .map(|e| e.message.clone());
    if let Some((def, _, _)) = crate::worksheet::split_define_show(source)
        && let Ok(Some(stmt @ Stmt::Assign { .. })) = parse_statement(def)
    {
        return define_show(&stmt, result, error, fsa);
    }
    let Ok(Some(stmt)) = parse_statement(source) else {
        return RegionMath {
            math: None,
            error: Some(error.unwrap_or_else(|| "this does not parse".into())),
            rows: 1,
        };
    };
    if fsa
        && error.is_none()
        && let Some(r) = result.filter(|r| matches!(r.kind, ResultKind::Define | ResultKind::Eval))
        && let Some(subst) = &r.substituted
    {
        return fsa_lines(&stmt, r, subst);
    }
    let mut m = Vec::new();
    let mut rows = 0;
    match &stmt {
        Stmt::Assign { name, expr: e } => {
            m.push(name_m(name));
            m.push(M::op(":="));
            m.push(expr(e));
            rows += height(e);
        }
        Stmt::FnDef { name, params, body } => {
            m.push(M::Func(
                Box::new(name_m(name)),
                params.iter().map(|p| name_m(p)).collect(),
            ));
            m.push(M::op(":="));
            m.push(expr(body));
            rows += height(body);
        }
        Stmt::Given => m.push(M::Text("given".into())),
        Stmt::Include { file, .. } => {
            m.push(M::Text(format!("include \"{file}\"")));
            if let Some(d) = result.and_then(|r| r.included.as_deref()) {
                m.push(M::ThinSpace);
                m.push(M::Text(format!("({})", crate::include::counted(d))));
            }
        }
        Stmt::UnitDef { name, expr: e } => {
            m.push(M::Text("unit".into()));
            m.push(M::ThinSpace);
            m.push(M::Upright(name.clone()));
            m.push(M::op(":="));
            m.push(expr(e));
            rows += height(e);
        }
        Stmt::Eval { expr: e, .. } | Stmt::Symbolic { expr: e } => {
            let arrow = matches!(stmt, Stmt::Symbolic { .. });
            m.push(expr(e));
            rows += height(e);
            if let Some(r) =
                result.filter(|r| matches!(r.kind, ResultKind::Eval | ResultKind::Symbolic))
            {
                m.push(M::op(if arrow { "→" } else { "=" }));
                let (ml, h) = result_m(r);
                m.push(ml);
                rows = rows.max(h);
            } else if error.is_none() && arrow {
                m.push(M::op("→"));
            }
        }
    }
    let rows = rows + usize::from(error.is_some());
    RegionMath {
        math: Some(M::Row(m)),
        error,
        rows,
    }
}

/// `d := h/2 = 300 mm`: a definition that also shows its value.
fn define_show(
    stmt: &Stmt,
    result: Option<&RegionResult>,
    error: Option<String>,
    fsa: bool,
) -> RegionMath {
    let shown = result.filter(|r| {
        error.is_none() && r.kind != ResultKind::Error && (r.display.is_some() || r.cells.is_some())
    });
    if fsa
        && let Some(r) = shown
        && let Some(subst) = &r.substituted
    {
        return fsa_lines(stmt, r, subst);
    }
    let Stmt::Assign { name, expr: e } = stmt else {
        unreachable!("only definitions")
    };
    let mut m = vec![name_m(name), M::op(":="), expr(e)];
    let mut rows = height(e);
    if let Some(r) = shown {
        m.push(M::op("="));
        let (ml, h) = result_m(r);
        m.push(ml);
        rows = rows.max(h);
    }
    let rows = rows + usize::from(error.is_some());
    RegionMath {
        math: Some(M::Row(m)),
        error,
        rows,
    }
}

/// `M := F·L/4`, `= 12 kN·5 m/4`, `= 15 kN·m`, lined up at `:=` / `=`.
fn fsa_lines(stmt: &Stmt, r: &RegionResult, subst: &str) -> RegionMath {
    let subst_m = parse_expression(subst)
        .map(|e| expr(&e))
        .unwrap_or_else(|_| M::Text(subst.into()));
    let (answer, answer_h) = result_m(r);
    let empty = || M::Seq(Vec::new());
    let (lines, h) = match stmt {
        Stmt::Assign { name, expr: e } => (
            vec![
                (name_m(name), ":=".to_string(), expr(e)),
                (empty(), "=".into(), subst_m),
                (empty(), "=".into(), answer),
            ],
            height(e),
        ),
        Stmt::Eval { expr: e, .. } => (
            vec![
                (expr(e), "=".to_string(), subst_m),
                (empty(), "=".into(), answer),
            ],
            height(e),
        ),
        _ => return region_plain(stmt),
    };
    let rows = lines.len() - 1 + 2 * h + answer_h;
    RegionMath {
        math: Some(M::Lines(lines)),
        error: None,
        rows,
    }
}

fn region_plain(stmt: &Stmt) -> RegionMath {
    let m = match stmt {
        Stmt::Assign { expr: e, .. }
        | Stmt::Eval { expr: e, .. }
        | Stmt::Symbolic { expr: e }
        | Stmt::UnitDef { expr: e, .. } => expr(e),
        Stmt::FnDef { body, .. } => expr(body),
        Stmt::Given => M::Text("given".into()),
        Stmt::Include { file, .. } => M::Text(format!("include \"{file}\"")),
    };
    RegionMath {
        math: Some(m),
        error: None,
        rows: 0,
    }
}

/// A result: number and unit, a matrix, or a symbolic expression.
fn result_m(r: &RegionResult) -> (M, usize) {
    if let Some(sym) = &r.symbolic {
        return match parse_expression(sym) {
            Ok(e) => (expr(&e), height(&e)),
            Err(_) => (M::Text(sym.clone()), 0),
        };
    }
    if let Some(ok) = r.check {
        return (M::Verdict(ok), 0);
    }
    let unit = r.unit.as_deref().map(unit).unwrap_or(M::Seq(Vec::new()));
    if let Some(cells) = &r.cells {
        let table = M::Table(
            cells
                .iter()
                .map(|row| row.iter().map(|c| number(c)).collect())
                .collect(),
        );
        return (
            M::Seq(vec![M::Fence("[", Box::new(table), "]"), unit]),
            cells.len().saturating_sub(1),
        );
    }
    let num = number(r.display.as_deref().unwrap_or(""));
    let num = if r.imag.is_some() && r.unit.is_some() {
        M::Seq(vec![M::op("("), num, M::op(")")])
    } else {
        num
    };
    (M::Seq(vec![num, unit]), 0)
}

/// The answer of a calculation alone: number and unit, matrix, or OK / NOT OK.
pub fn answer(r: &RegionResult) -> M {
    result_m(r).0
}

/// `1.2e-5` → 1.2·10⁻⁵, `3 + 4i`, a unit after a cell (`2 m`).
pub fn number(s: &str) -> M {
    let s = s.trim();
    if let Some((num, u)) = s
        .split_once(' ')
        .filter(|(n, u)| !n.is_empty() && u.chars().next().is_some_and(char::is_alphabetic))
    {
        return M::Seq(vec![number(num), unit(u)]);
    }
    let mut out = Vec::new();
    for part in s.split_inclusive([' ']) {
        let p = part.trim();
        match p {
            "+" | "-" | "−" => out.push(M::op(if p == "+" { "+" } else { "−" })),
            _ if p.ends_with('i') && p != "i" => {
                out.push(plain_number(&p[..p.len() - 1]));
                out.push(M::Upright("i".into()));
            }
            "i" => out.push(M::Upright("i".into())),
            _ => out.push(plain_number(p)),
        }
    }
    M::Seq(out)
}

fn plain_number(s: &str) -> M {
    let (neg, s) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s),
    };
    let mut out = Vec::new();
    if neg {
        out.push(M::op("−"));
    }
    match s.split_once('e') {
        Some((mant, exp)) if !exp.is_empty() => {
            out.push(M::Num(mant.into()));
            out.push(M::op("·"));
            out.push(M::Sup(
                Box::new(M::Num("10".into())),
                Box::new(M::Num(exp.replace('-', "−").replace('+', ""))),
            ));
        }
        _ => out.push(M::Num(s.into())),
    }
    if out.len() == 1 {
        out.pop().expect("one piece")
    } else {
        M::Seq(out)
    }
}

/// A unit such as `kN*m` or `m/s^2`, upright, after a small space.
pub fn unit(u: &str) -> M {
    match parse_expression(u) {
        Ok(e) => M::Seq(vec![M::ThinSpace, unit_expr(&e)]),
        Err(_) => M::Seq(vec![M::ThinSpace, M::Text(u.into())]),
    }
}

fn unit_expr(e: &Expr) -> M {
    match &e.kind {
        ExprKind::Var(n) => M::Upright(n.clone()),
        ExprKind::Num(v) => M::Num(format!("{v}")),
        ExprKind::Binary {
            op: BinOp::Mul,
            lhs,
            rhs,
        } => M::Seq(vec![unit_expr(lhs), M::op("·"), unit_expr(rhs)]),
        ExprKind::Binary {
            op: BinOp::Div,
            lhs,
            rhs,
        } => M::Frac(Box::new(row(unit_expr(lhs))), Box::new(row(unit_expr(rhs)))),
        ExprKind::Binary {
            op: BinOp::Pow,
            lhs,
            rhs,
        } => M::Sup(Box::new(row(unit_expr(lhs))), Box::new(row(expr(rhs)))),
        ExprKind::Unary { expr: inner, .. } => unit_expr(inner),
        _ => expr(e),
    }
}

/// `F_max` → F with subscript max.
fn name_m(name: &str) -> M {
    match name.split_once('_') {
        Some((b, s)) if !b.is_empty() && !s.is_empty() => {
            M::Sub(Box::new(M::Ident(b.into())), Box::new(M::Upright(s.into())))
        }
        _ => M::Ident(name.into()),
    }
}

fn prec(e: &Expr) -> u8 {
    match &e.kind {
        ExprKind::Binary { op: BinOp::Div, .. } => 100, // a fraction groups itself
        ExprKind::Binary { op, .. } => op.precedence(),
        ExprKind::Unary { op: UnOp::Neg, .. } => 7,
        ExprKind::Unary {
            op: UnOp::Unit,
            expr,
        } => prec(expr),
        ExprKind::Assign { .. } => 0,
        _ => 100,
    }
}

fn wrap(e: &Expr, parens: bool) -> M {
    if parens {
        M::Fence("(", Box::new(expr(e)), ")")
    } else {
        row(expr(e))
    }
}

/// Does the expression end in a unit (`5 kN`, `5 kN*m`)?
fn ends_in_unit(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Unary { op: UnOp::Unit, .. } => true,
        ExprKind::Binary {
            op: BinOp::Mul | BinOp::Div,
            lhs,
            rhs,
        } => ends_in_unit(rhs) || (ends_in_unit(lhs) && is_unit_word(rhs)),
        _ => false,
    }
}

/// `m`, `s^2`: a unit name (maybe to a power).
fn is_unit_word(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Var(n) => crate::units::is_unit(n),
        ExprKind::Binary {
            op: BinOp::Pow,
            lhs,
            rhs,
        } => is_unit_word(lhs) && matches!(rhs.kind, ExprKind::Num(_) | ExprKind::Unary { .. }),
        _ => false,
    }
}

/// Rough number of extra lines an expression needs (fractions, matrices).
pub fn height(e: &Expr) -> usize {
    match &e.kind {
        ExprKind::Binary {
            op: BinOp::Div,
            lhs,
            rhs,
        } => 1 + height(lhs) + height(rhs),
        ExprKind::Matrix { rows, items, .. } => {
            rows.saturating_sub(1) + items.iter().map(height).max().unwrap_or(0)
        }
        ExprKind::Binary { lhs, rhs, .. } => height(lhs).max(height(rhs)),
        ExprKind::Unary { expr, .. } => height(expr),
        ExprKind::Call { args, .. } => {
            let bounds = if e.big_operator().is_some() { 2 } else { 0 };
            bounds + args.iter().map(height).max().unwrap_or(0)
        }
        _ => 0,
    }
}

/// `e` as the left side of a product: a Σ or Π at its end is in brackets, so
/// that its term ends there.
fn closed(e: &Expr) -> M {
    match &e.kind {
        ExprKind::Binary {
            op: BinOp::Mul,
            lhs,
            rhs,
        } if rhs.ends_in_big_operator() => {
            let left = if lhs.ends_in_big_operator() {
                closed(lhs)
            } else {
                wrap(lhs, BinOp::Mul.wraps_left(prec(lhs)))
            };
            M::Seq(vec![left, M::op("·"), closed(rhs)])
        }
        _ => wrap(e, true),
    }
}

/// An expression laid out.
pub fn expr(e: &Expr) -> M {
    if let Some((sign, [term, index, from, to])) = e.big_operator() {
        let under = M::Row(vec![expr(index), M::op("="), expr(from)]);
        return M::Big(
            sign,
            Box::new(under),
            Box::new(row(expr(to))),
            Box::new(wrap(term, term.is_open_term())),
        );
    }
    match &e.kind {
        ExprKind::Num(v) => plain_number(&format!("{v}")),
        ExprKind::Imag(v) => M::Seq(vec![M::Num(format!("{v}")), M::Upright("i".into())]),
        ExprKind::Text(t) => M::Text(format!("“{t}”")),
        ExprKind::Var(n) if n == "pi" => M::Ident("π".into()),
        ExprKind::Var(n) => name_m(n),
        ExprKind::Matrix { rows, cols, items } => {
            let table = (0..*rows)
                .map(|r| (0..*cols).map(|c| expr(&items[r * cols + c])).collect())
                .collect();
            M::Fence("[", Box::new(M::Table(table)), "]")
        }
        ExprKind::Index { target, indices } => {
            let mut idx = Vec::new();
            for (k, i) in indices.iter().enumerate() {
                if k > 0 {
                    idx.push(M::op(","));
                }
                idx.push(expr(i));
            }
            M::Sub(
                Box::new(wrap(
                    target,
                    prec(target) < 100 || target.ends_in_big_operator(),
                )),
                Box::new(M::Row(idx)),
            )
        }
        ExprKind::Assign { target, value } => M::Seq(vec![expr(target), M::op(":="), expr(value)]),
        ExprKind::Unary {
            op: UnOp::Neg,
            expr: x,
        } => M::Seq(vec![M::op("−"), wrap(x, prec(x) < 5)]),
        ExprKind::Unary {
            op: UnOp::Factorial,
            expr: x,
        } => {
            let open = prec(x) < 100 || x.ends_in_big_operator();
            M::Seq(vec![wrap(x, open), M::op("!")])
        }
        ExprKind::Unary {
            op: UnOp::Unit,
            expr: x,
        } => M::Seq(vec![M::ThinSpace, unit_expr(x)]),
        ExprKind::Binary {
            op: BinOp::Pow,
            lhs,
            rhs,
        } => {
            let paren = prec(lhs) <= 9
                || lhs.ends_in_big_operator()
                || matches!(lhs.kind, ExprKind::Binary { op: BinOp::Div, .. });
            M::Sup(Box::new(wrap(lhs, paren)), Box::new(row(expr(rhs))))
        }
        // "5 m": number and unit without a dot
        ExprKind::Binary {
            op: BinOp::Mul,
            lhs,
            rhs,
        } if matches!(rhs.kind, ExprKind::Unary { op: UnOp::Unit, .. }) => {
            M::Seq(vec![expr(lhs), expr(rhs)])
        }
        // "12 kN*m", "35 kN/m": a unit name after a unit is a unit too
        ExprKind::Binary {
            op: op @ (BinOp::Mul | BinOp::Div),
            lhs,
            rhs,
        } if ends_in_unit(lhs) && is_unit_word(rhs) => {
            if *op == BinOp::Div {
                M::Frac(Box::new(row(expr(lhs))), Box::new(row(unit_expr(rhs))))
            } else {
                M::Seq(vec![expr(lhs), M::op("·"), unit_expr(rhs)])
            }
        }
        ExprKind::Binary {
            op: BinOp::Div,
            lhs,
            rhs,
        } => M::Frac(Box::new(row(expr(lhs))), Box::new(row(expr(rhs)))),
        ExprKind::Binary { op, lhs, rhs } => {
            // a chain, `a < b < c`: the middle is written once
            let (lhs, op, rhs, chained) = match e.chain_link() {
                Some((first, op, last)) => (first, op, last, true),
                None => (&**lhs, *op, &**rhs, false),
            };
            let p = op.precedence();
            let sym = match op {
                BinOp::Add => "+",
                BinOp::Sub => "−",
                BinOp::Mul => "·",
                BinOp::Eq => "=",
                BinOp::Ne => "≠",
                BinOp::Lt => "<",
                BinOp::Le => "≤",
                BinOp::Gt => ">",
                BinOp::Ge => "≥",
                BinOp::Range => "..",
                BinOp::Div | BinOp::Pow | BinOp::And => unreachable!("handled above"),
            };
            // a − (b + c) needs parentheses; a + (b + c) and a·(b·c) do not
            let right =
                prec(rhs) < p || (prec(rhs) == p && (op == BinOp::Sub || op.is_comparison()));
            let left = !chained && op.wraps_left(prec(lhs));
            let left = if op == BinOp::Mul && lhs.ends_in_big_operator() {
                closed(lhs)
            } else {
                wrap(lhs, left)
            };
            M::Seq(vec![left, M::op(sym), wrap(rhs, right)])
        }
        ExprKind::Call { name, args } => match (name.as_str(), args.as_slice()) {
            ("sqrt", [x]) => M::Sqrt(Box::new(expr(x))),
            ("root", [x, n]) => M::Root(Box::new(row(expr(x))), Box::new(row(expr(n)))),
            ("abs", [x]) => M::Fence("|", Box::new(expr(x)), "|"),
            ("exp", [x]) => M::Sup(Box::new(M::Upright("e".into())), Box::new(row(expr(x)))),
            _ => {
                let head = if name.contains('_') {
                    name_m(name)
                } else {
                    M::Ident(name.clone())
                };
                M::Func(Box::new(head), args.iter().map(expr).collect())
            }
        },
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Hex colour of a check's answer on white paper: dark enough to read in grey too.
pub fn verdict_color(ok: bool) -> &'static str {
    if ok { "1B7F3B" } else { "C62828" }
}

/// Presentation MathML (without the `<math>` element).
pub fn to_mathml(m: &M) -> String {
    let mut out = String::new();
    mathml(m, &mut out);
    out
}

fn mathml(m: &M, out: &mut String) {
    match m {
        M::Ident(s) => {
            let _ = write!(out, "<mi>{}</mi>", esc(s));
        }
        M::Upright(s) => {
            let _ = write!(out, "<mi mathvariant=\"normal\">{}</mi>", esc(s));
        }
        M::Num(s) => {
            let _ = write!(out, "<mn>{}</mn>", esc(s));
        }
        M::Op(s) => {
            let _ = write!(out, "<mo>{}</mo>", esc(s));
        }
        M::Text(s) => {
            let _ = write!(out, "<mtext>{}</mtext>", esc(s));
        }
        M::Verdict(ok) => {
            let _ = write!(
                out,
                "<mtext mathcolor=\"#{}\" style=\"color:#{0};font-weight:bold\">{}</mtext>",
                verdict_color(*ok),
                crate::worksheet::verdict(*ok)
            );
        }
        M::ThinSpace => out.push_str("<mspace width=\"0.2em\"/>"),
        M::Seq(v) => v.iter().for_each(|x| mathml(x, out)),
        M::Row(v) => {
            out.push_str("<mrow>");
            v.iter().for_each(|x| mathml(x, out));
            out.push_str("</mrow>");
        }
        M::Frac(a, b) => tag2("mfrac", a, b, out),
        M::Sup(a, b) => tag2("msup", a, b, out),
        M::Sub(a, b) => tag2("msub", a, b, out),
        M::Sqrt(x) => {
            out.push_str("<msqrt>");
            mathml(x, out);
            out.push_str("</msqrt>");
        }
        M::Root(x, n) => tag2("mroot", x, n, out),
        M::Fence(open, x, close) => {
            if matches!(**x, M::Table(_)) {
                let _ = write!(
                    out,
                    "<mrow><mo form=\"prefix\" stretchy=\"true\">{}</mo>",
                    esc(open)
                );
                mathml(x, out);
                let _ = write!(
                    out,
                    "<mo form=\"postfix\" stretchy=\"true\">{}</mo></mrow>",
                    esc(close)
                );
            } else {
                let _ = write!(out, "<mrow><mo>{}</mo>", esc(open));
                mathml(x, out);
                let _ = write!(out, "<mo>{}</mo></mrow>", esc(close));
            }
        }
        M::Table(rows) => {
            out.push_str("<mtable>");
            for r in rows {
                out.push_str("<mtr>");
                for c in r {
                    out.push_str("<mtd>");
                    mathml(c, out);
                    out.push_str("</mtd>");
                }
                out.push_str("</mtr>");
            }
            out.push_str("</mtable>");
        }
        M::Big(sign, under, over, term) => {
            let _ = write!(
                out,
                "<mrow><munderover><mo largeop=\"true\" movablelimits=\"false\">{sign}</mo>"
            );
            mathml(under, out);
            mathml(over, out);
            out.push_str("</munderover>");
            mathml(term, out);
            out.push_str("</mrow>");
        }
        M::Func(head, args) => {
            out.push_str("<mrow>");
            mathml(head, out);
            out.push_str("<mo>&#x2061;</mo><mrow><mo>(</mo>");
            for (k, a) in args.iter().enumerate() {
                if k > 0 {
                    out.push_str("<mo>,</mo>");
                }
                mathml(a, out);
            }
            out.push_str("<mo>)</mo></mrow></mrow>");
        }
        M::Lines(lines) => {
            out.push_str("<mtable columnalign=\"right left\" columnspacing=\"0\">");
            for (left, op, right) in lines {
                out.push_str("<mtr><mtd>");
                mathml(left, out);
                let _ = write!(out, "</mtd><mtd><mo>{}</mo>", esc(op));
                mathml(right, out);
                out.push_str("</mtd></mtr>");
            }
            out.push_str("</mtable>");
        }
    }
}

fn tag2(tag: &str, a: &M, b: &M, out: &mut String) {
    let _ = write!(out, "<{tag}>");
    mathml(a, out);
    mathml(b, out);
    let _ = write!(out, "</{tag}>");
}

/// A whole `<math>` element, as pasted into Word, LibreOffice or a web page.
/// The definition sign `:=` becomes `=`, as written in a report.
pub fn math_element(m: &M) -> String {
    math_element_with(m, false)
}

/// [`math_element`], keeping the definition sign `:=` when `keep_define`.
pub fn math_element_with(m: &M, keep_define: bool) -> String {
    let ml = to_mathml(m);
    let ml = if keep_define {
        ml
    } else {
        ml.replace("<mo>:=</mo>", "<mo>=</mo>")
    };
    format!(
        r#"<math xmlns="http://www.w3.org/1998/Math/MathML" display="block"><mrow>{ml}</mrow></math>"#
    )
}

/// How Word shows an operator: a definition `:=` is written `=` there.
fn word_op(s: &str) -> &str {
    if s == ":=" { "=" } else { s }
}

/// Office Math (OMML): the content of an `<m:oMath>` element; `:=` is written `=`. Uses the `m:`
/// prefix for `http://schemas.openxmlformats.org/officeDocument/2006/math`.
pub fn to_omml(m: &M) -> String {
    let mut out = String::new();
    omml(m, &mut out);
    out
}

/// How a run is drawn in Office Math.
#[derive(Clone, Copy)]
enum Sty {
    /// Word's math rule: letters italic, digits and operators upright.
    Auto,
    /// Upright.
    Plain,
    /// Ordinary text, not math.
    Normal,
}

fn run(text: &str, sty: Sty, out: &mut String) {
    out.push_str("<m:r>");
    match sty {
        Sty::Auto => {}
        Sty::Plain => out.push_str("<m:rPr><m:sty m:val=\"p\"/></m:rPr>"),
        Sty::Normal => out.push_str("<m:rPr><m:nor/></m:rPr>"),
    }
    let _ = write!(out, "<m:t xml:space=\"preserve\">{}</m:t></m:r>", esc(text));
}

fn omml(m: &M, out: &mut String) {
    match m {
        M::Ident(s) => run(
            s,
            if s.chars().count() == 1 {
                Sty::Auto
            } else {
                Sty::Plain
            },
            out,
        ),
        M::Upright(s) => run(s, Sty::Plain, out),
        M::Num(s) => run(s, Sty::Auto, out),
        M::Op(s) => run(word_op(s), Sty::Auto, out),
        M::Text(s) => run(s, Sty::Normal, out),
        M::Verdict(ok) => {
            let _ = write!(
                out,
                "<m:r><m:rPr><m:nor/></m:rPr><w:rPr><w:b/><w:color w:val=\"{}\"/></w:rPr><m:t xml:space=\"preserve\">{}</m:t></m:r>",
                verdict_color(*ok),
                crate::worksheet::verdict(*ok)
            );
        }
        M::ThinSpace => run("\u{2009}", Sty::Auto, out),
        M::Seq(v) | M::Row(v) => v.iter().for_each(|x| omml(x, out)),
        M::Frac(a, b) => {
            out.push_str("<m:f><m:num>");
            omml(a, out);
            out.push_str("</m:num><m:den>");
            omml(b, out);
            out.push_str("</m:den></m:f>");
        }
        M::Sup(a, b) => script("sSup", "sup", a, b, out),
        M::Sub(a, b) => script("sSub", "sub", a, b, out),
        M::Sqrt(x) => {
            out.push_str("<m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/><m:e>");
            omml(x, out);
            out.push_str("</m:e></m:rad>");
        }
        M::Root(x, n) => {
            out.push_str("<m:rad><m:deg>");
            omml(n, out);
            out.push_str("</m:deg><m:e>");
            omml(x, out);
            out.push_str("</m:e></m:rad>");
        }
        M::Fence(open, x, close) => {
            let _ = write!(
                out,
                "<m:d><m:dPr><m:begChr m:val=\"{}\"/><m:endChr m:val=\"{}\"/></m:dPr><m:e>",
                esc(open),
                esc(close)
            );
            omml(x, out);
            out.push_str("</m:e></m:d>");
        }
        M::Table(rows) => {
            let cols = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
            let _ = write!(
                out,
                "<m:m><m:mPr><m:mcs><m:mc><m:mcPr><m:count m:val=\"{cols}\"/><m:mcJc m:val=\"center\"/></m:mcPr></m:mc></m:mcs></m:mPr>"
            );
            for r in rows {
                out.push_str("<m:mr>");
                for c in r {
                    out.push_str("<m:e>");
                    omml(c, out);
                    out.push_str("</m:e>");
                }
                out.push_str("</m:mr>");
            }
            out.push_str("</m:m>");
        }
        M::Big(sign, under, over, term) => {
            let _ = write!(
                out,
                "<m:nary><m:naryPr><m:chr m:val=\"{sign}\"/><m:limLoc m:val=\"undOvr\"/></m:naryPr><m:sub>"
            );
            omml(under, out);
            out.push_str("</m:sub><m:sup>");
            omml(over, out);
            out.push_str("</m:sup><m:e>");
            omml(term, out);
            out.push_str("</m:e></m:nary>");
        }
        M::Func(head, args) => {
            out.push_str("<m:func><m:fName>");
            omml(head, out);
            out.push_str("</m:fName><m:e><m:d><m:dPr><m:sepChr m:val=\",\"/></m:dPr>");
            if args.is_empty() {
                out.push_str("<m:e/>");
            }
            for a in args {
                out.push_str("<m:e>");
                omml(a, out);
                out.push_str("</m:e>");
            }
            out.push_str("</m:d></m:e></m:func>");
        }
        M::Lines(lines) => {
            out.push_str("<m:eqArr>");
            for (left, op, right) in lines {
                out.push_str("<m:e>");
                omml(left, out);
                // the alignment point: the operator lines up from row to row
                let _ = write!(
                    out,
                    "<m:r><m:rPr><m:aln/></m:rPr><m:t xml:space=\"preserve\">{}</m:t></m:r>",
                    esc(word_op(op))
                );
                omml(right, out);
                out.push_str("</m:e>");
            }
            out.push_str("</m:eqArr>");
        }
    }
}

fn script(tag: &str, inner: &str, base: &M, s: &M, out: &mut String) {
    let _ = write!(out, "<m:{tag}><m:e>");
    omml(base, out);
    let _ = write!(out, "</m:e><m:{inner}>");
    omml(s, out);
    let _ = write!(out, "</m:{inner}></m:{tag}>");
}

/// The region as one line of plain text, e.g. `M := F·L/4 = 15 kN·m` (for
/// programs that take no formulas).
pub fn plain_text(source: &str, result: Option<&RegionResult>) -> String {
    let src = source.trim();
    let shown = result
        .filter(|r| matches!(r.kind, ResultKind::Eval | ResultKind::Symbolic))
        .and_then(|r| {
            let t = r.text.as_deref()?;
            let value = t
                .rsplit_once(" = ")
                .or_else(|| t.rsplit_once(" → "))
                .map_or(t, |(_, v)| v);
            Some((value.to_string(), r.kind == ResultKind::Symbolic))
        });
    let s = match shown {
        Some((value, arrow)) => format!(
            "{} {} {value}",
            display_lhs(src),
            if arrow { "→" } else { "=" }
        ),
        None => src.to_string(),
    };
    s.replace('*', "·")
}

/// `F*L/4 = kN*m` → `F*L/4`; `x =` → `x`; `diff(x^3, x) ->` → `diff(x^3, x)`.
fn display_lhs(src: &str) -> &str {
    let src = src
        .trim_end()
        .trim_end_matches("->")
        .trim_end_matches('→')
        .trim_end();
    let bytes: Vec<(usize, char)> = src.char_indices().collect();
    let last = bytes.iter().enumerate().rev().find(|(k, (_, c))| {
        *c == '=' && !(*k > 0 && matches!(bytes[k - 1].1, ':' | '<' | '>' | '!' | '='))
    });
    match last {
        Some((_, (i, _))) => src[..*i].trim_end(),
        None => src,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::Worksheet;

    #[test]
    fn sums_and_products_are_equation_parts() {
        let m = |s: &str| expr(&parse_expression(s).unwrap());
        let sum = m("sum(k^2, k, 1, n)");
        let ml = to_mathml(&sum);
        assert!(ml.starts_with("<mrow><munderover><mo largeop"), "{ml}");
        assert!(ml.contains(">∑</mo><mrow><mi>k</mi><mo>=</mo><mn>1</mn></mrow>"));
        let om = to_omml(&m("product(k, k, 1, 5)"));
        assert!(om.starts_with("<m:nary><m:naryPr><m:chr m:val=\"∏\"/>"));
        assert!(om.contains("<m:sup><m:r><m:t xml:space=\"preserve\">5</m:t></m:r></m:sup>"));
        // of a vector: a function as before
        assert!(matches!(m("sum(v)"), M::Func(..)));
    }

    #[test]
    fn sums_get_brackets_where_the_term_would_not_end() {
        let brackets = |s: &str| {
            let ml = to_mathml(&expr(&parse_expression(s).unwrap()));
            ml.matches("<mo>(</mo>").count()
        };
        for (s, n) in [
            ("sum(k, k, 1, 3) + 1", 0),
            ("2*sum(k, k, 1, 3)", 0),
            ("sum(k, k, 1, 3)/2", 0),
            ("sum(2*k, k, 1, 3)", 0),
            ("sum(k + 1, k, 1, 3)", 1),
            ("sum(-k, k, 1, 3)", 1),
            ("sum(k, k, 1, 3)*2", 1),
            ("2*sum(k, k, 1, 3)*x", 1),
            ("sum(k, k, 1, 3)^2", 1),
            ("sum(sum(j, j, 1, k), k, 1, 3)", 0),
            ("sum(sum(j, j, 1, k)*k, k, 1, 3)", 1),
        ] {
            assert_eq!(brackets(s), n, "{s}");
        }
    }

    fn first(script: &str, fsa: bool) -> (RegionMath, String, Option<RegionResult>) {
        let mut ws = Worksheet::from_script(script);
        let last = *ws.evaluation_order().last().unwrap();
        for r in ws.regions.iter_mut() {
            r.fsa = fsa;
        }
        let results = ws.recalculate();
        let r = results.iter().find(|r| r.id == last).cloned();
        let src = match &ws.regions.iter().find(|x| x.id == last).unwrap().kind {
            crate::worksheet::RegionKind::Math { source } => source.clone(),
            _ => unreachable!(),
        };
        (region(&src, r.as_ref(), fsa), src, r)
    }

    #[test]
    fn office_math_has_fractions_roots_scripts_and_matrices() {
        let (m, _, _) = first(
            "F_max := 12 kN\nx := sqrt(F_max/(2 kN)) + [1, 2; 3, 4]^2",
            false,
        );
        let o = to_omml(m.math.as_ref().unwrap());
        assert!(o.contains("<m:sSub><m:e><m:r><m:t xml:space=\"preserve\">F</m:t></m:r></m:e><m:sub><m:r><m:rPr><m:sty m:val=\"p\"/></m:rPr><m:t xml:space=\"preserve\">max</m:t>"), "{o}");
        assert!(
            o.contains("<m:rad><m:radPr><m:degHide m:val=\"1\"/>") && o.contains("<m:f><m:num>")
        );
        assert!(
            o.contains("<m:m><m:mPr>")
                && o.contains("<m:begChr m:val=\"[\"/>")
                && o.contains("<m:sSup>")
        );
    }

    #[test]
    fn fsa_lines_up_at_the_signs() {
        let (m, _, _) = first("F := 12 kN\nL := 5 m\nM := F*L/4", true);
        let o = to_omml(m.math.as_ref().unwrap());
        assert!(
            o.starts_with("<m:eqArr><m:e>") && o.matches("<m:aln/>").count() == 3,
            "{o}"
        );
        assert!(
            !o.contains(":=") && !math_element(m.math.as_ref().unwrap()).contains(":="),
            "Word gets = for :="
        );
        let ml = to_mathml(m.math.as_ref().unwrap());
        assert!(
            ml.contains("<mtable columnalign=\"right left\"") && ml.contains("<mn>15000</mn>"),
            "{ml}"
        );
    }

    #[test]
    fn units_after_units_are_upright_and_define_show_is_laid_out() {
        let (m, _, _) = first("M := 320 kN*m", false);
        let ml = to_mathml(m.math.as_ref().unwrap());
        assert!(
            ml.ends_with("<mo>·</mo><mi mathvariant=\"normal\">m</mi></mrow>"),
            "{ml}"
        );
        let (m, _, _) = first("w := 35 kN/m", false);
        assert!(
            to_mathml(m.math.as_ref().unwrap())
                .contains("<mrow><mi mathvariant=\"normal\">m</mi></mrow></mfrac>")
        );
        let (m, _, _) = first("h := 600 mm\nd := h/2 = mm", false);
        let ml = to_mathml(m.math.as_ref().unwrap());
        assert!(
            ml.contains("<mo>=</mo><mn>300</mn>") && ml.contains("<mo>:=</mo>"),
            "{ml}"
        );
    }

    #[test]
    fn plain_text_reads_like_the_sheet() {
        let (_, src, r) = first("F := 12 kN\nL := 5 m\nF*L/4 = kN*m", false);
        assert_eq!(plain_text(&src, r.as_ref()), "F·L/4 = 15 kN·m");
        let (_, src, r) = first("F := 12 kN", false);
        assert_eq!(plain_text(&src, r.as_ref()), "F := 12 kN");
    }
}
