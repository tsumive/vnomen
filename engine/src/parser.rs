//! Tokens -> AST, using a Pratt (precedence climbing) parser.
//!
//! Precedence, loosest to tightest:
//! comparisons < `..` < `+ -` < `* /` < unary `-` < `^` (right-assoc) < postfix `!` < calls, `[i]`.

use crate::ast::{BinOp, Expr, ExprKind, Stmt, UnOp};
use crate::error::{MathError, Result};
use crate::lexer::{Tok, Token, tokenize};

const MAX_NESTING: usize = 200;
const PREFIX_NEG_BP: u8 = 7;
const POSTFIX_BANG_BP: u8 = 11;
/// The unit after a number takes powers (`5 m^2`) but not `*` or `/`.
const IMPLICIT_UNIT_BP: u8 = 9;

/// `N/m`, `kN*m^2`: names joined by * and /, with number powers.
fn is_unit_group(e: &Expr) -> bool {
    fn ok(e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Var(_) => true,
            ExprKind::Binary {
                op: BinOp::Mul | BinOp::Div,
                lhs,
                rhs,
            } => ok(lhs) && ok(rhs),
            ExprKind::Binary {
                op: BinOp::Pow,
                lhs,
                rhs,
            } => ok(lhs) && matches!(rhs.kind, ExprKind::Num(_)),
            _ => false,
        }
    }
    ok(e)
}
const INDEX_BP: u8 = 13;

/// (operator, left binding power, right binding power)
fn infix_binding(tok: &Tok) -> Option<(BinOp, u8, u8)> {
    Some(match tok {
        Tok::EqEq => (BinOp::Eq, 1, 2),
        Tok::NotEq => (BinOp::Ne, 1, 2),
        Tok::Lt => (BinOp::Lt, 1, 2),
        Tok::Le => (BinOp::Le, 1, 2),
        Tok::Gt => (BinOp::Gt, 1, 2),
        Tok::Ge => (BinOp::Ge, 1, 2),
        Tok::DotDot => (BinOp::Range, 2, 3),
        Tok::Plus => (BinOp::Add, 3, 4),
        Tok::Minus => (BinOp::Sub, 3, 4),
        Tok::Star => (BinOp::Mul, 5, 6),
        Tok::Slash => (BinOp::Div, 5, 6),
        Tok::Caret => (BinOp::Pow, 9, 8),
        _ => return None,
    })
}

struct Parser {
    toks: Vec<Token>,
    pos: usize,
    depth: usize,
}

impl Parser {
    fn new(src: &str) -> Result<Self> {
        Ok(Self {
            toks: tokenize(src)?,
            pos: 0,
            depth: 0,
        })
    }

    fn peek(&self) -> &Token {
        &self.toks[self.pos]
    }

    fn bump(&mut self) -> Token {
        let t = self.toks[self.pos].clone();
        if self.pos + 1 < self.toks.len() {
            self.pos += 1;
        }
        t
    }

    fn expect(&mut self, tok: Tok) -> Result<Token> {
        let t = self.peek().clone();
        if t.tok == tok {
            Ok(self.bump())
        } else {
            Err(MathError::new(
                format!("expected '{}' but found {}", tok.symbol(), t.tok.describe()),
                t.span,
            ))
        }
    }

    fn unexpected(&self, after_expr: bool) -> MathError {
        let t = self.peek();
        let msg = match (&t.tok, after_expr) {
            (Tok::Num(_) | Tok::Ident(_) | Tok::LParen, true) => {
                format!("missing operator before {}", t.tok.describe())
            }
            _ => format!("unexpected {}", t.tok.describe()),
        };
        MathError::new(msg, t.span)
    }

    fn parse_expr(&mut self, min_bp: u8) -> Result<Expr> {
        self.depth += 1;
        if self.depth > MAX_NESTING {
            return Err(MathError::new(
                "expression is nested too deeply",
                self.peek().span,
            ));
        }
        let mut lhs = self.parse_prefix()?;
        // the last comparison's right side, for a chain `a < b < c` (without
        // parentheses: `(a < b) == 1` compares the answer)
        let mut chain: Option<Expr> = None;
        loop {
            let t = self.peek().clone();
            if t.tok == Tok::Bang {
                if POSTFIX_BANG_BP < min_bp {
                    break;
                }
                self.bump();
                let span = lhs.span.to(t.span);
                lhs = Expr::new(
                    ExprKind::Unary {
                        op: UnOp::Factorial,
                        expr: Box::new(lhs),
                    },
                    span,
                );
                continue;
            }
            if t.tok == Tok::LBracket {
                if INDEX_BP < min_bp {
                    break;
                }
                self.bump();
                let indices = self.parse_list(Tok::RBracket, false)?;
                let close = self.expect(Tok::RBracket)?;
                if indices.is_empty() || indices.len() > 2 {
                    return Err(MathError::new(
                        "an index needs one or two numbers: v[i] or A[i, j]",
                        t.span.to(close.span),
                    ));
                }
                let span = lhs.span.to(close.span);
                lhs = Expr::new(
                    ExprKind::Index {
                        target: Box::new(lhs),
                        indices,
                    },
                    span,
                );
                continue;
            }
            let Some((op, lbp, rbp)) = infix_binding(&t.tok) else {
                break;
            };
            if lbp < min_bp {
                break;
            }
            self.bump();
            let rhs = self.parse_expr(rbp)?;
            let span = lhs.span.to(rhs.span);
            if op.is_comparison() {
                let next = rhs.clone();
                if let Some(middle) = chain.replace(next) {
                    let link_span = middle.span.to(rhs.span);
                    let link = ExprKind::Binary {
                        op,
                        lhs: Box::new(middle),
                        rhs: Box::new(rhs),
                    };
                    lhs = Expr::new(
                        ExprKind::Binary {
                            op: BinOp::And,
                            lhs: Box::new(lhs),
                            rhs: Box::new(Expr::new(link, link_span)),
                        },
                        span,
                    );
                    continue;
                }
            }
            lhs = Expr::new(
                ExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                span,
            );
        }
        self.depth -= 1;
        Ok(lhs)
    }

    fn parse_prefix(&mut self) -> Result<Expr> {
        let t = self.bump();
        match t.tok {
            Tok::Num(v) => self.with_unit(Expr::new(ExprKind::Num(v), t.span)),
            Tok::Imag(v) => Ok(Expr::new(ExprKind::Imag(v), t.span)),
            Tok::Str(text) => Ok(Expr::new(ExprKind::Text(text), t.span)),
            Tok::LBracket => {
                let m = self.parse_matrix(t.span)?;
                self.with_unit(m)
            }
            Tok::Ident(name) => {
                if self.peek().tok != Tok::LParen {
                    return Ok(Expr::new(ExprKind::Var(name), t.span));
                }
                self.bump(); // (
                let args = self.parse_list(Tok::RParen, true)?;
                let close = self.expect(Tok::RParen)?;
                Ok(Expr::new(
                    ExprKind::Call { name, args },
                    t.span.to(close.span),
                ))
            }
            Tok::Minus => {
                let e = self.parse_expr(PREFIX_NEG_BP)?;
                let span = t.span.to(e.span);
                Ok(Expr::new(
                    ExprKind::Unary {
                        op: UnOp::Neg,
                        expr: Box::new(e),
                    },
                    span,
                ))
            }
            Tok::Plus => self.parse_expr(PREFIX_NEG_BP),
            Tok::LParen => {
                let mut e = self.parse_expr(0)?;
                let close = self.expect(Tok::RParen)?;
                e.span = t.span.to(close.span);
                Ok(e)
            }
            Tok::Eof => Err(MathError::new("expression is incomplete", t.span)),
            other => Err(MathError::new(
                format!("unexpected {}", other.describe()),
                t.span,
            )),
        }
    }

    /// "5 m", "12 kN", "3 m^2", "30°", "[1; 2] m": a number or matrix directly followed
    /// by a name is multiplied by it as a unit, binding tighter than * and / so
    /// "10 kN/2 m" works.
    fn with_unit(&mut self, value: Expr) -> Result<Expr> {
        // "2400 (N/m)": a compound unit in brackets (only names, numbers, * / ^)
        if self.peek().tok == Tok::LParen {
            let start = self.pos;
            self.bump();
            if let Ok(group) = self.parse_expr(0)
                && self.peek().tok == Tok::RParen
                && is_unit_group(&group)
            {
                let close = self.bump();
                let span = value.span.to(close.span);
                let unit = Expr::new(
                    ExprKind::Unary {
                        op: UnOp::Unit,
                        expr: Box::new(group),
                    },
                    span,
                );
                return Ok(Expr::new(
                    ExprKind::Binary {
                        op: BinOp::Mul,
                        lhs: Box::new(value),
                        rhs: Box::new(unit),
                    },
                    span,
                ));
            }
            self.pos = start;
            return Ok(value);
        }
        let is_name = matches!(self.peek().tok, Tok::Ident(_));
        if !is_name
            || self
                .toks
                .get(self.pos + 1)
                .is_some_and(|n| n.tok == Tok::LParen)
        {
            return Ok(value);
        }
        let unit = self.parse_expr(IMPLICIT_UNIT_BP)?;
        let span = value.span.to(unit.span);
        let unit = Expr::new(
            ExprKind::Unary {
                op: UnOp::Unit,
                expr: Box::new(unit.clone()),
            },
            unit.span,
        );
        Ok(Expr::new(
            ExprKind::Binary {
                op: BinOp::Mul,
                lhs: Box::new(value),
                rhs: Box::new(unit),
            },
            span,
        ))
    }

    /// Comma-separated expressions up to (not including) `close`.
    /// With `allow_assign`, items may be `x := value` (used by line/for/while).
    fn parse_list(&mut self, close: Tok, allow_assign: bool) -> Result<Vec<Expr>> {
        let mut items = Vec::new();
        if self.peek().tok == close {
            return Ok(items);
        }
        loop {
            let mut e = self.parse_expr(0)?;
            if allow_assign && self.peek().tok == Tok::Assign {
                self.bump();
                if !matches!(e.kind, ExprKind::Var(_) | ExprKind::Index { .. }) {
                    return Err(MathError::new(
                        "left side of ':=' must be a name or an element like v[i]",
                        e.span,
                    ));
                }
                let value = self.parse_expr(0)?;
                let span = e.span.to(value.span);
                e = Expr::new(
                    ExprKind::Assign {
                        target: Box::new(e),
                        value: Box::new(value),
                    },
                    span,
                );
            }
            items.push(e);
            match &self.peek().tok {
                Tok::Comma => {
                    self.bump();
                }
                t if *t == close => return Ok(items),
                _ => {
                    let p = self.peek();
                    return Err(MathError::new(
                        format!(
                            "expected ',' or '{}' but found {}",
                            close.symbol(),
                            p.tok.describe()
                        ),
                        p.span,
                    ));
                }
            }
        }
    }

    /// `[1, 2; 3, 4]` — the `[` is already consumed.
    fn parse_matrix(&mut self, open: crate::error::Span) -> Result<Expr> {
        let mut rows: Vec<Vec<Expr>> = vec![Vec::new()];
        if self.peek().tok == Tok::RBracket {
            return Err(MathError::new(
                "a matrix needs at least one element",
                open.to(self.peek().span),
            ));
        }
        loop {
            rows.last_mut().expect("one row").push(self.parse_expr(0)?);
            let t = self.bump();
            match t.tok {
                Tok::Comma => {}
                Tok::Semicolon => rows.push(Vec::new()),
                Tok::RBracket => {
                    let cols = rows[0].len();
                    if let Some((r, row)) = rows.iter().enumerate().find(|(_, r)| r.len() != cols) {
                        return Err(MathError::new(
                            format!(
                                "row {} has {} elements but row 1 has {cols}",
                                r + 1,
                                row.len()
                            ),
                            open.to(t.span),
                        ));
                    }
                    let n_rows = rows.len();
                    let items: Vec<Expr> = rows.into_iter().flatten().collect();
                    return Ok(Expr::new(
                        ExprKind::Matrix {
                            rows: n_rows,
                            cols,
                            items,
                        },
                        open.to(t.span),
                    ));
                }
                other => {
                    return Err(MathError::new(
                        format!(
                            "expected ',', ';' or ']' in matrix but found {}",
                            other.describe()
                        ),
                        t.span,
                    ));
                }
            }
        }
    }

    fn expect_end(&self, after_expr: bool) -> Result<()> {
        if self.peek().tok == Tok::Eof {
            Ok(())
        } else {
            Err(self.unexpected(after_expr))
        }
    }
}

/// Parse a single expression (no `:=` or trailing `=`).
pub fn parse_expression(src: &str) -> Result<Expr> {
    let mut p = Parser::new(src)?;
    let e = p.parse_expr(0)?;
    p.expect_end(true)?;
    Ok(e)
}

/// Parse one worksheet statement. Returns `Ok(None)` for blank input.
///
/// * `x := 2*y` → [`Stmt::Assign`]
/// * `f(x, y) := x + y` → [`Stmt::FnDef`]
/// * `x + 1 =`, `x + 1 = ?` or `x + 1` → [`Stmt::Eval`]
/// * `diff(x^3, x) →` (or `->`) → [`Stmt::Symbolic`]
pub fn parse_statement(src: &str) -> Result<Option<Stmt>> {
    let mut p = Parser::new(src)?;
    if p.peek().tok == Tok::Eof {
        return Ok(None);
    }
    // `unit tonf := 9.80665 kN`: before 0.3 this was a syntax error, so the
    // keyword cannot change an older worksheet (a variable `unit` still works)
    if matches!(&p.peek().tok, Tok::Ident(k) if k == "unit")
        && let Some(Tok::Ident(name)) = p.toks.get(1).map(|t| t.tok.clone())
        && p.toks.get(2).is_some_and(|t| t.tok == Tok::Assign)
    {
        p.pos = 3;
        let rhs = p.parse_expr(0)?;
        p.expect_end(true)?;
        return Ok(Some(Stmt::UnitDef { name, expr: rhs }));
    }
    // `include "materials.vnomen"` (a name followed by text never parsed before)
    if matches!(&p.peek().tok, Tok::Ident(k) if k == "include" || k == "Include")
        && let Some((Tok::Str(file), span)) = p.toks.get(1).map(|t| (t.tok.clone(), t.span))
    {
        p.pos = 2;
        p.expect_end(true)?;
        return Ok(Some(Stmt::Include { file, span }));
    }
    // `given` alone opens a solve block (a region holding only the name)
    if matches!(&p.peek().tok, Tok::Ident(k) if k == "given" || k == "Given")
        && p.toks.get(1).is_none_or(|t| t.tok == Tok::Eof)
    {
        return Ok(Some(Stmt::Given));
    }
    let lhs = p.parse_expr(0)?;
    match p.peek().tok.clone() {
        Tok::Assign => {
            p.bump();
            let rhs = p.parse_expr(0)?;
            p.expect_end(true)?;
            match lhs.kind {
                ExprKind::Var(name) => Ok(Some(Stmt::Assign { name, expr: rhs })),
                // `v[2] := 5`: set one element
                ExprKind::Index { .. } => {
                    let span = lhs.span.to(rhs.span);
                    let expr = Expr::new(
                        ExprKind::Assign {
                            target: Box::new(lhs),
                            value: Box::new(rhs),
                        },
                        span,
                    );
                    Ok(Some(Stmt::Eval {
                        expr,
                        explicit: false,
                        unit: None,
                    }))
                }
                ExprKind::Call { name, args } => {
                    let mut params: Vec<String> = Vec::new();
                    for a in args {
                        match a.kind {
                            ExprKind::Var(pn) if !params.contains(&pn) => params.push(pn),
                            ExprKind::Var(pn) => {
                                return Err(MathError::new(
                                    format!("parameter '{pn}' is repeated"),
                                    a.span,
                                ));
                            }
                            _ => {
                                return Err(MathError::new(
                                    "function parameters must be plain names, like f(x, y)",
                                    a.span,
                                ));
                            }
                        }
                    }
                    Ok(Some(Stmt::FnDef {
                        name,
                        params,
                        body: rhs,
                    }))
                }
                _ => Err(MathError::new(
                    "left side of ':=' must be a name (x) or a function (f(x))",
                    lhs.span,
                )),
            }
        }
        Tok::Eq => {
            p.bump();
            if p.peek().tok == Tok::Question {
                p.bump();
            }
            if p.peek().tok == Tok::Eof {
                return Ok(Some(Stmt::Eval {
                    expr: lhs,
                    explicit: true,
                    unit: None,
                }));
            }
            // `M = kN*m`: show the result in this unit.
            let first = p.peek().clone();
            let unit = p.parse_expr(0)?;
            p.expect_end(true)?;
            if !unit.has_names() {
                return Err(MathError::new(
                    format!(
                        "unexpected {} after '=' (use ':=' to define a value)",
                        first.tok.describe()
                    ),
                    first.span,
                ));
            }
            Ok(Some(Stmt::Eval {
                expr: lhs,
                explicit: true,
                unit: Some(unit),
            }))
        }
        Tok::Arrow => {
            p.bump();
            p.expect_end(true)?;
            Ok(Some(Stmt::Symbolic { expr: lhs }))
        }
        Tok::Eof => Ok(Some(Stmt::Eval {
            expr: lhs,
            explicit: false,
            unit: None,
        })),
        _ => Err(p.unexpected(true)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Span;

    /// Parse then pretty-print, to check precedence and associativity.
    fn round(src: &str) -> String {
        parse_expression(src).unwrap().to_string()
    }

    #[test]
    fn precedence_and_associativity() {
        let cases = [
            ("1+2*3", "1 + 2*3"),
            ("(1+2)*3", "(1 + 2)*3"),
            ("1-2-3", "1 - 2 - 3"),
            ("1-(2-3)", "1 - (2 - 3)"),
            ("2^3^2", "2^3^2"),
            ("(2^3)^2", "(2^3)^2"),
            ("-2^2", "-2^2"),
            ("(-2)^2", "(-2)^2"),
            ("2^-3", "2^(-3)"),
            ("a/b/c", "a/b/c"),
            ("a/(b*c)", "a/(b*c)"),
            ("3!+1", "3! + 1"),
            ("f(x, 2*y)", "f(x, 2*y)"),
            ("1+2 < 4", "1 + 2 < 4"),
            ("5 m", "5 m"),
            ("10 kN/2 m", "10 kN/(2 m)"),
            ("3 m^2", "3 m^2"),
            ("30°", "30 °"),
            ("2*5 m", "2*5 m"),
            ("[1, 2; 3, 4]", "[1, 2; 3, 4]"),
            ("[1,2,3]", "[1, 2, 3]"),
            ("A[1,2]^2", "A[1, 2]^2"),
            ("(A+B)[2]", "(A + B)[2]"),
            ("1..n+1", "1..n + 1"),
            ("3+4i", "3 + 4i"),
            ("[1; 2] m", "[1; 2] m"),
            ("2400 (N/m)", "2400 (N/m)"),
            ("3 (kN*m^2)", "3 (kN*m^2)"),
            ("line(s := 0, s + 1)", "line(s := 0, s + 1)"),
        ];
        for (src, want) in cases {
            assert_eq!(round(src), want, "input: {src}");
        }
    }

    #[test]
    fn statements() {
        assert!(matches!(
            parse_statement("x := 5"),
            Ok(Some(Stmt::Assign { .. }))
        ));
        assert!(matches!(
            parse_statement("f(x,y) := x+y"),
            Ok(Some(Stmt::FnDef { .. }))
        ));
        assert!(matches!(
            parse_statement("x ="),
            Ok(Some(Stmt::Eval { explicit: true, .. }))
        ));
        assert!(matches!(
            parse_statement("x = ?"),
            Ok(Some(Stmt::Eval { explicit: true, .. }))
        ));
        assert!(matches!(
            parse_statement("M = kN*m"),
            Ok(Some(Stmt::Eval { unit: Some(_), .. }))
        ));
        assert!(matches!(
            parse_statement("x"),
            Ok(Some(Stmt::Eval {
                explicit: false,
                ..
            }))
        ));
        assert!(matches!(parse_statement("   "), Ok(None)));
    }

    #[test]
    fn helpful_errors() {
        let e = parse_statement("x = 5").unwrap_err();
        assert!(e.message.contains("use ':='"), "{}", e.message);
        let e = parse_statement("x 2").unwrap_err();
        assert!(e.message.contains("missing operator"), "{}", e.message);
        let e = parse_statement("(1+2").unwrap_err();
        assert!(e.message.contains("expected ')'"), "{}", e.message);
        let e = parse_statement("2+").unwrap_err();
        assert!(e.message.contains("incomplete"), "{}", e.message);
        let e = parse_statement("f(x, 2) := x").unwrap_err();
        assert!(e.message.contains("plain names"), "{}", e.message);
        let e = parse_statement("[1, 2; 3]").unwrap_err();
        assert!(e.message.contains("row 2 has 1"), "{}", e.message);
        assert!(parse_statement("f(x := 2)").is_ok());
        assert!(parse_statement("x + (y := 2)").is_err());
        let e = parse_statement("1+1 := 3").unwrap_err();
        assert_eq!(e.span, Some(Span::new(0, 3)));
    }

    #[test]
    fn deep_nesting_is_an_error_not_a_crash() {
        let src = "(".repeat(500) + "1" + &")".repeat(500);
        assert!(parse_expression(&src).is_err());
    }
}
