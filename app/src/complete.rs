//! Suggestions while typing a name in a math region: a small list under the
//! caret of the variables defined above, the functions (built-in and defined
//! above) and the units whose names start with what was typed. ↑ ↓ choose,
//! Tab inserts, Esc hides it. Each row has a badge, VAR, FUNC or UNIT, drawn
//! as vector shapes.

use eframe::egui::{
    self, Align2, Color32, Event, FontId, Key, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
    pos2, vec2,
};
use engine::include::DefinitionKind;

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
    /// Size of the list (and the detail beside it) last frame, for placing it.
    size: Option<Vec2>,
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

/// The suggestions for `word` (the name being typed): variables and functions
/// defined above (`env`), built-in functions and units whose names start with
/// it, exact case first. Variables come first, functions next, units last;
/// after a number (`12 k`) units come first. At most 40.
pub(crate) fn suggestions(
    word: &str,
    after_number: bool,
    env: Option<&engine::Env>,
    results: &std::collections::HashMap<u64, engine::RegionResult>,
) -> Vec<Item> {
    let lower = word.to_lowercase();
    // 0: starts with the word as typed, 1: ignoring case
    let rank = |name: &str| {
        if name.starts_with(word) {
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
    if let Some(env) = env {
        for name in env.defined_names() {
            let Some(r) = rank(name) else { continue };
            let result = results
                .values()
                .filter(|x| x.name.as_deref() == Some(name.as_str()))
                .max_by_key(|x| x.id);
            let function = result.filter(|x| x.kind == engine::ResultKind::Function);
            let brought = included(results, name).filter(|_| result.is_none());
            let item = match function {
                None if brought.is_some_and(|d| d.kind == DefinitionKind::Function) => {
                    let d = brought.expect("checked above");
                    Item {
                        name: name.clone(),
                        label: d.head.clone(),
                        kind: Kind::Func,
                        detail: format!("{} := {}", d.head, d.value),
                    }
                }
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
                        _ => match brought {
                            Some(d) => format!("{name} = {}", d.value),
                            None => name.clone(),
                        },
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
    // the worksheet's own units (`unit tonf := 9.80665 kN`)
    if let Some(env) = env {
        for (name, _) in env.user_units() {
            let Some(r) = rank(&name) else { continue };
            let detail = results
                .values()
                .filter(|x| x.name.as_deref() == Some(name.as_str()))
                .max_by_key(|x| x.id)
                .and_then(|x| x.text.clone())
                .or_else(|| included(results, &name).map(|d| format!("unit {name} := {}", d.value)))
                .unwrap_or_else(|| format!("unit {name} (this worksheet)"));
            let item = Item {
                label: name.clone(),
                name,
                kind: Kind::Unit,
                detail,
            };
            found.push((pri(Kind::Unit), r, item));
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
    found.into_iter().map(|f| f.2).take(40).collect()
}

/// The definition of `name` that an include brought in.
fn included<'a>(
    results: &'a std::collections::HashMap<u64, engine::RegionResult>,
    name: &str,
) -> Option<&'a engine::include::Definition> {
    results
        .values()
        .flat_map(|r| r.included.iter().flatten())
        .find(|d| d.name == name)
}

/// Space between the region and the list.
const GAP: f32 = 4.0;
/// Space between the list and the detail beside it.
const DETAIL_GAP: f32 = 8.0;

/// Top-left of the suggestion list of `size`, for a caret at `anchor` (the
/// caret's x; the top and bottom of the region typed in), kept inside `area`
/// (the page, between the ribbon and the status bar):
/// 1. under the region, so it never covers what is typed or its error;
/// 2. if it does not fit there, above the region;
/// 3. if it fits neither, on the side with more room.
///
/// In every case it is then moved up or down as far as needed to stay inside
/// `area` (covering part of the region if it must), also when the region has
/// scrolled partly or wholly out of sight. Sideways it starts just left of the
/// caret and moves left to stay inside.
pub(crate) fn popup_pos(anchor: Rect, size: Vec2, area: Rect) -> egui::Pos2 {
    let x = (anchor.min.x - 6.0)
        .min(area.max.x - size.x)
        .max(area.min.x);
    let below = anchor.max.y + GAP;
    let above = anchor.min.y - GAP - size.y;
    let y = if below + size.y <= area.max.y {
        below
    } else if above >= area.min.y {
        above
    } else {
        let room_below = area.max.y - below;
        let room_above = anchor.min.y - GAP - area.min.y;
        if room_below >= room_above {
            below
        } else {
            above
        }
    };
    // never on the ribbon or the status bar
    pos2(x, y.min(area.max.y - size.y).max(area.min.y))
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
        let items = suggestions(&word, after_number, ed.context.as_deref(), &self.results);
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
            self.complete.size = None;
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
        let size = self.complete.size.unwrap_or_else(|| {
            // first frame: rows, the "more" line, margins; the detail beside it
            let rows = self.complete.items.len().min(VISIBLE) as f32;
            let more = if self.complete.items.len() > VISIBLE {
                18.0
            } else {
                0.0
            };
            vec2(510.0, rows * 25.0 + more + 10.0)
        });
        let pos = match self.canvas_rect {
            Some(area) => popup_pos(caret, size, area),
            None => pos2(caret.min.x - 6.0, caret.max.y + GAP),
        };
        let list = egui::Area::new(egui::Id::unique("vnomen-complete"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .interactable(true)
            .show(ctx, |ui| {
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
                            let more = self.complete.items.len().saturating_sub(first + VISIBLE);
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
            });
        // the chosen row's detail, beside the list, in an area of its own: one
        // area around both would also hold the empty corner under the detail,
        // and the page there would stop taking the mouse wheel and clicks. It
        // only shows text, so it takes no input either.
        let list_size = list.response.rect.size();
        let mut detail_size = Vec2::ZERO;
        if let Some(item) = self.complete.items.get(sel) {
            let detail = egui::Area::new(egui::Id::unique("vnomen-complete-detail"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos + vec2(list_size.x + DETAIL_GAP, 0.0))
                .interactable(false)
                .show(ctx, |ui| {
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
                });
            detail_size = detail.response.rect.size();
        }
        self.complete.size = Some(vec2(
            list_size.x + DETAIL_GAP + detail_size.x,
            list_size.y.max(detail_size.y),
        ));
        if let Some(k) = clicked {
            self.insert_completion(k);
            self.focus_next = self.editor.as_ref().map(|e| e.region);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::Worksheet;
    use std::collections::HashMap;

    /// Suggestions for `word` typed below the whole of `script`.
    fn suggest(script: &str, word: &str, after_number: bool) -> Vec<Item> {
        let ws = Worksheet::from_script(script);
        let results: HashMap<u64, engine::RegionResult> =
            ws.recalculate().into_iter().map(|r| (r.id, r)).collect();
        let env = ws.env_before(u64::MAX);
        suggestions(word, after_number, Some(&env), &results)
    }

    fn kinds(items: &[Item]) -> Vec<u8> {
        items
            .iter()
            .map(|i| match i.kind {
                Kind::Var => 0,
                Kind::Func => 1,
                Kind::Unit => 2,
            })
            .collect()
    }

    #[test]
    fn list_stays_off_the_ribbon_and_the_status_bar() {
        // the page between the ribbon (top 185) and the status bar (from 1190)
        let area = Rect::from_min_max(pos2(0.0, 185.0), pos2(1800.0, 1190.0));
        let size = vec2(500.0, 190.0);
        let region = |top: f32, bottom: f32| Rect::from_x_y_ranges(400.0..=400.0, top..=bottom);
        // room below: under the region
        let p = popup_pos(region(300.0, 330.0), size, area);
        assert_eq!(p, pos2(394.0, 334.0));
        // near the status bar: above the region instead
        let p = popup_pos(region(1100.0, 1130.0), size, area);
        assert_eq!(p.y, 1100.0 - GAP - size.y);
        assert!(p.y + size.y <= 1100.0, "does not cover the region");
        // a region filling most of the page: inside the page on the roomier side
        let tall = region(250.0, 1080.0);
        let p = popup_pos(tall, size, area);
        assert!(p.y >= area.min.y && p.y + size.y <= area.max.y, "{p:?}");
        // below has 106 points, above 61: kept below, moved up to fit
        assert_eq!(p.y, area.max.y - size.y);
        let p = popup_pos(region(300.0, 1150.0), size, area);
        assert_eq!(p.y, area.min.y, "above has more room: from the page top");
        // a list taller than the page starts at the page top, never on the ribbon
        let p = popup_pos(region(600.0, 620.0), vec2(500.0, 2000.0), area);
        assert_eq!(p.y, area.min.y);
        // the region scrolled below the visible page: the list at the page's bottom
        let p = popup_pos(region(1300.0, 1340.0), size, area);
        assert_eq!(p.y, area.max.y - size.y);
        // ... or above it, under the ribbon: the list at the page's top
        let p = popup_pos(region(20.0, 60.0), size, area);
        assert_eq!(p.y, area.min.y);
        // near the right edge: moved left to stay inside, never off the left side
        let p = popup_pos(
            Rect::from_x_y_ranges(1700.0..=1700.0, 300.0..=330.0),
            size,
            area,
        );
        assert_eq!(p.x, area.max.x - size.x);
        let p = popup_pos(region(300.0, 330.0), vec2(3000.0, 100.0), area);
        assert_eq!(p.x, area.min.x);
    }

    #[test]
    fn variables_then_functions_then_units() {
        let items = suggest("B := 2 m\nb_w := 3\nBf(x) := x^2", "B", false);
        // variables first, exact case before other case
        assert_eq!(items[0].name, "B");
        assert_eq!(items[0].detail, "B = 2 m");
        assert_eq!(items[1].name, "b_w");
        assert!(items[1].kind == Kind::Var);
        // then functions: the head is the label, the whole definition the detail
        let f = items.iter().find(|i| i.name == "Bf").unwrap();
        assert!(f.kind == Kind::Func);
        assert_eq!(f.label, "Bf(x)");
        assert_eq!(f.detail, "Bf(x) := x^2");
        // kinds never go back: VAR… FUNC… UNIT…
        let k = kinds(&items);
        assert!(k.windows(2).all(|w| w[0] <= w[1]), "{k:?}");
    }

    #[test]
    fn after_a_number_units_come_first() {
        let items = suggest("k_1 := 4", "k", true);
        assert!(items[0].kind == Kind::Unit, "{}", items[0].name);
        let first_var = items.iter().position(|i| i.kind == Kind::Var).unwrap();
        let last_unit = items.iter().rposition(|i| i.kind == Kind::Unit).unwrap();
        assert!(last_unit < first_var);
        // a unit row says what the unit is and what it measures
        let bar = suggest("", "bar", false);
        let bar = bar.iter().find(|i| i.name == "bar").unwrap();
        assert!(bar.kind == Kind::Unit);
        assert!(bar.detail.starts_with("bar: bar"), "{}", bar.detail);
    }

    #[test]
    fn a_name_can_be_a_variable_and_a_unit() {
        // A the variable (an area) and A the ampere are both offered
        let items = suggest("A := 300 mm^2", "A", false);
        let var = items
            .iter()
            .position(|i| i.name == "A" && i.kind == Kind::Var);
        let unit = items
            .iter()
            .position(|i| i.name == "A" && i.kind == Kind::Unit);
        assert!(var.unwrap() < unit.unwrap());
        let detail = &items[var.unwrap()].detail;
        assert!(
            detail.starts_with("A = ") && detail.ends_with("m^2"),
            "{detail}"
        );
        // after a number the ampere is first
        let items = suggest("A := 300 mm^2", "A", true);
        assert!(items[0].name == "A" && items[0].kind == Kind::Unit);
    }

    #[test]
    fn builtins_are_listed_once_and_the_list_is_capped() {
        let items = suggest("", "sin", false);
        assert_eq!(items.iter().filter(|i| i.name == "sin").count(), 1);
        let sin = items.iter().find(|i| i.name == "sin").unwrap();
        assert!(sin.kind == Kind::Func && sin.label.starts_with("sin("));
        assert!(suggest("", "s", false).len() <= 40);
        assert!(suggest("", "qqqq", false).is_empty());
        // no worksheet context: still built-ins and units
        assert!(!suggestions("m", false, None, &HashMap::new()).is_empty());
    }
}
