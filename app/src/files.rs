//! Worksheet files in the app: Open, Save, Save As, Export HTML, recent files,
//! the "save changes?" question (on New, Open and closing the window), and
//! the settings kept between sessions (theme, recent files).

use crate::VnomenApp;
use crate::dialogs::{self, Dialog, Problem};
use eframe::egui::{self, ViewportCommand};
use engine::include::{self, Stamp};
use engine::{FormatOptions, Worksheet, document};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MAX_RECENT: usize = 8;

/// Settings kept between sessions, in `%APPDATA%\vNomen\settings.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub recent: Vec<PathBuf>,
    /// Save the worksheet every this many minutes when it has changes (0: off).
    pub autosave_minutes: u32,
    /// Section lines, names and margin controls are shown (View → Sections).
    pub show_sections: bool,
    pub dark: bool,
    /// Number format for new worksheets.
    pub format: FormatOptions,
    /// Interface size, × the Windows display scale (1.0 = follow Windows).
    pub ui_scale: f32,
    /// Zoom of the worksheet page.
    pub canvas_zoom: f32,
    /// Installed font family for math; `None` = the built-in Libertinus Math.
    pub math_font: Option<String>,
    /// Redefining a name already in use is an error (otherwise a warning).
    pub strict_names: bool,
    /// Natural view: `:=` shown as `=`, result `=` in blue.
    pub natural: bool,
    /// Dot grid on the page.
    pub grid: bool,
    /// Page view: the worksheet as sheets of paper with margins.
    pub page_view: bool,
    /// Things move: on, off, or as the desktop says.
    pub animation: crate::motion::Mode,
    /// Copied math keeps the definition sign `:=` (otherwise it is pasted as `=`).
    pub copy_define: bool,
    /// The version whose first start showed the introduction.
    pub introduced: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            recent: Vec::new(),
            autosave_minutes: 5,
            show_sections: true,
            dark: false,
            format: FormatOptions::default(),
            ui_scale: 1.0,
            canvas_zoom: 1.0,
            math_font: None,
            strict_names: false,
            natural: false,
            grid: true,
            page_view: false,
            copy_define: false,
            introduced: String::new(),
            animation: crate::motion::Mode::default(),
        }
    }
}

/// A recent file from before the rename (RustMath → vNomen) that is not
/// there any more: the same file with the new extension, or in a folder
/// named `rustmath` that is now `vnomen`, when that one exists.
fn renamed(path: &Path) -> PathBuf {
    let folder: PathBuf = path
        .components()
        .map(|c| match c {
            std::path::Component::Normal(n) if n.eq_ignore_ascii_case("rustmath") => {
                std::path::Component::Normal("vnomen".as_ref())
            }
            c => c,
        })
        .collect();
    let is_old = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(document::OLD_EXTENSION));
    // a name from after the rename is not looked up: on a network drive that is
    // gone each look takes many seconds, and the window waits for it
    if (!is_old && folder == path) || path.exists() {
        return path.to_path_buf();
    }
    let candidates = [
        path.with_extension(document::EXTENSION),
        folder.clone(),
        folder.with_extension(document::EXTENSION),
    ];
    candidates
        .into_iter()
        .filter(|c| is_old || c.extension() == path.extension())
        .find(|c| c.exists())
        .unwrap_or_else(|| path.to_path_buf())
}

/// Where programs keep their settings: `%APPDATA%` on Windows,
/// `~/Library/Application Support` on macOS, `~/.config` on Linux.
fn config_base() -> Option<PathBuf> {
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return home().map(|h| h.join("Library").join("Application Support"));
    }
    std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| home().map(|h| h.join(".config")))
}

/// `%APPDATA%\vNomen`: settings, autosaved copies, templates, crash reports.
pub(crate) fn settings_dir() -> Option<PathBuf> {
    config_base().map(|b| b.join("vNomen"))
}

fn prefs_path() -> Option<PathBuf> {
    let base = config_base()?;
    let path = base.join("vNomen").join("settings.json");
    // settings from before the rename (RustMath) carry over once
    let old = base.join("RustMath").join("settings.json");
    if !path.exists() && old.exists() {
        let _ = std::fs::create_dir_all(base.join("vNomen"));
        let _ = std::fs::copy(&old, &path);
    }
    Some(path)
}

/// The settings to read and write. A screenshot run must not touch the
/// user's: it has the defaults, or the file named by `VNOMEN_PREFS`.
fn settings_file() -> Option<PathBuf> {
    if std::env::var_os("VNOMEN_SCREENSHOT").is_some() {
        return std::env::var_os("VNOMEN_PREFS").map(PathBuf::from);
    }
    prefs_path()
}

impl Prefs {
    pub fn load() -> Self {
        settings_file()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str::<Self>(&t).ok())
            .map(|mut p| {
                // a hand-edited file must not make the app unusable
                p.ui_scale = p.ui_scale.clamp(0.5, 3.0);
                p.canvas_zoom = p.canvas_zoom.clamp(crate::ZOOM_MIN, crate::ZOOM_MAX);
                p.recent = p.recent.into_iter().map(|r| renamed(&r)).collect();
                p
            })
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = settings_file() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = document::write_atomic(&path, &json);
        }
    }

    pub fn add_recent(&mut self, path: &Path) {
        // absolute, but without the verbatim `\?\` prefix canonicalize() adds on Windows
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        self.recent.retain(|p| *p != path);
        self.recent.insert(0, path);
        self.recent.truncate(MAX_RECENT);
    }
}

/// Was the file changed by another program since it was opened or saved here?
/// `disk` is its stamp from then, `saved` what it held. A newer date alone
/// (a sync program touched it) does not count. A deleted file does not either:
/// saving brings it back.
fn changed_elsewhere(path: &Path, disk: Stamp, saved: &Worksheet) -> bool {
    let now = include::stamp(path);
    now.is_some() && now != disk && !document::load(path).is_ok_and(|ws| ws.same_content(saved))
}

/// A Save that stopped because the file was changed by another program.
pub struct Conflict {
    path: PathBuf,
    /// What was to follow the save (closing, opening another file…).
    then: Option<Pending>,
}

/// Something that would throw away unsaved changes, waiting for the user's answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Pending {
    New,
    /// A new worksheet from a template.
    NewFrom(crate::templates::Template),
    /// Open this file, or ask for one.
    Open(Option<PathBuf>),
    Close,
}

/// The worksheet as it was last saved or opened (to tell whether it changed).
#[derive(Debug, Clone, Default)]
pub struct Saved(Worksheet);

impl Saved {
    pub fn of(ws: &Worksheet) -> Self {
        Self(ws.clone())
    }
}

pub fn display_name(path: Option<&Path>) -> String {
    path.and_then(|p| p.file_name())
        .map_or_else(|| "Untitled".into(), |n| n.to_string_lossy().into_owned())
}

impl VnomenApp {
    pub(crate) fn modified(&self) -> bool {
        // an empty new sheet has nothing worth saving
        let empty = self.ws.regions.iter().all(
            |r| matches!(&r.kind, engine::RegionKind::Math { source } if source.trim().is_empty()),
        );
        !self.ws.same_content(&self.saved.0) && !(self.file.is_none() && empty)
    }

    /// Window title: `beam.vnomen* — vNomen`.
    pub(crate) fn update_title(&mut self, ctx: &egui::Context) {
        let title = if self.start_open {
            "vNomen".to_string()
        } else {
            format!(
                "{}{} — vNomen",
                display_name(self.file.as_deref()),
                if self.modified() { "*" } else { "" }
            )
        };
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    /// Do `p` now, or first ask about unsaved changes.
    pub(crate) fn request(&mut self, ctx: &egui::Context, p: Pending) {
        self.stop_editing();
        if self.modified() {
            self.confirm = Some(p);
        } else {
            self.proceed(ctx, p);
        }
    }

    pub(crate) fn proceed(&mut self, ctx: &egui::Context, p: Pending) {
        match p {
            Pending::New => self.new_sheet(),
            Pending::NewFrom(t) => self.open_template(&t),
            Pending::Open(Some(path)) => self.open_path_slow(ctx, path),
            Pending::Open(None) => {
                let mut dialog = rfd::FileDialog::new()
                    .set_title("Open worksheet")
                    .add_filter(
                        "vNomen worksheet",
                        &[document::EXTENSION, document::OLD_EXTENSION],
                    )
                    .add_filter("Text script", &["txt", "rm"])
                    .add_filter("All files", &["*"]);
                if let Some(dir) = self.file.as_deref().and_then(Path::parent) {
                    dialog = dialog.set_directory(dir);
                }
                if let Some(path) = dialog.pick_file() {
                    self.open_path_slow(ctx, path);
                }
            }
            Pending::Close => {
                self.allow_close = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    pub(crate) fn new_sheet(&mut self) {
        let mut ws = Worksheet::new();
        ws.format = self.prefs.format;
        self.load_sheet(ws, None);
        let before = self.ws.clone();
        let id = self.ws.add_math(0.0, 0.0, "");
        self.saved = Saved::of(&self.ws);
        self.edit_snapshot = Some(before);
        self.editor = Some(self.new_editor(id, ""));
        self.selected = Some(id);
        self.editing = Some(id);
        self.status = "New worksheet".into();
    }

    /// Replace the worksheet (history cleared: undo cannot cross files).
    pub(crate) fn load_sheet(&mut self, ws: Worksheet, file: Option<PathBuf>) {
        self.start_open = false;
        self.fsa_heights.clear();
        self.motion.new_sheet();
        self.equals.clear();
        self.bare_sizes.clear();
        self.stop_editing();
        self.saved = Saved::of(&ws);
        self.ws = ws;
        self.ws.base_dir = file.as_deref().map(engine::document::folder_of);
        self.ws.path = file.clone();
        self.last_error_at = None;
        self.enter_ready = None;
        self.disk = file.as_deref().and_then(include::stamp);
        self.file = file;
        // another untitled worksheet: its auto-saved copy gets a file of its own
        self.autosave_path = None;
        self.autosave_due = None;
        self.undo.clear();
        self.redo.clear();
        self.selected = None;
        self.editing = None;
        self.editor = None;
        self.plot_text = None;
        self.backstage_open = false;
        self.scroll_to = Some(0.0);
        self.dirty = true;
    }

    /// Open a worksheet, shown as loading when opening takes a while.
    fn open_path_slow(&mut self, ctx: &egui::Context, path: PathBuf) {
        let label = format!("Opening {}…", display_name(Some(&path)));
        self.run_slow("open", label, move |app, _| app.open_path(&path), ctx);
    }

    pub(crate) fn open_path(&mut self, path: &Path) {
        // taken before reading, so that a change right after it is noticed
        let stamp = include::stamp(path);
        match document::load(path) {
            Ok(ws) => {
                let is_script = !document::is_sheet_file(path);
                // a script opens as a new, unsaved worksheet (Save writes .vnomen)
                self.load_sheet(ws, (!is_script).then(|| path.to_path_buf()));
                if is_script {
                    self.saved = Saved::default();
                } else {
                    self.disk = stamp;
                }
                self.prefs.add_recent(path);
                self.prefs.save();
                self.status = format!("Opened {}", display_name(Some(path)));
            }
            Err(e) => {
                self.prefs.recent.retain(|p| p != path || path.exists());
                self.error = Some(Problem::with_file(
                    "The worksheet could not be opened",
                    path,
                    &e,
                ));
            }
        }
    }

    /// Save to the current file, or ask for one. Returns false if nothing was saved.
    pub(crate) fn save(&mut self, save_as: bool) -> bool {
        self.stop_editing();
        let path = match (&self.file, save_as) {
            (Some(p), false) if changed_elsewhere(p, self.disk, &self.saved.0) => {
                self.conflict = Some(Conflict {
                    path: p.clone(),
                    then: None,
                });
                return false;
            }
            (Some(p), false) => p.clone(),
            _ => {
                let name = format!(
                    "{}.{}",
                    self.file
                        .as_deref()
                        .and_then(|p| p.file_stem())
                        .map_or("Untitled".into(), |s| s.to_string_lossy().into_owned()),
                    document::EXTENSION
                );
                let mut dialog = rfd::FileDialog::new()
                    .set_title("Save worksheet")
                    .add_filter("vNomen worksheet", &[document::EXTENSION])
                    .set_file_name(name);
                if let Some(dir) = self.file.as_deref().and_then(Path::parent) {
                    dialog = dialog.set_directory(dir);
                }
                match dialog.save_file() {
                    Some(p) if p.extension().is_none() => p.with_extension(document::EXTENSION),
                    Some(p) => p,
                    None => return false,
                }
            }
        };
        self.save_to(path)
    }

    /// Write the worksheet to `path`, which becomes its file.
    fn save_to(&mut self, path: PathBuf) -> bool {
        match document::save(&path, &self.ws) {
            Ok(()) => {
                self.saved = Saved::of(&self.ws);
                self.disk = include::stamp(&path);
                self.autosave_path = None;
                self.status = format!("Saved {}", display_name(Some(&path)));
                self.prefs.add_recent(&path);
                self.prefs.save();
                self.ws.base_dir = Some(engine::document::folder_of(&path));
                self.ws.path = Some(path.clone());
                self.dirty = true; // READCSV paths now resolve from the new folder
                self.file = Some(path);
                true
            }
            Err(e) => {
                self.error = Some(Problem::with_file(
                    "The worksheet could not be saved",
                    &path,
                    &e,
                ));
                false
            }
        }
    }

    /// File → Export as Word document: equations stay editable in Word.
    pub(crate) fn export_docx(&mut self, ctx: &egui::Context) {
        self.stop_editing();
        let stem = self
            .file
            .as_deref()
            .and_then(|p| p.file_stem())
            .map_or("Worksheet".into(), |s| s.to_string_lossy().into_owned());
        let test_path = std::env::var_os("VNOMEN_DOCX").map(std::path::PathBuf::from);
        let mut dialog = rfd::FileDialog::new()
            .set_title("Export as Word document")
            .add_filter("Word document", &["docx"])
            .set_file_name(format!("{stem}.docx"));
        if let Some(dir) = self.file.as_deref().and_then(Path::parent) {
            dialog = dialog.set_directory(dir);
        }
        let Some(path) = test_path.or_else(|| dialog.save_file()) else {
            return;
        };
        self.run_slow(
            "docx",
            "Exporting as Word document…",
            move |app, _ctx| {
                let results = app.ws.recalculate();
                let bytes =
                    engine::docx::to_docx(&app.ws, &results, &stem, &crate::svg_png::svg_to_png);
                match document::write_atomic(&path, &bytes) {
                    Ok(()) => {
                        app.status = format!(
                            "Exported {} — formulas are Word equations",
                            display_name(Some(&path))
                        );
                        app.last_export = Some(path);
                    }
                    Err(e) => {
                        app.error = Some(Problem::with_file(
                            "The Word document could not be saved",
                            &path,
                            &e,
                        ))
                    }
                }
            },
            ctx,
        );
    }

    /// File → Export as web page.
    pub(crate) fn export_html(&mut self) {
        self.stop_editing();
        let stem = self
            .file
            .as_deref()
            .and_then(|p| p.file_stem())
            .map_or("Worksheet".into(), |s| s.to_string_lossy().into_owned());
        let mut dialog = rfd::FileDialog::new()
            .set_title("Export as web page")
            .add_filter("Web page", &["html"])
            .set_file_name(format!("{stem}.html"));
        if let Some(dir) = self.file.as_deref().and_then(Path::parent) {
            dialog = dialog.set_directory(dir);
        }
        let Some(path) = dialog.save_file() else {
            return;
        };
        let results = self.ws.recalculate();
        let html = engine::export::to_html(&self.ws, &results, &stem);
        match document::write_atomic(&path, &html) {
            Ok(()) => {
                self.status = format!(
                    "Exported {} — open it in a browser, or print it to PDF",
                    display_name(Some(&path))
                );
                self.last_export = Some(path);
            }
            Err(e) => {
                self.error = Some(Problem::with_file(
                    "The web page could not be saved",
                    &path,
                    &e,
                ))
            }
        }
    }

    /// Auto-save: a worksheet with a file is saved to it; an untitled one to
    /// `%APPDATA%\vNomen\autosave` (shown under File → Recent).
    /// Called every frame; asks for a frame when the next save is due.
    pub(crate) fn autosave_tick(&mut self, ctx: &egui::Context) {
        let minutes = self.prefs.autosave_minutes;
        let now = ctx.input(|i| i.time);
        if minutes == 0 || !self.modified() {
            self.autosave_due = None;
            return;
        }
        let due = *self
            .autosave_due
            .get_or_insert(now + 60.0 * f64::from(minutes));
        if now < due {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(due - now));
            return;
        }
        self.autosave_due = None;
        let (path, own_file) = match &self.file {
            Some(p) if changed_elsewhere(p, self.disk, &self.saved.0) => {
                self.status = format!(
                    "Not auto-saved: {} was changed by another program — save it to choose which to keep",
                    display_name(Some(p))
                );
                return;
            }
            Some(p) => (p.clone(), true),
            None => {
                let Some(dir) = settings_dir().map(|d| d.join("autosave")) else {
                    return;
                };
                if std::fs::create_dir_all(&dir).is_err() {
                    return;
                }
                let path = self.autosave_path.get_or_insert_with(|| {
                    dir.join(format!(
                        "Untitled {}.{}",
                        crate::crash::timestamp(),
                        document::EXTENSION
                    ))
                });
                (path.clone(), false)
            }
        };
        match document::save(&path, &self.ws) {
            Ok(()) => {
                if own_file {
                    self.saved = Saved::of(&self.ws);
                    self.disk = include::stamp(&path);
                    self.status = format!("Auto-saved {}", display_name(Some(&path)));
                } else {
                    self.prefs.add_recent(&path);
                    self.prefs.save();
                    self.status = format!(
                        "Auto-saved a copy of this untitled worksheet: {}",
                        path.display()
                    );
                }
            }
            Err(e) => self.status = format!("Auto-save failed: {e}"),
        }
    }

    /// After a crash while drawing: save the worksheet next to the crash
    /// report, list it under File → Recent, say where both are, and close.
    pub(crate) fn rescue_after_crash(&mut self) -> ! {
        let report = crate::crash::last_report();
        let saved = crate::crash::dir().and_then(|dir| {
            let stem = self
                .file
                .as_deref()
                .and_then(|p| p.file_stem())
                .map_or("Untitled".into(), |s| s.to_string_lossy().into_owned());
            let path = dir.join(format!(
                "{stem} (recovered {}).{}",
                crate::crash::timestamp(),
                document::EXTENSION
            ));
            document::save(&path, &self.ws).ok().map(|()| path)
        });
        if let Some(p) = &saved {
            self.prefs.add_recent(p);
            self.prefs.save();
        }
        let mut text = String::from("vNomen ran into a problem and has to close.\n\n");
        match &saved {
            Some(p) => {
                text += &format!(
                    "Your worksheet was saved to:\n{}\n(it is listed under File → Recent)\n\n",
                    p.display()
                )
            }
            None => text += "The worksheet could not be saved.\n\n",
        }
        if let Some(r) = &report {
            text += &format!("A crash report was written to:\n{}", r.display());
        }
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("vNomen crashed")
            .set_description(text)
            .show();
        std::process::exit(1);
    }

    /// The "save changes?" question and error messages, as small windows.
    pub(crate) fn dialogs_ui(&mut self, ctx: &egui::Context) {
        if let Some(p) = self.confirm.clone() {
            let mut answer = self.dialog_answer(ctx, Dialog::Confirm).map(|a| match a {
                dialogs::Answer::Accept => 1,
                dialogs::Answer::Close => 0,
            });
            let shown = dialogs::question(ctx, "Unsaved changes").show(ctx, |ui| {
                ui.label(format!(
                    "Save the changes to {}?",
                    display_name(self.file.as_deref())
                ));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(dialogs::main_button("Save")).clicked() {
                        answer = Some(1);
                    }
                    if ui.button("Don't save").clicked() {
                        answer = Some(2);
                    }
                    if ui.button("Cancel").clicked() {
                        answer = Some(0);
                    }
                });
            });
            dialogs::block_behind(ctx, shown);
            match answer {
                Some(1) => {
                    self.confirm = None;
                    if self.save(false) {
                        self.proceed(ctx, p);
                    } else if let Some(c) = &mut self.conflict {
                        c.then = Some(p);
                    }
                }
                Some(2) => {
                    self.confirm = None;
                    self.proceed(ctx, p);
                }
                Some(_) => self.confirm = None,
                None => {}
            }
        }
        self.conflict_dialog(ctx);
        self.error_window(ctx);
    }

    /// The question when another program changed the file being saved.
    fn conflict_dialog(&mut self, ctx: &egui::Context) {
        #[derive(PartialEq)]
        enum Answer {
            Replace,
            SaveAs,
            Cancel,
        }
        let Some(conflict) = &self.conflict else {
            return;
        };
        let mut answer = self.dialog_answer(ctx, Dialog::Conflict).map(|a| match a {
            dialogs::Answer::Accept => Answer::SaveAs,
            dialogs::Answer::Close => Answer::Cancel,
        });
        let shown = dialogs::question(ctx, "The file has changed").show(ctx, |ui| {
            ui.label(format!(
                "{} was changed by another program or window since you opened it.\n\
                     Replacing it loses those changes.",
                display_name(Some(&conflict.path))
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add(dialogs::main_button("Save as…")).clicked() {
                    answer = Some(Answer::SaveAs);
                }
                if ui.button("Replace it").clicked() {
                    answer = Some(Answer::Replace);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(Answer::Cancel);
                }
            });
        });
        dialogs::block_behind(ctx, shown);
        let Some(answer) = answer else { return };
        let Some(Conflict { path, then }) = self.conflict.take() else {
            return;
        };
        let saved = match answer {
            Answer::Replace => self.save_to(path),
            Answer::SaveAs => self.save(true),
            Answer::Cancel => false,
        };
        if saved && let Some(p) = then {
            self.proceed(ctx, p);
        }
    }

    /// A worksheet dropped on the window opens (pictures go on the page, see
    /// pictures.rs).
    pub(crate) fn dropped_worksheet(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .find(|p| document::is_sheet_file(p))
        });
        if let Some(path) = dropped {
            self.open_from_outside(ctx, path);
        }
    }

    /// What macOS asked for since the last frame: files opened in Finder, Quit.
    #[cfg(target_os = "macos")]
    pub(crate) fn mac_requests(&mut self, ctx: &egui::Context) {
        let mut files = crate::macos::files_to_open().into_iter();
        if let Some(path) = files.next() {
            self.open_from_outside(ctx, path);
        }
        // several at once: a window for each
        for path in files {
            self.open_in_new_window(&path);
        }
        crate::macos::set_unsaved(self.modified() && self.shot.is_none());
        if crate::macos::take_quit() {
            // as when the window is closed: handle_close asks
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    /// Open a file that did not come from the Open dialog.
    fn open_from_outside(&mut self, ctx: &egui::Context, path: PathBuf) {
        if self.start_open {
            self.proceed(ctx, Pending::Open(Some(path)));
        } else {
            self.request(ctx, Pending::Open(Some(path)));
        }
    }

    /// Closing the window with unsaved changes asks first.
    pub(crate) fn handle_close(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested())
            && !self.allow_close
            && self.modified()
            && self.shot.is_none()
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.stop_editing();
            self.confirm = Some(Pending::Close);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_changed_elsewhere_is_noticed() {
        let dir = std::env::temp_dir().join(format!("vnomen-conflict-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("beam.vnomen");
        let ours = Worksheet::from_script("a := 1");
        document::save(&path, &ours).unwrap();
        let disk = include::stamp(&path);
        assert!(!changed_elsewhere(&path, disk, &ours));
        // another date, the same worksheet
        assert!(!changed_elsewhere(&path, None, &ours));
        // another worksheet (of another size, whatever the clock's resolution)
        document::save(&path, &Worksheet::from_script("a := 1\nb := 22")).unwrap();
        assert!(changed_elsewhere(&path, disk, &ours));
        // damaged by the other program: also not ours to replace silently
        std::fs::write(&path, "{").unwrap();
        assert!(changed_elsewhere(&path, disk, &ours));
        // gone: saving brings it back
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!changed_elsewhere(&path, disk, &ours));
    }
}
