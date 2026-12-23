//! Help → About: what vNomen is, its licence (MIT), and the open-source work
//! inside it: fonts, the installer's dialogs and every Rust crate, each with
//! its licence and a link. The list comes from tools/third_party.py.

use eframe::egui::{self, RichText};
use serde::Deserialize;

use crate::VnomenApp;
use crate::dialogs::{self, Dialog};

const REPO: &str = "https://github.com/tsumive/vnomen";
const LICENSE: &str = include_str!("../../LICENSE");
const THIRD_PARTY_TEXTS: &str = include_str!("../../THIRD-PARTY-LICENSES.txt");
const THIRD_PARTY_LIST: &str = include_str!("../assets/third_party.json");

#[derive(Deserialize)]
struct Component {
    name: String,
    version: String,
    license: String,
    url: String,
    #[serde(default)]
    note: Option<String>,
}

#[derive(Deserialize)]
struct List {
    other: Vec<Component>,
    crates: Vec<Component>,
}

/// The GitHub bug form (.github/ISSUE_TEMPLATE/bug.yml) with this version and
/// operating system filled in. Opened in the browser only when the user clicks it.
fn report_problem_url() -> String {
    let os = match std::env::consts::OS {
        "windows" => "Windows",
        "linux" => "Linux",
        "macos" => "macOS",
        _ => "Other",
    };
    format!(
        "{REPO}/issues/new?template=bug.yml&labels=bug&version={}&os={os}",
        env!("CARGO_PKG_VERSION")
    )
}

#[derive(Default)]
pub(crate) struct AboutWindow {
    pub open: bool,
    filter: String,
    list: Option<List>,
}

impl VnomenApp {
    pub(crate) fn about_window(&mut self, ctx: &egui::Context) {
        if !self.about.open {
            return;
        }
        let mut open = self.dialog_answer(ctx, Dialog::About).is_none();
        let mut status = None;
        let shown = dialogs::dialog(ctx, "About vNomen", egui::vec2(600.0, 620.0))
            .open(&mut open)
            .max_width(720.0)
            .resizable(true)
            .show(ctx, |ui| {
                let w = &mut self.about;
                let list = w.list.get_or_insert_with(|| serde_json::from_str(THIRD_PARTY_LIST).unwrap_or(List { other: Vec::new(), crates: Vec::new() }));
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::Image::new(egui::include_image!("../../assets/icon_256.png")).fit_to_exact_size(egui::vec2(56.0, 56.0)));
                        ui.vertical(|ui| {
                            ui.label(RichText::new("vNomen").size(24.0).strong());
                            ui.label(format!("Version {}  ·  Engineering calculations on a worksheet", crate::VERSION));
                            ui.horizontal(|ui| {
                                ui.hyperlink_to("github.com/tsumive/vnomen", REPO);
                                ui.label(RichText::new("·").weak());
                                ui.hyperlink_to("Report a problem", report_problem_url())
                                    .on_hover_text("Opens a bug report on GitHub in your browser, with this version filled in");
                                ui.label(RichText::new("·").weak());
                                ui.hyperlink_to("Suggest a feature", format!("{REPO}/issues/new?template=feature.yml"));
                            });
                        });
                    });
                    ui.add_space(8.0);
                    ui.label(
                        "vNomen is a desktop calculator laid out like a sheet of paper. Click anywhere on the page and type \
                         F := 12 kN, L := 5 m, M := F*L/4, then M = kN*m, and the page shows M = 15 kN·m as proper 2-D math: \
                         fractions, roots, powers, matrices and subscripts. Change F and everything below it recalculates. \
                         The page you work on is the report you hand in.",
                    );
                    ui.add_space(4.0);
                    for line in [
                        "Formulas where you put them, calculated in reading order.",
                        "Units that check your work: SI and US customary, prefixes, conversion.",
                        "Formula – Substitution – Answer, the way a checker wants it.",
                        "Matrices, complex numbers, functions, solvers, integrals and symbolic math.",
                        "Plots, text, pictures, sections and page view.",
                        "PDF, Word with editable equations, web page, and copy into Word.",
                        "vnomen-cli: the same engine for scripts and AI assistants (JSON lines, MCP).",
                    ] {
                        ui.label(format!("•  {line}"));
                    }
                    ui.add_space(4.0);
                    ui.label(RichText::new("Everything is written in Rust, including the math engine: parser, units, matrices, symbolic algebra and plotting.").weak());

                    ui.add_space(10.0);
                    ui.heading("Licence");
                    ui.label("vNomen is open source under the MIT licence: you may use, copy, change and share it, also commercially, keeping the copyright notice.");
                    ui.collapsing("MIT licence text", |ui| {
                        ui.label(RichText::new(LICENSE).monospace().small());
                    });

                    ui.add_space(10.0);
                    ui.heading("Open-source work inside vNomen");
                    ui.label(format!(
                        "vNomen is built on the work of others: two fonts, {} Rust libraries and, in the Windows installer, the WiX Toolset. \
                         Each is listed with its licence and where it comes from.",
                        list.crates.iter().filter(|c| c.note.is_none()).count()
                    ));
                    if ui.button("Show all licence texts…").on_hover_text("Every licence, in full, in your browser").clicked() {
                        status = Some(match crate::print::open_document("third-party-licenses.txt", THIRD_PARTY_TEXTS) {
                            Ok(()) => "Opened the licence texts".to_string(),
                            Err(e) => format!("Could not open the licence texts: {e}"),
                        });
                    }
                    ui.add_space(6.0);
                    let row = |ui: &mut egui::Ui, c: &Component| {
                        ui.hyperlink_to(if c.version.is_empty() { c.name.clone() } else { format!("{} {}", c.name, c.version) }, &c.url)
                            .on_hover_text(&c.url);
                        ui.label(&c.license);
                        ui.add(egui::Label::new(RichText::new(c.note.as_deref().unwrap_or("")).weak()).wrap());
                        ui.end_row();
                    };
                    egui::Grid::new("about-other").striped(true).spacing([14.0, 4.0]).max_col_width(260.0).show(ui, |ui| {
                        for c in &list.other {
                            row(ui, c);
                        }
                        for c in list.crates.iter().filter(|c| matches!(c.name.as_str(), "egui" | "eframe" | "epaint_default_fonts")) {
                            let note = if c.name == "epaint_default_fonts" { "Interface fonts: Ubuntu, Hack, Noto Emoji" } else { "The user interface" };
                            row(ui, &Component { note: Some(note.into()), name: c.name.clone(), version: c.version.clone(), license: c.license.clone(), url: c.url.clone() });
                        }
                    });
                    ui.add_space(6.0);
                    egui::CollapsingHeader::new(format!("All {} Rust libraries", list.crates.len())).show(ui, |ui| {
                        ui.add(egui::TextEdit::singleline(&mut w.filter).hint_text("Find a library or licence").desired_width(220.0));
                        let needle = w.filter.trim().to_lowercase();
                        egui::Grid::new("about-crates").striped(true).spacing([14.0, 3.0]).max_col_width(260.0).show(ui, |ui| {
                            for c in &list.crates {
                                if needle.is_empty() || c.name.to_lowercase().contains(&needle) || c.license.to_lowercase().contains(&needle) {
                                    row(ui, c);
                                }
                            }
                        });
                    });
                });
            });
        dialogs::block_behind(ctx, shown);
        self.about.open = open;
        if let Some(s) = status {
            self.status = s;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_link_fills_in_the_bug_form() {
        let url = report_problem_url();
        assert!(url.starts_with("https://github.com/tsumive/vnomen/issues/new?template=bug.yml"));
        assert!(url.contains(&format!("version={}", env!("CARGO_PKG_VERSION"))));
        // the os value must be one of the dropdown options in bug.yml
        let os = url.rsplit("os=").next().unwrap();
        assert!(["Windows", "Linux", "macOS", "Other"].contains(&os));
        let form = include_str!("../../.github/ISSUE_TEMPLATE/bug.yml");
        assert!(
            form.contains("id: version")
                && form.contains("id: os")
                && form.contains(&format!("- {os}"))
        );
    }
}
