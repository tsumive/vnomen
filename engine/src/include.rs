//! `include "materials.vnomen"`: the definitions of another worksheet.
//!
//! That worksheet is calculated on its own (from the top, reading its files
//! from its own folder), then its variables, functions and units are added
//! under their own names at this point of the page. Included worksheets can
//! include others; going round in a circle is an error.
//!
//! The parsed file is kept until it changes on disk, so typing stays fast.

use crate::error::{MathError, Span};
use crate::eval::Env;
use crate::format::FormatOptions;
use crate::parser::parse_statement;
use crate::worksheet::{RegionKind, RegionResult, ResultKind, Worksheet, split_define_show};
use crate::{Stmt, document};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// How deep worksheets can include each other.
const MAX_DEPTH: usize = 12;
/// Parsed files kept.
const MAX_KEPT: usize = 64;

/// A definition an included worksheet brought in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Definition {
    pub name: String,
    pub kind: DefinitionKind,
    /// `f_c`, `E_c(f)`, `tonf`
    pub head: String,
    /// Its value with the unit, or the body of a function.
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DefinitionKind {
    Variable,
    Function,
    Unit,
}

/// When a file was last changed, and its size; `None`: it cannot be read.
pub type Stamp = Option<(SystemTime, u64)>;

pub fn stamp(path: &Path) -> Stamp {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// The file an `include` names: relative to `base` (the worksheet's folder) or
/// absolute. The ending `.vnomen` may be left out.
pub fn resolve(file: &str, base: Option<&Path>) -> Result<PathBuf, String> {
    let file = file.trim();
    if file.is_empty() {
        return Err("include needs a file name: include \"materials.vnomen\"".into());
    }
    let p = Path::new(file);
    let path = match base {
        _ if p.is_absolute() => p.to_path_buf(),
        Some(b) => b.join(p),
        None => {
            return Err(format!(
                "save the worksheet first: '{file}' is looked for in the worksheet's folder (or give the full path)"
            ));
        }
    };
    if path.extension().is_none() && !path.is_file() {
        return Ok(path.with_extension(document::EXTENSION));
    }
    Ok(path)
}

/// One path for a file however it was written, to compare files.
fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// The worksheet in `path`, read again only when the file changed.
fn sheet(path: &Path) -> Result<Arc<Worksheet>, String> {
    type Kept = HashMap<PathBuf, (Stamp, Arc<Worksheet>)>;
    static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
    let now = stamp(path);
    if now.is_none() || path.is_dir() {
        return Err(format!("there is no file '{}'", path.display()));
    }
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let kept = kept.get_or_insert_with(HashMap::new);
    if let Some((then, ws)) = kept.get(path)
        && *then == now
    {
        return Ok(ws.clone());
    }
    let ws = Arc::new(document::load(path)?);
    if kept.len() >= MAX_KEPT {
        kept.clear();
    }
    kept.insert(path.to_path_buf(), (now, ws.clone()));
    Ok(ws)
}

/// The file name in `include "…"`, if `source` is one.
pub fn file_of(source: &str) -> Option<String> {
    match parse_statement(source) {
        Ok(Some(Stmt::Include { file, .. })) => Some(file),
        _ => None,
    }
}

/// Run `include "file"` against `env`; what it brought in goes into `r`.
pub(crate) fn run(
    env: &mut Env,
    r: &mut RegionResult,
    file: &str,
    span: Span,
    fmt: &FormatOptions,
) {
    match add(env, r, file, fmt) {
        Ok(()) => {}
        Err(message) => {
            r.kind = ResultKind::Error;
            r.error = Some(MathError {
                message,
                span: Some(span),
            });
        }
    }
}

fn add(env: &mut Env, r: &mut RegionResult, file: &str, fmt: &FormatOptions) -> Result<(), String> {
    let path = resolve(file, env.base_dir.as_deref())?;
    let sheet = sheet(&path)?;
    let name = name_of(&path);
    let own = real(&path);
    if let Some(at) = env.include_chain.iter().position(|p| *p == own) {
        let mut round: Vec<String> = env.include_chain[at..].iter().map(|p| name_of(p)).collect();
        round.push(name);
        return Err(format!(
            "these worksheets include each other: {}",
            round.join(" → ")
        ));
    }
    if env.include_chain.len() >= MAX_DEPTH {
        return Err(format!(
            "worksheets include each other more than {MAX_DEPTH} deep"
        ));
    }
    let mut inner = Env::new();
    inner.base_dir = Some(document::folder_of(&path));
    inner.include_chain = env.include_chain.clone();
    inner.include_chain.push(own);
    let (results, inner, shown) = sheet.run_in(inner, fmt);
    let definitions = definitions(&results);
    let replaced = env.replaced_by(&inner);
    if env.strict_names && !replaced.is_empty() {
        return Err(format!(
            "{name} defines names already in use: {} (strict names)",
            some_of(&replaced)
        ));
    }
    env.absorb(inner);
    env.included_values.extend(shown);
    r.name = None;
    r.kind = ResultKind::Include;
    r.text = Some(format!("include {name}: {}", counted(&definitions)));
    r.included = Some(definitions);
    // the rest is still brought in, as below an error in this worksheet
    if let Some(bad) = results.iter().find(|x| x.kind == ResultKind::Error) {
        let message = bad.error.as_ref().map_or("", |e| e.message.as_str());
        let n = results
            .iter()
            .filter(|x| x.kind == ResultKind::Error)
            .count();
        let what = if n == 1 {
            "an error".to_string()
        } else {
            format!("{n} errors, the first")
        };
        return Err(format!(
            "{name} has {what} in '{}': {message}",
            bad.input.trim()
        ));
    }
    let failed: usize = results.iter().map(RegionResult::failed_checks).sum();
    if !replaced.is_empty() {
        r.warning = Some(format!(
            "{name} replaces {} defined above",
            some_of(&replaced)
        ));
    } else if failed > 0 {
        r.warning = Some(format!(
            "{name}: {failed} check{} NOT OK",
            if failed == 1 { "" } else { "s" }
        ));
    }
    Ok(())
}

fn some_of(names: &[String]) -> String {
    let mut s = names
        .iter()
        .take(4)
        .map(|n| format!("'{n}'"))
        .collect::<Vec<_>>()
        .join(", ");
    if names.len() > 4 {
        s += &format!(" and {} more", names.len() - 4);
    }
    s
}

/// `3 variables, 1 function`
pub fn counted(definitions: &[Definition]) -> String {
    let parts: Vec<String> = [
        (DefinitionKind::Variable, "variable"),
        (DefinitionKind::Function, "function"),
        (DefinitionKind::Unit, "unit"),
    ]
    .into_iter()
    .filter_map(|(kind, word)| {
        let n = definitions.iter().filter(|d| d.kind == kind).count();
        (n > 0).then(|| format!("{n} {word}{}", if n == 1 { "" } else { "s" }))
    })
    .collect();
    if parts.is_empty() {
        "no definitions".into()
    } else {
        parts.join(", ")
    }
}

/// What the regions of a worksheet define, the last definition of each name.
fn definitions(results: &[RegionResult]) -> Vec<Definition> {
    let mut out: Vec<Definition> = Vec::new();
    let mut push = |d: Definition| {
        out.retain(|o| o.name != d.name || o.kind != d.kind);
        out.push(d);
    };
    for r in results {
        if let Some(inner) = &r.included {
            inner.iter().cloned().for_each(&mut push);
        }
        let Some(name) = &r.name else { continue };
        let (head, body) = r.input.split_once(":=").unwrap_or((name, ""));
        let kind = match r.kind {
            ResultKind::Function => DefinitionKind::Function,
            ResultKind::Define if head.trim_start().starts_with("unit ") => DefinitionKind::Unit,
            ResultKind::Define | ResultKind::Eval => DefinitionKind::Variable,
            _ => continue,
        };
        push(Definition {
            name: name.clone(),
            kind,
            head: match kind {
                DefinitionKind::Function => head.trim().to_string(),
                _ => name.clone(),
            },
            value: match kind {
                DefinitionKind::Function => body.trim().to_string(),
                _ => r.answer_text(),
            },
        });
    }
    out
}

/// Note the names `include "file"` brings in, without calculating anything
/// (see [`Worksheet::names_before`]). Files that cannot be read add nothing.
pub(crate) fn declare(env: &mut Env, file: &str) {
    let Ok(path) = resolve(file, env.base_dir.as_deref()) else {
        return;
    };
    let own = real(&path);
    if env.include_chain.contains(&own) || env.include_chain.len() >= MAX_DEPTH {
        return;
    }
    let Ok(sheet) = sheet(&path) else { return };
    let base = env.base_dir.replace(document::folder_of(&path));
    env.include_chain.push(own);
    sheet.declare_in(env, None);
    env.include_chain.pop();
    env.base_dir = base;
}

/// A statement's effect on the known names, without calculating it.
pub(crate) fn declare_statement(env: &mut Env, source: &str) {
    // `x := 5 m = kN`: the definition is the part before the shown unit
    let def = split_define_show(source).map_or(source, |(def, _, _)| def);
    match parse_statement(def) {
        Ok(Some(Stmt::Assign { name, .. } | Stmt::FnDef { name, .. })) => env.declare(name),
        Ok(Some(Stmt::UnitDef { name, .. })) => env.declare_unit(name),
        Ok(Some(Stmt::Include { file, .. })) => declare(env, &file),
        _ => {}
    }
}

/// Every file `ws` includes, and those they include, each once. Files that do
/// not exist are listed too: they may appear.
pub fn files(ws: &Worksheet) -> Vec<PathBuf> {
    fn walk(ws: &Worksheet, base: Option<&Path>, out: &mut Vec<PathBuf>) {
        for r in &ws.regions {
            let RegionKind::Math { source } = &r.kind else {
                continue;
            };
            // a quick look first: this runs over every region
            if !source.trim_start().starts_with("include") || ws.is_excluded(r.y) {
                continue;
            }
            let Some(path) = file_of(source).and_then(|f| resolve(&f, base).ok()) else {
                continue;
            };
            if out.contains(&path) || out.len() >= MAX_KEPT {
                continue;
            }
            out.push(path.clone());
            if let Ok(inner) = sheet(&path) {
                walk(&inner, Some(&document::folder_of(&path)), out);
            }
        }
    }
    let mut out = Vec::new();
    walk(ws, ws.base_dir.as_deref(), &mut out);
    out
}

/// `to` as written in a worksheet in folder `from`: relative where they share
/// a drive, with `/` between folders (which Windows reads too).
pub fn relative(to: &Path, from: Option<&Path>) -> String {
    let slashes = |p: &Path| p.to_string_lossy().replace('\\', "/");
    let Some(from) = from else {
        return slashes(to);
    };
    let (a, b): (Vec<_>, Vec<_>) = (from.components().collect(), to.components().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    if same == 0 {
        return slashes(to);
    }
    let mut out = PathBuf::new();
    for _ in same..a.len() {
        out.push("..");
    }
    out.extend(&b[same..]);
    slashes(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for one test, removed at the end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("vnomen-{name}-{}", std::process::id()));
            std::fs::create_dir_all(dir.join("sub")).unwrap();
            Folder(dir)
        }

        fn write(&self, name: &str, text: &str) -> PathBuf {
            let path = self.0.join(name);
            let ws = Worksheet::from_script(text);
            document::save(&path, &ws).unwrap();
            path
        }

        fn run(&self, text: &str) -> Vec<RegionResult> {
            let mut ws = Worksheet::from_script(text);
            ws.base_dir = Some(self.0.clone());
            ws.recalculate()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn message(r: &RegionResult) -> &str {
        r.error.as_ref().map_or("", |e| e.message.as_str())
    }

    #[test]
    fn definitions_come_in_under_their_names() {
        let f = Folder::new("include");
        f.write(
            "mat.vnomen",
            "f_c := 28 MPa\nk := 4700\nE(f) := k*sqrt(f/MPa)*MPa\nunit bar_ := 100 kPa\nf_c + 1 MPa =",
        );
        let r = f.run("include \"mat.vnomen\"\nE(f_c) = GPa\nx := 2 bar_\ns := f_c*2 =");
        assert_eq!(r[0].kind, ResultKind::Include, "{:?}", r[0].error);
        assert_eq!(
            r[0].text.as_deref(),
            Some("include mat.vnomen: 2 variables, 1 function, 1 unit")
        );
        assert_eq!(r[1].display.as_deref(), Some("24.870062"));
        assert!(r.iter().all(|r| r.error.is_none()));
        // the ending can be left out
        assert_eq!(f.run("include \"mat\"")[0].kind, ResultKind::Include);
        // substitution writes an included value as it was typed there
        let mut ws = Worksheet::from_script("include \"mat\"\nN := f_c*2 m^2");
        ws.base_dir = Some(f.0.clone());
        ws.regions[1].fsa = true;
        let r = ws.recalculate();
        assert_eq!(r[1].substituted.as_deref(), Some("28 MPa*2 m^2"));
        // names are known without calculating
        let env = ws.names_before(u64::MAX);
        assert!(env.is_known("f_c") && env.is_known("E") && env.is_known("bar_"));
    }

    #[test]
    fn paths_and_changes() {
        let f = Folder::new("paths");
        f.write("sub/a.vnomen", "include \"b.vnomen\"\na := 2*b");
        let b = f.write("sub/b.vnomen", "b := 5");
        let sheet = "include \"sub/a.vnomen\"\na + b =";
        assert_eq!(f.run(sheet)[1].display.as_deref(), Some("15"));
        let mut ws = Worksheet::from_script(sheet);
        ws.base_dir = Some(f.0.clone());
        assert_eq!(files(&ws).len(), 2);
        let before = stamp(&b);
        f.write("sub/b.vnomen", "b := 50");
        assert_ne!(stamp(&b), before);
        assert_eq!(f.run(sheet)[1].display.as_deref(), Some("150"));

        assert_eq!(relative(&b, Some(&f.0)), "sub/b.vnomen");
        assert_eq!(
            relative(&f.0.join("c.vnomen"), Some(&f.0.join("sub"))),
            "../c.vnomen"
        );
        let mut unsaved = Worksheet::from_script("include \"x.vnomen\"");
        unsaved.base_dir = None;
        assert!(message(&unsaved.recalculate()[0]).starts_with("save the worksheet first"));
    }

    #[test]
    fn errors_name_the_file() {
        let f = Folder::new("errors");
        assert!(message(&f.run("include \"none.vnomen\"")[0]).starts_with("there is no file"));
        f.write("bad.vnomen", "a := 1\nb := q + 1");
        let r = f.run("include \"bad.vnomen\"\na =");
        assert_eq!(
            message(&r[0]),
            "bad.vnomen has an error in 'b := q + 1': 'q' is not defined"
        );
        assert_eq!(r[1].display.as_deref(), Some("1"));

        // round in a circle, also from the file itself
        let one = f.write("one.vnomen", "include \"two.vnomen\"");
        f.write("two.vnomen", "include \"one.vnomen\"");
        let r = document::load(&one).unwrap().recalculate();
        assert!(
            message(&r[0]).ends_with(
                "these worksheets include each other: one.vnomen → two.vnomen → one.vnomen"
            ),
            "{}",
            message(&r[0])
        );
        document::load(&one).unwrap().names_before(u64::MAX);
        files(&document::load(&one).unwrap());

        // a name in use: a warning when its value changes, an error when strict
        f.write("m.vnomen", "f := 5\ng := 1\n2 < 1 =");
        let r = f.run("f := 4\ng := 1\ninclude \"m\"\nf =");
        assert_eq!(
            r[2].warning.as_deref(),
            Some("m.vnomen replaces 'f' defined above")
        );
        assert_eq!(r[3].display.as_deref(), Some("5"));
        let r = f.run("include \"m\"");
        assert_eq!(r[0].warning.as_deref(), Some("m.vnomen: 1 check NOT OK"));
        let mut ws = Worksheet::from_script("f := 4\ninclude \"m\"");
        (ws.base_dir, ws.strict_names) = (Some(f.0.clone()), true);
        assert_eq!(ws.recalculate()[1].kind, ResultKind::Error);
    }
}
