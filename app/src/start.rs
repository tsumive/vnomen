//! The start window: shown when the app opens without a file. No canvas yet,
//! just the logo, two big buttons (New, Open), the worksheets opened recently
//! and a word on the name.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, ImageSource, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2, vec2,
};

use crate::VnomenApp;
use crate::files;
use crate::icons;
use crate::ribbon::Action;

/// Recent worksheets listed.
const SHOWN: usize = 8;

/// The logo, drawn in a monospace font.
const LOGO: &str = "\
╭────────────────────────╮
│  ╭──╮                  │
│  │vN│  vNomen          │
│  ╰──╯  fe·no·men       │
╰────────────────────────╯";

impl VnomenApp {
    /// The start window, filling the whole window. Returns what was clicked.
    pub(crate) fn start_ui(&mut self, ui: &mut Ui) -> Option<Action> {
        let mut action = None;
        egui::CentralPanel::default().show(ui, |ui| {
            // side by side when there is room: the trivia on the right
            let wide = ui.available_width() >= 980.0;
            let left = 520.0f32.min(ui.available_width() - 32.0);
            let right = 330.0;
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        let tall = if wide { 470.0 } else { 700.0 };
                        let top = ((ui.available_height() - tall) * 0.35).max(16.0);
                        ui.add_space(top);
                        egui::Frame::group(ui.style())
                            .fill(ui.visuals().window_fill)
                            .corner_radius(10)
                            .inner_margin(28)
                            .shadow(ui.visuals().window_shadow)
                            .show(ui, |ui| {
                                if wide {
                                    const GAP: f32 = 48.0;
                                    ui.set_width(left + GAP + right);
                                    let row = ui.horizontal_top(|ui| {
                                        ui.vertical(|ui| {
                                            ui.set_width(left);
                                            action = self.start_main(ui, left);
                                        });
                                        ui.add_space(GAP - 2.0 * ui.spacing().item_spacing.x);
                                        ui.vertical(|ui| {
                                            ui.set_width(right);
                                            ui.add_space(8.0);
                                            trivia(ui, right);
                                        });
                                    });
                                    // a divider as tall as the content
                                    let r = row.response.rect;
                                    let x = r.left() + left + GAP / 2.0;
                                    ui.painter().vline(
                                        x,
                                        r.y_range(),
                                        ui.visuals().widgets.noninteractive.bg_stroke,
                                    );
                                } else {
                                    ui.set_width(left);
                                    action = self.start_main(ui, left);
                                    ui.add_space(18.0);
                                    ui.separator();
                                    ui.add_space(4.0);
                                    ui.with_layout(
                                        egui::Layout::top_down(egui::Align::LEFT),
                                        |ui| trivia(ui, left),
                                    );
                                }
                            });
                        ui.add_space(16.0);
                    });
                });
        });
        action
    }

    /// Logo, New / Open and the recent worksheets, `width` wide.
    fn start_main(&mut self, ui: &mut Ui, width: f32) -> Option<Action> {
        let mut action = None;
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(LOGO)
                    .monospace()
                    .size(15.0)
                    .color(ui.visuals().strong_text_color()),
            );
            ui.add_space(4.0);
            ui.weak("Engineering calculations on a worksheet");
            ui.label(
                RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION")))
                    .size(11.0)
                    .color(ui.visuals().weak_text_color()),
            );
        });
        ui.add_space(22.0);
        ui.horizontal(|ui| {
            let gap = 16.0;
            let w = (width - gap) / 2.0;
            ui.spacing_mut().item_spacing.x = gap;
            if big_button(ui, icons::NEW, "New", "An empty worksheet", w).clicked() {
                action = Some(Action::New);
            }
            if big_button(ui, icons::OPEN, "Open…", "A worksheet on this computer", w).clicked() {
                action = Some(Action::Open);
            }
        });
        ui.add_space(22.0);
        ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
            ui.label(RichText::new("Recent").strong());
            ui.separator();
            if self.prefs.recent.is_empty() {
                ui.weak("Worksheets you open or save show up here.");
            }
            for path in self.prefs.recent.iter().take(SHOWN) {
                if recent_row(ui, path, width).clicked() {
                    action = Some(Action::OpenRecent(path.clone()));
                }
            }
        });
        action
    }
}

/// A big button: a vector icon above the name and a line saying what it does.
fn big_button(
    ui: &mut Ui,
    icon: ImageSource<'static>,
    name: &str,
    hint: &str,
    width: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 132.0), Sense::click());
    let v = ui.visuals();
    let accent = v.selection.bg_fill;
    let (fill, stroke) = if resp.is_pointer_button_down_on() {
        (accent.gamma_multiply(0.30), accent)
    } else if resp.hovered() {
        (accent.gamma_multiply(0.16), accent)
    } else {
        (v.faint_bg_color, v.widgets.noninteractive.bg_stroke.color)
    };
    let p = ui.painter();
    p.rect(rect, 10, fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
    let icon_rect = Rect::from_center_size(rect.center_top() + vec2(0.0, 44.0), Vec2::splat(48.0));
    let tint = if resp.hovered() {
        accent
    } else {
        v.strong_text_color()
    };
    // as in the ribbon: some icons (Open) are drawn as a coloured layer on top
    icons::paint(ui, icon, icon_rect, tint, true);
    let p = ui.painter();
    p.text(
        rect.center_top() + vec2(0.0, 88.0),
        Align2::CENTER_CENTER,
        name,
        FontId::proportional(18.0),
        v.strong_text_color(),
    );
    p.text(
        rect.center_top() + vec2(0.0, 112.0),
        Align2::CENTER_CENTER,
        hint,
        FontId::proportional(12.0),
        v.weak_text_color(),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// One recent worksheet: its name as a link, the folder under it. A file
/// that is no longer there is greyed out.
pub(crate) fn recent_row(ui: &mut Ui, path: &std::path::Path, width: f32) -> egui::Response {
    let there = path.exists();
    let name = files::display_name(Some(path));
    let dir = path
        .parent()
        .map(|d| d.display().to_string())
        .unwrap_or_default();
    let (rect, resp) = ui.allocate_exact_size(
        vec2(width, 40.0),
        if there {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let v = ui.visuals();
    if resp.hovered() && there {
        ui.painter()
            .rect_filled(rect, 6, v.selection.bg_fill.gamma_multiply(0.14));
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let link = if there {
        v.hyperlink_color
    } else {
        v.weak_text_color()
    };
    let left = rect.left() + 8.0;
    let p = ui.painter();
    let name_rect = p.text(
        egui::pos2(left, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        &name,
        FontId::proportional(14.5),
        link,
    );
    if there {
        p.line_segment(
            [name_rect.left_bottom(), name_rect.right_bottom()],
            Stroke::new(1.0, link),
        );
    } else {
        p.text(
            name_rect.right_center() + vec2(8.0, 0.0),
            Align2::LEFT_CENTER,
            "(not found)",
            FontId::proportional(12.0),
            v.weak_text_color(),
        );
    }
    let dir_color: Color32 = v.weak_text_color();
    p.text(
        egui::pos2(left, rect.top() + 29.0),
        Align2::LEFT_CENTER,
        dir,
        FontId::proportional(11.5),
        dir_color,
    );
    resp.on_hover_text(path.display().to_string())
}

/// A word on the name: a dictionary entry for *nomen*.
pub(crate) fn trivia(ui: &mut Ui, width: f32) {
    use egui::text::{LayoutJob, TextFormat};
    let v = ui.visuals();
    let (text, weak, strong) = (v.text_color(), v.weak_text_color(), v.strong_text_color());
    let size = 12.5;
    let plain = TextFormat {
        font_id: FontId::proportional(size),
        color: text,
        ..Default::default()
    };
    let italic = TextFormat {
        italics: true,
        ..plain.clone()
    };
    let code = TextFormat {
        font_id: FontId::monospace(size - 1.0),
        color: strong,
        background: v.code_bg_color,
        ..Default::default()
    };
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    job.append(
        "nomen",
        0.0,
        TextFormat {
            font_id: FontId::proportional(16.0),
            color: strong,
            ..Default::default()
        },
    );
    // the UI font has no IPA stress mark (ˈ): an apostrophe stands in
    job.append(
        "  /'noʊ.mən/",
        0.0,
        TextFormat {
            color: weak,
            ..plain.clone()
        },
    );
    job.append(" — ", 0.0, plain.clone());
    job.append("noun", 0.0, italic.clone());
    job.append(
        " [Latin, literally \"a name\"]\n\n",
        0.0,
        TextFormat {
            color: weak,
            ..plain.clone()
        },
    );
    job.append(
        "1. The foundational building block of naming things so you don’t have to point at them and grunt. Before ",
        0.0,
        plain.clone(),
    );
    job.append("nomenclature", 0.0, italic.clone());
    job.append(
        " became a five-syllable word for intimidating scientific taxidermy, there was simply ",
        0.0,
        plain.clone(),
    );
    job.append("nomen", 0.0, italic);
    job.append(
        ": the crisp, load-bearing label that turns an anonymous quantity into a civil, reusable variable. \
         In the wilds of a calculation sheet, it is what elevates a lonely ",
        0.0,
        plain.clone(),
    );
    job.append("42", 0.0, code.clone());
    job.append(" from a mysterious bystander into ", 0.0, plain.clone());
    job.append("load_max = 42", 0.0, code);
    job.append(
        "—giving numbers an identity, a paper trail, and a reason to behave.",
        0.0,
        plain,
    );
    ui.label(job);
}
