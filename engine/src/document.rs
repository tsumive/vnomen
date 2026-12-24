//! Worksheet files.
//!
//! A `.vnomen` file is JSON: a small header (`"app": "vNomen"`, `"file_version"`)
//! followed by the worksheet itself (regions with their positions and source
//! text, plots, number format). Results are not stored; they are recalculated
//! on load, so a file is always consistent with the engine that opens it.
//! Plain-text scripts (one statement per line, as `vnomen-cli run` takes) load too.

use crate::worksheet::Worksheet;
use serde::{Deserialize, Serialize};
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

#[derive(Serialize)]
struct FileOut<'a> {
    app: &'static str,
    file_version: u32,
    #[serde(flatten)]
    sheet: &'a Worksheet,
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
    let ws = &ws;
    let out = FileOut {
        app: "vNomen",
        file_version: version_of(ws),
        sheet: ws,
    };
    serde_json::to_string_pretty(&out).expect("a worksheet always serializes")
}

/// Read `.vnomen` JSON.
pub fn from_json(text: &str) -> Result<Worksheet, String> {
    let header: Header =
        serde_json::from_str(text).map_err(|e| format!("not a vNomen file: {e}"))?;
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
    let mut ws: Worksheet =
        serde_json::from_str(text).map_err(|e| format!("the file is damaged: {e}"))?;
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
