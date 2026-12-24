//! `vnomen-cli` — command-line front-end for the vNomen engine.
//! Designed to be easy for scripts and LLM agents to call. See docs/CLI.md.

mod serve;
#[path = "../../app/src/svg_png.rs"]
mod svg_png;

use engine::worksheet::evaluate_one;
use engine::{Env, FormatOptions, RegionResult, ResultKind, Worksheet};
use std::io::{self, BufRead, IsTerminal, Read, Write};
use std::process::ExitCode;

/// `println!` that goes on when nobody reads any more (`vnomen-cli … | head`).
macro_rules! say {
    ($($t:tt)*) => {{ let _ = writeln!(io::stdout(), $($t)*); }};
}

/// Every command, how many arguments it takes and its flags. From 1.0 on none
/// goes away before 2.0; `tests/interface` holds them still.
const COMMANDS: &[(&str, usize, &[&str])] = &[
    (
        "eval",
        usize::MAX,
        &[
            "--json",
            "--all",
            "--checks",
            "--decimals",
            "--units",
            "--timeout",
        ],
    ),
    (
        "run",
        1,
        &[
            "--json",
            "--all",
            "--checks",
            "--decimals",
            "--units",
            "--timeout",
        ],
    ),
    ("export", 2, &["--decimals", "--units", "--timeout"]),
    (
        "plot",
        usize::MAX,
        &[
            "--json",
            "--timeout",
            "--from",
            "--to",
            "--y-min",
            "--y-max",
            "--x-title",
            "--y-title",
            "--x-unit",
            "--y-unit",
            "--x-log",
            "--y-log",
            "--size",
            "--svg",
            "--surface",
            "--contour",
            "--z-min",
            "--z-max",
            "--z-title",
            "--z-unit",
            "--levels",
            "--turn",
            "--tilt",
            "--floor",
            "--lines",
        ],
    ),
    ("repl", 0, &["--json", "--decimals", "--units", "--timeout"]),
    (
        "serve",
        0,
        &["--stdio", "--mcp", "--plot-points", "--timeout"],
    ),
    ("functions", 0, &[]),
    ("units", 0, &["--json"]),
    ("help", usize::MAX, &[]),
];

/// Flags followed by a value.
const WITH_VALUE: &[&str] = &[
    "--decimals",
    "--units",
    "--timeout",
    "--from",
    "--to",
    "--y-min",
    "--y-max",
    "--x-title",
    "--y-title",
    "--x-unit",
    "--y-unit",
    "--size",
    "--svg",
    "--z-min",
    "--z-max",
    "--z-title",
    "--z-unit",
    "--levels",
    "--turn",
    "--tilt",
];

/// Spellings from before 1.0, which still work.
const OLD_FLAGS: &[(&str, &str)] = &[
    ("--ymin", "--y-min"),
    ("--ymax", "--y-max"),
    ("--zmin", "--z-min"),
    ("--zmax", "--z-max"),
];

/// `--word` or `--word=…`; not a statement such as `--(x)`.
fn is_flag(arg: &str) -> bool {
    arg.strip_prefix("--").is_some_and(|rest| {
        let name = rest.split('=').next().unwrap_or("");
        name.starts_with(|c: char| c.is_ascii_alphabetic())
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    })
}

/// A mistyped flag or an argument too many is an error: ignored, `--chekcs`
/// would look like checks that passed.
fn check_args(args: &[String]) -> Result<(), String> {
    let mut words = Vec::new();
    let mut flags = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if !is_flag(a) {
            words.push(a.as_str());
            continue;
        }
        flags.push(a.as_str());
        if WITH_VALUE.contains(&a.as_str()) {
            it.next();
        }
    }
    let cmd = words.first().copied().unwrap_or("help");
    let Some((_, most, known)) = COMMANDS.iter().find(|c| c.0 == cmd) else {
        return Err(format!("unknown command '{cmd}'"));
    };
    if let Some(f) = flags.iter().find(|f| !known.contains(f)) {
        return Err(format!("'{cmd}' has no flag '{f}'"));
    }
    if words.len().saturating_sub(1) > *most {
        return Err(format!(
            "'{cmd}' has an argument too many: '{}'",
            words[most + 1]
        ));
    }
    Ok(())
}

const HELP: &str = "\
vnomen-cli — vNomen calculator CLI

USAGE:
    vnomen-cli eval <STATEMENTS> [--json] [--all] [--decimals N] [--units SYSTEM]
    vnomen-cli eval -            read statements from stdin
    vnomen-cli run <FILE> [--checks]
                            evaluate a worksheet: a .vnomen file or a text script
                            (one statement per line)
    vnomen-cli export <IN> <OUT> convert a worksheet (.vnomen, text script, or '-' for
                            stdin) to OUT.html (web page with 2-D math and
                            plots), OUT.docx (Word document with equations)
                            or OUT.vnomen (worksheet file for the app)
    vnomen-cli plot <TRACES...> [--from A] [--to B] [--y-min C] [--y-max D]
               [--x-title T] [--y-title T] [--x-unit U] [--y-unit U]
               [--x-log] [--y-log] [--size WxH] [--svg FILE] [--json]
                            plot expressions in x; arguments with ':=' are
                            definitions run first (e.g. 'f(x) := x^2')
    vnomen-cli plot --surface | --contour <FUNCTION OF x AND y> [...]
               [--z-min E] [--z-max F] [--z-title T] [--z-unit U] [--levels A,B,...]
               [--turn DEG] [--tilt DEG] [--floor] [--lines]
                            a surface in space, or its lines of equal height
                            (--lines: without colours between them)
    vnomen-cli repl              interactive session
    vnomen-cli serve --stdio [--plot-points]
                            JSON-lines protocol for programs and AI agents: one
                            request per line, e.g. {\"id\":1,\"cmd\":\"eval\",\"expr\":\"2+3\"};
                            {\"cmd\":\"commands\"} lists the commands (docs/CLI.md)
    vnomen-cli serve --mcp       Model Context Protocol server (JSON-RPC over stdio), so
                            AI assistants can use vNomen as a tool
    vnomen-cli functions         list built-in functions
    vnomen-cli units [--json]    metric <-> US customary conversion table
    vnomen-cli --version
    vnomen-cli help

STATEMENTS are separated by newlines or ';'.
    x := 5              define a variable
    f(x) := x^2 + 1     define a function
    f(x) =              evaluate and show (also 'f(x) = ?' or just 'f(x)')
    # comment           ignored text line
    @plot sin(x); cos(x) | -5, 5    a plot region (traces | x range [, y range])
    @surface x*y | -2, 2, -1, 1     a surface in space (function | x range, y range)
    @contour x*y | -2, 2, -1, 1     its lines of equal height

OUTPUT:
    text (default): one line per evaluated expression, e.g. 'f(x) = 26'
    --all:  also print definitions
    --checks: count the checks (comparisons such as 'M_u <= M_n =', shown as OK or
            NOT OK) and exit with 1 when one fails
    --json: JSON array of results: {id, input, kind, name?, value?, display?, error?};
            kind is one of define | function | eval | symbolic | plot | table |
            include | empty | error (every field: docs/CLI.md)
    --decimals N: at most N decimal places; default: the worksheet's own setting
    --units SYSTEM: results without a typed unit in si, kn_m (kN, m, kPa),
            n_mm (N, mm, MPa), kip_ft (kip, ft, ksf) or kip_in (kip, in, ksi);
            default: the worksheet's own setting
    --timeout SECONDS: stop calculating after this time; what was not done is
            an error (for each line of 'repl', each request of 'serve')
EXIT CODE: 0 = all ok; 1 = a statement had an error, or with --checks a check
    failed; 2 = called wrongly, or a file cannot be read or written";

struct Opts {
    json: bool,
    all: bool,
    /// `--checks`: report the checks, and fail when one is NOT OK.
    checks: bool,
    format: FormatOptions,
    /// `--decimals`, when given.
    decimals: Option<usize>,
    /// `--units`: results in this unit system instead of the worksheet's.
    units: Option<engine::units::UnitSystem>,
    /// `--timeout`: calculations stop after this time.
    timeout: Option<std::time::Duration>,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(args) {
        Ok(code) => code,
        Err(msg) => {
            // file problems (missing, damaged, not a worksheet) need no usage text
            match msg.strip_prefix(FILE_ERROR) {
                Some(m) => eprintln!("vnomen-cli: {m}"),
                None => eprintln!("vnomen-cli: {msg}\n('vnomen-cli help' shows how it is used)"),
            }
            ExitCode::from(2)
        }
    }
}

/// Marks an error about a file rather than about how vnomen-cli was called.
const FILE_ERROR: &str = "\u{1}file:";

fn load(path: &str) -> Result<Worksheet, String> {
    engine::document::load(std::path::Path::new(path)).map_err(|e| format!("{FILE_ERROR}{e}"))
}

/// Say so when regions of a file had to get new ids (a script that made the
/// file may look for them by id), and when it holds something unknown.
fn note_about(ws: &Worksheet) {
    if ws.renumbered > 0 {
        eprintln!(
            "note: {} region(s) had the id of another region and got a new one",
            ws.renumbered
        );
    }
    let unknown = ws.unknown_fields();
    if !unknown.is_empty() {
        eprintln!(
            "note: fields this version does not know (kept on saving): {}",
            unknown.join(", ")
        );
    }
}

fn run(args: Vec<String>) -> Result<ExitCode, String> {
    let mut opts = Opts {
        json: false,
        all: false,
        checks: false,
        format: FormatOptions::default(),
        decimals: None,
        units: None,
        timeout: None,
    };
    let args: Vec<String> = (args.into_iter())
        .map(|a| match OLD_FLAGS.iter().find(|(old, _)| *old == a) {
            Some((_, new)) => new.to_string(),
            None => a,
        })
        .collect();
    let asked = |names: &[&str]| args.iter().any(|a| names.contains(&a.as_str()));
    if asked(&["-h", "--help"]) {
        say!("{HELP}");
        return Ok(ExitCode::SUCCESS);
    }
    if args.len() == 1 && asked(&["-V", "--version"]) {
        say!("vnomen-cli {}", env!("CARGO_PKG_VERSION"));
        return Ok(ExitCode::SUCCESS);
    }
    check_args(&args)?;
    let mut positional = Vec::new();
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => opts.json = true,
            "--all" => opts.all = true,
            "--checks" => opts.checks = true,
            "--decimals" => {
                let n = it.next().ok_or("--decimals needs a number")?;
                opts.format.decimals = n
                    .parse()
                    .map_err(|_| format!("bad --decimals value '{n}'"))?;
                opts.decimals = Some(opts.format.decimals);
            }
            "--timeout" => {
                let v = it.next().ok_or("--timeout needs a number of seconds")?;
                let limit = v
                    .parse()
                    .ok()
                    .and_then(|s| std::time::Duration::try_from_secs_f64(s).ok())
                    .filter(|d| !d.is_zero())
                    .ok_or(format!("bad --timeout value '{v}' (seconds, more than 0)"))?;
                opts.timeout = Some(limit);
            }
            "--units" => {
                let u = it
                    .next()
                    .ok_or("--units needs si, kn_m, n_mm, kip_ft or kip_in")?;
                let sys =
                    serde_json::from_value(serde_json::Value::String(u.clone())).map_err(|_| {
                        format!("bad --units value '{u}' (si, kn_m, n_mm, kip_ft or kip_in)")
                    })?;
                opts.units = Some(sys);
                opts.format.units = sys;
            }
            _ => positional.push(a),
        }
    }

    let cmd = positional.first().map(String::as_str).unwrap_or("help");
    // `repl` and `serve` have it for each line or request instead
    if !matches!(cmd, "repl" | "serve") {
        return limited(opts.timeout, || command(cmd, &positional, &opts));
    }
    command(cmd, &positional, &opts)
}

/// Run `work`; its calculations stop after `limit`.
pub(crate) fn limited<T>(limit: Option<std::time::Duration>, work: impl FnOnce() -> T) -> T {
    match limit {
        Some(limit) => engine::Stop::after(limit).run(work),
        None => work(),
    }
}

fn command(cmd: &str, positional: &[String], opts: &Opts) -> Result<ExitCode, String> {
    match cmd {
        "help" => {
            say!("{HELP}");
            Ok(ExitCode::SUCCESS)
        }
        "units" => {
            let table = engine::conversions();
            if opts.json {
                say!(
                    "{}",
                    serde_json::to_string_pretty(&table).map_err(|e| e.to_string())?
                );
            } else {
                let mut last = "";
                for c in &table {
                    if c.quantity != last {
                        say!("{}", c.quantity);
                        last = c.quantity;
                    }
                    say!(
                        "  1 {:<8} = {:<14} {:<8}  1 {:<8} = {:<14} {}",
                        c.metric,
                        fmt_factor(c.factor),
                        c.us,
                        c.us,
                        fmt_factor(1.0 / c.factor),
                        c.metric
                    );
                }
                say!(
                    "Temperature
  °F = °C·9/5 + 32  (fahrenheit(c));  °C = (°F − 32)·5/9  (celsius(f))"
                );
                say!(
                    "Convert in a worksheet by naming the unit after '=': 'M := 25 kip*ft' then 'M = kN*m'"
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        "functions" => {
            for b in engine::builtins::BUILTINS {
                say!("{:<24} {}", b.signature, b.description);
            }
            Ok(ExitCode::SUCCESS)
        }
        "eval" => {
            let src = match positional.get(1).map(String::as_str) {
                None => return Err("eval needs statements (or '-' for stdin)".into()),
                Some("-") => read_stdin()?,
                Some(_) => positional[1..].join(" "),
            };
            let mut ws = Worksheet::from_script(&src);
            ws.base_dir = std::env::current_dir().ok();
            Ok(report(&ws, opts))
        }
        "run" => {
            let path = positional.get(1).ok_or("run needs a file path")?;
            let ws = load(path)?;
            note_about(&ws);
            Ok(report(&ws, opts))
        }
        "export" => {
            let (Some(input), Some(output)) = (positional.get(1), positional.get(2)) else {
                return Err("export needs an input and an output file, e.g. vnomen-cli export beam.vnomen beam.html".into());
            };
            let mut ws = if input == "-" {
                engine::document::parse(&read_stdin()?)?
            } else {
                load(input)?
            };
            note_about(&ws);
            // the worksheet's own number format, except what the flags say
            if let Some(n) = opts.decimals {
                ws.format.decimals = n;
            }
            ws.format.units = opts.units.unwrap_or(ws.format.units);
            if input == "-" {
                ws.base_dir = std::env::current_dir().ok();
            }
            export(&ws, input, output)
        }
        "plot" => plot_command(&positional[1..], opts),
        "repl" => {
            repl(opts);
            Ok(ExitCode::SUCCESS)
        }
        "serve" => {
            let has = |flag: &str| positional.iter().any(|a| a == flag);
            match (has("--stdio"), has("--mcp"), has("--plot-points")) {
                (true, false, points) => serve::serve_stdio(points, opts.timeout),
                (false, true, false) => serve::serve_mcp(opts.timeout),
                (false, true, true) => return Err("--plot-points goes with --stdio".into()),
                _ => {
                    return Err(
                        "serve needs --stdio (JSON lines) or --mcp (Model Context Protocol)".into(),
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        other => Err(format!("unknown command '{other}'")),
    }
}

/// `vnomen-cli plot sin(x) "x^2/10" --from -5 --to 5 --svg out.svg`
fn plot_command(args: &[String], opts: &Opts) -> Result<ExitCode, String> {
    let mut spec = engine::PlotSpec::default();
    let mut defs = Vec::new();
    let mut svg_path = None;
    let mut it = args.iter();
    let num = |flag: &str, v: Option<&String>| -> Result<f64, String> {
        let v = v.ok_or(format!("{flag} needs a value"))?;
        let e = engine::parse_expression(v).map_err(|e| format!("{flag} {v}: {}", e.message))?;
        let x = Env::new()
            .eval(&e)
            .map_err(|e| format!("{flag} {v}: {}", e.message))?
            .as_f64();
        if x.is_finite() {
            Ok(x)
        } else {
            Err(format!("{flag} {v}: not a number"))
        }
    };
    while let Some(a) = it.next() {
        match a.as_str() {
            "--from" => spec.x_min = num("--from", it.next())?,
            "--to" => spec.x_max = num("--to", it.next())?,
            "--y-min" => spec.y_min = Some(num("--y-min", it.next())?),
            "--y-max" => spec.y_max = Some(num("--y-max", it.next())?),
            "--surface" => spec.form = engine::PlotForm::Surface,
            "--contour" => spec.form = engine::PlotForm::Contour,
            "--z-min" => spec.surface.z_min = Some(num("--z-min", it.next())?),
            "--z-max" => spec.surface.z_max = Some(num("--z-max", it.next())?),
            "--turn" => spec.surface.turn = num("--turn", it.next())?,
            "--tilt" => spec.surface.tilt = num("--tilt", it.next())?.clamp(-90.0, 90.0),
            "--floor" => spec.surface.floor = true,
            "--lines" => spec.surface.filled = false,
            "--levels" => {
                let v = it.next().ok_or("--levels needs heights, e.g. 0,5,10")?;
                for level in v.split(',') {
                    let level = num("--levels", Some(&level.trim().to_string()))?;
                    spec.surface.levels.push(level);
                }
            }
            "--x-log" => spec.x_log = true,
            "--y-log" => spec.y_log = true,
            "--x-title" | "--y-title" | "--z-title" | "--x-unit" | "--y-unit" | "--z-unit" => {
                let v = it.next().ok_or(format!("{a} needs a value"))?.clone();
                match a.as_str() {
                    "--x-title" => spec.x_title = v,
                    "--y-title" => spec.y_title = v,
                    "--z-title" => spec.surface.z_title = v,
                    "--z-unit" => spec.surface.z_unit = v,
                    "--x-unit" => spec.x_unit = v,
                    _ => spec.y_unit = v,
                }
            }
            "--svg" => svg_path = Some(it.next().ok_or("--svg needs a file name")?.clone()),
            "--size" => {
                let v = it.next().ok_or("--size needs WxH, e.g. 600x400")?;
                let (w, h) = v.split_once('x').ok_or("--size needs WxH, e.g. 600x400")?;
                spec.width = w.parse().map_err(|_| format!("bad --size '{v}'"))?;
                spec.height = h.parse().map_err(|_| format!("bad --size '{v}'"))?;
            }
            t if t.contains(":=") => defs.push(t.to_string()),
            t => spec.traces.extend(
                engine::worksheet::split_statements(t)
                    .into_iter()
                    .map(|p| p.trim().to_string()),
            ),
        }
    }
    spec.traces.retain(|t| !t.is_empty());
    if spec.traces.is_empty() {
        return Err(
            "plot needs at least one expression in x, e.g. vnomen-cli plot \"sin(x)\"".into(),
        );
    }
    if spec.x_max <= spec.x_min {
        return Err("--to must be greater than --from".into());
    }
    let mut ws = Worksheet::from_script(&defs.join(
        "
",
    ));
    let below = ws.regions.len() as f32 * engine::worksheet::LINE_HEIGHT;
    let id = ws.add_plot(0.0, below + 10.0, spec.clone());
    let results = ws.recalculate();
    let mut failed = false;
    for r in &results {
        if r.kind == ResultKind::Error {
            failed = true;
            if let Some(line) = text_line(r, false) {
                eprintln!("{line}");
            }
        }
    }
    let r = results
        .iter()
        .find(|r| r.id == id)
        .ok_or("plot was not evaluated")?;
    let data = r.plot.as_ref().ok_or("plot was not evaluated")?;
    failed |= data.traces.iter().any(|t| t.error.is_some());
    if let Some(e) = &data.error {
        failed = true;
        eprintln!("error: {e}");
    }
    if let Some(path) = &svg_path {
        std::fs::write(path, engine::plot::to_svg(&spec, data))
            .map_err(|e| format!("cannot write {path}: {e}"))?;
    }
    if opts.json {
        say!(
            "{}",
            serde_json::to_string_pretty(data).expect("plot serializes")
        );
    } else {
        for t in &data.traces {
            match &t.error {
                Some(e) => say!("{}: error: {e}", t.label),
                None if data.mesh.is_some() => {}
                None => {
                    let n: usize = t.segments.iter().map(Vec::len).sum();
                    say!("{}: {n} points in {} piece(s)", t.label, t.segments.len());
                }
            }
        }
        let [x0, x1] = data.x_range;
        let [y0, y1] = data.y_range;
        say!("x from {x0} to {x1}, y from {y0:.6} to {y1:.6}");
        if let Some(m) = &data.mesh {
            let [z0, z1] = m.z_range;
            say!("z from {z0:.6} to {z1:.6}, {} pieces", m.cells.len());
        }
        match &svg_path {
            Some(p) => say!("wrote {p}"),
            None => say!("(use --svg FILE to save the picture, --json for the points)"),
        }
    }
    Ok(if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

fn export(ws: &Worksheet, input: &str, output: &str) -> Result<ExitCode, String> {
    let out = std::path::Path::new(output);
    let ext = out
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let results = ws.recalculate();
    let content = match ext.as_str() {
        "html" | "htm" => {
            let title = std::path::Path::new(input)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Worksheet");
            engine::export::to_html(ws, &results, if input == "-" { "Worksheet" } else { title })
        }
        "vnomen" | "rmath" | "json" => engine::document::to_json(ws),
        "docx" => {
            let title = std::path::Path::new(input)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Worksheet");
            let bytes = engine::docx::to_docx(ws, &results, title, &svg_png::svg_to_png);
            engine::document::write_atomic(out, &bytes).map_err(|e| format!("{FILE_ERROR}{e}"))?;
            String::new()
        }
        _ => {
            return Err(format!(
                "cannot export to '.{ext}': use .html, .docx or .vnomen"
            ));
        }
    };
    if ext != "docx" {
        engine::document::write_atomic(out, &content).map_err(|e| format!("{FILE_ERROR}{e}"))?;
    }
    let errors = results
        .iter()
        .filter(|r| r.kind == ResultKind::Error || r.error.is_some())
        .count();
    say!(
        "wrote {output} ({} regions, {errors} with errors)",
        ws.regions.len()
    );
    Ok(if errors > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

fn read_stdin() -> Result<String, String> {
    let mut s = String::new();
    io::stdin()
        .read_to_string(&mut s)
        .map_err(|e| e.to_string())?;
    Ok(s)
}

fn report(ws: &Worksheet, opts: &Opts) -> ExitCode {
    let mut ws = ws.clone();
    // the worksheet's own number format, except what the flags say
    ws.format.decimals = opts.decimals.unwrap_or(ws.format.decimals);
    ws.format.units = opts.units.unwrap_or(ws.format.units);
    let results = ws.recalculate();
    // a plot with a failing trace counts as an error too
    let failed = results
        .iter()
        .any(|r| r.kind == ResultKind::Error || r.error.is_some());
    if opts.json {
        say!(
            "{}",
            serde_json::to_string_pretty(&results).expect("results serialize")
        );
    } else {
        for r in &results {
            if let Some(line) = text_line(r, opts.all) {
                say!("{line}");
            }
        }
    }
    let bad = opts.checks && report_checks(&results);
    if failed || bad {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

/// How many checks failed, on stderr (stdout stays the results). True if any did.
fn report_checks(results: &[RegionResult]) -> bool {
    let checks: usize = results.iter().map(RegionResult::checks).sum();
    let failed: usize = results.iter().map(RegionResult::failed_checks).sum();
    eprintln!("{failed} of {checks} checks failed");
    failed > 0
}

/// Text form of one result; `None` when it should not be printed.
pub(crate) fn text_line(r: &RegionResult, all: bool) -> Option<String> {
    match r.kind {
        ResultKind::Eval | ResultKind::Symbolic => r.text.clone(),
        ResultKind::Plot => {
            let warn = r
                .error
                .as_ref()
                .map(|e| format!("   ⚠ {}", e.message))
                .unwrap_or_default();
            r.text.as_ref().map(|t| format!("{t}{warn}"))
        }
        ResultKind::Table | ResultKind::Include => r.text.clone(),
        ResultKind::Define | ResultKind::Function if all => r.text.clone(),
        ResultKind::Error => {
            let e = r.error.as_ref()?;
            let col = e
                .span
                .map(|s| format!(" (column {})", s.start + 1))
                .unwrap_or_default();
            Some(format!("error in '{}': {}{col}", r.input.trim(), e.message))
        }
        _ => None,
    }
}

fn repl(opts: &Opts) {
    let interactive = io::stdin().is_terminal();
    if interactive {
        say!("vNomen REPL — type statements, 'help' for syntax, 'quit' to exit.");
    }
    let mut env = Env::new();
    let mut id = 0;
    let stdin = io::stdin();
    loop {
        if interactive {
            print!("> ");
            let _ = io::stdout().flush();
        }
        let mut line = String::new();
        if stdin.lock().read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        match line.trim() {
            "quit" | "exit" => break,
            "help" => {
                say!("{HELP}");
                continue;
            }
            "reset" => {
                env = Env::new();
                continue;
            }
            _ => {}
        }
        for stmt in engine::worksheet::split_statements(&line) {
            let r = limited(opts.timeout, || {
                evaluate_one(&mut env, id, stmt.trim(), &opts.format)
            });
            id += 1;
            if opts.json {
                say!("{}", serde_json::to_string(&r).expect("result serializes"));
            } else if let Some(text) = text_line(&r, true) {
                say!("{text}");
            }
        }
    }
}

/// A conversion factor with 6 significant digits.
fn fmt_factor(x: f64) -> String {
    engine::units::format_factor(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLI_MD: &str = include_str!("../../docs/CLI.md");
    const MANUAL: &str = include_str!("../../docs/manual/agents.md");

    fn examples(text: &str) -> Vec<serde_json::Value> {
        serde_json::from_str(text).unwrap()
    }

    /// `--word` everywhere in a text.
    fn flags_in(text: &str) -> Vec<String> {
        (text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')))
            .filter(|w| is_flag(w))
            .map(String::from)
            .collect()
    }

    #[test]
    fn every_part_of_the_interface_has_an_example() {
        let cli = examples(include_str!("../../tests/interface/cli.json"));
        let calls: Vec<Vec<&str>> = (cli.iter())
            .map(|e| {
                let args = e["args"].as_array().unwrap().iter();
                args.map(|a| a.as_str().unwrap()).collect()
            })
            .collect();
        for (cmd, _, flags) in COMMANDS {
            assert!(calls.iter().any(|c| c[0] == *cmd), "{cmd}");
            for f in *flags {
                let used = calls.iter().any(|c| c[0] == *cmd && c.contains(f));
                assert!(used, "'{cmd}' with {f}");
            }
        }
        for (old, _) in OLD_FLAGS {
            assert!(calls.iter().any(|c| c.contains(old)), "{old}");
        }

        let stdio = examples(include_str!("../../tests/interface/stdio.json"));
        for (cmd, params) in serve::interface() {
            let of_cmd = || stdio.iter().filter(|e| e["send"]["cmd"] == cmd);
            assert!(of_cmd().next().is_some(), "{cmd}");
            for p in params {
                let old = ["statements", "source"].contains(&p) && cmd != "add_region";
                assert!(
                    old || of_cmd().any(|e| !e["send"][p].is_null()),
                    "{cmd}: {p}"
                );
            }
        }
        let mcp = examples(include_str!("../../tests/interface/mcp.json"));
        for tool in serve::tool_names() {
            assert!(
                mcp.iter().any(|e| e["send"]["params"]["name"] == tool),
                "{tool}"
            );
        }
    }

    #[test]
    fn help_and_documentation_name_what_there_is() {
        let known: Vec<&str> = COMMANDS.iter().flat_map(|c| c.2).copied().collect();
        for (cmd, _, flags) in COMMANDS {
            assert!(HELP.contains(&format!("vnomen-cli {cmd}")), "help: {cmd}");
            assert!(
                CLI_MD.contains(&format!("`vnomen-cli {cmd}")),
                "CLI.md: {cmd}"
            );
            for f in *flags {
                assert!(flags_in(HELP).iter().any(|w| w == f), "help: {f}");
                assert!(flags_in(CLI_MD).iter().any(|w| w == f), "CLI.md: {f}");
            }
        }
        // and nothing that there is not
        for text in [HELP, CLI_MD, MANUAL] {
            for f in flags_in(text) {
                let other = ["--version", "--release"].contains(&f.as_str())
                    || OLD_FLAGS.iter().any(|(old, _)| *old == f);
                assert!(other || known.contains(&f.as_str()), "{f} does not exist");
            }
        }
        for (cmd, params) in serve::interface() {
            assert!(CLI_MD.contains(&format!("\n| `{cmd}` |")), "CLI.md: {cmd}");
            for p in params {
                let said = [format!("`{p}`"), format!("`{p}?`")];
                assert!(said.iter().any(|s| CLI_MD.contains(s)), "CLI.md: {cmd} {p}");
            }
        }
        for tool in serve::tool_names() {
            for text in [CLI_MD, MANUAL] {
                let old = text == MANUAL && tool == "export_html";
                assert!(old || text.contains(&format!("`{tool}`")), "{tool}");
            }
        }
    }

    #[test]
    fn documentation_names_every_field_of_a_reply() {
        fn names(v: &serde_json::Value, out: &mut std::collections::BTreeSet<String>) {
            match v {
                serde_json::Value::Object(m) => {
                    for (k, v) in m {
                        out.insert(k.clone());
                        // fields of a file, which FILE-FORMAT.md describes
                        if !["regions", "report", "format"].contains(&k.as_str()) {
                            names(v, out);
                        }
                    }
                }
                serde_json::Value::Array(a) => a.iter().for_each(|v| names(v, out)),
                _ => {}
            }
        }
        let mut fields = std::collections::BTreeSet::new();
        for e in examples(include_str!("../../tests/interface/stdio.json")) {
            names(&e["reply"], &mut fields);
        }
        for e in examples(include_str!("../../tests/interface/cli.json")) {
            names(&e["reply"]["out"], &mut fields);
        }
        for f in ["cmd", "params", "is_empty", "jsonrpc"] {
            fields.remove(f);
        }
        // what a result can hold, asked from the program: no field without an example
        use engine::unknown::fields_of;
        let all = [
            fields_of::<RegionResult>(),
            fields_of::<engine::MathError>(),
            fields_of::<engine::worksheet::Fix>(),
            fields_of::<engine::plot::PlotData>(),
            fields_of::<engine::plot::Trace>(),
            fields_of::<engine::surface::Mesh>(),
            fields_of::<engine::table::CellResult>(),
            fields_of::<engine::include::Definition>(),
        ];
        for f in all.concat() {
            assert!(fields.contains(f), "no example has a result with '{f}'");
        }
        assert!(all.iter().all(|t| !t.is_empty()));
        let missing: Vec<&String> = (fields.iter())
            .filter(|f| {
                ![format!("`{f}`"), format!("\"{f}\"")]
                    .iter()
                    .any(|s| CLI_MD.contains(s))
            })
            .collect();
        assert!(missing.is_empty(), "CLI.md does not name {missing:?}");
    }

    #[test]
    fn mistyped_arguments() {
        let bad = |line: &str| run(line.split(' ').map(String::from).collect()).unwrap_err();
        assert!(bad("run a.vnomen --chekcs").contains("'run' has no flag '--chekcs'"));
        assert!(bad("run a.vnomen b.vnomen").contains("too many: 'b.vnomen'"));
        assert!(bad("run a.vnomen --decimals=3").contains("--decimals=3"));
        assert!(bad("plot x --y-mx 3").contains("--y-mx"));
        assert!(bad("serve --mcp --plot-points").contains("--stdio"));
        assert!(bad("run --version").contains("--version"));
        // a value may look like a flag, and a statement may begin with a minus
        let ok = |a: &[&str]| check_args(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(ok(&["plot", "x", "--x-title", "--y-mx"]), Ok(()));
        assert_eq!(ok(&["eval", "--(3) ="]), Ok(()));
        assert_eq!(ok(&["--json", "eval", "-3 ="]), Ok(()));
    }

    #[test]
    fn bad_timeouts() {
        for v in ["0", "-1", "NaN", "inf", "1e99", "soon"] {
            let args = ["eval", "1", "--timeout", v].map(String::from).to_vec();
            assert!(run(args).unwrap_err().contains("--timeout"), "{v}");
        }
    }

    #[test]
    fn text_lines() {
        let ws = Worksheet::from_script("x := 2\nf(t) := t^2\nf(x) = ?\n1/0 =");
        let res = ws.recalculate();
        let lines: Vec<String> = res.iter().filter_map(|r| text_line(r, false)).collect();
        assert_eq!(lines[0], "f(x) = 4");
        assert!(lines[1].starts_with("error in '1/0 =': division by zero"));
    }

    #[test]
    fn units_in_text_output() {
        let ws = Worksheet::from_script("F := 12 kN; L := 5 m; F*L/4 = kN*m; 1 m + 1 s");
        let lines: Vec<String> = ws
            .recalculate()
            .iter()
            .filter_map(|r| text_line(r, false))
            .collect();
        assert_eq!(lines[0], "F*L/4 = 15 kN*m");
        assert!(lines[1].contains("units do not match"), "{}", lines[1]);
    }

    #[test]
    fn plots_in_scripts() {
        let ws = Worksheet::from_script(
            "a := 2; @plot a*x; sqrt(x) | -1, 4
b := 1",
        );
        let res = ws.recalculate();
        let p = res
            .iter()
            .find(|r| r.kind == ResultKind::Plot)
            .expect("a plot");
        let data = p.plot.as_ref().unwrap();
        assert_eq!(data.x_range, [-1.0, 4.0]);
        assert!((data.traces[0].segments[0].last().unwrap()[1] - 8.0).abs() < 1e-9);
        assert_eq!(
            text_line(p, false).unwrap(),
            "plot of a*x, sqrt(x) for x in [-1, 4]"
        );
        // the region survives a save/load
        let json = serde_json::to_string(&ws).unwrap();
        assert!(json.contains("\"type\":\"plot\""));
        let back: Worksheet = serde_json::from_str(&json).unwrap();
        assert_eq!(back.recalculate(), res);
    }

    #[test]
    fn json_roundtrip() {
        let mut ws = Worksheet::from_script("x := 3\nx^2 =");
        ws.add_text(10.0, 100.0, "note");
        let json = serde_json::to_string(&ws).unwrap();
        assert!(json.contains("\"type\":\"math\""));
        let back: Worksheet = serde_json::from_str(&json).unwrap();
        assert_eq!(back.recalculate(), ws.recalculate());
        let res = serde_json::to_value(ws.recalculate()).unwrap();
        assert_eq!(res[1]["kind"], "eval");
        assert_eq!(res[1]["value"], 9.0);
    }
}
