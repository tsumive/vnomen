//! Plot axes: linear and logarithmic scales, ticks, zoom and pan, and the
//! layout of everything around the curves (grid, tick marks, numbers, titles,
//! point labels). The page and the exports draw the same [`Frame`], so a plot
//! looks the same in all of them.

use crate::plot::{PlotData, PlotSpec};
use crate::surface::PlotForm;

/// One axis: the values it spans, on a linear or a log scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axis {
    pub min: f64,
    pub max: f64,
    pub log: bool,
}

impl Axis {
    /// A log axis that would reach zero or below is drawn linear (and the plot
    /// says why, see [`PlotData::error`]).
    pub fn new([min, max]: [f64; 2], log: bool) -> Self {
        let (min, max) = if max > min {
            (min, max)
        } else {
            (min, min + 1.0)
        };
        let log = log && min > 0.0;
        Self { min, max, log }
    }

    /// The value on the scale: itself, or its logarithm.
    fn scale(&self, v: f64) -> f64 {
        if self.log { v.log10() } else { v }
    }

    fn unscale(&self, u: f64) -> f64 {
        if self.log { 10f64.powf(u) } else { u }
    }

    fn ends(&self) -> (f64, f64) {
        (self.scale(self.min), self.scale(self.max))
    }

    /// Where `v` is along the axis: 0 at its start, 1 at its end.
    pub fn at(&self, v: f64) -> f64 {
        let (a, b) = self.ends();
        (self.scale(v) - a) / (b - a)
    }

    /// The value at `t` along the axis.
    pub fn value(&self, t: f64) -> f64 {
        let (a, b) = self.ends();
        self.unscale(a + t * (b - a))
    }

    /// The range after zooming by `factor` (< 1 zooms in) around the point
    /// `t` along the axis; `None` when it would get too small or too large.
    pub fn zoom(&self, factor: f64, t: f64) -> Option<[f64; 2]> {
        let (a, b) = self.ends();
        let c = a + t * (b - a);
        self.range(c + (a - c) * factor, c + (b - c) * factor)
    }

    /// The range after moving the view by `t` of the axis length.
    pub fn pan(&self, t: f64) -> Option<[f64; 2]> {
        let (a, b) = self.ends();
        self.range(a + t * (b - a), b + t * (b - a))
    }

    fn range(&self, a: f64, b: f64) -> Option<[f64; 2]> {
        if self.log {
            // from 10⁻³⁰⁰ to 10³⁰⁰, and at least a hundredth of a decade
            return (b - a > 0.01 && a > -300.0 && b < 300.0)
                .then(|| [10f64.powf(a), 10f64.powf(b)]);
        }
        (b - a > 1e-12 && b - a < 1e15).then_some([a, b])
    }

    /// Round values along the axis, about `target` of them, with their labels.
    /// An empty label is a grid line only (between the decades of a log axis).
    pub fn ticks(&self, target: usize) -> Vec<(f64, String)> {
        let (a, b) = self.ends();
        if !self.log || b - a < 1.0 {
            let (t, step) = ticks(self.min, self.max, target);
            return t.into_iter().map(|v| (v, tick_label(v, step))).collect();
        }
        let decades = b - a;
        // every decade, or every second, third, … when there are many
        let every = (decades / target.max(1) as f64).ceil().max(1.0) as i32;
        let few = decades * 3.0 <= target as f64;
        let mut out = Vec::new();
        for k in a.floor() as i32..=b.ceil() as i32 {
            for m in 1..10 {
                let v = m as f64 * 10f64.powi(k);
                if v < self.min * (1.0 - 1e-9) || v > self.max * (1.0 + 1e-9) {
                    continue;
                }
                let labelled = if m == 1 {
                    k.rem_euclid(every) == 0
                } else {
                    few && (m == 2 || m == 5)
                };
                if labelled {
                    out.push((v, tick_label(v, 10f64.powi(k))));
                } else if every == 1 {
                    out.push((v, String::new()));
                }
            }
        }
        out
    }
}

/// The axes of a plot as shown now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axes {
    pub x: Axis,
    pub y: Axis,
    /// The second y-axis, on the right, when a trace uses it.
    pub y2: Option<Axis>,
}

impl Axes {
    /// Fixed ranges come from `spec` (they follow the mouse at once), fitted
    /// ones from `data`.
    pub fn of(spec: &PlotSpec, data: Option<&PlotData>) -> Self {
        let pick = |lo: Option<f64>, hi: Option<f64>, fitted: Option<[f64; 2]>| match (lo, hi) {
            (Some(a), Some(b)) if b > a => [a, b],
            _ => fitted.unwrap_or([lo.unwrap_or(-1.0), hi.unwrap_or(1.0)]),
        };
        let x = if spec.x_max > spec.x_min {
            [spec.x_min, spec.x_max]
        } else {
            [-10.0, 10.0]
        };
        // a surface has linear axes, and shows as much of y as of x
        let curve = spec.form.is_curve();
        let y_fitted = if curve {
            data.map(|d| d.y_range)
        } else {
            Some(x)
        };
        Self {
            x: Axis::new(x, spec.x_log && curve),
            y: Axis::new(pick(spec.y_min, spec.y_max, y_fitted), spec.y_log && curve),
            y2: data
                .and_then(|d| d.y2_range)
                .map(|fitted| Axis::new(pick(spec.y2_min, spec.y2_max, Some(fitted)), spec.y2_log)),
        }
    }

    /// The y-axis a trace belongs to.
    pub fn y_of(&self, right: bool) -> &Axis {
        match &self.y2 {
            Some(y2) if right => y2,
            _ => &self.y,
        }
    }
}

/// How a straight line of the frame is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Grid,
    /// Grid lines between the decades of a log axis: fainter.
    Fine,
    /// Tick marks and the axes through zero.
    Axis,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Start,
    Middle,
    End,
}

/// A piece of text of the frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    /// The middle of the text's height, at the `align` end of its width.
    pub at: [f64; 2],
    pub align: Align,
    pub text: String,
    /// Read upwards (titles of y-axes): turned a quarter to the left.
    pub upright: bool,
    /// An axis title (a little larger), not a number.
    pub title: bool,
    /// Beside a point of this trace, in its colour.
    pub trace: Option<usize>,
}

/// Everything of a plot but its curves and legend, in page units from the
/// plot's top-left corner.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// The rectangle inside the axes: left, top, right, bottom.
    pub area: [f64; 4],
    pub axes: Axes,
    pub lines: Vec<(LineKind, [f64; 2], [f64; 2])>,
    pub labels: Vec<Label>,
}

/// Text size of numbers and of titles.
pub const NUMBER_SIZE: f64 = 11.0;
pub const TITLE_SIZE: f64 = 12.0;

impl Frame {
    /// Lay out a plot `w` × `h` large.
    pub fn new(spec: &PlotSpec, data: Option<&PlotData>, w: f64, h: f64) -> Self {
        let axes = Axes::of(spec, data);
        let [xt, yt, y2t] = spec.captions();
        // sizes of the numbers and the titles, as multiples of the usual ones
        let (k, m) = (spec.text_scale(false), spec.text_scale(true));
        let large = k.max(1.0);
        let title = |t: &str| if t.is_empty() { 0.0 } else { 17.0 * m };
        let right = match axes.y2 {
            Some(_) => 5.0 + 39.0 * k + title(&y2t),
            None => crate::surface::scale_room(spec),
        };
        if spec.form == PlotForm::Surface {
            // its axes are in space: see `surface::draw`
            return Self {
                area: [4.0, 4.0, w - right, h - 4.0],
                axes,
                lines: Vec::new(),
                labels: Vec::new(),
            };
        }
        let area = [
            5.0 + 45.0 * k + title(&yt),
            8.0 * large,
            w - right,
            h - (10.0 + 14.0 * k) - title(&xt),
        ];
        let [l, t, r, b] = area;
        let (pw, ph) = (r - l, b - t);
        let sx = |x: f64| l + axes.x.at(x) * pw;
        let sy = |axis: &Axis, y: f64| b - axis.at(y) * ph;
        let mut lines = Vec::new();
        let mut labels = Vec::new();
        let mut text = |at, align, text: String| {
            labels.push(Label {
                at,
                align,
                text,
                upright: false,
                title: false,
                trace: None,
            })
        };
        for (x, label) in axes.x.ticks((pw / (70.0 * large)).max(2.0) as usize) {
            let x = sx(x);
            if spec.grid {
                let kind = if label.is_empty() {
                    LineKind::Fine
                } else {
                    LineKind::Grid
                };
                lines.push((kind, [x, t], [x, b]));
            }
            if !label.is_empty() {
                lines.push((LineKind::Axis, [x, b], [x, b + 3.0]));
                // the last number stays inside the plot's edge
                let half = label.chars().count() as f64 * 3.2 * k;
                text([x.min(w - half), b + 5.0 + 7.0 * k], Align::Middle, label);
            }
        }
        let target = (ph / (38.0 * large)).max(2.0) as usize;
        for (y, label) in axes.y.ticks(target) {
            let y = sy(&axes.y, y);
            if spec.grid {
                let kind = if label.is_empty() {
                    LineKind::Fine
                } else {
                    LineKind::Grid
                };
                lines.push((kind, [l, y], [r, y]));
            }
            if !label.is_empty() {
                lines.push((LineKind::Axis, [l - 3.0, y], [l, y]));
                text([l - 5.0, y], Align::End, label);
            }
        }
        if let Some(y2) = &axes.y2 {
            // its own numbers, without a second grid
            for (y, label) in y2.ticks(target) {
                if !label.is_empty() {
                    let y = sy(y2, y);
                    lines.push((LineKind::Axis, [r, y], [r + 3.0, y]));
                    text([r + 5.0, y], Align::Start, label);
                }
            }
        }
        // axes through the origin
        if axes.x.min < 0.0 && axes.x.max > 0.0 {
            lines.push((LineKind::Axis, [sx(0.0), t], [sx(0.0), b]));
        }
        if axes.y.min < 0.0 && axes.y.max > 0.0 {
            let y = sy(&axes.y, 0.0);
            lines.push((LineKind::Axis, [l, y], [r, y]));
        }
        let mut titled = |at, text: String, upright| {
            if !text.is_empty() {
                labels.push(Label {
                    at,
                    align: Align::Middle,
                    text,
                    upright,
                    title: true,
                    trace: None,
                });
            }
        };
        titled([(l + r) / 2.0, h - 10.0 * m], xt, false);
        titled([9.0 * m, (t + b) / 2.0], yt, true);
        if axes.y2.is_some() {
            titled([w - 9.0 * m, (t + b) / 2.0], y2t, true);
        }
        for (nr, trace) in data.iter().flat_map(|d| d.traces.iter().enumerate()) {
            for (p, name) in &trace.labels {
                let (x, y) = (sx(p[0]), sy(axes.y_of(trace.right), p[1]));
                if !(x >= l && x <= r && y >= t && y <= b) {
                    continue;
                }
                // up and to the right of the point, or to the left near the edge
                let left = x + 8.0 + name.chars().count() as f64 * 6.5 * k > r;
                let up = if y - 16.0 * k < t { 9.0 * k } else { -9.0 * k };
                labels.push(Label {
                    at: [if left { x - 5.0 } else { x + 5.0 }, y + up],
                    align: if left { Align::End } else { Align::Start },
                    text: name.clone(),
                    upright: false,
                    title: false,
                    trace: Some(nr),
                });
            }
        }
        Self {
            area,
            axes,
            lines,
            labels,
        }
    }

    /// Where a data point is drawn.
    pub fn place(&self, p: [f64; 2], right: bool) -> [f64; 2] {
        let [l, t, r, b] = self.area;
        // far-off points stay finite in f32 (they are clipped)
        let far = |v: f64| v.clamp(-1e4, 1e4);
        [
            l + far(self.axes.x.at(p[0])) * (r - l),
            b - far(self.axes.y_of(right).at(p[1])) * (b - t),
        ]
    }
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
        let text = format!("{v:.1e}").replace("e", "·10^").replace(".0·", "·");
        // 10^-6, not 1·10^-6
        return match text.strip_prefix("1·") {
            Some(power) => power.to_string(),
            None => text,
        };
    }
    let decimals = (-step.log10().floor()).max(0.0) as usize;
    format!("{v:.decimals$}").replace('-', "−")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nice_ticks() {
        assert_eq!(ticks(-1.0, 1.0, 4).0, vec![-1.0, -0.5, 0.0, 0.5, 1.0]);
        assert_eq!(
            ticks(0.0, 100.0, 5).0,
            vec![0.0, 20.0, 40.0, 60.0, 80.0, 100.0]
        );
        assert_eq!(tick_label(0.5, 0.5), "0.5");
        assert_eq!(tick_label(-2.0, 1.0), "−2");
        assert_eq!(tick_label(1e-6, 1e-6), "10^-6");
        assert_eq!(tick_label(2.5e6, 5e5), "2.5·10^6");
    }

    #[test]
    fn log_axis() {
        let a = Axis::new([0.01, 100.0], true);
        assert!((a.at(1.0) - 0.5).abs() < 1e-12 && (a.value(0.75) - 10.0).abs() < 1e-9);
        let named = |a: &Axis, n| -> Vec<String> {
            let t = a.ticks(n).into_iter();
            t.map(|t| t.1).filter(|l| !l.is_empty()).collect()
        };
        assert_eq!(named(&a, 5), ["0.01", "0.1", "1", "10", "100"]);
        // the ends of the range are not lost to rounding; 2 and 5 when there is room
        let b = Axis::new([1.0, 10.0], true);
        assert_eq!(named(&b, 5), ["1", "2", "5", "10"]);
        assert_eq!(b.ticks(5).len(), 10, "grid lines at 1, 2, … 10");
        // many decades: some are left out, and no fine lines
        assert!(Axis::new([1e-9, 1e9], true).ticks(5).len() <= 6);
        // zoom and pan keep the ratio, and never reach zero
        let z = a.zoom(0.5, 0.5).unwrap();
        assert!((z[0] - 0.1).abs() < 1e-9 && (z[1] - 10.0).abs() < 1e-9);
        let p = a.pan(-0.5).unwrap();
        assert!((p[0] - 1e-4).abs() < 1e-12 && (p[1] - 1.0).abs() < 1e-9);
        assert!(!Axis::new([0.0, 10.0], true).log);
    }
}
