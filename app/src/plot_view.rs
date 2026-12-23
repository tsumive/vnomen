//! Plot regions on the page: axes, grid, ticks, traces and legend, drawn with
//! the egui painter (vector, sharp at any zoom). A selected plot zooms with the
//! mouse wheel; drag inside the axes to pan, drag the margin to move the plot,
//! drag the corner to resize, double-click to fit y. While a plot is being
//! edited, a strip under it holds its traces and ranges.

use crate::VnomenApp;
use crate::dialogs::Ticks as _;
use crate::math_render::MathLayout;
use crate::{icons, menu};
use eframe::egui::epaint::TextShape;
use eframe::egui::{
    self, Align2, Color32, CursorIcon, DragValue, FontId, Id, Painter, Pos2, Rect, Sense, Shape,
    Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2, pos2, vec2,
};
use engine::axis::{Align, Axes, Axis, Frame, Label, LineKind, NUMBER_SIZE, TITLE_SIZE};
use engine::plot::{RIGHT_AXIS, TraceStyle};
use engine::worksheet::split_statements;
use engine::{PlotData, PlotSpec, RegionKind, RegionResult};

/// Height of the trace/range editor under a plot being edited.
pub const PANEL_H: f32 = 62.0;
pub const MIN_SIZE: Vec2 = vec2(180.0, 120.0);

pub fn trace_color(k: usize) -> Color32 {
    crate::palette::series(k)
}

/// A plot as laid out on the screen: the engine's [`Frame`] at a place and zoom.
struct Placed {
    frame: Frame,
    at: Pos2,
    z: f32,
}

impl Placed {
    fn new(outer: Rect, spec: &PlotSpec, data: Option<&PlotData>, z: f32) -> Self {
        let size = outer.size() / z;
        Self {
            frame: Frame::new(spec, data, size.x as f64, size.y as f64),
            at: outer.min,
            z,
        }
    }

    fn pos(&self, [x, y]: [f64; 2]) -> Pos2 {
        self.at + vec2(x as f32, y as f32) * self.z
    }

    /// The rectangle inside the axes.
    fn area(&self) -> Rect {
        let [l, t, r, b] = self.frame.area;
        Rect::from_min_max(self.pos([l, t]), self.pos([r, b]))
    }

    /// Where a screen point is along the axes: x to the right, y upwards, 0 to 1.
    fn along(&self, p: Pos2) -> (f64, f64) {
        let a = self.area();
        (
            ((p.x - a.min.x) / a.width()) as f64,
            ((a.max.y - p.y) / a.height()) as f64,
        )
    }
}

/// Draw the whole plot (frame, grid, ticks, axes, traces, legend).
fn paint(
    painter: &Painter,
    placed: &Placed,
    spec: &PlotSpec,
    data: Option<&PlotData>,
    visuals: &egui::Visuals,
) {
    let z = placed.z;
    let area = placed.area();
    let dark = visuals.dark_mode;
    let text = visuals.text_color();
    let (grid, fine, axis, bg) = if dark {
        (58, 40, 140, Color32::from_gray(24))
    } else {
        (228, 241, 120, Color32::WHITE)
    };
    let font = FontId::proportional(NUMBER_SIZE as f32 * z);

    painter.rect_filled(area, 0, bg);
    for (kind, a, b) in &placed.frame.lines {
        let gray = match kind {
            LineKind::Grid => grid,
            LineKind::Fine => fine,
            LineKind::Axis => axis,
        };
        painter.line_segment(
            [placed.pos(*a), placed.pos(*b)],
            Stroke::new(1.0, Color32::from_gray(gray)),
        );
    }
    painter.rect_stroke(
        area,
        0,
        Stroke::new(1.0, Color32::from_gray(axis)),
        StrokeKind::Outside,
    );
    for l in placed.frame.labels.iter().filter(|l| l.trace.is_none()) {
        paint_label(painter, placed, l, text);
    }

    let Some(data) = data else { return };
    let clipped = painter.with_clip_rect(area.intersect(painter.clip_rect()));
    for (k, t) in data.traces.iter().enumerate() {
        let color = trace_color(k);
        for seg in &t.segments {
            let mut pts: Vec<Pos2> = seg
                .iter()
                .map(|p| placed.pos(placed.frame.place(*p, t.right)))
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

    for l in &placed.frame.labels {
        if let Some(k) = l.trace {
            paint_label(painter, placed, l, trace_color(k));
        }
    }

    if spec.legend {
        let mut y = area.min.y + 6.0 * z;
        for (k, t) in data.traces.iter().enumerate() {
            let (label, color) = match &t.error {
                Some(e) => (format!("{}  ⚠ {e}", t.label), visuals.error_fg_color),
                None if t.right => (format!("{}{RIGHT_AXIS}", t.label), text),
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
                    let math = b.size();
                    let painter = painter.clone();
                    // which axis it reads on, after the formula
                    let side = t.right.then(|| {
                        painter.layout_no_wrap(
                            RIGHT_AXIS.trim().to_string(),
                            font.clone(),
                            visuals.weak_text_color(),
                        )
                    });
                    let gap = 5.0 * z;
                    let size = side.as_ref().map_or(math, |g| {
                        vec2(math.x + gap + g.size().x, math.y.max(g.size().y))
                    });
                    (
                        size,
                        Box::new(move |p: Pos2| {
                            b.paint(&painter, p + vec2(0.0, b.ascent), color);
                            if let Some(g) = &side {
                                let y = (size.y - g.size().y) / 2.0;
                                painter.galley(p + vec2(math.x + gap, y), g.clone(), color);
                            }
                        }),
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

fn paint_label(painter: &Painter, placed: &Placed, l: &Label, color: Color32) {
    let size = if l.title { TITLE_SIZE } else { NUMBER_SIZE } as f32 * placed.z;
    let anchor = match l.align {
        Align::Start => Align2::LEFT_CENTER,
        Align::Middle => Align2::CENTER_CENTER,
        Align::End => Align2::RIGHT_CENTER,
    };
    let at = placed.pos(l.at);
    if !l.upright {
        painter.text(at, anchor, &l.text, FontId::proportional(size), color);
        return;
    }
    let galley = painter.layout_no_wrap(l.text.clone(), FontId::proportional(size), color);
    let turned = TextShape::new(at - galley.size() / 2.0, galley, color)
        .with_angle_and_anchor(-std::f32::consts::FRAC_PI_2, Align2::CENTER_CENTER);
    painter.add(turned);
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

    /// The axes of plot `id` as shown now.
    fn plot_axes(&self, id: u64) -> Option<Axes> {
        let region = self.ws.regions.iter().find(|r| r.id == id)?;
        let RegionKind::Plot(spec) = &region.kind else {
            return None;
        };
        let data = self.results.get(&id).and_then(|r| r.plot.as_ref());
        Some(Axes::of(spec, data))
    }

    /// Ribbon/keyboard: zoom the selected plot about its centre (`factor` < 1 zooms in).
    pub(crate) fn plot_zoom(&mut self, factor: f64) -> bool {
        let Some(axes) = self.selected.and_then(|id| self.plot_axes(id)) else {
            return false;
        };
        self.plot_change(|s| s.zoom(&axes, factor, Some(0.5), Some(0.5)))
    }

    /// Put the selected plot on the clipboard as a picture, as Word gets it.
    pub(crate) fn copy_plot_picture(&mut self) {
        let picture = self.selected.and_then(|id| {
            let region = self.ws.regions.iter().find(|r| r.id == id)?;
            let RegionKind::Plot(spec) = &region.kind else {
                return None;
            };
            let data = self.results.get(&id)?.plot.as_ref()?;
            let svg = engine::plot::to_svg(spec, data);
            crate::svg_png::svg_to_png(&svg, spec.width.max(120.0), spec.height.max(90.0))
        });
        let Some(png) = picture else {
            self.status = "Select a plot first".into();
            return;
        };
        self.status = match crate::pictures::copy_png(&png) {
            Ok(()) => "Plot copied as a picture".into(),
            Err(e) => format!("clipboard: {e}"),
        };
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

    /// Where a new plot or table goes: under the selected region, or at the end.
    pub(crate) fn spot_below_selection(&self) -> Pos2 {
        let grid = crate::canvas::GRID;
        let selected = self
            .selected
            .and_then(|id| self.ws.regions.iter().find(|r| r.id == id));
        match selected {
            Some(r) => {
                let bottom = self
                    .region_rects
                    .get(&r.id)
                    .map_or(r.y + 30.0, |rc| rc.max.y);
                pos2(r.x, (bottom / grid).ceil() * grid + 20.0)
            }
            None => {
                let bottom = self.region_rects.values().map(|r| r.max.y + 20.0);
                pos2(0.0, (bottom.fold(0.0, f32::max) / grid).ceil() * grid)
            }
        }
    }

    /// Make room for a new region in `spot`: when something is there, it and
    /// everything below move down.
    pub(crate) fn clear_spot(&mut self, spot: Rect) {
        if self.region_rects.values().any(|r| r.intersects(spot)) {
            for r in self.ws.regions.iter_mut() {
                if r.y >= spot.min.y - 1.0 {
                    r.y += spot.height();
                }
            }
        }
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
        let at = self.spot_below_selection();
        let spec = PlotSpec {
            traces: trace.into_iter().collect(),
            ..PlotSpec::default()
        };
        let before = self.ws.clone();
        self.clear_spot(Rect::from_min_size(
            at,
            vec2(spec.width, spec.height + PANEL_H),
        ));
        let id = self.ws.add_plot(at.x, at.y, spec);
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
        let placed = Placed::new(outer, spec, data, z);
        let area = placed.area();
        // new axes: on their way (only drawn; the mouse works on the new ones)
        let moving = data.filter(|_| !self.printing).and_then(|d| {
            let held = ui.input(|i| {
                i.pointer.any_down() || i.smooth_scroll_delta != Vec2::ZERO || i.zoom_delta() != 1.0
            });
            self.motion.plot(ui.ctx(), id, &placed.frame.axes, d, held)
        });
        if let Some((axes, old)) = moving {
            let mut shown = spec.clone();
            (shown.x_min, shown.x_max) = (axes.x.min, axes.x.max);
            (shown.y_min, shown.y_max) = (Some(axes.y.min), Some(axes.y.max));
            if let Some(y2) = axes.y2 {
                (shown.y2_min, shown.y2_max) = (Some(y2.min), Some(y2.max));
            }
            let data = old.as_ref().or(data);
            let placed = Placed::new(outer, &shown, data, z);
            paint(ui.painter(), &placed, &shown, data, ui.visuals());
        } else {
            paint(ui.painter(), &placed, spec, data, ui.visuals());
        }
        // what to do with an empty plot: not on paper
        if !self.printing && data.is_some_and(|d| d.traces.is_empty()) {
            ui.painter().text(
                area.center(),
                Align2::CENTER_CENTER,
                "click, then type functions of x",
                FontId::proportional(11.0 * z),
                ui.visuals().weak_text_color(),
            );
        }

        let editing = self.editing == Some(id);
        let selected = self.is_selected(id);
        let resp = ui.interact(outer, self.wid("vnomen-plot", id), Sense::click_and_drag());
        if !self.printing && !editing {
            self.region_menu(&resp, id, |app, ui| {
                let choose = |app: &mut Self| {
                    app.group.clear();
                    app.selected = Some(id);
                };
                if menu::item(ui, icons::OPTIONS, "Plot options…", "").clicked() {
                    choose(app);
                    app.plot_options.open = true;
                }
                if menu::item(ui, icons::PICTURE, "Copy as picture", "").clicked() {
                    choose(app);
                    app.copy_plot_picture();
                }
                menu::separator(ui);
            });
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
        let in_area = |p: Option<Pos2>| p.is_some_and(|p| area.contains(p));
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
                let axes = placed.frame.axes;
                if let Some(s) = self.plot_spec_mut(id) {
                    let (tx, ty) = (-d.x / area.width(), d.y / area.height());
                    s.pan(&axes, tx as f64, ty as f64);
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
            && let Some(p) = resp.hover_pos().filter(|p| area.contains(*p))
        {
            let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let factor = (-(scroll as f64) * 0.0025).exp() / zoom as f64;
            if (factor - 1.0).abs() > 1e-6 {
                let (tx, ty) = placed.along(p);
                let (shift, ctrl) = ui.input(|i| (i.modifiers.shift, i.modifiers.command));
                let axes = placed.frame.axes;
                if let Some(s) = self.plot_spec_mut(id) {
                    // Shift: x only; Ctrl: y only
                    s.zoom(&axes, factor, (!ctrl).then_some(tx), (!shift).then_some(ty));
                }
                ui.ctx().input_mut(|i| {
                    i.smooth_scroll_delta = Vec2::ZERO;
                });
                self.plot_wheel = true;
                self.dirty = true;
            }
        }

        if !editing && self.shift_click(&resp, id) {
            // added to the selection, not opened
        } else if resp.double_clicked() {
            if let Some(s) = self.plot_spec_mut(id) {
                s.fit();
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
            vec2(spec.width.max(460.0), PANEL_H) * z,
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
                if ui
                    .button("Options…")
                    .on_hover_text("Axis titles and units, log scales, a second y-axis, names of points")
                    .clicked()
                {
                    self.plot_options.open = true;
                }
                ui.separator();
                let mut auto = new.y_min.is_none() && new.y_max.is_none();
                if ui.tick(&mut auto, "auto y").on_hover_text("Fit y to the curves (double-click the plot)").changed() {
                    if auto {
                        new.fit();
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

/// The Plot options window: what does not fit in the strip under a plot.
#[derive(Default)]
pub(crate) struct PlotOptions {
    pub open: bool,
    /// When the last change was made here (see `UNDO_PAUSE`).
    changed_at: Option<f64>,
}

impl VnomenApp {
    pub(crate) fn plot_options_window(&mut self, ctx: &egui::Context) {
        if !self.plot_options.open {
            return;
        }
        let mut open = true;
        let plot = self
            .selected
            .and_then(|id| Some((id, self.plot_spec_mut(id)?.clone())));
        let axes = plot.as_ref().and_then(|(id, _)| self.plot_axes(*id));
        let errors = plot
            .as_ref()
            .and_then(|(id, _)| self.results.get(id)?.error.as_ref())
            .map(|e| e.message.clone());
        let mut copy = false;
        let mut new = plot.as_ref().map(|p| p.1.clone());
        crate::dialogs::tool_window(ctx, self.canvas_rect, "Plot options", 560.0)
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                let (Some(spec), Some(axes)) = (&mut new, axes) else {
                    ui.weak("Select a plot to change it.");
                    return;
                };
                axes_ui(ui, spec, &axes);
                ui.add_space(8.0);
                ui.separator();
                traces_ui(ui, spec);
                ui.add_space(6.0);
                if let Some(e) = errors {
                    ui.add(
                        egui::Label::new(egui::RichText::new(e).color(ui.visuals().error_fg_color))
                            .wrap(),
                    );
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.tick(&mut spec.grid, "Grid");
                    ui.tick(&mut spec.legend, "Legend");
                    copy = ui
                        .button("Copy as picture")
                        .on_hover_text("For Word, PowerPoint, e-mail and other programs")
                        .clicked();
                });
            });
        if let (Some((id, before)), Some(new)) = (plot, new)
            && new != before
        {
            let now = ctx.input(|i| i.time);
            let last = self.plot_options.changed_at.replace(now);
            // while the plot is being edited, its edit is one undo step already
            if self.edit_snapshot.is_none()
                && last.is_none_or(|t| now - t > crate::pages::UNDO_PAUSE)
            {
                self.push_undo(self.ws.clone());
            }
            if let Some(s) = self.plot_spec_mut(id) {
                *s = new;
            }
            self.dirty = true;
        }
        if copy {
            self.copy_plot_picture();
        }
        self.plot_options.open = open;
        if !open {
            self.plot_options.changed_at = None;
        }
    }
}

/// Title, unit, scale and range of each axis.
fn axes_ui(ui: &mut Ui, s: &mut PlotSpec, axes: &Axes) {
    egui::Grid::new("vnomen-plot-axes")
        .num_columns(5)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            for head in ["", "Title", "Unit", "Scale", "Range"] {
                ui.strong(head);
            }
            ui.end_row();
            let text = |ui: &mut Ui, v: &mut String, w: f32, hint: &str| {
                ui.add_sized([w, 20.0], TextEdit::singleline(v).hint_text(hint));
            };
            let number = |ui: &mut Ui, v: &mut f64, axis: &Axis| {
                let speed = if axis.log {
                    v.abs() * 0.02
                } else {
                    (axis.max - axis.min).abs() * 0.005
                };
                ui.add(DragValue::new(v).speed(speed.max(1e-9)).max_decimals(6));
            };
            // x: always a fixed range
            ui.label("x");
            text(ui, &mut s.x_title, 170.0, "");
            text(ui, &mut s.x_unit, 70.0, "e.g. m");
            if ui.tick(&mut s.x_log, "log").changed() && s.x_log && s.x_min <= 0.0 {
                // a log scale starts above zero
                s.x_max = if s.x_max > 0.0 { s.x_max } else { 100.0 };
                s.x_min = s.x_max / 1000.0;
            }
            ui.horizontal(|ui| {
                number(ui, &mut s.x_min, &axes.x);
                ui.label("to");
                number(ui, &mut s.x_max, &axes.x);
                if s.x_max <= s.x_min {
                    s.x_max = s.x_min + (axes.x.max - axes.x.min).abs().max(1e-6);
                }
            });
            ui.end_row();
            let has_right = s.right.contains(&true);
            let rows = [
                (
                    "y",
                    &mut s.y_title,
                    &mut s.y_unit,
                    &mut s.y_log,
                    &mut s.y_min,
                    &mut s.y_max,
                    Some(axes.y),
                ),
                (
                    "right",
                    &mut s.y2_title,
                    &mut s.y2_unit,
                    &mut s.y2_log,
                    &mut s.y2_min,
                    &mut s.y2_max,
                    axes.y2,
                ),
            ];
            for (name, title, unit, log, lo, hi, axis) in rows {
                if name == "right" && !has_right {
                    continue;
                }
                ui.label(name);
                text(ui, title, 170.0, "");
                text(ui, unit, 70.0, "e.g. kN*m");
                if ui.tick(log, "log").changed() {
                    (*lo, *hi) = (None, None);
                }
                ui.horizontal(|ui| {
                    let mut auto = lo.is_none() || hi.is_none();
                    let shown = axis.map_or([-1.0, 1.0], |a| [a.min, a.max]);
                    if ui
                        .tick(&mut auto, "auto")
                        .on_hover_text("Fit to the curves")
                        .changed()
                    {
                        (*lo, *hi) = if auto {
                            (None, None)
                        } else {
                            (Some(shown[0]), Some(shown[1]))
                        };
                    }
                    if let (Some(a), Some(b), Some(axis)) = (lo.as_mut(), hi.as_mut(), &axis) {
                        number(ui, a, axis);
                        ui.label("to");
                        number(ui, b, axis);
                        if *b <= *a {
                            *b = *a + 1e-6_f64.max(a.abs() * 1e-6);
                        }
                    }
                });
                ui.end_row();
            }
        });
    ui.weak("With a unit, x carries it in the formulas and the ranges are in it.");
}

/// How each trace is drawn, its axis, and the names of its points.
fn traces_ui(ui: &mut Ui, s: &mut PlotSpec) {
    if s.traces.is_empty() {
        ui.weak("No traces yet: click the plot and type functions of x.");
        return;
    }
    egui::ScrollArea::vertical()
        .max_height(220.0)
        .show(ui, |ui| {
            egui::Grid::new("vnomen-plot-traces-options")
                .num_columns(4)
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    for head in ["Trace", "Drawn as", "Axis", "Names of points"] {
                        ui.strong(head);
                    }
                    ui.end_row();
                    for k in 0..s.traces.len() {
                        ui.scope(|ui| {
                            ui.set_max_width(130.0);
                            let name = egui::RichText::new(&s.traces[k]).color(trace_color(k));
                            ui.add(egui::Label::new(name).truncate());
                        });
                        let mut style = s.style(k);
                        egui::ComboBox::from_id_salt(("vnomen-trace-style", k))
                            .selected_text(style.label())
                            .width(120.0)
                            .show_ui(ui, |ui| {
                                for t in TraceStyle::ALL {
                                    ui.selectable_value(&mut style, t, t.label());
                                }
                            });
                        if style != s.style(k) {
                            s.set_style(Some(k), style);
                        }
                        let mut right = s.is_right(k);
                        if ui
                            .tick(&mut right, "right")
                            .on_hover_text("Read this trace on a second y-axis at the right")
                            .changed()
                        {
                            s.set_right(k, right);
                        }
                        let mut names = s.labels_of(k).to_string();
                        if ui
                            .add_sized(
                                [170.0, 20.0],
                                TextEdit::singleline(&mut names).hint_text("LC1; LC2; LC3"),
                            )
                            .on_hover_text(
                                "For a trace of data points: a name beside each, ';' between them",
                            )
                            .changed()
                        {
                            s.set_labels(k, names);
                        }
                        ui.end_row();
                    }
                });
        });
}
