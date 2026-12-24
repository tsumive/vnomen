//! A worksheet is a set of regions placed on a page. Regions are
//! evaluated top-to-bottom, then left-to-right, and each sees only the
//! definitions made before it.

use crate::ast::{BinOp, Expr, ExprKind, Stmt, UnOp};
use crate::error::{MathError, Span};
use crate::eval::{Env, Outcome};
use crate::format::FormatOptions;
use crate::parser::{parse_expression, parse_statement};
use crate::plot::{self, PlotData, PlotSpec};
use crate::surface::PlotForm;
use crate::value::{Scalar, Value, cell_text};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RegionKind {
    Math {
        source: String,
    },
    /// Text (not calculated); `format` holds bold/italic/…, alignment and
    /// spacing, and is left out of the file when the text is plain.
    Text {
        text: String,
        #[serde(default, skip_serializing_if = "crate::richtext::TextFormat::is_plain")]
        format: crate::richtext::TextFormat,
    },
    /// A 2-D plot: `{"type": "plot", "traces": ["sin(x)"], "x_min": -5, "x_max": 5, …}`
    Plot(Box<PlotSpec>),
    /// A picture, stored in the file: `{"type": "image", "format": "png",
    /// "data": "<base64>", "width": 300, "height": 200}` (size in page points).
    Image(Picture),
    /// A table of text and formula cells (see [`crate::table`]).
    Table(crate::table::TableSpec),
}

/// Picture data of an image region. Not calculated.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Picture {
    /// `png`, `jpeg` or `svg`.
    pub format: String,
    /// The file's bytes, base64. Shared: copies of the worksheet (undo,
    /// calculation) do not copy the picture.
    pub data: std::sync::Arc<str>,
    /// Shown size on the page, in points.
    pub width: f32,
    pub height: f32,
}

impl Picture {
    pub fn bytes(&self) -> Vec<u8> {
        crate::base64::decode(&self.data).unwrap_or_default()
    }

    /// MIME type, for web pages.
    pub fn mime(&self) -> &'static str {
        match self.format.as_str() {
            "jpeg" | "jpg" => "image/jpeg",
            "svg" => "image/svg+xml",
            _ => "image/png",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub id: u64,
    /// Page position in points (top-left of the region).
    pub x: f32,
    pub y: f32,
    pub kind: RegionKind,
    /// Show the calculation as Formula – Substitution – Answer, one under the
    /// other (`M := F·L/4`, `= 12 kN·5 m/4`, `= 15 kN·m`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fsa: bool,
    /// Fields of the file this version does not know, see [`crate::unknown`].
    #[serde(skip)]
    pub unknown: Option<std::sync::Arc<crate::unknown::Unknown>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultKind {
    /// `x := ...`
    Define,
    /// `f(x) := ...`
    Function,
    /// `expr =`
    Eval,
    /// `expr →`
    Symbolic,
    /// a plot region
    Plot,
    /// a table region
    Table,
    /// `include "materials.vnomen"`
    Include,
    Empty,
    Error,
}

/// The result of one math region, shaped for both the GUI and JSON output.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegionResult {
    pub id: u64,
    pub input: String,
    pub kind: ResultKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    /// Formatted value in the displayed unit, e.g. `"15"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    /// Imaginary part of a complex result (`value` is then the real part).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imag: Option<f64>,
    /// Matrix results: each cell formatted, row by row (with its unit when units differ).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cells: Option<Vec<Vec<String>>>,
    /// Matrix results with real elements: the numbers, row by row, in `unit`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matrix: Option<Vec<Vec<f64>>>,
    /// Symbolic result in engine syntax, e.g. `"3*x^2"` (a list of solutions is `"[2; 3]"`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbolic: Option<String>,
    /// Unit of `value`/`display` in engine syntax, e.g. `"kN*m"`; absent for plain numbers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// Whole result as one line, e.g. `"M = 15 kN*m"` or `"F := 12000 N"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Plot regions: sampled traces and the ranges shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plot: Option<PlotData>,
    /// Table regions: the answers of the formula cells.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<Vec<crate::table::CellResult>>,
    /// `include` regions: the definitions brought in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub included: Option<Vec<crate::include::Definition>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<MathError>,
    /// Not an error, but worth a look: a definition that replaces a name in use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    /// Regions shown as Formula – Substitution – Answer: the expression with
    /// each variable replaced by its value, in engine syntax (`12 kN*5 m/4`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub substituted: Option<String>,
    /// A comparison shown as a check (`η <= 1 =`): did it pass? `value` is then
    /// 1 or 0, and `display` is "OK" or "NOT OK".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<bool>,
    /// A one-click fix for the error, when there is an obvious one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<Fix>,
}

/// How a check is shown.
pub fn verdict(ok: bool) -> &'static str {
    if ok { "OK" } else { "NOT OK" }
}

impl RegionResult {
    /// Checks of this region that did not pass.
    pub fn failed_checks(&self) -> usize {
        let cells = self.table.iter().flatten();
        usize::from(self.check == Some(false))
            + cells.map(|c| c.result.failed_checks()).sum::<usize>()
    }

    /// Checks of this region, passed or not.
    pub fn checks(&self) -> usize {
        let cells = self.table.iter().flatten();
        usize::from(self.check.is_some()) + cells.map(|c| c.result.checks()).sum::<usize>()
    }

    /// The answer as shown, `15 kN*m`.
    pub fn answer_text(&self) -> String {
        value_text(self)
    }

    /// A result of `input` with nothing in it yet.
    pub(crate) fn empty(id: u64, input: &str) -> Self {
        RegionResult {
            id,
            input: input.to_string(),
            kind: ResultKind::Empty,
            name: None,
            value: None,
            display: None,
            imag: None,
            cells: None,
            matrix: None,
            symbolic: None,
            plot: None,
            table: None,
            included: None,
            unit: None,
            text: None,
            error: None,
            warning: None,
            substituted: None,
            check: None,
            fix: None,
        }
    }

    /// A failed check whose two sides look the same as shown (`1 ≤ 1`): say
    /// what they are with enough digits to see the difference.
    fn note_rounding(&mut self, env: &Env, expr: &Expr, fmt: &FormatOptions) {
        if self.check == Some(false) && self.warning.is_none() {
            self.warning = equal_when_rounded(env, expr, fmt)
                .map(|(a, b)| format!("NOT OK because of digits that are not shown: {a} and {b}"));
        }
    }

    /// Show a comparison's answer as a check.
    fn set_check(&mut self) {
        if let (Some(v), None, None) = (self.value, self.imag, &self.unit) {
            let ok = v != 0.0;
            self.check = Some(ok);
            self.display = Some(verdict(ok).into());
        }
    }
}

/// A change that resolves a region's error: its source becomes `source`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fix {
    /// What the fix does, e.g. "Show the unit: 1 A =".
    pub label: String,
    /// The region's whole source with the fix applied.
    pub source: String,
}

/// A section of the page: from its line at `y` down to the next section's line.
/// Sections only group regions (to fold them away or leave them out of the
/// calculation); the page itself is not split.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Section {
    /// Page y of the section line (the first section starts at 0).
    pub y: f32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// Folded away: its regions are hidden and the page below moves up.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub collapsed: bool,
    /// Left out of the calculation.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub excluded: bool,
    #[serde(skip)]
    pub unknown: Option<std::sync::Arc<crate::unknown::Unknown>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Worksheet {
    #[serde(default, with = "crate::unknown::list")]
    pub regions: Vec<Region>,
    #[serde(default)]
    pub format: FormatOptions,
    /// Section lines, sorted by `y`; empty = one section, no lines.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        with = "crate::unknown::list"
    )]
    pub sections: Vec<Section>,
    /// Paper, orientation and margins (page view and printing).
    #[serde(default, skip_serializing_if = "crate::page::PageSetup::is_default")]
    pub page: crate::page::PageSetup,
    /// Header, footer and the project details they show.
    #[serde(default, skip_serializing_if = "crate::report::Report::is_default")]
    pub report: crate::report::Report,
    /// Formatting new text regions start with (the last chosen).
    #[serde(
        default,
        skip_serializing_if = "crate::richtext::TextDefaults::is_default"
    )]
    pub text_default: crate::richtext::TextDefaults,
    #[serde(default, skip_serializing)]
    pub(crate) next_id: u64,
    /// Strict naming (a program setting, not saved): redefining a name is an error.
    #[serde(skip)]
    pub strict_names: bool,
    /// Folder of the worksheet file (not saved): `READCSV` reads relative to it.
    #[serde(skip)]
    pub base_dir: Option<std::path::PathBuf>,
    /// The worksheet's file (not saved), to notice that it includes itself.
    #[serde(skip)]
    pub path: Option<std::path::PathBuf>,
    /// Regions that got a new id when the file was read (not saved), see
    /// [`Worksheet::renumber_doubles`].
    #[serde(skip)]
    pub renumbered: usize,
    /// Fields of the file this version does not know, see [`crate::unknown`].
    #[serde(skip)]
    pub unknown: Option<std::sync::Arc<crate::unknown::Unknown>>,
    /// The version of the file it was read from (0: none).
    #[serde(skip)]
    pub(crate) file_version: u32,
}

/// The largest id a region may have: programs that read a file as JavaScript
/// does keep whole numbers up to here.
const MAX_ID: u64 = (1 << 53) - 1;

/// Vertical spacing used when building a worksheet from plain text lines.
pub const LINE_HEIGHT: f32 = 30.0;

impl Worksheet {
    pub fn new() -> Self {
        Self::default()
    }

    /// Would `other` be saved as the same file? (Everything a file holds.)
    pub fn same_content(&self, other: &Self) -> bool {
        self.regions == other.regions
            && self.format == other.format
            && self.sections == other.sections
            && self.page == other.page
            && self.report == other.report
            && self.text_default == other.text_default
            && self.unknown == other.unknown
    }

    /// Results belong to a region by its id, so a second region with the same id
    /// would show the first one's result. Such regions (from files not written by
    /// vNomen) get an id of their own; the first keeps it. Returns how many.
    pub fn renumber_doubles(&mut self) -> usize {
        let mut seen = std::collections::HashSet::new();
        let doubled: Vec<usize> = (self.regions.iter().enumerate())
            .filter(|(_, r)| r.id >= MAX_ID || !seen.insert(r.id))
            .map(|(i, _)| i)
            .collect();
        let mut next = seen.iter().max().map_or(0, |id| id + 1);
        for &i in &doubled {
            // the ids above the largest may run out
            while next >= MAX_ID || !seen.insert(next) {
                next = if next >= MAX_ID { 0 } else { next + 1 };
            }
            self.regions[i].id = next;
        }
        if self.next_id > MAX_ID {
            self.next_id = 0;
        }
        self.renumbered = doubled.len();
        doubled.len()
    }

    fn alloc_id(&mut self) -> u64 {
        self.next_id = self
            .next_id
            .max(self.regions.iter().map(|r| r.id + 1).max().unwrap_or(0));
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn add_math(&mut self, x: f32, y: f32, source: impl Into<String>) -> u64 {
        let id = self.alloc_id();
        self.regions.push(Region {
            id,
            x,
            y,
            kind: RegionKind::Math {
                source: source.into(),
            },
            fsa: false,
            unknown: None,
        });
        id
    }

    pub fn add_text(&mut self, x: f32, y: f32, text: impl Into<String>) -> u64 {
        let text: String = text.into();
        let id = self.alloc_id();
        self.regions.push(Region {
            id,
            x,
            y,
            kind: RegionKind::Text {
                format: self.text_default.format_for(text.chars().count()),
                text,
            },
            fsa: false,
            unknown: None,
        });
        id
    }

    pub fn add_plot(&mut self, x: f32, y: f32, spec: PlotSpec) -> u64 {
        let id = self.alloc_id();
        self.regions.push(Region {
            id,
            x,
            y,
            kind: RegionKind::Plot(Box::new(spec)),
            fsa: false,
            unknown: None,
        });
        id
    }

    pub fn add_table(&mut self, x: f32, y: f32, table: crate::table::TableSpec) -> u64 {
        let id = self.alloc_id();
        self.regions.push(Region {
            id,
            x,
            y,
            kind: RegionKind::Table(table),
            fsa: false,
            unknown: None,
        });
        id
    }

    pub fn add_picture(&mut self, x: f32, y: f32, picture: Picture) -> u64 {
        let id = self.alloc_id();
        self.regions.push(Region {
            id,
            x,
            y,
            kind: RegionKind::Image(picture),
            fsa: false,
            unknown: None,
        });
        id
    }

    /// Add a copy of `region` (any id) at its position, with a new id.
    pub fn add_copy(&mut self, region: &Region) -> u64 {
        let id = self.alloc_id();
        self.regions.push(Region {
            id,
            ..region.clone()
        });
        id
    }

    /// Index of the section holding page height `y`, if there are sections.
    pub fn section_at(&self, y: f32) -> Option<usize> {
        self.sections
            .iter()
            .rposition(|s| s.y <= y)
            .or((!self.sections.is_empty()).then_some(0))
    }

    /// True when a region at height `y` is in a section left out of the calculation.
    pub fn is_excluded(&self, y: f32) -> bool {
        self.section_at(y)
            .is_some_and(|i| self.sections[i].excluded)
    }

    /// Split the page with a section line at `y`: everything above it and
    /// everything below it become separate sections. Returns the new section's index.
    pub fn add_section(&mut self, y: f32) -> Option<usize> {
        if y <= 0.0 || self.sections.iter().any(|s| (s.y - y).abs() < 1.0) {
            return None;
        }
        if self.sections.is_empty() {
            self.sections.push(Section::default());
        }
        let at = self.sections.partition_point(|s| s.y < y);
        // the part below keeps the "left out" setting of the section it came from
        let excluded = self.sections[at - 1].excluded;
        self.sections.insert(
            at,
            Section {
                y,
                excluded,
                ..Section::default()
            },
        );
        Some(at)
    }

    /// Remove section line `i` (its regions join the section above). Removing the
    /// first section, or leaving only one, removes all sections.
    pub fn remove_section(&mut self, i: usize) {
        if i == 0 || self.sections.len() <= 2 {
            self.sections.clear();
        } else if i < self.sections.len() {
            self.sections.remove(i);
        }
    }

    pub fn remove(&mut self, id: u64) {
        self.regions.retain(|r| r.id != id);
    }

    pub fn region_mut(&mut self, id: u64) -> Option<&mut Region> {
        self.regions.iter_mut().find(|r| r.id == id)
    }

    /// Build a worksheet from text: one statement per line, or several separated by `;`
    /// (outside brackets). Lines starting with `#` or `//` become text regions.
    pub fn from_script(text: &str) -> Self {
        let mut ws = Self::new();
        let mut row = 0;
        for line in text.lines() {
            let trimmed = line.trim();
            // `@plot …` takes the rest of the line (it may follow other statements)
            let mark = [
                ("@plot", PlotForm::Curve),
                ("@surface", PlotForm::Surface),
                ("@contour", PlotForm::Contour),
            ]
            .into_iter()
            .find_map(|(word, form)| Some((line.find(word)?, word.len(), form)));
            let (line, plot) = match mark {
                Some((at, long, form))
                    if !trimmed.starts_with('#') && !trimmed.starts_with("//") =>
                {
                    (&line[..at], Some((&line[at + long..], form)))
                }
                _ => (line, None),
            };
            let trimmed = line.trim();
            if let Some((rest, form)) = plot {
                for stmt in split_statements(line) {
                    if !stmt.trim().is_empty() {
                        ws.add_math(0.0, row as f32 * LINE_HEIGHT, stmt.trim());
                        row += 1;
                    }
                }
                let mut spec = parse_plot_line(rest);
                let (y0, y1) = (spec.y_min, spec.y_max);
                spec.set_form(form);
                if y0.is_some() {
                    (spec.y_min, spec.y_max) = (y0, y1);
                }
                let h = spec.height;
                ws.add_plot(0.0, row as f32 * LINE_HEIGHT, spec);
                row += (h / LINE_HEIGHT).ceil() as usize + 1;
                continue;
            }
            if let Some(comment) = trimmed
                .strip_prefix("//")
                .or_else(|| trimmed.strip_prefix('#'))
            {
                ws.add_text(0.0, row as f32 * LINE_HEIGHT, comment.trim());
                row += 1;
                continue;
            }
            for stmt in split_statements(line) {
                if !stmt.trim().is_empty() {
                    ws.add_math(0.0, row as f32 * LINE_HEIGHT, stmt.trim());
                    row += 1;
                }
            }
        }
        ws.stack_vertically();
        ws
    }

    /// Place the regions one under another, each as tall as it needs (fractions,
    /// matrices, results), keeping their order. Used for scripts, whose lines
    /// carry no positions.
    pub fn stack_vertically(&mut self) {
        // only for the heights: a script that takes long must still open
        let limit = crate::stop::Stop::after(std::time::Duration::from_secs(2));
        let results = limit.run(|| self.recalculate());
        let mut y = 0.0;
        for id in self.evaluation_order() {
            let result = results.iter().find(|r| r.id == id);
            let Some(region) = self.region_mut(id) else {
                continue;
            };
            region.y = y;
            y += region_height(&region.kind, result);
        }
    }

    /// Region ids in evaluation order: top-to-bottom, then left-to-right.
    pub fn evaluation_order(&self) -> Vec<u64> {
        let mut regs: Vec<&Region> = self.regions.iter().collect();
        regs.sort_by(|a, b| {
            a.y.partial_cmp(&b.y)
                .unwrap_or(Ordering::Equal)
                .then(a.x.partial_cmp(&b.x).unwrap_or(Ordering::Equal))
        });
        regs.into_iter().map(|r| r.id).collect()
    }

    /// Evaluate every math region in order. Errors do not stop later regions.
    pub fn recalculate(&self) -> Vec<RegionResult> {
        self.run().0
    }

    /// The definitions in force just above region `id` (what its statement can use).
    pub fn env_before(&self, id: u64) -> Env {
        let mut env = self.first_env();
        for rid in self.evaluation_order() {
            if rid == id {
                break;
            }
            if let Some(Region {
                kind: RegionKind::Math { source },
                y,
                ..
            }) = self.regions.iter().find(|r| r.id == rid)
                && !self.is_excluded(*y)
            {
                evaluate_one(&mut env, rid, source, &self.format);
            }
        }
        env
    }

    /// The names defined above region `id`, without working anything out:
    /// each statement is only parsed. Cheap and safe to call on the window's
    /// thread (a definition above may take long, or recurse deeply).
    pub fn names_before(&self, id: u64) -> Env {
        let mut env = self.first_env();
        self.declare_in(&mut env, Some(id));
        env
    }

    /// What a calculation of this worksheet starts with.
    fn first_env(&self) -> Env {
        let mut env = Env::new();
        env.strict_names = self.strict_names;
        env.base_dir = self.base_dir.clone();
        if let Some(own) = self
            .path
            .as_deref()
            .and_then(|p| std::fs::canonicalize(p).ok())
        {
            env.include_chain.push(own);
        }
        env
    }

    /// Note the names defined above region `until` (`None`: all of them).
    pub(crate) fn declare_in(&self, env: &mut Env, until: Option<u64>) {
        for rid in self.evaluation_order() {
            if Some(rid) == until {
                break;
            }
            let Some(Region {
                kind: RegionKind::Math { source },
                y,
                ..
            }) = self.regions.iter().find(|r| r.id == rid)
            else {
                continue;
            };
            if self.is_excluded(*y) {
                continue;
            }
            crate::include::declare_statement(env, source);
        }
    }

    /// Like [`Self::recalculate`], also returning the definitions in force at the
    /// end of the sheet (to evaluate more statements in its context).
    pub fn run(&self) -> (Vec<RegionResult>, Env) {
        let (results, env, _) = self.run_in(self.first_env(), &self.format);
        (results, env)
    }

    /// Calculate in `env`, with numbers written as `fmt` says. Also returns
    /// each variable's value as it is written for substitution.
    pub(crate) fn run_in(
        &self,
        mut env: Env,
        fmt: &FormatOptions,
    ) -> (Vec<RegionResult>, Env, HashMap<String, String>) {
        let mut out = Vec::new();
        // each variable's value as it is written for substitution (FSA regions)
        let mut shown: HashMap<String, String> = HashMap::new();
        for id in self.evaluation_order() {
            let Some(region) = self.regions.iter().find(|r| r.id == id) else {
                continue;
            };
            if self.is_excluded(region.y) {
                continue;
            }
            if crate::stop::requested() {
                out.extend(stopped_result(region));
                continue;
            }
            match &region.kind {
                RegionKind::Math { source } => {
                    let substituted = if region.fsa {
                        substitute(source, &shown)
                    } else {
                        None
                    };
                    let mut r = evaluate_one(&mut env, id, source, fmt);
                    shown.extend(env.included_values.drain());
                    r.substituted = substituted;
                    remember_value(&mut shown, source, &r);
                    out.push(r);
                }
                RegionKind::Plot(spec) => out.push(plot_result(&env, id, spec)),
                RegionKind::Table(t) => {
                    out.push(crate::table::evaluate(&env, id, t, fmt));
                }
                RegionKind::Text { .. } | RegionKind::Image(_) => continue,
            }
            // stopped on the way: what came out of it is not a result
            if crate::stop::requested() {
                out.pop();
                out.extend(stopped_result(region));
            }
        }
        (out, env, shown)
    }
}

/// What a region shows that was not calculated because of a stop; `None` for
/// those that are never calculated.
fn stopped_result(region: &Region) -> Option<RegionResult> {
    let input = match &region.kind {
        RegionKind::Math { source } => source.clone(),
        RegionKind::Plot(spec) => spec.traces.join("; "),
        RegionKind::Table(_) => String::new(),
        RegionKind::Text { .. } | RegionKind::Image(_) => return None,
    };
    let mut r = RegionResult::empty(region.id, &input);
    r.kind = ResultKind::Error;
    r.error = Some(MathError::without_span(crate::stop::MESSAGE));
    Some(r)
}

/// Approximate height of a region on the page, in points (rounded to the 10 pt grid).
pub fn region_height(kind: &RegionKind, result: Option<&RegionResult>) -> f32 {
    let h = match kind {
        RegionKind::Text { text, .. } => LINE_HEIGHT * text.split('\n').count() as f32,
        RegionKind::Plot(spec) => spec.height + 20.0,
        RegionKind::Image(p) => p.height + 10.0,
        RegionKind::Table(t) => t.estimated_height(result) + 10.0,
        RegionKind::Math { source } => {
            LINE_HEIGHT + 30.0 * crate::export::math_rows(source, result) as f32
        }
    };
    (h / 10.0).ceil() * 10.0
}

/// `@plot sin(x); x^2/10 | -5, 5` (traces; optional x range, then optional y range).
/// The range parts are expressions, so `-2*π, 2*π` works.
pub fn parse_plot_line(line: &str) -> PlotSpec {
    let (traces, range) = line.split_once('|').unwrap_or((line, ""));
    let mut spec = PlotSpec {
        traces: split_statements(traces)
            .into_iter()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(String::from)
            .collect(),
        ..PlotSpec::default()
    };
    let env = Env::new();
    let nums: Vec<Option<f64>> = range
        .split(',')
        .map(|p| {
            parse_expression(p.trim())
                .ok()
                .and_then(|e| env.eval(&e).ok())
                .map(|v| v.as_f64())
        })
        .collect();
    if let [Some(a), Some(b), ..] = nums[..] {
        (spec.x_min, spec.x_max) = (a, b);
    }
    if let [_, _, Some(a), Some(b)] = nums[..] {
        (spec.y_min, spec.y_max) = (Some(a), Some(b));
    }
    spec
}

/// `plot of sin(x) for x in [0, 5]`; `surface of x*y for x in [0, 5], y in [0, 2]`.
fn plot_text(spec: &PlotSpec, data: &PlotData) -> String {
    let what = match spec.form {
        PlotForm::Curve => "plot",
        PlotForm::Surface => "surface",
        PlotForm::Contour => "contours",
    };
    let ([a, b], [c, d]) = (data.x_range, data.y_range);
    let mut text = format!("{what} of {} for x in [{a}, {b}]", spec.traces.join(", "));
    if !spec.form.is_curve() {
        text += &format!(", y in [{c}, {d}]");
    }
    text
}

fn plot_result(env: &Env, id: u64, spec: &PlotSpec) -> RegionResult {
    let data = plot::compute(env, spec);
    let errors: Vec<String> = data
        .error
        .iter()
        .cloned()
        .chain(
            data.traces
                .iter()
                .filter_map(|t| t.error.as_ref().map(|e| format!("{}: {e}", t.label))),
        )
        .collect();
    RegionResult {
        id,
        input: spec.traces.join("; "),
        kind: ResultKind::Plot,
        name: None,
        value: None,
        display: None,
        imag: None,
        cells: None,
        matrix: None,
        symbolic: None,
        unit: None,
        text: Some(plot_text(spec, &data)),
        error: (!errors.is_empty()).then(|| MathError {
            message: errors.join("; "),
            span: None,
        }),
        plot: Some(data),
        table: None,
        included: None,
        warning: None,
        substituted: None,
        check: None,
        fix: None,
    }
}

/// Functions whose arguments name their own variables (`sum(k, 1..n, k^2)`):
/// nothing inside them is substituted.
const BINDERS: [&str; 13] = [
    "sum", "product", "for", "while", "line", "integral", "diff", "solve", "root", "deriv", "find",
    "odesolve", "rkfixed",
];

/// Formula – Substitution – Answer: the expression of `source` (a definition
/// `x := …`, also with `= unit`, or a shown expression `… =`) with each
/// variable replaced by its value. `None` when nothing would change, or the
/// statement is not a calculation.
pub fn substitute(source: &str, shown: &HashMap<String, String>) -> Option<String> {
    let def = split_define_show(source).map_or(source, |d| d.0);
    let expr = match parse_statement(def).ok()?? {
        Stmt::Assign { expr, .. } => expr,
        Stmt::Eval { expr, .. } if !matches!(expr.kind, ExprKind::Var(_)) => expr,
        _ => return None,
    };
    fn walk(e: &Expr, shown: &HashMap<String, String>, changed: &mut bool) -> Option<Expr> {
        let kind = match &e.kind {
            ExprKind::Var(name) => match shown.get(name).and_then(|t| parse_expression(t).ok()) {
                Some(v) => {
                    *changed = true;
                    return Some(v);
                }
                None => e.kind.clone(),
            },
            ExprKind::Assign { .. } => return None,
            ExprKind::Num(_)
            | ExprKind::Imag(_)
            | ExprKind::Text(_)
            | ExprKind::Unary { op: UnOp::Unit, .. } => e.kind.clone(),
            ExprKind::Call { name, .. } if BINDERS.contains(&name.as_str()) => e.kind.clone(),
            ExprKind::Call { name, args } => ExprKind::Call {
                name: name.clone(),
                args: args
                    .iter()
                    .map(|a| walk(a, shown, changed))
                    .collect::<Option<_>>()?,
            },
            ExprKind::Matrix { rows, cols, items } => ExprKind::Matrix {
                rows: *rows,
                cols: *cols,
                items: items
                    .iter()
                    .map(|a| walk(a, shown, changed))
                    .collect::<Option<_>>()?,
            },
            ExprKind::Index { target, indices } => ExprKind::Index {
                target: target.clone(),
                indices: indices
                    .iter()
                    .map(|a| walk(a, shown, changed))
                    .collect::<Option<_>>()?,
            },
            ExprKind::Unary { op, expr } => ExprKind::Unary {
                op: *op,
                expr: Box::new(walk(expr, shown, changed)?),
            },
            ExprKind::Binary { op, lhs, rhs } => ExprKind::Binary {
                op: *op,
                lhs: Box::new(walk(lhs, shown, changed)?),
                rhs: Box::new(walk(rhs, shown, changed)?),
            },
        };
        Some(Expr::new(kind, e.span))
    }
    let mut changed = false;
    let out = walk(&expr, shown, &mut changed)?;
    changed.then(|| out.to_string())
}

/// After a definition: how its variable is written when substituted. A plain
/// quantity keeps the way it was typed (`12 kN`); a calculated one its result.
fn remember_value(shown: &mut HashMap<String, String>, source: &str, r: &RegionResult) {
    let Some(name) = &r.name else { return };
    if r.kind == ResultKind::Function || r.kind == ResultKind::Error || r.display.is_none() {
        shown.remove(name);
        return;
    }
    let def = split_define_show(source).map_or(source, |d| d.0);
    let typed = match parse_statement(def) {
        Ok(Some(Stmt::Assign { expr, .. })) if !has_variables(&expr) => Some(expr.to_string()),
        _ => None,
    };
    // a calculated value: its number and unit, the unit in brackets ("2400 (N/m)")
    let value = match (&r.display, &r.unit) {
        // a check is 1 or 0 in formulas
        _ if r.check.is_some() => if r.check == Some(true) { "1" } else { "0" }.to_string(),
        (Some(d), Some(u)) if r.imag.is_none() && r.cells.is_none() => format!("{d} ({u})"),
        _ => value_text(r),
    };
    shown.insert(name.clone(), typed.unwrap_or(value));
}

/// True if `e` uses a variable (unit names do not count).
fn has_variables(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Var(_) | ExprKind::Index { .. } | ExprKind::Assign { .. } => true,
        ExprKind::Num(_)
        | ExprKind::Imag(_)
        | ExprKind::Text(_)
        | ExprKind::Unary { op: UnOp::Unit, .. } => false,
        ExprKind::Unary { expr, .. } => has_variables(expr),
        ExprKind::Binary { lhs, rhs, .. } => has_variables(lhs) || has_variables(rhs),
        ExprKind::Matrix { items, .. } => items.iter().any(has_variables),
        ExprKind::Call { args, .. } => args.iter().any(has_variables),
    }
}

/// Evaluate one statement against `env` (used by the worksheet and the CLI REPL).
/// `M := F*L/4 = kN*m`: a definition followed by `=` (and an optional display
/// unit) also shows the value. Returns (the definition, the text after the `=`,
/// the byte index of that `=`).
pub fn split_define_show(source: &str) -> Option<(&str, &str, usize)> {
    let assign = source.find(":=")?;
    let bytes = source.as_bytes();
    let mut depth = 0i32;
    for (i, c) in source.char_indices().skip_while(|(i, _)| *i < assign + 2) {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '=' if depth == 0 => {
                let before = i.checked_sub(1).map(|j| bytes[j]);
                let after = bytes.get(i + 1).copied();
                if !matches!(before, Some(b':' | b'<' | b'>' | b'!' | b'=')) && after != Some(b'=')
                {
                    return Some((&source[..i], &source[i + 1..], i));
                }
            }
            _ => {}
        }
    }
    None
}

/// Does `source` parse, counting the define-and-show form `x := expr = unit`?
pub fn parses(source: &str) -> bool {
    match split_define_show(source) {
        Some((def, unit, _)) => {
            crate::parser::parse_statement(def).is_ok()
                && (unit.trim().is_empty() || crate::parser::parse_statement(unit).is_ok())
        }
        None => crate::parser::parse_statement(source).is_ok(),
    }
}

pub fn evaluate_one(env: &mut Env, id: u64, source: &str, fmt: &FormatOptions) -> RegionResult {
    if let Some((def, unit, eq)) = split_define_show(source) {
        let mut r = evaluate_one(env, id, def, fmt);
        r.input = source.to_string();
        if r.kind != ResultKind::Define {
            if r.kind == ResultKind::Function {
                r.kind = ResultKind::Error;
                r.error = Some(MathError::new(
                    "a function definition has no value to show; remove the '='",
                    Span::new(eq, eq + 1),
                ));
            }
            return r;
        }
        let name = r.name.clone().unwrap_or_default();
        // show it as "name = unit" would, with error columns moved back to the source
        let shown_src = format!("{name} ={unit}");
        let shown = evaluate_one(env, id, &shown_src, fmt);
        let offset = (eq + 1) as isize - (name.len() + 2) as isize;
        if shown.kind == ResultKind::Error {
            r.kind = ResultKind::Error;
            r.error = shown.error.map(|mut e| {
                e.span = e.span.map(|s| {
                    let mv = |p: usize| (p as isize + offset).max(0) as usize;
                    Span::new(mv(s.start), mv(s.end))
                });
                e
            });
            return r;
        }
        let is_check =
            matches!(parse_statement(def), Ok(Some(Stmt::Assign { expr, .. })) if expr.is_check());
        r.kind = ResultKind::Eval;
        (r.value, r.imag, r.display, r.cells, r.matrix, r.unit) = (
            shown.value,
            shown.imag,
            shown.display,
            shown.cells,
            shown.matrix,
            shown.unit,
        );
        if is_check {
            r.set_check();
            if let Ok(Some(Stmt::Assign { expr, .. })) = parse_statement(def) {
                r.note_rounding(env, &expr, fmt);
            }
        }
        r.text = Some(format!("{} = {}", def.trim(), value_text(&r)));
        return r;
    }
    let mut r = RegionResult::empty(id, source);
    let stmt = match parse_statement(source) {
        Ok(Some(stmt)) => stmt,
        Ok(None) => return r,
        Err(e) => {
            r.kind = ResultKind::Error;
            r.error = Some(e);
            return r;
        }
    };
    if let Stmt::Include { file, span } = &stmt {
        crate::include::run(env, &mut r, file, *span, fmt);
        return r;
    }
    // a definition that replaces a name in use: a warning, or an error when strict
    let defines = match &stmt {
        Stmt::Assign { name, .. } => Some((name, false)),
        Stmt::FnDef { name, .. } => Some((name, true)),
        _ => None,
    };
    if let Stmt::UnitDef { name, .. } = &stmt {
        match env.unit_name_in_use(name) {
            Ok(Some(msg)) if env.strict_names => {
                r.kind = ResultKind::Error;
                r.error = Some(MathError {
                    message: format!("{msg} (strict names: choose another name)"),
                    span: None,
                });
                return r;
            }
            Ok(Some(msg)) => r.warning = Some(msg),
            _ => {}
        }
    }
    if let Some((name, function)) = defines
        && let Some(msg) = env.name_in_use(name, function)
    {
        if env.strict_names {
            r.kind = ResultKind::Error;
            r.error = Some(MathError {
                message: format!("{msg} (strict names: choose another name)"),
                span: None,
            });
            return r;
        }
        r.warning = Some(msg);
    }
    match env.exec(&stmt) {
        Ok(Outcome::Defined { name, value }) => {
            r.kind = ResultKind::Define;
            fill_auto(&mut r, &value, fmt);
            r.text = Some(format!("{name} := {}", value_text(&r)));
            r.name = Some(name);
        }
        Ok(Outcome::UnitDefined { name, value }) => {
            r.kind = ResultKind::Define;
            fill_value(&mut r, &value, 1.0, value.unit_text(), fmt);
            r.text = Some(format!("unit {name} := {}", value_text(&r)));
            r.name = Some(name);
        }
        // nothing to show: the block is solved by find
        Ok(Outcome::Given) => r.text = Some("given".into()),
        Ok(Outcome::Condition) => r.text = Some(source.trim().to_string()),
        Ok(Outcome::FunctionDefined { name, .. }) => {
            r.kind = ResultKind::Function;
            r.name = Some(name);
            r.text = Some(source.trim().to_string());
        }
        Ok(Outcome::Value { value, unit }) => {
            r.kind = ResultKind::Eval;
            match unit {
                Some(u) => fill_value(&mut r, &value, u.factor, Some(u.text), fmt),
                None => fill_auto(&mut r, &value, fmt),
            }
            if let Stmt::Eval { expr, .. } = &stmt
                && expr.is_check()
            {
                r.set_check();
                r.note_rounding(env, expr, fmt);
            }
            let lhs = match &stmt {
                Stmt::Eval { expr, .. } => expr.to_string(),
                _ => String::new(),
            };
            r.text = Some(format!("{lhs} = {}", value_text(&r)));
        }
        Ok(Outcome::Symbolic { expr }) => {
            r.kind = ResultKind::Symbolic;
            let lhs = match &stmt {
                Stmt::Symbolic { expr } => expr.to_string(),
                _ => String::new(),
            };
            let text = expr.to_string();
            r.text = Some(format!("{lhs} → {text}"));
            r.symbolic = Some(text);
        }
        Err(e) => {
            r.kind = ResultKind::Error;
            r.fix = lone_unit_fix(env, &stmt, source, &e);
            r.error = Some(e);
        }
    }
    r
}

/// The fix for a unit on its own (`A =` with no variable `A`, which versions
/// before 0.2.0 showed as the unit): `1 A =`, which still shows it.
fn lone_unit_fix(env: &Env, stmt: &Stmt, source: &str, e: &MathError) -> Option<Fix> {
    let Stmt::Eval { expr, .. } = stmt else {
        return None;
    };
    let ExprKind::Var(name) = &expr.kind else {
        return None;
    };
    if e.span != Some(expr.span) || env.is_defined(name) || !env.is_unit(name) {
        return None;
    }
    // spans count characters, not bytes
    let chars: Vec<char> = source.chars().collect();
    let (a, b) = (expr.span.start, expr.span.end);
    if a > b || b > chars.len() || chars[a..b].iter().collect::<String>() != *name {
        return None;
    }
    let fixed: String = chars[..a]
        .iter()
        .copied()
        .chain(format!("1 {name}").chars())
        .chain(chars[b..].iter().copied())
        .collect();
    Some(Fix {
        label: format!("Show the unit: {}", fixed.trim()),
        source: fixed,
    })
}

/// Number part and unit of a result: `15 kN*m`, `3 + 4i`, `[1, 2] m`.
fn value_text(r: &RegionResult) -> String {
    let num = r.display.clone().unwrap_or_default();
    match &r.unit {
        Some(u) if r.imag.is_some() => format!("({num}) {u}"),
        Some(u) => format!("{num} {u}"),
        None => num,
    }
}

/// Fill the value fields of `r` in the worksheet's unit system (SI by default).
fn fill_auto(r: &mut RegionResult, value: &Value, fmt: &FormatOptions) {
    match value.dim().and_then(|d| fmt.units.display(&d)) {
        Some((text, factor)) => fill_value(r, value, factor, Some(text), fmt),
        None => fill_value(r, value, 1.0, value.unit_text(), fmt),
    }
}

/// The two sides of a comparison (or of one in a chain) that differ but are
/// shown alike, written with the digits that tell them apart.
fn equal_when_rounded(env: &Env, expr: &Expr, fmt: &FormatOptions) -> Option<(String, String)> {
    let ExprKind::Binary { op, lhs, rhs } = &expr.kind else {
        return None;
    };
    if *op == BinOp::And {
        return equal_when_rounded(env, lhs, fmt).or_else(|| equal_when_rounded(env, rhs, fmt));
    }
    if !op.is_comparison() {
        return None;
    }
    let (a, b) = (env.eval(lhs).ok()?, env.eval(rhs).ok()?);
    let shown = |v: &Value, fmt: &FormatOptions| {
        let mut r = RegionResult::empty(0, "");
        fill_auto(&mut r, v, fmt);
        r
    };
    let texts = |fmt: &FormatOptions| (value_text(&shown(&a, fmt)), value_text(&shown(&b, fmt)));
    let (x, y) = texts(fmt);
    if x != y || shown(&a, fmt).value? == shown(&b, fmt).value? {
        return None;
    }
    (fmt.decimals + 1..=15)
        .map(|decimals| texts(&FormatOptions { decimals, ..*fmt }))
        .find(|(x, y)| x != y)
}

/// Fill the value fields of `r`, with numbers divided by `factor` (the display unit).
fn fill_value(
    r: &mut RegionResult,
    value: &Value,
    factor: f64,
    unit: Option<String>,
    fmt: &FormatOptions,
) {
    match value {
        Value::Scalar(s) => {
            r.value = Some(s.re / factor);
            r.imag = (!s.is_real()).then_some(s.im / factor);
            r.display = Some(s.format_number(factor, fmt));
        }
        Value::Matrix(m) => {
            let m = &m.tidy();
            let per_element = m.common_dim().is_none();
            r.display = Some(m.format(factor, per_element, fmt));
            r.cells = Some(
                (0..m.rows)
                    .map(|i| {
                        (0..m.cols)
                            .map(|j| cell_text(&m.get(i, j), factor, per_element, fmt))
                            .collect()
                    })
                    .collect(),
            );
            if m.data.iter().all(Scalar::is_real) {
                r.matrix = Some(
                    (0..m.rows)
                        .map(|i| (0..m.cols).map(|j| m.get(i, j).re / factor).collect())
                        .collect(),
                );
            }
        }
    }
    r.unit = unit;
}

/// Split on `;` that are not inside (), [] (so future matrix syntax keeps working).
pub fn split_statements(line: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    for (i, c) in line.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ';' if depth <= 0 => {
                parts.push(&line[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&line[start..]);
    parts
}

#[cfg(test)]
mod tests {
    #[test]
    fn us_customary_units() {
        let r = Worksheet::from_script(
            "q := 2 ksf
q = kPa
w := 1.5 klf
w = kN/m
fahrenheit(20) =
celsius(212) =",
        )
        .recalculate();
        assert_eq!(r[1].display.as_deref(), Some("95.760518"));
        assert_eq!(r[3].display.as_deref(), Some("21.890854"));
        assert_eq!(r[4].display.as_deref(), Some("68"));
        assert_eq!(r[5].display.as_deref(), Some("100"));
    }

    #[test]
    fn unit_system_of_the_worksheet() {
        let mut ws = Worksheet::from_script(
            "F := 12 kN\nM := F*5 m/4\nM =\nM = N*m\nm := 3 kg\nσ := F/(100 mm)^2 =",
        );
        ws.format.units = crate::units::UnitSystem::KnM;
        let r = ws.recalculate();
        let shown = |i: usize| {
            format!(
                "{} {}",
                r[i].display.clone().unwrap(),
                r[i].unit.clone().unwrap_or_default()
            )
        };
        assert_eq!(shown(0), "12 kN");
        assert_eq!(shown(2), "15 kN*m");
        assert_eq!(shown(3), "15000 N*m", "a typed unit wins");
        assert_eq!(shown(4), "3 kg", "mass stays SI");
        assert_eq!(shown(5), "1200 kPa");
        // a matrix whose cells have different units: each cell in the system
        let mut mixed = Worksheet::from_script("v := [12 kN; 3 m] =");
        mixed.format.units = crate::units::UnitSystem::KnM;
        assert_eq!(
            mixed.recalculate()[0].display.as_deref(),
            Some("[12 kN; 3 m]")
        );
        ws.format.units = crate::units::UnitSystem::NMm;
        let r = ws.recalculate();
        assert_eq!(r[5].display.as_deref(), Some("1.2"));
        assert_eq!(r[5].unit.as_deref(), Some("MPa"));
        // saved with the worksheet, and absent when SI
        let json = serde_json::to_string(&ws).unwrap();
        assert!(json.contains("\"units\":\"n_mm\""), "{json}");
        let back: Worksheet = serde_json::from_str(&json).unwrap();
        assert_eq!(back.format.units, crate::units::UnitSystem::NMm);
        assert!(
            !serde_json::to_string(&Worksheet::new())
                .unwrap()
                .contains("units")
        );
    }

    #[test]
    fn define_and_show() {
        let r = Worksheet::from_script(
            "F := 12 kN\nM := F*5 m/4 = kN*m\nx := 2 + 3 =\nM =\ny := (1 == 1) =",
        )
        .recalculate();
        assert_eq!(r[1].kind, ResultKind::Eval);
        assert_eq!(r[1].name.as_deref(), Some("M"));
        assert_eq!(
            (r[1].display.as_deref(), r[1].unit.as_deref()),
            (Some("15"), Some("kN*m"))
        );
        assert_eq!(r[1].text.as_deref(), Some("M := F*5 m/4 = 15 kN*m"));
        assert_eq!(r[2].display.as_deref(), Some("5"));
        assert_eq!(
            r[3].display.as_deref(),
            Some("15000"),
            "M is defined for later regions"
        );
        assert_eq!(
            r[4].display.as_deref(),
            Some("OK"),
            "'==' compares; only a lone '=' shows the value"
        );
        // errors point into the original source
        let r = Worksheet::from_script("x := 2 m = kN").recalculate();
        assert_eq!(r[0].kind, ResultKind::Error);
        let span = r[0].error.as_ref().unwrap().span.unwrap();
        assert!("x := 2 m = kN"[span.start..].starts_with("kN"), "{span:?}");
        let r = Worksheet::from_script("f(t) := t^2 =").recalculate();
        assert_eq!(r[0].kind, ResultKind::Error);
    }

    #[test]
    fn chained_comparisons() {
        let v = |src: &str| {
            let r = Worksheet::from_script(src).recalculate();
            let r = r.last().unwrap();
            r.value.ok_or_else(|| r.error.clone().unwrap().message)
        };
        assert_eq!(v("x := 1; 0 < x < 2 ="), Ok(1.0));
        assert_eq!(v("x := 5; 0 < x < 2 ="), Ok(0.0));
        assert_eq!(v("x := -1; 0 < x < 2 ="), Ok(0.0));
        assert_eq!(v("s := 100 mm; 25 mm <= s <= 150 mm ="), Ok(1.0));
        assert_eq!(v("s := 200 mm; 25 mm <= s <= 150 mm ="), Ok(0.0));
        assert_eq!(v("s := 20 mm; 25 mm <= s <= 150 mm < 1 m ="), Ok(0.0));
        assert_eq!(v("1 < 2 < 3 < 4 ="), Ok(1.0));
        assert_eq!(v("1 < 2 < 3 < 3 ="), Ok(0.0));
        assert!(
            v("s := 20 mm; 0 < s < 1 m =")
                .unwrap_err()
                .contains("units")
        );
        // in brackets the answer (0 or 1) is compared
        assert_eq!(v("x := 5; (0 < x) == 1 ="), Ok(1.0));
        assert_eq!(v("x := 5; (0 < x) < 2 ="), Ok(1.0));
        // printed as typed
        for s in [
            "0 < x < 2",
            "(0 < x) < 2",
            "a <= b + 1 < c == d",
            "x < (a < b)",
        ] {
            assert_eq!(parse_expression(s).unwrap().to_string(), s);
        }
        // and one condition of a solve block, or two
        assert_eq!(v("x := 1; given; x^2 == 4; -5 < x < 0; find(x)"), Ok(-2.0));
    }

    #[test]
    fn a_failed_check_that_looks_equal_says_why() {
        let ws = Worksheet::from_script(
            "η := 1.0000001; η <= 1 =; c := η <= 1 =; 0 < η <= 1 =; η <= 0.5 =; 1 < 1 =; η >= 1 =",
        );
        let r = ws.recalculate();
        let note = Some("NOT OK because of digits that are not shown: 1.0000001 and 1");
        for r in &r[1..=3] {
            assert_eq!(r.warning.as_deref(), note, "{:?}", r.text);
        }
        for r in &r[4..=6] {
            assert_eq!(r.warning, None, "{:?}", r.text);
        }
        // with units, as they are shown
        let ws = Worksheet::from_script("M := 15.0000001 kN*m; M <= 15 kN*m =");
        assert_eq!(ws.recalculate()[1].check, Some(false));
    }

    #[test]
    fn tan_has_no_value_at_a_right_angle() {
        let ws = Worksheet::from_script(
            "tan(90 deg) =; tan(270 deg) =; tan(-pi/2) =; tan(89.999 deg) =; tan(45 deg) =; tan(0) =; tan(pi) =",
        );
        let r = ws.recalculate();
        for r in &r[..3] {
            assert!(r.error.is_some(), "{:?}", r.text);
        }
        for r in &r[3..] {
            assert!(r.error.is_none(), "{:?}", r.error);
        }
    }

    #[test]
    fn comparisons_are_checks() {
        let ws = Worksheet::from_script(
            "η := 0.8; η <= 1 =; η <= 0.5; c := 0.1 <= η <= 1 =; d := η > 1; d =; c + 1 =; 5 =; c",
        );
        let r = ws.recalculate();
        let checks: Vec<_> = r.iter().map(|r| r.check).collect();
        let (yes, no) = (Some(true), Some(false));
        assert_eq!(checks, [None, yes, no, yes, None, None, None, None, None]);
        assert_eq!(r[1].text.as_deref(), Some("η <= 1 = OK"));
        assert_eq!(r[2].text.as_deref(), Some("η <= 0.5 = NOT OK"));
        assert_eq!(r[3].text.as_deref(), Some("c := 0.1 <= η <= 1 = OK"));
        // the value stays a number
        assert_eq!((r[1].value, r[2].value), (Some(1.0), Some(0.0)));
        assert_eq!(r[6].value, Some(2.0));
        // conditions of a solve block and errors are not checks
        let ws = Worksheet::from_script("x := 1; given; x == 3; x > 0; find(x) =; 1 m < 2 s =");
        assert!(ws.recalculate().iter().all(|r| r.check.is_none()));
        // substituted as a number
        let mut ws = Worksheet::from_script("a := 1; c := a < 2 =; c + 1 =");
        ws.regions[2].fsa = true;
        let r = ws.recalculate();
        assert_eq!(r[2].substituted.as_deref(), Some("1 + 1"));
    }

    #[test]
    fn same_content_covers_the_page() {
        let a = Worksheet::from_script("x := 1");
        let mut b = a.clone();
        assert!(a.same_content(&b));
        b.page.landscape = true;
        assert!(!a.same_content(&b));
    }

    #[test]
    fn sections_split_and_exclude() {
        let mut ws = Worksheet::from_script("a := 1\nb := a + 1\nc := b + 1\nc =");
        // rows at 0, 30, 60, 90: a line at 45 puts "c := …" and "c =" in section 1
        assert_eq!(ws.add_section(45.0), Some(1));
        assert_eq!(ws.sections.len(), 2);
        assert_eq!(ws.section_at(0.0), Some(0));
        assert_eq!(ws.section_at(60.0), Some(1));
        assert_eq!(
            ws.recalculate().last().unwrap().display.as_deref(),
            Some("3")
        );
        // leave the top section out: the rest has nothing to build on
        ws.sections[0].excluded = true;
        let r = ws.recalculate();
        assert_eq!(r.len(), 2, "excluded regions give no results");
        assert_eq!(r[0].kind, ResultKind::Error);
        // a new line inside an excluded section stays excluded
        assert_eq!(ws.add_section(15.0), Some(1));
        assert!(ws.sections[1].excluded);
        ws.remove_section(1);
        assert_eq!(ws.sections.len(), 2);
        ws.remove_section(1);
        assert!(ws.sections.is_empty(), "one section left = no sections");
        // saved and loaded with the worksheet
        ws.add_section(45.0);
        ws.sections[1].collapsed = true;
        let back = crate::document::from_json(&crate::document::to_json(&ws)).unwrap();
        assert_eq!(back.sections, ws.sections);
    }

    #[test]
    fn redefinitions_warn_or_fail_when_strict() {
        let mut ws =
            Worksheet::from_script("x := 2\nx := 3\ny := x + 1\ne := 5\nm := 1\nsin(t) := t\nx =");
        let r = ws.recalculate();
        assert_eq!(r[0].warning, None, "a first definition is fine");
        assert!(
            r[1].warning
                .as_deref()
                .unwrap()
                .contains("already defined above")
        );
        assert_eq!(r[1].kind, ResultKind::Define, "only a warning");
        assert_eq!(r[2].warning, None);
        assert!(
            r[3].warning
                .as_deref()
                .unwrap()
                .contains("built-in constant")
        );
        assert_eq!(
            r[4].warning, None,
            "a variable may share its name with a unit"
        );
        assert!(
            r[5].warning
                .as_deref()
                .unwrap()
                .contains("built-in function")
        );
        assert_eq!(r[6].display.as_deref(), Some("3"));
        // a function named like a unit does not hide the unit
        let r = Worksheet::from_script(
            "h(a) := a + 1
h(1) =
t := 2 h",
        )
        .recalculate();
        assert_eq!(r[0].warning, None);
        assert_eq!(r[1].display.as_deref(), Some("2"));

        ws.strict_names = true;
        let r = ws.recalculate();
        assert_eq!(r[1].kind, ResultKind::Error);
        assert!(r[1].error.as_ref().unwrap().message.contains("strict"));
        assert_eq!(
            r[6].display.as_deref(),
            Some("2"),
            "the rejected definition is not used"
        );
    }

    #[test]
    fn variables_and_units_share_names() {
        // A the variable and A the ampere side by side
        let r = Worksheet::from_script(
            "A := 300 mm^2\nI := 2 A\nF := 10 kN\nσ := F/A = MPa\nI = A\nB =",
        )
        .recalculate();
        assert!(
            r.iter()
                .take(5)
                .all(|r| r.error.is_none() && r.warning.is_none()),
            "{r:?}"
        );
        assert_eq!(r[3].display.as_deref(), Some("33.333333"));
        assert_eq!(r[4].display.as_deref(), Some("2"));
        // a unit on its own is not a value
        let r = Worksheet::from_script("m =").recalculate();
        assert!(r[0].error.as_ref().unwrap().message.contains("not defined"));
        let env = Worksheet::from_script("x := 1").env_before(u64::MAX);
        assert!(!env.is_defined("A") && env.is_defined("x") && env.is_defined("sin"));
    }

    #[test]
    fn lone_unit_says_why_and_offers_a_fix() {
        // regions from an older worksheet that showed a unit on its own
        let ws = Worksheet::from_script("A =\nkN = lbf\nA := 2\nA =\nµm =");
        let r = ws.recalculate();
        let e = r[0].error.as_ref().unwrap();
        assert!(e.message.contains("'A' is not defined"), "{}", e.message);
        assert!(
            e.message.contains("ampere") && e.message.contains("0.2.0"),
            "{}",
            e.message
        );
        let fix = r[0].fix.as_ref().unwrap();
        assert_eq!(fix.source, "1 A =");
        assert_eq!(fix.label, "Show the unit: 1 A =");
        // a prefixed unit; the display unit after = is kept
        assert!(r[1].error.as_ref().unwrap().message.contains("kilonewton"));
        assert_eq!(r[1].fix.as_ref().unwrap().source, "1 kN = lbf");
        // once A is a variable, `A =` is fine and there is nothing to fix
        assert!(r[3].error.is_none() && r[3].fix.is_none(), "{:?}", r[3]);
        // spans count characters, not bytes (µ is two bytes)
        assert!(r[4].error.as_ref().unwrap().message.contains("micrometre"));
        assert_eq!(r[4].fix.as_ref().unwrap().source, "1 µm =");
        // leading spaces stay where they are
        let env = Env::new();
        let stmt = parse_statement("  A =").unwrap().unwrap();
        let e = env.clone().exec(&stmt).unwrap_err();
        assert_eq!(
            lone_unit_fix(&env, &stmt, "  A =", &e).unwrap().source,
            "  1 A ="
        );
        // the fixed text calculates
        let fixed = Worksheet::from_script("1 A =\n1 kN = lbf").recalculate();
        assert!(fixed.iter().all(|r| r.error.is_none()), "{fixed:?}");
        assert_eq!(fixed[1].display.as_deref(), Some("224.808943"));
        // other errors have no fix, and the JSON leaves the field out
        let other = Worksheet::from_script("y + 1 =\nB_x =").recalculate();
        assert!(
            other.iter().all(|r| r.error.is_some() && r.fix.is_none()),
            "{other:?}"
        );
        assert!(!serde_json::to_string(&other).unwrap().contains("\"fix\""));
        assert!(serde_json::to_string(&r).unwrap().contains("\"fix\""));
    }

    #[test]
    fn env_before_a_region() {
        let ws = Worksheet::from_script("a := 1\nb := 2\nc := 3");
        let ids = ws.evaluation_order();
        let env = ws.env_before(ids[2]);
        assert!(env.is_known("a") && env.is_known("b") && !env.is_known("c"));
        assert!(env.is_known("m") && env.is_known("sin") && !env.is_known("zz"));
    }

    use super::*;

    #[test]
    fn order_is_top_to_bottom_then_left_to_right() {
        let mut ws = Worksheet::new();
        // Placed out of order on purpose.
        ws.add_math(0.0, 60.0, "c := a + b");
        ws.add_math(200.0, 0.0, "b := 2");
        ws.add_math(0.0, 0.0, "a := 1");
        ws.add_math(0.0, 90.0, "c =");
        let res = ws.recalculate();
        assert_eq!(res.last().unwrap().value, Some(3.0));
        assert_eq!(res[0].input, "a := 1");
    }

    #[test]
    fn definition_below_use_is_an_error() {
        let ws = Worksheet::from_script("y := x + 1\nx := 2");
        let res = ws.recalculate();
        assert_eq!(res[0].kind, ResultKind::Error);
        assert_eq!(res[1].kind, ResultKind::Define);
    }

    #[test]
    fn errors_do_not_stop_later_regions() {
        let ws = Worksheet::from_script("a := 1/0; b := 4; b*2 =");
        let res = ws.recalculate();
        assert_eq!(res.len(), 3);
        assert_eq!(res[0].kind, ResultKind::Error);
        assert_eq!(res[2].display.as_deref(), Some("8"));
    }

    #[test]
    fn script_with_comments_and_functions() {
        let ws = Worksheet::from_script(
            "# Beam midspan moment\nF := 12000; L := 5\nM(F, L) := F*L/4\nM(F, L) =",
        );
        let res = ws.recalculate();
        let last = res.last().unwrap();
        assert_eq!(last.display.as_deref(), Some("15000"));
        assert_eq!(last.text.as_deref(), Some("M(F, L) = 15000"));
        assert_eq!(
            res.iter()
                .filter(|r| r.kind == ResultKind::Function)
                .count(),
            1
        );
    }

    #[test]
    fn split_respects_brackets() {
        assert_eq!(
            split_statements("a := 1; f(x;y)"),
            vec!["a := 1", " f(x;y)"]
        );
    }

    #[test]
    fn results_carry_units() {
        let ws = Worksheet::from_script(
            "F := 12 kN
L := 5 m
M := F*L/4
M = kN*m
M =
F/(2 m)^2 = MPa",
        );
        let res = ws.recalculate();
        assert_eq!(res[0].text.as_deref(), Some("F := 12000 N"));
        assert_eq!(res[3].text.as_deref(), Some("M = 15 kN*m"));
        assert_eq!(res[3].unit.as_deref(), Some("kN*m"));
        assert_eq!(res[4].text.as_deref(), Some("M = 15000 N*m"));
        assert_eq!(res[5].display.as_deref(), Some("0.003"));
    }

    #[test]
    fn matrix_and_complex_results() {
        let ws = Worksheet::from_script(
            "A := [1, 2; 3, 4]
A*2 =
v := [1; 2] m
v = mm
z := 3 + 4i
z*2 =",
        );
        let res = ws.recalculate();
        assert_eq!(res[1].display.as_deref(), Some("[2, 4; 6, 8]"));
        assert_eq!(res[1].matrix, Some(vec![vec![2.0, 4.0], vec![6.0, 8.0]]));
        assert_eq!(res[1].cells.as_ref().unwrap()[1][0], "6");
        assert_eq!(res[3].text.as_deref(), Some("v = [1000; 2000] mm"));
        assert_eq!(res[5].text.as_deref(), Some("z*2 = 6 + 8i"));
        assert_eq!((res[5].value, res[5].imag), (Some(6.0), Some(8.0)));
    }

    #[test]
    fn fsa_substitution() {
        let mut ws = Worksheet::new();
        ws.add_math(0.0, 0.0, "F := 12 kN");
        ws.add_math(0.0, 30.0, "L := 5 m");
        ws.add_math(0.0, 60.0, "q := F/L");
        let m = ws.add_math(0.0, 90.0, "M := F*L/4");
        let s = ws.add_math(0.0, 120.0, "q*L^2/8 = kN*m");
        let v = ws.add_math(0.0, 150.0, "M =");
        let k = ws.add_math(0.0, 180.0, "t := sum(L, 1..3, L)");
        for r in ws.regions.iter_mut() {
            r.fsa = true;
        }
        let res = ws.recalculate();
        let sub = |id: u64| {
            res.iter()
                .find(|r| r.id == id)
                .and_then(|r| r.substituted.clone())
        };
        assert_eq!(sub(m).as_deref(), Some("12 kN*5 m/4"));
        // a calculated value is written as its result, in its unit
        assert_eq!(sub(s).as_deref(), Some("2400 (N/m)*(5 m)^2/8"));
        // a lone variable, and names bound inside sum(), are left alone
        assert_eq!(sub(v), None);
        assert_eq!(sub(k), None);
    }

    #[test]
    fn names_before_only_parses() {
        // f(40) would take ages (and recurse deeply) if it were evaluated
        // regions placed directly: from_script would calculate them to lay them out
        let mut ws = Worksheet::new();
        for (i, src) in [
            "f(n) := if(n <= 1, 1, f(n-1) + f(n-2))",
            "x := f(40)",
            "y := 5 m = mm",
            "z := 1",
        ]
        .iter()
        .enumerate()
        {
            ws.add_math(0.0, i as f32 * 40.0, *src);
        }
        let last = ws.evaluation_order()[3];
        let t = std::time::Instant::now();
        let env = ws.names_before(last);
        assert!(t.elapsed().as_millis() < 50);
        assert!(env.is_known("f") && env.is_known("x") && env.is_known("y") && !env.is_known("z"));
    }
}
