//! Runtime values.
//!
//! A [`Scalar`] is a complex number with a unit (real numbers have `im == 0`);
//! a [`Matrix`] is a grid of scalars (vectors are one-column matrices). Values
//! are stored in SI units.

// add/sub/div/pow return Result (unit and size checks), so they are plain methods,
// not the std::ops traits; neg and mul keep the same names for symmetry.
#![allow(clippy::should_implement_trait)]

use crate::format::{FormatOptions, format_number};
use crate::units::{DIMENSIONLESS, Dim, Quantity, dim_div, dim_mul, dim_pow, dim_text};
use std::fmt;

/// Largest matrix the engine will build (elements).
pub const MAX_ELEMENTS: usize = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scalar {
    pub re: f64,
    pub im: f64,
    pub dim: Dim,
}

/// Human text for a unit, for error messages.
pub fn unit_name(dim: &Dim) -> String {
    if *dim == DIMENSIONLESS {
        "a plain number (no unit)".into()
    } else {
        dim_text(dim)
    }
}

fn mismatch(a: &Dim, b: &Dim) -> String {
    format!("units do not match: {} and {}", unit_name(a), unit_name(b))
}

impl Scalar {
    pub const fn new(re: f64, im: f64, dim: Dim) -> Self {
        Self { re, im, dim }
    }

    pub const fn number(re: f64) -> Self {
        Self::new(re, 0.0, DIMENSIONLESS)
    }

    pub const fn complex(re: f64, im: f64) -> Self {
        Self::new(re, im, DIMENSIONLESS)
    }

    pub fn is_real(&self) -> bool {
        self.im == 0.0
    }

    pub fn is_dimensionless(&self) -> bool {
        self.dim == DIMENSIONLESS
    }

    pub fn is_finite(&self) -> bool {
        self.re.is_finite() && self.im.is_finite()
    }

    /// The real quantity, if there is no imaginary part.
    pub fn quantity(&self) -> Option<Quantity> {
        self.is_real().then_some(Quantity {
            value: self.re,
            dim: self.dim,
        })
    }

    pub fn abs(&self) -> f64 {
        self.re.hypot(self.im)
    }

    pub fn arg(&self) -> f64 {
        // + 0.0 turns -0.0 into 0.0, so arg(-1) is π, not -π
        (self.im + 0.0).atan2(self.re)
    }

    pub fn neg(self) -> Self {
        Self::new(0.0 - self.re, 0.0 - self.im, self.dim)
    }

    pub fn conj(self) -> Self {
        Self::new(self.re, 0.0 - self.im, self.dim)
    }

    pub fn is_zero(&self) -> bool {
        self.re == 0.0 && self.im == 0.0
    }

    /// Drop rounding noise like `1e-17 + 1i` → `1i`.
    pub fn cleaned(mut self) -> Self {
        let m = self.abs();
        if self.im.abs() <= 1e-14 * m {
            self.im = 0.0;
        }
        if self.re.abs() <= 1e-14 * m {
            self.re = 0.0;
        }
        self
    }

    pub fn add(self, o: Self) -> Result<Self, String> {
        if self.dim != o.dim {
            return Err(mismatch(&self.dim, &o.dim));
        }
        Ok(Self::new(self.re + o.re, self.im + o.im, self.dim))
    }

    pub fn sub(self, o: Self) -> Result<Self, String> {
        self.add(o.neg())
    }

    pub fn mul(self, o: Self) -> Self {
        Self::new(
            self.re * o.re - self.im * o.im,
            self.re * o.im + self.im * o.re,
            dim_mul(self.dim, o.dim),
        )
    }

    pub fn div(self, o: Self) -> Result<Self, String> {
        if o.is_zero() {
            return Err("division by zero".into());
        }
        let dim = dim_div(self.dim, o.dim);
        if o.is_real() {
            return Ok(Self::new(self.re / o.re, self.im / o.re, dim));
        }
        let d = o.re * o.re + o.im * o.im;
        Ok(Self::new(
            (self.re * o.re + self.im * o.im) / d,
            (self.im * o.re - self.re * o.im) / d,
            dim,
        ))
    }

    /// `e^z` (unit-free).
    pub fn exp(self) -> Self {
        let r = self.re.exp();
        Self::complex(r * self.im.cos(), r * self.im.sin()).cleaned()
    }

    /// Principal natural log (unit-free); `ln(-1) = πi`.
    pub fn ln(self) -> Result<Self, String> {
        if self.is_zero() {
            return Err("ln: argument must not be zero".into());
        }
        Ok(Self::complex(self.abs().ln(), self.arg()))
    }

    /// Principal square root; `sqrt(-4) = 2i`, units are halved (`m^2` → `m`).
    pub fn sqrt(self) -> Result<Self, String> {
        let dim = dim_pow(self.dim, 0.5).ok_or("sqrt: the unit cannot be square-rooted")?;
        if self.is_real() && self.re >= 0.0 {
            return Ok(Self::new(self.re.sqrt(), 0.0, dim));
        }
        if self.is_real() {
            return Ok(Self::new(0.0, (-self.re).sqrt(), dim));
        }
        let m = self.abs();
        let re = ((m + self.re) / 2.0).sqrt();
        let im = ((m - self.re) / 2.0).sqrt().copysign(self.im);
        Ok(Self::new(re, im, dim))
    }

    /// `self^p`. A negative base with a fractional power gives a complex result.
    pub fn pow(self, p: Self) -> Result<Self, String> {
        if !p.is_dimensionless() {
            return Err("an exponent must not have a unit".into());
        }
        let dim = if self.dim == DIMENSIONLESS {
            DIMENSIONLESS
        } else if !p.is_real() {
            return Err("a value with a unit cannot have a complex exponent".into());
        } else {
            dim_pow(self.dim, p.re).ok_or_else(|| {
                format!("cannot raise {} to the power {}", dim_text(&self.dim), p.re)
            })?
        };
        if self.is_zero() {
            if p.re < 0.0 {
                return Err("division by zero (0 to a negative power)".into());
            }
            return Ok(Self::new(if p.is_zero() { 1.0 } else { 0.0 }, 0.0, dim));
        }
        if p.is_real() && self.is_real() && (self.re > 0.0 || p.re.fract() == 0.0) {
            return Ok(Self::new(self.re.powf(p.re), 0.0, dim));
        }
        if p.is_real() && p.re.fract() == 0.0 && p.re.abs() <= 64.0 {
            // exact repeated multiplication for small integer powers of complex numbers
            let mut acc = Self::number(1.0);
            for _ in 0..(p.re.abs() as u32) {
                acc = acc.mul(Self::complex(self.re, self.im));
            }
            if p.re < 0.0 {
                acc = Self::number(1.0).div(acc)?;
            }
            return Ok(Self::new(acc.re, acc.im, dim));
        }
        let base = Self::complex(self.re, self.im);
        let z = p.mul(base.ln()?).exp();
        Ok(Self::new(z.re, z.im, dim).cleaned())
    }

    /// Number part only (in SI units, or divided by `factor`): `3`, `2i`, `3 + 4i`.
    pub fn format_number(&self, factor: f64, opts: &FormatOptions) -> String {
        let (re, im) = (self.re / factor, self.im / factor);
        if im == 0.0 {
            return format_number(re, opts);
        }
        let im_text = |v: f64| {
            let s = format_number(v, opts);
            if s == "1" {
                "i".to_string()
            } else {
                format!("{s}i")
            }
        };
        if re == 0.0 {
            return if im < 0.0 {
                format!("-{}", im_text(-im))
            } else {
                im_text(im)
            };
        }
        let sign = if im < 0.0 { '-' } else { '+' };
        format!("{} {sign} {}", format_number(re, opts), im_text(im.abs()))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Matrix {
    pub rows: usize,
    pub cols: usize,
    /// Row-major.
    pub data: Vec<Scalar>,
}

impl Matrix {
    pub fn new(rows: usize, cols: usize, data: Vec<Scalar>) -> Self {
        debug_assert_eq!(rows * cols, data.len());
        Self { rows, cols, data }
    }

    pub fn filled(rows: usize, cols: usize, s: Scalar) -> Result<Self, String> {
        if rows == 0 || cols == 0 {
            return Err("a matrix needs at least one row and one column".into());
        }
        if rows.saturating_mul(cols) > MAX_ELEMENTS {
            return Err(format!(
                "matrix is too large (more than {MAX_ELEMENTS} elements)"
            ));
        }
        Ok(Self::new(rows, cols, vec![s; rows * cols]))
    }

    pub fn column(data: Vec<Scalar>) -> Self {
        Self::new(data.len(), 1, data)
    }

    pub fn identity(n: usize) -> Result<Self, String> {
        let mut m = Self::filled(n, n, Scalar::number(0.0))?;
        for i in 0..n {
            m.data[i * n + i] = Scalar::number(1.0);
        }
        Ok(m)
    }

    pub fn get(&self, r: usize, c: usize) -> Scalar {
        self.data[r * self.cols + c]
    }

    pub fn is_vector(&self) -> bool {
        self.rows == 1 || self.cols == 1
    }

    pub fn transpose(&self) -> Self {
        let mut data = Vec::with_capacity(self.data.len());
        for c in 0..self.cols {
            for r in 0..self.rows {
                data.push(self.get(r, c));
            }
        }
        Self::new(self.cols, self.rows, data)
    }

    pub fn map(&self, f: impl Fn(Scalar) -> Result<Scalar, String>) -> Result<Self, String> {
        let data = self
            .data
            .iter()
            .map(|s| f(*s))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self::new(self.rows, self.cols, data))
    }

    pub fn zip(
        &self,
        o: &Self,
        f: impl Fn(Scalar, Scalar) -> Result<Scalar, String>,
    ) -> Result<Self, String> {
        if self.rows != o.rows || self.cols != o.cols {
            return Err(format!(
                "matrix sizes do not match: {}×{} and {}×{}",
                self.rows, self.cols, o.rows, o.cols
            ));
        }
        let data = self
            .data
            .iter()
            .zip(&o.data)
            .map(|(a, b)| f(*a, *b))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self::new(self.rows, self.cols, data))
    }

    pub fn matmul(&self, o: &Self) -> Result<Self, String> {
        if self.cols != o.rows {
            return Err(format!(
                "cannot multiply a {}×{} matrix by a {}×{} matrix (columns must equal rows)",
                self.rows, self.cols, o.rows, o.cols
            ));
        }
        let mut data = Vec::with_capacity(self.rows * o.cols);
        for r in 0..self.rows {
            for c in 0..o.cols {
                crate::stop::check()?;
                let mut acc = self.get(r, 0).mul(o.get(0, c));
                for k in 1..self.cols {
                    acc = acc.add(self.get(r, k).mul(o.get(k, c)))?;
                }
                data.push(acc);
            }
        }
        Ok(Self::new(self.rows, o.cols, data))
    }

    /// Copy with rounding noise removed: parts smaller than 1e-13 × the largest
    /// element become 0 (so `A^-1*A` shows as the identity).
    pub fn tidy(&self) -> Self {
        let big = self.data.iter().map(Scalar::abs).fold(0.0, f64::max);
        let tiny = |x: f64| if x.abs() <= 1e-13 * big { 0.0 } else { x };
        Self::new(
            self.rows,
            self.cols,
            self.data
                .iter()
                .map(|s| Scalar::new(tiny(s.re), tiny(s.im), s.dim))
                .collect(),
        )
    }

    /// The unit shared by every element, if there is one.
    pub fn common_dim(&self) -> Option<Dim> {
        let d = self.data[0].dim;
        self.data.iter().all(|s| s.dim == d).then_some(d)
    }

    fn uniform_dim(&self, what: &str) -> Result<Dim, String> {
        self.common_dim()
            .ok_or_else(|| format!("{what} needs every element to have the same unit"))
    }

    fn square(&self, what: &str) -> Result<usize, String> {
        if self.rows != self.cols {
            return Err(format!(
                "{what} needs a square matrix (this one is {}×{})",
                self.rows, self.cols
            ));
        }
        Ok(self.rows)
    }

    /// LU decomposition with partial pivoting on the numbers only.
    /// Returns (lu, permutation, sign), or `None` if singular.
    fn lu(&self) -> (Vec<Scalar>, Vec<usize>, f64, bool) {
        let n = self.rows;
        let mut a: Vec<Scalar> = self
            .data
            .iter()
            .map(|s| Scalar::complex(s.re, s.im))
            .collect();
        let mut perm: Vec<usize> = (0..n).collect();
        let mut sign = 1.0;
        let scale = a.iter().map(Scalar::abs).fold(0.0, f64::max);
        let mut singular = false;
        for k in 0..n {
            let p = (k..n)
                .max_by(|&i, &j| a[i * n + k].abs().total_cmp(&a[j * n + k].abs()))
                .unwrap_or(k);
            if a[p * n + k].abs() <= 1e-13 * scale.max(f64::MIN_POSITIVE) {
                singular = true;
                continue;
            }
            if p != k {
                for c in 0..n {
                    a.swap(p * n + c, k * n + c);
                }
                perm.swap(p, k);
                sign = -sign;
            }
            let pivot = a[k * n + k];
            for i in k + 1..n {
                // the result is not used then (see `stop`)
                if crate::stop::requested() {
                    return (a, perm, sign, true);
                }
                let f = a[i * n + k].div(pivot).unwrap_or(Scalar::number(0.0));
                a[i * n + k] = f;
                for c in k + 1..n {
                    let v = a[k * n + c];
                    a[i * n + c] = Scalar::complex(
                        a[i * n + c].re - (f.mul(v)).re,
                        a[i * n + c].im - (f.mul(v)).im,
                    );
                }
            }
        }
        (a, perm, sign, singular)
    }

    pub fn det(&self) -> Result<Scalar, String> {
        let n = self.square("det")?;
        let d = self.uniform_dim("det")?;
        let (lu, _, sign, singular) = self.lu();
        let dim = dim_pow(d, n as f64).ok_or("det: unit exponent too large")?;
        if singular {
            return Ok(Scalar::new(0.0, 0.0, dim));
        }
        let mut acc = Scalar::number(sign);
        for i in 0..n {
            acc = acc.mul(lu[i * n + i]);
        }
        Ok(Scalar::new(acc.re, acc.im, dim).cleaned())
    }

    /// Solve `self · x = b` for one or more right-hand-side columns.
    pub fn solve(&self, b: &Self) -> Result<Self, String> {
        let n = self.square("solving a linear system")?;
        if b.rows != n {
            return Err(format!("right-hand side needs {n} rows but has {}", b.rows));
        }
        let da = self.uniform_dim("solving a linear system")?;
        let db = b.uniform_dim("the right-hand side")?;
        let (lu, perm, _, singular) = self.lu();
        if singular {
            return Err("the matrix is singular (no unique solution)".into());
        }
        let mut out = vec![Scalar::number(0.0); n * b.cols];
        for c in 0..b.cols {
            crate::stop::check()?;
            // forward substitution (L has unit diagonal), then back substitution
            let mut y: Vec<Scalar> = (0..n)
                .map(|i| {
                    let s = b.get(perm[i], c);
                    Scalar::complex(s.re, s.im)
                })
                .collect();
            for i in 0..n {
                for k in 0..i {
                    let t = lu[i * n + k].mul(y[k]);
                    y[i] = Scalar::complex(y[i].re - t.re, y[i].im - t.im);
                }
            }
            for i in (0..n).rev() {
                for k in i + 1..n {
                    let t = lu[i * n + k].mul(y[k]);
                    y[i] = Scalar::complex(y[i].re - t.re, y[i].im - t.im);
                }
                y[i] = y[i].div(lu[i * n + i])?;
            }
            for i in 0..n {
                out[i * b.cols + c] = Scalar::new(y[i].re, y[i].im, dim_div(db, da)).cleaned();
            }
        }
        Ok(Self::new(n, b.cols, out))
    }

    pub fn inverse(&self) -> Result<Self, String> {
        // A·X = I with a unit-free I gives X in 1/unit
        let n = self.square("inverse")?;
        self.solve(&Self::identity(n)?)
    }

    /// Text in engine syntax: `[1, 2; 3, 4]`, numbers divided by `factor`.
    /// Units are written per element only when `per_element_units` is set.
    pub fn format(&self, factor: f64, per_element_units: bool, opts: &FormatOptions) -> String {
        let tidy = self.tidy();
        let mut s = String::from("[");
        for r in 0..self.rows {
            if r > 0 {
                s.push_str("; ");
            }
            for c in 0..self.cols {
                if c > 0 {
                    s.push_str(", ");
                }
                s.push_str(&cell_text(&tidy.get(r, c), factor, per_element_units, opts));
            }
        }
        s.push(']');
        s
    }
}

/// One matrix cell as text: `3`, `1 + 2i`, `5 m` (with its unit when asked).
/// A cell with its own unit is shown in the worksheet's unit system.
pub fn cell_text(x: &Scalar, factor: f64, with_unit: bool, opts: &FormatOptions) -> String {
    if with_unit && !x.is_dimensionless() {
        let (size, unit) = opts
            .units
            .display(&x.dim)
            .map_or((1.0, dim_text(&x.dim)), |(t, f)| (f, t));
        let n = x.format_number(factor * size, opts);
        let n = if x.is_real() { n } else { format!("({n})") };
        format!("{n} {unit}")
    } else {
        x.format_number(factor, opts)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Scalar(Scalar),
    Matrix(Matrix),
}

impl From<Quantity> for Value {
    fn from(q: Quantity) -> Self {
        Value::Scalar(Scalar::new(q.value, 0.0, q.dim))
    }
}

impl Value {
    pub fn number(x: f64) -> Self {
        Value::Scalar(Scalar::number(x))
    }

    pub fn scalar(&self) -> Option<Scalar> {
        match self {
            Value::Scalar(s) => Some(*s),
            Value::Matrix(_) => None,
        }
    }

    /// The real quantity, if this is a real scalar.
    pub fn quantity(&self) -> Option<Quantity> {
        self.scalar().and_then(|s| s.quantity())
    }

    /// Real part of a scalar in SI units (`NaN` for matrices).
    pub fn as_f64(&self) -> f64 {
        self.scalar().map_or(f64::NAN, |s| s.re)
    }

    /// The single unit of the value: of a scalar, or shared by all matrix elements.
    pub fn dim(&self) -> Option<Dim> {
        match self {
            Value::Scalar(s) => Some(s.dim),
            Value::Matrix(m) => m.common_dim(),
        }
    }

    /// SI unit text (`N`, `m^2`), or `None` for plain numbers or mixed-unit matrices.
    pub fn unit_text(&self) -> Option<String> {
        self.dim()
            .filter(|d| *d != DIMENSIONLESS)
            .map(|d| dim_text(&d))
    }

    pub fn is_finite(&self) -> bool {
        match self {
            Value::Scalar(s) => s.is_finite(),
            Value::Matrix(m) => m.data.iter().all(Scalar::is_finite),
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Value::Scalar(s) if s.is_real() => "a number".into(),
            Value::Scalar(_) => "a complex number".into(),
            Value::Matrix(m) => format!("a {}×{} matrix", m.rows, m.cols),
        }
    }

    /// Number part (no shared unit) in SI units.
    pub fn format(&self, opts: &FormatOptions) -> String {
        match self {
            Value::Scalar(s) => s.format_number(1.0, opts),
            Value::Matrix(m) => m.format(1.0, m.common_dim().is_none(), opts),
        }
    }

    pub fn neg(&self) -> Value {
        match self {
            Value::Scalar(s) => Value::Scalar(s.neg()),
            Value::Matrix(m) => Value::Matrix(Matrix::new(
                m.rows,
                m.cols,
                m.data.iter().map(|s| s.neg()).collect(),
            )),
        }
    }

    pub fn add(&self, o: &Value) -> Result<Value, String> {
        match (self, o) {
            (Value::Scalar(a), Value::Scalar(b)) => a.add(*b).map(Value::Scalar),
            (Value::Matrix(a), Value::Matrix(b)) => a.zip(b, Scalar::add).map(Value::Matrix),
            _ => Err(format!(
                "cannot add {} and {}",
                self.describe(),
                o.describe()
            )),
        }
    }

    pub fn sub(&self, o: &Value) -> Result<Value, String> {
        match (self, o) {
            (Value::Scalar(a), Value::Scalar(b)) => a.sub(*b).map(Value::Scalar),
            (Value::Matrix(a), Value::Matrix(b)) => a.zip(b, Scalar::sub).map(Value::Matrix),
            _ => Err(format!(
                "cannot subtract {} from {}",
                o.describe(),
                self.describe()
            )),
        }
    }

    /// Scalar product of two vectors of equal length; matrix product otherwise.
    pub fn mul(&self, o: &Value) -> Result<Value, String> {
        match (self, o) {
            (Value::Scalar(a), Value::Scalar(b)) => Ok(Value::Scalar(a.mul(*b))),
            (Value::Scalar(a), Value::Matrix(m)) | (Value::Matrix(m), Value::Scalar(a)) => {
                m.map(|x| Ok(a.mul(x))).map(Value::Matrix)
            }
            (Value::Matrix(a), Value::Matrix(b)) => {
                if a.cols == 1 && b.cols == 1 && a.rows == b.rows && a.rows > 1 {
                    return a.transpose().matmul(b).map(|m| Value::Scalar(m.data[0]));
                }
                a.matmul(b).map(Value::Matrix)
            }
        }
    }

    pub fn div(&self, o: &Value) -> Result<Value, String> {
        match (self, o) {
            (Value::Scalar(a), Value::Scalar(b)) => a.div(*b).map(Value::Scalar),
            (Value::Matrix(m), Value::Scalar(b)) => m.map(|x| x.div(*b)).map(Value::Matrix),
            _ => Err(format!(
                "cannot divide {} by {} (use inverse(A) or lsolve(A, b))",
                self.describe(),
                o.describe()
            )),
        }
    }

    pub fn pow(&self, p: &Value) -> Result<Value, String> {
        match (self, p) {
            (Value::Scalar(a), Value::Scalar(b)) => a.pow(*b).map(Value::Scalar),
            (Value::Matrix(m), Value::Scalar(b)) => {
                if !b.is_real() || !b.is_dimensionless() || b.re.fract() != 0.0 {
                    return Err("a matrix power must be a whole number".into());
                }
                let n = m.square("a matrix power")?;
                let base = if b.re < 0.0 { m.inverse()? } else { m.clone() };
                let k = b.re.abs() as u64;
                if k > 10_000 {
                    return Err("matrix power is too large".into());
                }
                if k == 0 {
                    return Matrix::identity(n).map(Value::Matrix);
                }
                let mut acc = base.clone();
                for _ in 1..k {
                    acc = acc.matmul(&base)?;
                }
                Ok(Value::Matrix(acc))
            }
            _ => Err(format!(
                "cannot raise {} to {}",
                self.describe(),
                p.describe()
            )),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.format(&FormatOptions::default()))?;
        if let Some(u) = self.unit_text() {
            write!(f, " {u}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(rows: usize, cols: usize, v: &[f64]) -> Matrix {
        Matrix::new(rows, cols, v.iter().map(|x| Scalar::number(*x)).collect())
    }

    #[test]
    fn complex_arithmetic() {
        let z = Scalar::complex(3.0, 4.0);
        assert_eq!(z.abs(), 5.0);
        assert_eq!(z.mul(z.conj()).re, 25.0);
        let q = Scalar::number(1.0).div(Scalar::complex(0.0, 1.0)).unwrap();
        assert_eq!((q.re, q.im), (0.0, -1.0));
        let r = Scalar::number(-4.0).sqrt().unwrap();
        assert_eq!((r.re, r.im), (0.0, 2.0));
        let p = Scalar::number(-1.0).pow(Scalar::number(0.5)).unwrap();
        assert!((p.re.abs() < 1e-15) && (p.im - 1.0).abs() < 1e-15);
        let fmt = FormatOptions::default();
        assert_eq!(
            Scalar::complex(3.0, -4.0).format_number(1.0, &fmt),
            "3 - 4i"
        );
        assert_eq!(Scalar::complex(0.0, 1.0).format_number(1.0, &fmt), "i");
        assert_eq!(Scalar::complex(0.0, -2.0).format_number(1.0, &fmt), "-2i");
    }

    #[test]
    fn linear_algebra() {
        let a = m(2, 2, &[4.0, 3.0, 6.0, 3.0]);
        assert!((a.det().unwrap().re + 6.0).abs() < 1e-12);
        let inv = a.inverse().unwrap();
        let id = a.matmul(&inv).unwrap();
        for (i, s) in id.data.iter().enumerate() {
            let want = if i == 0 || i == 3 { 1.0 } else { 0.0 };
            assert!((s.re - want).abs() < 1e-12, "{id:?}");
        }
        let x = a.solve(&m(2, 1, &[10.0, 12.0])).unwrap();
        assert!((x.data[0].re - 1.0).abs() < 1e-12 && (x.data[1].re - 2.0).abs() < 1e-12);
        assert!(m(2, 2, &[1.0, 2.0, 2.0, 4.0]).inverse().is_err());
        assert_eq!(
            m(2, 3, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0])
                .transpose()
                .get(2, 1)
                .re,
            6.0
        );
    }

    #[test]
    fn matrix_text() {
        let fmt = FormatOptions::default();
        assert_eq!(
            m(2, 2, &[1.0, 2.0, 3.0, 4.5]).format(1.0, false, &fmt),
            "[1, 2; 3, 4.5]"
        );
    }
}
