//! Whatever a file or a formula holds, the engine answers with a result or an
//! error, never with a crash: worksheets, formulas and CSV files that work are
//! cut off, altered and mixed, then read, calculated and exported.
//!
//! The changes are random but the same on every run. To look further:
//! `VNOMEN_DAMAGE_SECONDS=60 cargo test -p engine --test damaged -- --nocapture`
//! runs for that long, from another beginning each time. A failure names its
//! number and prints the input.

use engine::{Stop, Worksheet, csv, document, docx, export};
use serde_json::Value;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::time::{Duration, Instant};

/// xorshift64*: small, and the same everywhere.
struct Random(u64);

impl Random {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % n.max(1)
    }

    fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len())]
    }
}

#[rustfmt::skip]
const PIECES: &[&str] = &[
    "(", ")", "[", "]", ",", ";", ":=", "=", "==", "->", "→", "^", "_", "!", "|", "\"", "'", ".", "..", "e", "E", "i",
    "-", "+", "*", "/", "<", "<=", " ", "\t", "\n", "\0", "\u{feff}", "é", "µ", "°", "Σ", "𝑥", "0", "1", "-1", "2",
    "0.5", "1e308", "-1e308", "1e-320", "9999999999999999999999", "171", "1000000", "kN", "m", "deg", "%", "NaN",
    "inf", "x", "T", "A^T", "[1, 2; 3, 4]", "[]", "[1; 2; 3]", "sum(k, k, 1, 3)", "f(x)", "f(x) := x", "if(1, 2, 3)",
    "det(", "inverse(", "solve(x^2 - 2, x)", "integral(x, x, 0, 1)", "diff(x^x, x)", "range(0, 1, ", "submatrix(",
    "factor(", "expand(", "include \"a\"", "READCSV(\"a\")", "unit q := ", "given", "find(", "1..",
];

const NUMBERS: &[f64] = &[
    0.0,
    -0.0,
    1.0,
    -1.0,
    0.5,
    1e-300,
    1e10,
    -1e10,
    1e38,
    1e39,
    -1e39,
    1e300,
    9007199254740993.0,
];

fn change_text(r: &mut Random, text: &str) -> String {
    let mut c: Vec<char> = text.chars().collect();
    for _ in 0..=r.below(4) {
        let at = r.below(c.len() + 1);
        let to = (at + r.below(12)).min(c.len());
        match r.below(6) {
            0 => c.truncate(at),
            1 => drop(c.drain(at..to)),
            2 => {
                let again = c[at..to].to_vec();
                c.splice(at..at, again);
            }
            3 => {
                let from = r.below(c.len() + 1);
                let part = c[from..(from + 12).min(c.len())].to_vec();
                c.splice(at..to, part);
            }
            _ => drop(c.splice(at..at, r.pick(PIECES).chars())),
        }
    }
    c.into_iter().collect()
}

/// Change one or two of the values in `v`, keeping it JSON.
fn change_json(r: &mut Random, v: &mut Value) {
    // go down somewhere, more often than not
    if r.below(8) > 0 {
        let inner = match v {
            Value::Array(a) if !a.is_empty() => {
                let i = r.below(a.len());
                a.get_mut(i)
            }
            Value::Object(o) if !o.is_empty() => {
                let i = r.below(o.len());
                o.values_mut().nth(i)
            }
            _ => None,
        };
        if let Some(inner) = inner {
            return change_json(r, inner);
        }
    }
    match v {
        Value::Number(_) if r.below(6) > 0 => *v = (*r.pick(NUMBERS)).into(),
        Value::Number(_) => *v = (*r.pick(&[0, 1, 200, u64::MAX])).into(),
        Value::String(s) => *s = change_text(r, s),
        Value::Bool(b) => *b = !*b,
        Value::Array(a) if !a.is_empty() => {
            let i = r.below(a.len());
            match r.below(3) {
                0 => drop(a.remove(i)),
                1 => a.push(a[i].clone()),
                _ => a.clear(),
            }
        }
        Value::Object(o) if !o.is_empty() => {
            let i = r.below(o.len());
            let key = o.keys().nth(i).cloned().unwrap();
            let value = o.remove(&key).unwrap();
            // sometimes under a name nobody knows
            if r.below(3) == 0 {
                o.insert(change_text(r, &key), value);
            }
        }
        _ => *v = Value::Null,
    }
}

/// Everything the engine does with a worksheet.
fn use_sheet(ws: &Worksheet) {
    let stop = Stop::after(Duration::from_millis(400));
    let results = stop.run(|| ws.recalculate());
    let _ = export::to_html(ws, &results, "x");
    let _ = docx::to_docx(ws, &results, "x", &|_, _, _| None);
    let again = document::from_json(&document::to_json(ws));
    // what can be opened can be saved and opened again
    let again = again.unwrap_or_else(|e| panic!("saved, but not readable: {e}"));
    assert_eq!(again.regions.len(), ws.regions.len());
    assert_eq!(again.unknown_fields(), ws.unknown_fields());
    let _ = ws.names_before(u64::MAX);
}

struct Seeds {
    sheets: Vec<Value>,
    lines: Vec<String>,
}

fn seeds() -> Seeds {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files: Vec<_> = ["examples", "tests/shots"]
        .iter()
        .flat_map(|d| std::fs::read_dir(root.join(d)).unwrap())
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "vnomen"))
        .collect();
    files.sort();
    let mut lines: Vec<String> = Vec::new();
    let mut sheets = Vec::new();
    for f in files {
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap();
        let Value::Array(regions) = v["regions"].take() else {
            continue;
        };
        for r in &regions {
            if let Some(s) = r["kind"]["source"].as_str() {
                lines.push(s.to_string());
            }
        }
        // small worksheets, so that many can be tried
        for part in regions.chunks(6) {
            let mut small = v.clone();
            small["regions"] = part.to_vec().into();
            sheets.push(small);
        }
    }
    // every function, as the list of them shows it
    for b in engine::builtins::BUILTINS {
        for end in ["=", "->"] {
            lines.push(format!("{} {end}", b.signature));
        }
    }
    Seeds { sheets, lines }
}

/// The input of number `n`, and what is done with it.
fn one(seeds: &Seeds, n: u64) -> (String, fn(&str)) {
    let mut r = Random::new(n + 1);
    match r.below(10) {
        0..4 => {
            let mut v = r.pick(&seeds.sheets).clone();
            for _ in 0..=r.below(3) {
                change_json(&mut r, &mut v);
            }
            let text = serde_json::to_string(&v).unwrap();
            let text = if r.below(10) == 0 {
                change_text(&mut r, &text)
            } else {
                text
            };
            (text, |t| {
                if let Ok(ws) = document::parse(t) {
                    use_sheet(&ws);
                }
            })
        }
        4..9 => {
            let mut text = String::from("x := 2\nf(x) := x^2\nA := [1, 2; 3, 4]\n");
            for _ in 0..=r.below(3) {
                let line = r.pick(&seeds.lines).clone();
                text += &change_text(&mut r, &line);
                text.push('\n');
            }
            (text, |t| {
                // not from_script, which takes its time over long calculations
                let mut ws = Worksheet::new();
                for (i, line) in t.lines().enumerate() {
                    ws.add_math(0.0, 30.0 * i as f32, line);
                }
                ws.regions.iter_mut().for_each(|r| r.fsa = true);
                use_sheet(&ws);
            })
        }
        _ => {
            let csv = "Case;F [kN];x\nLC1;1,5;2e3\n\"a\"\"b\";3 kN;-4\n5,6,7\n";
            (change_text(&mut r, csv), |t| drop(csv::parse(t)))
        }
    }
}

#[test]
fn damaged_input_never_crashes() {
    let seconds: Option<u64> = std::env::var("VNOMEN_DAMAGE_SECONDS")
        .ok()
        .and_then(|s| s.parse().ok());
    let first = match (seconds, std::env::var("VNOMEN_DAMAGE_FROM")) {
        (_, Ok(n)) => n.parse().unwrap(),
        (Some(_), _) => std::process::id() as u64 * 1_000_000,
        _ => 0,
    };
    const THREADS: u64 = 4;
    const EACH: u64 = 4000;
    let start = Instant::now();
    let seeds = seeds();
    std::panic::set_hook(Box::new(|_| {}));
    let work = |k: u64| {
        let mut failed = Vec::new();
        for i in 0.. {
            let done = match seconds {
                Some(s) => start.elapsed().as_secs() >= s,
                None => i >= EACH,
            };
            if done || failed.len() >= 10 {
                break;
            }
            let n = first + i * THREADS + k;
            let (input, run) = one(&seeds, n);
            let began = Instant::now();
            if let Err(e) = catch_unwind(AssertUnwindSafe(|| run(&input))) {
                let why = (e.downcast_ref::<String>().cloned())
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()));
                failed.push(format!("{n}: {}\n{input}\n", why.unwrap_or_default()));
            } else if began.elapsed() > Duration::from_secs(8) {
                failed.push(format!("{n}: took {:?}\n{input}\n", began.elapsed()));
            }
        }
        failed
    };
    let work = &work;
    let failed: Vec<String> = std::thread::scope(|scope| {
        // as much stack as a calculation has in the app
        let threads: Vec<_> = (0..THREADS)
            .map(|k| {
                std::thread::Builder::new()
                    .stack_size(16 << 20)
                    .spawn_scoped(scope, move || work(k))
                    .unwrap()
            })
            .collect();
        threads
            .into_iter()
            .flat_map(|t| t.join().unwrap())
            .collect()
    });
    let _ = std::panic::take_hook();
    assert!(
        failed.is_empty(),
        "{} failed\n{}",
        failed.len(),
        failed.join("\n")
    );
}
