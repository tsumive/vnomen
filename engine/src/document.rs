//! Worksheet files.
//!
//! A `.vnomen` file is JSON: a small header (`"app": "vNomen"`, `"file_version"`)
//! followed by the worksheet itself (regions with their positions and source
//! text, plots, number format). Results are not stored; they are recalculated
//! on load, so a file is always consistent with the engine that opens it.
//! Plain-text scripts (one statement per line, as `vnomen-cli run` takes) load too.

use crate::unknown;
use crate::worksheet::Worksheet;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

/// The newest file version this program reads. Bumped when a change would make
/// older versions misread a file; [`version_of`] says what a worksheet needs.
pub const FILE_VERSION: u32 = 2;
pub const EXTENSION: &str = "vnomen";
/// Extension of worksheets saved before the app was named vNomen (RustMath).
pub const OLD_EXTENSION: &str = "rmath";
/// The `"app"` tag older files carry.
const OLD_APP: &str = "RustMath";

/// A worksheet file (by its extension), as opposed to a plain-text script.
pub fn is_sheet_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION) || e.eq_ignore_ascii_case(OLD_EXTENSION))
}

/// The version `ws` is saved as: the oldest that shows it correctly, so that
/// worksheets without newer features still open in older programs.
pub fn version_of(ws: &Worksheet) -> u32 {
    // before version 2, a plot's axis units and second y-axis were left out
    // without a word, so its curves would read wrong
    let new = ws.regions.iter().any(|r| match &r.kind {
        crate::RegionKind::Plot(p) => {
            !p.form.is_curve()
                || p.right.contains(&true)
                || [&p.x_unit, &p.y_unit, &p.y2_unit]
                    .iter()
                    .any(|u| !u.trim().is_empty())
        }
        crate::RegionKind::Table(_) => true,
        _ => false,
    });
    if new { 2 } else { 1 }
}

/// A step that brings the JSON of a worksheet from file version `.0` to `.0 + 1`.
type Step = (u32, fn(&mut Value));

/// What changed between file versions. An old file goes through all steps from
/// its version on before it is read, so that only this list knows old formats.
/// Empty so far: version 2 only added to version 1.
const STEPS: &[Step] = &[];

/// Bring `sheet` from version `from` up to date.
fn migrate(sheet: &mut Value, from: u32, steps: &[Step]) {
    for (version, step) in steps {
        if *version >= from {
            step(sheet);
        }
    }
}

struct FileOut<'a>(&'a Worksheet);

impl Serialize for FileOut<'_> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut version = version_of(self.0);
        if !self.0.unknown_fields().is_empty() {
            // what is not known here may need the version it came with
            version = version.max(self.0.file_version);
        }
        let header = [("app", "vNomen".into()), ("file_version", version.into())];
        unknown::write_sheet(self.0, &header, s)
    }
}

#[derive(Deserialize)]
struct Header {
    #[serde(default)]
    app: Option<String>,
    #[serde(default)]
    file_version: Option<u32>,
}

/// The worksheet as `.vnomen` JSON (pretty-printed, so files diff well in git).
pub fn to_json(ws: &Worksheet) -> String {
    // a position that is not a number would make a file nothing can read
    let mut ws = ws.clone();
    ws.repair_numbers();
    serde_json::to_string_pretty(&FileOut(&ws)).expect("a worksheet always serializes")
}

/// Read `.vnomen` JSON.
pub fn from_json(text: &str) -> Result<Worksheet, String> {
    read(text, STEPS)
}

fn read(text: &str, steps: &[Step]) -> Result<Worksheet, String> {
    let mut sheet: Value =
        serde_json::from_str(text).map_err(|e| format!("not a vNomen file: {e}"))?;
    let header = Header::deserialize(&sheet).map_err(|e| format!("not a vNomen file: {e}"))?;
    if let Some(app) = &header.app
        && app != "vNomen"
        && app != OLD_APP
    {
        return Err(format!("this file was made by '{app}', not vNomen"));
    }
    if let Some(v) = header.file_version
        && v > FILE_VERSION
    {
        return Err(format!(
            "this file needs a newer vNomen (file version {v}, this one reads {FILE_VERSION})"
        ));
    }
    // files made by hand may leave the version out: they follow the newest description
    let version = header.file_version.unwrap_or(FILE_VERSION);
    migrate(&mut sheet, version, steps);
    let unknown = unknown::of_sheet(&sheet);
    let mut ws: Worksheet = serde_json::from_value(sheet).map_err(|e| {
        let e = e.to_string();
        if unknown::is_from_newer(&e) {
            format!("this file needs a newer vNomen: {e}")
        } else {
            format!("the file is damaged: {e}")
        }
    })?;
    ws.unknown = unknown;
    ws.file_version = header.file_version.unwrap_or(0);
    ws.renumber_doubles();
    ws.repair_numbers();
    Ok(ws)
}

/// A worksheet from file text: `.vnomen` JSON, or a plain-text script.
pub fn parse(text: &str) -> Result<Worksheet, String> {
    if text.trim_start().starts_with('{') {
        from_json(text)
    } else {
        Ok(Worksheet::from_script(text))
    }
}

pub fn load(path: &Path) -> Result<Worksheet, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut ws = parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    ws.base_dir = Some(folder_of(path));
    ws.path = Some(path.to_path_buf());
    Ok(ws)
}

/// The folder a worksheet file is in (`.` for a bare file name): where
/// `READCSV` looks for its files.
pub fn folder_of(path: &Path) -> std::path::PathBuf {
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => std::path::PathBuf::from("."),
    }
}

/// Write `content` to `path` through a temporary file, so a failed write never
/// leaves a half-written file behind.
pub fn write_atomic(path: &Path, content: impl AsRef<[u8]>) -> Result<(), String> {
    let content = content.as_ref();
    let failed = |e: &dyn std::fmt::Display| format!("cannot write {}: {e}", path.display());
    // renaming over a read-only file works on Linux and macOS: ask first
    if std::fs::metadata(path).is_ok_and(|m| m.permissions().readonly()) {
        return Err(failed(&"the file is read-only"));
    }
    let tmp = path.with_extension("tmp~");
    std::fs::write(&tmp, content)
        .and_then(|()| std::fs::rename(&tmp, path))
        .map_err(|e| {
            // a full disk leaves a part of it
            let _ = std::fs::remove_file(&tmp);
            failed(&e)
        })
}

pub fn save(path: &Path, ws: &Worksheet) -> Result<(), String> {
    write_atomic(path, to_json(ws))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plot::PlotSpec;

    #[test]
    fn roundtrip() {
        let mut ws = Worksheet::from_script("a := 2 m\nf(x) := x^2\nf(a) =\ndiff(x^3, x) ->");
        ws.add_text(0.0, 200.0, "note");
        ws.add_plot(0.0, 240.0, PlotSpec::new(&["f(x)"], -1.0, 1.0));
        ws.format.decimals = 3;
        let json = to_json(&ws);
        assert!(json.contains("\"app\": \"vNomen\"") && json.contains("\"file_version\": 1"));
        let back = from_json(&json).unwrap();
        assert_eq!(back.regions, ws.regions);
        assert_eq!(back.format, ws.format);
        assert_eq!(back.recalculate(), ws.recalculate());
        // ids keep growing after a load
        let mut back = back;
        let id = back.add_math(0.0, 0.0, "1");
        assert!(ws.regions.iter().all(|r| r.id < id));
    }

    #[test]
    fn a_read_only_file_is_kept() {
        let dir = std::env::temp_dir().join(format!("vnomen-คาน é {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("สะพาน à.vnomen");
        let ws = Worksheet::from_script("a := 2");
        save(&path, &ws).unwrap();
        assert_eq!(load(&path).unwrap().regions, ws.regions);

        let writable = std::fs::metadata(&path).unwrap().permissions();
        let mut locked = writable.clone();
        locked.set_readonly(true);
        std::fs::set_permissions(&path, locked).unwrap();
        let e = save(&path, &Worksheet::from_script("a := 3")).unwrap_err();
        assert!(e.contains("cannot write") && e.contains("read-only"), "{e}");
        assert_eq!(load(&path).unwrap().regions, ws.regions);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no leftovers");
        std::fs::set_permissions(&path, writable).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_other_files() {
        assert!(
            from_json("{\"app\": \"Other\"}")
                .unwrap_err()
                .contains("Other")
        );
        assert!(
            from_json("{\"app\": \"vNomen\", \"file_version\": 99, \"regions\": []}")
                .unwrap_err()
                .contains("newer")
        );
        assert!(from_json("[1, 2]").is_err());
        // a plain script is a worksheet too; a minimal JSON file needs only regions
        assert_eq!(parse("x := 1\nx =").unwrap().regions.len(), 2);
        assert_eq!(parse("{\"regions\": []}").unwrap().regions.len(), 0);
    }

    /// A file with something unknown in every place that can hold fields.
    const NEWER: &str = r#"{
      "app": "vNomen", "file_version": 2, "glow": {"a": [1, null]},
      "format": {"decimals": 3, "sci_above": 1e12, "sci_below": 1e-4, "glow": 1},
      "page": {"glow": 2}, "report": {"title": "T", "glow": 3}, "text_default": {"glow": 4},
      "sections": [{"y": 0, "title": "A"}, {"y": 500, "glow": 5}],
      "regions": [
        {"id": 1, "x": 0.1, "y": 0, "glow": 6, "kind": {"type": "math", "source": "a := 2", "glow": 7}},
        {"id": 2, "x": 0, "y": 30, "kind": {"type": "text", "text": "ab\ncd", "format": {"glow": 8,
          "runs": [{"start": 0, "end": 1, "bold": true, "glow": 9}, {"start": 3, "end": 4, "italic": true}],
          "paragraphs": [{}, {"align": "right", "glow": 10}]}}},
        {"id": 3, "x": 0, "y": 60, "kind": {"type": "plot", "traces": ["x"], "x_min": 0, "x_max": 1,
          "glow": 11, "surface": {"glow": 12}, "number_font": {"glow": 13}}},
        {"id": 4, "x": 0, "y": 90, "kind": {"type": "table", "cells": [["1", "2"]], "glow": 14,
          "columns": [{"width": 50}, {"width": 60, "glow": 15}]}},
        {"id": 5, "x": 0, "y": 600, "kind": {"type": "image", "format": "png", "data": "", "width": 9,
          "height": 9, "glow": 16}}]}"#;

    /// Every value of a field `glow`, wherever it is.
    fn glows(v: &Value) -> Vec<String> {
        let mut out = Vec::new();
        match v {
            Value::Object(o) => {
                for (k, v) in o {
                    if k == "glow" {
                        out.push(v.to_string());
                    } else {
                        out.extend(glows(v));
                    }
                }
            }
            Value::Array(a) => out.extend(a.iter().flat_map(glows)),
            _ => {}
        }
        out.sort();
        out
    }

    fn saved_glows(ws: &Worksheet) -> Vec<String> {
        glows(&serde_json::from_str(&to_json(ws)).unwrap())
    }

    #[test]
    fn what_is_not_known_is_kept() {
        let ws = from_json(NEWER).unwrap();
        let all = glows(&serde_json::from_str(NEWER).unwrap());
        assert_eq!(all.len(), 17);
        assert_eq!(saved_glows(&ws), all);
        let json = to_json(&ws);
        assert!(json.contains("\"x\": 0.1,"), "{json}");
        let back = from_json(&json).unwrap();
        assert!(back.same_content(&ws));
        assert_eq!(to_json(&back), json);
        let names = ws.unknown_fields();
        assert_eq!(names.len(), 14, "{names:?}");
        assert!(names.contains(&"glow".into()));
        assert!(names.contains(&"regions.kind.format.runs.glow".into()));

        // a file without anything unknown has none, whatever it leaves out
        let plain = r#"{"regions": [{"id": 0, "x": 0, "y": 0, "fsa": false,
            "kind": {"type": "text", "text": "a", "format": {"runs": []}}}], "next_id": 7}"#;
        assert!(from_json(plain).unwrap().unknown_fields().is_empty());
    }

    #[test]
    fn unknown_fields_go_where_their_thing_goes() {
        let start = from_json(NEWER).unwrap();
        let gone = |ws: &Worksheet, want: &[&str]| {
            let left = saved_glows(ws);
            let mut gone = saved_glows(&start);
            gone.retain(|g| !left.contains(g));
            assert_eq!(gone, want);
        };
        // moving and editing keep them, deleting takes them along
        let mut ws = start.clone();
        ws.regions[0].y = 77.0;
        ws.sections[1].y = 510.0;
        if let crate::RegionKind::Math { source } = &mut ws.regions[0].kind {
            *source = "b := 3".into();
        }
        gone(&ws, &[]);
        ws.remove(1);
        gone(&ws, &["6", "7"]);
        // a copy has them too
        let mut ws = start.clone();
        let copy = ws.regions[0].clone();
        ws.add_copy(&copy);
        assert_eq!(saved_glows(&ws).len(), 19);
        // of another kind of region: only those of the region itself
        let mut ws = start.clone();
        ws.regions[0].kind = crate::RegionKind::Text {
            text: "a".into(),
            format: Default::default(),
        };
        gone(&ws, &["7"]);
        // an entry of a list is found again after a move, not after a change
        let mut ws = start.clone();
        let crate::RegionKind::Table(t) = &mut ws.regions[3].kind else {
            panic!()
        };
        t.columns.swap(0, 1);
        let json = to_json(&ws);
        gone(&ws, &[]);
        let v: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["regions"][3]["kind"]["columns"][0]["glow"], 15);
        let crate::RegionKind::Table(t) = &mut ws.regions[3].kind else {
            panic!()
        };
        t.columns[0].width = 61.0;
        gone(&ws, &["15"]);
    }

    #[test]
    fn what_cannot_be_kept_needs_a_newer_version() {
        let region =
            |kind: &str| format!(r#"{{"regions": [{{"id": 0, "x": 0, "y": 0, "kind": {kind}}}]}}"#);
        for (kind, what) in [
            (r#"{"type": "video", "url": "x"}"#, "region `video`"),
            (
                r#"{"type": "plot", "traces": ["x"], "x_min": 0, "x_max": 1, "form": "globe"}"#,
                "globe",
            ),
        ] {
            let e = from_json(&region(kind)).unwrap_err();
            assert!(
                e.contains("needs a newer vNomen") && e.contains(what),
                "{e}"
            );
        }
        let e = from_json(&region(r#"{"type": "math"}"#)).unwrap_err();
        assert!(e.contains("damaged: region 1: missing field"), "{e}");
    }

    #[test]
    fn an_unknown_part_keeps_the_version_of_its_file() {
        let text = |more: &str| format!(r#"{{"file_version": 2, "regions": []{more}}}"#);
        assert!(to_json(&from_json(&text("")).unwrap()).contains("\"file_version\": 1"));
        let kept = to_json(&from_json(&text(", \"glow\": 1")).unwrap());
        assert!(kept.contains("\"file_version\": 2"));
    }

    #[test]
    fn old_files_are_brought_up_to_date() {
        // as if version 1 had written "source" as "formula", and version 2 "deg" for "°"
        let steps: &[Step] = &[
            (1, |v| {
                for r in v["regions"].as_array_mut().into_iter().flatten() {
                    let formula = r["kind"]["formula"].take();
                    r["kind"] = serde_json::json!({ "type": "math", "source": formula });
                }
            }),
            (2, |v| {
                for r in v["regions"].as_array_mut().into_iter().flatten() {
                    let s = r["kind"]["source"].as_str().unwrap_or_default();
                    r["kind"]["source"] = s.replace("deg", "°").into();
                }
            }),
        ];
        let file = |version: u32, field: &str| {
            format!(
                r#"{{"file_version": {version}, "regions": [
                {{"id": 0, "x": 0, "y": 0, "kind": {{"type": "math", "{field}": "90 deg ="}}}}]}}"#
            )
        };
        for text in [file(1, "formula"), file(2, "source")] {
            let ws = read(&text, steps).unwrap();
            assert!(to_json(&ws).contains("90 ° ="), "{text}");
            assert!(ws.unknown_fields().is_empty());
        }
        // the real steps are in order and end at the version now written
        assert!(STEPS.is_sorted_by_key(|s| s.0));
        assert!(STEPS.iter().all(|s| (1..FILE_VERSION).contains(&s.0)));
    }

    #[test]
    fn what_is_saved_can_be_opened() {
        let text = r#"{"regions":[{"id":0,"x":1e39,"y":-1e39,"kind":{"type":"math","source":"1/3 ="}}],
            "format":{"decimals":100000,"sci_above":1e12,"sci_below":1e-4}}"#;
        let ws = from_json(text).unwrap();
        assert!(ws.regions[0].x.is_finite() && ws.regions[0].y.is_finite());
        let shown = ws.recalculate()[0].display.clone().unwrap();
        assert!(shown.starts_with("0.33333333333333"), "{shown}");
        let mut bad = ws.clone();
        bad.regions[0].y = f32::NAN;
        assert_eq!(from_json(&to_json(&bad)).unwrap().regions.len(), 1);
    }

    #[test]
    fn doubled_ids_get_their_own() {
        let region = |id: u64, y: u32, src: &str| {
            format!(r#"{{"id":{id},"x":0,"y":{y},"kind":{{"type":"math","source":"{src}"}}}}"#)
        };
        let max = u64::MAX;
        let text = format!(
            r#"{{"next_id":{max},"regions":[{},{},{},{},{}]}}"#,
            region(3, 0, "a := 2"),
            region(3, 30, "a + 1 ="),
            region(max, 60, "a + 2 ="),
            region(4, 90, "a + 3 ="),
            region((1 << 53) - 2, 120, "a + 4 ="),
        );
        let mut ws = from_json(&text).unwrap();
        assert_eq!(ws.renumbered, 2);
        let shown: Vec<_> = ws.recalculate().into_iter().map(|r| r.display).collect();
        let want = ["2", "3", "4", "5", "6"].map(|v| Some(v.to_string()));
        assert_eq!(shown, want);
        // the first with an id keeps it
        assert_eq!((ws.regions[0].id, ws.regions[3].id), (3, 4));
        ws.regions.pop();
        let new = ws.add_math(0.0, 150.0, "1");
        assert_eq!(ws.regions.iter().filter(|r| r.id == new).count(), 1);
        assert_eq!(from_json(&to_json(&ws)).unwrap().renumbered, 0);
    }

    #[test]
    fn atomic_write() {
        let dir = std::env::temp_dir().join(format!("vnomen-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sheet.vnomen");
        let ws = Worksheet::from_script("x := 5\nx^2 =");
        save(&path, &ws).unwrap();
        assert_eq!(load(&path).unwrap().regions, ws.regions);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn opens_files_from_before_the_rename() {
        let ws =
            from_json("{\"app\": \"RustMath\", \"file_version\": 1, \"regions\": []}").unwrap();
        assert!(ws.regions.is_empty());
        assert!(
            is_sheet_file(Path::new("old.rmath"))
                && is_sheet_file(Path::new("new.vnomen"))
                && !is_sheet_file(Path::new("s.txt"))
        );
    }
}
