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
    self, Align2, Color32, CursorIcon, DragValue, FontFamily, FontId, Id, Mesh, Painter, Pos2,
    Rect, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2, pos2, vec2,
};
use engine::axis::{Align, Axes, Axis, Frame, Label, LineKind, NUMBER_SIZE};
use engine::plot::{RIGHT_AXIS, TraceStyle};
use engine::surface::{Item, Paint, Picture, PlotForm, SurfaceOptions};
use engine::worksheet::split_statements;
use engine::{PlotData, PlotSpec, RegionKind, RegionResult, TextStyle};
use std::sync::Arc;

/// Height of the trace/range editor under a plot being edited.
pub const PANEL_H: f32 = 62.0;
pub const MIN_SIZE: Vec2 = vec2(180.0, 120.0);

pub fn trace_color(k: usize) -> Color32 {
    crate::palette::series(k)
}

/// A plot as laid out on the screen: the engine's [`Frame`] at a place and zoom.
struct Placed {
    /// Of the region.
    id: u64,
    frame: Frame,
    at: Pos2,
    z: f32,
    /// Of the axis titles and of the numbers.
    fonts: [FontId; 2],
}

impl Placed {
    fn new(
        id: u64,
        outer: Rect,
        spec: &PlotSpec,
        data: Option<&PlotData>,
        z: f32,
        [title, number]: [FontFamily; 2],
    ) -> Self {
        let font = |t: bool, family| FontId::new(spec.text_size(t) as f32 * z, family);
        let size = outer.size() / z;
        Self {
            id,
            frame: Frame::new(spec, data, size.x as f64, size.y as f64),
            at: outer.min,
            z,
            fonts: [font(true, title), font(false, number)],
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

    let space = spec.form == PlotForm::Surface;
    if !space {
        painter.rect_filled(area, 0, bg);
    }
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
    if !spec.form.is_curve() {
        let picture = picture(painter.ctx(), placed, spec, data);
        let look = |p: Paint| match p {
            Paint::Grid => Color32::from_gray(grid),
            Paint::Axis => Color32::from_gray(axis),
            Paint::Text => text,
            Paint::Rgb([r, g, b]) => Color32::from_rgb(r, g, b),
        };
        let inside = painter.with_clip_rect(area.intersect(painter.clip_rect()));
        paint_items(&inside, placed, &picture.inside, look);
        paint_items(painter, placed, &picture.scale, look);
    }
    if !space {
        painter.rect_stroke(
            area,
            0,
            Stroke::new(1.0, Color32::from_gray(axis)),
            StrokeKind::Outside,
        );
    }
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
                vec2(
                    size.x + if spec.form.is_curve() { 30.0 } else { 6.0 } * z,
                    size.y + 2.0,
                ),
            );
            if !space {
                painter.rect_filled(back, 2, bg.gamma_multiply(0.85));
            }
            let mid = y + size.y / 2.0;
            if !spec.form.is_curve() {
                // the colours are on the scale
                draw(pos2(x, y));
                y += size.y + 3.0 * z;
                continue;
            }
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

/// A finished picture, and what it was made from.
#[derive(Clone)]
struct Finished {
    spec: PlotSpec,
    mesh: Arc<engine::surface::Mesh>,
    area: [f64; 4],
    picture: Arc<Picture>,
}

/// The picture of a surface or contour plot: the last one while nothing in it
/// has changed (contours of a fine mesh take some milliseconds).
fn picture(
    ctx: &egui::Context,
    placed: &Placed,
    spec: &PlotSpec,
    data: Option<&PlotData>,
) -> Arc<Picture> {
    let draw = || Arc::new(engine::surface::draw(spec, data, &placed.frame));
    let Some(mesh) = data.and_then(|d| d.mesh.as_ref()) else {
        return draw();
    };
    let key = Id::unique(("vnomen-picture", placed.id));
    let last = ctx.data(|d| d.get_temp::<Finished>(key));
    if let Some(l) = last
        && Arc::ptr_eq(&l.mesh, mesh)
        && l.area == placed.frame.area
        && l.spec == *spec
    {
        return l.picture;
    }
    let picture = draw();
    let finished = Finished {
        spec: spec.clone(),
        mesh: mesh.clone(),
        area: placed.frame.area,
        picture: picture.clone(),
    };
    ctx.data_mut(|d| d.insert_temp(key, finished));
    picture
}

/// Draw the pieces of a surface or contour plot, back to front.
fn paint_items(
    painter: &Painter,
    placed: &Placed,
    items: &[Item],
    look: impl Fn(Paint) -> Color32,
) {
    // neighbouring pieces in one mesh, without soft edges that would show as hairlines
    let mut fills = Mesh::default();
    for item in items {
        if let Item::Fill { pts, rgb, edge } = item {
            let color = look(Paint::Rgb(*rgb));
            let first = fills.vertices.len() as u32;
            let pts: Vec<Pos2> = pts.iter().map(|p| placed.pos(*p)).collect();
            for p in &pts {
                fills.colored_vertex(*p, color);
            }
            for k in 2..pts.len() as u32 {
                fills.add_triangle(first, first + k - 1, first + k);
            }
            if let Some(edge) = edge {
                painter.add(Shape::mesh(std::mem::take(&mut fills)));
                let line = Stroke::new(0.6 * placed.z, look(Paint::Rgb(*edge)));
                // side by side, not as one path: that has long spikes at sharp corners
                for (k, p) in pts.iter().enumerate() {
                    painter.line_segment([*p, pts[(k + 1) % pts.len()]], line);
                }
            }
            continue;
        }
        if !fills.is_empty() {
            painter.add(Shape::mesh(std::mem::take(&mut fills)));
        }
        match item {
            Item::Line { pts, paint, width } => {
                let mut pts: Vec<Pos2> = pts.iter().map(|p| placed.pos(*p)).collect();
                pts.dedup_by(|a, b| (*a - *b).length_sq() < 0.01);
                let line = Stroke::new(*width as f32 * placed.z.max(0.8), look(*paint));
                painter.add(Shape::line(pts, line));
            }
            Item::Text(l, paint) => paint_label(painter, placed, l, look(*paint)),
            Item::Fill { .. } => {}
        }
    }
    if !fills.is_empty() {
        painter.add(Shape::mesh(fills));
    }
}

fn paint_label(painter: &Painter, placed: &Placed, l: &Label, color: Color32) {
    let font = placed.fonts[usize::from(!l.title)].clone();
    let anchor = match l.align {
        Align::Start => Align2::LEFT_CENTER,
        Align::Middle => Align2::CENTER_CENTER,
        Align::End => Align2::RIGHT_CENTER,
    };
    let at = placed.pos(l.at);
    if !l.upright {
        painter.text(at, anchor, &l.text, font, color);
        return;
    }
    let galley = painter.layout_no_wrap(l.text.clone(), font, color);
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
        let fixed = self.selected.is_some_and(|id| self.of_matrix(id));
        self.plot_change(|s| match s.form {
            PlotForm::Surface => s.surface.zoom_by(factor),
            _ if fixed => {}
            _ => s.zoom(&axes, factor, Some(0.5), Some(0.5)),
        })
    }

    /// Plot `id` shows a matrix of heights: it fills the ranges, whatever they are.
    fn of_matrix(&self, id: u64) -> bool {
        let data = self.results.get(&id).and_then(|r| r.plot.as_ref());
        data.and_then(|d| d.mesh.as_ref()).is_some_and(|m| m.matrix)
    }

    /// The form of the selected plot, and how its surface is drawn.
    pub(crate) fn plot_form(&self) -> (PlotForm, SurfaceOptions) {
        let id = self.selected;
        let region = self.ws.regions.iter().find(|r| Some(r.id) == id);
        match region.map(|r| &r.kind) {
            Some(RegionKind::Plot(s)) => (s.form, s.surface.clone()),
            _ => Default::default(),
        }
    }

    /// The fonts of the selected plot: of the axis titles and of the numbers.
    pub(crate) fn plot_fonts(&self) -> [TextStyle; 2] {
        let id = self.selected;
        let region = self.ws.regions.iter().find(|r| Some(r.id) == id);
        match region.map(|r| &r.kind) {
            Some(RegionKind::Plot(s)) => [s.title_font.clone(), s.number_font.clone()],
            _ => Default::default(),
        }
    }

    /// Text in a plot is in the font of the interface until one is chosen; that
    /// has no bold and italic, the text font has.
    fn plot_face(&mut self, ctx: &egui::Context, style: &TextStyle) -> FontFamily {
        if style.font.is_none() && !style.bold && !style.italic {
            return FontFamily::Proportional;
        }
        self.text_face(ctx, style)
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
    /// plotting the selected function if it has one parameter, or two for a surface.
    pub(crate) fn insert_plot(&mut self, form: PlotForm) {
        let trace =
            self.selected.and_then(
                |id| match &self.ws.regions.iter().find(|r| r.id == id)?.kind {
                    RegionKind::Math { source } => match engine::parse_statement(source) {
                        Ok(Some(engine::Stmt::FnDef { name, params, .. })) => {
                            Some((name, params.len()))
                        }
                        _ => None,
                    },
                    _ => None,
                },
            );
        self.stop_editing();
        self.prune_empty(None);
        let at = self.spot_below_selection();
        // a function of two variables is a surface
        let form = match (&trace, form) {
            (Some((_, 2)), PlotForm::Curve) => PlotForm::Surface,
            _ => form,
        };
        let params = if form.is_curve() { 1 } else { 2 };
        let mut spec = PlotSpec {
            traces: (trace.into_iter())
                .filter(|t| t.1 == params)
                .map(|t| t.0)
                .collect(),
            ..PlotSpec::default()
        };
        if !form.is_curve() {
            (spec.x_min, spec.x_max, spec.height) = (-5.0, 5.0, 280.0);
        }
        spec.set_form(form);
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
        let fonts = [true, false].map(|title| self.plot_face(ui.ctx(), spec.font_of(title)));
        let placed = Placed::new(id, outer, spec, data, z, fonts.clone());
        let area = placed.area();
        // new axes: on their way (only drawn; the mouse works on the new ones)
        let moving = data
            .filter(|_| !self.printing && spec.form.is_curve())
            .and_then(|d| {
                let held = ui.input(|i| {
                    i.pointer.any_down()
                        || i.smooth_scroll_delta != Vec2::ZERO
                        || i.zoom_delta() != 1.0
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
            let placed = Placed::new(id, outer, &shown, data, z, fonts);
            paint(ui.painter(), &placed, &shown, data, ui.visuals());
        } else {
            paint(ui.painter(), &placed, spec, data, ui.visuals());
        }
        // what to do with an empty plot: not on paper
        if !self.printing && data.is_some_and(|d| d.traces.is_empty()) {
            ui.painter().text(
                area.center(),
                Align2::CENTER_CENTER,
                if spec.form.is_curve() {
                    "click, then type functions of x"
                } else {
                    "click, then type a function of x and y"
                },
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
                let fixed = self.of_matrix(id);
                if let Some(s) = self.plot_spec_mut(id) {
                    if s.form == PlotForm::Surface {
                        // only seen from another side: nothing to calculate
                        let d = d / z;
                        s.surface.turn_by(d.x as f64, d.y as f64);
                    } else if !fixed {
                        let (tx, ty) = (-d.x / area.width(), d.y / area.height());
                        s.pan(&axes, tx as f64, ty as f64);
                        self.dirty = true;
                    }
                }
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
                let fixed = self.of_matrix(id);
                if let Some(s) = self.plot_spec_mut(id) {
                    if s.form == PlotForm::Surface {
                        s.surface.zoom_by(factor);
                    } else if !fixed {
                        // Shift: x only; Ctrl: y only
                        s.zoom(&axes, factor, (!ctrl).then_some(tx), (!shift).then_some(ty));
                        self.dirty = true;
                    }
                }
                ui.ctx().input_mut(|i| {
                    i.smooth_scroll_delta = Vec2::ZERO;
                });
                self.plot_wheel = true;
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
                let curve = spec.form.is_curve();
                if curve {
                    ui.label("y =").on_hover_text("Functions of x, separated by ';' — e.g. sin(x); x^2/10; f — or a matrix of points");
                } else {
                    ui.label("z =").on_hover_text("One function of x and y — e.g. sin(x)*cos(y); f — or a matrix of heights: columns along x, rows along y");
                }
                let w = ui.available_width();
                let te = ui.add(
                    TextEdit::singleline(&mut buf)
                        .id(Id::unique(("vnomen-plot-traces", id)))
                        .hint_text(if curve { "sin(x); x^2/10; f" } else { "sin(x)*cos(y)" })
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
                if !spec.form.is_curve() {
                    let (mut a, mut b) = (new.y_min.unwrap_or(spec.x_min), new.y_max.unwrap_or(spec.x_max));
                    let was = (a, b);
                    let speed = ((b - a).abs() * 0.005).max(1e-9);
                    ui.separator();
                    ui.label("y from");
                    ui.add(DragValue::new(&mut a).speed(speed).max_decimals(6));
                    ui.label("to");
                    ui.add(DragValue::new(&mut b).speed(speed).max_decimals(6));
                    if (a, b) != was {
                        (new.y_min, new.y_max) = (Some(a), Some(b));
                    }
                }
                ui.separator();
                if ui
                    .button("Options…")
                    .on_hover_text("Axis titles and units, log scales, a second y-axis, names of points")
                    .clicked()
                {
                    self.plot_options.open = true;
                }
                if !spec.form.is_curve() {
                    return;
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
    /// The heights of the contour lines, as typed.
    levels: Option<(u64, String)>,
    /// When the last change was made here (see `UNDO_PAUSE`).
    pub(crate) changed_at: Option<f64>,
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
        let id = plot.as_ref().map(|p| p.0);
        let axes = id.and_then(|id| self.plot_axes(id));
        let z = id
            .and_then(|id| self.results.get(&id)?.plot.as_ref()?.mesh.as_ref())
            .map(|m| Axis::new(m.z_range, false));
        let errors = plot
            .as_ref()
            .and_then(|(id, _)| self.results.get(id)?.error.as_ref())
            .map(|e| e.message.clone());
        let mut copy = false;
        let mut new = plot.as_ref().map(|p| p.1.clone());
        let mut typed = (plot.as_ref()).map_or(String::new(), |(id, s)| {
            match self.plot_options.levels.take() {
                Some((of, text)) if of == *id && parse_levels(&text) == s.surface.levels => text,
                _ => levels_text(&s.surface.levels),
            }
        });
        crate::dialogs::tool_window(ctx, self.canvas_rect, "Plot options", 560.0)
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                let (Some(spec), Some(axes)) = (&mut new, axes) else {
                    ui.weak("Select a plot to change it.");
                    return;
                };
                form_ui(ui, spec);
                ui.add_space(6.0);
                axes_ui(ui, spec, &axes, z);
                ui.add_space(8.0);
                ui.separator();
                if spec.form.is_curve() {
                    traces_ui(ui, spec);
                } else {
                    surface_ui(ui, spec, &mut typed);
                }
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
                    let curve = spec.form.is_curve();
                    ui.tick(&mut spec.legend, if curve { "Legend" } else { "Name" });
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
            let last = self.plot_options.changed_at;
            // while the plot is being edited, its edit is one undo step already
            if self.edit_snapshot.is_none()
                && last.is_none_or(|t| now - t > crate::pages::UNDO_PAUSE)
            {
                self.push_undo(self.ws.clone());
            }
            self.plot_options.changed_at = Some(now);
            if let Some(s) = self.plot_spec_mut(id) {
                *s = new;
            }
            self.dirty = true;
        }
        self.plot_options.levels = id.map(|id| (id, typed));
        if copy {
            self.copy_plot_picture();
        }
        self.plot_options.open = open;
        if !open {
            self.plot_options.changed_at = None;
        }
    }
}

/// `0; 2.5; 5` as numbers; what is not one is left out.
fn parse_levels(text: &str) -> Vec<f64> {
    (text.split([';', ' ']))
        .filter_map(|t| t.trim().replace(',', ".").parse().ok())
        .filter(|v: &f64| v.is_finite())
        .collect()
}

fn levels_text(levels: &[f64]) -> String {
    let texts: Vec<String> = levels.iter().map(f64::to_string).collect();
    texts.join("; ")
}

/// Curves, a surface or its contours.
fn form_ui(ui: &mut Ui, s: &mut PlotSpec) {
    ui.horizontal(|ui| {
        for form in PlotForm::ALL {
            if ui.dot(s.form == form, form.label()).clicked() {
                s.set_form(form);
            }
        }
    });
}

/// How a surface or its contours are drawn.
fn surface_ui(ui: &mut Ui, s: &mut PlotSpec, levels: &mut String) {
    if s.traces.is_empty() {
        ui.weak("Nothing to show yet: click the plot and type a function of x and y.");
    }
    let (form, contour) = (s.form, s.form == PlotForm::Contour);
    let o = &mut s.surface;
    ui.horizontal(|ui| {
        if contour {
            ui.tick(&mut o.filled, "Colours between the lines");
            ui.tick(&mut o.labels, "Heights on the lines");
        } else {
            ui.tick(&mut o.mesh, "Mesh lines");
            ui.tick(&mut o.floor, "Contours on the floor");
        }
        ui.tick(&mut o.scale, "Colour scale");
    });
    ui.add_space(4.0);
    egui::Grid::new("vnomen-surface-options")
        .num_columns(2)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            if contour || o.floor {
                ui.label("Lines");
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(o.levels.is_empty(), |ui| {
                        ui.label("about");
                        ui.add(DragValue::new(&mut o.level_count).range(1..=60).speed(0.1));
                    });
                    ui.label("or at");
                    let typed = TextEdit::singleline(levels).hint_text("0; 2.5; 5");
                    if ui.add_sized([220.0, 20.0], typed).changed() {
                        o.levels = parse_levels(levels);
                    }
                });
                ui.end_row();
            }
            ui.label("Fineness");
            let mut n = o.cells(form);
            let pieces = DragValue::new(&mut n)
                .range(4..=engine::surface::MAX_CELLS)
                .suffix(" pieces along each axis");
            if ui.add(pieces).changed() {
                o.fineness = Some(n);
            }
            ui.end_row();
        });
}

/// Title, unit, scale and range of each axis.
fn axes_ui(ui: &mut Ui, s: &mut PlotSpec, axes: &Axes, z: Option<Axis>) {
    egui::Grid::new("vnomen-plot-axes")
        .num_columns(5)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            let scale = if s.form.is_curve() { "Scale" } else { "" };
            for head in ["", "Title", "Unit", scale, "Range"] {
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
            let curve = s.form.is_curve();
            if !curve {
                ui.label("");
            } else if ui.tick(&mut s.x_log, "log").changed() && s.x_log && s.x_min <= 0.0 {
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
            if !curve {
                ui.label("y");
                text(ui, &mut s.y_title, 170.0, "");
                text(ui, &mut s.y_unit, 70.0, "e.g. m");
                ui.label("");
                ui.horizontal(|ui| {
                    let (mut a, mut b) = (axes.y.min, axes.y.max);
                    number(ui, &mut a, &axes.y);
                    ui.label("to");
                    number(ui, &mut b, &axes.y);
                    if (a, b) != (axes.y.min, axes.y.max) {
                        (s.y_min, s.y_max) = (Some(a), Some(b.max(a + 1e-6)));
                    }
                });
                ui.end_row();
            }
            let mut no_log = false;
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
                (
                    "z",
                    &mut s.surface.z_title,
                    &mut s.surface.z_unit,
                    &mut no_log,
                    &mut s.surface.z_min,
                    &mut s.surface.z_max,
                    z,
                ),
            ];
            for (name, title, unit, log, lo, hi, axis) in rows {
                if (name == "z") == curve || (name == "right" && !has_right) {
                    continue;
                }
                ui.label(name);
                text(ui, title, 170.0, "");
                text(ui, unit, 70.0, "e.g. kN*m");
                if !curve {
                    ui.label("");
                } else if ui.tick(log, "log").changed() {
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
    ui.weak(if s.form.is_curve() {
        "With a unit, x carries it in the formulas and the ranges are in it."
    } else {
        "With units, x and y carry them in the formula and the ranges are in them."
    });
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
