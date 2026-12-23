//! `include "materials.vnomen"` in the window: notice when an included file
//! changes on disk and calculate again, open it in a window of its own, and
//! Insert → Include.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use eframe::egui;
use engine::include::{self, Stamp};

use crate::VnomenApp;

/// How often the included files are looked at.
const EVERY: Duration = Duration::from_secs(2);

type Stamps = Vec<(PathBuf, Stamp)>;

/// The included files as they were when last looked at.
#[derive(Default)]
pub(crate) struct Watch {
    stamps: Stamps,
    /// When to look next (window time).
    next: f64,
    /// A look in progress, on a thread of its own: a network drive may be slow.
    looking: Option<Receiver<Stamps>>,
}

impl VnomenApp {
    /// Each frame: calculate again when an included file has changed.
    pub(crate) fn watch_includes(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.watch.looking {
            match rx.try_recv() {
                Ok(now) => {
                    self.watch.looking = None;
                    let same_files = now.len() == self.watch.stamps.len()
                        && now.iter().zip(&self.watch.stamps).all(|(a, b)| a.0 == b.0);
                    // other files than before: one may have changed since it was read
                    self.dirty |= now != self.watch.stamps;
                    if same_files && now != self.watch.stamps {
                        let changed = now.iter().zip(&self.watch.stamps).find(|(a, b)| a != b);
                        if let Some(((path, _), _)) = changed {
                            self.status = format!(
                                "{} changed — calculated again",
                                crate::files::display_name(Some(path))
                            );
                        }
                    }
                    self.watch.stamps = now;
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(100));
                    return;
                }
                Err(TryRecvError::Disconnected) => self.watch.looking = None,
            }
        }
        let includes = self.ws.regions.iter().any(|r| {
            matches!(&r.kind, engine::RegionKind::Math { source }
                if source.trim_start().to_lowercase().starts_with("include"))
        });
        if !includes {
            self.watch.stamps.clear();
            return;
        }
        let now = ctx.input(|i| i.time);
        if now >= self.watch.next {
            self.watch.next = now + EVERY.as_secs_f64();
            let (tx, rx) = mpsc::channel();
            let ws = self.ws.clone();
            let ctx = ctx.clone();
            let started = std::thread::Builder::new()
                .name("includes".into())
                .spawn(move || {
                    let stamps = include::files(&ws)
                        .into_iter()
                        .map(|p| {
                            let s = include::stamp(&p);
                            (p, s)
                        })
                        .collect();
                    let _ = tx.send(stamps);
                    ctx.request_repaint();
                });
            if started.is_ok() {
                self.watch.looking = Some(rx);
            }
        }
        ctx.request_repaint_after(EVERY);
    }

    /// Open an included worksheet in a window of its own, so that a change
    /// saved there shows in this one.
    pub(crate) fn open_included(&mut self, file: &str) {
        let path = match include::resolve(file, self.ws.base_dir.as_deref()) {
            Ok(p) if p.is_file() => p,
            Ok(p) => {
                self.status = format!("There is no file '{}'", p.display());
                return;
            }
            Err(e) => {
                self.status = e;
                return;
            }
        };
        self.open_in_new_window(&path);
    }

    /// Start vNomen once more, with this worksheet.
    pub(crate) fn open_in_new_window(&mut self, path: &Path) {
        let opened = std::env::current_exe().and_then(|exe| {
            let mut window = std::process::Command::new(exe);
            window.arg(path);
            // a scripted run (shot.rs) must not run its script in there again
            for (name, _) in std::env::vars_os() {
                if name.to_string_lossy().starts_with("VNOMEN_") {
                    window.env_remove(name);
                }
            }
            window.spawn()
        });
        self.status = match opened {
            Ok(_) => format!(
                "Opened {} in a new window",
                crate::files::display_name(Some(path))
            ),
            Err(e) => format!("Could not open a window for {}: {e}", path.display()),
        };
    }

    /// Insert → Include: pick a worksheet; its definitions come in here.
    pub(crate) fn insert_include(&mut self) {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Include the definitions of a worksheet")
            .add_filter(
                "vNomen worksheet",
                &[engine::document::EXTENSION, engine::document::OLD_EXTENSION],
            );
        if let Some(dir) = self.file.as_deref().and_then(Path::parent) {
            dialog = dialog.set_directory(dir);
        }
        let Some(path) = dialog.pick_file() else {
            return;
        };
        let file = include::relative(&path, self.ws.base_dir.as_deref());
        self.stop_editing();
        self.prune_empty(None);
        let before = self.ws.clone();
        let at = self.spot_below_selection();
        self.clear_spot(egui::Rect::from_min_size(at, egui::vec2(300.0, 30.0)));
        let id = self.ws.add_math(at.x, at.y, format!("include \"{file}\""));
        self.push_undo(before);
        self.selected = Some(id);
        self.dirty = true;
    }
}
