//! Recursion without an end is an error, not a crash: the program's own stack
//! (set in build.rs) must hold the deepest calls the engine allows.

use std::process::Command;

#[test]
fn endless_recursion_is_an_error() {
    for script in [
        "f(n) := f(n+1); f(1) =",
        "f(n) := if(n > 500, 0, 1 + 2*(3 + sqrt(4*(5 + f(n+1))))); f(1) =",
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_vnomen-cli"))
            .args(["eval", script])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stderr) + String::from_utf8_lossy(&out.stdout);
        assert!(
            text.contains("too many nested calls"),
            "{script}: {text} ({})",
            out.status
        );
    }
}
