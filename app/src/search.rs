//! Find (Ctrl+F): a bar at the top right of the page. Typing finds the
//! regions whose formula, result or text contains the words (any case);
//! all of them get a yellow outline, and Enter / Shift+Enter / the arrows go
//! from one to the next, unfolding sections and scrolling as needed.

use eframe::egui::{self, Key, RichText};
use engine::RegionKind;

use crate::VnomenApp;

#[derive(Default)]
pub(crate) struct Search {
    pub query: String,
    /// Index into the matches of the one shown.
    pub current: usize,
    /// Give the text box the keyboard next frame.
    pub focus: bool,
    /// The query the last jump was made for.
    pub last: String,
}

impl VnomenApp {
    /// Ctrl+F: open the bar, or select its text when it is open.
    pub(crate) fn open_search(&mut self) {
        let s = self.search.get_or_insert_with(Search::default);
        s.focus = true;
    }

    /// Regions matching the query, in reading order (top to bottom, then left to right).
    pub(crate) fn search_matches(&self) -> Vec<u64> {
        let Some(q) = self
            .search
            .as_ref()
            .map(|s| s.query.trim().to_lowercase())
            .filter(|q| !q.is_empty())
        else {
            return Vec::new();
        };
        let mut found: Vec<(f32, f32, u64)> = self
            .ws
            .regions
            .iter()
            .filter(|r| {
                let mut hay = match &r.kind {
                    RegionKind::Math { source } => source.clone(),
                    RegionKind::Text { text, .. } => text.clone(),
                    RegionKind::Plot(spec) => spec.traces.join(" "),
                    RegionKind::Image(_) => String::new(),
                    RegionKind::Table(t) => {
                        let rows: Vec<String> = t.cells.iter().map(|r| r.join("\n")).collect();
                        rows.join("\n")
                    }
                };
                if let Some(t) = self.results.get(&r.id).and_then(|res| res.text.as_deref()) {
                    hay.push('\n');
                    hay += t;
                }
                hay.to_lowercase().contains(&q) || hay.replace('*', "·").to_lowercase().contains(&q)
            })
            .map(|r| (r.y, r.x, r.id))
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        found.into_iter().map(|f| f.2).collect()
    }

    /// The find bar, over the top right corner of the page.
    pub(crate) fn search_ui(&mut self, ctx: &egui::Context) {
        let (Some(canvas), Some(_)) = (self.canvas_rect, self.search.as_ref()) else {
            return;
        };
        let matches = self.search_matches();
        let mut close = false;
        let mut step: i32 = 0;
        let pos = egui::pos2(canvas.right() - 400.0, canvas.top() + 8.0);
        egui::Area::new(egui::Id::unique("vnomen-find"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let s = self.search.as_mut().expect("open");
                            let edit = ui.add(
                                egui::TextEdit::singleline(&mut s.query)
                                    .hint_text("Find in worksheet")
                                    .desired_width(200.0)
                                    .id(egui::Id::unique("vnomen-find-text")),
                            );
                            if s.focus {
                                edit.request_focus();
                                if let Some(mut state) =
                                    egui::TextEdit::load_state(ui.ctx(), edit.id)
                                {
                                    let all = egui::text::CCursorRange::two(
                                        egui::text::CCursor::new(0),
                                        egui::text::CCursor::new(s.query.chars().count()),
                                    );
                                    state.cursor.set_char_range(Some(all));
                                    state.store(ui.ctx(), edit.id);
                                }
                                s.focus = false;
                            }
                            if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                                close = true;
                            }
                            if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                step = if ui.input(|i| i.modifiers.shift) {
                                    -1
                                } else {
                                    1
                                };
                                edit.request_focus();
                            }
                            let count = if s.query.trim().is_empty() {
                                String::new()
                            } else if matches.is_empty() {
                                "No matches".into()
                            } else {
                                format!(
                                    "{} of {}",
                                    s.current.min(matches.len() - 1) + 1,
                                    matches.len()
                                )
                            };
                            ui.add_sized(
                                [74.0, 20.0],
                                egui::Label::new(
                                    RichText::new(count)
                                        .size(12.0)
                                        .color(ui.visuals().weak_text_color()),
                                ),
                            );
                            let any = !matches.is_empty();
                            if ui
                                .add_enabled(any, egui::Button::new("↑").frame(false))
                                .on_hover_text("Previous (Shift+Enter)")
                                .clicked()
                            {
                                step = -1;
                            }
                            if ui
                                .add_enabled(any, egui::Button::new("↓").frame(false))
                                .on_hover_text("Next (Enter)")
                                .clicked()
                            {
                                step = 1;
                            }
                            if ui
                                .add(egui::Button::new("✕").frame(false))
                                .on_hover_text("Close (Esc)")
                                .clicked()
                            {
                                close = true;
                            }
                        });
                    });
            });
        // Esc on the page closes the bar too, unless it ends editing a region
        let editing = self.editor.is_some() || self.text_editor.is_some() || self.editing.is_some();
        if !editing && ctx.input(|i| i.key_pressed(Key::Escape)) {
            close = true;
        }
        if close {
            self.search = None;
            return;
        }
        let s = self.search.as_mut().expect("open");
        let changed = s.query != s.last;
        if changed {
            s.last = s.query.clone();
            s.current = 0;
        }
        if matches.is_empty() {
            return;
        }
        if step != 0 {
            let n = matches.len() as i32;
            s.current = ((s.current.min(matches.len() - 1) as i32 + step).rem_euclid(n)) as usize;
        }
        if changed || step != 0 {
            let id = matches[s.current.min(matches.len() - 1)];
            if let Some(y) = self.ws.regions.iter().find(|r| r.id == id).map(|r| r.y) {
                self.show_region(id, y);
                // keep typing in the box
                ctx.memory_mut(|m| m.request_focus(egui::Id::unique("vnomen-find-text")));
            }
        }
    }
}
