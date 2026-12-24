//! The worksheet page: an A4-like sheet with a dot grid where regions sit at
//! free positions. Click empty space to start a math region there,
//! click a region to edit it, drag a region to move it, Enter starts a new
//! region below. Regions show as 2-D math when not being edited.

use crate::VnomenApp;
use crate::editor::{self, Cursor, Editor};
use crate::math_render::{BASE_SIZE, CaretSpot, MathBox, MathLayout, ResultView};
use crate::sections::SectionView;
use crate::{icons, menu};
use eframe::egui::{
    self, Color32, CursorIcon, Event, FontId, Id, Key, Pos2, Rect, Sense, Stroke, StrokeKind, Ui,
    Vec2, pos2, vec2,
};
use eframe::emath::TSTransform;
use engine::{RegionKind, ResultKind};
use std::collections::HashMap;

pub const PAGE_WIDTH: f32 = 794.0; // A4 at 96 dpi
const PAGE_MIN_HEIGHT: f32 = 1123.0;
pub(crate) const PAGE_MARGIN: f32 = 40.0;
/// Width inside the page margins (page points).
pub(crate) const CONTENT_WIDTH: f32 = PAGE_WIDTH - 2.0 * PAGE_MARGIN;
/// Regions snap to this grid when placed or moved.
pub const GRID: f32 = 10.0;
const DOT_SPACING: f32 = 20.0;
const PAD: f32 = 4.0;
pub(crate) const TEXT_FONT: f32 = 15.0;
/// Vertical room needed for a new one-line region.
const NEW_REGION_HEIGHT: f32 = 30.0;

pub(crate) fn snap(v: f32) -> f32 {
    (v / GRID).round() * GRID
}

pub(crate) fn is_blank(kind: &RegionKind) -> bool {
    match kind {
        RegionKind::Math { source } => source.trim().is_empty(),
        RegionKind::Text { text, .. } => text.trim().is_empty(),
        RegionKind::Plot(_) | RegionKind::Image(_) | RegionKind::Table(_) => false,
    }
}

/// Do the regions differ, apart from empty ones (about to be typed in)?
pub(crate) fn regions_differ(a: &engine::Worksheet, b: &engine::Worksheet) -> bool {
    fn filled(ws: &engine::Worksheet) -> impl Iterator<Item = &engine::Region> {
        ws.regions.iter().filter(|r| !is_blank(&r.kind))
    }
    filled(a).ne(filled(b))
}

/// A Ctrl + wheel zoom on its way: the zoom aimed at, the zoom drawn now, and
/// the screen point that stays still.
#[derive(Clone, Copy)]
pub(crate) struct ZoomAnim {
    pub target: f32,
    pub shown: f32,
    pub anchor: Pos2,
}

impl VnomenApp {
    /// Id of a region's widget; another one while the page is drawn for printing.
    pub(crate) fn wid(&self, name: &'static str, id: u64) -> Id {
        Id::unique((name, id, self.printing))
    }

    pub(crate) fn page_ui(&mut self, ui: &mut Ui) {
        // another worksheet, or back from the File window
        ui.multiply_opacity(crate::motion::appear(
            ui.ctx(),
            "page",
            self.motion.sheet,
            crate::motion::CANVAS_FADE,
        ));
        let dark = ui.visuals().dark_mode;
        let page_fill = if dark {
            Color32::from_gray(30)
        } else {
            Color32::WHITE
        };
        // page coordinates (points at 100 %) × z = screen points
        let content_bottom = self
            .region_rects
            .values()
            .map(|r| r.max.y)
            .fold(0.0, f32::max);

        // egui smooths a fast wheel spin over several frames and keys it on the
        // latest event's modifiers: if Ctrl is let go (or one more notch comes
        // without it) the zoom still queued turns into a scroll. So for a moment
        // after any Ctrl + wheel the page takes no wheel scrolling at all.
        self.axis_lock = ui.input(|i| i.modifiers.shift);
        let now = ui.input(|i| i.time);
        if ui.input(|i| {
            i.raw.events.iter().any(
                |e| matches!(e, egui::Event::MouseWheel { modifiers, .. } if modifiers.command),
            )
        }) {
            self.last_zoom_wheel = now;
        }
        if now - self.last_zoom_wheel < 0.5 {
            ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
            ui.ctx().request_repaint();
        }

        self.grow_page(ui.input(|i| i.pointer.any_down()));
        let (visual, land) = self.zoom_step(ui.ctx(), content_bottom);
        let z = self.canvas_zoom;
        let geom = self.geom();
        let page_h = geom.height(content_bottom, PAGE_MIN_HEIGHT) * z;
        let page_w = geom.width * z;
        let dot_spacing = DOT_SPACING * z;
        let mut area = egui::ScrollArea::both().auto_shrink(false);
        if let Some(o) = land {
            area = area
                .vertical_scroll_offset(o.y)
                .horizontal_scroll_offset(o.x);
        }
        // wait until the regions are laid out, so the page has its full height
        let to = self.scroll_to.take_if(|_| !self.region_rects.is_empty());
        if let Some(y) = self.motion.scroll(ui.ctx(), self.scroll_offset.y, to) {
            area = area.vertical_scroll_offset(y);
        }
        // never past the end: the view would drift back from there for a moment
        let (_, all_w) = crate::beyond::across(self.view_width, geom.normal_width() * z, page_w);
        let furthest = (vec2(all_w, page_h + 48.0) - self.viewport.size()).max(Vec2::ZERO);
        if let Some(x) = self.scroll_to_x.take_if(|_| self.viewport.is_positive()) {
            area = area.horizontal_scroll_offset(x.min(furthest.x));
        }
        let edge = self.edge_scroll(ui.ctx());
        let before = self.scroll_offset;
        if edge != Vec2::ZERO {
            let to = (before + edge).clamp(Vec2::ZERO, furthest.max(before));
            area = area
                .horizontal_scroll_offset(to.x)
                .vertical_scroll_offset(to.y);
            ui.ctx().request_repaint();
        }
        let out = area.show(ui, |ui| {
            if visual.is_none() {
                self.viewport = ui.clip_rect();
                self.view_width = ui.available_width();
            }
            match visual {
                // zoom animation: lay out once at the old zoom and scale the drawing
                // (no new text layout or glyphs per frame); crisp again at the end
                Some(t) => {
                    let viewport = ui.clip_rect();
                    ui.with_visual_transform(t, |ui| {
                        ui.set_clip_rect(t.inverse().mul_rect(viewport));
                        self.page_contents(ui, page_w, page_h, dot_spacing, page_fill, dark);
                    });
                }
                None => self.page_contents(ui, page_w, page_h, dot_spacing, page_fill, dark),
            }
        });
        self.scroll_offset = out.state.clamped_offset();
        // dragged regions stay under the mouse while the page goes by
        if edge != Vec2::ZERO && !self.moving.is_empty() {
            self.move_by((self.scroll_offset - before) / z);
        }
    }

    fn page_contents(
        &mut self,
        ui: &mut Ui,
        page_w: f32,
        page_h: f32,
        dot_spacing: f32,
        page_fill: Color32,
        dark: bool,
    ) {
        let z = self.canvas_zoom;
        {
            let normal_w = self.geom().normal_width() * z;
            let (side, all_w) = crate::beyond::across(ui.available_width(), normal_w, page_w);
            self.page_wider_than_view = page_w + 32.0 > ui.available_width();
            let (outer, _) = ui.allocate_exact_size(vec2(all_w, page_h + 48.0), Sense::hover());
            let page = Rect::from_min_size(outer.min + vec2(side, 24.0), vec2(page_w, page_h));
            self.page_min = page.min;

            let painter = ui.painter().clone();
            let shadow = Color32::from_black_alpha(if dark { 90 } else { 30 });
            painter.rect_filled(page.translate(vec2(0.0, 3.0)).expand(1.5), 3, shadow);
            let border = ui.visuals().widgets.noninteractive.bg_stroke.color;
            painter.rect(
                page,
                2,
                page_fill,
                Stroke::new(1.0, border),
                StrokeKind::Outside,
            );
            let geom = self.geom();

            // Dot grid, only where visible.
            let dot = if dark {
                Color32::from_gray(62)
            } else {
                Color32::from_gray(212)
            };
            let visible = ui.clip_rect().intersect(page.shrink(4.0));
            if visible.is_positive() && self.prefs.grid {
                // thin the grid out when the dots would crowd together
                let step = if dot_spacing < 7.0 {
                    dot_spacing * 2.0
                } else {
                    dot_spacing
                };
                let first = |lo: f32, start: f32| start + ((lo - start) / step).ceil() * step;
                let mut mesh = egui::Mesh::default();
                let dot_size = Vec2::splat(1.7);
                let mut y = first(visible.min.y, page.min.y);
                while y <= visible.max.y {
                    let mut x = first(visible.min.x, page.min.x);
                    while x <= visible.max.x {
                        mesh.add_colored_rect(Rect::from_center_size(pos2(x, y), dot_size), dot);
                        x += step;
                    }
                    y += step;
                }
                painter.add(mesh);
            }
            self.paint_sheets(&painter, page, page_fill, ui.visuals().panel_fill, dark);
            // where the normal page ends: what is right of it does not fit on paper
            let mut normal = page;
            normal.max.x = page.min.x + normal_w;
            if page_w > normal_w {
                let line = [normal.right_top(), normal.right_bottom()];
                let line = line.map(|p| pos2(p.x, p.y.clamp(visible.min.y, visible.max.y)));
                painter.extend(egui::Shape::dashed_line(
                    &line,
                    Stroke::new(1.0, border),
                    6.0,
                    5.0,
                ));
            }

            // The page itself is clickable; regions drawn later sit on top of it.
            let page_resp = ui.interact(page, Id::unique("vnomen-page"), Sense::click_and_drag());
            if page_resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            }
            let origin = page.min + vec2(geom.margin_left, geom.margin_top) * z;
            self.plot_wheel = false;
            let view = SectionView::new(&self.ws);
            self.picture_input(ui.ctx(), |p| {
                let rel = (p - origin) / z;
                pos2(rel.x, view.page_y(rel.y).unwrap_or(rel.y))
            });
            self.region_clipboard_input(ui.ctx());
            self.enter_again(ui);
            self.sections_ui(ui, outer, normal, origin, &page_resp);
            self.regions_ui(ui, origin);
            self.fit_to_pages();
            self.selection_box_ui(ui, &page_resp, origin);

            // Ctrl + wheel (or pinch) zooms the page, unless a selected plot used it
            // (the screen viewport: during the animation this ui's clip rect is scaled)
            let view = if self.viewport.is_positive() {
                self.viewport
            } else {
                ui.clip_rect()
            };
            let pinch = ui.input(|i| i.zoom_delta());
            if (pinch - 1.0).abs() > 1e-4
                && !self.plot_wheel
                && self.dialog.is_none()
                && let Some(p) = ui
                    .input(|i| i.pointer.hover_pos())
                    .filter(|p| view.contains(*p))
            {
                let from = self.zoom_anim.map_or(self.canvas_zoom, |a| a.target);
                let target = (from * pinch).clamp(crate::ZOOM_MIN, crate::ZOOM_MAX);
                match &mut self.zoom_anim {
                    Some(a) => a.target = target,
                    None => {
                        self.zoom_anim = Some(ZoomAnim {
                            target,
                            shown: self.canvas_zoom,
                            anchor: p,
                        })
                    }
                }
                ui.ctx().request_repaint();
            }

            // a Shift + click that misses a region keeps the selection
            let missed = ui.input(|i| i.modifiers.shift) && !self.selection().is_empty();
            if page_resp.clicked()
                && !missed
                && let Some(p) = page_resp.interact_pointer_pos()
            {
                self.group.clear();
                let rel = (p - origin) / z;
                self.stop_editing();
                self.prune_empty(None);
                // a click on a folded section's band adds nothing
                if let Some(y) = SectionView::new(&self.ws).page_y(snap(rel.y)) {
                    self.new_region_at(snap(rel.x).max(0.0), y.max(0.0), false);
                }
            }
        }
    }

    /// One frame of the Ctrl + wheel zoom. While it eases towards the target
    /// (about 60 ms) the page keeps its layout and is drawn scaled about the
    /// mouse: returns that transform. On the last frame the page is laid out at
    /// the new zoom (sharp text) and returns how far to scroll so the point
    /// under the mouse stays still.
    fn zoom_step(
        &mut self,
        ctx: &egui::Context,
        content_bottom: f32,
    ) -> (Option<TSTransform>, Option<Vec2>) {
        let Some(a) = self.zoom_anim.as_mut() else {
            return (None, None);
        };
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        a.shown = if (a.target - a.shown).abs() < 0.003 || !crate::motion::on() {
            a.target
        } else {
            a.shown + (a.target - a.shown) * (1.0 - (-dt * crate::motion::FOLLOW).exp())
        };
        let z = self.canvas_zoom;
        let ZoomAnim {
            target,
            shown,
            anchor,
        } = *a;
        // Where the page will be once laid out at the target zoom: the point under
        // the mouse stays put, except where the layout decides (a page narrower
        // than the window is centred; scrolling stops at the edges).
        let f = target / z;
        let view = self.viewport;
        let geom = self.geom();
        let (page_w, page_h) = (
            geom.width * target,
            geom.height(content_bottom, PAGE_MIN_HEIGHT) * target,
        );
        let normal_w = geom.normal_width() * target;
        let (side, all_w) = crate::beyond::across(self.view_width, normal_w, page_w);
        let content = vec2(all_w, page_h + 48.0);
        let max_off = (content - view.size()).max(Vec2::ZERO);
        let want = self.scroll_offset + (anchor - self.page_min) * (f - 1.0);
        let off = vec2(want.x.clamp(0.0, max_off.x), want.y.clamp(0.0, max_off.y));
        let landed = view.min - off + vec2(side, 24.0); // final page corner on screen
        if shown == target {
            self.zoom_anim = None;
            self.canvas_zoom = target;
            self.prefs.canvas_zoom = target;
            self.prefs_changed = true;
            return (None, Some(off));
        }
        ctx.request_repaint();
        // scale about the one point that carries the page corner to where it lands
        let s = shown / z;
        let fixed = if (1.0 - f).abs() > 1e-4 {
            (landed.to_vec2() - self.page_min.to_vec2() * f) / (1.0 - f)
        } else {
            anchor.to_vec2()
        };
        (Some(TSTransform::new(fixed * (1.0 - s), s)), None)
    }

    pub(crate) fn regions_ui(&mut self, ui: &mut Ui, origin: Pos2) {
        let painter = ui.painter().clone();
        let layout = MathLayout::new(&painter);
        // Strong color so math stays crisp and readable in dark mode too.
        let text_color = ui.visuals().strong_text_color();
        let weak = ui.visuals().weak_text_color();
        let err_color = ui.visuals().error_fg_color;
        let enter_from: Option<u64> = None;
        let mut rects: HashMap<u64, Rect> = HashMap::new();
        let found: std::collections::HashSet<u64> = self.search_matches().into_iter().collect();
        let z = self.canvas_zoom;
        // screen rect → page rect (100 %, relative to the margin corner)
        let to_page = |r: Rect| {
            Rect::from_min_max(
                ((r.min - origin) / z).to_pos2(),
                ((r.max - origin) / z).to_pos2(),
            )
        };
        let pad = PAD * z;
        let make_room = self.strip_room();
        let view = SectionView::new(&self.ws);
        // Alt + drag copies: the originals stay visible, faded, where they were
        // where each original was, on screen (fixed: the dragged ones move on)
        let ghosts: HashMap<u64, Pos2> = if ui.input(|i| i.modifiers.alt) && !self.moving.is_empty()
        {
            let before = self.drag_snapshot.as_ref();
            self.moving
                .iter()
                .filter_map(|id| {
                    let was = before?.regions.iter().find(|r| r.id == *id)?;
                    Some((*id, origin + vec2(was.x, view.display_y(was.y)?) * z))
                })
                .collect()
        } else {
            HashMap::new()
        };

        // unit names hidden by variables defined so far (they are no longer units)
        let mut hidden_units: std::collections::HashSet<String> = Default::default();
        // units the worksheet defined so far (`unit tonf := 9.80665 kN`)
        let mut user_units: std::collections::HashSet<String> = Default::default();
        let index: HashMap<u64, usize> = self
            .ws
            .regions
            .iter()
            .enumerate()
            .map(|(i, r)| (r.id, i))
            .collect();
        // regions off screen are not drawn: they keep last frame's box (moved
        // to where they are now), unless something asks to lay out everything
        let full = std::mem::take(&mut self.relayout) || self.printing;
        let shown_area = ui.clip_rect().expand(200.0);
        // drawing the PDF: what to do with errors and overlaps
        let (pdf_errors, pdf_overlaps) = if self.printing {
            (self.print.settings.errors, self.print.settings.overlaps)
        } else {
            (crate::print::Flagged::Show, crate::print::Flagged::Show)
        };
        let overlapping_before = self.overlapping.clone();
        // what moves: drawn off its place until it gets there (see motion.rs)
        let moves = !self.printing;
        let (layer, opacity) = (ui.layer_id(), ui.opacity());
        let mouse_down = ui.input(|i| i.pointer.any_down());
        let shapes = |ui: &Ui| {
            ui.ctx()
                .graphics(|g| g.get(layer).map_or(0, |l| l.next_idx().0))
        };
        let mut drawing: Option<(u64, usize)> = None;
        if moves {
            self.motion.begin_regions(ui.ctx(), layer, self.page_min);
        }
        let page_painter = painter.clone();
        for id in self.ws.evaluation_order() {
            layout.set_hidden_units(&hidden_units);
            layout.set_user_units(&user_units);
            if let Some(r) = self.results.get(&id)
                && let Some(name) = &r.name
                && r.text.as_deref().is_some_and(|t| t.starts_with("unit "))
            {
                user_units.insert(name.clone());
            }
            if let Some(name) = self
                .results
                .get(&id)
                .and_then(|r| r.name.as_ref())
                .filter(|n| engine::is_unit(n))
            {
                hidden_units.insert(name.clone());
            }
            // the same for what an include brought in
            let brought = self.results.get(&id).and_then(|r| r.included.as_ref());
            for d in brought.into_iter().flatten() {
                use engine::include::DefinitionKind as K;
                match d.kind {
                    K::Unit => user_units.insert(d.name.clone()),
                    K::Variable if engine::is_unit(&d.name) => hidden_units.insert(d.name.clone()),
                    _ => false,
                };
            }
            // the index can go stale mid-frame (starting an edit removes an empty region)
            let Some(region) = index
                .get(&id)
                .and_then(|i| self.ws.regions.get(*i))
                .filter(|r| r.id == id)
                .or_else(|| self.ws.regions.iter().find(|r| r.id == id))
                .cloned()
            else {
                continue;
            };
            // regions under a plot being edited move down to make room for its strip
            // folded sections: hidden, and the page below moves up
            let Some(shown_y) = view.display_y(region.y) else {
                continue;
            };
            let is_error = self
                .results
                .get(&id)
                .is_some_and(|r| r.kind == ResultKind::Error);
            // drawing the PDF: an empty region (also one being typed in) is nothing
            if (self.printing && is_blank(&region.kind))
                || (pdf_errors == crate::print::Flagged::LeaveOut && is_error)
                || (pdf_overlaps == crate::print::Flagged::LeaveOut
                    && overlapping_before.contains(&id))
            {
                continue;
            }
            let excluded = self.ws.is_excluded(region.y);
            let room = make_room(region.x, region.y, self.region_rects.get(&id));
            let place = vec2(region.x, shown_y + room);
            let (off, alpha) = if moves {
                let held = mouse_down || self.editing == Some(id) || self.moving.contains(&id);
                self.motion.region(ui.ctx(), id, place, held)
            } else {
                (Vec2::ZERO, 1.0)
            };
            let top_left = origin + (place + off) * z;
            // its box is where it belongs, wherever it is drawn
            let to_page = |r: Rect| to_page(r).translate(-off);
            if let Some((last, from)) = drawing.take() {
                self.motion.region_drawn(last, from, shapes(ui));
            }
            if !full
                && let Some(last) = self.region_rects.get(&id)
                && self.editing != Some(id)
                && self.text_editor.as_ref().is_none_or(|e| e.region != id)
                && !self.is_selected(id)
                && !self.moving.contains(&id)
                && !ghosts.contains_key(&id)
                && self.flash.is_none_or(|f| f.0 != id)
            {
                let page_at = pos2(region.x, shown_y + room);
                let screen = Rect::from_min_size(top_left, last.size() * z);
                if !screen.intersects(shown_area) {
                    rects.insert(id, Rect::from_min_size(page_at, last.size()));
                    continue;
                }
            }
            if moves {
                drawing = Some((id, shapes(ui)));
            }
            ui.set_opacity(opacity * alpha);
            let painter = {
                let mut p = page_painter.clone();
                p.multiply_opacity(alpha);
                p
            };
            let mark = if moves && self.editing != Some(id) {
                self.motion.mark(ui.ctx(), id)
            } else {
                None
            };
            let result = self.results.get(&id).cloned();
            let error_msg = result
                .as_ref()
                .filter(|r| {
                    r.kind == ResultKind::Error && pdf_errors == crate::print::Flagged::Show
                })
                .and_then(|r| r.error.as_ref())
                .map(|e| format!("⚠ {}", e.message));
            let warning_msg = result
                .as_ref()
                .filter(|r| r.kind != ResultKind::Error)
                .and_then(|r| r.warning.as_ref())
                .map(|w| format!("⚠ {w}"));
            let assign_note = self
                .editor
                .as_ref()
                .is_some_and(|e| e.region == id && e.assign_note());

            if let RegionKind::Plot(spec) = &region.kind {
                let rect = self.plot_region_ui(ui, id, top_left, spec, result.as_ref());
                if let Some(at) = ghosts.get(&id) {
                    let g = rect.translate(*at - top_left);
                    painter.rect_filled(g, 3, weak.gamma_multiply(0.12));
                    let pts = [
                        g.left_top(),
                        g.right_top(),
                        g.right_bottom(),
                        g.left_bottom(),
                        g.left_top(),
                    ];
                    painter.extend(egui::Shape::dashed_line(
                        &pts,
                        Stroke::new(1.0, weak),
                        5.0,
                        4.0,
                    ));
                }
                rects.insert(id, to_page(rect));
                continue;
            }

            if matches!(region.kind, RegionKind::Image(_) | RegionKind::Table(_)) {
                let rect = match &region.kind {
                    RegionKind::Image(pic) => self.picture_region_ui(ui, id, top_left, pic),
                    RegionKind::Table(t) => {
                        let rect =
                            self.table_region_ui(ui, id, top_left, t, result.as_ref(), &layout);
                        if let Some(m) = mark {
                            crate::motion::paint_mark(&painter, rect, m);
                        }
                        if found.contains(&id) {
                            painter.rect_stroke(
                                rect.expand(2.0),
                                3,
                                Stroke::new(2.0, crate::palette::search_match()),
                                StrokeKind::Outside,
                            );
                        }
                        rect
                    }
                    _ => continue,
                };
                if let Some(at) = ghosts.get(&id) {
                    let g = rect.translate(*at - top_left);
                    painter.rect_filled(g, 3, weak.gamma_multiply(0.12));
                    let pts = [
                        g.left_top(),
                        g.right_top(),
                        g.right_bottom(),
                        g.left_bottom(),
                        g.left_top(),
                    ];
                    painter.extend(egui::Shape::dashed_line(
                        &pts,
                        Stroke::new(1.0, weak),
                        5.0,
                        4.0,
                    ));
                }
                rects.insert(id, to_page(rect));
                continue;
            }

            if matches!(region.kind, RegionKind::Text { .. }) {
                let rect = self.text_region_ui(
                    ui,
                    id,
                    top_left,
                    origin,
                    ghosts.get(&id).copied(),
                    excluded,
                );
                // it may have been math until now, with the size of that
                self.bare_sizes.remove(&id);
                rects.insert(id, to_page(rect));
                continue;
            }

            // ── Math (display or structured editing) and text display ──
            let editing_math = self.editor.as_ref().is_some_and(|e| e.region == id);
            let mut keys = Vec::new();
            let (mbox, color): (MathBox, Color32) = match &region.kind {
                RegionKind::Math { source } => {
                    let row = match &self.editor {
                        Some(e) if e.region == id => e.row.clone(),
                        _ => editor::from_text(source),
                    };
                    let symbolic = result
                        .as_ref()
                        .and_then(|r| r.symbolic.as_deref())
                        .and_then(|s| engine::parse_expression(s).ok());
                    let shown = result
                        .as_ref()
                        .filter(|r| r.kind == ResultKind::Eval)
                        .and_then(|r| {
                            r.display.as_deref().map(|display| ResultView {
                                symbolic: None,
                                display,
                                cells: r.cells.as_deref(),
                                unit: r.unit.as_deref(),
                                check: r.check,
                            })
                        });
                    let shown = shown.or(symbolic.as_ref().map(|e| ResultView {
                        symbolic: Some(e),
                        display: "",
                        cells: None,
                        unit: None,
                        check: None,
                    }));
                    // Formula – Substitution – Answer (not while it is being edited)
                    let fsa = result
                        .as_ref()
                        .filter(|_| region.fsa && !editing_math)
                        .filter(|r| matches!(r.kind, ResultKind::Define | ResultKind::Eval))
                        .and_then(|r| {
                            let subst = engine::parse_expression(r.substituted.as_deref()?).ok()?;
                            let answer = ResultView {
                                symbolic: None,
                                display: r.display.as_deref()?,
                                cells: r.cells.as_deref(),
                                unit: r.unit.as_deref(),
                                check: r.check,
                            };
                            Some(layout.fsa(&row, &subst, answer, BASE_SIZE * z, &mut keys))
                        });
                    let b = match fsa {
                        Some(b) => b,
                        None => {
                            layout.pending.set(editing_math);
                            let mut b = layout.region(&row, shown, BASE_SIZE * z, &mut keys);
                            layout.pending.set(false);
                            let brought = result.as_ref().filter(|_| !editing_math);
                            if let Some(d) = brought.and_then(|r| r.included.as_deref()) {
                                // what an include brought in, small beside it
                                let text = format!("   {}", engine::include::counted(d));
                                b.append(
                                    layout.colored_text(&text, BASE_SIZE * 0.72 * z, weak),
                                    0.0,
                                );
                            }
                            b
                        }
                    };
                    let ok = editing_math || engine::parses(source);
                    (b, if ok { text_color } else { err_color })
                }
                RegionKind::Text { text, .. } => {
                    (layout.plain_text(text, TEXT_FONT * z), text_color)
                }
                RegionKind::Plot(_) | RegionKind::Image(_) | RegionKind::Table(_) => continue,
            };
            let content = mbox.size().max(vec2(24.0, 20.0) * z);
            let mut rect = Rect::from_min_size(top_left, content + Vec2::splat(2.0 * pad));
            if !self.printing {
                self.bare_sizes.insert(id, rect.size() / z);
            }
            let has_error = error_msg.is_some();
            // lines under the region: an error, a warning, the "= became :=" note
            let warn_color = ui.visuals().warn_fg_color;
            let mut notes = Vec::new();
            for (msg, color) in [
                (error_msg, err_color),
                (warning_msg, warn_color),
                (
                    assign_note.then(|| {
                        "“=” was typed as “:=” (define) — press = again for a plain “=”".to_string()
                    }),
                    weak,
                ),
                (
                    (self.enter_ready == Some(id))
                        .then(|| "Press Enter again to add a new region below".to_string()),
                    crate::palette::accent(),
                ),
            ] {
                if let Some(m) = msg {
                    let g = painter.layout_no_wrap(m, FontId::proportional(12.0 * z), color);
                    rect.max.x = rect.max.x.max(rect.min.x + g.size().x + 2.0 * pad);
                    notes.push((rect.max.y, g, color));
                    rect.max.y += notes.last().map_or(0.0, |n| n.1.size().y) + 2.0;
                }
            }
            let base = top_left + vec2(pad, pad + mbox.ascent);
            if let (RegionKind::Math { source }, false) = (&region.kind, self.printing) {
                let row = match &self.editor {
                    Some(e) if e.region == id => e.row.clone(),
                    _ => editor::from_text(source),
                };
                match crate::math_render::equal_at(&row, &mbox, &keys) {
                    Some(x) => self.equals.insert(id, (pad + x) / z),
                    None => self.equals.remove(&id),
                };
            }

            let resp = ui.interact(rect, self.wid("vnomen-hit", id), Sense::click_and_drag());
            if editing_math {
                painter.rect_stroke(
                    rect.expand(1.0),
                    3,
                    Stroke::new(1.5, crate::palette::accent()),
                    StrokeKind::Outside,
                );
            } else if self.is_selected(id) {
                painter.rect_stroke(
                    rect,
                    2,
                    Stroke::new(1.2, crate::palette::accent()),
                    StrokeKind::Inside,
                );
                if self.group.contains(&id) {
                    painter.rect_filled(rect, 2, crate::palette::accent().gamma_multiply(0.07));
                }
            } else if resp.hovered() {
                painter.rect_stroke(
                    rect,
                    2,
                    Stroke::new(1.0, weak.gamma_multiply(0.5)),
                    StrokeKind::Inside,
                );
            }
            if found.contains(&id) {
                painter.rect_stroke(
                    rect.expand(2.0),
                    3,
                    Stroke::new(2.0, crate::palette::search_match()),
                    StrokeKind::Outside,
                );
            }
            if let Some((fid, t0)) = self.flash
                && fid == id
            {
                if let Some(a) = crate::motion::pulse(ui.ctx(), t0) {
                    painter.rect_stroke(
                        rect.expand(3.0 + 4.0 * a),
                        4,
                        Stroke::new(2.5, err_color.gamma_multiply(a)),
                        StrokeKind::Outside,
                    );
                } else {
                    self.flash = None;
                }
            }
            if let Some(m) = mark {
                crate::motion::paint_mark(&painter, rect, m);
            }
            if has_error {
                painter.line_segment(
                    [
                        pos2(rect.min.x, rect.min.y + 2.0),
                        pos2(rect.min.x, rect.max.y - 2.0),
                    ],
                    Stroke::new(2.0, err_color),
                );
            }
            if let Some(at) = ghosts.get(&id) {
                // the original stays put while its copy moves
                let d = *at - top_left;
                mbox.paint(&painter, base + d, color.gamma_multiply(0.4));
                let g = rect.translate(d);
                let pts = [
                    g.left_top(),
                    g.right_top(),
                    g.right_bottom(),
                    g.left_bottom(),
                    g.left_top(),
                ];
                painter.extend(egui::Shape::dashed_line(
                    &pts,
                    Stroke::new(1.0, weak.gamma_multiply(0.8)),
                    5.0,
                    4.0,
                ));
            }
            if let Some(sel) = self
                .editor
                .as_ref()
                .filter(|e| e.region == id)
                .and_then(|e| e.selection())
            {
                for r in selection_rects(&mbox.caret_spots(&keys), &sel) {
                    painter.rect_filled(
                        r.translate(base.to_vec2()),
                        2,
                        ui.visuals().selection.bg_fill.gamma_multiply(0.55),
                    );
                }
            }
            // a section left out of the calculation: faded
            mbox.paint(
                &painter,
                base,
                if excluded {
                    color.gamma_multiply(0.45)
                } else {
                    color
                },
            );
            for (y, g, color) in notes {
                painter.galley(pos2(rect.min.x + pad, y), g, color);
            }

            let spots = mbox.caret_spots(&keys);
            // entered with Up/Down: the caret goes to the top-level spot nearest the old caret x
            if let Some((gid, gx, _)) = self.caret_goal
                && gid == id
                && let Some(ed) = self.editor.as_mut().filter(|e| e.region == id)
            {
                let x = origin.x + gx * z - base.x;
                if let Some(s) = spots
                    .iter()
                    .filter(|s| s.cursor.path.is_empty())
                    .min_by(|a, b| (a.at.x - x).abs().total_cmp(&(b.at.x - x).abs()))
                {
                    ed.set_cursor(s.cursor.clone());
                }
                self.caret_goal = None;
            }
            if let Some(ed) = self.editor.as_ref().filter(|e| e.region == id)
                // last match: after a result the caret belongs before the unit
                && let Some(spot) = spots.iter().rfind(|s| s.cursor == ed.cursor)
            {
                let p = base + spot.at;
                self.caret_page = Some(((p - origin) / z).to_pos2());
                // the suggestion list goes under the whole region (its error line too)
                self.caret_screen = Some(Rect::from_x_y_ranges(
                    p.x..=p.x,
                    rect.min.y.min(p.y - spot.ascent)..=rect.max.y.max(p.y + spot.descent),
                ));
                let alpha = self.caret_alpha(ui.ctx(), id, &ed.cursor.clone(), ed.row.len());
                if alpha > 0.0 {
                    painter.line_segment(
                        [pos2(p.x, p.y - spot.ascent), pos2(p.x, p.y + spot.descent)],
                        Stroke::new(1.6, crate::palette::accent().gamma_multiply(alpha)),
                    );
                }
            }

            if resp.dragged() {
                let alt = ui.input(|i| i.modifiers.alt);
                ui.ctx().set_cursor_icon(if alt {
                    CursorIcon::Copy
                } else {
                    CursorIcon::Grabbing
                });
            } else if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::Text);
            }
            if editing_math {
                // a drag inside the region being typed selects part of the formula
                if resp.drag_started()
                    && let Some(p) = ui.input(|i| i.pointer.press_origin())
                    && let (Some(ed), Some(c)) =
                        (self.editor.as_mut(), nearest_caret(&spots, p - base))
                {
                    ed.set_cursor(c);
                    ed.begin_select();
                }
                if resp.dragged()
                    && let Some(p) = resp.interact_pointer_pos()
                    && let (Some(ed), Some(c)) =
                        (self.editor.as_mut(), nearest_caret(&spots, p - base))
                {
                    ed.extend_to(c);
                }
            } else {
                if resp.drag_started() {
                    self.begin_move(id);
                }
                if resp.dragged() {
                    self.move_by(resp.drag_delta() / z);
                }
                if resp.drag_stopped() {
                    let alt = ui.input(|i| i.modifiers.alt);
                    self.end_move(alt);
                }
            }
            let include = match &region.kind {
                RegionKind::Math { source } => engine::include::file_of(source),
                _ => None,
            };
            if resp.hovered() && include.is_some() {
                resp.clone()
                    .on_hover_text("Double-click opens this worksheet in a new window");
            }
            // right-click: Formula – Substitution – Answer on or off (calculations), clipboard
            let calculation = result
                .as_ref()
                .is_some_and(|r| matches!(r.kind, ResultKind::Define | ResultKind::Eval));
            if !self.printing {
                self.region_menu(&resp, id, |app, ui| {
                    if let Some(file) = &include {
                        if menu::item(ui, icons::OPEN, "Open this worksheet", "").clicked() {
                            app.open_included(file);
                        }
                        menu::separator(ui);
                    }
                    if calculation {
                        let tip = "Show the calculation as formula, then the values put in, then the answer, one under the other with the = signs lined up";
                        if menu::check(ui, region.fsa, "Formula – Substitution – Answer")
                            .on_hover_text(tip)
                            .clicked()
                        {
                            app.set_fsa(&app.selection(), !region.fsa);
                        }
                        menu::separator(ui);
                    }
                });
            }
            if !editing_math && self.shift_click(&resp, id) {
                // added to the selection, not opened for typing
            } else if resp.clicked() {
                let hit = resp
                    .interact_pointer_pos()
                    .and_then(|p| nearest_caret(&spots, p - base));
                if editing_math {
                    let shift = ui.input(|i| i.modifiers.shift);
                    if let (Some(ed), Some(c)) = (self.editor.as_mut(), hit) {
                        if shift {
                            ed.extend_to(c)
                        } else {
                            ed.set_cursor(c)
                        }
                    }
                } else {
                    self.start_editing(ui.ctx(), id, hit);
                }
            }
            if resp.double_clicked()
                && let Some(file) = &include
            {
                self.stop_editing();
                self.open_included(file);
            } else if editing_math && let Some(ed) = self.editor.as_mut() {
                if resp.triple_clicked() {
                    ed.select_all();
                } else if resp.double_clicked() {
                    ed.select_word();
                }
            }
            rects.insert(id, to_page(rect));
        }
        ui.set_opacity(opacity);
        if moves {
            if let Some((last, from)) = drawing {
                self.motion.region_drawn(last, from, shapes(ui));
            }
            self.motion.end_regions();
        }
        // regions whose boxes overlap: outlined in orange (and counted in the status bar)
        let mut overlapping: Vec<u64> = Vec::new();
        let list: Vec<(u64, Rect)> = rects.iter().map(|(id, r)| (*id, r.shrink(1.0))).collect();
        for (i, (a, ra)) in list.iter().enumerate() {
            for (b, rb) in &list[i + 1..] {
                if ra.intersects(*rb) {
                    for id in [a, b] {
                        if !overlapping.contains(id) {
                            overlapping.push(*id);
                        }
                    }
                }
            }
        }
        let warn = ui.visuals().warn_fg_color;
        for id in overlapping
            .iter()
            .filter(|_| pdf_overlaps == crate::print::Flagged::Show)
        {
            if let Some(r) = rects.get(id) {
                let r =
                    Rect::from_min_max(origin + r.min.to_vec2() * z, origin + r.max.to_vec2() * z);
                painter.rect(
                    r,
                    2,
                    warn.gamma_multiply(0.06),
                    Stroke::new(1.2, warn),
                    StrokeKind::Outside,
                );
            }
        }
        overlapping.sort_unstable();
        self.overlapping = overlapping;
        self.region_rects = rects;
        // FSA regions that grew or shrank (switched, edited, recalculated):
        // what is below them moves by the difference
        if !self.printing {
            let mut before = Vec::new();
            let mut heights = HashMap::new();
            for r in &self.ws.regions {
                let Some(rect) = self.region_rects.get(&r.id) else {
                    continue;
                };
                let old = self.fsa_heights.get(&r.id);
                // a table: only when the user changed it (not by zooming)
                let table = matches!(r.kind, RegionKind::Table(_));
                let follow = !table || self.tables.is_touched(r.id);
                let changed = follow && old.is_some_and(|h| (rect.height() - h).abs() > 1.0);
                if let Some(h) = old.filter(|_| changed) {
                    before.push((r.id, Rect::from_min_size(rect.min, vec2(rect.width(), *h))));
                }
                // switched off: followed until its new size shows
                if r.fsa || table || (old.is_some() && !changed) {
                    heights.insert(r.id, rect.height());
                }
            }
            self.fsa_heights = heights;
            self.tables.end_frame();
            if !before.is_empty() {
                self.reflow_after_fsa(&before);
            }
            self.make_room_for_text(ui.input(|i| i.pointer.any_down()));
            if self.text_resize.is_some() || self.text_wrapped.is_some() {
                ui.ctx().request_repaint();
            }
        }

        if let Some(id) = enter_from {
            self.finish_with_enter(id);
        }
        if let Some((id, key)) = self.pending_hop.take() {
            self.hop_from(ui.ctx(), id, key);
        }
    }

    /// Opacity of the caret now: a soft blink (hold, ease out, hold off, ease in)
    /// that restarts fully visible whenever the caret moves or the text changes.
    /// Asks egui to repaint just as often as the blink needs.
    pub(crate) fn caret_alpha(
        &mut self,
        ctx: &egui::Context,
        id: u64,
        cursor: &Cursor,
        len: usize,
    ) -> f32 {
        const PERIOD: f64 = 1.06;
        const ON: f64 = 0.50; // fully visible
        const FADE: f64 = 0.14; // each fade
        let now = ctx.input(|i| i.time);
        let same = self
            .caret_mark
            .as_ref()
            .is_some_and(|(r, c, n, _)| *r == id && c == cursor && *n == len);
        if !same {
            self.caret_mark = Some((id, cursor.clone(), len, now));
        }
        let since = self.caret_mark.as_ref().map_or(0.0, |m| m.3);
        let t = (now - since).rem_euclid(PERIOD);
        let smooth = |x: f64| x * x * (3.0 - 2.0 * x);
        let off_start = ON + FADE;
        let off_end = PERIOD - FADE;
        let (alpha, next) = if t < ON {
            (1.0, Some(ON - t))
        } else if t < off_start {
            (1.0 - smooth((t - ON) / FADE), None)
        } else if t < off_end {
            (0.0, Some(off_end - t))
        } else {
            (smooth((t - off_end) / FADE), None)
        };
        // a fade at 24 frames a second: still soft, while repainting at once
        // ran at the screen's rate (120 frames a second on a 120 Hz screen,
        // a whole window drawn each time, ~45 frames a second on average)
        const FADE_FRAME: f64 = 1.0 / 24.0;
        let wait = next.unwrap_or(FADE_FRAME).max(0.0);
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
        alpha as f32
    }

    /// Every selected region: the box selection, or the one selected region.
    pub(crate) fn selection(&self) -> Vec<u64> {
        let mut ids = self.group.clone();
        if let Some(id) = self.selected
            && !ids.contains(&id)
        {
            ids.push(id);
        }
        ids
    }

    pub(crate) fn is_selected(&self, id: u64) -> bool {
        self.selected == Some(id) || self.group.contains(&id)
    }

    /// Shift + click on region `id`: adds it to the selection, or takes it out.
    /// Returns false for a click without Shift, which is not handled here.
    pub(crate) fn shift_click(&mut self, resp: &egui::Response, id: u64) -> bool {
        if !resp.clicked() || !resp.ctx.input(|i| i.modifiers.shift) {
            return false;
        }
        // what was being typed is finished and stays selected
        self.stop_editing();
        self.prune_empty(None);
        let ids = toggled(self.selection(), id);
        (self.selected, self.group) = match ids[..] {
            [one] => (Some(one), Vec::new()),
            _ => (None, ids),
        };
        true
    }

    /// A drag starts on region `id`: it moves with the rest of the selection if
    /// it belongs to it, otherwise alone (and becomes the selection).
    pub(crate) fn begin_move(&mut self, id: u64) {
        self.drag_snapshot = Some(self.ws.clone());
        if !self.group.contains(&id) {
            self.group.clear();
        }
        self.selected = Some(id);
        self.moving = self.selection();
        self.drag_total = Vec2::ZERO;
    }

    /// Move the dragged regions by `d` (page points). With Shift held they
    /// only move straight along the axis the mouse has moved most along.
    pub(crate) fn move_by(&mut self, d: Vec2) {
        self.drag_total += d;
        let mut t = self.drag_total;
        if self.axis_lock {
            if t.x.abs() >= t.y.abs() {
                t.y = 0.0;
            } else {
                t.x = 0.0;
            }
        }
        let Some(before) = self.drag_snapshot.as_ref() else {
            return;
        };
        let starts: Vec<(u64, f32, f32)> = self
            .moving
            .iter()
            .filter_map(|id| {
                before
                    .regions
                    .iter()
                    .find(|r| r.id == *id)
                    .map(|r| (*id, r.x, r.y))
            })
            .collect();
        for (id, x, y) in starts {
            if let Some(r) = self.ws.region_mut(id) {
                r.x = x + t.x;
                r.y = y + t.y;
            }
        }
    }

    /// The drag ends: snap to the grid. With Alt held the regions are copied:
    /// the copies land here and the originals stay where they were. One undo step.
    pub(crate) fn end_move(&mut self, copy: bool) {
        let moving = std::mem::take(&mut self.moving);
        for &id in &moving {
            if let Some(r) = self.ws.region_mut(id) {
                r.x = snap(r.x).max(0.0);
                r.y = snap(r.y).max(0.0);
            }
        }
        let Some(before) = self.drag_snapshot.take() else {
            return;
        };
        if before.regions == self.ws.regions {
            return;
        }
        if copy {
            // the dragged regions keep their ids (and the selection) at the new
            // place; copies of them go back where they started
            for &id in &moving {
                if let Some(orig) = before.regions.iter().find(|r| r.id == id) {
                    self.ws.add_copy(orig);
                }
            }
            self.status = format!(
                "Copied {} region{}",
                moving.len(),
                if moving.len() == 1 { "" } else { "s" }
            );
        }
        if self.edit_snapshot.is_none() {
            self.push_undo(before);
        }
        self.dirty = true;
    }

    /// Drag on empty page: a selection box. To the right it picks regions fully
    /// inside it (window); to the left any region it touches (crossing).
    fn selection_box_ui(&mut self, ui: &Ui, page_resp: &egui::Response, origin: Pos2) {
        let z = self.canvas_zoom;
        let to_page = |p: Pos2| ((p - origin) / z).to_pos2();
        if page_resp.drag_started()
            && let Some(p) = ui
                .input(|i| i.pointer.press_origin())
                .or(page_resp.interact_pointer_pos())
        {
            self.stop_editing();
            self.prune_empty(None);
            self.box_start = Some(to_page(p));
        }
        let (Some(start), Some(now)) = (self.box_start, ui.input(|i| i.pointer.latest_pos()))
        else {
            return;
        };
        let end = to_page(now);
        let rect = Rect::from_two_pos(start, end);
        let crossing = end.x < start.x;
        let picked: Vec<u64> = self
            .region_rects
            .iter()
            .filter(|(_, r)| {
                if crossing {
                    r.intersects(rect)
                } else {
                    rect.contains_rect(**r)
                }
            })
            .map(|(id, _)| *id)
            .collect();

        // draw: window = solid blue, crossing = dashed green (as in CAD programs)
        let screen = Rect::from_two_pos(origin + start.to_vec2() * z, origin + end.to_vec2() * z);
        let painter = ui.painter();
        let color = if crossing {
            crate::palette::tone(crate::palette::Hue::Turquoise, 600, 400)
        } else {
            crate::palette::accent()
        };
        painter.rect_filled(screen, 0, color.gamma_multiply(0.10));
        if crossing {
            let c = screen;
            let pts = [
                c.left_top(),
                c.right_top(),
                c.right_bottom(),
                c.left_bottom(),
                c.left_top(),
            ];
            painter.extend(egui::Shape::dashed_line(
                &pts,
                Stroke::new(1.2, color),
                6.0,
                4.0,
            ));
        } else {
            painter.rect_stroke(screen, 0, Stroke::new(1.2, color), StrokeKind::Inside);
        }
        for id in &picked {
            if let Some(r) = self.region_rects.get(id) {
                let r =
                    Rect::from_min_max(origin + r.min.to_vec2() * z, origin + r.max.to_vec2() * z);
                painter.rect_stroke(r, 2, Stroke::new(1.0, color), StrokeKind::Inside);
            }
        }

        if page_resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
            self.box_start = None;
            let add = ui.input(|i| i.modifiers.shift || i.modifiers.command);
            if !add {
                self.group.clear();
                self.selected = None;
            }
            for id in picked {
                if !self.group.contains(&id) {
                    self.group.push(id);
                }
            }
            if self.group.len() == 1 {
                self.selected = self.group.pop();
            }
        }
    }

    /// While a plot is edited its strip opens under it: regions below it (in the
    /// same columns) are drawn this much lower. Only the view moves; the
    /// worksheet keeps its positions. Returns `|x, y, last rect| -> extra y`.
    fn strip_room(&self) -> impl Fn(f32, f32, Option<&Rect>) -> f32 + use<> {
        let plot = self
            .editing
            .and_then(|id| self.ws.regions.iter().find(|r| r.id == id))
            .and_then(|r| match &r.kind {
                RegionKind::Plot(spec) => Some((
                    r.x,
                    r.y + spec.height.max(crate::plot_view::MIN_SIZE.y),
                    spec.width.max(380.0),
                )),
                _ => None,
            });
        move |x, y, last| match plot {
            Some((px, bottom, w)) => {
                let (left, right) = last.map_or((x, x + 1.0), |r| (r.min.x, r.max.x));
                let below = y >= bottom - 1.0;
                let overlaps = left < px + w && right > px;
                if below && overlaps {
                    crate::plot_view::PANEL_H + 16.0
                } else {
                    0.0
                }
            }
            None => 0.0,
        }
    }

    /// Delete the selected regions (one, or a box selection).
    pub(crate) fn delete_selection(&mut self) {
        self.stop_editing();
        let ids = self.selection();
        if !ids.is_empty() {
            self.push_undo(self.ws.clone());
            for id in ids {
                self.ws.remove(id);
            }
            self.selected = None;
            self.group.clear();
            self.dirty = true;
            let ws = &self.ws;
            self.pictures
                .retain(|id| ws.regions.iter().any(|r| r.id == id));
        }
    }

    /// Enter pressed in region `id`: the edit is done and the region stays
    /// selected, "ready"; Enter again adds a new region below (see
    /// [`Self::enter_again`]). An empty region is removed.
    fn finish_with_enter(&mut self, id: u64) {
        let blank = self
            .ws
            .regions
            .iter()
            .find(|r| r.id == id)
            .is_none_or(|r| is_blank(&r.kind));
        if blank {
            self.prune_empty(None);
        } else {
            self.selected = Some(id);
            self.enter_ready = Some(id);
        }
    }

    /// The second Enter after an edit: a new math region below, making room.
    /// The ready state ends when anything else is selected or edited.
    fn enter_again(&mut self, ui: &mut Ui) {
        let Some(id) = self.enter_ready else { return };
        if self.editing.is_some()
            || self.selected != Some(id)
            || !self.ws.regions.iter().any(|r| r.id == id)
        {
            self.enter_ready = None;
            return;
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            self.enter_ready = None;
        } else if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter)) {
            self.enter_ready = None;
            self.insert_below(Some(id), false);
        }
    }

    /// The caret ran off the edge of region `from` with an arrow key: edit the
    /// nearest region that way (Right → its start, Left → its end, Up/Down →
    /// the spot nearest the caret's x).
    pub(crate) fn hop_from(&mut self, ctx: &egui::Context, from: u64, key: Key) {
        let Some(r) = self.region_rects.get(&from).copied() else {
            return;
        };
        let caret = self.caret_page.unwrap_or(r.center());
        let editable = |id: &u64| {
            self.ws.regions.iter().any(|g| {
                g.id == *id && matches!(g.kind, RegionKind::Math { .. } | RegionKind::Text { .. })
            })
        };
        let gap = |lo: f32, hi: f32, v: f32| {
            if v < lo {
                lo - v
            } else if v > hi {
                v - hi
            } else {
                0.0
            }
        };
        // (distance that way, distance across) for each region in that direction
        let found: Vec<(f32, f32, u64)> = self
            .region_rects
            .iter()
            .filter(|(id, _)| **id != from && editable(id))
            .filter_map(|(id, c)| {
                let side_by_side = c.min.y < r.max.y && c.max.y > r.min.y;
                let (along, across) = match key {
                    Key::ArrowRight if side_by_side && c.min.x >= r.max.x - 2.0 => {
                        (c.min.x - r.max.x, gap(c.min.y, c.max.y, caret.y))
                    }
                    Key::ArrowLeft if side_by_side && c.max.x <= r.min.x + 2.0 => {
                        (r.min.x - c.max.x, gap(c.min.y, c.max.y, caret.y))
                    }
                    // up/down go by the middle line, so a tall fraction on the next row still counts as that row
                    Key::ArrowDown if c.min.y >= r.max.y - 2.0 => {
                        (c.center().y - r.max.y, gap(c.min.x, c.max.x, caret.x))
                    }
                    Key::ArrowUp if c.max.y <= r.min.y + 2.0 => {
                        (r.min.y - c.center().y, gap(c.min.x, c.max.x, caret.x))
                    }
                    _ => return None,
                };
                Some((along.max(0.0), across, *id))
            })
            .collect();
        // the nearest row (or column) first, then the region in it nearest the caret
        let nearest = found.iter().map(|f| f.0).fold(f32::INFINITY, f32::min);
        let band = if matches!(key, Key::ArrowUp | Key::ArrowDown) {
            30.0
        } else {
            40.0
        };
        let best = found
            .iter()
            .filter(|f| f.0 <= nearest + band)
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)))
            .map(|f| ((), f.2));
        let Some((_, to)) = best else { return };
        let start = Cursor {
            path: Vec::new(),
            idx: 0,
        };
        let end_idx = match self.ws.regions.iter().find(|g| g.id == to).map(|g| &g.kind) {
            Some(RegionKind::Math { source }) => editor::from_text(source).len(),
            Some(RegionKind::Text { text, .. }) => text.chars().count(),
            _ => 0,
        };
        let cursor = match key {
            Key::ArrowRight => Some(start),
            Key::ArrowLeft => Some(Cursor {
                path: Vec::new(),
                idx: end_idx,
            }),
            _ => None,
        };
        self.start_editing(ctx, to, cursor);
        match key {
            Key::ArrowUp | Key::ArrowDown => {
                self.caret_goal = Some((to, caret.x, key == Key::ArrowDown))
            }
            _ => {}
        }
    }

    /// Status bar "⚠ N errors": go to the next error below the last one visited
    /// (top to bottom, then round again). Remembers a place, not a number, so
    /// fixed, moved, deleted or new errors are handled: the next one is simply
    /// the first error below that place. Unfolds a folded section to show it.
    pub(crate) fn goto_next_error(&mut self) {
        let errors = self.places(|r| r.kind == ResultKind::Error);
        let Some((k, id)) = self.next_place(&errors) else {
            return;
        };
        let msg = self
            .results
            .get(&id)
            .and_then(|r| r.error.as_ref())
            .map(|e| e.message.clone())
            .unwrap_or_default();
        self.status = format!("Error {} of {}: {msg}", k + 1, errors.len());
    }

    /// Status bar "N checks failed": the next one, in the same way.
    pub(crate) fn goto_next_failed_check(&mut self) {
        let failed = self.places(|r| r.failed_checks() > 0);
        let Some((k, id)) = self.next_place(&failed) else {
            return;
        };
        let what = self
            .results
            .get(&id)
            .map(|r| r.input.trim().to_string())
            .unwrap_or_default();
        self.status = format!("Failed check {} of {}: {what}", k + 1, failed.len());
    }

    /// Regions whose result matches `f`: (y, x, id), top to bottom.
    fn places(&self, f: impl Fn(&engine::RegionResult) -> bool) -> Vec<(f32, f32, u64)> {
        let mut v: Vec<(f32, f32, u64)> = self
            .ws
            .regions
            .iter()
            .filter(|r| self.results.get(&r.id).is_some_and(&f))
            .map(|r| (r.y, r.x, r.id))
            .collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        v
    }

    /// Show the first of `places` below the one last visited (or the first of all).
    fn next_place(&mut self, places: &[(f32, f32, u64)]) -> Option<(usize, u64)> {
        let k = match self.last_error_at {
            Some(at) => places.iter().position(|e| (e.0, e.1) > at).unwrap_or(0),
            None => 0,
        };
        let &(y, x, id) = places.get(k)?;
        self.last_error_at = Some((y, x));
        self.show_region(id, y);
        Some((k, id))
    }

    /// Status bar "N regions overlap": select, flash and scroll to the next
    /// overlapping region (top to bottom, then from the top again).
    /// Enter in an empty region: a line of blank page opens above it; the region
    /// and everything below it move down (once per Enter).
    pub(crate) fn push_blank_line(&mut self, id: u64) {
        let Some(y0) = self.ws.regions.iter().find(|r| r.id == id).map(|r| r.y) else {
            return;
        };
        self.push_undo(self.ws.clone());
        let step = 2.0 * GRID;
        for r in self
            .ws
            .regions
            .iter_mut()
            .filter(|r| r.id == id || r.y > y0 + 0.5)
        {
            r.y += step;
        }
        for s in self.ws.sections.iter_mut().filter(|s| s.y > y0) {
            s.y += step;
        }
        self.dirty = true;
        self.status = "Blank space added — the empty region and everything below moved down (Enter again for more)".into();
    }

    /// Math regions that calculate something (a definition or a shown value).
    pub(crate) fn calculation_regions(&self) -> Vec<u64> {
        self.ws
            .regions
            .iter()
            .filter(|r| matches!(r.kind, RegionKind::Math { .. }))
            .filter(|r| {
                self.results
                    .get(&r.id)
                    .is_some_and(|res| matches!(res.kind, ResultKind::Define | ResultKind::Eval))
            })
            .map(|r| r.id)
            .collect()
    }

    /// Formula – Substitution – Answer on or off for `ids`; the regions below
    /// move to make (or give back) room once the new sizes are known.
    pub(crate) fn set_fsa(&mut self, ids: &[u64], on: bool) {
        let changed: Vec<u64> = self
            .ws
            .regions
            .iter()
            .filter(|r| ids.contains(&r.id) && r.fsa != on)
            .map(|r| r.id)
            .collect();
        if changed.is_empty() {
            return;
        }
        self.push_undo(self.ws.clone());
        // their heights now: the next frames move what is below by the change
        for id in &changed {
            if let Some(r) = self.region_rects.get(id) {
                self.fsa_heights.insert(*id, r.height());
            }
        }
        for r in self
            .ws
            .regions
            .iter_mut()
            .filter(|r| changed.contains(&r.id))
        {
            r.fsa = on;
        }
        self.dirty = true;
        self.relayout = true;
        // the substitutions come from a calculation
        self.recalculate();
        let n = changed.len();
        self.status = format!(
            "{} region{} {} Formula – Substitution – Answer",
            n,
            if n == 1 { "" } else { "s" },
            if on { "now show" } else { "no longer show" }
        );
    }

    /// Move what is below each switched region by how much it grew (or shrank).
    fn reflow_after_fsa(&mut self, before: &[(u64, Rect)]) {
        let mut rows: Vec<(f32, f32, f32)> = before
            .iter()
            .filter_map(|(id, old)| {
                let r = self.ws.regions.iter().find(|r| r.id == *id)?;
                let new = self.region_rects.get(id)?;
                // in whole grid steps of height, so changes in several steps
                // (or back and forth) add up exactly
                let steps = |h: f32| (h / GRID - 0.01).ceil() * GRID;
                Some((
                    r.y,
                    r.y + steps(old.height()),
                    steps(new.height()) - steps(old.height()),
                ))
            })
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        // switched regions side by side move what is below them once
        let mut groups: Vec<(f32, f32, f32)> = Vec::new();
        for (top, bottom, d) in rows {
            match groups.last_mut() {
                Some(g) if top < g.1 => {
                    g.1 = g.1.max(bottom);
                    if d.abs() > g.2.abs() {
                        g.2 = d;
                    }
                }
                _ => groups.push((top, bottom, d)),
            }
        }
        for (top, bottom, d) in groups.into_iter().rev() {
            let below = |y: f32| y >= bottom - 0.5 && y > top;
            let height = |id: u64| {
                self.region_rects
                    .get(&id)
                    .map_or(0.0, |r| (r.height() / GRID - 0.01).ceil() * GRID)
            };
            let d = if d > 0.0 {
                d
            } else {
                // up no further than the regions beside it leave free
                let Some(first) = self
                    .ws
                    .regions
                    .iter()
                    .filter(|r| below(r.y))
                    .map(|r| r.y)
                    .reduce(f32::min)
                else {
                    continue;
                };
                let beside = self
                    .ws
                    .regions
                    .iter()
                    .filter(|r| !below(r.y))
                    .map(|r| r.y + height(r.id))
                    .fold(f32::MIN, f32::max);
                let room = first - beside - (first - bottom);
                -if -d <= room + 0.5 {
                    -d
                } else {
                    (room.max(0.0) / GRID).floor() * GRID
                }
            };
            if d == 0.0 {
                continue;
            }
            for r in self.ws.regions.iter_mut().filter(|r| below(r.y)) {
                r.y += d;
            }
            for s in self.ws.sections.iter_mut().filter(|s| below(s.y)) {
                s.y += d;
            }
        }
        self.dirty = true;
    }

    pub(crate) fn goto_next_overlap(&mut self) {
        let mut list: Vec<(f32, f32, u64)> = self
            .ws
            .regions
            .iter()
            .filter(|r| self.overlapping.contains(&r.id))
            .map(|r| (r.y, r.x, r.id))
            .collect();
        if list.is_empty() {
            return;
        }
        list.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let k = match self.last_overlap_at {
            Some(at) => list.iter().position(|e| (e.0, e.1) > at).unwrap_or(0),
            None => 0,
        };
        let (y, x, id) = list[k];
        self.last_overlap_at = Some((y, x));
        self.show_region(id, y);
        self.status = format!(
            "Overlapping region {} of {} — drag it clear of the other",
            k + 1,
            list.len()
        );
    }

    /// Unfold, select, flash and scroll to region `id` (at page height `y`).
    pub(crate) fn show_region(&mut self, id: u64, y: f32) {
        if let Some(i) = self.ws.section_at(y)
            && self.ws.sections[i].collapsed
        {
            self.ws.sections[i].collapsed = false;
        }
        self.stop_editing();
        self.group.clear();
        self.selected = Some(id);
        self.flash = Some((id, self.frame_time));
        // to the right of the view, or left of it: a third of the way across
        let z = self.canvas_zoom;
        if let Some(r) = self.region_rects.get(&id) {
            let left = self.page_min.x + self.scroll_offset.x - self.viewport.min.x;
            let x = left + (self.geom().margin_left + r.min.x) * z;
            let seen = x >= self.scroll_offset.x
                && x + r.width() * z <= self.scroll_offset.x + self.viewport.width();
            if !seen && self.viewport.is_positive() {
                self.scroll_to_x = Some((x - self.viewport.width() / 3.0).max(0.0));
            }
        }
        // scroll so the region sits a third of the way down the view
        let shown = SectionView::new(&self.ws).display_y(y).unwrap_or(y);
        self.scroll_to = Some(
            (24.0 + (self.geom().margin_top + shown) * z - self.viewport.height() / 3.0).max(0.0),
        );
    }

    /// Keyboard input for the structured math editor. Called at the start of a
    /// frame; it consumes the events it handles so nothing else reacts to them.
    pub(crate) fn editor_keyboard(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.snapshot_due) && self.editing.is_some() {
            self.edit_snapshot = Some(self.ws.clone());
        }
        if self.editor.is_none() || ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        self.completion_keys(ctx);
        // copied regions pasted into a new, empty region replace it (see clipboard.rs)
        let fresh = self
            .editor
            .as_ref()
            .is_some_and(|ed| ed.source().trim().is_empty());
        let events = ctx.input_mut(|i| {
            let mut taken = Vec::new();
            i.events.retain(|e| {
                let take = match e {
                    Event::Paste(t)
                        if fresh
                            && (crate::clipboard::holds_regions(t)
                                || engine::table::from_tsv(t).is_some()) =>
                    {
                        false
                    }
                    Event::Text(_) | Event::Paste(_) | Event::Copy | Event::Cut => true,
                    Event::Key {
                        key: Key::A,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.command && !modifiers.alt => true,
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => {
                        !modifiers.command
                            && !modifiers.alt
                            && matches!(
                                key,
                                Key::ArrowLeft
                                    | Key::ArrowRight
                                    | Key::ArrowUp
                                    | Key::ArrowDown
                                    | Key::Home
                                    | Key::End
                                    | Key::Backspace
                                    | Key::Delete
                                    | Key::Enter
                                    | Key::Escape
                            )
                    }
                    _ => false,
                };
                if take {
                    taken.push(e.clone());
                }
                !take
            });
            taken
        });

        let mut finish: Option<bool> = None; // Some(true) = Enter, Some(false) = Escape
        let mut blank_enters = 0; // Enter in an empty region: room above it
        let mut hop: Option<Key> = None;
        let mut changed = false;
        let mut events = events.into_iter();
        let mut converted = false;
        for e in events.by_ref() {
            let Some(ed) = self.editor.as_mut() else {
                break;
            };
            match e {
                Event::Text(t) => {
                    // `"` in an empty region: a text region (as Insert → Text)
                    let quote = t == "\"" && ed.is_blank();
                    let sentence = if t.starts_with(' ') {
                        ed.plain_word()
                    } else {
                        ed.include_sentence(&t)
                    };
                    if quote || sentence.is_some() {
                        let word = sentence.unwrap_or_default();
                        // "Hello " is the start of a sentence, not math
                        let id = ed.region;
                        let text = if quote {
                            String::new()
                        } else {
                            format!("{word}{t}")
                        };
                        let format = self.ws.text_default.format_for(text.chars().count());
                        if let Some(r) = self.ws.region_mut(id) {
                            r.kind = RegionKind::Text { format, text };
                        }
                        self.dirty = true;
                        self.start_editing(ctx, id, None);
                        self.status = if quote {
                            "A text region — not calculated"
                        } else {
                            "Became a text region (a word and a space) — not calculated"
                        }
                        .into();
                        converted = true;
                        break;
                    }
                    if ed.selection().is_some() {
                        // typing over a selection is its own undo step
                        self.edit_checkpoint();
                        let Some(ed) = self.editor.as_mut() else {
                            break;
                        };
                        ed.type_str(&t);
                        self.sync_editor();
                        self.edit_checkpoint();
                    } else {
                        ed.type_str(&t);
                        changed = true;
                    }
                }
                Event::Paste(t) => {
                    self.edit_checkpoint();
                    let Some(ed) = self.editor.as_mut() else {
                        break;
                    };
                    ed.paste_text(&t);
                    self.sync_editor();
                    self.edit_checkpoint();
                }
                Event::Copy => {
                    let piece = ed.selected_text();
                    ctx.copy_text(piece.clone().unwrap_or_else(|| ed.source()));
                    if piece.is_some() {
                        self.status = "Copied the selection".into();
                    }
                }
                Event::Cut => {
                    self.edit_checkpoint();
                    let Some(ed) = self.editor.as_mut() else {
                        break;
                    };
                    match ed.selected_text() {
                        Some(piece) => {
                            ctx.copy_text(piece);
                            ed.delete_selection();
                        }
                        None => {
                            ctx.copy_text(ed.source());
                            let region = ed.region;
                            let context = ed.context.take();
                            *ed = Editor::new(region, "");
                            ed.context = context;
                        }
                    }
                    self.sync_editor();
                    self.edit_checkpoint();
                }
                Event::Key {
                    key: Key::A,
                    modifiers,
                    ..
                } if modifiers.command => ed.select_all(),
                Event::Key { key, modifiers, .. } => match key {
                    // any key but Backspace ends the chance to undo an automatic ":=" with "="
                    _ if {
                        if key != Key::Backspace {
                            ed.auto_assign = false;
                        }
                        false
                    } => {}
                    Key::ArrowUp | Key::ArrowDown if modifiers.shift => ed.select_grow(),
                    Key::ArrowLeft | Key::ArrowRight if modifiers.shift => {
                        ed.begin_select();
                        if key == Key::ArrowLeft {
                            ed.left()
                        } else {
                            ed.right()
                        }
                    }
                    Key::Home | Key::End if modifiers.shift => {
                        ed.begin_select();
                        if key == Key::Home {
                            ed.home()
                        } else {
                            ed.end()
                        }
                    }
                    // an arrow with a selection: the caret goes to that end of it
                    Key::ArrowLeft | Key::ArrowRight if ed.collapse(key == Key::ArrowRight) => {}
                    Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown => {
                        ed.anchor = None;
                        let before = ed.cursor.clone();
                        match key {
                            Key::ArrowLeft => ed.left(),
                            Key::ArrowRight => ed.right(),
                            Key::ArrowUp => ed.vertical(false),
                            _ => ed.vertical(true),
                        }
                        // the caret could not move: go on into the neighbouring region
                        if ed.cursor == before {
                            hop = Some(key);
                            break;
                        }
                    }
                    Key::Home => {
                        ed.anchor = None;
                        ed.home()
                    }
                    Key::End => {
                        ed.anchor = None;
                        ed.end()
                    }
                    Key::Backspace | Key::Delete if ed.selection().is_some() => {
                        self.edit_checkpoint();
                        let Some(ed) = self.editor.as_mut() else {
                            break;
                        };
                        ed.delete_selection();
                        self.sync_editor();
                        self.edit_checkpoint();
                    }
                    Key::Backspace => {
                        ed.backspace();
                        changed = true;
                    }
                    Key::Delete => {
                        ed.delete();
                        changed = true;
                    }
                    Key::Enter if ed.source().trim().is_empty() => blank_enters += 1,
                    Key::Enter => finish = Some(true),
                    // Esc with a selection only drops the selection
                    Key::Escape if ed.selection().is_some() => ed.anchor = None,
                    Key::Escape => finish = Some(false),
                    _ => {}
                },
                _ => {}
            }
            if finish.is_some() {
                break;
            }
        }
        if changed {
            self.sync_editor();
        }
        if let Some(id) = self.editor.as_ref().map(|e| e.region) {
            for _ in 0..blank_enters {
                self.push_blank_line(id);
            }
        }
        // keys typed after the one that hopped or finished (same frame) still count
        let rest: Vec<Event> = events.collect();
        let give_back = |ctx: &egui::Context, rest: Vec<Event>| {
            if !rest.is_empty() {
                ctx.input_mut(|i| {
                    i.events.splice(0..0, rest);
                });
            }
        };
        if let (Some(key), Some(id)) = (hop, self.editor.as_ref().map(|e| e.region)) {
            self.hop_from(ctx, id, key);
            give_back(ctx, rest);
            self.editor_keyboard(ctx);
            return;
        }
        if let Some(enter) = finish {
            let id = self.editor.as_ref().map(|e| e.region);
            self.stop_editing();
            match (enter, id) {
                (true, Some(id)) => self.finish_with_enter(id),
                _ => self.prune_empty(None),
            }
            give_back(ctx, rest);
        } else if converted {
            // the rest goes to the text editor
            give_back(ctx, rest);
        }
    }

    /// Write the editor's tree back into the region's source text.
    pub(crate) fn sync_editor(&mut self) {
        let Some(ed) = &self.editor else { return };
        let src = ed.source();
        if let Some(RegionKind::Math { source }) =
            self.ws.region_mut(ed.region).map(|r| &mut r.kind)
            && *source != src
        {
            *source = src;
            self.dirty = true;
        }
    }

    /// Start editing region `id`, optionally with the caret at `cursor`.
    pub(crate) fn start_editing(&mut self, ctx: &egui::Context, id: u64, cursor: Option<Cursor>) {
        self.group.clear();
        self.stop_editing();
        self.prune_empty(Some(id));
        let Some(kind) = self
            .ws
            .regions
            .iter()
            .find(|r| r.id == id)
            .map(|r| r.kind.clone())
        else {
            return;
        };
        match kind {
            RegionKind::Math { source } => {
                let mut ed = self.new_editor(id, &source);
                if let Some(c) = cursor {
                    ed.set_cursor(c);
                }
                self.editor = Some(ed);
                self.edit_snapshot = Some(self.ws.clone());
            }
            RegionKind::Plot(_) | RegionKind::Image(_) => {}
            RegionKind::Table(_) => {
                self.start_table_edit(id, 0, 0);
                return;
            }
            RegionKind::Text { .. } => {
                let _ = ctx;
                self.start_text_edit(id, cursor.map(|c| c.idx));
            }
        }
        self.editing = Some(id);
        self.selected = Some(id);
    }

    /// An editor for region `id` that knows the names defined above it (only
    /// the names: nothing is worked out, so opening an editor is instant and
    /// cannot overflow the window thread's stack on a deeply recursive function).
    pub(crate) fn new_editor(&self, id: u64, source: &str) -> Editor {
        let mut ed = Editor::new(id, source);
        ed.context = Some(std::rc::Rc::new(self.ws.names_before(id)));
        ed
    }

    /// Cut, paste or typing over a selection: what was typed before it becomes
    /// an undo step of its own, and so does the change itself.
    pub(crate) fn edit_checkpoint(&mut self) {
        if let Some(before) = self.edit_snapshot.take() {
            self.edit_snapshot = Some(if regions_differ(&before, &self.ws) {
                self.push_undo(before);
                self.ws.clone()
            } else {
                before
            });
        }
    }

    /// Leave editing mode; the whole edit becomes one undo step.
    pub(crate) fn stop_editing(&mut self) {
        self.editor = None;
        self.text_editor = None;
        self.editing = None;
        self.tables.leave();
        self.snapshot_due = false;
        if let Some(before) = self.edit_snapshot.take()
            && regions_differ(&before, &self.ws)
        {
            self.push_undo(before);
        }
    }

    /// Remove regions with no content (empty placeholders are dropped).
    pub(crate) fn prune_empty(&mut self, keep: Option<u64>) {
        let before = self.ws.regions.len();
        self.ws
            .regions
            .retain(|r| Some(r.id) == keep || !is_blank(&r.kind));
        if self.ws.regions.len() != before {
            let alive = |id: Option<u64>| id.filter(|i| self.ws.regions.iter().any(|r| r.id == *i));
            self.selected = alive(self.selected);
            self.editing = alive(self.editing);
            if self
                .editor
                .as_ref()
                .is_some_and(|e| alive(Some(e.region)).is_none())
            {
                self.editor = None;
            }
            self.dirty = true;
        }
    }

    /// Create a region at page position (x, y) and start editing it.
    pub(crate) fn new_region_at(&mut self, x: f32, y: f32, text: bool) {
        self.stop_editing();
        // an undo step once something is typed; a region left empty is none
        let before = self.ws.clone();
        let id = if text {
            self.ws.add_text(x, y, "")
        } else {
            self.ws.add_math(x, y, "")
        };
        if text {
            self.start_text_edit(id, None);
        } else {
            self.editor = Some(self.new_editor(id, ""));
        }
        self.edit_snapshot = Some(before);
        self.editing = Some(id);
        self.selected = Some(id);
        self.dirty = true;
    }

    /// New region under `anchor` (same column), or under everything when there is
    /// no anchor. Regions below are pushed down if the spot is taken.
    pub(crate) fn insert_below(&mut self, anchor: Option<u64>, text: bool) {
        let anchor_rect = anchor.and_then(|id| {
            let r = self.ws.regions.iter().find(|r| r.id == id)?;
            let rect = self.region_rects.get(&id).copied();
            let shift = SectionView::new(&self.ws).shift(r.y);
            Some((
                r.x,
                rect.map_or(r.y + NEW_REGION_HEIGHT, |rc| rc.max.y + shift),
            ))
        });
        let (x, y) = match anchor_rect {
            Some((x, bottom)) => (x, snap(bottom + GRID)),
            None => (
                0.0,
                snap(
                    self.region_rects
                        .values()
                        .map(|r| r.max.y + 2.0 * GRID)
                        .fold(0.0, f32::max),
                ),
            ),
        };
        let spot = Rect::from_min_size(pos2(x, y), vec2(200.0, NEW_REGION_HEIGHT));
        let taken = self
            .region_rects
            .iter()
            .any(|(id, r)| Some(*id) != anchor && r.intersects(spot));
        let before = taken.then(|| self.ws.clone());
        if taken {
            let shift = NEW_REGION_HEIGHT + GRID;
            for r in self.ws.regions.iter_mut().filter(|r| r.y >= y - 1.0) {
                r.y += shift;
            }
            for s in self.ws.sections.iter_mut().filter(|s| s.y > y) {
                s.y += shift;
            }
        }
        self.new_region_at(x, y, text);
        if before.is_some() {
            // making room is part of the same step
            self.edit_snapshot = before;
        }
    }

    /// Ribbon "Insert → Math/Text": below the selected region, or at the end.
    pub(crate) fn add_region_after_selected(&mut self, text: bool) {
        self.stop_editing();
        self.prune_empty(None);
        self.insert_below(self.selected, text);
    }

    /// Ribbon buttons: insert into the math region being edited (or the selected
    /// one, or a new one). Structures use the same keys as typing.
    /// Make sure a math region is being edited (the selected one, or a new one).
    fn ensure_editor(&mut self, ctx: &egui::Context) {
        if self.editor.is_none() {
            let selected_math = self.selected.filter(|id| {
                self.ws
                    .regions
                    .iter()
                    .any(|r| r.id == *id && matches!(r.kind, RegionKind::Math { .. }))
            });
            match selected_math {
                Some(id) => self.start_editing(ctx, id, None),
                None => self.add_region_after_selected(false),
            }
        }
    }

    pub(crate) fn insert_matrix(&mut self, ctx: &egui::Context, rows: usize, cols: usize) {
        self.ensure_editor(ctx);
        let Some(ed) = self.editor.as_mut() else {
            return;
        };
        ed.insert_structure(editor::Node::matrix(rows, cols), 0);
        self.sync_editor();
    }

    pub(crate) fn insert_at_cursor(&mut self, ctx: &egui::Context, text: &str, cursor_back: usize) {
        self.ensure_editor(ctx);
        let Some(ed) = self.editor.as_mut() else {
            return;
        };
        match text {
            "sqrt()" => ed.insert_structure(editor::Node::Sqrt(Vec::new()), 0),
            "()/()" => ed.type_char('/'),
            "^" => ed.type_char('^'),
            _ => {
                let t: String = text.chars().filter(|c| *c != ' ').collect();
                ed.type_str(&t);
                // a unit like m^2 or kN/m: leave the exponent/denominator again
                if cursor_back == 0
                    && t.chars()
                        .next()
                        .is_some_and(|c| c.is_alphabetic() || c == '*')
                {
                    for _ in 0..t.matches(['^', '/']).count() {
                        ed.exit_right();
                    }
                }
                for _ in 0..cursor_back {
                    ed.left();
                }
            }
        }
        self.sync_editor();
    }
}

/// Caret position closest to point `p` (relative to the box baseline origin).
/// `ids` with `id` added, or without it when it was there.
fn toggled(mut ids: Vec<u64>, id: u64) -> Vec<u64> {
    match ids.iter().position(|i| *i == id) {
        Some(k) => {
            ids.remove(k);
        }
        None => ids.push(id),
    }
    ids
}

/// Where to shade a selection: one box from its start to its end, as tall as
/// everything in between (a fraction inside makes it taller).
fn selection_rects(spots: &[CaretSpot], sel: &crate::editor::Selection) -> Vec<Rect> {
    let depth = sel.path.len();
    let inside = |s: &&CaretSpot| {
        s.cursor.path.len() >= depth
            && s.cursor.path[..depth] == sel.path[..]
            && match s.cursor.path.get(depth) {
                None => (sel.start..=sel.end).contains(&s.cursor.idx),
                Some(&(n, _)) => (sel.start..sel.end).contains(&n),
            }
    };
    let at = |idx: usize| {
        spots
            .iter()
            .find(|s| s.cursor.path == sel.path && s.cursor.idx == idx)
            .map(|s| s.at.x)
    };
    let (Some(x0), Some(x1)) = (at(sel.start), at(sel.end)) else {
        return Vec::new();
    };
    let (top, bottom) = spots
        .iter()
        .filter(inside)
        .fold((f32::MAX, f32::MIN), |(t, b), s| {
            (t.min(s.at.y - s.ascent), b.max(s.at.y + s.descent))
        });
    if top > bottom {
        return Vec::new();
    }
    vec![Rect::from_min_max(
        pos2(x0.min(x1), top),
        pos2(x0.max(x1), bottom),
    )]
}

fn nearest_caret(spots: &[CaretSpot], p: Vec2) -> Option<Cursor> {
    let score = |s: &CaretSpot| {
        let (top, bottom) = (s.at.y - s.ascent, s.at.y + s.descent);
        let dy = if p.y < top {
            top - p.y
        } else if p.y > bottom {
            p.y - bottom
        } else {
            0.0
        };
        (s.at.x - p.x).abs() + 3.0 * dy
    };
    spots
        .iter()
        .min_by(|a, b| score(a).total_cmp(&score(b)))
        .map(|s| s.cursor.clone())
}

/// Syntax reference shown in the Help side panel.
/// What to type or press, and what it does: two columns that fit the panel.
fn help_row(ui: &mut Ui, what: egui::RichText, does: &str) {
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            vec2(150.0, 18.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(150.0);
                ui.add(egui::Label::new(what).wrap());
            },
        );
        ui.add(egui::Label::new(crate::keys(does)).wrap());
    });
}

pub fn help_ui(ui: &mut Ui) {
    ui.heading("Syntax");
    let rows = [
        ("x := 5", "define a variable"),
        ("f(x) := x^2 + 1", "define a function"),
        ("f(3) =", "evaluate and show the result"),
        ("2^3, 5!, -x", "power, factorial, negation"),
        ("a == b, a < b", "comparison (1 = true, 0 = false)"),
        ("if(c, a, b)", "a when c ≠ 0, else b"),
        ("π, e, i", "constants (i = imaginary unit; 3 + 4i)"),
        ("12 kN, F = kN*m", "units; show a result in a unit"),
        ("[1, 2; 3, 4]", "matrix: ',' next column, ';' next row"),
        ("A[i, j], A^T, A^-1", "element, transpose, inverse"),
        ("1..n", "range (column vector)"),
        ("line(a := 1, a + 2)", "steps in order; also for(), while()"),
        ("solve(f, x, a, b)", "roots; also integral(), diff(), sum()"),
        ("diff(x^3, x) →", "symbolic result: type -> or Ctrl+."),
        ("expand(), factor()", "multiply out / factor (with →)"),
        (
            "solve(f, x) →",
            "exact roots; integral(f, x) → antiderivative",
        ),
        ("Insert → Plot", "plot sin(x); x^2; f; a matrix of points"),
        (
            "Insert → Plot → Surface",
            "x*y in space, or as contour lines; drag turns it",
        ),
    ];
    for (code, what) in rows {
        help_row(ui, egui::RichText::new(code).code(), what);
    }
    ui.add_space(4.0);
    ui.label(
        "Regions are evaluated top to bottom; a value must be defined above where it is used.",
    );

    ui.add_space(12.0);
    ui.heading("Keyboard");
    for (k, what) in [
        ("Enter", "new math region below"),
        ("Ctrl+M", "insert a 2×2 matrix"),
        ("Ctrl+G", "insert a plot, of the selected function"),
        ("Ctrl+T", "insert a table"),
        ("Ctrl+.", "symbolic arrow →"),
        (
            "Wheel on a plot",
            "zoom (select it first; Shift: x only, Ctrl: y only)",
        ),
        (
            "Drag in a plot",
            "pan; drag its margin to move it, its corner to resize",
        ),
        ("F9", "recalculate"),
        ("Ctrl+Z / Ctrl+Y", "undo / redo"),
        (
            "Ctrl + / Ctrl −, Ctrl + wheel",
            "zoom the page (bottom right: slider)",
        ),
        ("Shift+F1", "this panel; F1: the user guide"),
    ] {
        help_row(ui, egui::RichText::new(crate::keys(k)).strong(), what);
    }

    ui.add_space(12.0);
    ui.heading("Built-in functions");
    for b in engine::builtins::BUILTINS {
        ui.horizontal_wrapped(|ui| {
            ui.code(b.signature);
            ui.weak(b.description);
        });
    }

    ui.add_space(12.0);
    ui.heading("Command line / AI models");
    ui.label("The vnomen-cli command runs the same engine without the GUI:");
    ui.code("vnomen-cli eval \"x := 2; x^10 =\"");
    ui.code("vnomen-cli eval \"x := 2; x^10 =\" --json");
    ui.code("vnomen-cli run sheet.txt");
    ui.code("vnomen-cli repl --json");
    ui.label("Help → CLI / AI (user guide) explains the JSON output and the MCP server for AI assistants.");
}

/// Regions whose error has a one-click fix (a unit on its own, `A =`, from a
/// worksheet made before 0.2.0), with the fixed source. Only results that
/// still belong to the region's text count; `skip` is the region being typed in.
pub(crate) fn fixable_regions(
    ws: &engine::Worksheet,
    results: &HashMap<u64, engine::RegionResult>,
    skip: Option<u64>,
) -> Vec<(u64, String)> {
    ws.regions
        .iter()
        .filter(|r| Some(r.id) != skip)
        .filter_map(|r| {
            let RegionKind::Math { source } = &r.kind else {
                return None;
            };
            let res = results.get(&r.id)?;
            let fix = res.fix.as_ref()?;
            (res.kind == ResultKind::Error && res.input == *source)
                .then(|| (r.id, fix.source.clone()))
        })
        .collect()
}

impl VnomenApp {
    /// The status bar's "Fix N" link: how many regions a click would fix.
    pub(crate) fn fixable_count(&self) -> usize {
        let typing = self.editor.as_ref().map(|e| e.region);
        fixable_regions(&self.ws, &self.results, typing).len()
    }

    /// Status bar "Fix N units shown alone": apply every one-click fix at once,
    /// as one undo step, and recalculate.
    pub(crate) fn apply_fixes(&mut self) {
        let typing = self.editor.as_ref().map(|e| e.region);
        let fixes = fixable_regions(&self.ws, &self.results, typing);
        if fixes.is_empty() {
            return;
        }
        self.push_undo(self.ws.clone());
        for (id, fixed) in &fixes {
            if let Some(r) = self.ws.regions.iter_mut().find(|r| r.id == *id)
                && let RegionKind::Math { source } = &mut r.kind
            {
                *source = fixed.clone();
            }
        }
        self.last_error_at = None;
        self.dirty = true;
        self.relayout = true;
        self.recalculate();
        let n = fixes.len();
        self.status = crate::keys(&format!(
            "Fixed {n} unit{} shown alone (Ctrl+Z undoes it)",
            if n == 1 { "" } else { "s" }
        ));
    }
}

#[cfg(test)]
mod fix_tests {
    use super::*;
    use engine::Worksheet;

    fn results(ws: &Worksheet) -> HashMap<u64, engine::RegionResult> {
        ws.recalculate().into_iter().map(|r| (r.id, r)).collect()
    }

    fn source(ws: &Worksheet, id: u64) -> &str {
        match &ws.regions.iter().find(|r| r.id == id).unwrap().kind {
            RegionKind::Math { source } => source,
            _ => panic!("not math"),
        }
    }

    #[test]
    fn units_shown_alone_are_fixed() {
        let mut ws = Worksheet::from_script("A =\nx := 2\nkN = lbf\ny + 1 =\nx =");
        let res = results(&ws);
        let fixes = fixable_regions(&ws, &res, None);
        let ids: Vec<u64> = ws.regions.iter().map(|r| r.id).collect();
        assert_eq!(
            fixes,
            vec![
                (ids[0], "1 A =".to_string()),
                (ids[2], "1 kN = lbf".to_string())
            ]
        );
        // the region being typed in is left alone
        assert_eq!(fixable_regions(&ws, &res, Some(ids[0])).len(), 1);
        // results from before an edit do not apply to the new text
        if let RegionKind::Math { source } = &mut ws.regions[0].kind {
            *source = "A := 1".into();
        }
        assert_eq!(fixable_regions(&ws, &res, None).len(), 1);
        // applied, every fixed region calculates; the unrelated error stays
        let mut ws = Worksheet::from_script("A =\nkN = lbf\ny + 1 =");
        for (id, fixed) in fixable_regions(&ws, &results(&ws), None) {
            if let Some(r) = ws.regions.iter_mut().find(|r| r.id == id)
                && let RegionKind::Math { source } = &mut r.kind
            {
                *source = fixed;
            }
        }
        let after = ws.recalculate();
        assert!(
            after[0].error.is_none() && after[1].error.is_none(),
            "{after:?}"
        );
        assert!(after[2].error.is_some());
        assert_eq!(source(&ws, ws.regions[0].id), "1 A =");
        assert!(fixable_regions(&ws, &results(&ws), None).is_empty());
    }
}

#[cfg(test)]
mod undo_tests {
    use super::*;

    #[test]
    fn an_empty_region_is_no_change() {
        let a = engine::Worksheet::from_script("x := 1");
        let mut b = a.clone();
        let id = b.add_text(0.0, 50.0, " ");
        assert!(!regions_differ(&a, &b));
        if let Some(r) = b.region_mut(id) {
            r.kind = RegionKind::Math {
                source: "y := 2".into(),
            };
        }
        assert!(regions_differ(&a, &b));
    }
}
