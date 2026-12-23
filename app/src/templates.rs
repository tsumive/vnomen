//! Templates: worksheets to start from. The introduction and the design examples
//! are built into the program; the user's own are the files in `%APPDATA%\vNomen\templates`.
//! A template opens as a new, untitled worksheet, so it is never overwritten
//! by Save.

use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText, Ui};
use engine::document;

use crate::VnomenApp;
use crate::dialogs::Problem;
use crate::files::{self, Pending};
use crate::ribbon::Action;

/// A template to start from.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Template {
    /// One of [`BUILT_IN`].
    BuiltIn(usize),
    File(PathBuf),
}

struct BuiltIn {
    name: &'static str,
    about: &'static str,
    json: &'static str,
}

/// The introduction: the first of [`BUILT_IN`].
pub(crate) const INTRODUCTION: Template = Template::BuiltIn(0);

const BUILT_IN: [BuiltIn; 5] = [
    BuiltIn {
        name: "Introduction",
        about: "How to use vNomen: calculate, write, and insert tables and plots",
        json: include_str!("../../examples/introduction.vnomen"),
    },
    BuiltIn {
        name: "Concrete beam, special moment frame",
        about: "Flexure and shear design with checks and a summary",
        json: include_str!("../../examples/rc_beam_smf.vnomen"),
    },
    BuiltIn {
        name: "Concrete column",
        about: "Axial load and bending with the P–M interaction curve",
        json: include_str!("../../examples/rc_column_aci.vnomen"),
    },
    BuiltIn {
        name: "Concrete frame, 3 storeys, earthquake",
        about: "Vibration modes, response spectrum, drift checks and movement over time",
        json: include_str!("../../examples/frame_seismic.vnomen"),
    },
    BuiltIn {
        name: "Retaining wall",
        about: "Earth pressure, stability, base width and the reinforcement of the stem",
        json: include_str!("../../examples/retaining_wall.vnomen"),
    },
];

/// The folder with the user's templates (it may not exist yet).
fn folder() -> Option<PathBuf> {
    // screenshot runs show the given folder, never the user's own templates
    if std::env::var_os("VNOMEN_SCREENSHOT").is_some() {
        return std::env::var_os("VNOMEN_TEMPLATES").map(PathBuf::from);
    }
    files::settings_dir().map(|d| d.join("templates"))
}

/// The worksheets in `dir`, by name.
fn in_folder(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| document::is_sheet_file(p) && p.is_file())
        .collect();
    found.sort_by_key(|p| name_of(p).to_lowercase());
    found
}

fn name_of(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The built-in templates, then the user's own.
pub(crate) fn all() -> Vec<Template> {
    let own = folder().as_deref().map(in_folder).unwrap_or_default();
    (0..BUILT_IN.len())
        .map(Template::BuiltIn)
        .chain(own.into_iter().map(Template::File))
        .collect()
}

impl Template {
    pub(crate) fn name(&self) -> String {
        match self {
            Template::BuiltIn(i) => BUILT_IN[*i].name.to_string(),
            Template::File(p) => name_of(p),
        }
    }

    fn worksheet(&self) -> Result<engine::Worksheet, String> {
        match self {
            Template::BuiltIn(i) => document::parse(BUILT_IN[*i].json).map(|mut ws| {
                if cfg!(target_os = "macos") {
                    mac_keys(&mut ws);
                }
                ws
            }),
            Template::File(p) => document::load(p),
        }
    }
}

/// Ctrl is Cmd on a Mac, also in the texts of a worksheet; the formatting
/// behind each one moves along.
fn mac_keys(ws: &mut engine::Worksheet) {
    use engine::RegionKind;
    for r in &mut ws.regions {
        match &mut r.kind {
            RegionKind::Text { text, format } => {
                while let Some(at) = text.find("Ctrl") {
                    let start = text[..at].chars().count();
                    text.replace_range(at..at + 4, "Cmd");
                    for run in &mut format.runs {
                        for edge in [&mut run.start, &mut run.end] {
                            if *edge > start + 3 {
                                *edge -= 1;
                            }
                        }
                    }
                }
            }
            RegionKind::Table(t) => {
                for cell in t.cells.iter_mut().flatten() {
                    *cell = cell.replace("Ctrl", "Cmd");
                }
            }
            _ => {}
        }
    }
}

const NOT_SAVED: &str = "The template could not be saved";

impl VnomenApp {
    /// Start a new, untitled worksheet from `t`.
    pub(crate) fn open_template(&mut self, t: &Template) {
        match t.worksheet() {
            Ok(ws) => {
                self.load_sheet(ws, None);
                self.status = format!("New worksheet from the template {}", t.name());
            }
            Err(e) => self.error = Some(Problem::new("The template could not be opened", e)),
        }
    }

    /// The first start of this version opens the introduction instead of the
    /// start window, unless a file was opened: then it waits for the next start.
    pub(crate) fn introduce(&mut self) {
        let version = env!("CARGO_PKG_VERSION");
        if !self.start_open || self.prefs.introduced == version {
            return;
        }
        self.open_template(&INTRODUCTION);
        self.status = "Welcome! This page is also at Help → Introduction".into();
        self.prefs.introduced = version.into();
        self.prefs.save();
    }

    /// File → Save as template. The worksheet stays the file it was.
    pub(crate) fn save_as_template(&mut self) {
        self.stop_editing();
        let Some(dir) = folder() else {
            self.error = Some(Problem::new(
                NOT_SAVED,
                "There is no settings folder to keep templates in",
            ));
            return;
        };
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.error = Some(Problem::new(
                NOT_SAVED,
                format!("cannot make the folder {}: {e}", dir.display()),
            ));
            return;
        }
        let stem = self
            .file
            .as_deref()
            .map_or_else(|| "My template".into(), name_of);
        let picked = rfd::FileDialog::new()
            .set_title("Save as template")
            .add_filter("vNomen worksheet", &[document::EXTENSION])
            .set_directory(&dir)
            .set_file_name(format!("{stem}.{}", document::EXTENSION))
            .save_file();
        let Some(mut path) = picked else { return };
        if path.extension().is_none() {
            path.set_extension(document::EXTENSION);
        }
        match document::save(&path, &self.ws) {
            Ok(()) if path.parent() == Some(dir.as_path()) => {
                self.status = format!(
                    "Saved the template {} — File → New from template lists it",
                    name_of(&path)
                );
            }
            // somewhere else: saved, but not in the list
            Ok(()) => {
                self.status = format!(
                    "Saved {}. Only templates in {} are listed",
                    path.display(),
                    dir.display()
                );
            }
            Err(e) => self.error = Some(Problem::with_file(NOT_SAVED, &path, &e)),
        }
    }

    /// File → New from template.
    pub(crate) fn templates_page(&mut self, ui: &mut Ui) -> Option<Action> {
        let mut action = None;
        ui.weak(
            "A template opens as a new, untitled worksheet. The template itself does not change.",
        );
        ui.add_space(12.0);
        ui.label(RichText::new("Examples").strong());
        ui.separator();
        for (i, t) in BUILT_IN.iter().enumerate() {
            if crate::backstage::export_row(ui, t.name, t.about).clicked() {
                action = Some(Action::NewFrom(Template::BuiltIn(i)));
            }
        }
        ui.add_space(18.0);
        ui.label(RichText::new("Your templates").strong());
        ui.separator();
        let dir = folder();
        let own = dir.as_deref().map(in_folder).unwrap_or_default();
        if own.is_empty() {
            ui.weak("None yet. “Save as template…” on the left keeps the open worksheet as one.");
        }
        for path in own {
            let width = ui.available_width().min(620.0);
            if crate::start::recent_row(ui, &path, width).clicked() {
                action = Some(Action::NewFrom(Template::File(path)));
            }
        }
        if let Some(dir) = dir {
            ui.add_space(10.0);
            ui.add(
                egui::Label::new(
                    RichText::new(format!("Folder: {}", dir.display()))
                        .size(12.0)
                        .color(ui.visuals().weak_text_color()),
                )
                .wrap(),
            );
        }
        action
    }

    /// The question about unsaved changes comes first, as with New.
    pub(crate) fn request_template(&mut self, ctx: &egui::Context, t: Template) {
        self.request(ctx, Pending::NewFrom(t));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_templates_calculate_without_errors() {
        for (i, t) in BUILT_IN.iter().enumerate() {
            let ws = Template::BuiltIn(i).worksheet().unwrap();
            let bad = ws
                .recalculate()
                .into_iter()
                .find(|r| r.kind == engine::ResultKind::Error);
            assert!(bad.is_none(), "{}: {bad:?}", t.name);
        }
    }

    #[test]
    fn a_mac_reads_cmd_and_the_formatting_stays_in_place() {
        let read = |ws: &engine::Worksheet| -> Vec<Vec<String>> {
            (ws.regions.iter())
                .filter_map(|r| match &r.kind {
                    engine::RegionKind::Text { text, format } => Some((text, format)),
                    _ => None,
                })
                .map(|(text, format)| {
                    (format.runs.iter())
                        .map(|run| text.chars().take(run.end).skip(run.start).collect())
                        .collect()
                })
                .collect()
        };
        let mut ws = document::parse(BUILT_IN[0].json).unwrap();
        let want: Vec<Vec<String>> = read(&ws)
            .into_iter()
            .map(|t| t.iter().map(|s| s.replace("Ctrl", "Cmd")).collect())
            .collect();
        mac_keys(&mut ws);
        assert_eq!(read(&ws), want);
        assert!(!document::to_json(&ws).contains("Ctrl"));
    }

    #[test]
    fn the_introduction_names_every_shortcut_and_ends_with_a_new_file() {
        let ws = document::parse(BUILT_IN[0].json).unwrap();
        let json = document::to_json(&ws);
        for key in [
            "Ctrl+T",
            "Ctrl+G",
            "Ctrl+N",
            "Ctrl+Z",
            "Enter",
            "F1",
            "\\\\alpha",
        ] {
            assert!(json.contains(key), "{key}");
        }
        let last = ws.regions.iter().max_by(|a, b| a.y.total_cmp(&b.y));
        assert!(matches!(
            &last.unwrap().kind,
            engine::RegionKind::Text { text, .. } if text == "Ctrl+N to make a new file"
        ));
    }

    #[test]
    fn own_templates_are_listed_by_name() {
        let dir = std::env::temp_dir().join(format!("vnomen-templates-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["b.vnomen", "A.vnomen", "notes.txt"] {
            std::fs::write(dir.join(name), "{}").unwrap();
        }
        let names: Vec<String> = in_folder(&dir).iter().map(|p| name_of(p)).collect();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(names, ["A", "b"]);
        assert!(in_folder(&dir).is_empty());
    }
}
