//! 2-D math layout: turns an engine AST into a tree of boxes (width, ascent,
//! descent) and paints it with vector shapes — real fractions, superscripts,
//! radicals and parentheses that grow with their content.
//!
//! Coordinates inside a [`MathBox`] are relative to its left end of the
//! baseline; y grows downwards (egui convention), so text above the baseline
//! has negative y.

use crate::editor::{
    Cursor, FROM, Node, Row, TERM, TO, is_open_term, is_operand_char, matching_close,
};
use eframe::egui::{
    Color32, FontId, Galley, Painter, Pos2, Shape, Stroke, Vec2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use engine::{BinOp, Expr, ExprKind, Stmt, UnOp};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The math font has real italic letters (𝑥): use them for names.
static MATH_ITALIC: AtomicBool = AtomicBool::new(false);
/// Natural view: `:=` drawn as `=`, and the `=` that shows a result in blue.
static NATURAL: AtomicBool = AtomicBool::new(false);

pub fn set_math_italic(on: bool) {
    MATH_ITALIC.store(on, Ordering::Relaxed);
}

pub fn set_natural(on: bool) {
    NATURAL.store(on, Ordering::Relaxed);
}

pub fn natural() -> bool {
    NATURAL.load(Ordering::Relaxed)
}

/// `x` → `𝑥` (Unicode mathematical italic; `h` has its own code point).
fn math_italic(c: char) -> char {
    let shifted = match c {
        'h' => return '\u{210E}',
        'a'..='z' => 0x1D44E + (c as u32 - 'a' as u32),
        'A'..='Z' => 0x1D434 + (c as u32 - 'A' as u32),
        _ => return c,
    };
    char::from_u32(shifted).unwrap_or(c)
}

/// Font size of top-level math, in points.
pub const BASE_SIZE: f32 = 17.0;
const SCRIPT_SCALE: f32 = 0.72;
const MIN_SIZE: f32 = 9.0;

#[derive(Clone)]
enum Prim {
    /// `offset` is the galley's top-left corner.
    /// `faded`: drawn grey (a result not yet confirmed, see [`MathBox::fade`]).
    Text {
        offset: Vec2,
        galley: Arc<Galley>,
        faded: bool,
    },
    Path {
        points: Vec<Vec2>,
        width: f32,
        faded: bool,
    },
    /// Invisible caret position (baseline point) for cursor `key` of the editor.
    Anchor {
        key: usize,
        at: Vec2,
        ascent: f32,
        descent: f32,
    },
}

/// A caret position found in a laid-out row.
#[derive(Clone, Debug)]
pub struct CaretSpot {
    pub cursor: Cursor,
    /// Baseline point, relative to the box origin.
    pub at: Vec2,
    pub ascent: f32,
    pub descent: f32,
}

impl Prim {
    fn shifted(self, d: Vec2) -> Prim {
        match self {
            Prim::Text {
                offset,
                galley,
                faded,
            } => Prim::Text {
                offset: offset + d,
                galley,
                faded,
            },
            Prim::Path {
                points,
                width,
                faded,
            } => Prim::Path {
                points: points.into_iter().map(|p| p + d).collect(),
                width,
                faded,
            },
            Prim::Anchor {
                key,
                at,
                ascent,
                descent,
            } => Prim::Anchor {
                key,
                at: at + d,
                ascent,
                descent,
            },
        }
    }
}

#[derive(Clone, Default)]
pub struct MathBox {
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
    /// Just after the `=` of the answer, where it is not in the typed row.
    after_eq: Option<f32>,
    prims: Vec<Prim>,
}

impl MathBox {
    pub fn size(&self) -> Vec2 {
        vec2(self.width, self.ascent + self.descent)
    }

    fn space(width: f32) -> Self {
        Self {
            width,
            ..Default::default()
        }
    }

    /// Draw `other`'s primitives with its baseline origin at `at` (no metric update).
    fn place(&mut self, other: MathBox, at: Vec2) {
        self.prims
            .extend(other.prims.into_iter().map(|p| p.shifted(at)));
    }

    /// Append `other` to the right, its baseline moved by `dy` (positive = down).
    pub fn append(&mut self, other: MathBox, dy: f32) {
        self.ascent = self.ascent.max(other.ascent - dy);
        self.descent = self.descent.max(other.descent + dy);
        let x = self.width;
        self.width += other.width;
        self.place(other, vec2(x, dy));
    }

    fn path(&mut self, points: Vec<Vec2>, width: f32) {
        self.prims.push(Prim::Path {
            points,
            width,
            faded: false,
        });
    }

    /// Caret positions recorded by [`MathLayout::edit_row`], resolved to cursors.
    pub fn caret_spots(&self, keys: &[Cursor]) -> Vec<CaretSpot> {
        self.prims
            .iter()
            .filter_map(|p| match p {
                Prim::Anchor {
                    key,
                    at,
                    ascent,
                    descent,
                } => Some(CaretSpot {
                    cursor: keys[*key].clone(),
                    at: *at,
                    ascent: *ascent,
                    descent: *descent,
                }),
                _ => None,
            })
            .collect()
    }

    /// Draw everything grey: the result of a region still being typed, so it
    /// is not mistaken for typed input.
    fn fade(mut self) -> Self {
        for p in &mut self.prims {
            if let Prim::Text { faded, .. } | Prim::Path { faded, .. } = p {
                *faded = true;
            }
        }
        self
    }

    fn strip_anchors(mut self) -> Self {
        self.prims.retain(|p| !matches!(p, Prim::Anchor { .. }));
        self
    }

    /// Paint with the left end of the baseline at `origin`.
    pub fn paint(&self, painter: &Painter, origin: Pos2, color: Color32) {
        for p in &self.prims {
            match p {
                Prim::Text {
                    offset,
                    galley,
                    faded: false,
                } => painter.galley(origin + *offset, galley.clone(), color),
                Prim::Text {
                    offset,
                    galley,
                    faded: true,
                } => {
                    let grey = faded_color(painter);
                    painter.add(
                        eframe::egui::epaint::TextShape::new(
                            origin + *offset,
                            galley.clone(),
                            grey,
                        )
                        .with_override_text_color(grey),
                    );
                }
                Prim::Path {
                    points,
                    width,
                    faded,
                } => {
                    let pts: Vec<Pos2> = points.iter().map(|p| origin + *p).collect();
                    let c = if *faded { faded_color(painter) } else { color };
                    painter.add(Shape::line(pts, Stroke::new(*width, c)));
                }
                Prim::Anchor { .. } => {}
            }
        }
    }
}

/// Grey of a result that is not confirmed yet.
fn faded_color(painter: &Painter) -> Color32 {
    let v = &painter.ctx().global_style().visuals;
    v.weak_text_color().gamma_multiply(0.85)
}

fn script(size: f32) -> f32 {
    (size * SCRIPT_SCALE).max(MIN_SIZE)
}

fn line_width(size: f32) -> f32 {
    (size * 0.06).max(1.0)
}

/// The middle of `∑` and `∏` above their baseline, in font sizes.
const SIGN_MIDDLE: f32 = 0.25;

/// Height of the fraction bar / middle of `+` above the baseline.
fn axis(size: f32) -> f32 {
    size * 0.3
}

/// `5 m`: a number with its unit.
fn is_quantity(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Binary { op: BinOp::Mul, lhs, rhs }
        if matches!(lhs.kind, ExprKind::Num(_)) && matches!(rhs.kind, ExprKind::Unary { op: UnOp::Unit, .. }))
}

/// Precedence in 2-D: a fraction is visually grouped, so it counts as atomic,
/// and so is a quantity (`5 m`) inside a product.
#[allow(dead_code)]
fn prec(e: &Expr) -> u8 {
    if is_quantity(e) {
        return 100;
    }
    match &e.kind {
        ExprKind::Num(_)
        | ExprKind::Imag(_)
        | ExprKind::Text(_)
        | ExprKind::Var(_)
        | ExprKind::Call { .. }
        | ExprKind::Matrix { .. }
        | ExprKind::Index { .. } => 100,
        ExprKind::Assign { .. } => 0,
        ExprKind::Binary { op: BinOp::Div, .. } => 100,
        ExprKind::Unary { op: UnOp::Neg, .. } => 7,
        ExprKind::Unary {
            op: UnOp::Factorial,
            ..
        } => 11,
        ExprKind::Unary {
            op: UnOp::Unit,
            expr,
        } => prec(expr),
        ExprKind::Binary { op, .. } => op.precedence(),
    }
}

#[allow(dead_code)]
fn op_symbol(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "−",
        BinOp::Mul => "·",
        BinOp::Div => "/",
        BinOp::Pow => "^",
        BinOp::Eq => "==",
        BinOp::Ne => "≠",
        BinOp::Lt => "<",
        BinOp::Le => "≤",
        BinOp::Gt => ">",
        BinOp::Ge => "≥",
        BinOp::Range => "..",
        BinOp::And => "and",
    }
}

/// A computed result to show after `=`: the formatted value (or matrix cells)
/// and the automatic unit, used when no unit was typed after the `=`.
#[derive(Clone, Copy)]
pub struct ResultView<'a> {
    /// `expr →`: the simplified expression (then `display` is unused)
    pub symbolic: Option<&'a Expr>,
    pub display: &'a str,
    pub cells: Option<&'a [Vec<String>]>,
    pub unit: Option<&'a str>,
    /// The answer of a check: drawn green (passed) or red.
    pub check: Option<bool>,
}

pub struct MathLayout<'a> {
    painter: &'a Painter,
    /// The region is being typed: its result is drawn grey until it is finished.
    pub pending: std::cell::Cell<bool>,
    /// Laying out a unit on its own (the automatic result unit): unit names are upright.
    unit_only: std::cell::Cell<bool>,
    /// Laying out the denominator of a fraction whose numerator ends in a unit
    /// ("kg/m^3"): a unit name may start the row.
    denominator_of_unit: std::cell::Cell<bool>,
    /// Unit names that a variable hides in the region being laid out (`m := 4`
    /// above it): those are plain names there, not units.
    hidden_units: std::cell::RefCell<std::collections::HashSet<String>>,
    /// Units the worksheet defined above the region being laid out
    /// (`unit tonf := 9.80665 kN`).
    user_units: std::cell::RefCell<std::collections::HashSet<String>>,
}

impl<'a> MathLayout<'a> {
    pub fn new(painter: &'a Painter) -> Self {
        Self {
            painter,
            pending: std::cell::Cell::new(false),
            unit_only: std::cell::Cell::new(false),
            denominator_of_unit: std::cell::Cell::new(false),
            hidden_units: Default::default(),
            user_units: Default::default(),
        }
    }

    /// Units defined by the worksheet above the next region laid out.
    pub fn set_user_units(&self, names: &std::collections::HashSet<String>) {
        self.user_units.replace(names.clone());
    }

    /// Unit names hidden by variables defined above the next region laid out.
    pub fn set_hidden_units(&self, names: &std::collections::HashSet<String>) {
        self.hidden_units.replace(names.clone());
    }

    // ── Leaves ───────────────────────────────────────────────────────

    pub fn text(&self, s: &str, size: f32, italic: bool) -> MathBox {
        self.styled_text(
            s,
            size,
            italic,
            Color32::PLACEHOLDER,
            crate::fonts::math_family(),
        )
    }

    /// Ordinary prose (text regions) in the interface font, not the math font.
    pub fn plain_text(&self, s: &str, size: f32) -> MathBox {
        self.styled_text(
            s,
            size,
            false,
            Color32::PLACEHOLDER,
            eframe::egui::FontFamily::Proportional,
        )
    }

    /// Math text in a fixed colour (the blue result `=` in natural view).
    pub fn colored_text(&self, s: &str, size: f32, color: Color32) -> MathBox {
        self.styled_text(s, size, false, color, crate::fonts::math_family())
    }

    fn styled_text(
        &self,
        s: &str,
        size: f32,
        italic: bool,
        color: Color32,
        family: eframe::egui::FontFamily,
    ) -> MathBox {
        let real_italic = italic && MATH_ITALIC.load(Ordering::Relaxed);
        let shown: String = if real_italic {
            s.chars().map(math_italic).collect()
        } else {
            s.to_string()
        };
        let mut job = LayoutJob::default();
        job.append(
            &shown,
            0.0,
            TextFormat {
                font_id: FontId::new(size, family),
                color,
                italics: italic && !real_italic,
                ..Default::default()
            },
        );
        let galley = self.painter.layout_job(job);
        let h = galley.size().y;
        let ascent = galley
            .rows
            .first()
            .and_then(|r| r.row.glyphs.first().map(|g| r.pos.y + g.pos.y))
            .unwrap_or(h * 0.8);
        MathBox {
            width: galley.size().x,
            ascent,
            descent: h - ascent,
            after_eq: None,
            prims: vec![Prim::Text {
                offset: vec2(0.0, -ascent),
                galley,
                faded: false,
            }],
        }
    }

    /// Binary operator with spacing around it.
    fn op(&self, s: &str, size: f32, space: f32) -> MathBox {
        let mut b = MathBox::space(size * space);
        b.append(self.text(s, size, false), 0.0);
        b.append(MathBox::space(size * space), 0.0);
        b
    }

    fn row(parts: impl IntoIterator<Item = MathBox>) -> MathBox {
        let mut b = MathBox::default();
        for p in parts {
            b.append(p, 0.0);
        }
        b
    }

    /// `F_max` → F with subscript "max". Latin names are italic, Greek upright.
    #[allow(dead_code)]
    fn name(&self, name: &str, size: f32) -> MathBox {
        let (base, sub) = match name.split_once('_') {
            Some((b, s)) if !b.is_empty() && !s.is_empty() => (b, Some(s)),
            _ => (name, None),
        };
        let italic = base.chars().next().is_some_and(|c| c.is_ascii_alphabetic());
        let base_box = self.text(base, size, italic);
        match sub {
            Some(s) => self.subscript(base_box, self.text(s, script(size), false), size),
            None => base_box,
        }
    }

    // ── Statements (AST renderer; used again for symbolic results in M6) ──

    #[allow(dead_code)]
    /// A whole region: `x := …`, `f(x) := …` or `expr = result`.
    pub fn statement(&self, stmt: &Stmt, result: Option<&str>) -> MathBox {
        let s = BASE_SIZE;
        match stmt {
            Stmt::Assign { name, expr } => Self::row([
                self.name(name, s),
                self.op(":=", s, 0.3),
                self.expr(expr, s),
            ]),
            Stmt::FnDef { name, params, body } => {
                let mut args = MathBox::default();
                for (i, p) in params.iter().enumerate() {
                    if i > 0 {
                        args.append(self.text(", ", s, false), 0.0);
                    }
                    args.append(self.name(p, s), 0.0);
                }
                Self::row([
                    self.text(name, s, false),
                    self.parens(args, s),
                    self.op(":=", s, 0.3),
                    self.expr(body, s),
                ])
            }
            Stmt::Symbolic { expr } => Self::row([self.expr(expr, s), self.op("→", s, 0.25)]),
            Stmt::Given => self.text("given", s, false),
            Stmt::Include { file, .. } => self.text(&format!("include \"{file}\""), s, false),
            Stmt::UnitDef { name, expr } => Self::row([
                self.text("unit ", s, false),
                self.text(name, s, false),
                self.op(":=", s, 0.3),
                self.expr(expr, s),
            ]),
            Stmt::Eval { expr, .. } => {
                let mut b = self.expr(expr, s);
                b.append(self.op("=", s, 0.25), 0.0);
                if let Some(r) = result {
                    b.append(self.number_text(r, s), 0.0);
                }
                b
            }
        }
    }

    /// Formats `1.2e-5` as 1.2·10⁻⁵ with a real superscript.
    pub fn number_text(&self, s: &str, size: f32) -> MathBox {
        match s.split_once('e') {
            Some((mant, exp)) if !exp.is_empty() => {
                let mut b = Self::row([self.text(mant, size, false), self.op("·", size, 0.08)]);
                let ten = self.text("10", size, false);
                let exp_box = self.text(&exp.replace('-', "−"), script(size), false);
                b.append(self.superscript(ten, exp_box, size), 0.0);
                b
            }
            _ => self.text(&s.replace('-', "−"), size, false),
        }
    }

    // ── Expressions ──────────────────────────────────────────────────

    #[allow(dead_code)]
    pub fn expr(&self, e: &Expr, size: f32) -> MathBox {
        if let Some((sign, [term, index, from, to])) = e.big_operator() {
            let small = script(size);
            let under = Self::row([
                self.expr(index, small),
                self.op("=", small, 0.12),
                self.expr(from, small),
            ]);
            let term = self.wrapped(term, term.is_open_term(), size);
            return self.big(sign, under, self.expr(to, small), term, size);
        }
        match &e.kind {
            ExprKind::Num(v) => self.text(&format!("{v}"), size, false),
            ExprKind::Imag(v) => self.text(&format!("{v}i"), size, false),
            ExprKind::Text(t) => self.text(&format!("“{t}”"), size, false),
            ExprKind::Var(name) => self.name(name, size),
            ExprKind::Matrix { rows, cols, items } => {
                let cells = items.iter().map(|it| self.expr(it, size)).collect();
                self.matrix(cells, *rows, *cols, size)
            }
            ExprKind::Index { target, indices } => {
                let mut list = MathBox::default();
                for (i, a) in indices.iter().enumerate() {
                    if i > 0 {
                        list.append(self.text(",", script(size), false), 0.0);
                    }
                    list.append(self.expr(a, script(size)), 0.0);
                }
                let open = prec(target) < 100 || target.ends_in_big_operator();
                self.subscript(self.wrapped(target, open, size), list, size)
            }
            ExprKind::Assign { target, value } => Self::row([
                self.expr(target, size),
                self.op(":=", size, 0.25),
                self.expr(value, size),
            ]),
            ExprKind::Unary {
                op: UnOp::Neg,
                expr,
            } => {
                // −2·x and −a/b need no parentheses
                let inner = self.wrapped(expr, prec(expr) < 5, size);
                Self::row([self.text("−", size, false), inner])
            }
            ExprKind::Unary {
                op: UnOp::Factorial,
                expr,
            } => {
                let open = prec(expr) < 100 || expr.ends_in_big_operator();
                let inner = self.wrapped(expr, open, size);
                Self::row([inner, self.text("!", size, false)])
            }
            // units upright and coloured, as typed: `kN*m`
            ExprKind::Unary {
                op: UnOp::Unit,
                expr,
            } => Self::row([
                MathBox::space(size * 0.15),
                self.unit_text(&expr.to_string(), size),
            ]),
            // a quantity, `5 m`: the number and its unit, no "·" between
            ExprKind::Binary {
                op: BinOp::Mul,
                lhs,
                rhs,
            } if is_quantity(e) => Self::row([self.expr(lhs, size), self.expr(rhs, size)]),
            ExprKind::Binary {
                op: BinOp::Div,
                lhs,
                rhs,
            } => self.fraction(self.expr(lhs, size), self.expr(rhs, size), size),
            ExprKind::Binary {
                op: BinOp::Pow,
                lhs,
                rhs,
            } => {
                // A fraction as a base needs parentheses: (a/b)^2.
                let paren = prec(lhs) <= 9
                    || is_quantity(lhs)
                    || lhs.ends_in_big_operator()
                    || matches!(lhs.kind, ExprKind::Binary { op: BinOp::Div, .. });
                let base = self.wrapped(lhs, paren, size);
                let exp = self.expr(rhs, script(size));
                self.superscript(base, exp, size)
            }
            ExprKind::Binary { op, lhs, rhs } => {
                // a chain, `a < b < c`: the middle is written once
                let (lhs, op, rhs, chained) = match e.chain_link() {
                    Some((first, op, last)) => (first, op, last, true),
                    None => (&**lhs, *op, &**rhs, false),
                };
                let l = if op == BinOp::Mul && lhs.ends_in_big_operator() {
                    self.closed(lhs, size)
                } else {
                    self.wrapped(lhs, !chained && op.wraps_left(prec(lhs)), size)
                };
                let r = self.wrapped(rhs, prec(rhs) <= op.precedence(), size);
                let space = if op == BinOp::Mul { 0.08 } else { 0.22 };
                Self::row([l, self.op(op_symbol(op), size, space), r])
            }
            ExprKind::Call { name, args } => match (name.as_str(), args.as_slice()) {
                ("sqrt", [x]) => self.radical(self.expr(x, size), None, size),
                ("root", [x, n]) => {
                    self.radical(self.expr(x, size), Some(self.expr(n, script(size))), size)
                }
                ("abs", [x]) => self.bars(self.expr(x, size), size),
                ("exp", [x]) => self.superscript(
                    self.text("e", size, false),
                    self.expr(x, script(size)),
                    size,
                ),
                _ => {
                    let mut list = MathBox::default();
                    for (i, a) in args.iter().enumerate() {
                        if i > 0 {
                            list.append(self.text(", ", size, false), 0.0);
                        }
                        list.append(self.expr(a, size), 0.0);
                    }
                    let name_box = match name.split_once('_') {
                        Some(_) => self.name(name, size),
                        None => self.text(name, size, false),
                    };
                    Self::row([name_box, self.parens(list, size)])
                }
            },
        }
    }

    #[allow(dead_code)]
    /// `e` as the left side of a product: a Σ or Π at its end is in brackets, so
    /// that its term ends there.
    fn closed(&self, e: &Expr, size: f32) -> MathBox {
        match &e.kind {
            ExprKind::Binary {
                op: BinOp::Mul,
                lhs,
                rhs,
            } if rhs.ends_in_big_operator() => {
                let l = if lhs.ends_in_big_operator() {
                    self.closed(lhs, size)
                } else {
                    self.wrapped(lhs, BinOp::Mul.wraps_left(prec(lhs)), size)
                };
                Self::row([l, self.op("·", size, 0.08), self.closed(rhs, size)])
            }
            _ => self.wrapped(e, true, size),
        }
    }

    fn wrapped(&self, e: &Expr, parens: bool, size: f32) -> MathBox {
        let b = self.expr(e, size);
        if parens { self.parens(b, size) } else { b }
    }

    // ── Constructions ────────────────────────────────────────────────

    pub fn parens(&self, inner: MathBox, size: f32) -> MathBox {
        let top = -(inner.ascent.max(size * 0.72)) - 1.0;
        let bottom = inner.descent.max(size * 0.22) + 1.0;
        let h = bottom - top;
        let bow = (h * 0.13).clamp(size * 0.2, size * 0.4);
        let pad = size * 0.08;
        let lw = line_width(size);
        let curve = |x_end: f32, x_mid: f32| -> Vec<Vec2> {
            // Quadratic Bézier (x_end, top) → (x_mid, middle) → (x_end, bottom), sampled.
            (0..=12)
                .map(|i| {
                    let t = i as f32 / 12.0;
                    let x = (1.0 - t).powi(2) * x_end + 2.0 * t * (1.0 - t) * x_mid + t * t * x_end;
                    let y = top + h * t;
                    vec2(x, y)
                })
                .collect()
        };
        let mut b = MathBox {
            width: 0.0,
            ascent: -top,
            descent: bottom,
            after_eq: None,
            prims: Vec::new(),
        };
        b.path(curve(pad + bow, pad - bow * 0.15), lw);
        let x0 = 2.0 * pad + bow;
        let w = inner.width;
        b.place(inner.clone(), vec2(x0, 0.0));
        let xr = x0 + w + pad;
        b.path(curve(xr, xr + bow * 1.15), lw);
        b.width = xr + bow + pad;
        b.ascent = b.ascent.max(inner.ascent);
        b.descent = b.descent.max(inner.descent);
        b
    }

    /// A Σ or Π with `under` and `over` it, and the term at its right.
    pub fn big(
        &self,
        sign: char,
        under: MathBox,
        over: MathBox,
        term: MathBox,
        size: f32,
    ) -> MathBox {
        let (glyph_size, gap) = (size * 1.5, size * 0.1);
        let glyph = self.text(&sign.to_string(), glyph_size, false);
        // the sign itself, without the room of its font line, around the axis
        let half = glyph_size * 0.5;
        let middle = -axis(size);
        let w = glyph.width.max(under.width).max(over.width);
        let top = middle - half - gap - over.descent;
        let low = middle + half + gap + under.ascent;
        let mut b = MathBox {
            width: w + size * 0.12,
            ascent: -top + over.ascent,
            descent: low + under.descent,
            after_eq: None,
            prims: Vec::new(),
        };
        let at = |m: &MathBox, y: f32| vec2((w - m.width) / 2.0, y);
        let place = at(&glyph, middle + glyph_size * SIGN_MIDDLE);
        b.place(glyph, place);
        let place = at(&over, top);
        b.place(over, place);
        let place = at(&under, low);
        b.place(under, place);
        b.append(term, 0.0);
        b
    }

    fn bars(&self, inner: MathBox, size: f32) -> MathBox {
        let top = -(inner.ascent.max(size * 0.72));
        let bottom = inner.descent.max(size * 0.2);
        let pad = size * 0.12;
        let lw = line_width(size);
        let mut b = MathBox {
            width: 0.0,
            ascent: -top,
            descent: bottom,
            after_eq: None,
            prims: Vec::new(),
        };
        b.path(vec![vec2(pad, top), vec2(pad, bottom)], lw);
        let w = inner.width;
        b.place(inner, vec2(2.0 * pad, 0.0));
        let xr = 3.0 * pad + w;
        b.path(vec![vec2(xr, top), vec2(xr, bottom)], lw);
        b.width = xr + pad;
        b
    }

    pub fn fraction(&self, num: MathBox, den: MathBox, size: f32) -> MathBox {
        let a = axis(size);
        let gap = size * 0.14;
        let pad = size * 0.12;
        let w = num.width.max(den.width) + 2.0 * pad;
        let num_base = -a - gap - num.descent;
        let den_base = -a + gap + den.ascent;
        let side = size * 0.1;
        let mut b = MathBox {
            width: w + 2.0 * side,
            ascent: a + gap + num.descent + num.ascent,
            descent: den_base + den.descent,
            after_eq: None,
            prims: Vec::new(),
        };
        let (nw, dw) = (num.width, den.width);
        b.place(num, vec2(side + (w - nw) / 2.0, num_base));
        b.place(den, vec2(side + (w - dw) / 2.0, den_base));
        b.path(vec![vec2(side, -a), vec2(side + w, -a)], line_width(size));
        b
    }

    /// Cells laid out in a grid (row-major) between square brackets, centred on the math axis.
    pub fn matrix(&self, cells: Vec<MathBox>, rows: usize, cols: usize, size: f32) -> MathBox {
        let (col_gap, row_gap) = (size * 0.75, size * 0.22);
        let col_w: Vec<f32> = (0..cols)
            .map(|c| {
                (0..rows)
                    .map(|r| cells[r * cols + c].width)
                    .fold(0.0, f32::max)
            })
            .collect();
        let asc: Vec<f32> = (0..rows)
            .map(|r| {
                (0..cols)
                    .map(|c| cells[r * cols + c].ascent)
                    .fold(size * 0.7, f32::max)
            })
            .collect();
        let desc: Vec<f32> = (0..rows)
            .map(|r| {
                (0..cols)
                    .map(|c| cells[r * cols + c].descent)
                    .fold(size * 0.2, f32::max)
            })
            .collect();
        let height: f32 =
            asc.iter().zip(&desc).map(|(a, d)| a + d).sum::<f32>() + row_gap * (rows - 1) as f32;
        let top = -axis(size) - height / 2.0;
        let (pad, arm, lw) = (size * 0.12, size * 0.22, line_width(size));
        let inner_x = pad + arm + size * 0.12;
        let inner_w: f32 = col_w.iter().sum::<f32>() + col_gap * (cols - 1) as f32;
        let mut b = MathBox {
            width: 0.0,
            ascent: -top + 2.0,
            descent: top + height + 2.0,
            after_eq: None,
            prims: Vec::new(),
        };
        let mut y = top;
        let mut cells = cells.into_iter();
        for r in 0..rows {
            let base = y + asc[r];
            let mut x = inner_x;
            for w in &col_w {
                let cell = cells.next().expect("rows*cols cells");
                let cw = cell.width;
                b.place(cell, vec2(x + (w - cw) / 2.0, base));
                x += w + col_gap;
            }
            y = base + desc[r] + row_gap;
        }
        let (y0, y1) = (top - 2.0, top + height + 2.0);
        let xr = inner_x + inner_w + size * 0.12;
        b.path(
            vec![
                vec2(pad + arm, y0),
                vec2(pad, y0),
                vec2(pad, y1),
                vec2(pad + arm, y1),
            ],
            lw,
        );
        b.path(
            vec![
                vec2(xr, y0),
                vec2(xr + arm, y0),
                vec2(xr + arm, y1),
                vec2(xr, y1),
            ],
            lw,
        );
        b.width = xr + arm + pad;
        b
    }

    /// A formatted result value: `15`, `1.2e-5`, `3 + 4i`, `2 m` (units upright).
    pub fn value_text(&self, s: &str, size: f32) -> MathBox {
        let mut b = MathBox::default();
        for (k, tok) in s.split(' ').enumerate() {
            let (tok, close) = match tok.strip_suffix(')') {
                Some(t) => (t, true),
                None => (tok, false),
            };
            let tok = match tok.strip_prefix('(') {
                Some(t) => {
                    b.append(self.text("(", size, false), 0.0);
                    t
                }
                None => tok,
            };
            match tok {
                "+" | "-" => b.append(self.op(if tok == "-" { "−" } else { "+" }, size, 0.2), 0.0),
                "" => {}
                _ if tok.starts_with(|c: char| c.is_ascii_digit() || c == '-') || tok == "i" => {
                    let (num, imag) = match tok.strip_suffix('i') {
                        Some(n) => (n, true),
                        None => (tok, false),
                    };
                    match num {
                        "" => {}
                        "-" => b.append(self.text("−", size, false), 0.0),
                        _ => b.append(self.number_text(num, size), 0.0),
                    }
                    if imag {
                        b.append(self.text("i", size, false), 0.0);
                    }
                }
                unit => {
                    if k > 0 {
                        b.append(MathBox::space(size * 0.15), 0.0);
                    }
                    b.append(self.unit_text(unit, size), 0.0);
                }
            }
            if close {
                b.append(self.text(")", size, false), 0.0);
            }
        }
        b
    }

    /// A unit such as `kN*m` or `kg/m^3`, upright, without caret anchors.
    pub fn unit_text(&self, unit: &str, size: f32) -> MathBox {
        let row = crate::editor::from_text(unit);
        self.unit_only.set(true);
        let b = self
            .edit_row(&row, size, &mut Vec::new(), &mut Vec::new())
            .strip_anchors();
        self.unit_only.set(false);
        b
    }

    /// A result: a matrix of cells, or a single value.
    pub fn result_box(&self, display: &str, cells: Option<&[Vec<String>]>, size: f32) -> MathBox {
        match cells {
            Some(rows) if !rows.is_empty() => {
                let cols = rows[0].len();
                let boxes = rows
                    .iter()
                    .flatten()
                    .map(|c| self.value_text(c, size))
                    .collect();
                self.matrix(boxes, rows.len(), cols, size)
            }
            _ => self.value_text(display, size),
        }
    }

    /// A result as shown: a check in its colour, else the number or matrix.
    fn answer_box(&self, view: &ResultView<'_>, size: f32) -> MathBox {
        match view.check {
            Some(ok) => self.colored_text(view.display, size, crate::palette::verdict(ok)),
            None => self.result_box(view.display, view.cells, size),
        }
    }

    /// An answer alone, with its unit (a cell of a table).
    pub fn answer(&self, view: &ResultView<'_>, size: f32) -> MathBox {
        let mut b = self.answer_box(view, size);
        if let Some(u) = view.unit {
            b.append(MathBox::space(size * 0.18), 0.0);
            b.append(self.unit_text(u, size), 0.0);
        }
        b
    }

    pub fn superscript(&self, mut base: MathBox, exp: MathBox, size: f32) -> MathBox {
        let raise = (base.ascent - exp.ascent * 0.45).max(size * 0.42);
        base.append(MathBox::space(size * 0.04), 0.0);
        base.append(exp, -raise);
        base
    }

    fn subscript(&self, mut base: MathBox, sub: MathBox, size: f32) -> MathBox {
        base.append(sub, size * 0.24);
        base
    }

    pub fn radical(&self, inner: MathBox, index: Option<MathBox>, size: f32) -> MathBox {
        let gap = size * 0.12;
        let top = -(inner.ascent.max(size * 0.72) + gap);
        let bottom = inner.descent.max(size * 0.2);
        let h = bottom - top;
        let lw = line_width(size);
        let (x_tick, x_low, x_top) = (size * 0.22, size * 0.42, size * 0.72);
        // Room on the left for the index (∛ etc.).
        let shift = index
            .as_ref()
            .map_or(0.0, |i| (i.width - x_low * 0.8).max(0.0));
        let inner_x = shift + x_top + gap;
        let end_x = inner_x + inner.width + gap;
        let mut b = MathBox {
            width: end_x + size * 0.08,
            ascent: -top + lw,
            descent: bottom,
            after_eq: None,
            prims: Vec::new(),
        };
        b.path(
            vec![
                vec2(shift, bottom - h * 0.42),
                vec2(shift + x_tick, bottom - h * 0.5),
                vec2(shift + x_low, bottom),
                vec2(shift + x_top, top),
                vec2(end_x, top),
            ],
            lw,
        );
        if let Some(idx) = index {
            let base_y = bottom - h * 0.52 - idx.descent - 1.0;
            b.ascent = b.ascent.max(-(base_y - idx.ascent));
            b.place(idx, vec2(0.0, base_y));
        }
        b.place(inner, vec2(inner_x, 0.0));
        b
    }

    // ── Editable rows (structured editor and display) ─────────────────

    /// A whole math region: the row plus, when there is a result, the number
    /// placed right after the `=` and before the unit:
    /// `M = 15 kN·m`. The unit part stays editable; with no unit typed the
    /// automatic SI unit is shown.
    pub fn region(
        &self,
        row: &Row,
        result: Option<ResultView<'_>>,
        size: f32,
        keys: &mut Vec<Cursor>,
    ) -> MathBox {
        let Some(view) = result else {
            return self.edit_row(row, size, &mut Vec::new(), keys);
        };
        let path = &mut Vec::new();
        // what the engine adds (not typed) is grey while the region is being typed
        let shown = |b: MathBox| if self.pending.get() { b.fade() } else { b };
        if let Some(e) = view.symbolic {
            let mut b = self.edit_row(row, size, path, keys);
            if !matches!(row.last(), Some(Node::Char('→'))) {
                b.append(shown(self.op("→", size, 0.25)), 0.0);
            }
            b.append(shown(self.expr(e, size)), 0.0);
            return b;
        }
        let auto_unit_box = |b: &mut MathBox| {
            if let Some(u) = view.unit {
                b.append(MathBox::space(size * 0.18), 0.0);
                b.append(shown(self.unit_text(u, size)), 0.0);
            }
        };
        match display_eq(row) {
            Some(k) => {
                let mut b = self.edit_range(row, 0, k + 1, size, path, keys);
                b.after_eq = Some(b.width);
                b.append(MathBox::space(size * 0.05), 0.0);
                b.append(shown(self.answer_box(&view, size)), 0.0);
                if k + 1 < row.len() {
                    b.append(MathBox::space(size * 0.18), 0.0);
                    let unit = self.edit_range(row, k + 1, row.len(), size, path, keys);
                    b.append(unit, 0.0);
                } else {
                    let x = b.width + size * 0.1;
                    self.anchor(&mut b, path, k + 1, size, keys, x);
                    auto_unit_box(&mut b);
                }
                b
            }
            None => {
                let mut b = self.edit_row(row, size, path, keys);
                if natural() {
                    b.append(MathBox::space(size * 0.25), 0.0);
                    b.append(
                        self.colored_text("=", size, crate::palette::result_eq()),
                        0.0,
                    );
                    b.append(MathBox::space(size * 0.25), 0.0);
                } else {
                    b.append(shown(self.op("=", size, 0.25)), 0.0);
                }
                b.after_eq = Some(b.width);
                b.append(shown(self.answer_box(&view, size)), 0.0);
                auto_unit_box(&mut b);
                b
            }
        }
    }

    /// Formula – Substitution – Answer, one line under the other, the `=` of
    /// each line under the first relation: the `:=` of a definition, or the
    /// `=` after a shown expression (which keeps the substitution beside it).
    pub fn fsa(
        &self,
        row: &Row,
        subst: &Expr,
        answer: ResultView<'_>,
        size: f32,
        keys: &mut Vec<Cursor>,
    ) -> MathBox {
        let path = &mut Vec::new();
        let ch = |i: usize| match row.get(i) {
            Some(Node::Char(c)) => Some(*c),
            _ => None,
        };
        let end = display_eq(row).unwrap_or(row.len());
        let assign = (0..end).find(|&i| ch(i) == Some(':') && ch(i + 1) == Some('='));
        let formula = self.edit_range(row, 0, end, size, path, keys);
        let eq_line = |x: f32, b: MathBox| {
            let mut l = MathBox::space(x);
            l.append(self.op("=", size, 0.25), 0.0);
            l.append(b, 0.0);
            l
        };
        let answer_box = self.answer(&answer, size);
        let lines = match assign {
            Some(j) => {
                let x = self
                    .edit_range(row, 0, j, size, &mut Vec::new(), &mut Vec::new())
                    .width;
                vec![
                    formula,
                    eq_line(x, self.expr(subst, size)),
                    eq_line(x, answer_box),
                ]
            }
            None => {
                let x = formula.width;
                let mut first = formula;
                first.append(self.op("=", size, 0.25), 0.0);
                first.after_eq = Some(first.width);
                first.append(self.expr(subst, size), 0.0);
                vec![first, eq_line(x, answer_box)]
            }
        };
        let mut it = lines.into_iter();
        let mut out = it.next().unwrap_or_default();
        for l in it {
            let y = out.descent + size * 0.35 + l.ascent;
            out.width = out.width.max(l.width);
            let d = l.descent;
            out.place(l, vec2(0.0, y));
            out.descent = y + d;
        }
        out
    }

    /// Lay out an editor row. Every gap between nodes records a caret anchor;
    /// `keys[i]` is the cursor for anchor `i`.
    pub fn edit_row(
        &self,
        row: &Row,
        size: f32,
        path: &mut Vec<(usize, usize)>,
        keys: &mut Vec<Cursor>,
    ) -> MathBox {
        if row.is_empty() {
            // Empty slot: a small placeholder box you can click into.
            let (w, h) = (size * 0.5, size * 0.66);
            let mut b = MathBox {
                width: w + size * 0.16,
                ascent: h,
                descent: size * 0.06,
                after_eq: None,
                prims: Vec::new(),
            };
            let (x0, x1, y0, y1) = (size * 0.08, size * 0.08 + w, -h, 0.0);
            b.path(
                vec![
                    vec2(x0, y0),
                    vec2(x1, y0),
                    vec2(x1, y1),
                    vec2(x0, y1),
                    vec2(x0, y0),
                ],
                0.8,
            );
            self.anchor(&mut b, path, 0, size, keys, size * 0.08);
            return b;
        }
        self.edit_range(row, 0, row.len(), size, path, keys)
    }

    fn anchor(
        &self,
        b: &mut MathBox,
        path: &[(usize, usize)],
        idx: usize,
        size: f32,
        keys: &mut Vec<Cursor>,
        x: f32,
    ) {
        keys.push(Cursor {
            path: path.to_vec(),
            idx,
        });
        b.prims.push(Prim::Anchor {
            key: keys.len() - 1,
            at: vec2(x, 0.0),
            ascent: size * 0.8,
            descent: size * 0.22,
        });
    }

    /// Lay out nodes `start..end` of `row`, with anchors for gaps `start..=end`.
    fn edit_range(
        &self,
        row: &Row,
        start: usize,
        end: usize,
        size: f32,
        path: &mut Vec<(usize, usize)>,
        keys: &mut Vec<Cursor>,
    ) -> MathBox {
        let mut b = MathBox::default();
        let mut last_ascent = size * 0.72;
        let mut i = start;
        // right after a name's subscript the caret stays small and low: typing
        // goes on in the subscript (its own, smaller anchor is already there)
        let mut after_sub = false;
        while i < end {
            let x = b.width;
            if !std::mem::take(&mut after_sub) {
                self.anchor(&mut b, path, i, size, keys, x);
            }
            let piece = match &row[i] {
                // a file name in quotes: every character as typed
                Node::Char(c) if *c != '"' && in_quotes(row, i) => {
                    self.text(&c.to_string(), size, false)
                }
                Node::Char('(') if matching_close(&row[..end], i).is_some() => {
                    let close = matching_close(&row[..end], i).unwrap();
                    let inner = self.edit_range(row, i + 1, close, size, path, keys);
                    i = close;
                    self.parens(inner, size)
                }
                Node::Char('_') => {
                    // Subscript part of a name: x_max
                    let mut k = i + 1;
                    while k < end
                        && matches!(row[k], Node::Char(c) if is_operand_char(c) && c != '_')
                    {
                        k += 1;
                    }
                    let sub = self.edit_range(row, i + 1, k, script(size), path, keys);
                    let mut holder = MathBox::default();
                    holder.append(sub, size * 0.24);
                    i = k - 1;
                    after_sub = true;
                    holder
                }
                Node::Char(c) => {
                    let c = *c;
                    let next = row.get(i + 1).and_then(|n| {
                        if let Node::Char(c) = n {
                            Some(*c)
                        } else {
                            None
                        }
                    });
                    // a structure before (x², a fraction, a matrix) ends an operand like ')'
                    let prev = match i.checked_sub(1).map(|k| &row[k]) {
                        Some(Node::Char(p)) => Some(*p),
                        Some(_) => Some(')'),
                        None => None,
                    };
                    let glyph = self.edit_char(row, i, c, prev, next, size);
                    if c.is_alphabetic() && i > 0 && matches!(row[i - 1], Node::Matrix { .. }) {
                        // "[1; 2] m": thin space before the unit
                        let mut b = MathBox::space(size * 0.15);
                        b.append(glyph, 0.0);
                        b
                    } else {
                        glyph
                    }
                }
                Node::Sup(e) => {
                    path.push((i, 0));
                    let exp = self.edit_row(e, script(size), path, keys);
                    path.pop();
                    let raise = (last_ascent - exp.ascent * 0.45).max(size * 0.42);
                    let mut holder = MathBox::space(size * 0.04);
                    holder.append(exp, -raise);
                    holder
                }
                Node::Frac(n, d) => {
                    path.push((i, 0));
                    let nb = self.edit_row(n, size, path, keys);
                    path.pop();
                    path.push((i, 1));
                    let unit_over = !n.is_empty() && self.in_unit(n, n.len() - 1);
                    let was = self.denominator_of_unit.replace(unit_over);
                    let db = self.edit_row(d, size, path, keys);
                    self.denominator_of_unit.set(was);
                    path.pop();
                    self.fraction(nb, db, size)
                }
                Node::Sqrt(x) => {
                    path.push((i, 0));
                    let xb = self.edit_row(x, size, path, keys);
                    path.pop();
                    self.radical(xb, None, size)
                }
                Node::Root(idx, x) => {
                    path.push((i, 0));
                    let ib = self.edit_row(idx, script(size), path, keys);
                    path.pop();
                    path.push((i, 1));
                    let xb = self.edit_row(x, size, path, keys);
                    path.pop();
                    self.radical(xb, Some(ib), size)
                }
                Node::Abs(x) => {
                    path.push((i, 0));
                    let xb = self.edit_row(x, size, path, keys);
                    path.pop();
                    self.bars(xb, size)
                }
                Node::Index(x) => {
                    path.push((i, 0));
                    let xb = self.edit_row(x, script(size), path, keys);
                    path.pop();
                    let mut holder = MathBox::space(size * 0.03);
                    holder.append(xb, size * 0.24);
                    holder
                }
                Node::Big(sign, parts) => {
                    let small = script(size);
                    let mut part = |s: usize, size: f32| {
                        path.push((i, s));
                        let b = self.edit_row(&parts[s], size, path, keys);
                        path.pop();
                        b
                    };
                    let index = part(0, small);
                    let from = part(FROM, small);
                    let over = part(TO, small);
                    let mut term = part(TERM, size);
                    if is_open_term(&parts[TERM]) {
                        term = self.parens(term, size);
                    }
                    let under = Self::row([index, self.op("=", small, 0.12), from]);
                    let b = self.big(*sign, under, over, term, size);
                    // what follows would read as part of the term
                    let goes_on = matches!(
                        row.get(i + 1),
                        Some(Node::Sup(_) | Node::Index(_) | Node::Char('*' | '·' | '!'))
                    );
                    if goes_on { self.parens(b, size) } else { b }
                }
                Node::Matrix { rows, cols, cells } => {
                    let boxes = cells
                        .iter()
                        .enumerate()
                        .map(|(k, cell)| {
                            path.push((i, k));
                            let cb = self.edit_row(cell, size, path, keys);
                            path.pop();
                            cb
                        })
                        .collect();
                    self.matrix(boxes, *rows, *cols, size)
                }
            };
            if !matches!(row[i], Node::Sup(_)) {
                last_ascent = piece.ascent;
            }
            b.append(piece, 0.0);
            i += 1;
        }
        if !after_sub {
            let x = b.width;
            self.anchor(&mut b, path, end, size, keys, x);
        }
        b
    }

    /// One character with math spacing: `*` → `·`, `-` → `−`, spaced operators,
    /// italic Latin letters in names (but not in function names).
    fn edit_char(
        &self,
        row: &Row,
        i: usize,
        c: char,
        prev: Option<char>,
        next: Option<char>,
        size: f32,
    ) -> MathBox {
        let spaced = |s: &str, left: f32, right: f32| {
            let mut b = MathBox::space(size * left);
            b.append(self.text(s, size, false), 0.0);
            b.append(MathBox::space(size * right), 0.0);
            b
        };
        let joins_eq = next == Some('=');
        let natural = natural();
        match c {
            '*' | '·' => spaced("·", 0.08, 0.08),
            '+' => spaced("+", 0.2, 0.2),
            '-' | '−' => {
                // Unary minus (start, after operator or '(') gets no left space.
                let unary = prev.is_none_or(|p| !is_operand_char(p) && p != ')');
                if unary {
                    spaced("−", 0.0, 0.04)
                } else {
                    spaced("−", 0.2, 0.2)
                }
            }
            // natural view: ":=" reads as "="
            ':' if natural && joins_eq => MathBox::space(size * 0.25),
            ':' => spaced(":", 0.3, 0.0),
            '→' => spaced("→", 0.25, 0.25),
            // "<=", ">=", "!=" are drawn as one symbol; the '=' takes no space.
            '=' if matches!(prev, Some('<' | '>' | '!')) => MathBox::default(),
            '<' if joins_eq => spaced("≤", 0.2, 0.2),
            '>' if joins_eq => spaced("≥", 0.2, 0.2),
            '!' if joins_eq => spaced("≠", 0.2, 0.2),
            '=' => {
                let joined = matches!(prev, Some(':' | '='));
                let (left, right) = (
                    if joined { 0.0 } else { 0.25 },
                    if joins_eq { 0.0 } else { 0.25 },
                );
                if natural && !joined && display_eq(row) == Some(i) {
                    // the "=" that shows a result, in blue
                    let mut b = MathBox::space(size * left);
                    b.append(
                        self.colored_text("=", size, crate::palette::result_eq()),
                        0.0,
                    );
                    b.append(MathBox::space(size * right), 0.0);
                    b
                } else {
                    spaced("=", left, right)
                }
            }
            '<' | '>' | '≤' | '≥' | '≠' => spaced(&c.to_string(), 0.2, 0.2),
            ',' => spaced(",", 0.0, 0.15),
            // "4i": the imaginary unit, upright and without a gap
            'i' if prev.is_some_and(|p| p.is_ascii_digit() || p == '.')
                && !next.is_some_and(is_operand_char) =>
            {
                self.text("i", size, false)
            }
            _ => {
                let italic = c.is_ascii_alphabetic() && self.in_variable_name(row, i);
                let glyph = if !natural && self.in_unit(row, i) {
                    self.colored_text(&c.to_string(), size, crate::palette::unit())
                } else {
                    self.text(&c.to_string(), size, italic)
                };
                // thin space between a number and its unit: "5 m"
                if (c.is_alphabetic() || c == '°')
                    && prev.is_some_and(|p| p.is_ascii_digit() || p == '.')
                    && c != 'e'
                {
                    let mut b = MathBox::space(if c == '°' { 0.0 } else { size * 0.15 });
                    b.append(glyph, 0.0);
                    b
                } else {
                    glyph
                }
            }
        }
    }

    /// The name around position `i`: (first index, last index, the word).
    fn name_at(row: &Row, i: usize) -> (usize, usize, String) {
        let is_name = |k: usize| matches!(row.get(k), Some(Node::Char(c)) if is_operand_char(*c) && *c != '_');
        let mut a = i;
        while a > 0 && is_name(a - 1) {
            a -= 1;
        }
        let mut z = i;
        while is_name(z + 1) {
            z += 1;
        }
        let word: String = row[a..=z]
            .iter()
            .map(|n| if let Node::Char(c) = n { *c } else { ' ' })
            .collect();
        (a, z, word)
    }

    /// True when position `i` is in a unit name: a known unit (not hidden by a
    /// variable) right after a number, '=', '*' or '/', or anywhere in a unit
    /// laid out on its own.
    fn in_unit(&self, row: &Row, i: usize) -> bool {
        if !matches!(row.get(i), Some(Node::Char(c)) if c.is_alphabetic() || *c == '°' || *c == 'µ' || *c == 'Ω')
        {
            return false;
        }
        let (mut a, z, _) = Self::name_at(row, i);
        // "12kN": the unit starts after the number
        while a < i && matches!(row.get(a), Some(Node::Char(c)) if c.is_ascii_digit() || *c == '.')
        {
            a += 1;
        }
        let word: String = row[a..=z]
            .iter()
            .map(|n| if let Node::Char(c) = n { *c } else { ' ' })
            .collect();
        if a > 0 && matches!(row.get(a - 1), Some(Node::Char('_'))) {
            return false;
        }
        // `h_b`, `A_top`: a name with a subscript is a variable, not the unit h or A
        if matches!(row.get(z + 1), Some(Node::Char('_'))) {
            return false;
        }
        let before = match a.checked_sub(1).and_then(|k| row.get(k)) {
            Some(Node::Char(c)) => Some(*c),
            Some(Node::Matrix { .. }) => Some('*'), // "[1; 2] m"
            _ => None,
        };
        // after ":=" (or "<=" …) comes a value, not a unit
        let after_define = before == Some('=')
            && matches!(
                a.checked_sub(2).and_then(|k| row.get(k)),
                Some(Node::Char(':' | '<' | '>' | '!' | '='))
            );
        // right after a number ("5 A", "5A") a name is always the unit, as in the engine
        let mut k = a;
        while k > 0 && matches!(row.get(k - 1), Some(Node::Char(' '))) {
            k -= 1;
        }
        let prev = |j: usize| match j.checked_sub(1).and_then(|j| row.get(j)) {
            Some(Node::Char(c)) => Some(*c),
            _ => None,
        };
        let after_number = prev(k).is_some_and(|c| c.is_ascii_digit() || c == '.');
        // "x = A": the display unit after the result "=" (not ":=", "<=" …)
        let after_show = prev(k) == Some('=')
            && k >= 1
            && !matches!(prev(k - 1), Some(':' | '<' | '>' | '!' | '='));
        // the name a unit definition defines: `unit tonf := …`
        if a == 5 && starts_with(row, "unit ") {
            return true;
        }
        (engine::is_unit(&word) || self.user_units.borrow().contains(&word))
            && !after_define
            && (after_number
                || after_show
                || self.unit_only.get()
                || !self.hidden_units.borrow().contains(&word))
            && (self.unit_only.get()
                || (a == 0 && self.denominator_of_unit.get())
                || before.is_some_and(|p| {
                    p.is_ascii_digit() || matches!(p, '.' | '=' | '*' | '/' | ' ')
                }))
    }

    /// True when the name containing position `i` starts with a Latin letter and
    /// is not a function name (not followed by `(`).
    fn in_variable_name(&self, row: &Row, i: usize) -> bool {
        let (a, z, _) = Self::name_at(row, i);
        let starts_latin = matches!(row.get(a), Some(Node::Char(c)) if c.is_ascii_alphabetic());
        // the keyword of `unit tonf := …` is upright, and so is `given`
        if a == 0
            && (starts_with(row, "unit ") || starts_with(row, "include ") || given_keyword(row))
        {
            return false;
        }
        // a file name in quotes ("data.csv") is text, not names
        if in_quotes(row, a) {
            return false;
        }
        // Units are upright: a unit name right after a number, '=', '*' or '/'.
        if self.in_unit(row, i) {
            return false;
        }
        let after = row.get(z + 1);
        let is_call = matches!(after, Some(Node::Char('(')));
        let follows_sub = a > 0 && matches!(row.get(a - 1), Some(Node::Char('_')));
        starts_latin && !is_call && !follows_sub
    }
}

/// Is place `i` of the row inside `"…"`?
fn in_quotes(row: &Row, i: usize) -> bool {
    let quotes = row[..i].iter().filter(|n| matches!(n, Node::Char('"')));
    quotes.count() % 2 == 1
}

/// Is the row the `given` of a solve block (alone in its region)?
fn given_keyword(row: &Row) -> bool {
    let text: String = row
        .iter()
        .map(|n| if let Node::Char(c) = n { *c } else { '\u{0}' })
        .collect();
    matches!(text.trim(), "given" | "Given")
}

/// Does the row start with `keyword` (`unit ` of a unit definition)?
fn starts_with(row: &Row, keyword: &str) -> bool {
    row.len() >= keyword.len()
        && keyword
            .chars()
            .zip(row)
            .all(|(c, n)| matches!(n, Node::Char(x) if *x == c))
}

/// How far from the left the `=` of a region ends that was laid out as `b`: the
/// one of `:=`, or else the one before the answer. Lined up, both read as one column.
pub fn equal_at(row: &Row, b: &MathBox, keys: &[Cursor]) -> Option<f32> {
    let ch = |i: usize, c: char| matches!(row.get(i), Some(Node::Char(x)) if *x == c);
    let assign = (0..row.len()).find(|&i| ch(i, ':') && ch(i + 1, '=') && !in_quotes(row, i));
    let Some(i) = assign.map(|i| i + 1).or_else(|| display_eq(row)) else {
        return b.after_eq;
    };
    let after = |s: &CaretSpot| s.cursor.path.is_empty() && s.cursor.idx == i + 1;
    let typed = || {
        b.caret_spots(keys)
            .iter()
            .find(|s| after(s))
            .map(|s| s.at.x)
    };
    if assign.is_some() {
        typed()
    } else {
        b.after_eq.or_else(typed)
    }
}

/// Index of the `=` that ends the expression (not part of `:=`, `<=`, `==`, …).
fn display_eq(row: &Row) -> Option<usize> {
    let ch = |i: usize| match row.get(i) {
        Some(Node::Char(c)) => Some(*c),
        _ => None,
    };
    (0..row.len()).rev().find(|&i| {
        ch(i) == Some('=')
            && !matches!(
                i.checked_sub(1).and_then(ch),
                Some(':' | '<' | '>' | '!' | '=')
            )
            && ch(i + 1) != Some('=')
    })
}
