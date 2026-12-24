//! `vnomen-cli serve`: the engine as a long-running process for AI models and scripts.
//!
//! * `--stdio` speaks a small JSON-lines protocol: one request object per line,
//!   one response object per line, e.g.
//!   `{"id":1,"cmd":"eval","expr":"F := 12 kN; F*2 ="}` →
//!   `{"id":1,"ok":true,"result":"24 kN","results":[…]}`.
//! * `--mcp` speaks the Model Context Protocol (JSON-RPC 2.0 over stdio), so an
//!   assistant such as Claude can use vNomen as a tool.
//!
//! Both drive the same [`Session`]: a worksheet kept between requests, so
//! definitions made earlier stay visible to later calculations.

use engine::worksheet::{evaluate_one, region_height, split_statements};
use engine::{
    FormatOptions, PlotSpec, Region, RegionKind, RegionResult, ResultKind, Worksheet, document,
};
use serde_json::{Value as Json, json};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

/// The version of the JSON-lines protocol and of the MCP tools. It goes up when
/// something is removed or changes its meaning, which is not before vNomen 2.0;
/// additions leave it.
pub const PROTOCOL: u32 = 1;

/// Commands of the JSON-lines protocol, with their parameters (for `commands`).
pub const COMMANDS: &[(&str, &str)] = &[
    (
        "eval",
        "expr: statements separated by ';' or newlines — evaluated after the worksheet's definitions, not stored",
    ),
    (
        "define",
        "expr: statements to append to the worksheet (kept for later requests)",
    ),
    (
        "add_region",
        "kind: math|text|plot|table; source | text | traces, x_min, x_max, y_min?, y_max?, styles? (auto|line|dots|both per trace), form? (curve|surface|contour), surface? {z_title, z_unit, z_min, z_max, turn, tilt, mesh, floor, levels, level_count, filled, labels}, x_title?, y_title?, y2_title?, x_unit?, y_unit?, y2_unit?, x_log?, y_log?, y2_log?, right? (per trace: use the second y-axis), labels? (per trace: names of its points, \";\" between them) | cells (rows of texts; a formula cell begins with \"=\"), columns? ([{width, align}]), header_rows?, borders?; x?, y? (points)",
    ),
    (
        "update_region",
        "region_id; source (math) | text (text) | the fields of a plot as in add_region | cells?, columns?, header_rows?, borders? of a table, or one of its cells: row, col (from 1), text | width?, height? of a picture",
    ),
    ("remove_region", "region_id"),
    (
        "list_regions",
        "(none) — every region with its id, position and content",
    ),
    (
        "results",
        "region_id? — results of the whole worksheet, or of one region",
    ),
    (
        "load",
        "path (.vnomen or text script) or text (script / .vnomen JSON)",
    ),
    (
        "save",
        "path? — write the worksheet as .vnomen (default: the file last loaded or saved)",
    ),
    (
        "export",
        "path — write an .html page (2-D math and plots), a .docx Word document (equations) or an .vnomen file",
    ),
    ("set_format", "decimals?, sci_above?, sci_below?, units?"),
    (
        "set_report",
        "project?, title?, author?, date? (null: today), header? and footer? ([left, centre, right], with fields {project} {title} {author} {date} {file} {page} {pages}), standard? (true: the usual layout), header_off?, footer_off? (true: keep the texts but do not show them)",
    ),
    ("reset", "(none) — start an empty worksheet"),
    ("commands", "(none) — this list"),
    ("quit", "(none) — end the session"),
];

#[derive(Default)]
pub struct Session {
    ws: Worksheet,
    file: Option<PathBuf>,
    /// Include sampled plot points in results (large; off by default).
    pub plot_points: bool,
    /// The calculations of one request stop after this time.
    pub timeout: Option<std::time::Duration>,
}

/// Outcome of one command: a JSON object to merge into the response.
type Reply = Result<serde_json::Map<String, Json>, String>;

fn obj(v: Json) -> serde_json::Map<String, Json> {
    match v {
        Json::Object(m) => m,
        _ => serde_json::Map::new(),
    }
}

fn str_param<'a>(req: &'a Json, names: &[&str]) -> Option<&'a str> {
    names
        .iter()
        .find_map(|n| req.get(*n).and_then(Json::as_str))
}

/// What a parameter may be. `null` counts as not given.
#[derive(Clone, Copy, PartialEq)]
enum Is {
    Text,
    Number,
    Whole,
    Flag,
    /// Checked where it is used.
    Other,
}

/// The parameters of each command, besides `cmd` and `id`. Those of a region
/// depend on its kind, see [`check_region`].
const PARAMS: &[(&str, &[(&str, Is)])] = &[
    ("eval", STATEMENTS),
    ("define", STATEMENTS),
    ("remove_region", &[("region_id", Is::Whole)]),
    ("list_regions", &[]),
    ("results", &[("region_id", Is::Whole)]),
    ("load", &[("path", Is::Text), ("text", Is::Text)]),
    ("save", &[("path", Is::Text)]),
    ("export", &[("path", Is::Text)]),
    (
        "set_format",
        &[
            ("decimals", Is::Whole),
            ("sci_above", Is::Number),
            ("sci_below", Is::Number),
            ("units", Is::Text),
        ],
    ),
    (
        "set_report",
        &[
            ("project", Is::Text),
            ("title", Is::Text),
            ("author", Is::Text),
            ("date", Is::Text),
            ("header", Is::Other),
            ("footer", Is::Other),
            ("standard", Is::Flag),
            ("header_off", Is::Flag),
            ("footer_off", Is::Flag),
        ],
    ),
    ("reset", &[]),
    ("commands", &[]),
    ("quit", &[]),
];

/// `expr`; the other two are names from before 1.0.
const STATEMENTS: &[(&str, Is)] = &[
    ("expr", Is::Text),
    ("statements", Is::Text),
    ("source", Is::Text),
];

/// Every parameter of `req` is one of `known` and of its type: a mistyped one
/// that is ignored gives a wrong answer without a word.
fn check_params(req: &Json, known: &[(&str, Is)]) -> Result<(), String> {
    for (name, value) in req.as_object().into_iter().flatten() {
        if name == "cmd" || name == "id" {
            continue;
        }
        let Some((_, is)) = known.iter().find(|(n, _)| n == name) else {
            return Err(unknown_params(std::slice::from_ref(name)));
        };
        let (fits, what) = match is {
            Is::Text => (value.is_string(), "a text"),
            Is::Number => (value.is_number(), "a number"),
            Is::Whole => (value.is_u64(), "a whole number, 0 or more"),
            Is::Flag => (value.is_boolean(), "true or false"),
            Is::Other => (true, ""),
        };
        if !fits && !value.is_null() {
            return Err(format!("parameter '{name}' has to be {what}"));
        }
    }
    Ok(())
}

fn unknown_params(names: &[String]) -> String {
    format!(
        "unknown parameter '{}' (try {{\"cmd\":\"commands\"}})",
        names.join("', '")
    )
}

/// The same for the parameters of a region of this kind, after `own`.
fn check_region(req: &Json, kind: &str, own: &[(&str, Is)]) -> Result<(), String> {
    let by_kind: &[(&str, Is)] = match kind {
        "math" => &[("source", Is::Text), ("expr", Is::Text)],
        "text" => &[("text", Is::Text)],
        "image" => &[("width", Is::Number), ("height", Is::Number)],
        _ => {
            // the fields are those of the file, and reading them checks their types
            let is_own = |name: &str| name == "cmd" || own.iter().any(|(n, _)| *n == name);
            let mut fields = req.clone();
            let mut mine = json!({});
            if let Some(all) = fields.as_object_mut() {
                all.retain(|name, value| {
                    let keep = !is_own(name) && name != "id";
                    if !keep {
                        mine[name.as_str()] = value.clone();
                    }
                    keep
                });
            }
            let mut unknown = engine::unknown::unknown_in(kind, &fields);
            if fields.get("type").is_some() {
                // of a file; here it is `kind`
                unknown.push("type".into());
            }
            if !unknown.is_empty() {
                return Err(unknown_params(&unknown));
            }
            return check_params(&mine, own);
        }
    };
    check_params(req, &[own, by_kind].concat())
}

fn region_id(req: &Json) -> Result<u64, String> {
    req.get("region_id")
        .and_then(Json::as_u64)
        .ok_or_else(|| "this command needs \"region_id\" (a number)".into())
}

/// The value part of a result, e.g. `"15 kN*m"`, `"3*x^2"`, `"[1, 2; 3, 4]"`.
pub fn value_text(r: &RegionResult) -> Option<String> {
    if let Some(s) = &r.symbolic {
        return Some(s.clone());
    }
    let text = r.text.as_deref()?;
    // "M = 15 kN*m" → "15 kN*m"; "F := 12000 N" → "12000 N"
    let after = text
        .rsplit_once(" = ")
        .or_else(|| text.split_once(" := "))
        .map(|(_, v)| v);
    Some(after.unwrap_or(text).to_string())
}

impl Session {
    fn results(&self) -> Vec<RegionResult> {
        self.ws
            .recalculate()
            .into_iter()
            .map(|r| self.trim(r))
            .collect()
    }

    /// Without sampled points a plot result is small (labels, ranges and errors stay).
    fn trim(&self, mut r: RegionResult) -> RegionResult {
        if !self.plot_points
            && let Some(p) = &mut r.plot
        {
            for t in &mut p.traces {
                t.segments.clear();
            }
            if let Some(m) = &mut p.mesh {
                std::sync::Arc::make_mut(m).cells.clear();
            }
        }
        r
    }

    /// Below every region, on the 10-point grid.
    fn bottom(&self) -> f32 {
        let results = self.ws.recalculate();
        self.ws
            .regions
            .iter()
            .map(|r| r.y + region_height(&r.kind, results.iter().find(|x| x.id == r.id)))
            .fold(0.0, f32::max)
    }

    /// Answer one request of the JSON-lines protocol.
    pub fn handle(&mut self, req: &Json) -> Json {
        let cmd = req.get("cmd").and_then(Json::as_str).unwrap_or("");
        let reply = crate::limited(self.timeout, || self.command(cmd, req));
        let mut out = serde_json::Map::new();
        if let Some(id) = req.get("id") {
            out.insert("id".into(), id.clone());
        }
        match reply {
            Ok(body) => {
                // a command that ran but whose math failed reports ok: false with the first error
                let failed = body.get("results").and_then(Json::as_array).and_then(|rs| {
                    rs.iter().find_map(|r| {
                        let e = r.get("error")?;
                        Some(format!(
                            "{}: {}",
                            r.get("input").and_then(Json::as_str).unwrap_or("").trim(),
                            e.get("message")?.as_str()?
                        ))
                    })
                });
                out.insert("ok".into(), json!(failed.is_none()));
                if let Some(e) = failed {
                    out.insert("error".into(), json!(e));
                }
                out.extend(body);
            }
            Err(e) => {
                out.insert("ok".into(), json!(false));
                out.insert("error".into(), json!(e));
            }
        }
        Json::Object(out)
    }

    pub fn command(&mut self, cmd: &str, req: &Json) -> Reply {
        if let Some((_, known)) = PARAMS.iter().find(|(c, _)| *c == cmd) {
            check_params(req, known)?;
        }
        match cmd {
            "eval" => {
                let src = str_param(req, &["expr", "statements", "source"])
                    .ok_or("eval needs \"expr\"")?;
                let (_, mut env) = self.ws.run();
                let results: Vec<RegionResult> = split_statements(src)
                    .into_iter()
                    .filter(|s| !s.trim().is_empty())
                    .enumerate()
                    .map(|(i, s)| evaluate_one(&mut env, i as u64, s.trim(), &self.ws.format))
                    .collect();
                let last = results.iter().rev().find(|r| r.kind != ResultKind::Empty);
                let mut body = json!({ "results": results });
                if let Some(v) = last
                    .filter(|r| r.kind != ResultKind::Error)
                    .and_then(value_text)
                {
                    body["result"] = json!(v);
                }
                Ok(obj(body))
            }
            "define" => {
                let src = str_param(req, &["expr", "statements", "source"])
                    .ok_or("define needs \"expr\"")?;
                let mut y = self.bottom();
                let mut ids = Vec::new();
                for stmt in split_statements(src)
                    .into_iter()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let id = self.ws.add_math(0.0, y, stmt);
                    let r = self.ws.recalculate().into_iter().find(|r| r.id == id);
                    y += region_height(
                        &RegionKind::Math {
                            source: stmt.into(),
                        },
                        r.as_ref(),
                    );
                    ids.push(id);
                }
                let results: Vec<RegionResult> = self
                    .results()
                    .into_iter()
                    .filter(|r| ids.contains(&r.id))
                    .collect();
                Ok(obj(json!({ "region_ids": ids, "results": results })))
            }
            "add_region" => {
                let kind = req.get("kind").and_then(Json::as_str).unwrap_or("math");
                if ["math", "text", "plot", "table"].contains(&kind) {
                    let own = [("kind", Is::Text), ("x", Is::Number), ("y", Is::Number)];
                    check_region(req, kind, &own)?;
                }
                let x = req.get("x").and_then(Json::as_f64).unwrap_or(0.0) as f32;
                let y = match req.get("y").and_then(Json::as_f64) {
                    Some(y) => y as f32,
                    None => self.bottom(),
                };
                let id = match kind {
                    "math" => self.ws.add_math(
                        x,
                        y,
                        str_param(req, &["source", "expr"])
                            .ok_or("a math region needs \"source\"")?,
                    ),
                    "text" => self.ws.add_text(
                        x,
                        y,
                        str_param(req, &["text"]).ok_or("a text region needs \"text\"")?,
                    ),
                    "plot" => {
                        let mut spec: PlotSpec = serde_json::from_value(req.clone())
                            .map_err(|e| format!("plot: {e}"))?;
                        spec.traces.retain(|t| !t.trim().is_empty());
                        if spec.traces.is_empty() {
                            return Err("a plot needs \"traces\", e.g. [\"sin(x)\"]".into());
                        }
                        self.ws.add_plot(x, y, spec)
                    }
                    "table" => {
                        let table = serde_json::from_value(req.clone())
                            .map_err(|e| format!("table: {e} (cells are rows of texts)"))?;
                        self.ws.add_table(x, y, table)
                    }
                    other => {
                        return Err(format!(
                            "unknown region kind '{other}' (math, text, plot or table)"
                        ));
                    }
                };
                let result = self.results().into_iter().find(|r| r.id == id);
                Ok(obj(
                    json!({ "region_id": id, "results": result.into_iter().collect::<Vec<_>>() }),
                ))
            }
            "update_region" => {
                let id = region_id(req)?;
                let region = self
                    .ws
                    .region_mut(id)
                    .ok_or(format!("there is no region {id}"))?;
                let own = [("region_id", Is::Whole)];
                match &region.kind {
                    RegionKind::Math { .. } => check_region(req, "math", &own)?,
                    RegionKind::Text { .. } => check_region(req, "text", &own)?,
                    RegionKind::Plot(_) => check_region(req, "plot", &own)?,
                    RegionKind::Image(_) => check_region(req, "image", &own)?,
                    RegionKind::Table(_) => {
                        let cell = [("row", Is::Whole), ("col", Is::Whole), ("text", Is::Text)];
                        check_region(req, "table", &[&own[..], &cell].concat())?
                    }
                }
                match &mut region.kind {
                    RegionKind::Math { source } => {
                        *source = str_param(req, &["source", "expr"])
                            .ok_or("needs \"source\"")?
                            .into()
                    }
                    RegionKind::Text { text, .. } => {
                        *text = str_param(req, &["text"]).ok_or("needs \"text\"")?.into()
                    }
                    RegionKind::Plot(spec) => {
                        let mut v = serde_json::to_value(&*spec).map_err(|e| e.to_string())?;
                        // every field of a plot; the rest of the request is not its own
                        let fields = req.as_object().into_iter().flatten();
                        for (k, new) in fields
                            .filter(|(k, _)| !["cmd", "id", "region_id"].contains(&k.as_str()))
                        {
                            v[k] = new.clone();
                        }
                        *spec = serde_json::from_value(v).map_err(|e| format!("plot: {e}"))?;
                    }
                    RegionKind::Table(t) => {
                        let mut v = serde_json::to_value(&*t).map_err(|e| e.to_string())?;
                        for k in ["cells", "columns", "header_rows", "borders"] {
                            if let Some(new) = req.get(k) {
                                v[k] = new.clone();
                            }
                        }
                        let mut new: engine::table::TableSpec =
                            serde_json::from_value(v).map_err(|e| format!("table: {e}"))?;
                        // one cell: {"row": 2, "col": 1, "text": "=M"}, counted from 1
                        if let Some(text) = str_param(req, &["text"]) {
                            let at = |k| req.get(k).and_then(Json::as_u64).unwrap_or(0) as usize;
                            let (row, col) = (at("row"), at("col"));
                            if !(1..=new.rows()).contains(&row) || !(1..=new.cols()).contains(&col)
                            {
                                return Err(format!(
                                    "the table has {} rows and {} columns, counted from 1",
                                    new.rows(),
                                    new.cols()
                                ));
                            }
                            new.set(row - 1, col - 1, text.into());
                        } else if req.get("row").or(req.get("col")).is_some() {
                            return Err("\"row\" and \"col\" need \"text\" for the cell".into());
                        }
                        *t = new;
                    }
                    RegionKind::Image(p) => {
                        // only the shown size can be changed here
                        for (k, field) in [("width", &mut p.width), ("height", &mut p.height)] {
                            if let Some(v) = req.get(k).and_then(|v| v.as_f64()) {
                                *field = v as f32;
                            }
                        }
                    }
                }
                // later regions may depend on this one: report them all
                Ok(obj(json!({ "region_id": id, "results": self.results() })))
            }
            "remove_region" => {
                let id = region_id(req)?;
                if !self.ws.regions.iter().any(|r| r.id == id) {
                    return Err(format!("there is no region {id}"));
                }
                self.ws.remove(id);
                Ok(obj(json!({ "region_id": id, "results": self.results() })))
            }
            "list_regions" => {
                let order = self.ws.evaluation_order();
                let regions: Vec<&Region> = order
                    .iter()
                    .filter_map(|id| self.ws.regions.iter().find(|r| r.id == *id))
                    .collect();
                Ok(obj(json!({ "regions": regions })))
            }
            "results" => {
                let results = self.results();
                match req.get("region_id").and_then(Json::as_u64) {
                    Some(id) => {
                        let r = results
                            .into_iter()
                            .find(|r| r.id == id)
                            .ok_or(format!("region {id} has no result"))?;
                        Ok(obj(json!({ "results": [r] })))
                    }
                    None => Ok(obj(json!({ "results": results }))),
                }
            }
            "load" => {
                let (ws, file) = match (str_param(req, &["path"]), str_param(req, &["text"])) {
                    (Some(path), _) => {
                        let p = PathBuf::from(path);
                        let ws = document::load(&p)?;
                        let is_sheet = document::is_sheet_file(&p);
                        (ws, is_sheet.then_some(p))
                    }
                    (None, Some(text)) => (document::parse(text)?, None),
                    _ => return Err("load needs \"path\" or \"text\"".into()),
                };
                self.ws = ws;
                self.file = file;
                let mut body =
                    json!({ "region_count": self.ws.regions.len(), "results": self.results() });
                // regions with the id of another one got a new one
                if self.ws.renumbered > 0 {
                    body["renumbered"] = json!(self.ws.renumbered);
                }
                let unknown = self.ws.unknown_fields();
                if !unknown.is_empty() {
                    body["unknown"] = json!(unknown);
                }
                Ok(obj(body))
            }
            "save" => {
                let path = str_param(req, &["path"])
                    .map(PathBuf::from)
                    .or_else(|| self.file.clone());
                let mut path =
                    path.ok_or("save needs \"path\" (nothing was loaded from a file)")?;
                if path.extension().is_none() {
                    path.set_extension(document::EXTENSION);
                }
                document::save(&path, &self.ws)?;
                self.file = Some(path.clone());
                Ok(obj(
                    json!({ "path": path.display().to_string(), "region_count": self.ws.regions.len() }),
                ))
            }
            "export" => {
                let path = PathBuf::from(
                    str_param(req, &["path"])
                        .ok_or("export needs \"path\" (.html, .docx or .vnomen)")?,
                );
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                let title = self
                    .file
                    .as_deref()
                    .and_then(|p| p.file_stem())
                    .and_then(|s| s.to_str())
                    .unwrap_or("Worksheet");
                let content = match ext.as_str() {
                    "html" | "htm" => {
                        engine::export::to_html(&self.ws, &self.ws.recalculate(), title)
                            .into_bytes()
                    }
                    "docx" => engine::docx::to_docx(
                        &self.ws,
                        &self.ws.recalculate(),
                        title,
                        &crate::svg_png::svg_to_png,
                    ),
                    "vnomen" | "rmath" | "json" => document::to_json(&self.ws).into_bytes(),
                    _ => {
                        return Err(format!(
                            "cannot export to '.{ext}': use .html, .docx or .vnomen"
                        ));
                    }
                };
                document::write_atomic(&path, &content)?;
                Ok(obj(json!({ "path": path.display().to_string() })))
            }
            "set_format" => {
                let mut f = self.ws.format;
                if let Some(d) = req.get("decimals").and_then(Json::as_u64) {
                    f.decimals = d.min(15) as usize;
                }
                if let Some(v) = req.get("sci_above").and_then(Json::as_f64) {
                    f.sci_above = v;
                }
                if let Some(v) = req.get("sci_below").and_then(Json::as_f64) {
                    f.sci_below = v;
                }
                if let Some(u) = req.get("units") {
                    f.units = serde_json::from_value(u.clone()).map_err(|_| {
                        "units must be si, kn_m, n_mm, kip_ft or kip_in".to_string()
                    })?;
                }
                self.ws.format = f;
                Ok(obj(
                    json!({ "format": self.ws.format, "results": self.results() }),
                ))
            }
            "set_report" => {
                // only the given fields change
                let mut now = serde_json::to_value(&self.ws.report).map_err(|e| e.to_string())?;
                for key in [
                    "project",
                    "title",
                    "author",
                    "date",
                    "header",
                    "footer",
                    "header_off",
                    "footer_off",
                ] {
                    if let Some(v) = req.get(key) {
                        now[key] = v.clone();
                    }
                }
                let mut report: engine::Report = serde_json::from_value(now).map_err(|e| {
                    format!("set_report: {e} (header and footer are lists of three texts)")
                })?;
                if req.get("standard").and_then(Json::as_bool) == Some(true) {
                    report.standard_layout();
                }
                self.ws.report = report;
                Ok(obj(json!({ "report": self.ws.report })))
            }
            "reset" => {
                let format: FormatOptions = self.ws.format;
                self.ws = Worksheet::new();
                self.ws.format = format;
                self.file = None;
                Ok(obj(json!({})))
            }
            "commands" | "help" => {
                let list: Vec<Json> = COMMANDS
                    .iter()
                    .map(|(c, p)| json!({ "cmd": c, "params": p }))
                    .collect();
                Ok(obj(json!({
                    "protocol": PROTOCOL,
                    "version": env!("CARGO_PKG_VERSION"),
                    "commands": list,
                })))
            }
            "" => Err("missing \"cmd\" (try {\"cmd\":\"commands\"})".into()),
            other => Err(format!(
                "unknown command '{other}' (try {{\"cmd\":\"commands\"}})"
            )),
        }
    }
}

/// `vnomen-cli serve --stdio`: JSON lines until end of input or `quit`.
pub fn serve_stdio(plot_points: bool, timeout: Option<std::time::Duration>) {
    let mut session = Session {
        plot_points,
        timeout,
        ..Session::default()
    };
    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let (reply, quit) = match serde_json::from_str::<Json>(&line) {
            Ok(req) if req.is_object() => {
                let quit = req
                    .get("cmd")
                    .and_then(Json::as_str)
                    .is_some_and(|c| c == "quit" || c == "exit");
                let reply = if quit {
                    let mut r = json!({ "ok": true });
                    if let Some(id) = req.get("id") {
                        r["id"] = id.clone();
                    }
                    r
                } else {
                    session.handle(&req)
                };
                (reply, quit)
            }
            Ok(_) => (
                json!({ "ok": false, "error": "each line must be a JSON object, e.g. {\"cmd\":\"eval\",\"expr\":\"2+3\"}" }),
                false,
            ),
            Err(e) => (
                json!({ "ok": false, "error": format!("not valid JSON: {e}") }),
                false,
            ),
        };
        if writeln!(stdout, "{reply}")
            .and_then(|_| stdout.flush())
            .is_err()
            || quit
        {
            break;
        }
    }
}

// ───────────────────────────── MCP ─────────────────────────────

/// Versions of the Model Context Protocol this server speaks, newest first. What
/// it uses of them (tools that answer with text and structured content) is the
/// same in all.
const MCP_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// Names of tools from before 1.0, which still work.
const OLD_TOOLS: &[(&str, &str)] = &[("export_html", "export_worksheet")];

const INSTRUCTIONS: &str = "vNomen is an engineering calculator with units, matrices, complex numbers, \
symbolic algebra and plots. Syntax: ':=' defines (F := 12 kN, f(x) := x^2), '=' shows a value \
(F*2 =, or with a unit: M = kN*m), '->' gives a symbolic result (diff(x^3, x) ->, solve(x^2-2, x) ->). \
Separate statements with ';'. Definitions made with 'define' stay for later calls; 'calculate' sees them \
but keeps nothing.";

/// MCP tools: (name, description, input schema, protocol command).
fn tools() -> Vec<(&'static str, &'static str, Json, &'static str)> {
    let statements = json!({
        "type": "object",
        "properties": { "expr": { "type": "string", "description": "Statements separated by ';' or newlines, e.g. \"F := 12 kN; L := 5 m; F*L/4 = kN*m\"" } },
        "required": ["expr"]
    });
    let path = |what: &str| {
        json!({
            "type": "object",
            "properties": { "path": { "type": "string", "description": what } },
            "required": ["path"]
        })
    };
    vec![
        (
            "calculate",
            "Evaluate statements (with units, matrices, complex numbers; '->' for symbolic results) after the worksheet's definitions. Nothing is kept.",
            statements.clone(),
            "eval",
        ),
        (
            "define",
            "Append statements to the session worksheet, so later calculations can use them. Returns their results.",
            statements,
            "define",
        ),
        (
            "worksheet",
            "List the session worksheet: every region with its id and its result.",
            json!({ "type": "object", "properties": {} }),
            "list_regions",
        ),
        (
            "update_region",
            "Change a region by id: the source of a math region, the text of a text region, or one cell of a table (row, col and text). Returns all results.",
            json!({
                "type": "object",
                "properties": {
                    "region_id": { "type": "integer" }, "source": { "type": "string" }, "text": { "type": "string" },
                    "row": { "type": "integer", "description": "Row of a table cell, from 1" },
                    "col": { "type": "integer", "description": "Column of a table cell, from 1" },
                    "cells": { "type": "array", "items": { "type": "array", "items": { "type": "string" } }, "description": "All rows of a table" }
                },
                "required": ["region_id"]
            }),
            "update_region",
        ),
        (
            "remove_region",
            "Delete a region by id; returns all results.",
            json!({
                "type": "object", "properties": { "region_id": { "type": "integer" } }, "required": ["region_id"]
            }),
            "remove_region",
        ),
        (
            "add_plot",
            "Add a plot to the worksheet: functions of x, or one function of x and y as a surface or as contour lines.",
            json!({
                "type": "object",
                "properties": {
                    "traces": { "type": "array", "items": { "type": "string" }, "description": "Functions of x, e.g. [\"sin(x)\", \"f\"]; for a surface or contour plot one function of x and y, or a matrix of heights" },
                    "form": { "enum": ["curve", "surface", "contour"] },
                    "x_min": { "type": "number" }, "x_max": { "type": "number" },
                    "y_min": { "type": "number" }, "y_max": { "type": "number" },
                    "styles": { "type": "array", "items": { "enum": ["auto", "line", "dots", "both"] }, "description": "How each trace is drawn, in order: line, dots (a scatter plot of point data) or both" },
                    "surface": { "type": "object", "description": "For a surface or contour plot", "properties": {
                        "z_title": { "type": "string" }, "z_unit": { "type": "string" },
                        "z_min": { "type": "number" }, "z_max": { "type": "number" },
                        "turn": { "type": "number", "description": "Surface: seen from this side, in degrees" },
                        "tilt": { "type": "number", "description": "Surface: degrees above the floor" },
                        "mesh": { "type": "boolean" }, "floor": { "type": "boolean", "description": "Contour lines on the floor of a surface" },
                        "levels": { "type": "array", "items": { "type": "number" }, "description": "Heights of the contour lines; without them about level_count round ones" },
                        "level_count": { "type": "integer" },
                        "filled": { "type": "boolean" }, "labels": { "type": "boolean" }
                    } }
                },
                "required": ["traces", "x_min", "x_max"]
            }),
            "add_region",
        ),
        (
            "add_table",
            "Add a table to the worksheet. A cell is text, or a formula beginning with '=' that uses the names defined above, with units: \"=M_u = kN*m\". A comparison (\"=M_u <= φ*M_n\") shows OK or NOT OK.",
            json!({
                "type": "object",
                "properties": {
                    "cells": { "type": "array", "items": { "type": "array", "items": { "type": "string" } }, "description": "Rows of cells, the heading row first" },
                    "columns": { "type": "array", "items": { "type": "object", "properties": {
                        "width": { "type": "number", "description": "In points" },
                        "align": { "enum": ["left", "center", "right"] }
                    } } },
                    "header_rows": { "type": "integer", "description": "Default 1" },
                    "borders": { "type": "boolean", "description": "Default true" }
                },
                "required": ["cells"]
            }),
            "add_region",
        ),
        (
            "load_worksheet",
            "Open a .vnomen worksheet or a text script (one statement per line) as the session worksheet.",
            path("File to open"),
            "load",
        ),
        (
            "save_worksheet",
            "Save the session worksheet as a .vnomen file (opens in the vNomen app).",
            path("File to write, e.g. beam.vnomen"),
            "save",
        ),
        (
            "export_worksheet",
            "Write the session worksheet as a web page (.html) with 2-D math and plots, or as a Word document (.docx) with editable equations.",
            path("File to write, e.g. beam.html or beam.docx"),
            "export",
        ),
        (
            "reset",
            "Start an empty worksheet.",
            json!({ "type": "object", "properties": {} }),
            "reset",
        ),
    ]
}

/// Readable summary of a reply, for the model (the JSON goes along as structured content).
fn reply_text(reply: &Json, session: &Session) -> String {
    let mut lines = Vec::new();
    if let Some(regions) = reply.get("regions").and_then(Json::as_array) {
        let results = session.results();
        for r in regions {
            let id = r.get("id").and_then(Json::as_u64).unwrap_or(0);
            let kind = &r["kind"];
            let line = match kind.get("type").and_then(Json::as_str) {
                Some("text") => format!("[{id}] # {}", kind["text"].as_str().unwrap_or("")),
                Some("table") => {
                    let res = results.iter().find(|x| x.id == id);
                    let rows = res.and_then(|x| crate::text_line(x, true));
                    format!("[{id}] table\n{}", rows.unwrap_or_default())
                }
                _ => {
                    let res = results.iter().find(|x| x.id == id);
                    let shown = res.and_then(|x| crate::text_line(x, true));
                    let src = kind
                        .get("source")
                        .and_then(Json::as_str)
                        .map(String::from)
                        .unwrap_or_else(|| {
                            format!(
                                "plot of {}",
                                kind["traces"]
                                    .as_array()
                                    .map(|t| t
                                        .iter()
                                        .filter_map(Json::as_str)
                                        .collect::<Vec<_>>()
                                        .join(", "))
                                    .unwrap_or_default()
                            )
                        });
                    match shown {
                        Some(s) if s != src => format!("[{id}] {src}   →   {s}"),
                        _ => format!("[{id}] {src}"),
                    }
                }
            };
            lines.push(line);
        }
        if lines.is_empty() {
            lines.push("(the worksheet is empty)".into());
        }
    } else if let Some(results) = reply.get("results").and_then(Json::as_array) {
        for r in results {
            if let Ok(r) = serde_json::from_value::<RegionResult>(r.clone())
                && let Some(t) = crate::text_line(&r, true)
            {
                lines.push(t);
            }
        }
    }
    if let Some(p) = reply.get("path").and_then(Json::as_str) {
        lines.push(format!("wrote {p}"));
    }
    if lines.is_empty() {
        lines.push(if reply["ok"] == json!(true) {
            "done".into()
        } else {
            String::new()
        });
    }
    // a failed statement already shows as "error in '…': …"
    if let Some(e) = reply.get("error").and_then(Json::as_str)
        && !lines.iter().any(|l| l.starts_with("error in "))
    {
        lines.push(format!("error: {e}"));
    }
    lines.join("\n")
}

/// Answer one JSON-RPC message; `None` for notifications.
pub fn mcp_handle(session: &mut Session, msg: &Json) -> Option<Json> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Json::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(json!({}));
    let id = id?; // notifications (no id) get no answer
    let result = match method {
        "initialize" => Ok(json!({
            // the version asked for, or else the newest known here: the client decides
            "protocolVersion": params
                .get("protocolVersion")
                .and_then(Json::as_str)
                .filter(|v| MCP_VERSIONS.contains(v))
                .unwrap_or(MCP_VERSIONS[0]),
            "_meta": { "vnomen/protocol": PROTOCOL },
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": { "name": "vnomen", "title": "vNomen calculator", "version": env!("CARGO_PKG_VERSION") },
            "instructions": INSTRUCTIONS,
        })),
        "ping" => Ok(json!({})),
        "tools/list" => {
            let list: Vec<Json> = tools()
                .into_iter()
                .map(|(name, description, schema, _)| json!({ "name": name, "description": description, "inputSchema": schema }))
                .collect();
            Ok(json!({ "tools": list }))
        }
        "tools/call" => {
            let name = params.get("name").and_then(Json::as_str).unwrap_or("");
            let renamed = OLD_TOOLS.iter().find(|(old, _)| *old == name);
            let name = renamed.map_or(name, |(_, new)| new);
            match tools().into_iter().find(|t| t.0 == name) {
                None => Err((-32602, format!("unknown tool '{name}'"))),
                Some((_, _, _, cmd)) => {
                    let mut req = params
                        .get("arguments")
                        .cloned()
                        .filter(Json::is_object)
                        .unwrap_or(json!({}));
                    req["cmd"] = json!(cmd);
                    if let "add_plot" | "add_table" = name {
                        req["kind"] = json!(&name[4..]);
                    }
                    let reply = session.handle(&req);
                    let failed = reply["ok"] != json!(true);
                    Ok(json!({
                        "content": [{ "type": "text", "text": reply_text(&reply, session) }],
                        "structuredContent": reply,
                        "isError": failed,
                    }))
                }
            }
        }
        _ => Err((-32601, format!("method '{method}' is not supported"))),
    };
    Some(match result {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err((code, message)) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
        }
    })
}

#[test]
fn a_refused_request_changes_nothing() {
    let mut s = Session::default();
    let mut ask = |req: Json| s.handle(&json!(req));
    ask(json!({ "cmd": "add_region", "kind": "table", "cells": [["a"]] }));
    ask(json!({ "cmd": "add_region", "kind": "plot", "traces": ["x"], "x_min": 0, "x_max": 1 }));
    let regions = json!({ "cmd": "list_regions" });
    let format = json!({ "cmd": "set_format" });
    let before = (ask(regions.clone()), ask(format.clone()));
    for (bad, says) in [
        (
            json!({ "cmd": "set_format", "decimals": 1, "units": "metric" }),
            "units",
        ),
        (
            json!({ "cmd": "update_region", "region_id": 0, "cells": [["b"]], "row": 9, "col": 1, "text": "c" }),
            "1 rows",
        ),
        (
            json!({ "cmd": "update_region", "region_id": 0, "cells": [["b"]], "row": 1 }),
            "text",
        ),
        (
            json!({ "cmd": "update_region", "region_id": 0, "cels": [["b"]] }),
            "'cels'",
        ),
        (
            json!({ "cmd": "update_region", "region_id": 1, "x_max": 2, "y": 5 }),
            "'y'",
        ),
        (
            json!({ "cmd": "update_region", "region_id": 1, "surface": { "glow": 1 } }),
            "'surface.glow'",
        ),
        (
            json!({ "cmd": "update_region", "region_id": 1, "x_max": "2" }),
            "plot",
        ),
        (
            json!({ "cmd": "add_region", "kind": "text", "text": "a", "source": "b" }),
            "'source'",
        ),
        (json!({ "cmd": "reset", "all": true }), "'all'"),
    ] {
        let reply = ask(bad.clone());
        assert_eq!(reply["ok"], false, "{bad}");
        assert!(
            reply["error"].as_str().unwrap().contains(says),
            "{bad}: {reply}"
        );
    }
    assert_eq!(before, (ask(regions), ask(format)));
}

/// Every command with its parameters, for the tests.
#[cfg(test)]
pub fn interface() -> Vec<(&'static str, Vec<&'static str>)> {
    (COMMANDS.iter())
        .map(|(cmd, _)| {
            let known = PARAMS.iter().find(|(c, _)| c == cmd);
            let params = match *cmd {
                "add_region" => vec![
                    "kind",
                    "x",
                    "y",
                    "source",
                    "text",
                    "traces",
                    "x_min",
                    "x_max",
                    "y_min",
                    "y_max",
                    "styles",
                    "cells",
                    "columns",
                    "header_rows",
                    "borders",
                ],
                "update_region" => vec![
                    "region_id",
                    "source",
                    "text",
                    "row",
                    "col",
                    "cells",
                    "columns",
                    "header_rows",
                    "borders",
                    "width",
                    "height",
                ],
                _ => known.expect(cmd).1.iter().map(|(p, _)| *p).collect(),
            };
            (*cmd, params)
        })
        .collect()
}

/// Every MCP tool, those with a name from before 1.0 too.
#[cfg(test)]
pub fn tool_names() -> Vec<&'static str> {
    let old = OLD_TOOLS.iter().map(|(old, _)| *old);
    tools().into_iter().map(|t| t.0).chain(old).collect()
}

/// `vnomen-cli serve --mcp`: an MCP server on stdin/stdout.
pub fn serve_mcp(timeout: Option<std::time::Duration>) {
    let mut session = Session {
        timeout,
        ..Session::default()
    };
    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Json>(&line) {
            Ok(msg) => mcp_handle(&mut session, &msg),
            Err(e) => Some(
                json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": format!("parse error: {e}") } }),
            ),
        };
        if let Some(reply) = reply
            && writeln!(stdout, "{reply}")
                .and_then(|_| stdout.flush())
                .is_err()
        {
            break;
        }
    }
}
