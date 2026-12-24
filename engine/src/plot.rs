//! 2-D plots. A plot region holds a list of traces — expressions in `x`
//! (`sin(x)`, `f`, `x^2/10`) or matrices of points — and an x/y view range.
//! [`compute`] samples them adaptively (more points where the curve bends,
//! gaps where it is undefined or jumps); [`to_svg`] draws the result.

use crate::ast::{Expr, ExprKind};
use crate::axis::{Align, Axes, Axis, Frame, Label, LineKind, NUMBER_SIZE, TITLE_SIZE};
use crate::eval::Env;
use crate::parser::parse_expression;
use crate::richtext::TextStyle;
use crate::surface::{self, Mesh, PlotForm, SurfaceOptions};
use crate::units::Quantity;
use crate::value::{Matrix, Scalar, Value, unit_name};
use crate::worksheet::split_statements;
use serde::{Deserialize, Serialize};
use std::fmt::Write;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlotSpec {
    /// One trace per entry: an expression in `x`, a function name, or a matrix of
    /// points (N×2 rows of x, y; or a vector of y values).
    pub traces: Vec<String>,
    pub x_min: f64,
    pub x_max: f64,
    /// Fixed y range; `None` fits the data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_max: Option<f64>,
    /// Size on the page in points.
    #[serde(default = "default_width")]
    pub width: f32,
    #[serde(default = "default_height")]
    pub height: f32,
    #[serde(default = "yes")]
    pub grid: bool,
    #[serde(default = "yes")]
    pub legend: bool,
    /// How each trace is drawn, by position in `traces`; missing entries are
    /// [`TraceStyle::Auto`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub styles: Vec<TraceStyle>,
    /// Titles of the axes: x, y, and the second y-axis on the right.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub x_title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub y_title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub y2_title: String,
    /// Units of the axes (`kN*m`). Ranges are in these units, x takes them in
    /// the traces, and a trace of another dimension is an error. Empty: x is a
    /// plain number, y is shown in base SI units.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub x_unit: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub y_unit: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub y2_unit: String,
    /// Logarithmic scales.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub x_log: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub y_log: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub y2_log: bool,
    /// Fixed range of the second y-axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y2_min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y2_max: Option<f64>,
    /// Which traces use the second y-axis, by position in `traces`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub right: Vec<bool>,
    /// Names of the points of each trace of data points, by position in
    /// `traces`: `LC1; LC2; LC3`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// Curves, a surface or its contours.
    #[serde(default, skip_serializing_if = "PlotForm::is_curve")]
    pub form: PlotForm,
    /// Heights, view and lines of a surface or contour plot.
    #[serde(default, skip_serializing_if = "SurfaceOptions::is_default")]
    pub surface: SurfaceOptions,
    /// Font, size, bold and italic of the axis titles, and of the numbers on
    /// the axes (also heights on contour lines and names of points). No font
    /// or size: the usual ones. Underline and sub-/superscript are not used.
    #[serde(default, skip_serializing_if = "is_plain")]
    pub title_font: TextStyle,
    #[serde(default, skip_serializing_if = "is_plain")]
    pub number_font: TextStyle,
}

fn is_plain(s: &TextStyle) -> bool {
    *s == TextStyle::default()
}

/// Follows the name of a trace on the second y-axis in the legend.
pub const RIGHT_AXIS: &str = " (right axis)";

/// How a trace is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TraceStyle {
    /// A line; point data with at most [`MARKER_LIMIT`] points also gets dots.
    #[default]
    Auto,
    /// A line only.
    Line,
    /// Dots only: a scatter plot.
    Dots,
    /// A line with a dot at every point.
    Both,
}

impl TraceStyle {
    pub const ALL: [TraceStyle; 4] = [
        TraceStyle::Auto,
        TraceStyle::Line,
        TraceStyle::Dots,
        TraceStyle::Both,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TraceStyle::Auto => "Automatic",
            TraceStyle::Line => "Line",
            TraceStyle::Dots => "Dots (scatter)",
            TraceStyle::Both => "Line and dots",
        }
    }
}

fn default_width() -> f32 {
    360.0
}

fn default_height() -> f32 {
    240.0
}

fn yes() -> bool {
    true
}

impl Default for PlotSpec {
    fn default() -> Self {
        Self {
            traces: Vec::new(),
            x_min: -10.0,
            x_max: 10.0,
            y_min: None,
            y_max: None,
            width: default_width(),
            height: default_height(),
            grid: true,
            legend: true,
            styles: Vec::new(),
            x_title: String::new(),
            y_title: String::new(),
            y2_title: String::new(),
            x_unit: String::new(),
            y_unit: String::new(),
            y2_unit: String::new(),
            x_log: false,
            y_log: false,
            y2_log: false,
            y2_min: None,
            y2_max: None,
            right: Vec::new(),
            labels: Vec::new(),
            form: PlotForm::Curve,
            surface: SurfaceOptions::default(),
            title_font: TextStyle::default(),
            number_font: TextStyle::default(),
        }
    }
}

/// Set entry `k` of a list kept by trace position, without empty entries at its end.
fn set_entry<T: Clone + Default + PartialEq>(list: &mut Vec<T>, k: usize, value: T) {
    if list.len() <= k {
        list.resize(k + 1, T::default());
    }
    list[k] = value;
    while list.last().is_some_and(|v| *v == T::default()) {
        list.pop();
    }
}

fn caption(title: &str, unit: &str) -> String {
    let title = title.trim();
    let mut unit = unit.trim().replace('*', "·");
    for (from, to) in [("^2", "²"), ("^3", "³"), ("^4", "⁴")] {
        unit = unit.replace(from, to);
    }
    match (title.is_empty(), unit.is_empty()) {
        (_, true) => title.to_string(),
        (true, _) => format!("[{unit}]"),
        _ => format!("{title} [{unit}]"),
    }
}

impl PlotSpec {
    /// The font of an axis title, or of the numbers.
    pub fn font_of(&self, title: bool) -> &TextStyle {
        if title {
            &self.title_font
        } else {
            &self.number_font
        }
    }

    /// Size of an axis title or of the numbers, in page units (1/96 in).
    pub fn text_size(&self, title: bool) -> f64 {
        let usual = if title { TITLE_SIZE } else { NUMBER_SIZE };
        self.font_of(title)
            .size
            .map_or(usual, |s| (s as f64 * 96.0 / 72.0).clamp(4.0, 200.0))
    }

    /// The same as a multiple of the usual size.
    pub(crate) fn text_scale(&self, title: bool) -> f64 {
        self.text_size(title) / if title { TITLE_SIZE } else { NUMBER_SIZE }
    }

    /// Trace `k` uses the second y-axis.
    pub fn is_right(&self, k: usize) -> bool {
        self.right.get(k).copied().unwrap_or(false)
    }

    pub fn set_right(&mut self, k: usize, on: bool) {
        set_entry(&mut self.right, k, on);
    }

    /// The point names of trace `k`, as typed.
    pub fn labels_of(&self, k: usize) -> &str {
        self.labels.get(k).map_or("", String::as_str)
    }

    pub fn set_labels(&mut self, k: usize, names: String) {
        set_entry(&mut self.labels, k, names);
    }

    /// Titles of the x, y and right axes with their units: `M [kN·m]`.
    pub fn captions(&self) -> [String; 3] {
        [
            (&self.x_title, &self.x_unit),
            (&self.y_title, &self.y_unit),
            (&self.y2_title, &self.y2_unit),
        ]
        .map(|(title, unit)| caption(title, unit))
    }

    /// The title of the heights of a surface, with their unit.
    pub fn z_caption(&self) -> String {
        caption(&self.surface.z_title, &self.surface.z_unit)
    }

    /// Change what is drawn. A surface starts with a y range like that of x.
    pub fn set_form(&mut self, form: PlotForm) {
        if form.is_curve() != self.form.is_curve() {
            (self.y_min, self.y_max) = if form.is_curve() {
                (None, None)
            } else {
                (Some(self.x_min), Some(self.x_max))
            };
        }
        self.form = form;
    }

    /// Fit both y-axes to the curves; for a surface, the heights, seen from the usual side.
    pub fn fit(&mut self) {
        if !self.form.is_curve() {
            (self.surface.z_min, self.surface.z_max) = (None, None);
            self.surface.reset_view();
            return;
        }
        (self.y_min, self.y_max, self.y2_min, self.y2_max) = (None, None, None, None);
    }

    /// The style of trace `k`.
    pub fn style(&self, k: usize) -> TraceStyle {
        self.styles.get(k).copied().unwrap_or_default()
    }

    /// Set the style of trace `k` (`None`: every trace).
    pub fn set_style(&mut self, k: Option<usize>, style: TraceStyle) {
        match k {
            Some(k) => set_entry(&mut self.styles, k, style),
            None if style == TraceStyle::Auto => self.styles.clear(),
            None => self.styles = vec![style; self.traces.len()],
        }
    }

    pub fn new(traces: &[&str], x_min: f64, x_max: f64) -> Self {
        Self {
            traces: traces.iter().map(|t| t.to_string()).collect(),
            x_min,
            x_max,
            ..Self::default()
        }
    }

    /// Zoom by `factor` (< 1 zooms in) around a point given by where it is
    /// along the axes (0 to 1); `None` leaves that axis alone. `axes` are the
    /// axes shown now; the two y-axes zoom together.
    pub fn zoom(&mut self, axes: &Axes, factor: f64, tx: Option<f64>, ty: Option<f64>) {
        self.set_ranges(
            axes,
            |a| tx.and_then(|t| a.zoom(factor, t)),
            |a| ty.and_then(|t| a.zoom(factor, t)),
        );
    }

    /// Move the view by (`tx`, `ty`), as parts of the axis lengths.
    pub fn pan(&mut self, axes: &Axes, tx: f64, ty: f64) {
        self.set_ranges(
            axes,
            |a| a.pan(tx),
            |a| if ty != 0.0 { a.pan(ty) } else { None },
        );
    }

    fn set_ranges(
        &mut self,
        axes: &Axes,
        x: impl Fn(&Axis) -> Option<[f64; 2]>,
        y: impl Fn(&Axis) -> Option<[f64; 2]>,
    ) {
        if let Some([a, b]) = x(&axes.x) {
            (self.x_min, self.x_max) = (a, b);
        }
        if let Some([a, b]) = y(&axes.y) {
            (self.y_min, self.y_max) = (Some(a), Some(b));
        }
        if let Some([a, b]) = axes.y2.as_ref().and_then(y) {
            (self.y2_min, self.y2_max) = (Some(a), Some(b));
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trace {
    /// The trace as typed, e.g. `"sin(x)"`.
    pub label: String,
    /// Connected pieces of the curve, as (x, y) points; there is a gap where the
    /// function is undefined or jumps (like tan at π/2).
    pub segments: Vec<Vec<[f64; 2]>>,
    /// Data points (from a matrix, at most `MARKER_LIMIT`): also drawn as markers.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub markers: bool,
    /// The points are joined by a line (not for a scatter plot).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub line: bool,
    /// It belongs to the second y-axis.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub right: bool,
    /// Named points: where, and the name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<([f64; 2], String)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn is_true(b: &bool) -> bool {
    *b
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlotData {
    pub traces: Vec<Trace>,
    pub x_range: [f64; 2],
    pub y_range: [f64; 2],
    /// The second y-axis, when a trace uses it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y2_range: Option<[f64; 2]>,
    /// The calculated surface of a surface or contour plot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh: Option<Arc<Mesh>>,
    /// What is wrong with the axes (a unknown unit, a log axis from zero).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Samples across the x range before refinement.
const SAMPLES: usize = 240;
/// Each interval may be halved this many times where the curve bends.
const MAX_DEPTH: u32 = 5;

/// Evaluate every trace of `spec` with the definitions in `env`.
pub fn compute(env: &Env, spec: &PlotSpec) -> PlotData {
    let mut errors: Vec<String> = Vec::new();
    let mut unit = |src: &str, axis: &str| -> Option<Quantity> {
        if src.trim().is_empty() {
            return None;
        }
        env.unit_value(src)
            .map_err(|e| errors.push(format!("unit of the {axis}: {e}")))
            .ok()
    };
    let ux = unit(&spec.x_unit, "x-axis");
    let uy = unit(&spec.y_unit, "y-axis");
    if !spec.form.is_curve() {
        let mut data = surface::compute(env, spec, [ux, uy], &mut errors);
        data.error = (!errors.is_empty()).then(|| errors.join("; "));
        return data;
    }
    let uy2 = unit(&spec.y2_unit, "right axis");
    // a fixed range that a log scale cannot show
    for (log, lo, hi, axis) in [
        (spec.x_log, Some(spec.x_min), Some(spec.x_max), "x-axis"),
        (spec.y_log, spec.y_min, spec.y_max, "y-axis"),
        (spec.y2_log, spec.y2_min, spec.y2_max, "right axis"),
    ] {
        if log && lo.into_iter().chain(hi).any(|v| v <= 0.0) {
            errors.push(format!(
                "the {axis} is logarithmic: its range must be above zero"
            ));
        }
    }
    let x_axis = Axes::of(spec, None).x;
    let traces: Vec<Trace> = spec
        .traces
        .iter()
        .enumerate()
        .filter(|(_, t)| !t.trim().is_empty())
        .map(|(k, t)| {
            let right = spec.is_right(k);
            let view = View {
                x: x_axis,
                x_unit: ux,
                y_unit: if right { uy2 } else { uy },
                y_log: if right { spec.y2_log } else { spec.y_log },
                y_name: if right { "right axis" } else { "y-axis" },
                names: spec.labels_of(k),
            };
            let mut tr = trace(env, t, &view);
            tr.right = right;
            match spec.style(k) {
                TraceStyle::Auto => {}
                TraceStyle::Line => tr.markers = false,
                TraceStyle::Dots => (tr.markers, tr.line) = (true, false),
                TraceStyle::Both => tr.markers = true,
            }
            tr
        })
        .collect();
    let range = |right: bool, lo: Option<f64>, hi: Option<f64>, log: bool| match (lo, hi) {
        (Some(a), Some(b)) if b > a => [a, b],
        (lo, hi) => {
            let [a, b] = fit_y(&traces, right, x_axis.min, x_axis.max, log);
            let (a, b) = (lo.unwrap_or(a), hi.unwrap_or(b));
            match (b > a, log && a > 0.0) {
                (true, _) => [a, b],
                (false, true) => [a, a * 10.0],
                (false, false) => [a - 1.0, a + 1.0],
            }
        }
    };
    let y_range = range(false, spec.y_min, spec.y_max, spec.y_log);
    let y2_range = traces
        .iter()
        .any(|t| t.right)
        .then(|| range(true, spec.y2_min, spec.y2_max, spec.y2_log));
    PlotData {
        traces,
        x_range: [x_axis.min, x_axis.max],
        y_range,
        y2_range,
        mesh: None,
        error: (!errors.is_empty()).then(|| errors.join("; ")),
    }
}

/// What a trace needs to know about its axes.
struct View<'a> {
    x: Axis,
    x_unit: Option<Quantity>,
    y_unit: Option<Quantity>,
    y_log: bool,
    y_name: &'static str,
    /// Names of its points, `;` between them.
    names: &'a str,
}

/// The number `x` on an axis in `unit`, as a formula gets it.
pub(crate) fn value_in(x: f64, unit: Option<Quantity>) -> Value {
    match unit {
        None => Value::number(x),
        Some(u) => Value::Scalar(Scalar {
            re: x * u.value,
            im: 0.0,
            dim: u.dim,
        }),
    }
}

/// `s` as a number on an axis in `unit` (without one: its base SI value).
/// A plain 0 fits every unit.
pub(crate) fn on_axis(s: &Scalar, unit: Option<Quantity>, axis: &str) -> Result<f64, String> {
    match unit {
        None => Ok(s.re),
        Some(_) if s.re == 0.0 && s.is_dimensionless() => Ok(0.0),
        Some(u) if s.dim == u.dim => Ok(s.re / u.value),
        Some(u) => {
            let name = |d| match unit_name(d) {
                n if n.is_empty() => "a plain number".to_string(),
                n => n,
            };
            Err(format!(
                "units do not match: {} on the {axis}, which is in {}",
                name(&s.dim),
                name(&u.dim)
            ))
        }
    }
}

pub(crate) fn error_trace(label: &str, msg: impl Into<String>) -> Trace {
    Trace {
        label: label.to_string(),
        segments: Vec::new(),
        markers: false,
        line: true,
        right: false,
        labels: Vec::new(),
        error: Some(msg.into()),
    }
}

fn trace(env: &Env, src: &str, view: &View) -> Trace {
    let label = src.trim();
    let expr = match parse_expression(label) {
        Ok(e) => e,
        Err(e) => return error_trace(label, e.message),
    };
    // a bare function name `f` means f(x)
    let expr = match &expr.kind {
        ExprKind::Var(name)
            if env.var(name).is_none()
                && env.function(name).is_some_and(|f| f.params.len() == 1) =>
        {
            let x = Expr::new(ExprKind::Var("x".into()), expr.span);
            Expr::new(
                ExprKind::Call {
                    name: name.clone(),
                    args: vec![x],
                },
                expr.span,
            )
        }
        _ => expr,
    };
    // x as the trace sees it: with the unit of the axis
    let x_value = |x: f64| value_in(x, view.x_unit);
    // sampled along the scale: evenly in the logarithm on a log axis
    let (from, to) = if view.x.log {
        (view.x.min.log10(), view.x.max.log10())
    } else {
        (view.x.min, view.x.max)
    };
    let x_at = |u: f64| if view.x.log { 10f64.powf(u) } else { u };
    let first = env.eval_with(&expr, "x", x_value(view.x.min));
    if let Ok(Value::Matrix(m)) = &first {
        return data_trace(label, m, view);
    }
    let mut first_error = None;
    // wrong anywhere is wrong everywhere: such a trace is not drawn at all
    let mut mismatch = None;
    let mut f = |u: f64| -> Option<f64> {
        match env.eval_with(&expr, "x", x_value(x_at(u))) {
            Ok(Value::Scalar(s))
                if s.im.abs() <= 1e-12 * s.re.abs().max(1.0) && s.re.is_finite() =>
            {
                match on_axis(&s, view.y_unit, view.y_name) {
                    Ok(y) if !view.y_log => Some(y),
                    Ok(y) if y > 0.0 => Some(y.log10()),
                    Ok(_) => {
                        first_error.get_or_insert_with(|| NOT_POSITIVE.to_string());
                        None
                    }
                    Err(e) => {
                        mismatch.get_or_insert(e);
                        None
                    }
                }
            }
            Ok(Value::Scalar(_)) => None, // complex: undefined on the real plane
            Ok(Value::Matrix(_)) => {
                first_error
                    .get_or_insert_with(|| "the trace gives a matrix for some x".to_string());
                None
            }
            Err(e) => {
                first_error.get_or_insert(e.message);
                None
            }
        }
    };
    let mut segments = sample(&mut f, from, to);
    if let Some(e) = mismatch {
        return error_trace(label, e);
    }
    if view.x.log || view.y_log {
        for p in segments.iter_mut().flatten() {
            p[0] = x_at(p[0]);
            if view.y_log {
                p[1] = 10f64.powf(p[1]);
            }
        }
    }
    let error = if segments.is_empty() {
        Some(first_error.unwrap_or_else(|| "no real values in this x range".into()))
    } else {
        None
    };
    Trace {
        label: label.to_string(),
        segments,
        markers: false,
        line: true,
        right: false,
        labels: Vec::new(),
        error,
    }
}

/// Why a trace has nothing to show on a log axis.
const NOT_POSITIVE: &str = "no values above zero to show on the logarithmic axis";

/// Points from a matrix: N×2 rows (x, y), 2×N columns, or a vector of y values at x = 1, 2, ….
/// Point data with more points than this is drawn without dots.
pub const MARKER_LIMIT: usize = 30;

fn data_trace(label: &str, m: &Matrix, view: &View) -> Trace {
    let point = |x: Scalar, y: Scalar| -> Result<[f64; 2], String> {
        Ok([
            on_axis(&x, view.x_unit, "x-axis")?,
            on_axis(&y, view.y_unit, view.y_name)?,
        ])
    };
    let pts: Result<Vec<[f64; 2]>, String> = if m.cols == 2 {
        (0..m.rows)
            .map(|i| point(m.get(i, 0), m.get(i, 1)))
            .collect()
    } else if m.rows == 2 {
        (0..m.cols)
            .map(|j| point(m.get(0, j), m.get(1, j)))
            .collect()
    } else if m.cols == 1 || m.rows == 1 {
        m.data
            .iter()
            .enumerate()
            .map(|(k, s)| Ok([(k + 1) as f64, on_axis(s, view.y_unit, view.y_name)?]))
            .collect()
    } else {
        return error_trace(
            label,
            format!(
                "a {}×{} matrix: use N×2 points (x, y) or a vector",
                m.rows, m.cols
            ),
        );
    };
    let pts = match pts {
        Ok(p) => p,
        Err(e) => return error_trace(label, e),
    };
    // a log axis has no place for zero and negative values
    let shown = |p: &[f64; 2]| {
        p[0].is_finite()
            && p[1].is_finite()
            && (p[0] > 0.0 || !view.x.log)
            && (p[1] > 0.0 || !view.y_log)
    };
    if (view.x.log || view.y_log) && !pts.iter().any(shown) {
        return error_trace(label, NOT_POSITIVE);
    }
    let labels = split_statements(view.names)
        .into_iter()
        .zip(&pts)
        .map(|(name, p)| (*p, name.trim().to_string()))
        .filter(|(p, name)| shown(p) && !name.is_empty())
        .collect();
    let segments: Vec<Vec<[f64; 2]>> = pts
        .split(|p| !shown(p))
        .filter(|s| !s.is_empty())
        .map(<[[f64; 2]]>::to_vec)
        .collect();
    // a few measured points get a dot each; a computed curve or drawing is just a line
    let markers = segments.iter().map(Vec::len).sum::<usize>() <= MARKER_LIMIT;
    Trace {
        label: label.to_string(),
        segments,
        markers,
        line: true,
        right: false,
        labels,
        error: None,
    }
}

/// Adaptive sampling: uniform samples, halved where the curve bends; a gap
/// where `f` has no value or the curve jumps.
fn sample(f: &mut dyn FnMut(f64) -> Option<f64>, x0: f64, x1: f64) -> Vec<Vec<[f64; 2]>> {
    let xs: Vec<f64> = (0..=SAMPLES)
        .map(|i| x0 + (x1 - x0) * i as f64 / SAMPLES as f64)
        .collect();
    let ys: Vec<Option<f64>> = xs.iter().map(|&x| f(x)).collect();
    let scale = {
        let mut v: Vec<f64> = ys.iter().flatten().copied().collect();
        v.sort_by(f64::total_cmp);
        if v.is_empty() {
            1.0
        } else {
            (v[v.len() * 9 / 10] - v[v.len() / 10]).abs().max(1e-12)
        }
    };
    let mut segs: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut cur: Vec<[f64; 2]> = Vec::new();
    for i in 0..xs.len() {
        match ys[i] {
            None => {
                if let Some(&a) = cur.last() {
                    cur.push(edge(f, a, xs[i]));
                }
                if cur.len() > 1 {
                    segs.push(std::mem::take(&mut cur));
                }
                cur.clear();
            }
            Some(y) => {
                if cur.is_empty() {
                    if i > 0 {
                        cur.push(edge(f, [xs[i], y], xs[i - 1]));
                    }
                    cur.push([xs[i], y]);
                    continue;
                }
                let [xa, ya] = *cur.last().expect("non-empty");
                refine(f, [xa, ya], [xs[i], y], scale, 0, &mut cur, &mut segs);
            }
        }
    }
    if cur.len() > 1 {
        segs.push(cur);
    }
    segs
}

/// Add points between `a` (already in `cur`) and `b`, then `b` itself.
fn refine(
    f: &mut dyn FnMut(f64) -> Option<f64>,
    a: [f64; 2],
    b: [f64; 2],
    scale: f64,
    depth: u32,
    cur: &mut Vec<[f64; 2]>,
    segs: &mut Vec<Vec<[f64; 2]>>,
) {
    let jump = (b[1] - a[1]).abs() > scale * 0.5;
    if depth >= MAX_DEPTH {
        if jump {
            // still a big step at the finest level: a discontinuity, not a steep curve
            if cur.len() > 1 {
                segs.push(std::mem::take(cur));
            }
            cur.clear();
        }
        cur.push(b);
        return;
    }
    let xm = (a[0] + b[0]) / 2.0;
    let Some(ym) = f(xm) else {
        // undefined in between (sqrt(x) near 0): end this piece at the edge, restart after it
        let left = edge(f, a, xm);
        if left != a {
            cur.push(left);
        }
        if cur.len() > 1 {
            segs.push(std::mem::take(cur));
        }
        cur.clear();
        let right = edge(f, b, xm);
        if right != b {
            cur.push(right);
        }
        cur.push(b);
        return;
    };
    let bend = (ym - (a[1] + b[1]) / 2.0).abs();
    if bend > scale * 0.004 || jump {
        refine(f, a, [xm, ym], scale, depth + 1, cur, segs);
        refine(f, [xm, ym], b, scale, depth + 1, cur, segs);
    } else {
        cur.push(b);
    }
}

/// The point nearest `bad` that still has a value, searching from `good` (bisection).
fn edge(f: &mut dyn FnMut(f64) -> Option<f64>, good: [f64; 2], bad: f64) -> [f64; 2] {
    let (mut g, mut b) = (good, bad);
    for _ in 0..30 {
        let m = (g[0] + b) / 2.0;
        match f(m) {
            Some(y) => g = [m, y],
            None => b = m,
        }
    }
    g
}

/// A y range that shows the data, ignoring far outliers (poles like tan at π/2).
/// Points count by the x-distance they cover, so the extra samples that
/// refinement puts near a pole do not pull the range out.
/// On a log axis everything is measured in decades.
fn fit_y(traces: &[Trace], right: bool, x0: f64, x1: f64, log: bool) -> [f64; 2] {
    let mut pts: Vec<(f64, f64)> = Vec::new(); // (y, weight)
    for t in traces.iter().filter(|t| t.right == right) {
        for seg in &t.segments {
            for (k, p) in seg.iter().enumerate() {
                if !t.markers && (p[0] < x0 || p[0] > x1) {
                    continue;
                }
                let w = if t.markers {
                    1.0
                } else {
                    let a = seg[k.saturating_sub(1)][0];
                    let b = seg[(k + 1).min(seg.len() - 1)][0];
                    ((b - a) / 2.0).max(1e-300)
                };
                pts.push((if log { p[1].log10() } else { p[1] }, w));
            }
        }
    }
    if pts.is_empty() {
        return if log { [1.0, 10.0] } else { [-1.0, 1.0] };
    }
    pts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: f64 = pts.iter().map(|p| p.1).sum();
    let q = |frac: f64| {
        let mut acc = 0.0;
        for &(y, w) in &pts {
            acc += w;
            if acc >= frac * total {
                return y;
            }
        }
        pts[pts.len() - 1].0
    };
    let (mut lo, mut hi) = (pts[0].0, pts[pts.len() - 1].0);
    let (qlo, qhi) = (q(0.05), q(0.95));
    let core = (qhi - qlo).max(1e-12);
    if qlo - lo > 3.0 * core {
        lo = qlo - core * 0.5;
    }
    if hi - qhi > 3.0 * core {
        hi = qhi + core * 0.5;
    }
    let pad = if hi - lo < 1e-12 * hi.abs().max(1.0) {
        1.0
    } else {
        (hi - lo) * 0.06
    };
    let range = [lo - pad, hi + pad];
    if log {
        range.map(|v| 10f64.powf(v))
    } else {
        range
    }
}

/// Colors of successive traces (readable on white and on dark backgrounds).
pub const COLORS: [(u8, u8, u8); 6] =
    // the app palette's level 600: azure, red, turquoise, mustard, fuchsia, deep azure
    [
        (0x32, 0x87, 0xd5),
        (0xd1, 0x5f, 0x63),
        (0x00, 0x98, 0x81),
        (0xa5, 0x7e, 0x00),
        (0xae, 0x69, 0xbe),
        (0x18, 0x4c, 0x7c),
    ];

/// The plot as a standalone SVG image.
pub fn to_svg(spec: &PlotSpec, data: &PlotData) -> String {
    to_svg_with_id(spec, data, "area")
}

/// Like [`to_svg`], with a unique id for the clip path (several plots on one HTML page).
pub fn to_svg_with_id(spec: &PlotSpec, data: &PlotData, id: &str) -> String {
    let (w, h) = (spec.width.max(120.0) as f64, spec.height.max(90.0) as f64);
    let frame = Frame::new(spec, Some(data), w, h);
    let [left, top, right, bottom] = frame.area;
    let (pw, ph) = (right - left, bottom - top);
    let mut s = String::new();
    let _ = writeln!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" font-family="sans-serif" font-size="{NUMBER_SIZE}">"#
    );
    let _ = writeln!(s, r#"<rect width="{w}" height="{h}" fill="white"/>"#);
    let _ = writeln!(
        s,
        r#"<defs><clipPath id="{id}"><rect x="{left}" y="{top}" width="{pw}" height="{ph}"/></clipPath></defs>"#
    );
    for (kind, a, b) in &frame.lines {
        let color = match kind {
            LineKind::Grid => "#e5e7eb",
            LineKind::Fine => "#f1f2f4",
            LineKind::Axis => "#888",
        };
        let _ = writeln!(
            s,
            r#"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke="{color}"/>"#,
            a[0], a[1], b[0], b[1]
        );
    }
    let picture = surface::draw(spec, Some(data), &frame);
    if !spec.form.is_curve() {
        let _ = writeln!(s, r#"<g clip-path="url(#{id})">"#);
        surface::svg(spec, &picture.inside, &mut s);
        let _ = writeln!(s, "</g>");
        surface::svg(spec, &picture.scale, &mut s);
    }
    if spec.form != PlotForm::Surface {
        let _ = writeln!(
            s,
            r##"<rect x="{left}" y="{top}" width="{pw}" height="{ph}" fill="none" stroke="#888"/>"##
        );
    }
    let _ = writeln!(
        s,
        r#"<g clip-path="url(#{id})" fill="none" stroke-width="1.6" stroke-linejoin="round">"#
    );
    let rgb = |k: usize| {
        let (r, g, b) = COLORS[k % COLORS.len()];
        format!("rgb({r},{g},{b})")
    };
    for (k, t) in data.traces.iter().enumerate() {
        let color = rgb(k);
        for seg in &t.segments {
            let pts: Vec<[f64; 2]> = seg.iter().map(|p| frame.place(*p, t.right)).collect();
            if t.line {
                let list: Vec<String> = pts
                    .iter()
                    .map(|p| format!("{:.2},{:.2}", p[0], p[1]))
                    .collect();
                let _ = writeln!(
                    s,
                    r#"<polyline stroke="{color}" points="{}"/>"#,
                    list.join(" ")
                );
            }
            if t.markers {
                let rad = if t.line { 2.5 } else { 3.0 };
                for [x, y] in pts {
                    let _ = writeln!(
                        s,
                        r#"<circle cx="{x:.2}" cy="{y:.2}" r="{rad}" fill="{color}"/>"#
                    );
                }
            }
        }
    }
    let _ = writeln!(s, "</g>");
    for l in &frame.labels {
        svg_label(&mut s, spec, l, &l.trace.map_or("#444".to_string(), rgb));
    }
    if spec.legend {
        for (k, t) in data.traces.iter().enumerate() {
            let color = rgb(k);
            let y = top + 14.0 + 15.0 * k as f64;
            let x = left + 10.0;
            let label = match &t.error {
                // the picture is empty: say why
                Some(e) if !spec.form.is_curve() => format!("{}: {e}", t.label),
                _ => t.label.clone(),
            };
            let long = label.chars().count();
            let label = esc(&label);
            let side = if t.right { RIGHT_AXIS } else { "" };
            // readable over a curve
            let long = (long + side.len()) as f64 * 6.0 + 26.0;
            let _ = writeln!(
                s,
                r#"<rect x="{}" y="{}" width="{long}" height="15" fill="white" fill-opacity="0.85"/>"#,
                x - 3.0,
                y - 11.5
            );
            let x = if spec.form.is_curve() { x } else { x - 21.0 };
            if !spec.form.is_curve() {
                // the colours are on the scale
            } else if t.line {
                let _ = writeln!(
                    s,
                    r#"<line x1="{x}" y1="{0}" x2="{1}" y2="{0}" stroke="{color}" stroke-width="2"/>"#,
                    y - 4.0,
                    x + 16.0
                );
            } else {
                let _ = writeln!(
                    s,
                    r#"<circle cx="{}" cy="{}" r="3" fill="{color}"/>"#,
                    x + 8.0,
                    y - 4.0
                );
            }
            let _ = writeln!(
                s,
                r##"<text x="{}" y="{y}" fill="#222">{label}{side}</text>"##,
                x + 21.0
            );
        }
    }
    s.push_str("</svg>\n");
    s
}

fn esc(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A piece of text of the frame as SVG.
pub(crate) fn svg_label(s: &mut String, spec: &PlotSpec, l: &Label, color: &str) {
    let (x, y) = (l.at[0], l.at[1]);
    let anchor = match l.align {
        Align::Start => "start",
        Align::Middle => "middle",
        Align::End => "end",
    };
    let size = (spec.text_size(l.title) * 100.0).round() / 100.0;
    let style = spec.font_of(l.title);
    let mut look = String::new();
    if let Some(f) = &style.font {
        let f = esc(&f.replace(['\'', '"', '\\'], ""));
        let _ = write!(look, r#" font-family="'{f}', sans-serif""#);
    }
    if style.bold {
        look += r#" font-weight="bold""#;
    }
    if style.italic {
        look += r#" font-style="italic""#;
    }
    let turn = if l.upright {
        format!(r#" transform="rotate(-90 {x:.2} {y:.2})""#)
    } else {
        String::new()
    };
    // from the middle of the text to its baseline: a third of its size
    let _ = writeln!(
        s,
        r#"<text x="{x:.2}" y="{:.2}" text-anchor="{anchor}" font-size="{size}"{look} fill="{color}"{turn}>{}</text>"#,
        y + size / 3.0,
        esc(&l.text)
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_statement;

    /// Fonts of the titles and the numbers: in the file only when chosen, in the
    /// picture, and with room for larger text.
    #[test]
    fn fonts_of_titles_and_numbers() {
        let plain = PlotSpec {
            x_title: "Distance".into(),
            y_title: "Moment".into(),
            ..PlotSpec::new(&["sin(x)"], 0.0, 6.0)
        };
        let json = serde_json::to_string(&plain).unwrap();
        assert!(!json.contains("font"), "{json}");
        let mut s = plain.clone();
        s.title_font = TextStyle {
            font: Some("A \"B\" & C".into()),
            size: Some(18.0),
            italic: true,
            ..TextStyle::default()
        };
        s.number_font.bold = true;
        s.number_font.size = Some(16.5);
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<PlotSpec>(&json).unwrap(), s);

        let data = compute(&Env::new(), &s);
        let svg = to_svg(&s, &data);
        let title = r#"font-size="24" font-family="'A B &amp; C', sans-serif" font-style="italic""#;
        assert_eq!(svg.matches(title).count(), 2, "{svg}");
        assert!(
            svg.contains(r#"font-size="22" font-weight="bold""#),
            "{svg}"
        );

        let area = |s: &PlotSpec| Frame::new(s, Some(&data), 360.0, 240.0).area;
        let ([l, t, r, b], [l2, t2, r2, b2]) = (area(&plain), area(&s));
        assert_eq!([l, t, r, b], [67.0, 8.0, 350.0, 199.0]);
        assert!(l2 > l + 50.0 && t2 > t && r2 == r && b2 < b - 25.0);
    }

    fn env(defs: &str) -> Env {
        let mut env = Env::new();
        for line in defs.lines().filter(|l| !l.trim().is_empty()) {
            env.exec(&parse_statement(line).unwrap().unwrap()).unwrap();
        }
        env
    }

    #[test]
    fn samples_functions() {
        let d = compute(
            &env("f(t) := t^2"),
            &PlotSpec::new(&["sin(x)", "f", "nope(x)"], -3.0, 3.0),
        );
        assert_eq!(d.traces.len(), 3);
        let sin = &d.traces[0];
        assert_eq!(sin.segments.len(), 1);
        assert!(sin.segments[0].len() > SAMPLES);
        assert!(
            sin.segments[0]
                .iter()
                .all(|p| (p[1] - p[0].sin()).abs() < 1e-12)
        );
        let sq = &d.traces[1];
        assert!(sq.error.is_none());
        assert!((sq.segments[0].last().unwrap()[1] - 9.0).abs() < 1e-9);
        assert!(d.traces[2].error.as_ref().unwrap().contains("not defined"));
        // auto range covers 0..9 with a margin
        assert!(d.y_range[0] < 0.0 && d.y_range[1] > 9.0 && d.y_range[1] < 10.0);
    }

    #[test]
    fn gaps_and_poles() {
        // sqrt is undefined for x < 0; 1/x jumps at 0; tan has poles
        let d = compute(
            &Env::new(),
            &PlotSpec::new(&["sqrt(x)", "1/x", "tan(x)"], -2.0, 2.0),
        );
        assert!(d.traces[0].segments.iter().flatten().all(|p| p[0] >= 0.0));
        assert_eq!(d.traces[1].segments.len(), 2, "1/x splits at 0");
        let d = compute(&Env::new(), &PlotSpec::new(&["tan(x)"], -4.0, 4.0));
        assert!(d.traces[0].segments.len() >= 3);
        assert!(
            d.y_range[1] < 20.0,
            "poles do not blow up the range: {:?}",
            d.y_range
        );
    }

    #[test]
    fn data_points_and_svg() {
        let d = compute(
            &env("P := [0, 1; 1, 3; 2, 2]"),
            &PlotSpec::new(&["P", "[4; 5; 6]"], 0.0, 3.0),
        );
        assert_eq!(
            d.traces[0].segments[0],
            vec![[0.0, 1.0], [1.0, 3.0], [2.0, 2.0]]
        );
        assert!(d.traces[0].markers);
        // a scatter: dots, no line, whatever the number of points
        let mut spec2 = PlotSpec::new(&["P", "[4; 5; 6]"], 0.0, 3.0);
        spec2.set_style(Some(0), TraceStyle::Dots);
        let d2 = compute(&env("P := [0, 1; 1, 3; 2, 2]"), &spec2);
        assert!(d2.traces[0].markers && !d2.traces[0].line);
        spec2.set_style(None, TraceStyle::Auto);
        assert!(spec2.styles.is_empty(), "all automatic: nothing to save");
        assert_eq!(d.traces[1].segments[0][2], [3.0, 6.0]);
        let svg = to_svg(&PlotSpec::default(), &d);
        assert!(
            svg.starts_with("<svg")
                && svg.contains("polyline")
                && svg.trim_end().ends_with("</svg>")
        );
    }

    #[test]
    fn zoom_and_pan() {
        let mut s = PlotSpec::new(&["x"], -10.0, 10.0);
        let data = compute(&Env::new(), &s);
        s.zoom(&Axes::of(&s, Some(&data)), 0.5, Some(0.5), None);
        assert_eq!((s.x_min, s.x_max, s.y_min), (-5.0, 5.0, None));
        (s.y_min, s.y_max) = (Some(-1.0), Some(1.0));
        s.zoom(&Axes::of(&s, None), 2.0, Some(1.0), Some(1.0));
        assert_eq!((s.x_min, s.x_max), (-15.0, 5.0));
        assert_eq!((s.y_min, s.y_max), (Some(-3.0), Some(1.0)));
        s.pan(&Axes::of(&s, None), 0.05, 0.125);
        assert_eq!(
            (s.x_min, s.x_max, s.y_min, s.y_max),
            (-14.0, 6.0, Some(-2.5), Some(1.5))
        );
    }

    #[test]
    fn axis_units() {
        let env = env("w := 10 kN/m\nL := 6 m\nM(x) := w*x*(L - x)/2");
        let mut s = PlotSpec::new(&["M", "w*x"], 0.0, 6.0);
        s.x_unit = "m".into();
        s.y_unit = "kN*m".into();
        s.x_title = "x".into();
        let d = compute(&env, &s);
        let top = d.traces[0].segments[0].iter().map(|p| p[1]);
        assert!((top.fold(0.0, f64::max) - 45.0).abs() < 0.01, "in kN·m");
        let e = d.traces[1].error.as_deref().unwrap();
        assert!(e.contains("units do not match"), "{e}");
        assert_eq!(s.captions(), ["x [m]", "[kN·m]", ""]);
        // points with units; zero needs none; plain numbers are not kN·m
        s.traces = vec!["[0, 0; 2 m, 5 kN*m]".into(), "[1, 2; 3, 4]".into()];
        let d = compute(&env, &s);
        assert_eq!(d.traces[0].segments[0], vec![[0.0, 0.0], [2.0, 5.0]]);
        assert!(d.traces[1].error.is_some());
        s.x_unit = "nope".into();
        assert!(compute(&env, &s).error.unwrap().contains("x-axis"));
    }

    #[test]
    fn log_axes() {
        let mut s = PlotSpec::new(&["x^2", "-x"], 0.1, 1000.0);
        (s.x_log, s.y_log) = (true, true);
        let d = compute(&Env::new(), &s);
        let p = &d.traces[0].segments[0];
        // evenly spaced in the logarithm; a power is a straight line
        assert!((p[1][0] / p[0][0] - p[2][0] / p[1][0]).abs() < 1e-9);
        assert!((p[7][1] / p[7][0].powi(2) - 1.0).abs() < 1e-9);
        assert!(d.y_range[0] > 0.0 && d.y_range[0] < 0.01 && d.y_range[1] > 1e6);
        assert!(d.traces[1].error.as_deref().unwrap().contains("above zero"));
        assert!(d.error.is_none());
        s.x_min = 0.0;
        let e = compute(&Env::new(), &s).error.unwrap();
        assert!(e.contains("x-axis is logarithmic"), "{e}");
    }

    #[test]
    fn second_axis_and_point_names() {
        let mut s = PlotSpec::new(&["x", "100*x", "[1, 2; 3, 4; 5, 6]"], 0.0, 10.0);
        s.set_right(1, true);
        s.set_labels(2, "LC1; ; <LC3>".into());
        s.y2_title = "force".into();
        let d = compute(&Env::new(), &s);
        assert!(d.y_range[1] < 11.0 && d.y2_range.unwrap()[1] > 1000.0);
        assert_eq!(
            d.traces[2].labels,
            [([1.0, 2.0], "LC1".into()), ([5.0, 6.0], "<LC3>".into())]
        );
        let svg = to_svg(&s, &d);
        assert!(svg.contains("&lt;LC3&gt;") && svg.contains("rotate(-90"));
        assert!(svg.contains("100*x (right axis)"));
        // both y-axes move together, each by its own scale
        let axes = Axes::of(&s, Some(&d));
        s.pan(&axes, 0.0, 0.5);
        let half = |r: [f64; 2]| r[0] + (r[1] - r[0]) / 2.0;
        assert!((s.y_min.unwrap() - half(d.y_range)).abs() < 1e-9);
        assert!((s.y2_min.unwrap() - half(d.y2_range.unwrap())).abs() < 1e-9);
        s.fit();
        s.set_right(1, false);
        assert!(s.right.is_empty() && s.y2_min.is_none());
    }
}
