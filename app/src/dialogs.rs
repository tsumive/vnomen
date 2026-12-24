//! What every window of the app shares: which one is in front, the keys it
//! takes (Esc, Enter), the page kept still behind it, where it opens, its main
//! button; and the message shown when something could not be done.

use std::path::Path;

use eframe::egui::{self, Color32, Id, Key, Modifiers, RichText, Stroke, Ui, Vec2};

use crate::{VnomenApp, palette};

/// The windows that must be answered or closed before going on with the page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Dialog {
    About,
    Print,
    PageSetup,
    Confirm,
    Conflict,
    Recovered,
    Error,
}

/// What the keyboard says to the window in front.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Answer {
    /// Enter: the main button.
    Accept,
    /// Esc.
    Close,
}

/// Something that could not be done: what, why, and what to do about it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Problem {
    title: String,
    why: String,
    path: Option<String>,
}

impl Problem {
    pub(crate) fn new(title: &str, why: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            why: why.into(),
            path: None,
        }
    }

    /// About the file at `path`: the reason names it without its folders.
    pub(crate) fn with_file(title: &str, path: &Path, why: &str) -> Self {
        let full = path.display().to_string();
        let name = path
            .file_name()
            .map_or_else(|| full.clone(), |n| n.to_string_lossy().to_string());
        Self {
            title: title.into(),
            why: why.replace(&full, &name),
            path: Some(full),
        }
    }

    /// What the user can do about it.
    fn advice(&self) -> Option<&'static str> {
        const ADVICE: &[(&str, &str)] = &[
            (
                "needs a newer vNomen",
                "Install the latest version of vNomen to open it.",
            ),
            ("was made by", "Open it with that program."),
            (
                "not a vNomen file",
                "Choose a .vnomen worksheet or a text script.",
            ),
            (
                "file is damaged",
                "Open an older copy, if you have one. File → Recent lists the copies auto-save kept.",
            ),
            (
                "cannot read",
                "Check that the file is still there and that you are allowed to open it.",
            ),
            (
                "file is read-only",
                "Save it under another name (File → Save as), or allow changes to it in the file's properties.",
            ),
            (
                "cannot write",
                "Check that the folder is still there, is not read-only and has space left, and that no other \
                 program has the file open. Or save under another name or in another folder.",
            ),
            (
                "cannot make the folder",
                "Check that you are allowed to write there and that the disk has space left.",
            ),
            (
                "load the font",
                "Choose another font: this one may be damaged or no longer installed.",
            ),
        ];
        ADVICE
            .iter()
            .find(|(part, _)| self.why.contains(part))
            .map(|(_, what)| *what)
    }
}

impl VnomenApp {
    /// The dialog in front, if one is open.
    pub(crate) fn top_dialog(&self) -> Option<Dialog> {
        [
            (self.error.is_some(), Dialog::Error),
            (self.recovered.is_some(), Dialog::Recovered),
            (self.conflict.is_some(), Dialog::Conflict),
            (self.confirm.is_some(), Dialog::Confirm),
            (self.page_setup.open, Dialog::PageSetup),
            (self.print.open, Dialog::Print),
            (self.about.open, Dialog::About),
        ]
        .into_iter()
        .find_map(|(open, d)| open.then_some(d))
    }

    /// At the start of a frame: with a dialog open the page, the ribbon and the
    /// shortcuts get no keys. They are returned, for [`give_keys_back`].
    pub(crate) fn hold_keys(&mut self, ctx: &egui::Context) -> Vec<egui::Event> {
        let top = self.top_dialog();
        let before = std::mem::replace(&mut self.dialog, top);
        if self.dialog.is_none() {
            return Vec::new();
        }
        if before.is_none() {
            // a text box behind the dialog must not go on typing
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        ctx.input_mut(|i| {
            let (keys, rest) = std::mem::take(&mut i.events).into_iter().partition(|e| {
                matches!(
                    e,
                    egui::Event::Key { .. }
                        | egui::Event::Text(_)
                        | egui::Event::Ime(_)
                        | egui::Event::Copy
                        | egui::Event::Cut
                        | egui::Event::Paste(_)
                )
            });
            i.events = rest;
            keys
        })
    }

    /// Esc or Enter for `dialog`, if it is the one in front. It must have been
    /// there when the frame began: the Enter that opened it is not its answer.
    /// Enter in a text box or on a button belongs to that box or button, and
    /// Esc with a list open closes the list.
    pub(crate) fn dialog_answer(&self, ctx: &egui::Context, dialog: Dialog) -> Option<Answer> {
        if self.dialog != Some(dialog)
            || self.top_dialog() != Some(dialog)
            || egui::Popup::is_any_open(ctx)
        {
            return None;
        }
        let pressed = |k| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if pressed(Key::Escape) {
            Some(Answer::Close)
        } else if ctx.memory(|m| m.focused().is_none()) && pressed(Key::Enter) {
            Some(Answer::Accept)
        } else {
            None
        }
    }

    /// Esc closes the windows that stay open beside the page, one at a time.
    /// `busy`: Esc had something else to end when the frame began.
    pub(crate) fn close_tool_window(&mut self, ctx: &egui::Context, busy: bool) {
        if busy || self.dialog.is_some() || egui::Popup::is_any_open(ctx) {
            return;
        }
        let open = [
            &mut self.plot_options.open,
            &mut self.names.open,
            &mut self.conversion.open,
        ]
        .into_iter()
        .find(|open| **open);
        if let Some(open) = open
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            *open = false;
        }
    }

    /// What went wrong, as a small window.
    pub(crate) fn error_window(&mut self, ctx: &egui::Context) {
        let Some(problem) = &self.error else {
            return;
        };
        let mut close = self.dialog_answer(ctx, Dialog::Error).is_some();
        let shown = question(ctx, &problem.title).show(ctx, |ui| {
            ui.set_max_width(440.0);
            ui.label(sentence(&problem.why));
            if let Some(what) = problem.advice() {
                ui.add_space(4.0);
                ui.label(what);
            }
            if let Some(path) = &problem.path {
                ui.add_space(4.0);
                ui.add(egui::Label::new(RichText::new(path).weak().small()).wrap());
            }
            ui.add_space(8.0);
            close |= ui.add(main_button("OK")).clicked();
        });
        block_behind(ctx, shown);
        if close {
            self.error = None;
        }
    }
}

/// `text` with a capital first letter and a full stop. A name that comes first
/// ("beam.vnomen: …") stays as it is.
fn sentence(text: &str) -> String {
    let mut out = text.trim().to_string();
    let first_word = out.split_whitespace().next().unwrap_or_default();
    if !first_word.contains(['.', ':', '\\', '/'])
        && let Some(c) = out.chars().next()
    {
        out.replace_range(..c.len_utf8(), &c.to_uppercase().to_string());
    }
    if !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    out
}

/// The keys [`VnomenApp::hold_keys`] took, for the dialogs drawn from here on.
pub(crate) fn give_keys_back(ctx: &egui::Context, keys: Vec<egui::Event>) {
    ctx.input_mut(|i| i.events.extend(keys));
}

/// Dim what is behind the dialog called `name`. Before its window, so that it
/// lies under it.
fn dim(ctx: &egui::Context, name: &str) {
    egui::Area::new(Id::unique(("vnomen-dim", name)))
        .order(egui::Order::Foreground)
        .interactable(false)
        .fixed_pos(egui::Pos2::ZERO)
        .show(ctx, |ui| {
            ui.painter()
                .rect_filled(ui.ctx().content_rect(), 0.0, Color32::from_black_alpha(60));
        });
}

/// A dialog that opens in the middle, `size` large to begin with, and can be moved.
pub(crate) fn dialog<'a>(ctx: &egui::Context, title: &'a str, size: Vec2) -> egui::Window<'a> {
    dim(ctx, title);
    let screen = ctx.content_rect();
    // no larger than the window, with its title and frame
    let size = size.min(screen.size() - egui::vec2(28.0, 60.0));
    let at = screen.center() - size / 2.0;
    egui::Window::new(title)
        .order(egui::Order::Foreground)
        .collapsible(false)
        .default_size(size)
        .default_pos(at.max(screen.min + egui::vec2(8.0, 8.0)))
}

/// A short question or message, always in the middle.
pub(crate) fn question<'a>(ctx: &egui::Context, title: &'a str) -> egui::Window<'a> {
    dim(ctx, title);
    egui::Window::new(title)
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
}

/// Clicks and the mouse wheel reach only this dialog and what opens from it.
pub(crate) fn block_behind<R>(ctx: &egui::Context, shown: Option<egui::InnerResponse<Option<R>>>) {
    if let Some(s) = shown {
        let layer = s.response.layer_id;
        ctx.memory_mut(|m| m.set_modal_layer(layer));
        // it grows the last bit towards the user while it fades in
        let t = crate::motion::appear(ctx, ("dialog", layer.id), (), crate::motion::NORMAL);
        let scale = egui::lerp(0.94..=1.0, t);
        let middle = s.response.rect.center().to_vec2();
        ctx.set_transform_layer(
            layer,
            egui::emath::TSTransform::new(middle * (1.0 - scale), scale),
        );
    }
}

/// A window to use beside the page: it opens at the right, below the ribbon.
/// `page` is where the page is drawn, unknown while the File page covers it.
pub(crate) fn tool_window<'a>(
    ctx: &egui::Context,
    page: Option<egui::Rect>,
    title: &'a str,
    width: f32,
) -> egui::Window<'a> {
    let area = page.unwrap_or_else(|| {
        let mut r = ctx.content_rect();
        r.min.y += 130.0;
        r
    });
    let x = (area.max.x - width - 32.0).max(area.min.x + 8.0);
    egui::Window::new(title)
        .collapsible(false)
        .default_width(width)
        .default_pos([x, area.min.y + 12.0])
}

/// The button Enter presses.
pub(crate) fn main_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(format!("  {text}  ")).color(Color32::WHITE))
        .fill(palette::main_button())
}

/// Check boxes and radio buttons with an outline, so that an empty one is seen.
/// (egui has one outline for these and for every button.)
pub(crate) trait Ticks {
    fn tick(&mut self, on: &mut bool, text: impl Into<String>) -> egui::Response;
    fn dot(&mut self, on: bool, text: impl Into<String>) -> egui::Response;
    fn dot_value<V: PartialEq>(
        &mut self,
        value: &mut V,
        this: V,
        text: impl Into<String>,
    ) -> egui::Response;
}

impl Ticks for Ui {
    fn tick(&mut self, on: &mut bool, text: impl Into<String>) -> egui::Response {
        let text = text.into();
        outlined(self, |ui| ui.checkbox(on, text))
    }

    fn dot(&mut self, on: bool, text: impl Into<String>) -> egui::Response {
        let text = text.into();
        outlined(self, |ui| ui.radio(on, text))
    }

    fn dot_value<V: PartialEq>(
        &mut self,
        value: &mut V,
        this: V,
        text: impl Into<String>,
    ) -> egui::Response {
        let text = text.into();
        outlined(self, |ui| ui.radio_value(value, this, text))
    }
}

fn outlined(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> egui::Response) -> egui::Response {
    let line = Stroke::new(1.0, ui.visuals().weak_text_color());
    let before = std::mem::replace(&mut ui.visuals_mut().widgets.inactive.bg_stroke, line);
    let resp = add(ui);
    ui.visuals_mut().widgets.inactive.bg_stroke = before;
    resp
}

/// "1 region", "2 regions".
pub(crate) fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The engine's own messages, as they come, each have advice.
    #[test]
    fn problems_with_files_say_what_to_do() {
        let dir = std::env::temp_dir().join(format!("vnomen-problems-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let load = |name: &str, text: Option<&str>| {
            let path = dir.join(name);
            if let Some(t) = text {
                std::fs::write(&path, t).unwrap();
            }
            let why = engine::document::load(&path).expect_err(name);
            Problem::with_file("The worksheet could not be opened", &path, &why)
        };
        let cases = [
            load(
                "newer.vnomen",
                Some(r#"{"app":"vNomen","file_version":99}"#),
            ),
            load("other.vnomen", Some(r#"{"app":"Other"}"#)),
            load("broken.vnomen", Some("{ nonsense")),
            load(
                "damaged.vnomen",
                Some(r#"{"app":"vNomen","file_version":1,"regions":5}"#),
            ),
            load("missing.vnomen", None),
        ];
        let advice: Vec<_> = cases.iter().map(|p| p.advice().expect(&p.why)).collect();
        for (k, p) in cases.iter().enumerate() {
            assert!(!p.why.contains(&dir.display().to_string()), "{}", p.why);
            assert!(!advice[..k].contains(&advice[k]), "{}", p.why);
        }
        let path = dir.join("no such folder").join("a.vnomen");
        let why = engine::document::write_atomic(&path, "x").unwrap_err();
        assert!(Problem::with_file("", &path, &why).advice().is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn messages_read_as_sentences() {
        assert_eq!(sentence("cannot read a.txt"), "Cannot read a.txt.");
        assert_eq!(sentence("a.vnomen: too new"), "a.vnomen: too new.");
        assert_eq!(sentence("Done."), "Done.");
        assert_eq!(count(1, "region"), "1 region");
        assert_eq!(count(0, "error"), "0 errors");
    }
}
