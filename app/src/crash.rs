//! When the program crashes: a report of what went wrong, and the open
//! worksheet saved, both in `%APPDATA%\vNomen\crashes`.
//!
//! The panic hook writes the report (message, where, backtrace) as soon as a
//! panic starts, from any thread. A panic while drawing a frame is caught in
//! `VnomenApp::ui`, which then saves the worksheet, adds it to File → Recent
//! and tells the user where both files are before the program closes.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Mutex;

/// The report written for the last panic.
static LAST_REPORT: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Where crash reports and rescued worksheets go.
pub(crate) fn dir() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    let dir = base.join("vNomen").join("crashes");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// `2026-12-10 07-45-03` (local time), safe in file names.
pub(crate) fn timestamp() -> String {
    let (y, m, d, h, min, s) = engine::date::now();
    format!("{y}-{m:02}-{d:02} {h:02}-{min:02}-{s:02}")
}

/// Write a crash report for every panic; the usual message still goes to the terminal.
pub(crate) fn install_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        default(info);
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(no message)".into());
        let place = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_default();
        let thread = std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_string();
        let mut report = String::new();
        let _ = writeln!(
            report,
            "vNomen {} crashed at {} UTC",
            env!("CARGO_PKG_VERSION"),
            timestamp()
        );
        let _ = writeln!(
            report,
            "thread: {thread}\nwhere:  {place}\nwhat:   {message}\n"
        );
        let _ = writeln!(
            report,
            "backtrace:\n{}",
            std::backtrace::Backtrace::force_capture()
        );
        let Some(dir) = dir() else { return };
        let path = dir.join(format!("crash {}.txt", timestamp()));
        if std::fs::write(&path, report).is_ok() {
            eprintln!("crash report: {}", path.display());
            if let Ok(mut last) = LAST_REPORT.lock() {
                *last = Some(path);
            }
        }
    }));
}

/// The report written for the last panic, if any.
pub(crate) fn last_report() -> Option<PathBuf> {
    LAST_REPORT.lock().ok().and_then(|l| l.clone())
}
