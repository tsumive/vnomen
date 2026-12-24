//! `vnomen-cli` — command-line front-end for the vNomen engine.
//! Designed to be easy for scripts and LLM agents to call. See docs/CLI.md.

mod serve;
#[path = "../../app/src/svg_png.rs"]
mod svg_png;

use engine::worksheet::evaluate_one;
use engine::{Env, FormatOptions, RegionResult, ResultKind, Worksheet};
use std::io::{self, BufRead, IsTerminal, Read, Write};
use std::process::ExitCode;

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
    vnomen-cli plot <TRACES...> [--from A] [--to B] [--ymin C] [--ymax D]
               [--x-title T] [--y-title T] [--x-unit U] [--y-unit U]
               [--x-log] [--y-log] [--size WxH] [--svg FILE] [--json]
                            plot expressions in x; arguments with ':=' are
                            definitions run first (e.g. 'f(x) := x^2')
    vnomen-cli plot --surface | --contour <FUNCTION OF x AND y> [...]
               [--zmin E] [--zmax F] [--z-title T] [--z-unit U] [--levels A,B,...]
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
    --json: JSON array of results: {id, input, kind, name?, value?, display?, error?}
    --units SYSTEM: results without a typed unit in si, kn_m (kN, m, kPa),
            n_mm (N, mm, MPa), kip_ft (kip, ft, ksf) or kip_in (kip, in, ksi);
            default: the worksheet's own setting
            kind is one of define | function | eval | symbolic | plot | empty | error
    --timeout SECONDS: stop calculating after this time; what was not done is
            an error (for each line of 'repl', each request of 'serve')
EXIT CODE: 0 = all ok, 1 = some statement had an error, 2 = usage error
";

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
                None => eprintln!("vnomen-cli: {msg}\n\n{HELP}"),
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
            "-h" | "--help" => positional.insert(0, "help".to_string()),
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
            print!("{HELP}");
            Ok(ExitCode::SUCCESS)
        }
        "units" => {
            let table = engine::conversions();
            if opts.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&table).map_err(|e| e.to_string())?
                );
            } else {
                let mut last = "";
                for c in &table {
                    if c.quantity != last {
                        println!("{}", c.quantity);
                        last = c.quantity;
                    }
                    println!(
                        "  1 {:<8} = {:<14} {:<8}  1 {:<8} = {:<14} {}",
                        c.metric,
                        fmt_factor(c.factor),
                        c.us,
                        c.us,
                        fmt_factor(1.0 / c.factor),
                        c.metric
                    );
                }
                println!(
                    "Temperature
  °F = °C·9/5 + 32  (fahrenheit(c));  °C = (°F − 32)·5/9  (celsius(f))"
                );
                println!(
                    "Convert in a worksheet by naming the unit after '=': 'M := 25 kip*ft' then 'M = kN*m'"
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        "functions" => {
            for b in engine::builtins::BUILTINS {
                println!("{:<24} {}", b.signature, b.description);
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
        "serve" => match positional.get(1).map(String::as_str) {
            Some("--stdio") => {
                let points = positional[2..].iter().any(|a| a == "--plot-points");
                serve::serve_stdio(points, opts.timeout);
                Ok(ExitCode::SUCCESS)
            }
            Some("--mcp") => {
                serve::serve_mcp(opts.timeout);
                Ok(ExitCode::SUCCESS)
            }
            _ => Err("serve needs --stdio (JSON lines) or --mcp (Model Context Protocol)".into()),
        },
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
            "--ymin" => spec.y_min = Some(num("--ymin", it.next())?),
            "--ymax" => spec.y_max = Some(num("--ymax", it.next())?),
            "--surface" => spec.form = engine::PlotForm::Surface,
            "--contour" => spec.form = engine::PlotForm::Contour,
            "--zmin" => spec.surface.z_min = Some(num("--zmin", it.next())?),
            "--zmax" => spec.surface.z_max = Some(num("--zmax", it.next())?),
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
        println!(
            "{}",
            serde_json::to_string_pretty(data).expect("plot serializes")
        );
    } else {
        for t in &data.traces {
            match &t.error {
                Some(e) => println!("{}: error: {e}", t.label),
                None if data.mesh.is_some() => {}
                None => {
                    let n: usize = t.segments.iter().map(Vec::len).sum();
                    println!("{}: {n} points in {} piece(s)", t.label, t.segments.len());
                }
            }
        }
        let [x0, x1] = data.x_range;
        let [y0, y1] = data.y_range;
        println!("x from {x0} to {x1}, y from {y0:.6} to {y1:.6}");
        if let Some(m) = &data.mesh {
            let [z0, z1] = m.z_range;
            println!("z from {z0:.6} to {z1:.6}, {} pieces", m.cells.len());
        }
        match &svg_path {
            Some(p) => println!("wrote {p}"),
            None => println!("(use --svg FILE to save the picture, --json for the points)"),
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
    println!(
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
    let units = opts.units.unwrap_or(ws.format.units);
    ws.format = opts.format;
    ws.format.units = units;
    let results = ws.recalculate();
    // a plot with a failing trace counts as an error too
    let failed = results
        .iter()
        .any(|r| r.kind == ResultKind::Error || r.error.is_some());
    if opts.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&results).expect("results serialize")
        );
    } else {
        for r in &results {
            if let Some(line) = text_line(r, opts.all) {
                println!("{line}");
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
        println!("vNomen REPL — type statements, 'help' for syntax, 'quit' to exit.");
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
                print!("{HELP}");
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
                println!("{}", serde_json::to_string(&r).expect("result serializes"));
            } else if let Some(text) = text_line(&r, true) {
                println!("{text}");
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
