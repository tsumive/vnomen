//! Suggestions while typing a name in a math region: a small list under the
//! caret of the variables defined above, the functions (built-in and defined
//! above) and the units whose names start with what was typed. ↑ ↓ choose,
//! Tab inserts, Esc hides it. Each row has a badge, VAR, FUNC or UNIT, drawn
//! as vector shapes.

use eframe::egui::{
    self, Align2, Color32, Event, FontId, Key, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};

use crate::VnomenApp;

/// Rows shown at once.
const VISIBLE: usize = 7;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Var,
    Func,
    Unit,
}

#[derive(Clone)]
pub struct Item {
    pub name: String,
    /// What the list shows: the name, or `atan2(y, x)` for a function.
    pub label: String,
    pub kind: Kind,
    /// Shown beside the list for the chosen row: `B = 3799`, `bar: bar, pressure`.
    pub detail: String,
}

#[derive(Default)]
pub(crate) struct Completion {
    region: Option<u64>,
    word: String,
    items: Vec<Item>,
    selected: usize,
    /// Hidden for this word (Esc, or just inserted).
    dismissed: Option<(u64, String)>,
}

impl Completion {
    fn visible(&self) -> bool {
        !self.items.is_empty()
    }
}

/// The VAR / UNIT badge: a rounded outline with the word inside, in `rect`.
pub fn badge(ui: &Ui, rect: Rect, kind: Kind) {
    let (text, color) = match kind {
        Kind::Var => ("VAR", crate::palette::var()),
        Kind::Func => ("FUNC", crate::palette::func()),
        Kind::Unit => ("UNIT", crate::palette::unit()),
    };
    let p = ui.painter();
    let r = rect.shrink(1.0);
    p.rect_filled(r, r.height() * 0.28, ui.visuals().extreme_bg_color);
    p.rect_stroke(
        r,
        r.height() * 0.28,
        Stroke::new((r.height() * 0.09).max(1.2), color),
        StrokeKind::Inside,
    );
    p.text(
        r.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(r.height() * 0.5),
        color,
    );
}

/// A name with its `_subscript` drawn small and low: `B_top` → B<sub>top</sub>.
fn name_job(name: &str, size: f32, color: Color32, italic: bool) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let (base, sub) = name.split_once('_').unwrap_or((name, ""));
    let fmt = |sz: f32, valign| egui::TextFormat {
        font_id: FontId::proportional(sz),
        color,
        italics: italic,
        valign,
        ..Default::default()
    };
    job.append(base, 0.0, fmt(size, egui::Align::Center));
    if !sub.is_empty() {
        job.append(sub, 0.0, fmt(size * 0.72, egui::Align::BOTTOM));
    }
    job
}

impl VnomenApp {
    /// What to suggest for the name at the caret, best first.
    fn completion_items(&self) -> Option<(u64, String, Vec<Item>)> {
        let ed = self.editor.as_ref()?;
        let (word, after_number) = ed.word_at_caret()?;
        if self
            .complete
            .dismissed
            .as_ref()
            .is_some_and(|(r, w)| *r == ed.region && *w == word)
        {
            return None;
        }
        let lower = word.to_lowercase();
        // 0: starts with the word as typed, 1: ignoring case
        let rank = |name: &str| {
            if name.starts_with(&word) {
                Some(0)
            } else if name.to_lowercase().starts_with(&lower) {
                Some(1)
            } else {
                None
            }
        };
        let mut found: Vec<(u8, u8, Item)> = Vec::new();
        // order: variables, functions, units; after a number units come first
        let pri = |kind: Kind| match (kind, after_number) {
            (Kind::Var, false) | (Kind::Unit, true) => 0,
            (Kind::Func, _) => 1,
            _ => 2,
        };
        if let Some(env) = ed.context.as_ref() {
            for name in env.defined_names() {
                let Some(r) = rank(name) else { continue };
                let result = self
                    .results
                    .values()
                    .filter(|x| x.name.as_deref() == Some(name.as_str()))
                    .max_by_key(|x| x.id);
                let function = result.filter(|x| x.kind == engine::ResultKind::Function);
                let item = match function {
                    Some(x) => {
                        // "f(x) := x^2 + a": the head is the label, all of it the detail
                        let head = x
                            .input
                            .split(":=")
                            .next()
                            .unwrap_or(name)
                            .trim()
                            .to_string();
                        Item {
                            name: name.clone(),
                            label: head,
                            kind: Kind::Func,
                            detail: x.input.clone(),
                        }
                    }
                    None => {
                        let detail = match result.map(|x| (&x.display, &x.unit)) {
                            Some((Some(d), Some(u))) => format!("{name} = {d} {u}"),
                            Some((Some(d), None)) => format!("{name} = {d}"),
                            _ => name.clone(),
                        };
                        Item {
                            name: name.clone(),
                            label: name.clone(),
                            kind: Kind::Var,
                            detail,
                        }
                    }
                };
                found.push((pri(item.kind), r, item));
            }
        }
        for b in engine::builtins::BUILTINS {
            let Some(r) = rank(b.name) else { continue };
            if found.iter().any(|f| f.2.name == b.name) {
                continue;
            }
            let item = Item {
                name: b.name.to_string(),
                label: b.signature.to_string(),
                kind: Kind::Func,
                detail: format!("{}: {}", b.signature, b.description),
            };
            found.push((pri(Kind::Func), r, item));
        }
        for info in engine::units::UNITS {
            let Some(r) = rank(info.symbol) else { continue };
            let quantity = crate::names::quantity(&info.dim);
            let item = Item {
                name: info.symbol.to_string(),
                label: info.symbol.to_string(),
                kind: Kind::Unit,
                detail: format!("{}: {}, {quantity}", info.symbol, info.name),
            };
            found.push((pri(Kind::Unit), r, item));
        }
        found.sort_by(|a, b| {
            (a.0, a.1, a.2.name.len(), &a.2.name).cmp(&(b.0, b.1, b.2.name.len(), &b.2.name))
        });
        let items: Vec<Item> = found.into_iter().map(|f| f.2).take(40).collect();
        (!items.is_empty()).then_some((ed.region, word, items))
    }

    /// ↑ ↓ Tab Esc while the list is showing. Runs before the editor sees the keys.
    pub(crate) fn completion_keys(&mut self, ctx: &egui::Context) {
        let tabs = std::mem::take(&mut self.pending_tabs);
        let Some(region) = self.editor.as_ref().map(|e| e.region) else {
            return;
        };
        let word = self
            .editor
            .as_ref()
            .and_then(|e| e.word_at_caret())
            .map(|w| w.0);
        if !self.complete.visible()
            || self.complete.region != Some(region)
            || word.as_deref() != Some(self.complete.word.as_str())
        {
            // no list: Tab leaves the fraction, power or root the caret is in
            if tabs > 0
                && let Some(ed) = self.editor.as_mut()
            {
                for _ in 0..tabs {
                    ed.exit_right();
                }
            }
            return;
        }
        let mut insert = tabs > 0;
        let mut hide = false;
        let n = self.complete.items.len();
        let sel = &mut self.complete.selected;
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                let Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = e
                else {
                    return true;
                };
                if modifiers.command || modifiers.alt {
                    return true;
                }
                match key {
                    Key::ArrowDown => *sel = (*sel + 1) % n,
                    Key::ArrowUp => *sel = (*sel + n - 1) % n,
                    Key::Tab => insert = true,
                    Key::Escape => hide = true,
                    _ => return true,
                }
                false
            });
        });
        if insert {
            self.insert_completion(self.complete.selected);
        } else if hide {
            self.complete.dismissed = Some((region, self.complete.word.clone()));
            self.complete.items.clear();
        }
    }

    fn insert_completion(&mut self, k: usize) {
        let Some(item) = self.complete.items.get(k).cloned() else {
            return;
        };
        let Some(ed) = self.editor.as_mut() else {
            return;
        };
        ed.complete_word(&item.name);
        if item.kind == Kind::Func {
            // "sin(" — and "sqrt(" / "abs(" become the 2-D root and |x|
            ed.type_char('(');
        }
        self.complete.dismissed = Some((ed.region, item.name.clone()));
        self.complete.items.clear();
        self.sync_editor();
    }

    /// The suggestion list under the caret (`caret`: its bottom on screen).
    pub(crate) fn completion_popup(&mut self, ctx: &egui::Context) {
        // "Esc" or an insertion hides the list for that word only: once the word
        // at the caret changes (h, then ·, then h again) it shows again
        let now = self
            .editor
            .as_ref()
            .and_then(|e| e.word_at_caret().map(|w| (e.region, w.0)));
        if self.complete.dismissed.is_some() && self.complete.dismissed != now {
            self.complete.dismissed = None;
        }
        let found = self
            .caret_screen
            .and_then(|c| self.completion_items().map(|f| (c, f)));
        let Some((caret, (region, word, items))) = found else {
            self.complete.items.clear();
            return;
        };
        if self.complete.region != Some(region) || self.complete.word != word {
            self.complete.selected = 0;
        }
        self.complete.selected = self.complete.selected.min(items.len() - 1);
        (
            self.complete.region,
            self.complete.word,
            self.complete.items,
        ) = (Some(region), word, items);
        let sel = self.complete.selected;
        let first = sel
            .saturating_sub(VISIBLE - 1)
            .min(self.complete.items.len().saturating_sub(VISIBLE));
        let mut clicked = None;
        let pos = caret + vec2(-6.0, 4.0);
        egui::Area::new(egui::Id::unique("vnomen-complete"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .interactable(true)
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    egui::Frame::popup(ui.style())
                        .inner_margin(4.0)
                        .show(ui, |ui| {
                            ui.set_width(220.0);
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.vertical(|ui| {
                                let row_h = 24.0;
                                for (k, item) in self
                                    .complete
                                    .items
                                    .iter()
                                    .enumerate()
                                    .skip(first)
                                    .take(VISIBLE)
                                {
                                    let (rect, resp) =
                                        ui.allocate_exact_size(vec2(220.0, row_h), Sense::click());
                                    if k == sel {
                                        ui.painter().rect_filled(
                                            rect,
                                            3.0,
                                            ui.visuals().selection.bg_fill.gamma_multiply(0.5),
                                        );
                                    } else if resp.hovered() {
                                        ui.painter().rect_filled(
                                            rect,
                                            3.0,
                                            ui.visuals().widgets.hovered.weak_bg_fill,
                                        );
                                    }
                                    badge(
                                        ui,
                                        Rect::from_min_size(
                                            rect.min + vec2(3.0, 3.0),
                                            vec2(36.0, row_h - 6.0),
                                        ),
                                        item.kind,
                                    );
                                    let (color, italic) = match item.kind {
                                        Kind::Var => (ui.visuals().strong_text_color(), true),
                                        Kind::Func => (ui.visuals().strong_text_color(), false),
                                        Kind::Unit => (crate::palette::unit(), false),
                                    };
                                    let galley = ui.painter().layout_job(name_job(
                                        &item.label,
                                        15.0,
                                        color,
                                        italic,
                                    ));
                                    ui.painter().galley(
                                        pos2(
                                            rect.min.x + 46.0,
                                            rect.center().y - galley.size().y / 2.0,
                                        ),
                                        galley,
                                        color,
                                    );
                                    if resp.clicked() {
                                        clicked = Some(k);
                                    }
                                }
                                let more =
                                    self.complete.items.len().saturating_sub(first + VISIBLE);
                                if first > 0 || more > 0 {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} more  ·  ↑ ↓",
                                            self.complete.items.len() - VISIBLE
                                        ))
                                        .small()
                                        .weak(),
                                    );
                                }
                            });
                        });
                    if let Some(item) = self.complete.items.get(sel) {
                        egui::Frame::popup(ui.style())
                            .inner_margin(6.0)
                            .show(ui, |ui| {
                                ui.set_max_width(260.0);
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&item.detail).monospace());
                                    ui.label(
                                        RichText::new("Tab: insert  ·  ↑ ↓: choose  ·  Esc: hide")
                                            .small()
                                            .weak(),
                                    );
                                });
                            });
                    }
                });
            });
        if let Some(k) = clicked {
            self.insert_completion(k);
            self.focus_next = self.editor.as_ref().map(|e| e.region);
        }
    }
}
