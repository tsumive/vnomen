//! When the program crashes: a report of what went wrong, and the open
//! worksheet saved, both in `%APPDATA%\vNomen\crashes`.
//!
//! The panic hook does both as soon as a panic starts, whichever code it is in:
//! the graphics library draws after `VnomenApp::ui` is done, and it panics when
//! the graphics card is gone (a laptop asleep, a driver update). So that
//! nothing of the running program is needed then, [`keep`] puts a copy of a
//! worksheet with unsaved changes aside at the end of every frame that changed it.
//!
//! [`tell`] says what happened and can start vNomen again. The next start offers
//! the worksheet ([`take_unsaved`], [`VnomenApp::recovered_dialog`]).

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use eframe::egui;
use engine::{Worksheet, document};

use crate::VnomenApp;
use crate::dialogs::{self, Answer, Dialog, Problem};

/// A worksheet with changes that are in no file yet.
struct Kept {
    ws: Worksheet,
    /// The file it belongs to; `None`: never saved.
    file: Option<PathBuf>,
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

/// What the hook wrote for the last panic on the window's thread.
static LAST: Mutex<Written> = Mutex::new(Written {
    report: None,
    sheet: None,
});

#[derive(Default, Clone)]
struct Written {
    report: Option<PathBuf>,
    sheet: Option<PathBuf>,
}

/// Lists the worksheets saved in crashes that were not offered yet, one a line:
/// its path, a tab, and the file it belongs to (empty: none).
const LIST: &str = "unsaved.txt";

/// Starts with the recovered worksheet, without asking.
const REOPEN: &str = "VNOMEN_REOPEN";

/// Where crash reports and rescued worksheets go.
pub(crate) fn dir() -> Option<PathBuf> {
    let dir = crate::files::settings_dir()?.join("crashes");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// `2026-12-10 07-45-03` (local time), safe in file names.
pub(crate) fn timestamp() -> String {
    let (y, m, d, h, min, s) = engine::date::now();
    format!("{y}-{m:02}-{d:02} {h:02}-{min:02}-{s:02}")
}

/// `name.ext` in `dir`, or `name (2).ext` and so on when it is taken.
fn free(dir: &Path, name: &str, ext: &str) -> PathBuf {
    let mut path = dir.join(format!("{name}.{ext}"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{name} ({n}).{ext}"));
        n += 1;
    }
    path
}

/// Have the unsaved worksheet ready for a crash; `None`: nothing is unsaved.
/// Copied only when it changed.
pub(crate) fn keep(unsaved: Option<(&Worksheet, Option<&Path>)>) {
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let Some((ws, file)) = unsaved else {
        *kept = None;
        return;
    };
    let same = (kept.as_ref()).is_some_and(|k| k.file.as_deref() == file && k.ws.same_content(ws));
    if !same {
        // copied before the old one is let go: a panic here leaves that one
        let new = Kept {
            ws: ws.clone(),
            file: file.map(Path::to_path_buf),
        };
        *kept = Some(new);
    }
}

/// Write the kept worksheet to `dir` and add it to the list.
fn rescue(dir: &Path) -> Option<PathBuf> {
    // held by `keep` only while it copies, which is where the panic may be
    let kept = match KEPT.try_lock() {
        Ok(k) => k,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return None,
    };
    let Kept { ws, file } = kept.as_ref()?;
    let stem = file
        .as_deref()
        .and_then(Path::file_stem)
        .map_or("Untitled".into(), |s| s.to_string_lossy().into_owned());
    let name = format!("{stem} (recovered {})", timestamp());
    let path = free(dir, &name, document::EXTENSION);
    document::save(&path, ws).ok()?;
    let mut list = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(LIST))
        .ok()?;
    let file = file.as_deref().unwrap_or(Path::new(""));
    let _ = writeln!(list, "{}\t{}", path.display(), file.display());
    Some(path)
}

/// The last warnings and errors of the libraries. The graphics library names the
/// reason for a lost graphics card only here; the panic after it does not.
static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());
struct Said;

/// Have the reason for a lost graphics card in the report too.
pub(crate) fn note_lost_card(state: &eframe::egui_wgpu::RenderState) {
    let card = state.adapter.get_info();
    let card = format!("{} ({}, {})", card.name, card.backend, card.driver_info);
    state
        .device
        .set_device_lost_callback(move |reason, message| {
            log::error!("graphics card lost: {reason:?}: {message}; {card}");
        });
}

impl log::Log for Said {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn
    }

    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata())
            && let Ok(mut said) = SAID.try_lock()
        {
            if said.len() >= 10 {
                said.remove(0);
            }
            let text: String = r.args().to_string().chars().take(400).collect();
            said.push(format!("{} {} {text}", timestamp(), r.target()));
        }
    }

    fn flush(&self) {}
}

/// Write a crash report for every panic, and save the worksheet when the window's
/// thread panics; the usual message still goes to the terminal.
pub(crate) fn install_hook() {
    if log::set_logger(&Said).is_ok() {
        log::set_max_level(log::LevelFilter::Warn);
    }
    let window = std::thread::current().id();
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let on_window = std::thread::current().id() == window;
        // first of all: a second panic from here on would end the program at once.
        // On a thread of its own, one in there only ends that thread.
        let sheet = on_window
            .then(|| std::thread::spawn(|| dir().and_then(|d| rescue(&d))))
            .and_then(|t| t.join().ok().flatten());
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
            "vNomen {} crashed at {}",
            env!("CARGO_PKG_VERSION"),
            timestamp()
        );
        let _ = writeln!(
            report,
            "thread: {thread}\nwhere:  {place}\nwhat:   {message}\n"
        );
        if let Ok(said) = SAID.try_lock()
            && !said.is_empty()
        {
            let _ = writeln!(report, "before:");
            for line in said.iter() {
                let _ = writeln!(report, "  {line}");
            }
            let _ = writeln!(report);
        }
        let _ = writeln!(
            report,
            "backtrace:\n{}",
            std::backtrace::Backtrace::force_capture()
        );
        let path = dir().map(|d| free(&d, &format!("crash {}", timestamp()), "txt"));
        let path = path.filter(|p| std::fs::write(p, report).is_ok());
        if let Some(p) = &path {
            // not eprintln!, which panics when the terminal is gone
            let _ = writeln!(std::io::stderr(), "crash report: {}", p.display());
        }
        if on_window && let Ok(mut last) = LAST.try_lock() {
            last.report = path;
            // a panic while cleaning up after the first one finds the same worksheet
            last.sheet = sheet.or(last.sheet.take());
        }
    }));
}

/// After a crash: say what happened and where the files are, and close.
pub(crate) fn tell() -> ! {
    let Written { report, sheet } = LAST.lock().map(|w| w.clone()).unwrap_or_default();
    let mut text = String::from("vNomen ran into a problem and has to close.\n\n");
    if let Some(p) = &sheet {
        text += &format!("Your unsaved changes are in:\n{}\n\n", p.display());
    }
    if let Some(r) = &report {
        text += &format!("A crash report was written to:\n{}\n\n", r.display());
    }
    text += match sheet {
        Some(_) => "Start vNomen again with this worksheet?",
        None => "Start vNomen again?",
    };
    // a check has nobody to answer
    if std::env::var_os("VNOMEN_SCREENSHOT").is_none() {
        let answer = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("vNomen crashed")
            .set_description(text)
            .set_buttons(rfd::MessageButtons::YesNo)
            .show();
        if answer == rfd::MessageDialogResult::Yes
            && let Ok(exe) = std::env::current_exe()
        {
            let _ = std::process::Command::new(exe).env(REOPEN, "1").spawn();
        }
    }
    std::process::exit(1);
}

/// A worksheet saved in a crash, and the file it belongs to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Recovered {
    path: PathBuf,
    file: Option<PathBuf>,
}

/// The worksheets saved in crashes that were not offered yet, the newest last.
/// The list stays until [`VnomenApp::recovered_dialog`] was answered.
fn unsaved(dir: &Path) -> Vec<Recovered> {
    let list = std::fs::read_to_string(dir.join(LIST)).unwrap_or_default();
    list.lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(path, file)| Recovered {
            path: path.into(),
            file: (!file.is_empty()).then(|| file.into()),
        })
        .filter(|r| r.path.is_file())
        .collect()
}

impl VnomenApp {
    /// At the start: is there a worksheet from a crash?
    pub(crate) fn look_for_recovered(&mut self) {
        let Some(dir) = dir() else { return };
        let mut found = unsaved(&dir);
        for r in &found {
            self.prefs.add_recent(&r.path);
        }
        self.recovered = found.pop();
        if std::env::var_os(REOPEN).is_some() {
            self.open_recovered();
        }
    }

    /// Open the worksheet from the crash as what it was: the changed state of its
    /// file, or an untitled one.
    fn open_recovered(&mut self) {
        let Some(Recovered { path, file }) = self.recovered.take() else {
            return;
        };
        if let Some(dir) = dir() {
            let _ = std::fs::remove_file(dir.join(LIST));
        }
        self.prefs.save();
        let ws = match document::load(&path) {
            Ok(ws) => ws,
            Err(e) => {
                let title = "The recovered worksheet could not be opened";
                self.error = Some(Problem::with_file(title, &path, &e));
                return;
            }
        };
        let changed = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        match file {
            // saved again since the crash: that must not be overwritten unseen
            Some(f) if changed(&f) > changed(&path) => {
                self.open_path(&path);
                self.status = format!(
                    "Opened the recovered copy — {} was changed after the crash",
                    crate::files::display_name(Some(&f))
                );
            }
            file => {
                self.load_unsaved(ws, file);
                self.status = "Recovered — save it to keep the changes".into();
            }
        }
    }

    /// The offer to open the worksheet from a crash.
    pub(crate) fn recovered_dialog(&mut self, ctx: &egui::Context) {
        let Some(found) = &self.recovered else { return };
        let mut open = (self.dialog_answer(ctx, Dialog::Recovered)).map(|a| a == Answer::Accept);
        let what = match &found.file {
            Some(f) => format!(
                "The unsaved changes to {}",
                crate::files::display_name(Some(f))
            ),
            None => "The changes to a worksheet that was never saved".into(),
        };
        let shown = dialogs::question(ctx, "Recovered worksheet").show(ctx, |ui| {
            ui.set_max_width(440.0);
            ui.label(format!("vNomen closed unexpectedly. {what} were kept."));
            ui.label("If you do not open them now, they stay under File → Recent.");
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add(dialogs::main_button("Open")).clicked() {
                    open = Some(true);
                }
                if ui.button("Not now").clicked() {
                    open = Some(false);
                }
            });
        });
        dialogs::block_behind(ctx, shown);
        match open {
            Some(true) => self.open_recovered(),
            Some(false) => {
                self.recovered = None;
                if let Some(dir) = dir() {
                    let _ = std::fs::remove_file(dir.join(LIST));
                }
                self.prefs.save();
            }
            None => {}
        }
    }
}

/// `VNOMEN_TEST_CRASH`: crash after two seconds, to check the rescue, and not before the keys
/// of the check are typed: on a busy computer the first frames take longer than that. `paint`:
/// while the graphics library draws; `device`: by losing the graphics card, as
/// in a laptop asleep; anything else: in vNomen's own drawing.
pub(crate) fn test(ui: &egui::Ui, time: f64, frame: &eframe::Frame) {
    let Some(how) = std::env::var_os("VNOMEN_TEST_CRASH")
        .filter(|_| time > 2.0 && ui.ctx().cumulative_frame_nr() > 30)
    else {
        return;
    };
    struct Panics;
    impl eframe::egui_wgpu::CallbackTrait for Panics {
        fn prepare(
            &self,
            _: &eframe::wgpu::Device,
            _: &eframe::wgpu::Queue,
            _: &eframe::egui_wgpu::ScreenDescriptor,
            _: &mut eframe::wgpu::CommandEncoder,
            _: &mut eframe::egui_wgpu::CallbackResources,
        ) -> Vec<eframe::wgpu::CommandBuffer> {
            panic!("test crash while painting (VNOMEN_TEST_CRASH=paint)");
        }

        fn paint(
            &self,
            _: egui::PaintCallbackInfo,
            _: &mut eframe::wgpu::RenderPass<'static>,
            _: &eframe::egui_wgpu::CallbackResources,
        ) {
        }
    }
    match how.to_str() {
        Some("paint") => {
            let rect = ui.ctx().content_rect();
            let call = eframe::egui_wgpu::Callback::new_paint_callback(rect, Panics);
            ui.painter().add(call);
        }
        Some("device") => {
            if let Some(state) = frame.wgpu_render_state() {
                state.device.destroy();
            }
        }
        _ => panic!("test crash (VNOMEN_TEST_CRASH is set)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_worksheet_is_rescued() {
        let dir = std::env::temp_dir().join(format!("vnomen-rescue-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(rescue(&dir), None);
        assert!(unsaved(&dir).is_empty());

        let mut ws = Worksheet::from_script("a := 2");
        let file = dir.join("สะพาน.vnomen");
        keep(Some((&ws, Some(&file))));
        let first = rescue(&dir).unwrap();
        ws.add_math(0.0, 90.0, "a + 1 =");
        keep(Some((&ws, None)));
        // in the same second: nothing is overwritten
        let second = rescue(&dir).unwrap();
        let third = rescue(&dir).unwrap();
        assert_ne!(second, third);
        assert_eq!(document::load(&first).unwrap().regions.len(), 1);
        assert_eq!(document::load(&second).unwrap().regions, ws.regions);

        std::fs::remove_file(&third).unwrap();
        let found = unsaved(&dir);
        assert_eq!(found.len(), 2);
        assert_eq!((&found[0].path, &found[0].file), (&first, &Some(file)));
        assert_eq!((&found[1].path, &found[1].file), (&second, &None));

        keep(None);
        assert_eq!(rescue(&dir), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
