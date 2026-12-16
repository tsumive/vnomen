//! Plot regions on the page: axes, grid, ticks, traces and legend, drawn with
//! the egui painter (vector, sharp at any zoom). A selected plot zooms with the
//! mouse wheel; drag inside the axes to pan, drag the margin to move the plot,
//! drag the corner to resize, double-click to fit y. While a plot is being
//! edited, a strip under it holds its traces and ranges.

use crate::VnomenApp;
use crate::math_render::MathLayout;
use eframe::egui::{
    self, Align2, Color32, CursorIcon, DragValue, FontId, Id, Painter, Pos2, Rect, Sense, Shape,
    Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2, pos2, vec2,
};
use engine::plot::{tick_label, ticks};
use engine::worksheet::split_statements;
use engine::{PlotData, PlotSpec, RegionKind, RegionResult};

const MARGIN_L: f32 = 50.0;
const MARGIN_R: f32 = 10.0;
const MARGIN_T: f32 = 8.0;
const MARGIN_B: f32 = 24.0;
/// Height of the trace/range editor under a plot being edited.
pub const PANEL_H: f32 = 62.0;
pub const MIN_SIZE: Vec2 = vec2(180.0, 120.0);

pub fn trace_color(k: usize) -> Color32 {
    crate::palette::series(k)
}

/// The axes inside a plot drawn at canvas zoom `z`.
fn area_of(outer: Rect, z: f32) -> Rect {
    Rect::from_min_max(
        outer.min + vec2(MARGIN_L, MARGIN_T) * z,
        outer.max - vec2(MARGIN_R, MARGIN_B) * z,
    )
}

/// Data ↔ screen coordinates of one plot.
struct Mapping {
    area: Rect,
    x: [f64; 2],
    y: [f64; 2],
}

impl Mapping {
    fn to_screen(&self, p: [f64; 2]) -> Pos2 {
        let fx = (p[0] - self.x[0]) / (self.x[1] - self.x[0]);
        let fy = (p[1] - self.y[0]) / (self.y[1] - self.y[0]);
        // keep far-off points finite for f32 (the clip rect hides them)
        pos2(
            self.area.min.x + (fx.clamp(-1e4, 1e4) as f32) * self.area.width(),
            self.area.max.y - (fy.clamp(-1e4, 1e4) as f32) * self.area.height(),
        )
    }

    fn to_data(&self, s: Pos2) -> [f64; 2] {
        let fx = ((s.x - self.area.min.x) / self.area.width()) as f64;
        let fy = ((self.area.max.y - s.y) / self.area.height()) as f64;
        [
            self.x[0] + fx * (self.x[1] - self.x[0]),
            self.y[0] + fy * (self.y[1] - self.y[0]),
        ]
    }

    /// Data units per screen point, (x, y).
    fn per_point(&self) -> (f64, f64) {
        (
            (self.x[1] - self.x[0]) / self.area.width() as f64,
            (self.y[1] - self.y[0]) / self.area.height() as f64,
        )
    }
}

fn mapping(outer: Rect, spec: &PlotSpec, data: Option<&PlotData>, z: f32) -> Mapping {
    let y = data.map_or(
        [spec.y_min.unwrap_or(-1.0), spec.y_max.unwrap_or(1.0)],
        |d| d.y_range,
    );
    Mapping {
        area: area_of(outer, z),
        x: [spec.x_min, spec.x_max],
        y,
    }
}

/// Draw the whole plot (frame, grid, ticks, axes, traces, legend).
fn paint(
    painter: &Painter,
    outer: Rect,
    spec: &PlotSpec,
    data: Option<&PlotData>,
    visuals: &egui::Visuals,
    z: f32,
) {
    let m = mapping(outer, spec, data, z);
    let area = m.area;
    let dark = visuals.dark_mode;
    let text = visuals.text_color();
    let grid = if dark {
        Color32::from_gray(58)
    } else {
        Color32::from_gray(228)
    };
    let axis = if dark {
        Color32::from_gray(140)
    } else {
        Color32::from_gray(120)
    };
    let bg = if dark {
        Color32::from_gray(24)
    } else {
        Color32::WHITE
    };
    let font = FontId::proportional(11.0 * z);

    painter.rect_filled(area, 0, bg);
    let (xt, xstep) = ticks(
        m.x[0],
        m.x[1],
        (area.width() / (70.0 * z)).max(2.0) as usize,
    );
    let (yt, ystep) = ticks(
        m.y[0],
        m.y[1],
        (area.height() / (38.0 * z)).max(2.0) as usize,
    );
    for &x in &xt {
        let sx = m.to_screen([x, 0.0]).x;
        if spec.grid {
            painter.line_segment(
                [pos2(sx, area.min.y), pos2(sx, area.max.y)],
                Stroke::new(1.0, grid),
            );
        }
        painter.line_segment(
            [pos2(sx, area.max.y), pos2(sx, area.max.y + 3.0 * z)],
            Stroke::new(1.0, axis),
        );
        painter.text(
            pos2(sx, area.max.y + 5.0 * z),
            Align2::CENTER_TOP,
            tick_label(x, xstep),
            font.clone(),
            text,
        );
    }
    for &y in &yt {
        let sy = m.to_screen([0.0, y]).y;
        if spec.grid {
            painter.line_segment(
                [pos2(area.min.x, sy), pos2(area.max.x, sy)],
                Stroke::new(1.0, grid),
            );
        }
        painter.line_segment(
            [pos2(area.min.x - 3.0 * z, sy), pos2(area.min.x, sy)],
            Stroke::new(1.0, axis),
        );
        painter.text(
            pos2(area.min.x - 5.0 * z, sy),
            Align2::RIGHT_CENTER,
            tick_label(y, ystep),
            font.clone(),
            text,
        );
    }
    // axes through the origin
    if m.x[0] < 0.0 && m.x[1] > 0.0 {
        let sx = m.to_screen([0.0, 0.0]).x;
        painter.line_segment(
            [pos2(sx, area.min.y), pos2(sx, area.max.y)],
            Stroke::new(1.0, axis),
        );
    }
    if m.y[0] < 0.0 && m.y[1] > 0.0 {
        let sy = m.to_screen([0.0, 0.0]).y;
        painter.line_segment(
            [pos2(area.min.x, sy), pos2(area.max.x, sy)],
            Stroke::new(1.0, axis),
        );
    }
    painter.rect_stroke(area, 0, Stroke::new(1.0, axis), StrokeKind::Outside);

    let Some(data) = data else { return };
    let clipped = painter.with_clip_rect(area.intersect(painter.clip_rect()));
    for (k, t) in data.traces.iter().enumerate() {
        let color = trace_color(k);
        for seg in &t.segments {
            let mut pts: Vec<Pos2> = seg
                .iter()
                .map(|p| m.to_screen(*p))
                .filter(|p| p.is_finite())
                .collect();
            // repeated points make zero-length pieces, which the line drawing turns
            // into a black smear over the whole plot: keep one of each
            pts.dedup_by(|a, b| (*a - *b).length_sq() < 0.01);
            if t.line && pts.len() > 1 {
                clipped.add(Shape::line(
                    pts.clone(),
                    Stroke::new(1.8 * z.max(0.8), color),
                ));
            }
            if t.markers {
                let r = if t.line { 2.8 } else { 3.2 } * z;
                for p in pts {
                    clipped.circle_filled(p, r, color);
                }
            }
        }
    }

    if data.traces.is_empty() {
        painter.text(
            area.center(),
            Align2::CENTER_CENTER,
            "click, then type functions of x",
            font,
            visuals.weak_text_color(),
        );
    } else if spec.legend {
        let mut y = area.min.y + 6.0 * z;
        for (k, t) in data.traces.iter().enumerate() {
            let (label, color) = match &t.error {
                Some(e) => (format!("{}  ⚠ {e}", t.label), visuals.error_fg_color),
                None => (t.label.clone(), text),
            };
            let x = area.min.x + 8.0 * z;
            // the trace as 2-D math (x², fractions, roots); plain text if it does not parse
            let math = (t.error.is_none())
                .then(|| engine::parse_expression(&t.label).ok())
                .flatten()
                .map(|e| MathLayout::new(painter).expr(&e, 13.0 * z));
            let (size, draw): (Vec2, Box<dyn Fn(Pos2)>) = match math {
                Some(b) => {
                    let size = b.size();
                    let painter = painter.clone();
                    (
                        size,
                        Box::new(move |p: Pos2| b.paint(&painter, p + vec2(0.0, b.ascent), color)),
                    )
                }
                None => {
                    let galley =
                        painter.layout_no_wrap(label, FontId::proportional(12.0 * z), color);
                    let painter = painter.clone();
                    (
                        galley.size(),
                        Box::new(move |p: Pos2| painter.galley(p, galley.clone(), color)),
                    )
                }
            };
            let back = Rect::from_min_size(
                pos2(x - 3.0 * z, y - 1.0),
                vec2(size.x + 30.0 * z, size.y + 2.0),
            );
            painter.rect_filled(back, 2, bg.gamma_multiply(0.85));
            let mid = y + size.y / 2.0;
            if t.line {
                painter.line_segment(
                    [pos2(x, mid), pos2(x + 18.0 * z, mid)],
                    Stroke::new(2.2 * z.max(0.8), trace_color(k)),
                );
            }
            if t.markers {
                painter.circle_filled(pos2(x + 9.0 * z, mid), 3.2 * z, trace_color(k));
            }
            draw(pos2(x + 23.0 * z, y));
            y += size.y + 3.0 * z;
        }
    }
}

/// Scale text and widget sizes inside `ui` (controls drawn on the zoomed page).
fn scale_style(ui: &mut Ui, z: f32) {
    let style = ui.style_mut();
    for font in style.text_styles.values_mut() {
        font.size *= z;
    }
    let sp = &mut style.spacing;
    sp.item_spacing *= z;
    sp.button_padding *= z;
    sp.interact_size *= z;
    sp.icon_width *= z;
    sp.icon_width_inner *= z;
    sp.icon_spacing *= z;
}

impl VnomenApp {
    fn plot_spec_mut(&mut self, id: u64) -> Option<&mut PlotSpec> {
        match self.ws.region_mut(id).map(|r| &mut r.kind) {
            Some(RegionKind::Plot(spec)) => Some(spec),
            _ => None,
        }
    }

    /// The selected plot's spec and the y range shown now (for ribbon commands).
    pub(crate) fn selected_plot(&mut self) -> Option<(u64, [f64; 2])> {
        let id = self.selected?;
        let y = self
            .results
            .get(&id)
            .and_then(|r| r.plot.as_ref())
            .map(|d| d.y_range);
        let spec = self.plot_spec_mut(id)?;
        let y = y.unwrap_or([spec.y_min.unwrap_or(-1.0), spec.y_max.unwrap_or(1.0)]);
        Some((id, y))
    }

    /// Ribbon/keyboard: zoom the selected plot about its centre (`factor` < 1 zooms in).
    pub(crate) fn plot_zoom(&mut self, factor: f64) -> bool {
        let Some((id, y)) = self.selected_plot() else {
            return false;
        };
        let before = self.ws.clone();
        let Some(spec) = self.plot_spec_mut(id) else {
            return false;
        };
        let cx = (spec.x_min + spec.x_max) / 2.0;
        spec.zoom(factor, Some(cx), Some((y[0] + y[1]) / 2.0), y);
        self.push_undo(before);
        self.dirty = true;
        true
    }

    /// Apply `f` to the selected plot as one undo step; false when no plot is selected.
    pub(crate) fn plot_change(&mut self, f: impl FnOnce(&mut PlotSpec)) -> bool {
        let Some(id) = self.selected else {
            return false;
        };
        let before = self.ws.clone();
        let Some(spec) = self.plot_spec_mut(id) else {
            return false;
        };
        f(spec);
        self.push_undo(before);
        self.dirty = true;
        true
    }

    /// Insert → Plot: a new plot under the selected region (or at the end),
    /// plotting the selected function if it has one parameter.
    pub(crate) fn insert_plot(&mut self) {
        let trace =
            self.selected.and_then(
                |id| match &self.ws.regions.iter().find(|r| r.id == id)?.kind {
                    RegionKind::Math { source } => match engine::parse_statement(source) {
                        Ok(Some(engine::Stmt::FnDef { name, params, .. })) if params.len() == 1 => {
                            Some(name)
                        }
                        _ => None,
                    },
                    _ => None,
                },
            );
        self.stop_editing();
        self.prune_empty(None);
        let anchor = self.selected.and_then(|id| {
            let r = self.ws.regions.iter().find(|r| r.id == id)?;
            Some((
                r.x,
                self.region_rects.get(&id).map_or(r.y + 30.0, |rc| rc.max.y),
            ))
        });
        let (x, y) = match anchor {
            Some((x, bottom)) => (
                x,
                (bottom / crate::canvas::GRID).ceil() * crate::canvas::GRID + 20.0,
            ),
            None => (
                0.0,
                self.region_rects
                    .values()
                    .map(|r| r.max.y + 20.0)
                    .fold(0.0, f32::max),
            ),
        };
        let spec = PlotSpec {
            traces: trace.into_iter().collect(),
            ..PlotSpec::default()
        };
        let spot = Rect::from_min_size(pos2(x, y), vec2(spec.width, spec.height + PANEL_H));
        let before = self.ws.clone();
        if self.region_rects.values().any(|r| r.intersects(spot)) {
            let shift = spec.height + PANEL_H;
            for r in self.ws.regions.iter_mut().filter(|r| r.y >= y - 1.0) {
                r.y += shift;
            }
        }
        let id = self.ws.add_plot(x, y, spec);
        self.push_undo(before);
        self.start_plot_edit(id);
        self.focus_next = Some(id);
        self.dirty = true;
    }

    /// Screenshots (`VNOMEN_EDIT=plot`): open the editor of plot `id`.
    pub(crate) fn insert_plot_edit_for_shot(&mut self, id: u64) {
        self.start_plot_edit(id);
    }

    fn start_plot_edit(&mut self, id: u64) {
        self.group.clear();
        self.stop_editing();
        self.prune_empty(Some(id));
        self.edit_snapshot = Some(self.ws.clone());
        self.editing = Some(id);
        self.selected = Some(id);
        self.plot_text = None;
    }

    /// Draw plot region `id` and handle its mouse input; returns its page rect.
    pub(crate) fn plot_region_ui(
        &mut self,
        ui: &mut Ui,
        id: u64,
        top_left: Pos2,
        spec: &PlotSpec,
        result: Option<&RegionResult>,
    ) -> Rect {
        let z = self.canvas_zoom;
        let outer = Rect::from_min_size(top_left, vec2(spec.width, spec.height).max(MIN_SIZE) * z);
        let data = result.and_then(|r| r.plot.as_ref());
        let map = mapping(outer, spec, data, z);
        paint(ui.painter(), outer, spec, data, ui.visuals(), z);

        let editing = self.editing == Some(id);
        let selected = self.is_selected(id);
        let resp = ui.interact(outer, self.wid("vnomen-plot", id), Sense::click_and_drag());
        if !self.printing && !editing {
            resp.context_menu(|ui| self.region_clip_menu(ui, id));
        }
        let handle = Rect::from_min_size(outer.max - vec2(12.0, 12.0), vec2(12.0, 12.0));
        let hresp = ui.interact(handle, self.wid("vnomen-plot-size", id), Sense::drag());

        let weak = ui.visuals().weak_text_color();
        if editing {
            ui.painter().rect_stroke(
                outer.expand(1.0),
                3,
                Stroke::new(1.5, crate::palette::accent()),
                StrokeKind::Outside,
            );
        } else if selected {
            ui.painter().rect_stroke(
                outer,
                2,
                Stroke::new(1.2, crate::palette::accent()),
                StrokeKind::Inside,
            );
        } else if resp.hovered() || hresp.hovered() {
            ui.painter().rect_stroke(
                outer,
                2,
                Stroke::new(1.0, weak.gamma_multiply(0.5)),
                StrokeKind::Inside,
            );
        }
        if selected || hresp.hovered() {
            let c = if hresp.hovered() {
                crate::palette::accent()
            } else {
                weak
            };
            for k in [4.0, 8.0] {
                ui.painter().line_segment(
                    [outer.max - vec2(k, 1.5), outer.max - vec2(1.5, k)],
                    Stroke::new(1.2, c),
                );
            }
        }

        // ── resize from the corner ──
        if hresp.hovered() || hresp.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeNwSe);
        }
        if hresp.drag_started() {
            self.drag_snapshot = Some(self.ws.clone());
        }
        if hresp.dragged() {
            let d = hresp.drag_delta();
            if let Some(s) = self.plot_spec_mut(id) {
                s.width = (s.width + d.x / z).max(MIN_SIZE.x);
                s.height = (s.height + d.y / z).max(MIN_SIZE.y);
            }
        }
        if hresp.drag_stopped() {
            if let Some(s) = self.plot_spec_mut(id) {
                s.width = (s.width / crate::canvas::GRID).round() * crate::canvas::GRID;
                s.height = (s.height / crate::canvas::GRID).round() * crate::canvas::GRID;
            }
            self.finish_drag();
        }

        // ── pan (inside the axes) or move (on the margin) ──
        let in_area = |p: Option<Pos2>| p.is_some_and(|p| map.area.contains(p));
        if resp.drag_started() {
            self.plot_pan = in_area(resp.interact_pointer_pos());
            if self.plot_pan {
                self.drag_snapshot = Some(self.ws.clone());
                self.selected = Some(id);
                self.group.clear();
            } else {
                self.begin_move(id);
            }
        }
        if resp.dragged() {
            let d = resp.drag_delta();
            if self.plot_pan {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                let (px, py) = map.per_point();
                let y = map.y;
                if let Some(s) = self.plot_spec_mut(id) {
                    s.pan(-d.x as f64 * px, d.y as f64 * py, y);
                }
                self.dirty = true;
            } else {
                let alt = ui.input(|i| i.modifiers.alt);
                ui.ctx().set_cursor_icon(if alt {
                    CursorIcon::Copy
                } else {
                    CursorIcon::Move
                });
                self.move_by(d / z);
            }
        } else if resp.hovered() && !hresp.hovered() {
            let icon = if in_area(resp.hover_pos()) {
                CursorIcon::Grab
            } else {
                CursorIcon::Move
            };
            ui.ctx().set_cursor_icon(icon);
        }
        if resp.drag_stopped() {
            if self.plot_pan {
                self.finish_drag();
            } else {
                let alt = ui.input(|i| i.modifiers.alt);
                self.end_move(alt);
            }
        }

        // ── wheel zoom (selected plot only, so the page still scrolls) ──
        if (selected || editing)
            && let Some(p) = resp.hover_pos().filter(|p| map.area.contains(*p))
        {
            let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let factor = (-(scroll as f64) * 0.0025).exp() / zoom as f64;
            if (factor - 1.0).abs() > 1e-6 {
                let [cx, cy] = map.to_data(p);
                let (shift, ctrl) = ui.input(|i| (i.modifiers.shift, i.modifiers.command));
                let y = map.y;
                if let Some(s) = self.plot_spec_mut(id) {
                    // Shift: x only; Ctrl: y only
                    s.zoom(factor, (!ctrl).then_some(cx), (!shift).then_some(cy), y);
                }
                ui.ctx().input_mut(|i| {
                    i.smooth_scroll_delta = Vec2::ZERO;
                });
                self.plot_wheel = true;
                self.dirty = true;
            }
        }

        if resp.double_clicked() {
            if let Some(s) = self.plot_spec_mut(id) {
                (s.y_min, s.y_max) = (None, None);
            }
            self.dirty = true;
        } else if resp.clicked() && !editing {
            self.start_plot_edit(id);
        }

        let mut rect = outer;
        if editing {
            rect = rect.union(self.plot_panel_ui(ui, id, outer));
        }
        rect
    }

    pub(crate) fn finish_drag(&mut self) {
        if let Some(before) = self.drag_snapshot.take()
            && before.regions != self.ws.regions
            && self.edit_snapshot.is_none()
        {
            self.push_undo(before);
        }
        self.dirty = true;
    }

    /// Traces and ranges of the plot being edited, in a strip under it.
    fn plot_panel_ui(&mut self, ui: &mut Ui, id: u64, outer: Rect) -> Rect {
        let Some(spec) = self.plot_spec_mut(id).cloned() else {
            return outer;
        };
        // the strip belongs to the page, so it zooms with it
        let z = self.canvas_zoom;
        let panel = Rect::from_min_size(
            outer.left_bottom() + vec2(0.0, 6.0 * z),
            vec2(spec.width.max(380.0), PANEL_H) * z,
        );
        let fill = ui.visuals().extreme_bg_color;
        ui.painter().rect(
            panel,
            3,
            fill,
            Stroke::new(1.0, crate::palette::accent().gamma_multiply(0.6)),
            StrokeKind::Inside,
        );

        let mut buf = match &self.plot_text {
            Some((pid, text)) if *pid == id => text.clone(),
            _ => spec.traces.join("; "),
        };
        let mut new = spec.clone();
        let focus = self.focus_next == Some(id);
        ui.scope_builder(UiBuilder::new().max_rect(panel.shrink2(vec2(8.0, 5.0) * z)), |ui| {
            scale_style(ui, z);
            ui.spacing_mut().item_spacing.y = 5.0 * z;
            ui.horizontal(|ui| {
                ui.label("y =").on_hover_text("Functions of x, separated by ';' — e.g. sin(x); x^2/10; f — or a matrix of points");
                let w = ui.available_width();
                let te = ui.add(
                    TextEdit::singleline(&mut buf)
                        .id(Id::unique(("vnomen-plot-traces", id)))
                        .hint_text("sin(x); x^2/10; f")
                        .desired_width(w),
                );
                if focus {
                    te.request_focus();
                }
                if te.changed() {
                    new.traces =
                        split_statements(&buf).into_iter().map(str::trim).filter(|t| !t.is_empty()).map(String::from).collect();
                }
            });
            ui.horizontal(|ui| {
                let speed = ((spec.x_max - spec.x_min).abs() * 0.005).max(1e-9);
                ui.label("x from");
                ui.add(DragValue::new(&mut new.x_min).speed(speed).max_decimals(6));
                ui.label("to");
                ui.add(DragValue::new(&mut new.x_max).speed(speed).max_decimals(6));
                ui.separator();
                let mut auto = new.y_min.is_none() && new.y_max.is_none();
                if ui.checkbox(&mut auto, "auto y").on_hover_text("Fit y to the curves (double-click the plot)").changed() {
                    if auto {
                        (new.y_min, new.y_max) = (None, None);
                    } else {
                        let y = self.results.get(&id).and_then(|r| r.plot.as_ref()).map_or([-1.0, 1.0], |d| d.y_range);
                        (new.y_min, new.y_max) = (Some(y[0]), Some(y[1]));
                    }
                }
                if let (Some(mut a), Some(mut b)) = (new.y_min, new.y_max) {
                    let speed = ((b - a).abs() * 0.005).max(1e-9);
                    ui.label("y from");
                    ui.add(DragValue::new(&mut a).speed(speed).max_decimals(6));
                    ui.label("to");
                    ui.add(DragValue::new(&mut b).speed(speed).max_decimals(6));
                    (new.y_min, new.y_max) = (Some(a), Some(b));
                }
            });
        });
        if focus {
            self.focus_next = None;
        }
        if new.x_max <= new.x_min {
            new.x_max = new.x_min + (spec.x_max - spec.x_min).abs().max(1e-6);
        }
        if let (Some(a), Some(b)) = (new.y_min, new.y_max)
            && b <= a
        {
            new.y_max = Some(a + 1e-6_f64.max((a.abs()) * 1e-6));
        }
        if new != spec {
            if let Some(s) = self.plot_spec_mut(id) {
                *s = new;
            }
            self.dirty = true;
        }
        self.plot_text = Some((id, buf));
        panel
    }
}
