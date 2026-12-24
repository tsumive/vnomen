//! Table regions: rows of cells that hold text, or a formula that begins with
//! `=` and uses the names defined above the table (`=M_u`, `=M_u = kN*m`,
//! `=η <= 1`). A cell shows its formula's answer; it defines nothing.

use crate::ast::Stmt;
use crate::error::{MathError, Span};
use crate::eval::Env;
use crate::format::FormatOptions;
use crate::mathbox::{self, M};
use crate::parser::parse_statement;
use crate::worksheet::{RegionResult, ResultKind, evaluate_one};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CellAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl CellAlign {
    pub const ALL: [CellAlign; 3] = [CellAlign::Left, CellAlign::Center, CellAlign::Right];

    /// The name in CSS and Word: `left`, `center`, `right`.
    pub fn name(self) -> &'static str {
        match self {
            CellAlign::Left => "left",
            CellAlign::Center => "center",
            CellAlign::Right => "right",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Column {
    /// Width on the page, in points.
    #[serde(default = "default_width")]
    pub width: f32,
    #[serde(default, skip_serializing_if = "is_left")]
    pub align: CellAlign,
}

fn is_left(a: &CellAlign) -> bool {
    *a == CellAlign::Left
}

fn default_width() -> f32 {
    110.0
}

impl Default for Column {
    fn default() -> Self {
        Self {
            width: default_width(),
            align: CellAlign::Left,
        }
    }
}

pub const MIN_COLUMN: f32 = 30.0;
/// Height of a row with one line of text.
pub const ROW_HEIGHT: f32 = 26.0;
/// Most cells a table may have (a paste of a whole spreadsheet is a mistake).
pub const MAX_CELLS: usize = 5000;

/// `{"type": "table", "cells": [["Case", "M"], ["LC1", "=M_1 = kN*m"]]}`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "TableFile")]
pub struct TableSpec {
    /// Rows of cells, all equally long.
    pub cells: Vec<Vec<String>>,
    pub columns: Vec<Column>,
    /// How many rows at the top are headings (repeated on each page in Word).
    pub header_rows: usize,
    pub borders: bool,
}

/// A table as read: rows of any length, columns may be left out.
#[derive(Deserialize)]
pub(crate) struct TableFile {
    cells: Vec<Vec<String>>,
    #[serde(default)]
    columns: Vec<Column>,
    #[serde(default = "one")]
    header_rows: usize,
    #[serde(default = "yes")]
    borders: bool,
}

fn one() -> usize {
    1
}

fn yes() -> bool {
    true
}

impl From<TableFile> for TableSpec {
    fn from(f: TableFile) -> Self {
        let mut t = TableSpec {
            cells: f.cells,
            columns: f.columns,
            header_rows: f.header_rows,
            borders: f.borders,
        };
        t.tidy();
        t
    }
}

/// The answer of a formula cell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CellResult {
    pub row: usize,
    pub col: usize,
    pub result: RegionResult,
}

/// What a cell shows.
pub enum CellView<'a> {
    Text(&'a str),
    Answer(&'a RegionResult),
    Error(&'a str),
}

impl TableSpec {
    pub fn new(rows: usize, cols: usize) -> Self {
        Self {
            cells: vec![vec![String::new(); cols.max(1)]; rows.max(1)],
            columns: vec![Column::default(); cols.max(1)],
            header_rows: 1,
            borders: true,
        }
    }

    /// Make every row as long as the longest, with a column for each cell.
    fn tidy(&mut self) {
        if self.cells.is_empty() {
            self.cells.push(Vec::new());
        }
        let longest = self.cells.iter().map(Vec::len).max().unwrap_or(0);
        let cols = longest.max(self.columns.len()).max(1);
        for row in &mut self.cells {
            row.resize(cols, String::new());
        }
        self.columns.resize(cols, Column::default());
        for c in &mut self.columns {
            if c.width.is_nan() || c.width < MIN_COLUMN {
                c.width = MIN_COLUMN;
            }
        }
        self.header_rows = self.header_rows.min(self.cells.len());
    }

    pub fn rows(&self) -> usize {
        self.cells.len()
    }

    pub fn cols(&self) -> usize {
        self.columns.len()
    }

    pub fn width(&self) -> f32 {
        self.columns.iter().map(|c| c.width).sum()
    }

    pub fn cell(&self, row: usize, col: usize) -> &str {
        self.cells
            .get(row)
            .and_then(|r| r.get(col))
            .map_or("", String::as_str)
    }

    pub fn set(&mut self, row: usize, col: usize, text: String) {
        if let Some(c) = self.cells.get_mut(row).and_then(|r| r.get_mut(col)) {
            *c = text;
        }
    }

    /// Insert an empty row before row `at`.
    pub fn insert_row(&mut self, at: usize) {
        let at = at.min(self.rows());
        self.cells.insert(at, vec![String::new(); self.cols()]);
        if at < self.header_rows {
            self.header_rows += 1;
        }
    }

    /// Insert an empty column before column `at`, like the one beside it.
    pub fn insert_column(&mut self, at: usize) {
        let at = at.min(self.cols());
        let like = self.columns[at.saturating_sub(1)].clone();
        self.columns.insert(at, like);
        for row in &mut self.cells {
            row.insert(at, String::new());
        }
    }

    /// Remove row `at`; the last row stays.
    pub fn remove_row(&mut self, at: usize) {
        if self.rows() > 1 && at < self.rows() {
            self.cells.remove(at);
            if at < self.header_rows {
                self.header_rows -= 1;
            }
        }
    }

    /// Remove column `at`; the last column stays.
    pub fn remove_column(&mut self, at: usize) {
        if self.cols() > 1 && at < self.cols() {
            self.columns.remove(at);
            for row in &mut self.cells {
                row.remove(at);
            }
        }
    }

    /// Put `block` into the cells from (`row`, `col`) on; the table grows when
    /// it does not fit. False when it would get too large.
    pub fn paste(&mut self, row: usize, col: usize, block: &[Vec<String>]) -> bool {
        let wide = block.iter().map(Vec::len).max().unwrap_or(0);
        let rows = self.rows().max(row + block.len());
        let cols = self.cols().max(col + wide);
        if rows.saturating_mul(cols) > MAX_CELLS {
            return false;
        }
        while self.cols() < cols {
            self.insert_column(self.cols());
        }
        while self.rows() < rows {
            self.insert_row(self.rows());
        }
        for (r, line) in block.iter().enumerate() {
            for (c, text) in line.iter().enumerate() {
                self.cells[row + r][col + c] = text.clone();
            }
        }
        true
    }

    /// What cell (`row`, `col`) shows.
    pub fn view<'a>(
        &'a self,
        row: usize,
        col: usize,
        result: Option<&'a RegionResult>,
    ) -> CellView<'a> {
        let text = self.cell(row, col);
        if formula(text).is_none() {
            return CellView::Text(text);
        }
        let answer = result
            .and_then(|r| r.table.as_ref())
            .and_then(|t| t.iter().find(|c| c.row == row && c.col == col))
            .map(|c| &c.result);
        match answer {
            None => CellView::Text(text), // not calculated
            Some(r) => match &r.error {
                Some(e) => CellView::Error(&e.message),
                None => CellView::Answer(r),
            },
        }
    }

    /// The cells as shown, as plain text.
    pub fn shown(&self, result: Option<&RegionResult>) -> Vec<Vec<String>> {
        (0..self.rows())
            .map(|r| {
                (0..self.cols())
                    .map(|c| match self.view(r, c, result) {
                        CellView::Text(t) => t.to_string(),
                        CellView::Answer(a) => a.answer_text(),
                        CellView::Error(e) => format!("⚠ {e}"),
                    })
                    .collect()
            })
            .collect()
    }

    /// Tab-separated text, as spreadsheets paste it.
    pub fn to_tsv(&self, result: Option<&RegionResult>) -> String {
        let quoted = |t: String| {
            if t.contains(['\t', '\n', '"']) {
                format!("\"{}\"", t.replace('"', "\"\""))
            } else {
                t
            }
        };
        self.shown(result)
            .into_iter()
            .map(|row| row.into_iter().map(quoted).collect::<Vec<_>>().join("\t"))
            .collect::<Vec<_>>()
            .join("\r\n")
    }

    /// Roughly how tall it is on the page.
    pub fn estimated_height(&self, result: Option<&RegionResult>) -> f32 {
        let lines = |r: usize, c: usize| -> f32 {
            match self.view(r, c, result) {
                CellView::Answer(a) => a.cells.as_ref().map_or(1.0, |m| m.len() as f32),
                CellView::Text(t) | CellView::Error(t) => {
                    let room = ((self.columns[c].width - 12.0) / 7.0).max(1.0);
                    t.split('\n')
                        .map(|l| (l.chars().count() as f32 / room).ceil().max(1.0))
                        .sum()
                }
            }
        };
        (0..self.rows())
            .map(|r| {
                let n = (0..self.cols()).map(|c| lines(r, c)).fold(1.0, f32::max);
                ROW_HEIGHT + (n - 1.0) * 18.0
            })
            .sum()
    }
}

/// The formula of a cell (`=M_u = kN*m` → `M_u = kN*m`), or `None` for text.
pub fn formula(cell: &str) -> Option<&str> {
    cell.trim()
        .strip_prefix('=')
        .map(str::trim)
        .filter(|f| !f.is_empty())
}

/// Rows of tab-separated text (copied from Excel) as cells; `None` when the
/// text is not a table.
pub fn from_tsv(text: &str) -> Option<Vec<Vec<String>>> {
    let text = text.replace("\r\n", "\n");
    let text = text.strip_suffix('\n').unwrap_or(&text);
    if !text.contains('\t') {
        return None;
    }
    let mut rows = vec![vec![String::new()]];
    let mut chars = text.chars().peekable();
    let mut quoted = false;
    let mut start = true; // at the start of a cell
    while let Some(c) = chars.next() {
        let row = rows.last_mut().expect("a row");
        let cell = row.last_mut().expect("a cell");
        match c {
            // a cell with a line break inside comes in quotes, " doubled
            '"' if start => quoted = true,
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '\t' if !quoted => {
                row.push(String::new());
                start = true;
                continue;
            }
            '\n' if !quoted => {
                rows.push(vec![String::new()]);
                start = true;
                continue;
            }
            c => cell.push(c),
        }
        start = false;
    }
    Some(rows)
}

/// Work out every formula cell with the definitions in `env` (which stays as it is).
pub fn evaluate(env: &Env, id: u64, table: &TableSpec, fmt: &FormatOptions) -> RegionResult {
    let mut env = env.clone();
    let mut cells = Vec::new();
    let mut errors = Vec::new();
    for (row, line) in table.cells.iter().enumerate() {
        for (col, text) in line.iter().enumerate() {
            let Some(src) = formula(text) else { continue };
            let result = match parse_statement(src) {
                // errors in the formula itself are reported by the evaluation
                Ok(Some(Stmt::Eval { .. })) | Ok(None) | Err(_) => {
                    evaluate_one(&mut env, id, src, fmt)
                }
                Ok(Some(_)) => {
                    let mut r = RegionResult::empty(id, src);
                    r.kind = ResultKind::Error;
                    r.error = Some(MathError::new(
                        "a cell can only show a value; define names above the table",
                        Span::new(0, src.len()),
                    ));
                    r
                }
            };
            if let Some(e) = &result.error {
                errors.push(format!(
                    "row {}, column {}: {}",
                    row + 1,
                    col + 1,
                    e.message
                ));
            }
            cells.push(CellResult { row, col, result });
        }
    }
    let mut r = RegionResult::empty(id, "table");
    r.kind = if errors.is_empty() {
        ResultKind::Table
    } else {
        ResultKind::Error
    };
    r.error = (!errors.is_empty()).then(|| MathError {
        message: errors.join("; "),
        span: None,
    });
    r.table = Some(cells);
    let shown = table.shown(Some(&r));
    let lines: Vec<String> = shown.iter().map(|row| row.join(" | ")).collect();
    r.text = Some(lines.join("\n"));
    r
}

/// A cell's answer as math.
pub fn answer(r: &RegionResult) -> M {
    mathbox::answer(r)
}

/// The table as an HTML `<table>`.
pub fn to_html(t: &TableSpec, result: Option<&RegionResult>) -> String {
    use crate::export::escape;
    let line = if t.borders { "1px solid #999" } else { "none" };
    let mut s = format!(
        "<table style=\"border-collapse:collapse;table-layout:fixed;width:{:.0}px\"><colgroup>",
        t.width()
    );
    for c in &t.columns {
        s += &format!("<col style=\"width:{:.0}px\">", c.width);
    }
    s += "</colgroup>";
    for r in 0..t.rows() {
        let tag = if r < t.header_rows { "th" } else { "td" };
        if r == 0 && t.header_rows > 0 {
            s += "<thead>";
        }
        if r == t.header_rows {
            s += "<tbody>";
        }
        s += "<tr>";
        for (c, column) in t.columns.iter().enumerate() {
            let inner = match t.view(r, c, result) {
                CellView::Text(text) => escape(text).replace('\n', "<br>"),
                // inline, so that it follows the alignment of the column
                CellView::Answer(a) => {
                    mathbox::math_element(&answer(a)).replacen(" display=\"block\"", "", 1)
                }
                CellView::Error(e) => {
                    format!("<span style=\"color:#c62828\">⚠ {}</span>", escape(e))
                }
            };
            let fill = if tag == "th" {
                ";background:#f0f2f5"
            } else {
                ""
            };
            s += &format!(
                "<{tag} style=\"border:{line};padding:3px 6px;text-align:{};white-space:normal;overflow-wrap:anywhere{fill}\">{inner}</{tag}>",
                column.align.name()
            );
        }
        s += "</tr>";
        if r + 1 == t.header_rows {
            s += "</thead>";
        }
    }
    if t.rows() > t.header_rows {
        s += "</tbody>";
    }
    s + "</table>"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RegionKind, Worksheet};

    fn sheet(cells: &[&[&str]]) -> Worksheet {
        let mut ws = Worksheet::from_script("M := 15 kN*m; Mn := 12 kN*m");
        let mut t = TableSpec::new(1, 1);
        let rows: Vec<Vec<String>> = cells
            .iter()
            .map(|r| r.iter().map(|c| c.to_string()).collect())
            .collect();
        assert!(t.paste(0, 0, &rows));
        ws.add_table(0.0, 100.0, t);
        ws
    }

    #[test]
    fn cells_hold_text_and_formulas() {
        let ws = sheet(&[
            &["Case", "M", "Check"],
            &["LC <1>", "=M = kN*m", "=M <= Mn"],
            &["2", "=2*M", "=M >= Mn"],
        ]);
        let res = ws.recalculate();
        let r = res.last().unwrap();
        assert_eq!(r.kind, ResultKind::Table);
        let RegionKind::Table(t) = &ws.regions.last().unwrap().kind else {
            panic!("a table");
        };
        let shown = t.shown(Some(r));
        assert_eq!(shown[1], ["LC <1>", "15 kN*m", "NOT OK"]);
        assert_eq!(shown[2][2], "OK");
        assert_eq!((r.checks(), r.failed_checks()), (2, 1));
        let html = to_html(t, Some(r));
        assert!(html.contains("LC &lt;1&gt;") && html.contains("<thead>"));
        assert!(html.contains("NOT OK") && html.contains("<math"));
        // saved and read back; older programs are told they cannot read it
        let json = crate::document::to_json(&ws);
        assert!(json.contains("\"file_version\": 2"));
        let back = crate::document::from_json(&json).unwrap();
        assert_eq!(back.regions, ws.regions);
    }

    #[test]
    fn cells_define_nothing_and_errors_name_the_cell() {
        let mut ws = sheet(&[&["=q := 1", "=nope", "="]]);
        ws.add_math(0.0, 300.0, "q =");
        let res = ws.recalculate();
        let table = &res[2];
        assert_eq!(table.kind, ResultKind::Error);
        let e = &table.error.as_ref().unwrap().message;
        assert!(e.contains("row 1, column 1") && e.contains("row 1, column 2"));
        assert!(e.contains("define names above"), "{e}");
        assert_eq!(table.table.as_ref().unwrap().len(), 2, "'=' alone is text");
        assert_eq!(res[3].kind, ResultKind::Error, "q stays undefined");
    }

    #[test]
    fn rows_and_columns() {
        let mut t = TableSpec::new(2, 2);
        t.set(1, 1, "x".into());
        t.insert_row(1);
        t.insert_column(0);
        assert_eq!((t.rows(), t.cols(), t.cell(2, 2)), (3, 3, "x"));
        t.insert_row(0);
        assert_eq!(t.header_rows, 2);
        t.remove_row(0);
        t.remove_row(1);
        t.remove_column(0);
        assert_eq!((t.header_rows, t.cell(1, 1)), (1, "x"));
        for _ in 0..5 {
            t.remove_row(0);
            t.remove_column(0);
        }
        assert_eq!((t.rows(), t.cols()), (1, 1), "never empty");
        assert!(!t.paste(0, 0, &vec![vec![String::new(); 100]; 100]));
        // rows of different length are evened out
        let t: TableSpec = serde_json::from_str(r#"{"cells": [["a"], ["b", "c"]]}"#).unwrap();
        assert_eq!((t.cols(), t.cell(0, 1), t.header_rows), (2, "", 1));
    }

    #[test]
    fn spreadsheet_text() {
        let rows = from_tsv("a\tb\r\n1\t\"two\nlines \"\"x\"\"\"\r\n").unwrap();
        assert_eq!(rows, [vec!["a", "b"], vec!["1", "two\nlines \"x\""]]);
        assert!(from_tsv("just text\nand more").is_none());
        let mut t = TableSpec::new(1, 1);
        t.paste(0, 0, &rows);
        assert_eq!(from_tsv(&t.to_tsv(None)).unwrap(), rows);
    }
}
