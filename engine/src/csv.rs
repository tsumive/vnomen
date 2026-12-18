//! `READCSV("data.csv")`: a matrix from a CSV file.
//!
//! - The path is relative to the worksheet's folder (or absolute).
//! - The separator is found from the file: `,`, `;` or a tab. With `;` a
//!   comma inside a number is its decimal point (`1,5`), as spreadsheets in
//!   many countries write it.
//! - Rows at the top that are not numbers (headings) are skipped; an empty
//!   cell is NaN.
//! - A cell may carry a unit, as vNomen writes it: `12 kN`, `300 mm^2`.
//!
//! The file is read on every recalculation, so a changed file shows at once.
//! Reading a local file is the only thing this does: vNomen still makes no
//! network connections.

use crate::value::{MAX_ELEMENTS, Matrix, Scalar};
use std::path::{Path, PathBuf};

/// Largest file READCSV reads.
const MAX_BYTES: u64 = 32 * 1024 * 1024;

pub fn read(path: &str, base: Option<&Path>) -> Result<Matrix, String> {
    let file = resolve(path, base)?;
    let meta = std::fs::metadata(&file)
        .map_err(|e| format!("cannot read '{}': {}", file.display(), reason(&e)))?;
    if meta.len() > MAX_BYTES {
        return Err(format!("'{}' is larger than 32 MB", file.display()));
    }
    let bytes = std::fs::read(&file)
        .map_err(|e| format!("cannot read '{}': {}", file.display(), reason(&e)))?;
    let text = String::from_utf8(bytes)
        .or_else(|e| {
            // Windows-1252 / Latin-1 files from older spreadsheets
            Ok::<String, String>(e.into_bytes().iter().map(|&b| b as char).collect())
        })
        .unwrap_or_default();
    parse(&text).map_err(|m| format!("{}: {m}", file.display()))
}

fn reason(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "no such file".into(),
        std::io::ErrorKind::PermissionDenied => "permission denied".into(),
        _ => e.to_string(),
    }
}

fn resolve(path: &str, base: Option<&Path>) -> Result<PathBuf, String> {
    let p = Path::new(path.trim());
    if path.trim().is_empty() {
        return Err("READCSV needs a file name".into());
    }
    if p.is_absolute() {
        return Ok(p.to_path_buf());
    }
    match base {
        Some(b) => Ok(b.join(p)),
        None => Err(format!(
            "save the worksheet first: '{path}' is read from the worksheet's folder (or give the full path)"
        )),
    }
}

/// The CSV text as a matrix.
pub fn parse(text: &str) -> Result<Matrix, String> {
    let text = text.trim_start_matches('\u{feff}');
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let sep = separator(&lines);
    let decimal_comma = sep != ',';
    let mut rows: Vec<Vec<Scalar>> = Vec::new();
    for (n, line) in lines.iter().enumerate() {
        let cells = split(line, sep);
        let parsed: Vec<Option<Scalar>> = cells.iter().map(|c| cell(c, decimal_comma)).collect();
        if let Some(bad) = parsed.iter().position(Option::is_none) {
            if rows.is_empty() {
                continue; // a heading above the numbers
            }
            return Err(format!(
                "row {}, column {} is not a number: '{}'",
                n + 1,
                bad + 1,
                cells[bad].trim()
            ));
        }
        let row: Vec<Scalar> = parsed.into_iter().flatten().collect();
        if let Some(first) = rows.first()
            && first.len() != row.len()
        {
            return Err(format!(
                "row {} has {} values, but the rows above have {}",
                n + 1,
                row.len(),
                first.len()
            ));
        }
        rows.push(row);
        if rows.len() * rows[0].len() > MAX_ELEMENTS {
            return Err(format!("more than {MAX_ELEMENTS} values"));
        }
    }
    if rows.is_empty() {
        return Err("no rows of numbers found".into());
    }
    let cols = rows[0].len();
    Ok(Matrix::new(rows.len(), cols, rows.concat()))
}

/// `;` or tab when the first lines use it, otherwise `,`.
fn separator(lines: &[&str]) -> char {
    let head = &lines[..lines.len().min(5)];
    let count = |c: char| head.iter().map(|l| l.matches(c).count()).sum::<usize>();
    if count('\t') > 0 {
        '\t'
    } else if count(';') > 0 {
        ';'
    } else {
        ','
    }
}

/// Cells of a line; `"…"` quotes may hold the separator (`""` is a quote).
fn split(line: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == sep && !quoted => out.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    out.push(cur);
    out
}

/// A number, a number with a unit, or empty (NaN). `None`: not a number.
fn cell(text: &str, decimal_comma: bool) -> Option<Scalar> {
    let t = text.trim();
    if t.is_empty() {
        return Some(Scalar::number(f64::NAN));
    }
    let t = if decimal_comma {
        t.replace(',', ".")
    } else {
        t.to_string()
    };
    if let Ok(v) = t.parse::<f64>() {
        return Some(Scalar::number(v));
    }
    // "12 kN": a number followed by a unit, nothing else
    let e = crate::parser::parse_expression(&t).ok()?;
    let is_quantity = matches!(&e.kind, crate::ast::ExprKind::Binary { op: crate::ast::BinOp::Mul, lhs, rhs }
        if matches!(lhs.kind, crate::ast::ExprKind::Num(_))
            && matches!(rhs.kind, crate::ast::ExprKind::Unary { op: crate::ast::UnOp::Unit, .. }));
    let negative = matches!(&e.kind, crate::ast::ExprKind::Unary { op: crate::ast::UnOp::Neg, expr }
        if matches!(&expr.kind, crate::ast::ExprKind::Binary { op: crate::ast::BinOp::Mul, lhs, rhs }
            if matches!(lhs.kind, crate::ast::ExprKind::Num(_))
                && matches!(rhs.kind, crate::ast::ExprKind::Unary { op: crate::ast::UnOp::Unit, .. })));
    if !is_quantity && !negative {
        return None;
    }
    crate::eval::Env::new().eval(&e).ok()?.scalar()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(text: &str) -> String {
        match parse(text) {
            Ok(m) => crate::value::Value::Matrix(m).to_string(),
            Err(e) => format!("error: {e}"),
        }
    }

    #[test]
    fn plain_numbers_and_headings() {
        assert_eq!(show("x,y\n1,2\n3,4.5\n"), "[1, 2; 3, 4.5]");
        assert_eq!(
            show("\u{feff}Load table\nh;k\n0;1,0\n100;0,9\n"),
            "[0, 1; 100, 0.9]"
        );
        assert_eq!(show("1\t2\n3\t4"), "[1, 2; 3, 4]");
        assert_eq!(show("\"a, b\",c\n1,2"), "[1, 2]");
        assert_eq!(show("1,,3"), "[1, NaN, 3]");
    }

    #[test]
    fn units_in_cells() {
        assert_eq!(show("12 kN,3 m\n-4 kN,5 m"), "[12000 N, 3 m; -4000 N, 5 m]");
        assert!(show("1,2\n1,x+1").contains("not a number"));
    }

    #[test]
    fn errors() {
        assert!(show("1,2\n3").contains("row 2 has 1 values"));
        assert!(show("1,2\nfoo,3").contains("row 2, column 1 is not a number"));
        assert!(show("a,b\nc,d").contains("no rows of numbers"));
    }

    #[test]
    fn files_next_to_the_worksheet() {
        let dir = std::env::temp_dir().join(format!("vnomen-csv-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("t.csv"), "x,y\n1,10\n2,20\n").unwrap();
        let mut ws = crate::Worksheet::from_script(
            "T := READCSV(\"t.csv\")\nlinterp(col(T, 1), col(T, 2), 1.5) =",
        );
        assert!(
            ws.recalculate()[0]
                .error
                .as_ref()
                .unwrap()
                .message
                .contains("save the worksheet first")
        );
        ws.base_dir = Some(dir.clone());
        let r = ws.recalculate();
        assert_eq!(r[1].display.as_deref(), Some("15"), "{:?}", r[0].error);
        std::fs::write(dir.join("t.csv"), "1,100\n2,200\n").unwrap();
        assert_eq!(
            ws.recalculate()[1].display.as_deref(),
            Some("150"),
            "re-read"
        );
        let mut ws = crate::Worksheet::from_script("READCSV(\"missing.csv\") =");
        ws.base_dir = Some(dir.clone());
        let r = ws.recalculate();
        assert!(
            r[0].error
                .as_ref()
                .unwrap()
                .message
                .contains("no such file")
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
