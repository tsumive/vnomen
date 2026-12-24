//! Surface and contour plots: the height of a function of `x` and `y`, or of a
//! matrix of heights. [`compute`] turns it into a mesh of small flat pieces in
//! the units of the axes; [`draw`] turns the mesh into a [`Picture`] in page
//! units. The page, SVG, HTML, Word, PDF and the CLI all show that picture.

use crate::ast::{Expr, ExprKind};
use crate::axis::{Align, Axes, Frame, Label, tick_label, ticks};
use crate::eval::Env;
use crate::parser::parse_expression;
use crate::plot::{PlotData, PlotSpec, Trace, error_trace, on_axis, value_in};
use crate::units::Quantity;
use crate::value::{Matrix, Scalar, Value};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::Arc;

/// What a plot region draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlotForm {
    /// Functions of x and lists of points.
    #[default]
    Curve,
    /// A function of x and y in space.
    Surface,
    /// Lines of equal height of a function of x and y.
    Contour,
}

impl PlotForm {
    pub const ALL: [PlotForm; 3] = [PlotForm::Curve, PlotForm::Surface, PlotForm::Contour];

    pub fn label(self) -> &'static str {
        match self {
            PlotForm::Curve => "Curve",
            PlotForm::Surface => "Surface",
            PlotForm::Contour => "Contour",
        }
    }

    pub fn is_curve(&self) -> bool {
        *self == PlotForm::Curve
    }
}

/// How a surface or contour plot is drawn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SurfaceOptions {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub z_title: String,
    /// Unit of the heights, like the units of the other axes.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub z_unit: String,
    /// Fixed range of heights; `None` fits the function.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub z_min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub z_max: Option<f64>,
    /// Where a surface is seen from, in degrees: round the z-axis, and above the floor.
    pub turn: f64,
    pub tilt: f64,
    pub zoom: f64,
    /// Surface: draw the edges of the mesh.
    pub mesh: bool,
    /// Surface: contour lines on the floor.
    pub floor: bool,
    /// Pieces along each axis; `None`: [`SURFACE_CELLS`] or [`CONTOUR_CELLS`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fineness: Option<u32>,
    /// About how many contour lines, at round heights …
    pub level_count: u32,
    /// … or the heights themselves.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub levels: Vec<f64>,
    /// Contour: colour between the lines, and heights written on them.
    pub filled: bool,
    pub labels: bool,
    /// The colour scale at the right.
    pub scale: bool,
}

impl Default for SurfaceOptions {
    fn default() -> Self {
        Self {
            z_title: String::new(),
            z_unit: String::new(),
            z_min: None,
            z_max: None,
            turn: -60.0,
            tilt: 30.0,
            zoom: 1.0,
            mesh: true,
            floor: false,
            fineness: None,
            level_count: 10,
            levels: Vec::new(),
            filled: true,
            labels: true,
            scale: true,
        }
    }
}

pub const SURFACE_CELLS: u32 = 40;
pub const CONTOUR_CELLS: u32 = 60;
/// More pieces than this along an axis are too slow to turn.
pub const MAX_CELLS: u32 = 120;

impl SurfaceOptions {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn cells(&self, form: PlotForm) -> u32 {
        let usual = match form {
            PlotForm::Contour => CONTOUR_CELLS,
            _ => SURFACE_CELLS,
        };
        self.fineness.unwrap_or(usual).clamp(4, MAX_CELLS)
    }

    /// Turn the surface with the mouse: `dx`, `dy` in page units.
    pub fn turn_by(&mut self, dx: f64, dy: f64) {
        self.turn = (self.turn - dx * 0.5 + 180.0).rem_euclid(360.0) - 180.0;
        self.tilt = (self.tilt + dy * 0.5).clamp(-90.0, 90.0);
    }

    /// `factor` < 1 comes closer, as in [`PlotSpec::zoom`].
    pub fn zoom_by(&mut self, factor: f64) {
        self.zoom = (self.zoom / factor).clamp(0.2, 20.0);
    }

    pub fn reset_view(&mut self) {
        let usual = Self::default();
        (self.turn, self.tilt, self.zoom) = (usual.turn, usual.tilt, usual.zoom);
    }
}

/// A point of the mesh: x, y and height, in the units of the axes.
type P3 = [f64; 3];

/// The calculated surface: flat pieces with three or more corners. Where the
/// function has no value or jumps, there is no piece.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mesh {
    pub z_range: [f64; 2],
    /// From a matrix of heights, which is spread over the ranges.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub matrix: bool,
    pub cells: Vec<Vec<P3>>,
}

// ── calculation ─────────────────────────────────────────────────────

/// Calculate the heights of the first trace of `spec`; `units` are those of x and y.
pub(crate) fn compute(
    env: &Env,
    spec: &PlotSpec,
    units: [Option<Quantity>; 2],
    errors: &mut Vec<String>,
) -> PlotData {
    let axes = Axes::of(spec, None);
    let (x, y) = ([axes.x.min, axes.x.max], [axes.y.min, axes.y.max]);
    let z_unit = match spec.surface.z_unit.trim() {
        "" => None,
        u => env
            .unit_value(u)
            .map_err(|e| errors.push(format!("unit of the z-axis: {e}")))
            .ok(),
    };
    let mut mesh = None;
    let mut traces = Vec::new();
    for t in spec.traces.iter().filter(|t| !t.trim().is_empty()) {
        if !traces.is_empty() {
            let one = "a surface or contour plot shows one function of x and y";
            traces.push(error_trace(t.trim(), one));
            continue;
        }
        traces.push(match heights(env, spec, t.trim(), x, y, units, z_unit) {
            Ok(m) => {
                mesh = Some(Arc::new(m));
                Trace {
                    error: None,
                    ..error_trace(t.trim(), "")
                }
            }
            Err(e) => error_trace(t.trim(), e),
        });
    }
    PlotData {
        traces,
        x_range: x,
        y_range: y,
        y2_range: None,
        mesh,
        error: None,
    }
}

fn heights(
    env: &Env,
    spec: &PlotSpec,
    src: &str,
    [x0, x1]: [f64; 2],
    [y0, y1]: [f64; 2],
    [ux, uy]: [Option<Quantity>; 2],
    uz: Option<Quantity>,
) -> Result<Mesh, String> {
    let expr = parse_expression(src).map_err(|e| e.message)?;
    // a bare function name `f` means f(x, y)
    let expr = match &expr.kind {
        ExprKind::Var(name)
            if env.var(name).is_none()
                && env.function(name).is_some_and(|f| f.params.len() == 2) =>
        {
            let args = ["x", "y"].map(|v| Expr::new(ExprKind::Var(v.into()), expr.span));
            let name = name.clone();
            let args = args.to_vec();
            Expr::new(ExprKind::Call { name, args }, expr.span)
        }
        _ => expr,
    };
    let eval = |x: f64, y: f64| {
        env.eval_with_all(&expr, &[("x", value_in(x, ux)), ("y", value_in(y, uy))])
    };
    if let Ok(Value::Matrix(m)) = eval(x0, y0) {
        return from_matrix(&m, [x0, x1], [y0, y1], uz, spec);
    }
    let mut first_error = None;
    let mut mismatch = None;
    let mut f = |x: f64, y: f64| -> Option<f64> {
        match eval(x, y) {
            Ok(Value::Scalar(s)) if is_real(&s) => match on_axis(&s, uz, "z-axis") {
                Ok(z) => Some(z),
                Err(e) => {
                    mismatch.get_or_insert(e);
                    None
                }
            },
            Ok(Value::Scalar(_)) => None, // complex: undefined on the real plane
            Ok(Value::Matrix(_)) => {
                first_error
                    .get_or_insert_with(|| "the function gives a matrix for some x and y".into());
                None
            }
            Err(e) => {
                first_error.get_or_insert(e.message);
                None
            }
        }
    };
    let n = spec.surface.cells(spec.form) as usize;
    let along = |a: f64, b: f64, i: usize| a + (b - a) * i as f64 / n as f64;
    let xs: Vec<f64> = (0..=n).map(|i| along(x0, x1, i)).collect();
    let ys: Vec<f64> = (0..=n).map(|j| along(y0, y1, j)).collect();
    let z: Vec<Option<f64>> = (ys.iter())
        .flat_map(|&y| xs.iter().map(move |&x| (x, y)))
        .map(|(x, y)| f(x, y))
        .collect();
    let mut values: Vec<f64> = z.iter().flatten().copied().collect();
    values.sort_by(f64::total_cmp);
    let mut holes = values.len() < z.len();
    let steep = if values.is_empty() {
        0.0
    } else {
        (quantile(&values, 0.9) - quantile(&values, 0.1)) * 0.2
    };
    let point = |i: usize, j: usize| z[j * (n + 1) + i].map(|z| [xs[i], ys[j], z]);
    // edges across which the function jumps, from the corner at (i, j)
    let mut jumps = [vec![false; z.len()], vec![false; z.len()]];
    for j in 0..=n {
        for i in 0..=n {
            for (k, (di, dj)) in [(1, 0), (0, 1)].into_iter().enumerate() {
                if i + di > n || j + dj > n {
                    continue;
                }
                if let (Some(a), Some(b)) = (point(i, j), point(i + di, j + dj))
                    && (a[2] - b[2]).abs() > steep
                    && jump(&mut f, a, b)
                {
                    jumps[k][j * (n + 1) + i] = true;
                    holes = true;
                }
            }
        }
    }
    let mut cells = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let at = |i: usize, j: usize| j * (n + 1) + i;
            if jumps[0][at(i, j)]
                || jumps[0][at(i, j + 1)]
                || jumps[1][at(i, j)]
                || jumps[1][at(i + 1, j)]
            {
                continue;
            }
            let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let mut cell = Vec::with_capacity(5);
            for k in 0..4 {
                let ((i, j), (i2, j2)) = (corners[k], corners[(k + 1) % 4]);
                let (a, b) = (point(i, j), point(i2, j2));
                cell.extend(a);
                // up to where the function ends, not to the last whole piece
                match (a, b) {
                    (Some(a), None) => cell.push(edge(&mut f, a, [xs[i2], ys[j2]])),
                    (None, Some(b)) => cell.push(edge(&mut f, b, [xs[i], ys[j]])),
                    _ => {}
                }
            }
            if cell.len() > 2 {
                cells.push(cell);
            }
        }
    }
    if let Some(e) = mismatch {
        return Err(e);
    }
    if cells.is_empty() {
        return Err(first_error.unwrap_or_else(|| "no real values in this range".into()));
    }
    Ok(Mesh {
        z_range: z_range(&values, holes, &spec.surface),
        matrix: false,
        cells,
    })
}

fn is_real(s: &Scalar) -> bool {
    s.im.abs() <= 1e-12 * s.re.abs().max(1.0) && s.re.is_finite()
}

/// Rows of heights along y, columns along x, spread evenly over the ranges.
fn from_matrix(
    m: &Matrix,
    [x0, x1]: [f64; 2],
    [y0, y1]: [f64; 2],
    unit: Option<Quantity>,
    spec: &PlotSpec,
) -> Result<Mesh, String> {
    if m.rows < 2 || m.cols < 2 {
        let (r, c) = (m.rows, m.cols);
        return Err(format!(
            "a {r}×{c} matrix: heights need at least 2 rows and 2 columns"
        ));
    }
    let point = |i: usize, j: usize| -> Result<Option<P3>, String> {
        let s = m.get(j, i);
        if !is_real(&s) {
            return Ok(None);
        }
        Ok(Some([
            x0 + (x1 - x0) * i as f64 / (m.cols - 1) as f64,
            y0 + (y1 - y0) * j as f64 / (m.rows - 1) as f64,
            on_axis(&s, unit, "z-axis")?,
        ]))
    };
    let mut cells = Vec::new();
    for j in 0..m.rows - 1 {
        for i in 0..m.cols - 1 {
            let mut cell = Vec::with_capacity(4);
            for (i, j) in [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)] {
                cell.extend(point(i, j)?);
            }
            if cell.len() > 2 {
                cells.push(cell);
            }
        }
    }
    if cells.is_empty() {
        return Err("no real values in the matrix".into());
    }
    let mut values: Vec<f64> = cells.iter().flatten().map(|p| p[2]).collect();
    values.sort_by(f64::total_cmp);
    Ok(Mesh {
        z_range: z_range(&values, false, &spec.surface),
        matrix: true,
        cells,
    })
}

fn quantile(sorted: &[f64], q: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * q).round() as usize]
}

/// The heights shown: all of them, but not the far ends of a pole.
fn z_range(sorted: &[f64], holes: bool, o: &SurfaceOptions) -> [f64; 2] {
    let (mut lo, mut hi) = match (sorted.first(), sorted.last()) {
        (Some(a), Some(b)) => (*a, *b),
        _ => (-1.0, 1.0),
    };
    if holes && !sorted.is_empty() {
        let (a, b) = (quantile(sorted, 0.05), quantile(sorted, 0.95));
        let core = b - a;
        if core > 0.0 && a - lo > 3.0 * core {
            lo = a - core * 0.5;
        }
        if core > 0.0 && hi - b > 3.0 * core {
            hi = b + core * 0.5;
        }
    }
    if hi - lo <= 1e-9 * hi.abs().max(lo.abs()) {
        // a level plane
        let half = if hi == 0.0 { 1.0 } else { hi.abs() * 0.1 };
        (lo, hi) = (lo - half, hi + half);
    }
    let (a, b) = (o.z_min.unwrap_or(lo), o.z_max.unwrap_or(hi));
    if b > a { [a, b] } else { [a, a + 1.0] }
}

type Height<'a> = dyn FnMut(f64, f64) -> Option<f64> + 'a;

/// Does the function jump between `a` and `b`? Halve towards the larger step:
/// on a steep slope the step gets smaller, at a jump it stays.
fn jump(f: &mut Height, a: P3, b: P3) -> bool {
    let whole = (a[2] - b[2]).abs();
    let (mut a, mut b) = (a, b);
    for _ in 0..14 {
        let (x, y) = ((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0);
        let Some(z) = f(x, y) else { return true };
        if (z - a[2]).abs() > (z - b[2]).abs() {
            b = [x, y, z];
        } else {
            a = [x, y, z];
        }
        if (a[2] - b[2]).abs() < whole * 0.4 {
            return false;
        }
    }
    true
}

/// The last point with a value on the way from `good` to `bad`.
fn edge(f: &mut Height, good: P3, bad: [f64; 2]) -> P3 {
    let (mut g, mut b) = (good, bad);
    for _ in 0..24 {
        let (x, y) = ((g[0] + b[0]) / 2.0, (g[1] + b[1]) / 2.0);
        match f(x, y) {
            Some(z) => g = [x, y, z],
            None => b = [x, y],
        }
    }
    g
}

// ── contours ────────────────────────────────────────────────────────

fn triangles(cell: &[P3]) -> impl Iterator<Item = [P3; 3]> + '_ {
    let n = cell.len();
    let sum = cell
        .iter()
        .fold([0.0; 3], |s, p| [s[0] + p[0], s[1] + p[1], s[2] + p[2]]);
    let middle = sum.map(|v| v / n as f64);
    (0..n).map(move |k| [cell[k], cell[(k + 1) % n], middle])
}

/// Where the edge from `a` to `b` reaches `level`: the same from either end.
fn crossing(a: P3, b: P3, level: f64) -> P3 {
    let (a, b) = if (a[0], a[1]) <= (b[0], b[1]) {
        (a, b)
    } else {
        (b, a)
    };
    let t = (level - a[2]) / (b[2] - a[2]);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, level]
}

/// The lines where the surface is at `level`, as (x, y) points.
pub fn contour(mesh: &Mesh, level: f64) -> Vec<Vec<[f64; 2]>> {
    let mut pieces: Vec<[[f64; 2]; 2]> = Vec::new();
    for cell in &mesh.cells {
        let above = cell.iter().filter(|p| p[2] >= level).count();
        if above == 0 || above == cell.len() {
            continue; // the middle of a piece is between its corners
        }
        for t in triangles(cell) {
            let ends: Vec<[f64; 2]> = (0..3)
                .map(|k| (t[k], t[(k + 1) % 3]))
                .filter(|(a, b)| (a[2] >= level) != (b[2] >= level))
                .map(|(a, b)| crossing(a, b, level))
                .map(|p| [p[0] + 0.0, p[1] + 0.0])
                .collect();
            if let [a, b] = ends[..]
                && a != b
            {
                pieces.push([a, b]);
            }
        }
    }
    // join the pieces that share an end
    let key = |p: [f64; 2]| p.map(f64::to_bits);
    let mut at: HashMap<[u64; 2], Vec<usize>> = HashMap::new();
    for (k, piece) in pieces.iter().enumerate() {
        for end in piece {
            at.entry(key(*end)).or_default().push(k);
        }
    }
    let mut used = vec![false; pieces.len()];
    let mut out = Vec::new();
    for k in 0..pieces.len() {
        if std::mem::replace(&mut used[k], true) {
            continue;
        }
        let mut line = pieces[k].to_vec();
        for _ in 0..2 {
            while let Some(&next) = (line.last())
                .and_then(|end| at.get(&key(*end)))
                .and_then(|ks| ks.iter().find(|k| !used[**k]))
            {
                used[next] = true;
                let [a, b] = pieces[next];
                let end = line[line.len() - 1];
                line.push(if a == end { b } else { a });
            }
            line.reverse();
        }
        out.push(line);
    }
    out
}

/// The part of a flat piece between two heights, into `out` (`spare` is for the
/// work: the same two lists serve for thousands of pieces).
fn between(cell: &[P3], lo: f64, hi: f64, spare: &mut Vec<P3>, out: &mut Vec<P3>) {
    fn cut(pts: &[P3], keep: impl Fn(f64) -> bool, level: f64, out: &mut Vec<P3>) {
        out.clear();
        for (k, a) in pts.iter().enumerate() {
            let b = pts[(k + 1) % pts.len()];
            if keep(a[2]) {
                out.push(*a);
            }
            if keep(a[2]) != keep(b[2]) {
                out.push(crossing(*a, b, level));
            }
        }
    }
    cut(cell, |z| z >= lo, lo, spare);
    cut(spare, |z| z <= hi, hi, out);
}

/// Heights of the contour lines inside `[lo, hi]`, with their labels.
pub fn levels(o: &SurfaceOptions, [lo, hi]: [f64; 2]) -> Vec<(f64, String)> {
    let mut out: Vec<(f64, String)> = if o.levels.is_empty() {
        let (at, step) = ticks(lo, hi, o.level_count.clamp(1, 60) as usize);
        at.into_iter().map(|v| (v, tick_label(v, step))).collect()
    } else {
        o.levels.iter().map(|&v| (v, short(v))).collect()
    };
    let near = (hi - lo) * 1e-9;
    out.retain(|(v, _)| *v > lo + near && *v < hi - near);
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

/// `v` with as many decimals as it needs, up to six.
fn short(v: f64) -> String {
    let step = (0..6)
        .map(|d| 0.1f64.powi(d))
        .find(|s| ((v / s).round() * s - v).abs() <= v.abs() * 1e-9)
        .unwrap_or(1e-6);
    tick_label(v, step)
}

// ── drawing ─────────────────────────────────────────────────────────

/// The colours of the frame follow the theme; the others are the same everywhere.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Paint {
    Grid,
    Axis,
    Text,
    Rgb([u8; 3]),
}

/// A piece of the picture, in page units from the plot's top-left corner.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Fill {
        /// A convex shape.
        pts: Vec<[f64; 2]>,
        rgb: [u8; 3],
        edge: Option<[u8; 3]>,
    },
    Line {
        pts: Vec<[f64; 2]>,
        paint: Paint,
        width: f64,
    },
    Text(Label, Paint),
}

/// What is drawn of a surface or contour plot, back to front.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Picture {
    /// Cut off at the plot's area.
    pub inside: Vec<Item>,
    /// The colour scale beside it.
    pub scale: Vec<Item>,
}

/// Blue, azure, turquoise, green, mustard: lighter with every step, so it reads
/// in grey too, and each stands out on white and on the dark page.
const MAP: [[f64; 3]; 5] = [
    [59.0, 79.0, 168.0],
    [47.0, 127.0, 196.0],
    [31.0, 160.0, 143.0],
    [125.0, 182.0, 78.0],
    [226.0, 184.0, 54.0],
];

/// The colour at `t` (0 to 1) of the colour scale.
pub fn color(t: f64) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0) * (MAP.len() - 1) as f64;
    let k = (t as usize).min(MAP.len() - 2);
    let u = t - k as f64;
    std::array::from_fn(|c| (MAP[k][c] + (MAP[k + 1][c] - MAP[k][c]) * u).round() as u8)
}

fn shade(rgb: [u8; 3], by: f64) -> [u8; 3] {
    rgb.map(|c| (c as f64 * by).clamp(0.0, 255.0) as u8)
}

fn label(at: [f64; 2], align: Align, text: String) -> Label {
    Label {
        at,
        align,
        text,
        upright: false,
        title: false,
        trace: None,
    }
}

/// Room at the right of the area for the colour scale and its title.
pub(crate) fn scale_room(spec: &PlotSpec) -> f64 {
    match (spec.form.is_curve(), spec.surface.scale) {
        (false, true) => {
            let titled = spec.form == PlotForm::Contour && !spec.z_caption().is_empty();
            let titled = if titled {
                16.0 * spec.text_scale(true)
            } else {
                0.0
            };
            20.0 + 36.0 * spec.text_scale(false) + titled
        }
        _ => 10.0,
    }
}

/// The picture of a surface or contour plot whose frame is `frame`.
pub fn draw(spec: &PlotSpec, data: Option<&PlotData>, frame: &Frame) -> Picture {
    let mesh = data.and_then(|d| d.mesh.as_deref());
    let mut out = Picture::default();
    match spec.form {
        PlotForm::Curve => return out,
        PlotForm::Contour => {
            if let Some(m) = mesh {
                contour_items(spec, m, frame, &mut out.inside);
            }
        }
        PlotForm::Surface => surface_items(spec, data, mesh, frame, &mut out.inside),
    }
    if let Some(m) = mesh.filter(|_| spec.surface.scale) {
        scale_items(spec, m, frame, &mut out.scale);
    }
    out
}

/// How far up the colour scale the band above level number `k` − 1 is.
fn band_color(k: usize, bands: usize) -> [u8; 3] {
    color(k as f64 / (bands - 1).max(1) as f64)
}

fn contour_items(spec: &PlotSpec, mesh: &Mesh, frame: &Frame, out: &mut Vec<Item>) {
    let o = &spec.surface;
    let [lo, hi] = mesh.z_range;
    let lines = levels(o, mesh.z_range);
    let place = |p: [f64; 2]| frame.place(p, false);
    let bands = lines.len() + 1;
    let band_of = |z: f64| lines.partition_point(|(v, _)| *v <= z);
    if o.filled {
        // neighbours along x in one band become one piece
        let mut run: Option<(usize, Vec<P3>)> = None;
        let (mut spare, mut part) = (Vec::new(), Vec::new());
        let mut fill = |band: usize, cell: &[P3]| {
            if cell.len() > 2 {
                out.push(Item::Fill {
                    pts: cell.iter().map(|p| place([p[0], p[1]])).collect(),
                    rgb: band_color(band, bands),
                    edge: None,
                });
            }
        };
        for cell in &mesh.cells {
            let (a, b) = cell
                .iter()
                .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[2]), b.max(p[2])));
            let (from, to) = (band_of(a), band_of(b));
            if from == to && cell.len() == 4 {
                match &mut run {
                    Some((band, r)) if *band == from && r[1][..2] == cell[0][..2] => {
                        (r[1], r[2]) = (cell[1], cell[2]);
                    }
                    _ => {
                        if let Some((band, r)) = run.replace((from, cell.clone())) {
                            fill(band, &r);
                        }
                    }
                }
                continue;
            }
            if from == to {
                fill(from, cell);
                continue;
            }
            for t in triangles(cell) {
                let low = t[0][2].min(t[1][2]).min(t[2][2]);
                let high = t[0][2].max(t[1][2]).max(t[2][2]);
                let (from, to) = (band_of(low), band_of(high));
                if from == to {
                    fill(from, &t);
                    continue;
                }
                for band in from..=to {
                    let below = band.checked_sub(1).map_or(f64::MIN, |k| lines[k].0);
                    let above = lines.get(band).map_or(f64::MAX, |l| l.0);
                    between(&t, below, above, &mut spare, &mut part);
                    fill(band, &part);
                }
            }
        }
        if let Some((band, r)) = run {
            fill(band, &r);
        }
    }
    let [l, t, r, b] = frame.area;
    let size = spec.text_scale(false);
    let mut taken: Vec<[f64; 2]> = Vec::new();
    // the name of the function stands in the corner
    let name = spec.traces.first().filter(|_| spec.legend);
    let named = l + name.map_or(-1.0, |n| 12.0 + n.chars().count() as f64 * 6.0);
    let mut texts = Vec::new();
    for (k, (level, name)) in lines.iter().enumerate() {
        let line_color = if o.filled {
            shade(band_color(k, bands), 0.62)
        } else {
            color((level - lo) / (hi - lo))
        };
        for path in contour(mesh, *level) {
            let pts: Vec<[f64; 2]> = path.into_iter().map(place).collect();
            let half = name.chars().count() as f64 * 2.9 * size + 3.0;
            let spot = (o.labels)
                .then(|| {
                    let free = |p: &[f64; 2]| {
                        p[0] > l + half
                            && p[0] < r - half
                            && p[1] > t + 8.0 * size
                            && (p[0] - half > named || p[1] > t + 20.0 + 8.0 * size)
                            && p[1] < b - 8.0 * size
                            && (taken.iter()).all(|q| {
                                (p[0] - q[0]).abs() > 34.0 * size
                                    || (p[1] - q[1]).abs() > 15.0 * size
                            })
                    };
                    label_spot(&pts, 4.0 * half, free)
                })
                .flatten();
            let pieces = match spot {
                None => vec![pts],
                Some(p) => {
                    taken.push(p);
                    let paint = if o.filled {
                        let below = band_color(k, bands);
                        let light = below[0] as f64 * 0.3 + below[1] as f64 * 0.6;
                        Paint::Rgb(if light < 88.0 {
                            [245; 3]
                        } else {
                            shade(below, 0.3)
                        })
                    } else {
                        Paint::Text
                    };
                    texts.push(Item::Text(label(p, Align::Middle, name.clone()), paint));
                    without(&pts, p, half, 6.0)
                }
            };
            for pts in pieces.into_iter().filter(|p| p.len() > 1) {
                out.push(Item::Line {
                    pts,
                    paint: Paint::Rgb(line_color),
                    width: if o.filled { 0.8 } else { 1.5 },
                });
            }
        }
    }
    out.append(&mut texts);
}

/// A free place for the height on a line, the middle first; none on a line
/// shorter than `least`.
fn label_spot(pts: &[[f64; 2]], least: f64, free: impl Fn(&[f64; 2]) -> bool) -> Option<[f64; 2]> {
    // how far along the line each point is
    let mut so_far = Vec::with_capacity(pts.len());
    let mut length = 0.0;
    for (k, p) in pts.iter().enumerate() {
        if k > 0 {
            let q = pts[k - 1];
            length += ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt();
        }
        so_far.push(length);
    }
    if length < least || length == 0.0 {
        return None;
    }
    [0.5, 0.35, 0.65, 0.2, 0.8, 0.1, 0.9]
        .into_iter()
        .map(|t| {
            let at = length * t;
            let k = so_far.partition_point(|d| *d < at).clamp(1, pts.len() - 1);
            let step = so_far[k] - so_far[k - 1];
            let u = if step > 0.0 {
                (at - so_far[k - 1]) / step
            } else {
                0.0
            };
            [0, 1].map(|c| pts[k - 1][c] + (pts[k][c] - pts[k - 1][c]) * u)
        })
        .find(free)
}

/// The line without what is in the box around `at`.
fn without(pts: &[[f64; 2]], at: [f64; 2], half: f64, high: f64) -> Vec<Vec<[f64; 2]>> {
    let mut out = vec![Vec::new()];
    let mut add = |p: [f64; 2]| {
        if (p[0] - at[0]).abs() < half && (p[1] - at[1]).abs() < high {
            if out.last().is_some_and(|l| !l.is_empty()) {
                out.push(Vec::new());
            }
        } else if let Some(line) = out.last_mut() {
            line.push(p);
        }
    };
    for w in pts.windows(2) {
        add(w[0]);
        let d = ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt();
        let near = (w[0][0] - at[0]).abs() < half + d && (w[0][1] - at[1]).abs() < high + d;
        if near {
            let n = d.ceil().clamp(1.0, 500.0) as usize;
            for k in 1..n {
                let u = k as f64 / n as f64;
                add([0, 1].map(|c| w[0][c] + (w[1][c] - w[0][c]) * u));
            }
        }
    }
    if let Some(p) = pts.last() {
        add(*p);
    }
    out
}

/// Half the height of the box a surface stands in; its floor is 1 × 1.
const HALF_HEIGHT: f64 = 0.36;

/// The box seen from one side, without perspective.
struct Camera {
    right: P3,
    up: P3,
    /// Towards the eye.
    eye: P3,
    size: f64,
    middle: [f64; 2],
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Camera {
    fn new(o: &SurfaceOptions, [l, t, r, b]: [f64; 4]) -> Self {
        let (sa, ca) = o.turn.to_radians().sin_cos();
        let (se, ce) = o.tilt.to_radians().sin_cos();
        // the floor turns in a circle: the size does not change with it
        let round = std::f64::consts::SQRT_2;
        let (w, h) = ((r - l).max(20.0), (b - t).max(20.0));
        let high = round * se.abs() + 2.0 * HALF_HEIGHT * ce;
        Self {
            right: [-sa, ca, 0.0],
            up: [-se * ca, -se * sa, ce],
            eye: [ce * ca, ce * sa, se],
            size: (w / round).min(h / high) * o.zoom,
            middle: [(l + r) / 2.0, (t + b) / 2.0],
        }
    }

    /// Where a point of the box is drawn.
    fn place(&self, p: P3) -> [f64; 2] {
        [
            self.middle[0] + dot(p, self.right) * self.size,
            self.middle[1] - dot(p, self.up) * self.size,
        ]
    }
}

fn surface_items(
    spec: &PlotSpec,
    data: Option<&PlotData>,
    mesh: Option<&Mesh>,
    frame: &Frame,
    out: &mut Vec<Item>,
) {
    let o = &spec.surface;
    let [l, t, r, b] = frame.area;
    // sizes of the numbers and the titles, as multiples of the usual ones
    let (size, title) = (spec.text_scale(false), spec.text_scale(true));
    let large = size.max(1.0);
    // room for both beside the box, and from an axis to its title
    // width of a letter: other fonts can be wider than the usual one
    let letter = if spec.title_font.font.is_some() || spec.title_font.bold {
        7.4
    } else {
        6.3
    };
    let room = |usual: f64, out: f64| usual + out * (0.6 * (size - 1.0) + 0.4 * (title - 1.0));
    let camera = Camera::new(
        o,
        [
            l + room(42.0, 38.0),
            t + 8.0 * large,
            r - room(30.0, 27.0),
            b - room(34.0, 34.0),
        ],
    );
    // what was calculated, not a range changed since
    let ends = data.map_or(
        [
            [frame.axes.x.min, frame.axes.x.max],
            [frame.axes.y.min, frame.axes.y.max],
        ],
        |d| [d.x_range, d.y_range],
    );
    let ends = [ends[0], ends[1], mesh.map_or([-1.0, 1.0], |m| m.z_range)];
    let half = [0.5, 0.5, HALF_HEIGHT];
    let in_box = |p: P3| -> P3 {
        std::array::from_fn(|k| {
            let [a, b] = ends[k];
            ((p[k] - a) / (b - a) * 2.0 - 1.0) * half[k]
        })
    };
    // the walls behind the surface
    let near: P3 = std::array::from_fn(|k| {
        if camera.eye[k] >= 0.0 {
            half[k]
        } else {
            -half[k]
        }
    });
    let back = near.map(|v| -v);
    let line = |a: P3, b: P3, paint: Paint| Item::Line {
        pts: vec![camera.place(a), camera.place(b)],
        paint,
        width: 1.0,
    };
    // each axis: the corner of the box its numbers stand along, and away from the box
    let left_corner = {
        let (a, b) = ([near[0], back[1]], [back[0], near[1]]);
        let u = |c: [f64; 2]| camera.place([c[0], c[1], 0.0])[0];
        if u(a) <= u(b) { a } else { b }
    };
    let caption = |k: usize| {
        let [x, y, _] = spec.captions();
        match k {
            0 if x.is_empty() => "x".to_string(),
            1 if y.is_empty() => "y".to_string(),
            0 => x,
            1 => y,
            _ => spec.z_caption(),
        }
    };
    let mut grid = Vec::new();
    let mut frame_lines = Vec::new();
    let mut texts = Vec::new();
    for k in 0..3 {
        let base: P3 = match k {
            0 => [0.0, near[1], back[2]],
            1 => [near[0], 0.0, back[2]],
            _ => [left_corner[0], left_corner[1], 0.0],
        };
        let along = |v: f64| {
            let mut p = base;
            p[k] = v;
            p
        };
        let (p, q) = (camera.place(along(-half[k])), camera.place(along(half[k])));
        let long = (q[0] - p[0]).hypot(q[1] - p[1]);
        let (at, step) = ticks(
            ends[k][0],
            ends[k][1],
            (long / (30.0 * large)).clamp(2.0, 10.0) as usize,
        );
        // which way the numbers go: away from the middle of the box
        let away = {
            let (m, c) = (camera.place(along(0.0)), camera.place([0.0, 0.0, base[2]]));
            let d = match k {
                2 => [-1.0, 0.0],
                _ => [m[0] - c[0], (m[1] - c[1]).abs() + 0.12 * camera.size],
            };
            let n = d[0].hypot(d[1]).max(1e-9);
            [d[0] / n, d[1] / n]
        };
        let align = match away[0] {
            v if v < -0.35 => Align::End,
            v if v > 0.35 => Align::Start,
            _ => Align::Middle,
        };
        let seen = long > 24.0;
        for v in at {
            let mut q = [0.0; 3];
            q[k] = v;
            let v3 = in_box(q)[k];
            if spec.grid {
                // on the two walls this axis runs along
                for wall in (0..3).filter(|w| *w != k) {
                    let across = 3 - k - wall;
                    let (mut a, mut b) = (back, back);
                    (a[k], b[k]) = (v3, v3);
                    (a[across], b[across]) = (-half[across], half[across]);
                    grid.push(line(a, b, Paint::Grid));
                }
            }
            if seen {
                let p = camera.place(along(v3));
                let tick = [p[0] + away[0] * 3.0, p[1] + away[1] * 3.0];
                frame_lines.push(Item::Line {
                    pts: vec![p, tick],
                    paint: Paint::Axis,
                    width: 1.0,
                });
                let at = [p[0] + away[0] * 7.0, p[1] + away[1] * (4.0 + 7.0 * size)];
                texts.push(Item::Text(
                    label(at, align, tick_label(v, step)),
                    Paint::Text,
                ));
            }
        }
        if seen {
            frame_lines.push(line(along(-half[k]), along(half[k]), Paint::Axis));
            let text = caption(k);
            if !text.is_empty() {
                let m = camera.place(along(0.0));
                // inside the plot's edges, as far as its width can be known here
                let long = text.chars().count() as f64 * letter * title;
                let out = room(27.0, 27.0);
                let (before, after) = match align {
                    Align::Start => (0.0, long),
                    Align::Middle => (long / 2.0, long / 2.0),
                    Align::End => (long, 0.0),
                };
                let x = (m[0] + away[0] * out).min(r - after).max(l + before);
                let at = match k {
                    // a large one stays inside the plot's edge
                    2 if title > 1.0 => {
                        let half = spec.text_size(true) * 0.65;
                        [(m[0] - room(38.0, 38.0)).max(half), m[1]]
                    }
                    2 => [m[0] - room(38.0, 38.0), m[1]],
                    _ => [x, m[1] + away[1] * out],
                };
                texts.push(Item::Text(
                    Label {
                        upright: k == 2,
                        title: true,
                        align: if k == 2 { Align::Middle } else { align },
                        ..label(at, align, text)
                    },
                    Paint::Text,
                ));
            }
        }
        // the edges where the walls meet
        let mut a = back;
        let mut b = back;
        (a[k], b[k]) = (-half[k], half[k]);
        frame_lines.push(line(a, b, Paint::Axis));
    }
    out.append(&mut grid);
    out.append(&mut frame_lines);
    out.append(&mut texts);
    let Some(mesh) = mesh else { return };
    let [lo, hi] = mesh.z_range;
    if o.floor {
        for (level, _) in levels(o, mesh.z_range) {
            for path in contour(mesh, level) {
                let on_floor = |p: &[f64; 2]| {
                    let q = in_box([p[0], p[1], lo]);
                    camera.place([q[0], q[1], -HALF_HEIGHT])
                };
                out.push(Item::Line {
                    pts: path.iter().map(on_floor).collect(),
                    paint: Paint::Rgb(color((level - lo) / (hi - lo))),
                    width: 1.4,
                });
            }
        }
    }
    let light = [-0.35, -0.45, 0.82];
    let (mut spare, mut part) = (Vec::new(), Vec::new());
    let mut pieces: Vec<(f64, Item)> = Vec::with_capacity(mesh.cells.len());
    for cell in &mesh.cells {
        let shown: &[P3] = if cell.iter().all(|p| p[2] >= lo && p[2] <= hi) {
            cell
        } else {
            between(cell, lo, hi, &mut spare, &mut part);
            &part
        };
        if shown.len() < 3 {
            continue;
        }
        let pts: Vec<P3> = shown.iter().map(|p| in_box(*p)).collect();
        let n = pts.len() as f64;
        let depth = pts.iter().map(|p| dot(*p, camera.eye)).sum::<f64>() / n;
        let height = shown.iter().map(|p| p[2]).sum::<f64>() / n;
        let rgb = shade(
            color((height - lo) / (hi - lo)),
            0.74 + 0.32 * dot(normal(&pts), light).max(0.0),
        );
        let item = Item::Fill {
            pts: pts.iter().map(|p| camera.place(*p)).collect(),
            rgb,
            edge: o.mesh.then(|| shade(rgb, 0.7)),
        };
        pieces.push((depth, item));
    }
    pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.extend(pieces.into_iter().map(|p| p.1));
}

/// Upward and one long.
fn normal(pts: &[P3]) -> P3 {
    let mut n = [0.0; 3];
    for (k, a) in pts.iter().enumerate() {
        let b = pts[(k + 1) % pts.len()];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let long = dot(n, n).sqrt() * if n[2] < 0.0 { -1.0 } else { 1.0 };
    if long == 0.0 {
        return [0.0, 0.0, 1.0];
    }
    n.map(|v| v / long)
}

fn scale_items(spec: &PlotSpec, mesh: &Mesh, frame: &Frame, out: &mut Vec<Item>) {
    let o = &spec.surface;
    let [_, t, r, b] = frame.area;
    let size = spec.text_scale(false);
    let (left, right) = (r + 12.0, r + 22.0);
    // the whole height beside a contour plot, the middle beside a surface
    let (t, b) = match spec.form {
        PlotForm::Contour => (t, b),
        _ => (t + (b - t) * 0.12, b - (b - t) * 0.18),
    };
    let [lo, hi] = mesh.z_range;
    let y = |v: f64| b - (v - lo) / (hi - lo) * (b - t);
    let mut fill = |from: f64, to: f64, rgb| {
        out.push(Item::Fill {
            pts: vec![[left, to], [right, to], [right, from], [left, from]],
            rgb,
            edge: None,
        })
    };
    let lines = levels(o, mesh.z_range);
    let banded = spec.form == PlotForm::Contour && o.filled;
    if banded {
        for k in 0..=lines.len() {
            let from = k.checked_sub(1).map_or(lo, |k| lines[k].0);
            let to = lines.get(k).map_or(hi, |l| l.0);
            fill(y(from), y(to), band_color(k, lines.len() + 1));
        }
    } else {
        for k in 0..48 {
            let at = |k: usize| b - (b - t) * k as f64 / 48.0;
            fill(at(k), at(k + 1), color((k as f64 + 0.5) / 48.0));
        }
    }
    let marks = if spec.form == PlotForm::Contour {
        lines
    } else {
        let (at, step) = ticks(lo, hi, ((b - t) / (34.0 * size.max(1.0))).max(2.0) as usize);
        at.into_iter().map(|v| (v, tick_label(v, step))).collect()
    };
    let mut last = f64::INFINITY;
    for (v, name) in marks {
        let at = y(v);
        if last - at < 11.5 * size {
            continue; // no room for this number
        }
        last = at;
        out.push(Item::Line {
            pts: vec![[right, at], [right + 3.0, at]],
            paint: Paint::Axis,
            width: 1.0,
        });
        out.push(Item::Text(
            label([right + 5.0, at], Align::Start, name),
            Paint::Text,
        ));
    }
    let title = spec.z_caption();
    // past the numbers
    let side = r + 19.0 + 36.0 * size + 8.0 * spec.text_scale(true);
    if spec.form == PlotForm::Contour && !title.is_empty() {
        out.push(Item::Text(
            Label {
                upright: true,
                title: true,
                ..label([side, (t + b) / 2.0], Align::Middle, title)
            },
            Paint::Text,
        ));
    }
}

/// `items` as SVG elements.
pub(crate) fn svg(spec: &PlotSpec, items: &[Item], s: &mut String) {
    let list = |pts: &[[f64; 2]]| -> String {
        let pts: Vec<String> = (pts.iter())
            .map(|p| format!("{:.1},{:.1}", p[0], p[1]))
            .collect();
        pts.join(" ")
    };
    let hex = |c: [u8; 3]| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
    let paint = |p: &Paint| match p {
        Paint::Grid => "#e5e7eb".to_string(),
        Paint::Axis => "#888".to_string(),
        Paint::Text => "#444".to_string(),
        Paint::Rgb(c) => hex(*c),
    };
    for item in items {
        let _ = match item {
            // its own colour on the edge closes the hairline to its neighbour
            Item::Fill { pts, rgb, edge } => writeln!(
                s,
                r#"<polygon points="{}" fill="{}" stroke="{}" stroke-width="0.5" stroke-linejoin="round"/>"#,
                list(pts),
                hex(*rgb),
                hex(edge.unwrap_or(*rgb))
            ),
            Item::Line {
                pts,
                paint: p,
                width,
            } => writeln!(
                s,
                r#"<polyline points="{}" fill="none" stroke="{}" stroke-width="{width}" stroke-linejoin="round"/>"#,
                list(pts),
                paint(p)
            ),
            Item::Text(l, p) => {
                crate::plot::svg_label(s, spec, l, &paint(p));
                Ok(())
            }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_statement;
    use crate::plot::{self, to_svg};

    fn spec(form: PlotForm, trace: &str, r: f64) -> PlotSpec {
        PlotSpec {
            form,
            y_min: Some(-r),
            y_max: Some(r),
            ..PlotSpec::new(&[trace], -r, r)
        }
    }

    fn mesh(s: &PlotSpec) -> Arc<Mesh> {
        let d = plot::compute(&Env::new(), s);
        assert_eq!(d.traces[0].error, None);
        d.mesh.unwrap()
    }

    fn all(lines: &[Vec<[f64; 2]>]) -> impl Iterator<Item = &[f64; 2]> {
        lines.iter().flatten()
    }

    #[test]
    fn plane() {
        let m = mesh(&spec(PlotForm::Contour, "2*x + 3*y + 1", 2.0));
        assert_eq!(m.cells.len(), 3600);
        assert!((m.z_range[0] + 9.0).abs() < 1e-12 && (m.z_range[1] - 11.0).abs() < 1e-12);
        for p in m.cells.iter().flatten() {
            assert!((p[2] - (2.0 * p[0] + 3.0 * p[1] + 1.0)).abs() < 1e-12);
        }
        // one straight line through the whole square
        let c = contour(&m, 0.5);
        assert_eq!(c.len(), 1);
        assert!(all(&c).all(|p| (2.0 * p[0] + 3.0 * p[1] + 0.5).abs() < 1e-9));
        let length: f64 = (c[0].windows(2))
            .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
            .sum();
        // from x = −2 to x = 2, falling 2 in 3
        assert!((length - 4.0 * 13f64.sqrt() / 3.0).abs() < 1e-9, "{length}");
    }

    #[test]
    fn saddle() {
        let m = mesh(&spec(PlotForm::Contour, "x*y", 3.0));
        assert_eq!(m.z_range, [-9.0, 9.0]);
        // two branches of the hyperbola
        for level in [2.05, -2.05] {
            let c = contour(&m, level);
            assert_eq!(c.len(), 2, "{level}");
            assert!(all(&c).all(|p| (p[0] * p[1] - level).abs() < 0.003));
        }
    }

    #[test]
    fn dome() {
        // a half ball: its edge is a circle, not steps
        let m = mesh(&spec(PlotForm::Surface, "sqrt(4 - x^2 - y^2)", 3.0));
        let far = (m.cells.iter().flatten()).map(|p| p[0].hypot(p[1]));
        let far = far.fold(0.0, f64::max);
        assert!((far - 2.0).abs() < 1e-5, "{far}");
        assert!((m.z_range[1] - 2.0).abs() < 1e-12);
        let c = contour(&m, 1.0);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].first(), c[0].last(), "closed");
        assert!(all(&c).all(|p| (p[0].hypot(p[1]) - 3f64.sqrt()).abs() < 0.01));
    }

    #[test]
    fn gaps_at_jumps_and_poles() {
        let m = mesh(&spec(PlotForm::Surface, "if(x < 0.03, 0, 5) + y", 1.0));
        assert!(m.cells.iter().all(|c| {
            let (a, b) = (c.iter().map(|p| p[0]))
                .fold((9.0, -9.0), |(a, b), x| (f64::min(a, x), f64::max(b, x)));
            a >= 0.03 || b < 0.03
        }));
        // steep, but no jump
        let steep = mesh(&spec(PlotForm::Surface, "atan(20*x)", 1.0));
        assert_eq!(steep.cells.len(), 1600);
        // a narrow top is not cut off
        let peak = mesh(&spec(PlotForm::Surface, "exp(-9*(x^2 + y^2))", 4.0));
        assert_eq!(peak.z_range[1], 1.0);
        let pole = mesh(&spec(PlotForm::Surface, "1/x", 1.0));
        assert!(pole.z_range[1] < 50.0, "{:?}", pole.z_range);
    }

    #[test]
    fn functions_units_and_matrices() {
        let mut env = Env::new();
        for line in [
            "h(a, b) := a*b",
            "M := [1, 2, 3; 4, 5, 6] mm",
            "v := [1; 2]",
        ] {
            env.exec(&parse_statement(line).unwrap().unwrap()).unwrap();
        }
        let mut s = spec(PlotForm::Surface, "h", 2.0);
        (s.x_unit, s.y_unit) = ("m".into(), "m".into());
        s.surface.z_unit = "mm^2".into();
        let m = plot::compute(&env, &s).mesh.unwrap();
        assert!((m.z_range[1] - 4e6).abs() < 1e-3);
        s.surface.z_unit = "kN".into();
        let e = plot::compute(&env, &s).traces[0].error.clone().unwrap();
        assert!(
            e.contains("units do not match") && e.contains("z-axis"),
            "{e}"
        );
        // heights over the ranges: columns along x, rows along y
        let mut s = spec(PlotForm::Contour, "M", 2.0);
        s.surface.z_unit = "mm".into();
        let m = plot::compute(&env, &s).mesh.unwrap();
        assert!(m.matrix && m.cells.len() == 2);
        assert_eq!(m.cells[1][1], [2.0, -2.0, 3.0]);
        assert_eq!(m.cells[1][2], [2.0, 2.0, 6.0]);
        let e = plot::compute(&env, &spec(PlotForm::Surface, "v", 1.0));
        assert!(e.traces[0].error.as_ref().unwrap().contains("2 columns"));
        // one function only, and what is wrong is said
        let mut s = spec(PlotForm::Surface, "x*nope", 1.0);
        s.traces.push("y".into());
        let d = plot::compute(&env, &s);
        assert!(d.traces.iter().all(|t| t.error.is_some()) && d.mesh.is_none());
        assert!(to_svg(&s, &d).contains("one function"));
    }

    #[test]
    fn levels_are_round_or_given() {
        let mut o = SurfaceOptions::default();
        let names = |o: &SurfaceOptions| -> Vec<String> {
            levels(o, [0.0, 10.0]).into_iter().map(|l| l.1).collect()
        };
        assert_eq!(names(&o), ["1", "2", "3", "4", "5", "6", "7", "8", "9"]);
        o.levels = vec![7.25, 2.0, 10.0, 12.0];
        assert_eq!(names(&o), ["2", "7.25"]);
    }

    #[test]
    fn bands_cover_the_area_once() {
        let s = spec(PlotForm::Contour, "sin(x)*cos(y)", 3.0);
        let d = plot::compute(&Env::new(), &s);
        let f = Frame::new(&s, Some(&d), 360.0, 240.0);
        let [l, t, r, b] = f.area;
        let area = |pts: &Vec<[f64; 2]>| {
            let n = pts.len();
            let twice = (0..n).map(|k| {
                let (a, b) = (pts[k], pts[(k + 1) % n]);
                a[0] * b[1] - b[0] * a[1]
            });
            (twice.sum::<f64>() / 2.0).abs()
        };
        let filled: f64 = (draw(&s, Some(&d), &f).inside.iter())
            .map(|i| match i {
                Item::Fill { pts, .. } => area(pts),
                _ => 0.0,
            })
            .sum();
        assert!(
            (filled / ((r - l) * (b - t)) - 1.0).abs() < 1e-6,
            "{filled}"
        );
    }

    #[test]
    fn turning_only_draws_again() {
        let mut s = spec(PlotForm::Surface, "x^2 + y^2", 1.0);
        let d = plot::compute(&Env::new(), &s);
        let first = to_svg(&s, &d);
        assert!(first.matches("<polygon").count() > 1600);
        s.surface.turn_by(40.0, 500.0);
        assert_eq!((s.surface.turn, s.surface.tilt), (-80.0, 90.0));
        assert_ne!(first, to_svg(&s, &d));
        // the same data still fits
        assert_eq!(plot::compute(&Env::new(), &s), d);
        // from above, x runs to the right and y upwards
        s.surface.turn = -90.0;
        let c = Camera::new(&s.surface, [0.0, 0.0, 200.0, 200.0]);
        let (a, b) = (c.place([0.0; 3]), c.place([0.5, 0.5, 0.0]));
        assert!(b[0] > a[0] + 50.0 && b[1] < a[1] - 50.0);
    }

    #[test]
    #[ignore = "a measurement: run it with --release"]
    fn how_long_a_picture_takes() {
        for form in [PlotForm::Surface, PlotForm::Contour] {
            let s = spec(form, "sin(x)*cos(y)", 5.0);
            let now = std::time::Instant::now();
            let d = plot::compute(&Env::new(), &s);
            let calculated = now.elapsed();
            let f = Frame::new(&s, Some(&d), 360.0, 280.0);
            let now = std::time::Instant::now();
            for _ in 0..100 {
                std::hint::black_box(draw(&s, Some(&d), &f));
            }
            println!(
                "{form:?}: {calculated:?}, drawn in {:?}",
                now.elapsed() / 100
            );
        }
    }

    #[test]
    fn curve_plots_are_saved_as_before() {
        let json = serde_json::to_string(&PlotSpec::new(&["x"], 0.0, 1.0)).unwrap();
        assert!(
            !json.contains("form") && !json.contains("surface"),
            "{json}"
        );
        let mut s = spec(PlotForm::Contour, "x*y", 1.0);
        s.surface.filled = false;
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains(r#""form":"contour""#));
        assert_eq!(serde_json::from_str::<PlotSpec>(&json).unwrap(), s);
        // only what was changed needs to be given
        let short =
            r#"{"traces":["x*y"],"x_min":0,"x_max":1,"form":"surface","surface":{"floor":true}}"#;
        let s: PlotSpec = serde_json::from_str(short).unwrap();
        assert!(s.surface.floor && s.surface.mesh && s.surface.tilt == 30.0);
    }
}
