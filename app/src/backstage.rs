//! The File window ("backstage"): a column of commands and pages on the
//! left (New, Open, Save…; Recent, Export, Settings), the chosen page on the
//! right, and the version at the bottom of the column.

use eframe::egui::{self, Align2, CursorIcon, FontId, RichText, Sense, Ui, vec2};

use crate::VnomenApp;
use crate::dialogs::Ticks as _;
use crate::motion;
use crate::ribbon::Action;

/// Width of the command column.
const NAV: f32 = 230.0;

/// The page shown on the right of the File window.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) enum Page {
    #[default]
    Recent,
    Templates,
    Export,
    Settings,
}

impl Page {
    /// For screenshots: `VNOMEN_FILE_PAGE=templates`, `export` or `settings`.
    pub(crate) fn from_env() -> Self {
        match std::env::var("VNOMEN_FILE_PAGE").as_deref() {
            Ok("templates") => Page::Templates,
            Ok("export") => Page::Export,
            Ok("settings") => Page::Settings,
            _ => Page::Recent,
        }
    }
}

impl VnomenApp {
    pub(crate) fn backstage_ui(&mut self, ui: &mut Ui) -> Option<Action> {
        let mut action = None;
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            action = Some(Action::ToggleBackstage);
        }
        let full = ui.available_rect_before_wrap();
        // the File window comes in from its side
        let t = motion::appear(ui.ctx(), "file-window", (), motion::NORMAL);
        ui.multiply_opacity(t);
        let nav_rect = egui::Rect::from_min_size(
            full.min - vec2(16.0 * (1.0 - t), 0.0),
            vec2(NAV, full.height()),
        );
        let v = ui.visuals().clone();
        ui.painter().rect_filled(nav_rect, 0, v.faint_bg_color);
        ui.painter().vline(
            nav_rect.right(),
            nav_rect.y_range(),
            v.widgets.noninteractive.bg_stroke,
        );

        // ── the command column ──────────────────────────────────────
        let mut nav =
            ui.new_child(egui::UiBuilder::new().max_rect(nav_rect.shrink2(vec2(10.0, 14.0))));
        // above the version at the bottom; a low window scrolls
        let height = nav_rect.height() - 14.0 - 48.0;
        egui::ScrollArea::vertical()
            .id_salt("vnomen-file-commands")
            .max_height(height)
            .auto_shrink(false)
            .show(&mut nav, |nav| {
                nav.spacing_mut().item_spacing.y = 2.0;
                if nav_item(nav, "←  Back to worksheet", "Esc", false).clicked() {
                    action = Some(Action::ToggleBackstage);
                }
                nav.add_space(10.0);
                for (label, key, a) in [
                    ("New", "Ctrl+N", Action::New),
                    ("Open…", "Ctrl+O", Action::Open),
                    ("Save", "Ctrl+S", Action::Save),
                    ("Save as…", "", Action::SaveAs),
                    ("Save as template…", "", Action::SaveAsTemplate),
                ] {
                    if nav_item(nav, label, &crate::keys(key), false).clicked() {
                        action = Some(a);
                    }
                }
                nav.add_space(8.0);
                nav.separator();
                nav.add_space(8.0);
                for (label, page) in [
                    ("Recent", Page::Recent),
                    ("New from template", Page::Templates),
                    ("Export", Page::Export),
                    ("Settings", Page::Settings),
                ] {
                    if nav_item(nav, label, "", self.file_page == page).clicked() {
                        self.file_page = page;
                    }
                }
            });
        let version = egui::Rect::from_min_max(
            nav_rect.left_bottom() + vec2(20.0, -40.0),
            nav_rect.right_bottom(),
        );
        ui.painter().text(
            version.left_top(),
            Align2::LEFT_TOP,
            format!("vNomen {}", crate::VERSION),
            FontId::proportional(12.0),
            v.weak_text_color(),
        );

        // ── the page ────────────────────────────────────────────────
        let page_rect =
            egui::Rect::from_min_max(egui::pos2(nav_rect.right() + 1.0, full.top()), full.max);
        let mut page = ui.new_child(egui::UiBuilder::new().max_rect(page_rect));
        page.multiply_opacity(motion::appear(
            ui.ctx(),
            "file-page",
            self.file_page as u8,
            motion::FAST,
        ));
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(&mut page, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 40,
                        right: 40,
                        top: 24,
                        bottom: 24,
                    })
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width().min(620.0));
                        let a = match self.file_page {
                            Page::Recent => self.recent_page(ui),
                            Page::Templates => {
                                page_title(ui, "New from template");
                                self.templates_page(ui)
                            }
                            Page::Export => export_page(ui),
                            Page::Settings => self.settings_page(ui),
                        };
                        if a.is_some() {
                            action = a;
                        }
                    });
            });
        ui.allocate_rect(full, Sense::hover());
        action
    }

    fn recent_page(&mut self, ui: &mut Ui) -> Option<Action> {
        let mut action = None;
        page_title(ui, "Recent");
        if self.prefs.recent.is_empty() {
            ui.weak("Worksheets you open or save show up here.");
        }
        for path in self.prefs.recent.clone() {
            if crate::start::recent_row(ui, &path, ui.available_width().min(620.0)).clicked() {
                action = Some(Action::OpenRecent(path));
            }
        }
        ui.add_space(28.0);
        ui.separator();
        ui.add_space(10.0);
        crate::start::trivia(ui, ui.available_width().min(620.0));
        action
    }

    fn settings_page(&mut self, ui: &mut Ui) -> Option<Action> {
        let mut action = None;
        page_title(ui, "Settings");

        card(ui, "Saving", |ui| {
            setting(
                ui,
                "Auto-save",
                "Saves changes to the worksheet's file; an untitled worksheet is kept as a copy listed under Recent.",
                |ui| {
                    let label = |m: u32| {
                        if m == 0 {
                            "Off".to_string()
                        } else {
                            format!("Every {m} min")
                        }
                    };
                    let mut m = self.prefs.autosave_minutes;
                    egui::ComboBox::from_id_salt("vnomen-autosave")
                        .selected_text(label(m))
                        .width(120.0)
                        .show_ui(ui, |ui| {
                            for v in [0, 1, 2, 5, 10, 15, 30] {
                                ui.selectable_value(&mut m, v, label(v));
                            }
                        });
                    if m != self.prefs.autosave_minutes {
                        self.prefs.autosave_minutes = m;
                        self.prefs.save();
                        self.autosave_due = None;
                    }
                },
            );
        });

        card(ui, "Results", |ui| {
            setting(
                ui,
                "Decimal places",
                "Saved with the worksheet, and used for new ones.",
                |ui| {
                    let mut decimals = self.ws.format.decimals;
                    if ui.add(egui::Slider::new(&mut decimals, 0..=15)).changed() {
                        action = Some(Action::Decimals(decimals));
                    }
                },
            );
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);
            setting(
                ui,
                "Units of results",
                "For results shown without a unit after '='. Saved with the worksheet, and used for new ones. Quantities that are not built from force and length (mass, time, speed…) stay in SI.",
                |ui| {
                    let mut units = self.ws.format.units;
                    egui::ComboBox::from_id_salt("unit-system")
                        .selected_text(units.label())
                        .show_ui(ui, |ui| {
                            for s in engine::units::UnitSystem::ALL {
                                ui.selectable_value(&mut units, s, s.label());
                            }
                        });
                    if units != self.ws.format.units {
                        action = Some(Action::UnitSystem(units));
                    }
                },
            );
        });

        card(ui, "Motion", |ui| {
            setting(
                ui,
                "Animation",
                "Regions glide to their new place, windows fade in, a changed result is marked for a moment.",
                |ui| {
                    let mut mode = self.prefs.animation;
                    egui::ComboBox::from_id_salt("vnomen-animation")
                        .selected_text(mode.label())
                        .show_ui(ui, |ui| {
                            for m in motion::Mode::ALL {
                                ui.selectable_value(&mut mode, m, m.label());
                            }
                        });
                    if mode != self.prefs.animation {
                        self.prefs.animation = mode;
                        self.prefs.save();
                        motion::set_mode(mode);
                    }
                },
            );
        });

        card(ui, "Copying", |ui| {
            let keep = self.prefs.copy_define;
            let note = if keep {
                "On: math pasted into Word and other programs keeps ':=' for a definition (F := 12 kN)."
            } else {
                "Off: a definition is pasted as '=' (F = 12 kN), the way a report reads. Pasting into vNomen always keeps the regions as they are."
            };
            setting(ui, "Keep := when copying", note, |ui| {
                let mut on = keep;
                if ui.tick(&mut on, "").changed() {
                    self.prefs.copy_define = on;
                    self.prefs.save();
                }
            });
        });

        card(ui, "Names", |ui| {
            let strict = self.prefs.strict_names;
            let note = if strict {
                "On: defining a name already in use (a variable, a constant such as e, a function such as sin) is an error. A unit name such as A may still be a variable."
            } else {
                "Off: redefining a name already in use only shows a warning."
            };
            setting(ui, "Strict names", note, |ui| {
                let mut on = strict;
                if ui.tick(&mut on, "").changed() {
                    action = Some(Action::ToggleStrictNames);
                }
            });
        });
        action
    }
}

fn export_page(ui: &mut Ui) -> Option<Action> {
    let mut action = None;
    page_title(ui, "Export");
    for (title, what, a) in [
        (
            "PDF…",
            crate::keys("Pages as they print, with searchable text.  Ctrl+P").as_str(),
            Action::Print,
        ),
        (
            "Word document…",
            "A .docx: every formula is an editable Word equation; plots and pictures as images.",
            Action::ExportDocx,
        ),
        (
            "Web page…",
            "One HTML file with 2-D math and plots, to share or open in any browser.",
            Action::ExportHtml,
        ),
        (
            "Results as text",
            "Every result as a line of text, copied to the clipboard.",
            Action::CopyResults,
        ),
    ] {
        if export_row(ui, title, what).clicked() {
            action = Some(a);
        }
    }
    action
}

fn page_title(ui: &mut Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .size(24.0)
            .color(ui.visuals().strong_text_color()),
    );
    ui.add_space(14.0);
}

/// A titled group of settings.
fn card(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    ui.label(
        RichText::new(title)
            .size(13.0)
            .strong()
            .color(ui.visuals().weak_text_color()),
    );
    ui.add_space(4.0);
    egui::Frame::group(ui.style())
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
    ui.add_space(18.0);
}

/// One setting: its name and a note on the left, the control on the right.
fn setting(ui: &mut Ui, name: &str, note: &str, control: impl FnOnce(&mut Ui)) {
    let text = |ui: &mut Ui| {
        ui.label(RichText::new(name).size(14.5));
        ui.add(
            egui::Label::new(
                RichText::new(note)
                    .size(12.0)
                    .color(ui.visuals().weak_text_color()),
            )
            .wrap(),
        );
    };
    // no room beside the text: the control goes below it
    if ui.available_width() < 380.0 {
        text(ui);
        ui.horizontal(control);
        return;
    }
    ui.horizontal(|ui| {
        let text_width = ui.available_width() - 200.0;
        ui.vertical(|ui| {
            ui.set_width(text_width);
            text(ui);
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
}

/// A command in the left column: its name, a shortcut on the right; the
/// chosen page is highlighted.
fn nav_item(ui: &mut Ui, label: &str, key: &str, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
    let v = ui.visuals();
    let accent = v.selection.bg_fill;
    let fill = if selected {
        accent.gamma_multiply(0.22)
    } else {
        let t = motion::ramp(
            ui.ctx(),
            resp.id.with("hover"),
            resp.hovered(),
            motion::FASTER,
        );
        accent.gamma_multiply(0.12 * t)
    };
    let p = ui.painter();
    p.rect_filled(rect, 6, fill);
    if selected {
        p.rect_filled(
            egui::Rect::from_min_size(rect.min + vec2(0.0, 7.0), vec2(3.0, 20.0)),
            2,
            accent,
        );
    }
    p.text(
        rect.left_center() + vec2(14.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.5),
        v.strong_text_color(),
    );
    if !key.is_empty() {
        p.text(
            rect.right_center() - vec2(10.0, 0.0),
            Align2::RIGHT_CENTER,
            key,
            FontId::proportional(11.5),
            v.weak_text_color(),
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// An export format: its name and what it gives, as one wide button.
pub(crate) fn export_row(ui: &mut Ui, title: &str, what: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::click());
    let v = ui.visuals();
    let accent = v.selection.bg_fill;
    let (fill, stroke) = if resp.hovered() {
        (accent.gamma_multiply(0.12), accent)
    } else {
        (v.faint_bg_color, v.widgets.noninteractive.bg_stroke.color)
    };
    let p = ui.painter();
    p.rect(
        rect,
        8,
        fill,
        egui::Stroke::new(1.0, stroke),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.left_top() + vec2(16.0, 18.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(15.0),
        v.strong_text_color(),
    );
    p.text(
        rect.left_top() + vec2(16.0, 40.0),
        Align2::LEFT_CENTER,
        what,
        FontId::proportional(12.0),
        v.weak_text_color(),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    ui.add_space(8.0);
    resp
}
