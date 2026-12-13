//! vNomen calculation engine.
//!
//! This crate has **no GUI dependencies**. The egui app and the `vnomen-cli` CLI are
//! both thin front-ends over the same API, so results are identical everywhere.
//!
//! Pipeline: `lexer` (text -> tokens) -> `parser` (tokens -> [`Stmt`]) ->
//! `eval` ([`Env`] executes statements) -> `worksheet` (ordered regions + recalculation).

pub mod ast;
pub mod base64;
pub mod builtins;
pub mod document;
pub mod docx;
pub mod error;
pub mod eval;
pub mod export;
pub mod format;
pub mod lexer;
pub mod mathbox;
pub mod numeric;
pub mod parser;
pub mod page;
pub mod plot;
pub mod richtext;
pub mod symbolic;
pub mod units;
pub mod value;
pub mod worksheet;

pub use ast::{BinOp, Expr, ExprKind, Stmt, UnOp};
pub use error::{MathError, Span};
pub use eval::{DisplayUnit, Env, Outcome};
pub use format::{FormatOptions, format_number};
pub use parser::{parse_expression, parse_statement};
pub use page::{Margins, PageSetup, Paper};
pub use plot::{PlotData, PlotSpec, TraceStyle, Trace};
pub use richtext::{ParagraphStyle, Script, TextAlign, TextDefaults, TextFormat, TextRun, TextStyle};
pub use units::{Conversion, Quantity, conversions, is_unit, lookup_unit, unit_expr};
pub use value::{Matrix, Scalar, Value};
pub use worksheet::{Picture, parses, split_define_show, Region, RegionKind, RegionResult, ResultKind, Section, Worksheet};
