//! 2-D plots. A plot region holds a list of traces — expressions in `x`
//! (`sin(x)`, `f`, `x^2/10`) or matrices of points — and an x/y view range.
//! [`compute`] samples them adaptively (more points where the curve bends,
//! gaps where it is undefined or jumps); [`to_svg`] draws the result.

use crate::ast::{Expr, ExprKind};
use crate::eval::Env;
use crate::parser::parse_expression;
use crate::value::{Matrix, Value};
use serde::{Deserialize, Serialize};
use std::fmt::Write;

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
}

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
        }
    }
}

impl PlotSpec {
    /// The style of trace `k`.
    pub fn style(&self, k: usize) -> TraceStyle {
        self.styles.get(k).copied().unwrap_or_default()
    }

    /// Set the style of trace `k` (`None`: every trace).
    pub fn set_style(&mut self, k: Option<usize>, style: TraceStyle) {
        match k {
            Some(k) => {
                if self.styles.len() <= k {
                    self.styles.resize(k + 1, TraceStyle::Auto);
                }
                self.styles[k] = style;
            }
            None => self.styles = vec![style; self.traces.len()],
        }
        while self.styles.last() == Some(&TraceStyle::Auto) {
            self.styles.pop();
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

    /// Zoom by `factor` (< 1 zooms in) around the point (`cx`, `cy`); a `None`
    /// centre leaves that axis alone. `y_now` is the y range currently shown.
    pub fn zoom(&mut self, factor: f64, cx: Option<f64>, cy: Option<f64>, y_now: [f64; 2]) {
        if let Some(c) = cx {
            let (a, b) = (c + (self.x_min - c) * factor, c + (self.x_max - c) * factor);
            if b - a > 1e-12 && b - a < 1e15 {
                (self.x_min, self.x_max) = (a, b);
            }
        }
        if let Some(c) = cy {
            let (a, b) = (c + (y_now[0] - c) * factor, c + (y_now[1] - c) * factor);
            if b - a > 1e-12 && b - a < 1e15 {
                (self.y_min, self.y_max) = (Some(a), Some(b));
            }
        }
    }

    /// Shift the view by (`dx`, `dy`) in data units.
    pub fn pan(&mut self, dx: f64, dy: f64, y_now: [f64; 2]) {
        self.x_min += dx;
        self.x_max += dx;
        if dy != 0.0 {
            (self.y_min, self.y_max) = (Some(y_now[0] + dy), Some(y_now[1] + dy));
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
}

/// Samples across the x range before refinement.
const SAMPLES: usize = 240;
/// Each interval may be halved this many times where the curve bends.
const MAX_DEPTH: u32 = 5;

/// Evaluate every trace of `spec` with the definitions in `env`.
pub fn compute(env: &Env, spec: &PlotSpec) -> PlotData {
    let (x0, x1) = if spec.x_max > spec.x_min {
        (spec.x_min, spec.x_max)
    } else {
        (-10.0, 10.0)
    };
    let traces: Vec<Trace> = spec
        .traces
        .iter()
        .enumerate()
        .filter(|(_, t)| !t.trim().is_empty())
        .map(|(k, t)| {
            let mut tr = trace(env, t, x0, x1);
            match spec.style(k) {
                TraceStyle::Auto => {}
                TraceStyle::Line => tr.markers = false,
                TraceStyle::Dots => (tr.markers, tr.line) = (true, false),
                TraceStyle::Both => tr.markers = true,
            }
            tr
        })
        .collect();
    let y_range = match (spec.y_min, spec.y_max) {
        (Some(a), Some(b)) if b > a => [a, b],
        (lo, hi) => {
            let [a, b] = fit_y(&traces, x0, x1);
            let (a, b) = (lo.unwrap_or(a), hi.unwrap_or(b));
            if b > a { [a, b] } else { [a - 1.0, a + 1.0] }
        }
    };
    PlotData {
        traces,
        x_range: [x0, x1],
        y_range,
    }
}

fn error_trace(label: &str, msg: impl Into<String>) -> Trace {
    Trace {
        label: label.to_string(),
        segments: Vec::new(),
        markers: false,
        line: true,
        error: Some(msg.into()),
    }
}

fn trace(env: &Env, src: &str, x0: f64, x1: f64) -> Trace {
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
    let first = env.eval_with(&expr, "x", Value::number(x0));
    if let Ok(Value::Matrix(m)) = &first {
        return data_trace(label, m);
    }
    let mut first_error = None;
    let mut f = |x: f64| -> Option<f64> {
        match env.eval_with(&expr, "x", Value::number(x)) {
            Ok(Value::Scalar(s))
                if s.im.abs() <= 1e-12 * s.re.abs().max(1.0) && s.re.is_finite() =>
            {
                Some(s.re)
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
    let segments = sample(&mut f, x0, x1);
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
        error,
    }
}

/// Points from a matrix: N×2 rows (x, y), 2×N columns, or a vector of y values at x = 1, 2, ….
/// Point data with more points than this is drawn without dots.
pub const MARKER_LIMIT: usize = 30;

fn data_trace(label: &str, m: &Matrix) -> Trace {
    let at = |i, j| m.get(i, j).re;
    let pts: Vec<[f64; 2]> = if m.cols == 2 {
        (0..m.rows).map(|i| [at(i, 0), at(i, 1)]).collect()
    } else if m.rows == 2 {
        (0..m.cols).map(|j| [at(0, j), at(1, j)]).collect()
    } else if m.cols == 1 || m.rows == 1 {
        m.data
            .iter()
            .enumerate()
            .map(|(k, s)| [(k + 1) as f64, s.re])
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
    let segments: Vec<Vec<[f64; 2]>> = pts
        .split(|p| !(p[0].is_finite() && p[1].is_finite()))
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
fn fit_y(traces: &[Trace], x0: f64, x1: f64) -> [f64; 2] {
    let mut pts: Vec<(f64, f64)> = Vec::new(); // (y, weight)
    for t in traces {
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
                pts.push((p[1], w));
            }
        }
    }
    if pts.is_empty() {
        return [-1.0, 1.0];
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
    if hi - lo < 1e-12 * hi.abs().max(1.0) {
        return [lo - 1.0, hi + 1.0];
    }
    let pad = (hi - lo) * 0.06;
    [lo - pad, hi + pad]
}

/// Round tick positions ("nice numbers": 1, 2 or 5 × 10ⁿ) covering `[lo, hi]`.
pub fn ticks(lo: f64, hi: f64, target: usize) -> (Vec<f64>, f64) {
    let span = hi - lo;
    if !(span > 0.0 && span.is_finite()) {
        return (vec![lo], 1.0);
    }
    let raw = span / target.max(1) as f64;
    let mag = 10f64.powf(raw.log10().floor());
    let step = mag
        * match raw / mag {
            n if n < 1.5 => 1.0,
            n if n < 3.0 => 2.0,
            n if n < 7.0 => 5.0,
            _ => 10.0,
        };
    let mut out = Vec::new();
    let mut k = (lo / step).ceil();
    while k * step <= hi + step * 1e-9 && out.len() < 1000 {
        let v = k * step;
        out.push(if v.abs() < step * 1e-9 { 0.0 } else { v });
        k += 1.0;
    }
    (out, step)
}

/// Tick label with just enough decimals for `step`: `0.5`, `-2`, `1e+06`.
pub fn tick_label(v: f64, step: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    if v.abs() >= 1e6 || v.abs() < 1e-4 {
        return format!("{v:.1e}").replace("e", "·10^").replace(".0·", "·");
    }
    let decimals = (-step.log10().floor()).max(0.0) as usize;
    format!("{v:.decimals$}").replace('-', "−")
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
    let (ml, mr, mt, mb) = (52.0, 12.0, 10.0, 28.0);
    let (pw, ph) = (w - ml - mr, h - mt - mb);
    let [x0, x1] = data.x_range;
    let [y0, y1] = data.y_range;
    let sx = |x: f64| ml + (x - x0) / (x1 - x0) * pw;
    let sy = |y: f64| mt + (y1 - y) / (y1 - y0) * ph;
    let mut s = String::new();
    let _ = writeln!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" font-family="sans-serif" font-size="11">"#
    );
    let _ = writeln!(s, r#"<rect width="{w}" height="{h}" fill="white"/>"#);
    let _ = writeln!(
        s,
        r#"<defs><clipPath id="{id}"><rect x="{ml}" y="{mt}" width="{pw}" height="{ph}"/></clipPath></defs>"#
    );
    let (xt, xstep) = ticks(x0, x1, (pw / 70.0).max(2.0) as usize);
    let (yt, ystep) = ticks(y0, y1, (ph / 40.0).max(2.0) as usize);
    for &x in &xt {
        if spec.grid {
            let _ = writeln!(
                s,
                r##"<line x1="{0:.2}" y1="{mt}" x2="{0:.2}" y2="{1:.2}" stroke="#e5e7eb"/>"##,
                sx(x),
                mt + ph
            );
        }
        let label = tick_label(x, xstep);
        let _ = writeln!(
            s,
            r##"<text x="{:.2}" y="{:.2}" text-anchor="middle" fill="#444">{label}</text>"##,
            sx(x),
            mt + ph + 16.0
        );
    }
    for &y in &yt {
        if spec.grid {
            let _ = writeln!(
                s,
                r##"<line x1="{ml}" y1="{0:.2}" x2="{1:.2}" y2="{0:.2}" stroke="#e5e7eb"/>"##,
                sy(y),
                ml + pw
            );
        }
        let label = tick_label(y, ystep);
        let _ = writeln!(
            s,
            r##"<text x="{:.2}" y="{:.2}" text-anchor="end" fill="#444">{label}</text>"##,
            ml - 6.0,
            sy(y) + 4.0
        );
    }
    if x0 < 0.0 && x1 > 0.0 {
        let _ = writeln!(
            s,
            r##"<line x1="{0:.2}" y1="{mt}" x2="{0:.2}" y2="{1:.2}" stroke="#888"/>"##,
            sx(0.0),
            mt + ph
        );
    }
    if y0 < 0.0 && y1 > 0.0 {
        let _ = writeln!(
            s,
            r##"<line x1="{ml}" y1="{0:.2}" x2="{1:.2}" y2="{0:.2}" stroke="#888"/>"##,
            sy(0.0),
            ml + pw
        );
    }
    let _ = writeln!(
        s,
        r##"<rect x="{ml}" y="{mt}" width="{pw}" height="{ph}" fill="none" stroke="#888"/>"##
    );
    let _ = writeln!(
        s,
        r#"<g clip-path="url(#{id})" fill="none" stroke-width="1.6" stroke-linejoin="round">"#
    );
    for (k, t) in data.traces.iter().enumerate() {
        let (r, g, b) = COLORS[k % COLORS.len()];
        for seg in &t.segments {
            let pts: Vec<String> = seg
                .iter()
                .map(|p| format!("{:.2},{:.2}", sx(p[0]), sy(p[1]).clamp(-1e4, 1e4)))
                .collect();
            if t.line {
                let _ = writeln!(
                    s,
                    r#"<polyline stroke="rgb({r},{g},{b})" points="{}"/>"#,
                    pts.join(" ")
                );
            }
            if t.markers {
                for p in seg {
                    let rad = if t.line { 2.5 } else { 3.0 };
                    let _ = writeln!(
                        s,
                        r#"<circle cx="{:.2}" cy="{:.2}" r="{rad}" fill="rgb({r},{g},{b})"/>"#,
                        sx(p[0]),
                        sy(p[1])
                    );
                }
            }
        }
    }
    let _ = writeln!(s, "</g>");
    if spec.legend {
        for (k, t) in data.traces.iter().enumerate() {
            let (r, g, b) = COLORS[k % COLORS.len()];
            let y = mt + 14.0 + 15.0 * k as f64;
            let x = ml + 10.0;
            let label = t
                .label
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            if t.line {
                let _ = writeln!(
                    s,
                    r#"<line x1="{x}" y1="{0}" x2="{1}" y2="{0}" stroke="rgb({r},{g},{b})" stroke-width="2"/>"#,
                    y - 4.0,
                    x + 16.0
                );
            } else {
                let _ = writeln!(
                    s,
                    r#"<circle cx="{}" cy="{}" r="3" fill="rgb({r},{g},{b})"/>"#,
                    x + 8.0,
                    y - 4.0
                );
            }
            let _ = writeln!(
                s,
                r##"<text x="{}" y="{y}" fill="#222">{label}</text>"##,
                x + 21.0
            );
        }
    }
    s.push_str("</svg>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_statement;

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
        s.zoom(0.5, Some(0.0), None, [-1.0, 1.0]);
        assert_eq!((s.x_min, s.x_max, s.y_min), (-5.0, 5.0, None));
        s.zoom(2.0, Some(5.0), Some(1.0), [-1.0, 1.0]);
        assert_eq!((s.x_min, s.x_max), (-15.0, 5.0));
        assert_eq!((s.y_min, s.y_max), (Some(-3.0), Some(1.0)));
        s.pan(1.0, 0.5, [-3.0, 1.0]);
        assert_eq!(
            (s.x_min, s.x_max, s.y_min, s.y_max),
            (-14.0, 6.0, Some(-2.5), Some(1.5))
        );
    }

    #[test]
    fn nice_ticks() {
        assert_eq!(ticks(-1.0, 1.0, 4).0, vec![-1.0, -0.5, 0.0, 0.5, 1.0]);
        assert_eq!(
            ticks(0.0, 100.0, 5).0,
            vec![0.0, 20.0, 40.0, 60.0, 80.0, 100.0]
        );
        assert_eq!(tick_label(0.5, 0.5), "0.5");
        assert_eq!(tick_label(-2.0, 1.0), "−2");
    }
}
