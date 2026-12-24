//! Worksheets of every release still open, and still give the results that
//! release gave: tests/archive, made by tools/archive.py.
//!
//! A result may change only to correct an error. It is then listed in
//! [`CHANGED`] with the reason, and named in the changelog.

use engine::{RegionResult, document};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// `(input, field, last release with the old one, why)`.
const CHANGED: &[(&str, &str, &str, &str)] = &[
    // since 0.4.0 a comparison shows its verdict; its value is 1 or 0 as before
    ("x > 2 =", "display", "0.3.0", "`OK` instead of `1`"),
    ("x <= 2 =", "display", "0.3.0", "`NOT OK` instead of `0`"),
    ("x == 3 =", "display", "0.3.0", "`OK` instead of `1`"),
    ("F >= 10 kN =", "display", "0.3.0", "`OK` instead of `1`"),
];

fn releases() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/archive");
    let mut all: Vec<_> = (std::fs::read_dir(root).unwrap())
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    all.sort();
    all
}

/// Numbers that differ only in the last digits, as between two processors, are
/// the same; text has to be equal.
fn same(old: &Value, new: &Value) -> bool {
    match (old, new) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1e-6)
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        _ => old == new,
    }
}

fn version_number(v: &str) -> Vec<u32> {
    v.split('.').map(|n| n.parse().unwrap()).collect()
}

/// Every field of the old result that is different now.
fn compare(release: &str, sheet: &str, old: &Value, new: &Value, out: &mut Vec<String>) {
    let input = old["input"].as_str().unwrap();
    // what was an error may work now
    if old.get("error").is_some() {
        return;
    }
    let explained = |name: &str| {
        CHANGED.iter().any(|(what, field, last, _)| {
            (*what, *field) == (input, name) && version_number(release) <= version_number(last)
        })
    };
    let differs = |field: &str, a: &Value, b: &Value| {
        format!("{release} {sheet}: `{input}` {field}: {a} → {b}")
    };
    if let Some(e) = new.get("error").filter(|e| !e.is_null()) {
        return out.push(differs("error", &Value::Null, &e["message"]));
    }
    for (field, a) in old.as_object().unwrap() {
        let b = &new[field.as_str()];
        match field.as_str() {
            "table" => {
                let (a, b) = (a.as_array().unwrap(), b.as_array().unwrap());
                assert_eq!(a.len(), b.len(), "{release} {sheet}");
                for (a, b) in a.iter().zip(b) {
                    assert_eq!((&a["row"], &a["col"]), (&b["row"], &b["col"]));
                    compare(release, sheet, &a["result"], &b["result"], out);
                }
            }
            "plot" => {
                for (range, a) in a.as_object().unwrap() {
                    if !same(a, &b[range.as_str()]) {
                        out.push(differs(range, a, &b[range.as_str()]));
                    }
                }
            }
            name if same(a, b) || explained(name) => {}
            _ => out.push(differs(field, a, b)),
        }
    }
}

fn as_json(results: &[RegionResult]) -> HashMap<u64, Value> {
    (results.iter())
        .map(|r| (r.id, serde_json::to_value(r).unwrap()))
        .collect()
}

#[test]
fn old_worksheets_keep_their_results() {
    let (mut sheets, mut results) = (0, 0);
    let mut different = Vec::new();
    for folder in releases() {
        let release = folder.file_name().unwrap().to_str().unwrap();
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if !document::is_sheet_file(&path) {
                continue;
            }
            let name = path.file_stem().unwrap().to_str().unwrap();
            let ws = document::load(&path).unwrap();
            assert!(
                ws.unknown_fields().is_empty() && ws.renumbered == 0,
                "{release} {name}: {:?}",
                ws.unknown_fields()
            );
            let now = ws.recalculate();
            let new = as_json(&now);
            let old = std::fs::read_to_string(path.with_extension("json")).unwrap();
            let old: Vec<Value> = serde_json::from_str(&old).unwrap();
            for old in &old {
                match new.get(&old["id"].as_u64().unwrap()) {
                    Some(new) => compare(release, name, old, new, &mut different),
                    None => different.push(format!("{release} {name}: no result for {old}")),
                }
            }
            sheets += 1;
            results += old.len();

            // saved by this version and opened again: nothing is lost
            let saved = document::to_json(&ws);
            let mut again = document::parse(&saved).unwrap();
            assert_eq!(document::to_json(&again), saved, "{release} {name}");
            again.base_dir = ws.base_dir.clone();
            again.path = ws.path.clone();
            assert_eq!(as_json(&again.recalculate()), new, "{release} {name}");
        }
    }
    // the folder is where it should be
    assert!(sheets >= 60 && results >= 2000, "{sheets}, {results}");
    assert!(
        different.is_empty(),
        "{} of {results} results changed\n{}",
        different.len(),
        different.join("\n")
    );
}
