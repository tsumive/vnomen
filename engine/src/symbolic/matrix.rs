//! Matrices of symbolic expressions, for `→`: sums, products, transpose,
//! determinant, inverse and powers, and the exact solution of linear systems
//! (`solve([eq1; eq2], [x; y]) →`, by Cramer's rule).

use super::ops::{expand, free_of, substitute};
use super::sym::{Sym, add, div, mul, neg, sub};

/// Largest matrix whose determinant is expanded symbolically (n! terms).
const MAX_DET: usize = 6;
/// Largest matrix inverted symbolically.
const MAX_INVERSE: usize = 5;

#[derive(Clone, Debug, PartialEq)]
pub struct SymMatrix {
    pub rows: usize,
    pub cols: usize,
    /// Row-major.
    pub data: Vec<Sym>,
}

impl SymMatrix {
    pub fn new(rows: usize, cols: usize, data: Vec<Sym>) -> Self {
        debug_assert_eq!(rows * cols, data.len());
        Self { rows, cols, data }
    }

    pub fn identity(n: usize) -> Self {
        let data = (0..n * n)
            .map(|k| Sym::int(i128::from(k / n == k % n)))
            .collect();
        Self::new(n, n, data)
    }

    pub fn get(&self, r: usize, c: usize) -> &Sym {
        &self.data[r * self.cols + c]
    }

    pub fn transpose(&self) -> Self {
        let mut data = Vec::with_capacity(self.data.len());
        for c in 0..self.cols {
            for r in 0..self.rows {
                data.push(self.get(r, c).clone());
            }
        }
        Self::new(self.cols, self.rows, data)
    }

    pub fn map(&self, f: impl Fn(&Sym) -> Sym) -> Self {
        Self::new(self.rows, self.cols, self.data.iter().map(f).collect())
    }

    pub fn zip(&self, o: &Self, what: &str, f: impl Fn(Sym, Sym) -> Sym) -> Result<Self, String> {
        if (self.rows, self.cols) != (o.rows, o.cols) {
            return Err(format!(
                "cannot {what} a {}×{} and a {}×{} matrix (sizes do not match)",
                self.rows, self.cols, o.rows, o.cols
            ));
        }
        Ok(Self::new(
            self.rows,
            self.cols,
            self.data
                .iter()
                .zip(&o.data)
                .map(|(a, b)| f(a.clone(), b.clone()))
                .collect(),
        ))
    }

    pub fn matmul(&self, o: &Self) -> Result<Self, String> {
        if self.cols != o.rows {
            return Err(format!(
                "cannot multiply a {}×{} by a {}×{} matrix",
                self.rows, self.cols, o.rows, o.cols
            ));
        }
        let mut data = Vec::with_capacity(self.rows * o.cols);
        for r in 0..self.rows {
            for c in 0..o.cols {
                crate::stop::check()?;
                let terms = (0..self.cols)
                    .map(|k| mul(vec![self.get(r, k).clone(), o.get(k, c).clone()]))
                    .collect();
                data.push(expand(&add(terms)));
            }
        }
        Ok(Self::new(self.rows, o.cols, data))
    }

    fn square(&self, what: &str) -> Result<usize, String> {
        if self.rows != self.cols {
            return Err(format!(
                "{what} needs a square matrix, not {}×{}",
                self.rows, self.cols
            ));
        }
        Ok(self.rows)
    }

    /// The matrix without row `r` and column `c`.
    fn minor(&self, r: usize, c: usize) -> Self {
        let mut data = Vec::with_capacity((self.rows - 1) * (self.cols - 1));
        for i in (0..self.rows).filter(|i| *i != r) {
            for j in (0..self.cols).filter(|j| *j != c) {
                data.push(self.get(i, j).clone());
            }
        }
        Self::new(self.rows - 1, self.cols - 1, data)
    }

    pub fn det(&self) -> Result<Sym, String> {
        let n = self.square("det")?;
        if n > MAX_DET {
            return Err(format!(
                "det with '→' works up to {MAX_DET}×{MAX_DET} matrices — use '=' for numbers"
            ));
        }
        Ok(expand(&self.det_raw()))
    }

    fn det_raw(&self) -> Sym {
        match self.rows {
            0 => Sym::int(1),
            1 => self.data[0].clone(),
            2 => sub(
                mul(vec![self.data[0].clone(), self.data[3].clone()]),
                mul(vec![self.data[1].clone(), self.data[2].clone()]),
            ),
            n => add((0..n)
                .filter(|c| !self.get(0, *c).is_zero())
                .map(|c| {
                    let t = mul(vec![self.get(0, c).clone(), self.minor(0, c).det_raw()]);
                    if c % 2 == 1 { neg(t) } else { t }
                })
                .collect()),
        }
    }

    pub fn inverse(&self) -> Result<Self, String> {
        let n = self.square("inverse")?;
        if n > MAX_INVERSE {
            return Err(format!(
                "inverse with '→' works up to {MAX_INVERSE}×{MAX_INVERSE} matrices — use '=' for numbers"
            ));
        }
        let d = self.det()?;
        if d.is_zero() {
            return Err("the matrix is singular (its determinant is 0)".into());
        }
        if n == 1 {
            return Ok(Self::new(1, 1, vec![div(Sym::int(1), d)]));
        }
        let mut data = Vec::with_capacity(n * n);
        for r in 0..n {
            for c in 0..n {
                // (A⁻¹)[r, c] = (−1)^(r+c) · det(minor(c, r)) / det(A)
                let cof = expand(&self.minor(c, r).det_raw());
                let cof = if (r + c) % 2 == 1 { neg(cof) } else { cof };
                data.push(fraction(cof, d.clone()));
            }
        }
        Ok(Self::new(n, n, data))
    }

    pub fn power(&self, k: i128) -> Result<Self, String> {
        let n = self.square("a matrix power")?;
        if k.unsigned_abs() > 64 {
            return Err("a matrix power with '→' must be between -64 and 64".into());
        }
        let base = if k < 0 { self.inverse()? } else { self.clone() };
        let mut acc = Self::identity(n);
        for _ in 0..k.unsigned_abs() {
            acc = acc.matmul(&base)?;
        }
        Ok(acc)
    }

    pub fn trace(&self) -> Result<Sym, String> {
        let n = self.square("trace")?;
        Ok(add((0..n).map(|i| self.get(i, i).clone()).collect()))
    }
}

/// Is `s` written with a leading minus (most of its terms negative)?
fn looks_negative(s: &Sym) -> bool {
    match s {
        Sym::Num(n) => n.is_negative(),
        Sym::Mul(fs) => fs
            .first()
            .and_then(Sym::num)
            .is_some_and(|n| n.is_negative()),
        Sym::Add(ts) => 2 * ts.iter().filter(|t| looks_negative(t)).count() > ts.len(),
        _ => false,
    }
}

/// `n/d`, with the signs moved so the denominator reads positive: `1/(a + 1)`,
/// not `-1/(-a - 1)`.
fn fraction(n: Sym, d: Sym) -> Sym {
    if looks_negative(&d) {
        div(expand(&neg(n)), expand(&neg(d)))
    } else {
        div(n, d)
    }
}

/// Solve the linear equations `eqs` (each `lhs − rhs`, or an expression = 0)
/// for `vars` exactly. Errors if an equation is not linear in the unknowns or
/// the system has no single solution.
pub fn solve_linear(eqs: &[Sym], vars: &[String]) -> Result<Vec<Sym>, String> {
    let n = vars.len();
    if eqs.len() != n {
        return Err(format!(
            "a linear system needs as many equations as unknowns ({} equations, {n} unknowns)",
            eqs.len()
        ));
    }
    let zero_all = |s: &Sym| {
        vars.iter()
            .fold(s.clone(), |acc, v| substitute(&acc, v, &Sym::int(0)))
    };
    let mut a = Vec::with_capacity(n * n);
    let mut b = Vec::with_capacity(n);
    for eq in eqs {
        let f = expand(eq);
        let constant = expand(&zero_all(&f));
        for v in vars {
            let coef = expand(&super::ops::diff(&f, v)?);
            if vars.iter().any(|w| !free_of(&coef, w)) {
                return Err(format!(
                    "the equations are not linear in {} — solve them numerically with find(…) and '='",
                    vars.join(", ")
                ));
            }
            a.push(coef);
        }
        // f = A·x + constant, so A·x = −constant
        let check = expand(&sub(
            f.clone(),
            add(vars
                .iter()
                .enumerate()
                .map(|(j, v)| mul(vec![a[a.len() - n + j].clone(), Sym::var(v)]))
                .chain(std::iter::once(constant.clone()))
                .collect()),
        ));
        if !check.is_zero() {
            return Err(format!(
                "the equations are not linear in {} — solve them numerically with find(…) and '='",
                vars.join(", ")
            ));
        }
        b.push(neg(constant));
    }
    let m = SymMatrix::new(n, n, a);
    let d = m.det()?;
    if d.is_zero() {
        return Err("the equations have no single solution (they depend on each other)".into());
    }
    let mut out = Vec::with_capacity(n);
    for j in 0..n {
        let mut mj = m.clone();
        for (i, bi) in b.iter().enumerate() {
            mj.data[i * n + j] = bi.clone();
        }
        out.push(fraction(mj.det()?, d.clone()));
    }
    Ok(out)
}
