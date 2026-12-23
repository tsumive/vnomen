//! The start window: shown when the app opens without a file. No canvas yet,
//! just the logo, two big buttons (New, Open), the worksheets opened recently
//! and a word on the name.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, ImageSource, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2, vec2,
};

use crate::VnomenApp;
use crate::files;
use crate::icons;
use crate::motion;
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
            backdrop(ui, ui.max_rect());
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
                            // a little of the backdrop shows through
                            .fill(ui.visuals().window_fill.gamma_multiply(0.9))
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
                RichText::new(format!("Version {}", crate::VERSION))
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
        ui.add_space(12.0);
        ui.vertical_centered(|ui| {
            let templates = ui.link("New from template…");
            egui::Popup::menu(&templates).show(|ui| {
                for t in crate::templates::all() {
                    if ui.button(t.name()).clicked() {
                        action = Some(Action::NewFrom(t));
                    }
                }
            });
        });
        ui.add_space(16.0);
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
    let t = motion::ramp(
        ui.ctx(),
        resp.id.with("hover"),
        resp.hovered(),
        motion::FAST,
    );
    let (fill, stroke) = if resp.is_pointer_button_down_on() {
        (accent.gamma_multiply(0.30), accent)
    } else {
        let edge = v.widgets.noninteractive.bg_stroke.color;
        (
            v.faint_bg_color
                .lerp_to_gamma(accent.gamma_multiply(0.16), t),
            edge.lerp_to_gamma(accent, t),
        )
    };
    let p = ui.painter();
    p.rect(rect, 10, fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
    let icon_rect = Rect::from_center_size(rect.center_top() + vec2(0.0, 44.0), Vec2::splat(48.0));
    // hovered: the strong selection blue, 8:1 against the hovered card in the
    // light theme and 12:1 in the dark one (the pale fill gave 1.2:1 and 1.8:1)
    let tint = if resp.hovered() {
        v.selection.stroke.color
    } else {
        v.strong_text_color()
    };
    // one colour: the coloured layer of an icon (Open's folder) in the same tint
    icons::paint(ui, icon, icon_rect, tint, false);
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

/// Is `path` there? Looked up beside the window, because a network drive that is
/// gone takes many seconds to answer; until the answer comes, the last one
/// counts (at first: yes).
fn is_there(ctx: &egui::Context, path: &Path) -> bool {
    /// The last answer, and when it was asked for (`None`: an answer is on its way).
    type Known = HashMap<PathBuf, (bool, Option<Instant>)>;
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    const FRESH: Duration = Duration::from_secs(5);
    let known = || KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let last = known().get(path).copied();
    let there = last.is_none_or(|(there, _)| there);
    let ask = match last {
        None => true,
        Some((_, at)) => at.is_some_and(|t| t.elapsed() > FRESH),
    };
    if ask {
        known().insert(path.to_path_buf(), (there, None));
        let (path, ctx) = (path.to_path_buf(), ctx.clone());
        std::thread::spawn(move || {
            let now = path.exists();
            known().insert(path, (now, Some(Instant::now())));
            if now != there {
                ctx.request_repaint();
            }
        });
    }
    there
}

/// One recent worksheet: its name as a link, the folder under it. A file
/// that is no longer there is greyed out.
pub(crate) fn recent_row(ui: &mut Ui, path: &std::path::Path, width: f32) -> egui::Response {
    let there = is_there(ui.ctx(), path);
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
    let over = resp.hovered() && there;
    let t = motion::ramp(ui.ctx(), resp.id.with("hover"), over, motion::FASTER);
    ui.painter()
        .rect_filled(rect, 6, v.selection.bg_fill.gamma_multiply(0.14 * t));
    if over {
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

/// Seconds between frames of the moving backdrop. The blobs move a few pixels
/// a frame and are very soft, so 12 frames a second look smooth; each frame
/// draws the whole window again, so fewer frames is what saves the GPU.
const BACKDROP_FRAME: f32 = 1.0 / 12.0;

/// The backdrop stops after this long without mouse or keyboard input, and
/// moves again at the next.
const BACKDROP_IDLE: f64 = 60.0;

/// The moving backdrop: a few soft colour blobs that circle slowly near the
/// bottom of the window. They fade out well below the text, and are faint, so
/// the page stays easy to read.
fn backdrop(ui: &Ui, rect: Rect) {
    use crate::palette::{Hue, tone};
    use std::f32::consts::TAU;
    let t = ui.input(|i| i.time) as f32;
    let dark = crate::palette::dark();
    // the strongest a blob gets, at the very bottom
    let strength = if dark { 0.30 } else { 0.23 };
    let h = rect.height();
    // transparent above 45 % of the height, full strength at the bottom
    let fade_from = rect.top() + 0.45 * h;
    let fade_to = rect.bottom();
    let mask = |y: f32| {
        let x = ((y - fade_from) / (fade_to - fade_from)).clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    let scale = (rect.width().min(1600.0) / 780.0).max(0.6);
    // the whole group sways a little up and down
    let anchor = egui::pos2(
        rect.center().x,
        rect.top() + 0.82 * h + 0.03 * h * (t * TAU / 10.0).sin(),
    );
    // (colour, orbit radius, seconds per turn, direction, phase)
    let blobs = [
        (tone(Hue::Azure, 400, 600), 230.0, 32.0, 1.0, 0.0),
        (tone(Hue::Turquoise, 400, 600), 170.0, 44.0, -1.0, 2.0),
        (tone(Hue::Fuchsia, 400, 600), 300.0, 60.0, 1.0, 4.0),
        (tone(Hue::Azure, 300, 700), 110.0, 24.0, -1.0, 5.0),
    ];
    let painter = ui.painter();
    for (k, (color, orbit, period, dir, phase)) in blobs.into_iter().enumerate() {
        let angle = phase + dir * t * TAU / period;
        let center = anchor + vec2(angle.cos(), 0.55 * angle.sin()) * orbit * scale;
        // each blob breathes, out of step with the others
        let breathe = 0.9 + 0.2 * (t * TAU / 14.0 + k as f32 * 1.7).sin();
        let radius = 240.0 * scale * breathe;
        soft_disc(painter, center, radius, color, strength, &mask);
    }
    // still while the window is in the background or minimized, or nobody has
    // touched it for a minute: no frames drawn for nothing
    let (now, active, shown) = ui.input(|i| {
        let active = !i.events.is_empty() || i.pointer.is_moving() || i.pointer.any_down();
        (
            i.time,
            active,
            i.focused && i.viewport().minimized != Some(true),
        )
    });
    let last_id = egui::Id::unique("vnomen-backdrop-input");
    let last = ui.ctx().data_mut(|d| {
        let last = d.get_temp_mut_or(last_id, now);
        if active {
            *last = now;
        }
        *last
    });
    if shown && motion::on() && now - last < BACKDROP_IDLE {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f32(BACKDROP_FRAME));
    }
}

/// A disc of `color` that fades from `strength` in the middle to nothing at
/// its edge (a blurred blob), times `mask` of each point's height.
fn soft_disc(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    color: Color32,
    strength: f32,
    mask: &dyn Fn(f32) -> f32,
) {
    // the falloff is smooth, so few rings do: 6 × 40 vertices a blob
    const RINGS: u32 = 6;
    const SEGMENTS: u32 = 40;
    let shade = |p: egui::Pos2, falloff: f32| {
        let a = (255.0 * strength * falloff * mask(p.y)).round() as u8;
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
    };
    let mut mesh = egui::Mesh::default();
    mesh.reserve_vertices((1 + RINGS * SEGMENTS) as usize);
    mesh.reserve_triangles((SEGMENTS * (2 * RINGS - 1)) as usize);
    mesh.colored_vertex(center, shade(center, 1.0));
    for ring in 1..=RINGS {
        let f = ring as f32 / RINGS as f32;
        // a soft bell: flat in the middle, no edge at the rim
        let falloff = (1.0 - f * f).powi(2);
        for s in 0..SEGMENTS {
            let a = s as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
            let p = center + vec2(a.cos(), a.sin()) * radius * f;
            mesh.colored_vertex(p, shade(p, falloff));
        }
    }
    let at = |ring: u32, s: u32| 1 + (ring - 1) * SEGMENTS + s % SEGMENTS;
    for s in 0..SEGMENTS {
        mesh.add_triangle(0, at(1, s), at(1, s + 1));
    }
    for ring in 1..RINGS {
        for s in 0..SEGMENTS {
            let (a, b) = (at(ring, s), at(ring, s + 1));
            let (c, d) = (at(ring + 1, s), at(ring + 1, s + 1));
            mesh.add_triangle(a, c, d);
            mesh.add_triangle(a, d, b);
        }
    }
    painter.add(mesh);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_is_found_out_without_waiting() {
        let ctx = egui::Context::default();
        let gone = std::env::temp_dir().join("vnomen-no-such-file.vnomen");
        assert!(is_there(&ctx, &gone), "not known yet");
        let start = Instant::now();
        while is_there(&ctx, &gone) {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
