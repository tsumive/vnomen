//! Sections of the page: coloured lines that group the regions below them.
//! A section can be folded away (the page below moves up to fill the gap) or
//! left out of the calculation. Hover the blank margin left of the page for
//! "Add section"; click a section's triangle to fold it; right-click the
//! margin, the triangle or empty page for the section menu.
//!
//! Folding only changes the view: regions keep their worksheet positions, and
//! [`SectionView`] maps page heights to the heights shown and back.

use crate::VnomenApp;
use crate::canvas::{GRID, snap};
use crate::{icons, menu};
use eframe::egui::{
    self, Color32, CursorIcon, FontId, Id, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2,
};

/// Height a folded section keeps on the page (its line and a note).
pub(crate) const BAND: f32 = 26.0;
/// Section lines sit this far above the first row of their section.
const LINE_ABOVE: f32 = 6.0;
/// Width of the margin column needed for the triangles.
const TWISTIE_ROOM: f32 = 28.0;

/// One colour per section, in turn.
fn palette_color(k: usize) -> Color32 {
    crate::palette::series(k)
}

pub(crate) fn color(i: usize) -> Color32 {
    palette_color(i)
}

#[derive(Clone, Copy)]
struct Span {
    start: f32,
    collapsed: bool,
    /// How much the sections above it moved it up.
    shift: f32,
}

/// Page heights ↔ heights shown, with folded sections taken out.
pub(crate) struct SectionView {
    spans: Vec<Span>,
}

impl SectionView {
    pub(crate) fn new(ws: &engine::Worksheet) -> Self {
        let mut spans = Vec::new();
        let mut shift = 0.0;
        for (i, s) in ws.sections.iter().enumerate() {
            let end = ws.sections.get(i + 1).map_or(f32::INFINITY, |n| n.y);
            spans.push(Span {
                start: s.y,
                collapsed: s.collapsed,
                shift,
            });
            if s.collapsed && end.is_finite() {
                shift += (end - s.y - BAND).max(0.0);
            }
        }
        Self { spans }
    }

    fn span_of(&self, y: f32) -> Option<&Span> {
        self.spans
            .iter()
            .rev()
            .find(|s| s.start <= y)
            .or(self.spans.first())
    }

    /// Where page height `y` is shown, or `None` inside a folded section.
    pub(crate) fn display_y(&self, y: f32) -> Option<f32> {
        match self.span_of(y) {
            None => Some(y),
            Some(s) if s.collapsed => None,
            Some(s) => Some(y - s.shift),
        }
    }

    /// The page height shown at `d`, or `None` on a folded section's band.
    pub(crate) fn page_y(&self, d: f32) -> Option<f32> {
        for s in self.spans.iter().rev() {
            let top = s.start - s.shift;
            if d >= top || std::ptr::eq(s, &self.spans[0]) {
                return (!s.collapsed).then_some(d + s.shift);
            }
        }
        Some(d)
    }

    /// How far a region at page height `y` is drawn above its position.
    pub(crate) fn shift(&self, y: f32) -> f32 {
        self.span_of(y).map_or(0.0, |s| s.shift)
    }

    /// Shown height of section `i`'s top.
    pub(crate) fn top(&self, i: usize) -> f32 {
        let s = &self.spans[i];
        s.start - s.shift
    }
}

enum SectionAction {
    Toggle(usize),
    Exclude(usize, bool),
    Remove(usize),
    Add(f32),
}

impl VnomenApp {
    /// Section lines on the page, and the margin controls: triangles, colour
    /// bars, "Add section" and the right-click menu. Drawn before the regions.
    pub(crate) fn sections_ui(
        &mut self,
        ui: &mut Ui,
        outer: Rect,
        page: Rect,
        origin: Pos2,
        page_resp: &egui::Response,
    ) {
        let z = self.canvas_zoom;
        let view = SectionView::new(&self.ws);
        let painter = ui.painter().clone();
        let gutter =
            Rect::from_min_max(pos2(outer.min.x, page.min.y), pos2(page.min.x, page.max.y));
        let wide_margin = gutter.width() >= TWISTIE_ROOM;
        let screen_y = |d: f32| origin.y + d * z;
        let mut action = None;
        let weak = ui.visuals().weak_text_color();

        let n = self.ws.sections.len();
        // the lines glide with the regions
        let mut tops: Vec<f32> = (0..n).map(|i| view.top(i)).collect();
        let held = ui.input(|i| i.pointer.any_down());
        self.motion.section_lines(ui.ctx(), &mut tops, held);
        if !self.prefs.show_sections {
            // sections hidden: only a note where a folded section keeps things out of sight
            for (i, section) in self.ws.sections.iter().enumerate() {
                if !section.collapsed {
                    continue;
                }
                let line_y = screen_y(tops[i] - LINE_ABOVE);
                let x1 = page.max.x - 6.0;
                let g = painter.layout_no_wrap(
                    "contains hidden item(s)".into(),
                    FontId::proportional(11.0 * z),
                    weak,
                );
                let r = Rect::from_min_size(
                    pos2(
                        x1 - g.size().x,
                        line_y + (BAND * z - g.size().y) / 2.0 - 2.0,
                    ),
                    g.size(),
                );
                let resp = ui.interact(
                    r.expand(2.0),
                    Id::unique(("vnomen-hidden-note", i)),
                    Sense::click(),
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    painter
                        .line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, weak));
                }
                painter.galley(r.min, g, weak);
                if resp
                    .on_hover_text("A folded section is here. Click to show what it holds")
                    .clicked()
                {
                    action = Some(SectionAction::Toggle(i));
                }
            }
        }
        for i in 0..if self.prefs.show_sections { n } else { 0 } {
            let s = self.ws.sections[i].clone();
            let mut c = color(i);
            if s.excluded {
                c = c.gamma_multiply(0.45);
            }
            let line_y = screen_y(tops[i] - LINE_ABOVE);
            let end_y = tops
                .get(i + 1)
                .map_or(page.max.y - 8.0, |b| screen_y(b - LINE_ABOVE));
            // the line across the page (dashed when left out of the calculation)
            let (x0, x1) = (page.min.x + 6.0, page.max.x - 6.0);
            if s.excluded {
                painter.extend(egui::Shape::dashed_line(
                    &[pos2(x0, line_y), pos2(x1, line_y)],
                    Stroke::new(1.4, c),
                    7.0,
                    5.0,
                ));
            } else {
                painter.line_segment([pos2(x0, line_y), pos2(x1, line_y)], Stroke::new(1.4, c));
            }
            // its name, right-aligned above the line
            let mut label = if s.title.is_empty() {
                format!("Section {}", i + 1)
            } else {
                s.title.clone()
            };
            if s.excluded {
                label.push_str("  ·  not calculated");
            }
            // the name is a link that opens the section's menu
            let g = painter.layout_no_wrap(label, FontId::proportional(11.0 * z), c);
            let name_rect =
                Rect::from_min_size(pos2(x1 - g.size().x, line_y - g.size().y - 1.0), g.size());
            let name_resp = ui.interact(
                name_rect.expand(2.0),
                Id::unique(("vnomen-section-name", i)),
                Sense::click(),
            );
            if name_resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                painter.rect_filled(name_rect.expand(2.0), 3, c.gamma_multiply(0.12));
                painter.line_segment(
                    [name_rect.left_bottom(), name_rect.right_bottom()],
                    Stroke::new(1.0, c),
                );
            }
            painter.galley(name_rect.min, g, c);
            let name_resp = name_resp.on_hover_text("Section options");
            // one menu for both buttons (two would share an id and clash)
            let open = if name_resp.clicked() || name_resp.secondary_clicked() {
                Some(egui::SetOpenCommand::Toggle)
            } else {
                None
            };
            egui::Popup::menu(&name_resp)
                .open_memory(open)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| self.section_menu(ui, i, &mut action));
            // folded: a band with what is hidden
            if s.collapsed {
                let hidden = self
                    .ws
                    .regions
                    .iter()
                    .filter(|r| self.ws.section_at(r.y) == Some(i))
                    .count();
                let band =
                    Rect::from_min_max(pos2(x0, line_y + 1.0), pos2(x1, line_y + (BAND - 4.0) * z));
                painter.rect_filled(band, 2, c.gamma_multiply(0.08));
                let text = format!(
                    "{hidden} region{} folded away — click the arrow in the margin to show",
                    if hidden == 1 { "" } else { "s" }
                );
                let g = painter.layout_no_wrap(text, FontId::proportional(11.5 * z), weak);
                painter.galley(pos2(x0 + 8.0, band.center().y - g.size().y / 2.0), g, weak);
            }
            // colour bar down the margin, the length of the section
            let bar = Rect::from_min_max(
                pos2(page.min.x - 6.0, line_y),
                pos2(page.min.x - 3.0, end_y.max(line_y + 4.0)),
            );
            painter.rect_filled(bar, 1, c.gamma_multiply(0.7));
            let bar_resp = ui.interact(
                bar.expand2(vec2(4.0, 0.0)),
                Id::unique(("vnomen-section-bar", i)),
                Sense::click(),
            );
            menu::show_form(&bar_resp, |ui| self.section_menu(ui, i, &mut action));

            // the triangle that folds and unfolds it
            if wide_margin {
                let t = Rect::from_center_size(
                    pos2(page.min.x - 16.0, line_y),
                    egui::Vec2::splat(18.0),
                );
                let resp =
                    ui.interact(t, Id::unique(("vnomen-section-twistie", i)), Sense::click());
                let tc = if resp.hovered() {
                    c.gamma_multiply(1.3)
                } else {
                    c
                };
                if resp.hovered() {
                    painter.rect_filled(t, 4, c.gamma_multiply(0.15));
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                let k = 4.5;
                let m = t.center();
                let pts = if s.collapsed {
                    vec![
                        pos2(m.x - k * 0.6, m.y - k),
                        pos2(m.x + k * 0.9, m.y),
                        pos2(m.x - k * 0.6, m.y + k),
                    ]
                } else {
                    vec![
                        pos2(m.x - k, m.y - k * 0.6),
                        pos2(m.x + k, m.y - k * 0.6),
                        pos2(m.x, m.y + k * 0.9),
                    ]
                };
                painter.add(egui::Shape::convex_polygon(pts, tc, Stroke::NONE));
                let resp = resp.on_hover_text(if s.collapsed {
                    "Show this section"
                } else {
                    "Fold this section away (right-click for more)"
                });
                if resp.clicked() {
                    action = Some(SectionAction::Toggle(i));
                }
                menu::show_form(&resp, |ui| self.section_menu(ui, i, &mut action));
            }
        }

        // right-click on empty page: close up the blank space there
        if page_resp.secondary_clicked()
            && let Some(p) = page_resp.interact_pointer_pos()
        {
            self.blank_at = view.page_y((p.y - origin.y) / z);
            self.blank_x = ((p.x - origin.x) / z).max(0.0);
        }
        menu::show(page_resp, |ui| self.blank_menu(ui));

        // hovering the blank margin: "Add section" at that height
        if wide_margin
            && self.prefs.show_sections
            && let Some(p) = ui
                .input(|i| i.pointer.hover_pos())
                .filter(|p| gutter.contains(*p) && ui.clip_rect().contains(*p))
        {
            let d = snap((p.y - origin.y) / z + LINE_ABOVE);
            let near_line = (0..n).any(|i| (view.top(i) - d).abs() < GRID * 1.5);
            if let Some(y) = view.page_y(d).filter(|y| *y > 0.0 && !near_line) {
                let line_y = screen_y(d - LINE_ABOVE);
                let preview = weak.gamma_multiply(0.7);
                painter.extend(egui::Shape::dashed_line(
                    &[
                        pos2(page.min.x + 6.0, line_y),
                        pos2(page.max.x - 6.0, line_y),
                    ],
                    Stroke::new(1.0, preview),
                    5.0,
                    5.0,
                ));
                let w = 104.0;
                let x = (page.min.x - TWISTIE_ROOM - w).max(ui.clip_rect().min.x + 2.0);
                let r = Rect::from_min_size(pos2(x, line_y - 11.0), vec2(w, 22.0));
                let text = "+ Add Section";
                let b = ui.put(r, egui::Button::new(text).small()).on_hover_text("Split the page here: the part above and the part below become separate sections");
                if b.clicked() {
                    action = Some(SectionAction::Add(y));
                }
            }
        }

        if let Some(a) = action {
            self.apply_section(a);
        }
    }

    /// The blank strip of page around height `y` (no region beside it): from
    /// the bottom of what is above to the top of what is below.
    pub(crate) fn blank_gap(&self, y: f32) -> Option<(f32, f32)> {
        let height = |id: u64| self.region_rects.get(&id).map_or(20.0, |r| r.height());
        let spans: Vec<(f32, f32)> = self
            .ws
            .regions
            .iter()
            .map(|r| (r.y, r.y + height(r.id)))
            .collect();
        if spans.iter().any(|(a, b)| *a <= y && *b >= y) {
            return None;
        }
        let top = spans
            .iter()
            .filter(|s| s.1 < y)
            .map(|s| s.1)
            .fold(0.0, f32::max);
        let bottom = spans
            .iter()
            .filter(|s| s.0 > y)
            .map(|s| s.0)
            .reduce(f32::min)?;
        Some((top, bottom))
    }

    /// Right-click menu of the empty page.
    fn blank_menu(&mut self, ui: &mut Ui) {
        let Some(y) = self.blank_at else {
            ui.weak("Nothing to do here");
            return;
        };
        let n = self.region_clip.as_ref().map_or(0, |c| c.regions.len());
        let label = if n > 1 {
            format!("Paste {n} regions here")
        } else {
            "Paste here".into()
        };
        if menu::item_if(ui, n > 0, icons::PASTE, &label, "")
            .on_hover_text("Paste the copied region(s) at this point; regions in the way move down")
            .clicked()
        {
            self.paste_regions(Some(egui::pos2(self.blank_x, y)));
        }
        menu::separator(ui);
        let gap = self.blank_gap(y);
        let keep = 2.0 * GRID;
        let nothing = |ui: &mut Ui, text| {
            menu::item_if(ui, false, icons::CLOSE_GAP, text, "");
        };
        match gap {
            Some((top, bottom)) if bottom - top > keep + 1.0 => {
                let d = bottom - top - keep;
                let text = format!("Remove blank space here ({d:.0} pt)");
                if menu::item(ui, icons::CLOSE_GAP, &text, "")
                    .on_hover_text("Everything below moves up")
                    .clicked()
                {
                    self.close_gap(top, bottom, d);
                }
            }
            Some(_) => nothing(ui, "No blank space to remove here"),
            None => nothing(ui, "A region is beside this spot"),
        }
        if menu::item(ui, icons::CLOSE_GAP, "Remove all blank space below", "")
            .on_hover_text("Close every gap taller than two grid steps below this point")
            .clicked()
        {
            // the gaps between rows below `y`, closed from the bottom up so the
            // ones above stay where they are
            let height = |id: u64| self.region_rects.get(&id).map_or(20.0, |r| r.height());
            let mut spans: Vec<(f32, f32)> = self
                .ws
                .regions
                .iter()
                .map(|r| (r.y, r.y + height(r.id)))
                .collect();
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut rows: Vec<(f32, f32)> = Vec::new();
            for (t, b) in spans {
                match rows.last_mut() {
                    Some(last) if t <= last.1 => last.1 = last.1.max(b),
                    _ => rows.push((t, b)),
                }
            }
            let mut gaps: Vec<(f32, f32)> = Vec::new();
            let mut above = 0.0f32;
            for (t, b) in rows {
                if t > y && t - above > keep + 1.0 {
                    gaps.push((above.max(y.min(t)), t));
                }
                above = b;
            }
            gaps.retain(|(top, bottom)| bottom - top > keep + 1.0);
            if !gaps.is_empty() {
                self.push_undo(self.ws.clone());
                let total: f32 = gaps.iter().map(|(t, b)| b - t - keep).sum();
                for (top, bottom) in gaps.into_iter().rev() {
                    self.shift_up(top, bottom, bottom - top - keep);
                }
                self.status = format!("Removed {total:.0} pt of blank space");
            }
        }
        if self.ws.sections.len() > 1
            && let Some(i) = self.ws.section_at(y)
        {
            menu::separator(ui);
            menu::submenu(ui, icons::SECTIONS, &format!("Section {}", i + 1), |ui| {
                let mut action = None;
                self.section_menu(ui, i, &mut action);
                if let Some(a) = action {
                    self.apply_section(a);
                }
            });
        }
    }

    /// Move everything below `bottom` up by `d`, closing the blank strip.
    fn close_gap(&mut self, top: f32, bottom: f32, d: f32) {
        self.push_undo(self.ws.clone());
        self.shift_up(top, bottom, d);
        self.status = format!("Removed {d:.0} pt of blank space");
    }

    pub(crate) fn shift_up(&mut self, top: f32, bottom: f32, d: f32) {
        for r in self.ws.regions.iter_mut().filter(|r| r.y >= bottom - 0.5) {
            r.y -= d;
        }
        for s in self.ws.sections.iter_mut().filter(|s| s.y > top) {
            s.y = (s.y - d).max(top + 1.0);
        }
        self.dirty = true;
    }

    /// A new section line at `y`: regions it cuts through move down to start
    /// just under it (into the section below), and everything from their row
    /// down moves with them. Done once, when the line is added.
    fn clear_section_line(&mut self, y: f32) -> usize {
        let height = |id: u64| self.region_rects.get(&id).map_or(20.0, |r| r.height());
        let crossing: Vec<(u64, f32)> = self
            .ws
            .regions
            .iter()
            .filter(|r| r.y < y && r.y + height(r.id) > y)
            .map(|r| (r.id, r.y))
            .collect();
        let Some(top) = crossing.iter().map(|c| c.1).reduce(f32::min) else {
            return 0;
        };
        let d = y - top;
        for r in self.ws.regions.iter_mut().filter(|r| r.y >= top) {
            r.y += d;
        }
        for s in self.ws.sections.iter_mut().filter(|s| s.y > y) {
            s.y += d;
        }
        crossing.len()
    }

    fn section_menu(&mut self, ui: &mut Ui, i: usize, action: &mut Option<SectionAction>) {
        let Some(s) = self.ws.sections.get(i).cloned() else {
            return;
        };
        let name = if s.title.is_empty() {
            format!("Section {}", i + 1)
        } else {
            s.title.clone()
        };
        menu::heading(ui, &name, Some(color(i)));
        let mut title = s.title.clone();
        ui.horizontal(|ui| {
            ui.add_space(menu::COLUMN);
            ui.label("Title");
            let field = ui.add(
                egui::TextEdit::singleline(&mut title)
                    .desired_width(150.0)
                    .hint_text(format!("Section {}", i + 1)),
            );
            if field.gained_focus() {
                self.renaming = false;
            }
            if field.changed() {
                // one undo step for the whole new name
                if !std::mem::replace(&mut self.renaming, true) {
                    self.push_undo(self.ws.clone());
                }
                self.ws.sections[i].title = title.clone();
                self.dirty = true;
            }
            if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                ui.close();
            }
        });
        menu::separator(ui);
        if menu::check(ui, !s.excluded, "Include in calculation").clicked() {
            *action = Some(SectionAction::Exclude(i, !s.excluded));
        }
        let (icon, text) = if s.collapsed {
            (icons::UNFOLD, "Show section")
        } else {
            (icons::FOLD, "Fold section away")
        };
        if menu::item(ui, icon, text, "").clicked() {
            *action = Some(SectionAction::Toggle(i));
        }
        menu::separator(ui);
        let remove = if i == 0 || self.ws.sections.len() <= 2 {
            "Remove all section lines"
        } else {
            "Remove this section line"
        };
        if menu::item(ui, icons::SECTION_REMOVE, remove, "")
            .on_hover_text("The regions stay; they join the section above")
            .clicked()
        {
            *action = Some(SectionAction::Remove(i));
        }
    }

    fn apply_section(&mut self, a: SectionAction) {
        let before = self.ws.clone();
        match a {
            SectionAction::Toggle(i) => {
                let Some(s) = self.ws.sections.get_mut(i) else {
                    return;
                };
                s.collapsed = !s.collapsed;
                let folded = s.collapsed;
                // stop editing a region that is folded away
                if folded
                    && self
                        .editing
                        .and_then(|id| self.ws.regions.iter().find(|r| r.id == id))
                        .is_some_and(|r| self.ws.section_at(r.y) == Some(i))
                {
                    self.stop_editing();
                }
                let hidden: Vec<u64> = self
                    .ws
                    .regions
                    .iter()
                    .filter(|r| self.ws.section_at(r.y) == Some(i))
                    .map(|r| r.id)
                    .collect();
                if folded {
                    self.group.retain(|id| !hidden.contains(id));
                    if self.selected.is_some_and(|id| hidden.contains(&id)) {
                        self.selected = None;
                    }
                }
                self.status = format!(
                    "Section {} {}",
                    i + 1,
                    if folded { "folded away" } else { "shown" }
                );
            }
            SectionAction::Exclude(i, ex) => {
                let Some(s) = self.ws.sections.get_mut(i) else {
                    return;
                };
                s.excluded = ex;
                self.dirty = true;
                self.status = format!(
                    "Section {} {} the calculation",
                    i + 1,
                    if ex { "left out of" } else { "included in" }
                );
            }
            SectionAction::Remove(i) => {
                self.ws.remove_section(i);
                self.dirty = true;
            }
            SectionAction::Add(y) => {
                if let Some(i) = self.ws.add_section(y) {
                    let moved = self.clear_section_line(y);
                    self.status = if moved > 0 {
                        format!(
                            "Added section {} — {moved} region{} across the line moved below it",
                            i + 1,
                            if moved == 1 { "" } else { "s" }
                        )
                    } else {
                        format!(
                            "Added section {} — click its ▾ to fold it, right-click for options",
                            i + 1
                        )
                    };
                    self.dirty |= moved > 0;
                }
            }
        }
        self.push_undo(before);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::{Section, Worksheet};

    #[test]
    fn folded_sections_move_the_rest_up() {
        let mut ws = Worksheet::new();
        ws.sections = vec![
            Section::default(),
            Section {
                y: 100.0,
                collapsed: true,
                ..Default::default()
            },
            Section {
                y: 400.0,
                ..Default::default()
            },
        ];
        let v = SectionView::new(&ws);
        assert_eq!(v.display_y(50.0), Some(50.0));
        assert_eq!(v.display_y(200.0), None, "inside the folded section");
        // 300 points folded into a band of BAND
        assert_eq!(v.display_y(400.0), Some(100.0 + BAND));
        assert_eq!(v.display_y(500.0), Some(200.0 + BAND));
        assert_eq!(v.page_y(200.0 + BAND), Some(500.0));
        assert_eq!(v.page_y(110.0), None, "on the folded band");
        assert_eq!(v.page_y(20.0), Some(20.0));
        // no sections: nothing moves
        let v = SectionView::new(&Worksheet::new());
        assert_eq!(
            (v.display_y(70.0), v.page_y(70.0)),
            (Some(70.0), Some(70.0))
        );
    }
}
