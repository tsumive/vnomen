//! The interface scripts rely on stays as it is: tests/interface holds a call of
//! every command, flag, parameter and tool, with the answer it gave.
//!
//! What an answer held must still be there and be the same; more may be added.
//! The words of messages, help and descriptions may change. A new call goes in
//! without its answer, and
//!
//! ```text
//! VNOMEN_ADD_ANSWERS=1 cargo test -p cli --test interface
//! ```
//!
//! fills in what is missing. Answers that are there are never replaced: that
//! would break the promise in docs/CLI.md.

use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/interface")
}

fn read(name: &str) -> Vec<Value> {
    let text = std::fs::read_to_string(folder().join(name)).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// Run vnomen-cli in a folder of its own: (exit code, stdout).
fn call(work: &Path, args: &[&str], stdin: &str) -> (i32, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vnomen-cli"))
        .args(args)
        .current_dir(work)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // it may end without reading
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    (out.status.code().unwrap(), text.replace("\r\n", "\n"))
}

fn work_folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("vnomen-interface-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for sheet in ["sheet.vnomen", "rare.vnomen"] {
        std::fs::copy(folder().join(sheet), dir.join(sheet)).unwrap();
    }
    dir
}

/// Text output without the words of messages and hints.
fn frozen(text: &str) -> Vec<&str> {
    (text.lines())
        .filter(|l| !l.starts_with('('))
        .map(|l| match l.split_once(": error: ") {
            Some((what, _)) => what,
            None if l.starts_with("error in '") => l.split_once("': ").map_or(l, |(what, _)| what),
            None => l,
        })
        .collect()
}

/// Is all of `old` in `new`? The first thing that is not goes to `out`.
fn holds(old: &Value, new: &Value, at: &str, out: &mut Vec<String>) {
    let key = at.rsplit('.').next().unwrap_or("");
    let same_kind = std::mem::discriminant(old) == std::mem::discriminant(new);
    match (old, new) {
        // words for people
        _ if [
            "message",
            "error",
            "warning",
            "description",
            "instructions",
            "params",
        ]
        .contains(&key)
            && old.is_string() =>
        {
            if !same_kind {
                out.push(format!("{at}: {old} → {new}"));
            }
        }
        (_, Value::String(_)) if key == "version" && old.is_string() => {}
        (Value::Object(a), Value::Object(b)) => {
            for (k, v) in a {
                match b.get(k) {
                    Some(n) => holds(v, n, &format!("{at}.{k}"), out),
                    None => out.push(format!("{at}.{k} is gone")),
                }
            }
            // a tool must not ask for more than it did
            if let Some(now) = b.get("required").and_then(Value::as_array) {
                let before = a.get("required").and_then(Value::as_array);
                for r in now {
                    if !before.is_some_and(|l| l.contains(r)) {
                        out.push(format!("{at}: {r} is required now"));
                    }
                }
            }
        }
        // lists of names: more may come, in any order
        (Value::Array(a), Value::Array(b)) if ["enum", "commands", "tools"].contains(&key) => {
            let name = |v: &Value| v.get("cmd").or(v.get("name")).unwrap_or(v).clone();
            for v in a {
                match b.iter().find(|n| name(n) == name(v)) {
                    Some(n) => holds(v, n, &format!("{at}.{}", name(v)), out),
                    None => out.push(format!("{at}: {} is gone", name(v))),
                }
            }
        }
        (Value::Array(_), Value::Array(_)) if key == "required" => {}
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (i, (a, b)) in a.iter().zip(b).enumerate() {
                holds(a, b, &format!("{at}.{i}"), out);
            }
        }
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            if (a - b).abs() > 1e-9 * a.abs().max(1.0) {
                out.push(format!("{at}: {a} → {b}"));
            }
        }
        _ if old == new => {}
        (Value::String(a), Value::String(b)) if frozen(a) == frozen(b) => {}
        _ => out.push(format!("{at}: {old} → {new}")),
    }
}

/// Compare each example's `reply` with what comes now; fill in missing ones when asked.
fn check(file: &str, mut examples: Vec<Value>, replies: Vec<Value>) {
    assert_eq!(examples.len(), replies.len(), "{file}: one answer each");
    let mut wrong = Vec::new();
    let mut added = false;
    for (example, now) in examples.iter_mut().zip(replies) {
        let what = example.get("args").or(example.get("send")).unwrap();
        let what: String = what.to_string().chars().take(160).collect();
        match example.get("reply") {
            Some(old) => holds(old, &now, &what, &mut wrong),
            None if std::env::var_os("VNOMEN_ADD_ANSWERS").is_some() => {
                example["reply"] = now;
                added = true;
            }
            None => wrong.push(format!("{what} has no answer yet")),
        }
    }
    if added {
        let lines: Vec<String> = examples.iter().map(Value::to_string).collect();
        let text = format!("[\n{}\n]\n", lines.join(",\n"));
        std::fs::write(folder().join(file), text).unwrap();
    }
    assert!(wrong.is_empty(), "{file}:\n{}", wrong.join("\n"));
}

#[test]
fn command_line() {
    let work = work_folder("cli");
    let examples = read("cli.json");
    let replies = (examples.iter())
        .map(|e| {
            let args: Vec<&str> = (e["args"].as_array().unwrap().iter())
                .map(|a| a.as_str().unwrap())
                .collect();
            let (exit, out) = call(&work, &args, e["stdin"].as_str().unwrap_or(""));
            // JSON, or JSON lines, or text; lists for people are only for people
            let lines: Vec<Value> = (out.lines())
                .map_while(|l| serde_json::from_str(l).ok())
                .collect();
            let out = match serde_json::from_str(&out) {
                Ok(v) => v,
                Err(_) if !lines.is_empty() => json!(lines),
                Err(_) if ["help", "functions", "units"].contains(&args[0]) => {
                    json!({ "is_empty": out.is_empty() })
                }
                Err(_) if args[0] == "--version" => {
                    json!(out.replace(env!("CARGO_PKG_VERSION"), "<version>"))
                }
                Err(_) => json!(out),
            };
            json!({ "exit": exit, "out": out })
        })
        .collect();
    for made in ["out.html", "out.docx", "out.vnomen", "out.svg"] {
        assert!(work.join(made).metadata().unwrap().len() > 100, "{made}");
    }
    std::fs::remove_dir_all(&work).unwrap();
    check("cli.json", examples, replies);
}

fn server(mode: &str, file: &str) {
    let work = work_folder(mode.trim_start_matches('-'));
    let examples = read(file);
    let lines: String = examples
        .iter()
        .map(|e| format!("{}\n", e["send"]))
        .collect();
    let (exit, out) = call(&work, &["serve", mode], &lines);
    assert_eq!(exit, 0);
    std::fs::remove_dir_all(&work).unwrap();
    let replies = out.lines().map(|l| serde_json::from_str(l).unwrap());
    check(file, examples, replies.collect());
}

#[test]
fn json_lines() {
    server("--stdio", "stdio.json");
}

#[test]
fn mcp() {
    server("--mcp", "mcp.json");
}

#[test]
fn this_test_notices_what_breaks_a_script() {
    let old = json!({ "a": 1, "enum": ["x"], "t": { "p": "s", "message": "old words" } });
    let differs = |new: Value| {
        let mut out = Vec::new();
        holds(&old, &new, "", &mut out);
        !out.is_empty()
    };
    // more, and other words for people
    assert!(!differs(
        json!({ "a": 1, "b": 2, "enum": ["y", "x"], "t": { "p": "s", "message": "new" } })
    ));
    let t = json!({ "p": "s", "message": "" });
    assert!(
        differs(json!({ "a": 2, "enum": ["x"], "t": t })),
        "another value"
    );
    assert!(differs(json!({ "enum": ["x"], "t": t })), "a field gone");
    assert!(
        differs(json!({ "a": "1", "enum": ["x"], "t": t })),
        "another type"
    );
    assert!(
        differs(json!({ "a": 1, "enum": ["y"], "t": t })),
        "a choice gone"
    );
    assert!(differs(
        json!({ "a": 1, "enum": ["x"], "t": t, "required": ["n"] })
    ));
}
