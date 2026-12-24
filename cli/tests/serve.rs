//! Pipe requests into the real `vnomen-cli serve` binary and check the replies.

use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

/// Run `vnomen-cli serve <mode>` with these input lines; one parsed JSON value per output line.
fn serve(mode: &str, lines: &[Value]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vnomen-cli"))
        .args(["serve", mode])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("vnomen-cli starts");
    {
        let mut stdin = child.stdin.take().unwrap();
        for l in lines {
            writeln!(stdin, "{l}").unwrap();
        }
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).expect("each reply is JSON"))
        .collect()
}

#[test]
fn stdio_session_keeps_definitions() {
    let r = serve(
        "--stdio",
        &[
            json!({"id": 1, "cmd": "define", "expr": "F := 12 kN; L := 5 m"}),
            json!({"id": 2, "cmd": "eval", "expr": "M := F*L/4; M = kN*m"}),
            json!({"id": 3, "cmd": "eval", "expr": "M ="}),
            json!({"id": 4, "cmd": "eval", "expr": "diff(x^3, x) ->"}),
            json!({"id": "a", "cmd": "eval", "expr": "F + L ="}),
            json!({"id": 6, "cmd": "update_region", "region_id": 0, "source": "F := 10 kN"}),
            json!({"id": 7, "cmd": "eval", "expr": "F*L = kN*m"}),
            json!({"id": 8, "cmd": "list_regions"}),
            json!({"id": 9, "cmd": "nope"}),
            json!({"id": 10, "cmd": "quit"}),
            json!({"id": 11, "cmd": "eval", "expr": "1 ="}),
        ],
    );
    assert_eq!(r.len(), 10, "nothing is answered after quit: {r:?}");
    assert_eq!(r[0]["region_ids"], json!([0, 1]));
    assert_eq!(r[1]["result"], "15 kN*m");
    assert_eq!(r[1]["results"][1]["value"], 15.0);
    // eval keeps nothing: M was only defined inside request 2
    assert_eq!(r[2]["ok"], false);
    assert!(
        r[2]["error"]
            .as_str()
            .unwrap()
            .contains("'M' is not defined")
    );
    assert_eq!(r[3]["result"], "3*x^2");
    assert_eq!(r[4]["id"], "a", "ids of any type come back");
    assert!(
        r[4]["error"]
            .as_str()
            .unwrap()
            .contains("units do not match")
    );
    assert_eq!(
        r[6]["result"], "50 kN*m",
        "the update is used by later requests"
    );
    assert_eq!(r[7]["regions"][0]["kind"]["source"], "F := 10 kN");
    assert!(
        r[8]["error"]
            .as_str()
            .unwrap()
            .contains("unknown command 'nope'")
    );
    assert_eq!(r[9], json!({"id": 10, "ok": true}));
}

#[test]
fn stdio_files_and_bad_input() {
    let dir = std::env::temp_dir().join(format!("vnomen-serve-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("beam.vnomen");
    let html = dir.join("beam.html");
    let r = serve(
        "--stdio",
        &[
            json!({"cmd": "load", "text": "a := 3\nb := a^2\n@plot a*x | 0, 1"}),
            json!({"cmd": "save", "path": file}),
            json!({"cmd": "reset"}),
            json!({"cmd": "eval", "expr": "b ="}),
            json!({"cmd": "load", "path": file}),
            json!({"cmd": "eval", "expr": "b ="}),
            json!({"cmd": "export", "path": html}),
            json!("just a string"),
        ],
    );
    assert_eq!(r[0]["region_count"], 3);
    assert_eq!(r[0]["results"][2]["kind"], "plot");
    assert_eq!(
        r[0]["results"][2]["plot"]["traces"][0]["segments"],
        json!([]),
        "no points unless --plot-points"
    );
    assert_eq!(r[1]["ok"], true);
    assert_eq!(r[3]["ok"], false, "reset forgot b");
    assert_eq!(r[5]["result"], "9");
    assert!(std::fs::read_to_string(&html).unwrap().contains("<math"));
    assert!(r[7]["error"].as_str().unwrap().contains("JSON object"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn mcp_tables() {
    let call = |id: u32, name: &str, args: Value| json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}});
    let r = serve(
        "--mcp",
        &[
            call(1, "define", json!({"expr": "M_u := 12 kN*m"})),
            call(
                2,
                "add_table",
                json!({"cells": [["Case", "M", "Check"], ["LC1", "=M_u = kN*m", "=M_u <= 10 kN*m"]], "columns": [{"width": 90}, {"align": "right"}]}),
            ),
            call(
                3,
                "update_region",
                json!({"region_id": 1, "row": 2, "col": 3, "text": "=M_u <= 15 kN*m"}),
            ),
            call(4, "worksheet", json!({})),
        ],
    );
    let text = |k: usize| r[k]["result"]["content"][0]["text"].as_str().unwrap();
    assert_eq!(r[1]["result"]["isError"], false, "{}", r[1]);
    assert_eq!(text(1), "Case | M | Check\nLC1 | 12 kN*m | NOT OK");
    assert_eq!(r[2]["result"]["isError"], false, "{}", r[2]);
    assert!(
        text(3).ends_with("[1] table\nCase | M | Check\nLC1 | 12 kN*m | OK"),
        "{}",
        text(3)
    );
}

#[test]
fn mcp_handshake_and_tools() {
    let r = serve(
        "--mcp",
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "define", "arguments": {"expr": "F := 12 kN; L := 5 m"}}}),
            json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "calculate", "arguments": {"expr": "F*L/4 = kN*m"}}}),
            json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "calculate", "arguments": {"expr": "F + L ="}}}),
            json!({"jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": {"name": "add_plot", "arguments": {"traces": ["F/kN*x"], "x_min": 0, "x_max": 2}}}),
            json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": "worksheet", "arguments": {}}}),
            json!({"jsonrpc": "2.0", "id": 8, "method": "nope"}),
        ],
    );
    assert_eq!(r.len(), 8, "the notification gets no reply");
    assert_eq!(r[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(r[0]["result"]["serverInfo"]["name"], "vnomen");
    let names: Vec<&str> = r[1]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"calculate")
            && names.contains(&"define")
            && names.contains(&"export_worksheet")
    );
    let text = |k: usize| {
        r[k]["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert_eq!(text(2), "F := 12000 N\nL := 5 m");
    assert_eq!(r[2]["result"]["isError"], false);
    assert_eq!(text(3), "F*L/4 = 15 kN*m");
    assert_eq!(r[4]["result"]["isError"], true);
    assert_eq!(
        text(4),
        "error in 'F + L =': units do not match: N and m (column 1)",
        "the error is shown once"
    );
    assert_eq!(r[5]["result"]["isError"], false, "{}", r[5]);
    assert_eq!(r[6]["id"], 7);
    let sheet = text(6);
    assert_eq!(
        sheet.lines().next().unwrap(),
        "[0] F := 12 kN   →   F := 12000 N"
    );
    assert!(sheet.contains("[2] plot of F/kN*x"), "{sheet}");
    assert_eq!(
        r[6]["result"]["structuredContent"]["regions"][2]["kind"]["type"],
        "plot"
    );
    // unknown methods are JSON-RPC errors
    let last = r.last().unwrap();
    assert_eq!(last["error"]["code"], -32601);
}

#[test]
fn a_request_that_takes_too_long_is_stopped() {
    let slow = "sum(sum(i*j, i, 1, 900000), j, 1, 900000) =";
    let requests = [
        json!({"id": 1, "cmd": "eval", "expr": slow}),
        json!({"id": 2, "cmd": "eval", "expr": "1 + 1 ="}),
    ];
    let mut child = Command::new(env!("CARGO_BIN_EXE_vnomen-cli"))
        .args(["serve", "--stdio", "--timeout", "0.5"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    for r in &requests {
        writeln!(child.stdin.as_mut().unwrap(), "{r}").unwrap();
    }
    let out = String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap();
    let replies: Vec<Value> = out
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(replies[0]["error"].as_str().unwrap().contains("stopped"));
    assert_eq!(replies[1]["result"], "2");
}

#[test]
fn load_names_what_it_does_not_know_and_save_keeps_it() {
    let sheet = r#"{"glow": 1, "regions": [{"id": 0, "x": 0, "y": 0, "tint": "red",
        "kind": {"type": "math", "source": "1 + 1 ="}}]}"#;
    let path = std::env::temp_dir().join(format!("vnomen-unknown-{}.vnomen", std::process::id()));
    let r = serve(
        "--stdio",
        &[
            json!({"cmd": "load", "text": sheet}),
            json!({"cmd": "update_region", "region_id": 0, "source": "1 + 2 ="}),
            json!({"cmd": "save", "path": path}),
            json!({"cmd": "load", "text": "1 ="}),
        ],
    );
    assert_eq!(r[0]["unknown"], json!(["glow", "regions.tint"]));
    assert!(r[2]["ok"] == true && r[3].get("unknown").is_none(), "{r:?}");
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(
        (&saved["glow"], &saved["regions"][0]["tint"]),
        (&json!(1), &json!("red"))
    );
}
