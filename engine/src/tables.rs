//! Statistics and table look-up: `median`, `stdev`, `var`, `percentile`,
//! `count`, `linterp`, `cspline`, `linterp2`, `lookup`, `vlookup`.
//!
//! Tables are vectors (or matrices) with units: `vx` holds the keys in
//! ascending order and `vy` the values, so a code table with units
//! (`[0; 5; 10] m` against `[1.0; 0.8; 0.7]`) works as typed. Interpolation
//! never extrapolates: a value outside the table is an error, since a design
//! table read past its last row is a mistake more often than an intention.

use crate::units::{Dim, dim_mul};
use crate::value::{Matrix, Scalar, Value, unit_name};

type R<T> = Result<T, String>;

fn elements(v: &Value) -> Vec<Scalar> {
    match v {
        Value::Matrix(m) => m.data.clone(),
        Value::Scalar(s) => vec![*s],
    }
}

/// Real numbers with one shared unit.
fn reals(v: &Value, what: &str) -> R<(Vec<f64>, Dim)> {
    let xs = elements(v);
    if xs.iter().any(|x| !x.is_real()) {
        return Err(format!("{what} must hold real numbers, not complex ones"));
    }
    let dim = xs.first().map(|x| x.dim).unwrap_or_default();
    if xs.iter().any(|x| x.dim != dim) {
        return Err(format!("{what} must have one unit for all its elements"));
    }
    Ok((xs.iter().map(|x| x.re).collect(), dim))
}

fn real_scalar(v: &Value, what: &str) -> R<Scalar> {
    match v.scalar() {
        Some(s) if s.is_real() => Ok(s),
        Some(_) => Err(format!("{what} must be a real number")),
        None => Err(format!("{what} must be a number, not {}", v.describe())),
    }
}

fn text(x: f64, dim: Dim) -> String {
    let n = crate::format::format_number(x, &Default::default());
    if dim == crate::units::DIMENSIONLESS {
        n
    } else {
        format!("{n} {}", unit_name(&dim))
    }
}

/// `median`, `stdev`, `var`, `percentile`, `count`. `None`: wrong arguments.
pub fn statistic(name: &str, args: &[Value]) -> Option<R<Value>> {
    let one = |v: &Value| -> R<(Vec<f64>, Dim)> {
        let (xs, d) = reals(v, &format!("{name}: the values"))?;
        if xs.is_empty() {
            return Err(format!("{name} needs at least one value"));
        }
        Ok((xs, d))
    };
    let out = |x: f64, d: Dim| Value::Scalar(Scalar::new(x, 0.0, d));
    Some(match (name, args) {
        ("count", [v]) => Ok(Value::number(
            elements(v).iter().filter(|x| !x.re.is_nan()).count() as f64,
        )),
        ("median", [v]) => one(v).map(|(xs, d)| out(percentile(&xs, 50.0), d)),
        ("percentile", [v, p]) => (|| {
            let (xs, d) = one(v)?;
            let p = real_scalar(p, "percentile: p")?;
            if !p.is_dimensionless() || !(0.0..=100.0).contains(&p.re) {
                return Err("percentile: p must be a plain number from 0 to 100".into());
            }
            Ok(out(percentile(&xs, p.re), d))
        })(),
        ("stdev" | "var", [v]) => (|| {
            let (xs, d) = one(v)?;
            if xs.len() < 2 {
                return Err(format!("{name} needs at least two values"));
            }
            let n = xs.len() as f64;
            let mean = xs.iter().sum::<f64>() / n;
            let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0);
            Ok(if name == "var" {
                out(var, dim_mul(d, d))
            } else {
                out(var.sqrt(), d)
            })
        })(),
        _ => return None,
    })
}

/// Linear interpolation between order statistics (Excel's PERCENTILE.INC).
fn percentile(xs: &[f64], p: f64) -> f64 {
    let mut v = xs.to_vec();
    v.sort_by(f64::total_cmp);
    let pos = p / 100.0 * (v.len() - 1) as f64;
    let (lo, hi) = (pos.floor() as usize, pos.ceil() as usize);
    v[lo] + (v[hi] - v[lo]) * (pos - lo as f64)
}

/// A table: keys in ascending order and values of the same count.
struct Table {
    xs: Vec<f64>,
    xdim: Dim,
    ys: Vec<f64>,
    ydim: Dim,
}

impl Table {
    fn new(name: &str, vx: &Value, vy: &Value) -> R<Self> {
        let (xs, xdim) = reals(vx, &format!("{name}: vx"))?;
        let (ys, ydim) = reals(vy, &format!("{name}: vy"))?;
        if xs.len() != ys.len() {
            return Err(format!(
                "{name}: vx and vy need the same number of values ({} and {})",
                xs.len(),
                ys.len()
            ));
        }
        if xs.len() < 2 {
            return Err(format!("{name}: a table needs at least two rows"));
        }
        ascending(name, "vx", &xs)?;
        Ok(Self { xs, xdim, ys, ydim })
    }

    /// Index k of the interval [xs[k], xs[k+1]] holding x, checking units and range.
    fn interval(&self, name: &str, x: Scalar) -> R<usize> {
        check_key(name, x, self.xdim, &self.xs)?;
        Ok(segment(&self.xs, x.re))
    }
}

fn ascending(name: &str, what: &str, xs: &[f64]) -> R<()> {
    if xs.windows(2).any(|w| w[1] <= w[0]) {
        return Err(format!(
            "{name}: {what} must be in ascending order, without repeats"
        ));
    }
    Ok(())
}

fn check_key(name: &str, x: Scalar, dim: Dim, xs: &[f64]) -> R<()> {
    if !x.is_real() {
        return Err(format!("{name}: x must be a real number"));
    }
    if x.dim != dim {
        return Err(format!(
            "{name}: units do not match: x is in {} but the table in {}",
            unit_name(&x.dim),
            unit_name(&dim)
        ));
    }
    let (lo, hi) = (xs[0], xs[xs.len() - 1]);
    let tol = 1e-12 * lo.abs().max(hi.abs()).max(f64::MIN_POSITIVE);
    if x.re < lo - tol || x.re > hi + tol {
        return Err(format!(
            "{name}: {} is outside the table ({} to {})",
            text(x.re, dim),
            text(lo, dim),
            text(hi, dim)
        ));
    }
    Ok(())
}

/// k such that xs[k] ≤ x ≤ xs[k+1] (x inside the table).
fn segment(xs: &[f64], x: f64) -> usize {
    let k = xs.partition_point(|v| *v <= x);
    k.saturating_sub(1).min(xs.len() - 2)
}

/// Second derivatives of the natural cubic spline through (xs, ys).
fn spline_m(xs: &[f64], ys: &[f64]) -> Vec<f64> {
    let n = xs.len();
    let mut m = vec![0.0; n];
    if n < 3 {
        return m;
    }
    // tridiagonal system for m[1..n-1], m[0] = m[n-1] = 0 (Thomas algorithm)
    let mut c = vec![0.0; n];
    let mut d = vec![0.0; n];
    for i in 1..n - 1 {
        let h0 = xs[i] - xs[i - 1];
        let h1 = xs[i + 1] - xs[i];
        let a = h0;
        let b = 2.0 * (h0 + h1);
        let cc = h1;
        let r = 6.0 * ((ys[i + 1] - ys[i]) / h1 - (ys[i] - ys[i - 1]) / h0);
        let denom = b - a * c[i - 1];
        c[i] = cc / denom;
        d[i] = (r - a * d[i - 1]) / denom;
    }
    for i in (1..n - 1).rev() {
        m[i] = d[i] - c[i] * m[i + 1];
    }
    m
}

/// Apply `f` to x, or to each element of a vector/matrix x.
fn each(x: &Value, mut f: impl FnMut(Scalar) -> R<Scalar>) -> R<Value> {
    match x {
        Value::Scalar(s) => f(*s).map(Value::Scalar),
        Value::Matrix(m) => {
            let data = m.data.iter().map(|s| f(*s)).collect::<R<Vec<_>>>()?;
            Ok(Value::Matrix(Matrix::new(m.rows, m.cols, data)))
        }
    }
}

/// `linterp`, `cspline`, `linterp2`, `lookup`, `vlookup`. `None`: wrong arguments.
pub fn table_fn(name: &str, args: &[Value]) -> Option<R<Value>> {
    Some(match (name, args) {
        ("linterp", [vx, vy, x]) => Table::new(name, vx, vy).and_then(|t| {
            each(x, |x| {
                let k = t.interval(name, x)?;
                let f = (x.re - t.xs[k]) / (t.xs[k + 1] - t.xs[k]);
                Ok(Scalar::new(
                    t.ys[k] + f * (t.ys[k + 1] - t.ys[k]),
                    0.0,
                    t.ydim,
                ))
            })
        }),
        ("cspline", [vx, vy, x]) => Table::new(name, vx, vy).and_then(|t| {
            let m = spline_m(&t.xs, &t.ys);
            each(x, |x| {
                let k = t.interval(name, x)?;
                let h = t.xs[k + 1] - t.xs[k];
                let a = (t.xs[k + 1] - x.re) / h;
                let b = (x.re - t.xs[k]) / h;
                let y = a * t.ys[k]
                    + b * t.ys[k + 1]
                    + ((a.powi(3) - a) * m[k] + (b.powi(3) - b) * m[k + 1]) * h * h / 6.0;
                Ok(Scalar::new(y, 0.0, t.ydim))
            })
        }),
        ("linterp2", [vx, vy, mz, x, y]) => (|| {
            let (xs, xdim) = reals(vx, "linterp2: vx")?;
            let (ys, ydim) = reals(vy, "linterp2: vy")?;
            let Value::Matrix(m) = mz else {
                return Err("linterp2: M must be a matrix".into());
            };
            let (zs, zdim) = reals(mz, "linterp2: M")?;
            if m.rows != xs.len() || m.cols != ys.len() {
                return Err(format!(
                    "linterp2: M must have a row per vx value and a column per vy value ({}×{}, but M is {}×{})",
                    xs.len(),
                    ys.len(),
                    m.rows,
                    m.cols
                ));
            }
            if xs.len() < 2 || ys.len() < 2 {
                return Err("linterp2: the table needs at least two rows and two columns".into());
            }
            ascending(name, "vx", &xs)?;
            ascending(name, "vy", &ys)?;
            let x = real_scalar(x, "linterp2: x")?;
            let y = real_scalar(y, "linterp2: y")?;
            check_key(name, x, xdim, &xs)?;
            check_key(name, y, ydim, &ys)?;
            let (i, j) = (segment(&xs, x.re), segment(&ys, y.re));
            let fx = (x.re - xs[i]) / (xs[i + 1] - xs[i]);
            let fy = (y.re - ys[j]) / (ys[j + 1] - ys[j]);
            let z = |r: usize, c: usize| zs[r * m.cols + c];
            let v = z(i, j) * (1.0 - fx) * (1.0 - fy)
                + z(i + 1, j) * fx * (1.0 - fy)
                + z(i, j + 1) * (1.0 - fx) * fy
                + z(i + 1, j + 1) * fx * fy;
            Ok(Value::Scalar(Scalar::new(v, 0.0, zdim)))
        })(),
        ("lookup", [x, vx, vy]) => (|| {
            let (xs, xdim) = reals(vx, "lookup: vx")?;
            let ys = elements(vy);
            if xs.len() != ys.len() || xs.is_empty() {
                return Err(format!(
                    "lookup: vx and vy need the same number of values ({} and {})",
                    xs.len(),
                    ys.len()
                ));
            }
            ascending(name, "vx", &xs)?;
            each(x, |x| Ok(ys[band(name, x, xdim, &xs)?]))
        })(),
        ("vlookup", [x, mt, j]) => (|| {
            let Value::Matrix(m) = mt else {
                return Err("vlookup: M must be a matrix".into());
            };
            let j = match j.quantity() {
                Some(q) if q.is_dimensionless() && q.value >= 1.0 && q.value.fract() == 0.0 => {
                    q.value as usize
                }
                _ => return Err("vlookup: j must be a column number from 1".into()),
            };
            if j > m.cols {
                return Err(format!(
                    "vlookup: column {j} does not exist (M has {} columns)",
                    m.cols
                ));
            }
            let keys = Value::Matrix(Matrix::column((0..m.rows).map(|r| m.get(r, 0)).collect()));
            let (xs, xdim) = reals(&keys, "vlookup: the first column")?;
            ascending(name, "the first column", &xs)?;
            each(x, |x| Ok(m.get(band(name, x, xdim, &xs)?, j - 1)))
        })(),
        _ => return None,
    })
}

/// Row of the last key ≤ x.
fn band(name: &str, x: Scalar, dim: Dim, xs: &[f64]) -> R<usize> {
    if !x.is_real() {
        return Err(format!("{name}: x must be a real number"));
    }
    if x.dim != dim {
        return Err(format!(
            "{name}: units do not match: x is in {} but the table in {}",
            unit_name(&x.dim),
            unit_name(&dim)
        ));
    }
    let tol = 1e-12 * x.re.abs().max(1e-300);
    let k = xs.partition_point(|v| *v <= x.re + tol);
    if k == 0 {
        return Err(format!(
            "{name}: {} is below the first row of the table ({})",
            text(x.re, dim),
            text(xs[0], dim)
        ));
    }
    Ok(k - 1)
}

#[cfg(test)]
mod tests {
    use crate::worksheet::Worksheet;

    fn show(src: &str) -> String {
        let r = Worksheet::from_script(src).recalculate();
        let last = r.last().unwrap();
        if let Some(e) = &last.error {
            return format!("error: {}", e.message);
        }
        match &last.unit {
            Some(u) => format!("{} {u}", last.display.clone().unwrap_or_default()),
            None => last.display.clone().unwrap_or_default(),
        }
    }

    #[test]
    fn statistics() {
        assert_eq!(show("v := [2; 4; 4; 4; 5; 5; 7; 9]\nmedian(v) ="), "4.5");
        assert_eq!(show("v := [2; 4; 4; 4; 5; 5; 7; 9]\nvar(v) ="), "4.571429");
        assert_eq!(show("stdev([1; 2; 3; 4] m) ="), "1.290994 m");
        assert_eq!(show("var([1; 3] m) ="), "2 m^2");
        assert_eq!(show("percentile([1; 2; 3; 4; 5], 25) ="), "2");
        assert_eq!(show("percentile([10; 20], 90) ="), "19");
        assert_eq!(show("count([1; NaN; 3]) ="), "2");
        assert_eq!(show("mean([1; 2] kN) ="), "1500 N");
        assert!(show("stdev([1]) =").contains("two values"));
        assert!(show("percentile([1; 2], 120) =").contains("0 to 100"));
        assert!(show("median([1 m; 2 s]) =").contains("one unit"));
        // a worksheet's own names still win
        assert_eq!(show("var := 3\nvar + 1 ="), "4");
        assert_eq!(show("count(x) := 2*x\ncount(5) ="), "10");
    }

    #[test]
    fn interpolation() {
        let t = "vx := [0; 10; 20] m\nvy := [1; 0.8; 0.7]\n";
        assert_eq!(show(&format!("{t}linterp(vx, vy, 5 m) =")), "0.9");
        assert_eq!(show(&format!("{t}linterp(vx, vy, 20 m) =")), "0.7");
        assert_eq!(
            show(&format!("{t}linterp(vx, vy, [5; 15] m) =")),
            "[0.9; 0.75]"
        );
        assert!(show(&format!("{t}linterp(vx, vy, 25 m) =")).contains("outside the table"));
        assert!(show(&format!("{t}linterp(vx, vy, 5) =")).contains("units do not match"));
        assert!(show("linterp([0; 0], [1; 2], 0) =").contains("ascending"));
        // a spline through points of a parabola is close to it, and exact at the points
        let p = "xs := [0; 1; 2; 3; 4]\nys := [0; 1; 4; 9; 16]\n";
        assert_eq!(show(&format!("{p}cspline(xs, ys, 2) =")), "4");
        let mid: f64 = show(&format!("{p}cspline(xs, ys, 2.5) =")).parse().unwrap();
        assert!((mid - 6.25).abs() < 0.1, "{mid}");
        assert_eq!(
            show("cspline([0; 1] s, [0; 2] m, 0.5 s) ="),
            "1 m",
            "two points: a straight line"
        );
    }

    #[test]
    fn two_way_table() {
        let t = "a := [1; 2]\nb := [10; 20] m\nM := [1, 2; 3, 4] kN\n";
        assert_eq!(
            show(&format!("{t}linterp2(a, b, M, 1.5, 15 m) =")),
            "2500 N"
        );
        assert_eq!(show(&format!("{t}linterp2(a, b, M, 2, 10 m) =")), "3000 N");
        assert!(show(&format!("{t}linterp2(a, b, M, 3, 10 m) =")).contains("outside"));
    }

    #[test]
    fn band_lookup() {
        let t = "h := [0; 100; 200] mm\nk := [1.0; 0.9; 0.85]\n";
        assert_eq!(show(&format!("{t}lookup(150 mm, h, k) =")), "0.9");
        assert_eq!(show(&format!("{t}lookup(100 mm, h, k) =")), "0.9");
        assert_eq!(show(&format!("{t}lookup(500 mm, h, k) =")), "0.85");
        assert!(show(&format!("{t}lookup(-1 mm, h, k) =")).contains("below the first row"));
        let m = "T := [0, 1, 10; 5, 2, 20; 10, 3, 30]\n";
        assert_eq!(show(&format!("{m}vlookup(7, T, 3) =")), "20");
        assert!(show(&format!("{m}vlookup(7, T, 4) =")).contains("does not exist"));
    }
}
