//! Numeric algorithms on plain `f64` functions: root finding, integration,
//! differentiation and polynomial roots. Units are handled by the caller.

use crate::value::Scalar;
use std::cmp::Ordering;

/// A function that may fail (e.g. undefined at that point).
pub type RealFn<'a> = dyn FnMut(f64) -> Result<f64, String> + 'a;

/// Refine a root inside `[a, b]` where `fa` and `fb` have opposite signs
/// (Illinois variant of regula falsi; never leaves the bracket).
fn refine(f: &mut RealFn, mut a: f64, mut b: f64, mut fa: f64, mut fb: f64) -> Option<f64> {
    let mut side = 0;
    for _ in 0..200 {
        let c = (a * fb - b * fa) / (fb - fa);
        let c = if c.is_finite() && c > a.min(b) && c < a.max(b) {
            c
        } else {
            0.5 * (a + b)
        };
        let fc = f(c).ok()?;
        if fc == 0.0 || (b - a).abs() <= 4.0 * f64::EPSILON * c.abs().max(f64::MIN_POSITIVE) {
            return Some(c);
        }
        if fc.signum() == fb.signum() {
            b = c;
            fb = fc;
            if side == -1 {
                fa *= 0.5;
            }
            side = -1;
        } else {
            a = c;
            fa = fc;
            if side == 1 {
                fb *= 0.5;
            }
            side = 1;
        }
    }
    Some(0.5 * (a + b))
}

/// All roots found in `[a, b]` by sampling `n` sub-intervals and refining sign changes.
/// Poles (sign changes where |f| blows up) are discarded.
pub fn roots_in(f: &mut RealFn, a: f64, b: f64, n: usize) -> Vec<f64> {
    let (a, b) = (a.min(b), a.max(b));
    let xs: Vec<f64> = (0..=n).map(|k| a + (b - a) * k as f64 / n as f64).collect();
    let ys: Vec<Option<f64>> = xs
        .iter()
        .map(|&x| f(x).ok().filter(|y| y.is_finite()))
        .collect();
    let mut roots: Vec<f64> = Vec::new();
    let tol = 1e-9 * (b - a).max(f64::MIN_POSITIVE);
    let push = |r: f64, roots: &mut Vec<f64>| {
        if !roots.iter().any(|q| (q - r).abs() <= tol) {
            roots.push(r);
        }
    };
    for k in 0..n {
        let (Some(y0), Some(y1)) = (ys[k], ys[k + 1]) else {
            continue;
        };
        if y0 == 0.0 {
            push(xs[k], &mut roots);
        } else if y0.signum() != y1.signum()
            && y1 != 0.0
            && let Some(r) = refine(f, xs[k], xs[k + 1], y0, y1)
            && let Ok(fr) = f(r)
            && fr.abs() <= 1e-6 * y0.abs().max(y1.abs())
        {
            push(r, &mut roots);
        }
    }
    if ys[n] == Some(0.0) {
        push(xs[n], &mut roots);
    }
    roots.sort_by(f64::total_cmp);
    roots
}

/// One root near `guess`: secant iterations, then widening bracket searches.
pub fn root_near(f: &mut RealFn, guess: f64) -> Option<f64> {
    let scale = guess.abs().max(1.0);
    let (mut x0, mut x1) = (guess, guess + 1e-4 * scale);
    let (mut f0, mut f1) = (f(x0).ok()?, f(x1).ok()?);
    for _ in 0..100 {
        if f1 == 0.0 {
            return Some(x1);
        }
        let x2 = x1 - f1 * (x1 - x0) / (f1 - f0);
        if !x2.is_finite() {
            break;
        }
        let Ok(f2) = f(x2) else { break };
        (x0, f0, x1, f1) = (x1, f1, x2, f2);
        if (x1 - x0).abs() <= 1e-14 * x1.abs().max(1e-300) {
            let ok = f1.abs() <= 1e-9 * f0.abs().max(1.0) || f1 == 0.0;
            if ok {
                return Some(x1);
            }
            break;
        }
    }
    if f1.is_finite() && f1.abs() < 1e-12 {
        return Some(x1);
    }
    for k in 0..8 {
        let w = scale * 10f64.powi(k);
        let rs = roots_in(f, guess - w, guess + w, 200);
        if let Some(r) = rs
            .into_iter()
            .min_by(|p, q| (p - guess).abs().total_cmp(&(q - guess).abs()))
        {
            return Some(r);
        }
    }
    None
}

const XGK: [f64; 8] = [
    0.991_455_371_120_812_6,
    0.949_107_912_342_758_5,
    0.864_864_423_359_769_1,
    0.741_531_185_599_394_4,
    0.586_087_235_467_691_1,
    0.405_845_151_377_397_2,
    0.207_784_955_007_898_5,
    0.0,
];
const WGK: [f64; 8] = [
    0.022_935_322_010_529_22,
    0.063_092_092_629_978_55,
    0.104_790_010_322_250_18,
    0.140_653_259_715_525_92,
    0.169_004_726_639_267_9,
    0.190_350_578_064_785_4,
    0.204_432_940_075_298_9,
    0.209_482_141_084_727_83,
];
/// Gauss weights for the odd Kronrod nodes XGK[1], XGK[3], XGK[5], XGK[7].
const WG: [f64; 4] = [
    0.129_484_966_168_869_7,
    0.279_705_391_489_276_7,
    0.381_830_050_505_118_9,
    0.417_959_183_673_469_4,
];

/// Gauss–Kronrod 7/15 on one interval: (estimate, error estimate).
fn gk15(f: &mut RealFn, a: f64, b: f64) -> Result<(f64, f64), String> {
    let c = 0.5 * (a + b);
    let h = 0.5 * (b - a);
    let fc = f(c)?;
    let mut k = fc * WGK[7];
    let mut g = fc * WG[3];
    for j in 0..7 {
        let x = h * XGK[j];
        let s = f(c - x)? + f(c + x)?;
        k += WGK[j] * s;
        if j % 2 == 1 {
            g += WG[j / 2] * s;
        }
    }
    Ok((k * h, ((k - g) * h).abs()))
}

/// Adaptive integral of `f` over `[a, b]` (endpoints are never evaluated).
pub fn integrate(f: &mut RealFn, a: f64, b: f64) -> Result<f64, String> {
    if a == b {
        return Ok(0.0);
    }
    let mut parts = vec![(a, b, gk15(f, a, b)?)];
    loop {
        let total: f64 = parts.iter().map(|p| p.2.0).sum();
        let err: f64 = parts.iter().map(|p| p.2.1).sum();
        if !total.is_finite() {
            return Err("the integral does not converge (the function is unbounded?)".into());
        }
        if err <= 1e-11 * total.abs() || err <= 1e-300 {
            return Ok(total);
        }
        if parts.len() >= 2000 {
            if err <= 1e-6 * total.abs().max(1e-300) {
                return Ok(total);
            }
            return Err("the integral did not converge".into());
        }
        let worst = (0..parts.len())
            .max_by(|&i, &j| parts[i].2.1.total_cmp(&parts[j].2.1))
            .unwrap_or(0);
        let (lo, hi, _) = parts.swap_remove(worst);
        let mid = 0.5 * (lo + hi);
        parts.push((lo, mid, gk15(f, lo, mid)?));
        parts.push((mid, hi, gk15(f, mid, hi)?));
    }
}

/// Derivative at `x` by Ridders' extrapolation of central differences.
pub fn derivative(f: &mut RealFn, x: f64) -> Result<f64, String> {
    const CON: f64 = 1.4;
    const CON2: f64 = CON * CON;
    const N: usize = 10;
    let mut h = 0.01 * x.abs().max(1e-3);
    let mut a = [[0.0f64; N]; N];
    a[0][0] = (f(x + h)? - f(x - h)?) / (2.0 * h);
    let mut best = a[0][0];
    let mut err = f64::INFINITY;
    for i in 1..N {
        h /= CON;
        a[0][i] = (f(x + h)? - f(x - h)?) / (2.0 * h);
        let mut fac = CON2;
        for j in 1..=i {
            a[j][i] = (a[j - 1][i] * fac - a[j - 1][i - 1]) / (fac - 1.0);
            fac *= CON2;
            let e = (a[j][i] - a[j - 1][i])
                .abs()
                .max((a[j][i] - a[j - 1][i - 1]).abs());
            if e <= err {
                err = e;
                best = a[j][i];
            }
        }
        if (a[i][i] - a[i - 1][i - 1]).abs() >= 2.0 * err {
            break;
        }
    }
    Ok(best)
}

/// A complex number of the root finder.
#[derive(Clone, Copy)]
struct Cx(f64, f64);

impl Cx {
    fn add(self, o: Self) -> Self {
        Cx(self.0 + o.0, self.1 + o.1)
    }
    fn sub(self, o: Self) -> Self {
        Cx(self.0 - o.0, self.1 - o.1)
    }
    fn mul(self, o: Self) -> Self {
        Cx(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
    }
    /// 1/self, without squares that leave the range of `f64`.
    fn recip(self) -> Self {
        if self.0.abs() >= self.1.abs() {
            let r = self.1 / self.0;
            let d = self.0 + self.1 * r;
            Cx(1.0 / d, -r / d)
        } else {
            let r = self.0 / self.1;
            let d = self.0 * r + self.1;
            Cx(r / d, -1.0 / d)
        }
    }
    fn abs(self) -> f64 {
        self.0.hypot(self.1)
    }
    fn is_finite(self) -> bool {
        self.0.is_finite() && self.1.is_finite()
    }
}

/// Where to start looking for the roots of `c`: on circles whose radii follow
/// from the sizes of the coefficients (Bini's choice, the upper convex hull of
/// the points k, ln|c[k]|), so that roots of very different sizes are found.
fn root_starts(c: &[Cx]) -> Vec<Cx> {
    let mut hull: Vec<(usize, f64)> = Vec::new();
    for (k, x) in c.iter().enumerate() {
        let p = (k, x.abs().ln());
        if p.1 == f64::NEG_INFINITY {
            continue;
        }
        let slope = |a: (usize, f64), b: (usize, f64)| (b.1 - a.1) / (b.0 - a.0) as f64;
        while let [.., a, b] = hull[..]
            && slope(a, b) <= slope(b, p)
        {
            hull.pop();
        }
        hull.push(p);
    }
    let mut z = Vec::with_capacity(c.len());
    for w in hull.windows(2) {
        let m = w[1].0 - w[0].0;
        let radius = ((w[0].1 - w[1].1) / m as f64).exp();
        for k in 0..m {
            // turned, so that they do not lie evenly about the real axis
            let turn = std::f64::consts::TAU * k as f64 / m as f64 + 0.7 + w[0].0 as f64;
            z.push(Cx(radius * turn.cos(), radius * turn.sin()));
        }
    }
    z
}

/// p′(z)/p(z), and |p(z)| as a share of the sum of the sizes of its terms.
fn log_derivative(c: &[Cx], z: Cx) -> (Cx, f64) {
    // beyond the unit circle the reversed polynomial in 1/z, so that no power overflows
    let outside = z.abs() > 1.0;
    let x = if outside { z.recip() } else { z };
    let size = x.abs();
    let (mut p, mut d, mut sum) = (Cx(0.0, 0.0), Cx(0.0, 0.0), 0.0);
    let mut step = |k: &Cx| {
        d = d.mul(x).add(p);
        p = p.mul(x).add(*k);
        sum = sum * size + k.abs();
    };
    if outside {
        c.iter().for_each(&mut step);
    } else {
        c.iter().rev().for_each(&mut step);
    }
    let ratio = d.mul(p.recip());
    let ratio = if outside {
        let n = (c.len() - 1) as f64;
        x.mul(Cx(n, 0.0).sub(x.mul(ratio)))
    } else {
        ratio
    };
    (ratio, p.abs() / sum)
}

/// Roots of `c[0] + c[1]·x + … + c[n]·xⁿ` (Aberth's method), real roots first,
/// then by the size of the imaginary part.
pub fn polyroots(coeffs: &[Scalar]) -> Result<Vec<Scalar>, String> {
    let mut c: Vec<Cx> = coeffs.iter().map(|s| Cx(s.re, s.im)).collect();
    if !c.iter().all(|x| x.is_finite()) {
        return Err("polyroots needs finite coefficients".into());
    }
    let is_zero = |x: &Cx| x.0 == 0.0 && x.1 == 0.0;
    while c.last().is_some_and(is_zero) {
        c.pop();
    }
    if c.len() < 2 {
        return Err("polyroots needs a polynomial of degree 1 or more".into());
    }
    // the roots at zero are exact
    let zeros = c.iter().take_while(|x| is_zero(x)).count();
    c.drain(..zeros);
    let largest = c
        .iter()
        .map(|x| x.0.abs().max(x.1.abs()))
        .fold(0.0, f64::max);
    for x in &mut c {
        *x = Cx(x.0 / largest, x.1 / largest);
    }
    let mut z = root_starts(&c);
    let n = z.len();
    if n + 1 != c.len() || !z.iter().all(|x| x.is_finite()) {
        return Err("polyroots: the coefficients are too different in size".into());
    }
    let mut done = vec![false; n];
    for _ in 0..500 {
        for i in 0..n {
            if done[i] {
                continue;
            }
            crate::stop::check()?;
            let (ratio, rest) = log_derivative(&c, z[i]);
            // as close to zero as the polynomial can be evaluated: one more step is the last
            done[i] = rest <= f64::EPSILON;
            if rest == 0.0 {
                continue;
            }
            let mut pull = Cx(0.0, 0.0);
            for (j, other) in z.iter().enumerate() {
                if i != j {
                    pull = pull.add(z[i].sub(*other).recip());
                }
            }
            let step = ratio.sub(pull).recip();
            // two that met, or a point where the slope is zero: move on a little
            let step = if step.is_finite() {
                step
            } else if done[i] {
                continue;
            } else {
                z[i].mul(Cx(1e-3, 2e-3))
            };
            let next = z[i].sub(step);
            // at a repeated root the last step may be nothing but rounding errors
            if done[i] && log_derivative(&c, next).1.partial_cmp(&rest) != Some(Ordering::Less) {
                continue;
            }
            z[i] = next;
            done[i] |= step.abs() <= 0.5 * f64::EPSILON * z[i].abs();
        }
        if done.iter().all(|d| *d) {
            break;
        }
    }
    for x in &z {
        // the rounding errors of n steps; not a root when it is further off
        let rest = log_derivative(&c, *x).1;
        if !x.is_finite() || rest.is_nan() || rest > 8.0 * n as f64 * f64::EPSILON {
            return Err("polyroots did not find all roots".into());
        }
    }
    // with very many roots this would take long, and they are close together anyway
    if n <= 200 {
        join_repeated(&c, &mut z);
    }
    for x in &mut z {
        // snap tiny imaginary parts of real roots
        let r = Scalar::complex(x.0, x.1).cleaned();
        let im = if r.im.abs() <= 1e-10 * r.abs() {
            0.0
        } else {
            r.im
        };
        *x = Cx(r.re, im);
    }
    if c.iter().all(|x| x.1 == 0.0) {
        pair_conjugates(&mut z);
    }
    let mut out = vec![Scalar::number(0.0); zeros];
    out.extend(z.iter().map(|x| {
        if x.1 == 0.0 {
            Scalar::number(x.0)
        } else {
            Scalar::complex(x.0, x.1)
        }
    }));
    out.sort_by(|p, q| {
        p.im.abs()
            .total_cmp(&q.im.abs())
            .then(p.re.total_cmp(&q.re))
            .then(p.im.total_cmp(&q.im))
    });
    Ok(out)
}

/// A root of multiplicity m is found as m roots about it, up to eps^(1/m)
/// away. Put them together where the coefficients cannot tell the difference.
fn join_repeated(c: &[Cx], z: &mut [Cx]) {
    const MOST: usize = 12;
    let mut joined = vec![false; z.len()];
    for i in 0..z.len() {
        if joined[i] {
            continue;
        }
        let mut near: Vec<(f64, usize)> = (0..z.len())
            .filter(|&j| !joined[j])
            .map(|j| (z[j].sub(z[i]).abs(), j))
            .filter(|x| x.0 <= 0.1 * z[i].abs())
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(MOST);
        for m in (2..=near.len()).rev() {
            let group = &near[..m];
            let sum = group.iter().fold(Cx(0.0, 0.0), |s, x| s.add(z[x.1]));
            let mean = Cx(sum.0 / m as f64, sum.1 / m as f64);
            if let Some(root) = repeated_root(c, mean, m)
                && root.sub(mean).abs() <= 2.0 * group[m - 1].0 + 1e-3 * root.abs()
            {
                for x in group {
                    z[x.1] = root;
                    joined[x.1] = true;
                }
                break;
            }
        }
    }
}

/// The root of multiplicity `m` near `start`: the simple root of the (m−1)th
/// derivative, if the polynomial and the derivatives below are zero there too.
fn repeated_root(c: &[Cx], start: Cx, m: usize) -> Option<Cx> {
    // measure x in a power of two above |start|, which is exact, so that no power overflows
    let unit = start.abs().log2().floor() as i32 + 1;
    let exponent = |j: usize, x: &Cx| x.abs().log2() + unit as f64 * j as f64;
    let top = (c.iter().enumerate())
        .map(|(j, x)| exponent(j, x))
        .fold(f64::NEG_INFINITY, f64::max)
        .ceil();
    let c: Vec<Cx> = (c.iter().enumerate())
        .map(|(j, x)| {
            let shift = (unit as f64 * j as f64 - top) as i32;
            let (a, b) = (2f64.powi(shift / 2), 2f64.powi(shift - shift / 2));
            Cx(x.0 * a * b, x.1 * a * b)
        })
        .collect();
    let (a, b) = (2f64.powi(unit / 2), 2f64.powi(unit - unit / 2));
    let mut x = Cx(start.0 / a / b, start.1 / a / b);
    // the derivatives 0..=m over k!, and the sums of the sizes of their terms
    let taylor = |x: Cx| {
        let mut t = vec![(Cx(0.0, 0.0), 0.0); m + 1];
        for k in c.iter().rev() {
            for j in (1..=m).rev() {
                t[j] = (t[j].0.mul(x).add(t[j - 1].0), t[j].1 * x.abs() + t[j - 1].1);
            }
            t[0] = (t[0].0.mul(x).add(*k), t[0].1 * x.abs() + k.abs());
        }
        t
    };
    for _ in 0..8 {
        let t = taylor(x);
        // d/dx of the (m−1)th is m times the mth, both over their factorial
        let slope = t[m].0.mul(Cx(m as f64, 0.0)).recip();
        let step = t[m - 1].0.mul(slope);
        if !step.is_finite() {
            return None;
        }
        x = x.sub(step);
        if step.abs() <= f64::EPSILON * x.abs() {
            break;
        }
    }
    let noise = (c.len() - 1) as f64 * f64::EPSILON;
    let zero = taylor(x)[..m].iter().all(|(p, sum)| p.abs() <= noise * sum);
    zero.then_some(Cx(x.0 * a * b, x.1 * a * b))
}

/// The complex roots of a real polynomial come in pairs a ± bi: make the two of
/// a pair equal to the last digit, so that they stand next to each other.
fn pair_conjugates(z: &mut [Cx]) {
    let mut below: Vec<usize> = (0..z.len()).filter(|&i| z[i].1 < 0.0).collect();
    for i in 0..z.len() {
        if z[i].1 <= 0.0 {
            continue;
        }
        let mirror = Cx(z[i].0, -z[i].1);
        let near = (0..below.len())
            .map(|k| (k, z[below[k]].sub(mirror).abs()))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((k, off)) = near
            && off <= 1e-10 * mirror.abs()
        {
            z[below.swap_remove(k)] = mirror;
        }
    }
}

/// A vector function that may fail.
pub type VecFn<'a> = dyn FnMut(&[f64]) -> Result<Vec<f64>, String> + 'a;

/// Solve n ≥ m equations r(x) = 0 in m unknowns by Levenberg–Marquardt with a
/// forward-difference Jacobian. `typical[j]` is the size of unknown j (sets the
/// difference step). Residuals should be scaled to about 1 by the caller.
/// Returns the best point found; the caller checks that it is a solution.
pub fn solve_system(r: &mut VecFn, x0: &[f64], typical: &[f64]) -> Result<Vec<f64>, String> {
    let m = x0.len();
    let mut x = x0.to_vec();
    let mut fx = r(&x)?;
    let n = fx.len();
    let cost = |f: &[f64]| f.iter().map(|v| v * v).sum::<f64>();
    let mut c = cost(&fx);
    let mut lambda = 1e-3;
    for _ in 0..500 {
        if c <= 1e-30 {
            break;
        }
        // Jacobian, column by column
        let mut jac = vec![0.0; n * m];
        for j in 0..m {
            let h = 1e-7 * x[j].abs().max(typical[j]).max(1e-300);
            let mut xh = x.clone();
            xh[j] += h;
            let fh = r(&xh)?;
            for i in 0..n {
                jac[i * m + j] = (fh[i] - fx[i]) / h;
            }
        }
        // normal equations: (JᵀJ + λ·diag(JᵀJ)) δ = −Jᵀr
        let mut a = vec![0.0; m * m];
        let mut g = vec![0.0; m];
        for p in 0..m {
            for q in 0..m {
                a[p * m + q] = (0..n).map(|i| jac[i * m + p] * jac[i * m + q]).sum();
            }
            g[p] = -(0..n).map(|i| jac[i * m + p] * fx[i]).sum::<f64>();
        }
        if g.iter().all(|v| v.abs() < 1e-300) {
            break; // a stationary point: no direction improves
        }
        let mut improved = false;
        for _ in 0..30 {
            let mut aa = a.clone();
            for p in 0..m {
                let d = a[p * m + p];
                aa[p * m + p] = d + lambda * d.max(1e-12 * (1.0 + d));
            }
            let Some(delta) = gauss(&mut aa, &mut g.clone(), m) else {
                lambda *= 10.0;
                continue;
            };
            let xn: Vec<f64> = x.iter().zip(&delta).map(|(a, b)| a + b).collect();
            match r(&xn) {
                Ok(fnew) if fnew.iter().all(|v| v.is_finite()) && cost(&fnew) < c => {
                    let small = delta
                        .iter()
                        .zip(&x)
                        .zip(typical)
                        .all(|((d, x), t)| d.abs() <= 1e-15 * x.abs().max(*t));
                    x = xn;
                    fx = fnew;
                    c = cost(&fx);
                    lambda = (lambda * 0.3).max(1e-12);
                    improved = !small;
                    break;
                }
                _ => lambda *= 10.0,
            }
            if lambda > 1e16 {
                break;
            }
        }
        if !improved {
            break;
        }
    }
    Ok(x)
}

/// Solve the m×m system a·x = b in place (partial pivoting); `None` if singular.
fn gauss(a: &mut [f64], b: &mut [f64], m: usize) -> Option<Vec<f64>> {
    for k in 0..m {
        let p = (k..m).max_by(|&i, &j| a[i * m + k].abs().total_cmp(&a[j * m + k].abs()))?;
        if a[p * m + k].abs() < 1e-300 || !a[p * m + k].is_finite() {
            return None;
        }
        if p != k {
            for c in 0..m {
                a.swap(k * m + c, p * m + c);
            }
            b.swap(k, p);
        }
        for i in k + 1..m {
            let f = a[i * m + k] / a[k * m + k];
            for c in k..m {
                a[i * m + c] -= f * a[k * m + c];
            }
            b[i] -= f * b[k];
        }
    }
    let mut x = vec![0.0; m];
    for k in (0..m).rev() {
        let s: f64 = (k + 1..m).map(|c| a[k * m + c] * x[c]).sum();
        x[k] = (b[k] - s) / a[k * m + k];
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

/// The right-hand side of y' = f(t, y).
pub type OdeFn<'a> = dyn FnMut(f64, &[f64]) -> Result<Vec<f64>, String> + 'a;

/// Classic fixed-step Runge–Kutta (RK4) from t0 to t1 in `steps` steps.
/// Returns the points (t, y) including the start.
pub fn rk4(
    f: &mut OdeFn,
    t0: f64,
    y0: &[f64],
    t1: f64,
    steps: usize,
) -> Result<Vec<(f64, Vec<f64>)>, String> {
    let h = (t1 - t0) / steps as f64;
    let mut out = Vec::with_capacity(steps + 1);
    let mut y = y0.to_vec();
    out.push((t0, y.clone()));
    let axpy = |y: &[f64], k: &[f64], s: f64| -> Vec<f64> {
        y.iter().zip(k).map(|(a, b)| a + s * b).collect()
    };
    for i in 0..steps {
        let t = t0 + h * i as f64;
        let k1 = f(t, &y)?;
        let k2 = f(t + h / 2.0, &axpy(&y, &k1, h / 2.0))?;
        let k3 = f(t + h / 2.0, &axpy(&y, &k2, h / 2.0))?;
        let k4 = f(t + h, &axpy(&y, &k3, h))?;
        for j in 0..y.len() {
            y[j] += h / 6.0 * (k1[j] + 2.0 * k2[j] + 2.0 * k3[j] + k4[j]);
        }
        if y.iter().any(|v| !v.is_finite()) {
            return Err(format!(
                "the solution grows without bound near t = {}",
                t + h
            ));
        }
        out.push((t0 + h * (i + 1) as f64, y.clone()));
    }
    Ok(out)
}

/// Adaptive Dormand–Prince 5(4) from t0 to t1, reporting the solution at
/// `points` + 1 equally spaced times. `scale[j]` is the size of y[j] used for
/// the error test (relative tolerance 1e-8).
pub fn dopri(
    f: &mut OdeFn,
    t0: f64,
    y0: &[f64],
    t1: f64,
    points: usize,
    scale: &[f64],
) -> Result<Vec<(f64, Vec<f64>)>, String> {
    const C: [f64; 7] = [0.0, 0.2, 0.3, 0.8, 8.0 / 9.0, 1.0, 1.0];
    const A: [[f64; 6]; 7] = [
        [0.0; 6],
        [0.2, 0.0, 0.0, 0.0, 0.0, 0.0],
        [3.0 / 40.0, 9.0 / 40.0, 0.0, 0.0, 0.0, 0.0],
        [44.0 / 45.0, -56.0 / 15.0, 32.0 / 9.0, 0.0, 0.0, 0.0],
        [
            19372.0 / 6561.0,
            -25360.0 / 2187.0,
            64448.0 / 6561.0,
            -212.0 / 729.0,
            0.0,
            0.0,
        ],
        [
            9017.0 / 3168.0,
            -355.0 / 33.0,
            46732.0 / 5247.0,
            49.0 / 176.0,
            -5103.0 / 18656.0,
            0.0,
        ],
        [
            35.0 / 384.0,
            0.0,
            500.0 / 1113.0,
            125.0 / 192.0,
            -2187.0 / 6784.0,
            11.0 / 84.0,
        ],
    ];
    const B: [f64; 7] = [
        35.0 / 384.0,
        0.0,
        500.0 / 1113.0,
        125.0 / 192.0,
        -2187.0 / 6784.0,
        11.0 / 84.0,
        0.0,
    ];
    const E: [f64; 7] = [
        71.0 / 57600.0,
        0.0,
        -71.0 / 16695.0,
        71.0 / 1920.0,
        -17253.0 / 339200.0,
        22.0 / 525.0,
        -1.0 / 40.0,
    ];
    const RTOL: f64 = 1e-8;
    let n = y0.len();
    let span = t1 - t0;
    let mut out = Vec::with_capacity(points + 1);
    let mut y = y0.to_vec();
    let mut t = t0;
    out.push((t, y.clone()));
    let mut h = span / points as f64 / 4.0;
    let mut evals = 0usize;
    for p in 1..=points {
        let target = t0 + span * p as f64 / points as f64;
        while (target - t) * span.signum() > 1e-14 * span.abs() {
            if (t + h - target) * span.signum() > 0.0 {
                h = target - t;
            }
            let mut k: Vec<Vec<f64>> = Vec::with_capacity(7);
            for s in 0..7 {
                let ys: Vec<f64> = (0..n)
                    .map(|j| y[j] + h * (0..s).map(|q| A[s][q] * k[q][j]).sum::<f64>())
                    .collect();
                k.push(f(t + C[s] * h, &ys)?);
            }
            evals += 7;
            if evals > 2_000_000 {
                return Err("the equation needs too many steps (is it stiff?)".into());
            }
            let ynew: Vec<f64> = (0..n)
                .map(|j| y[j] + h * (0..7).map(|s| B[s] * k[s][j]).sum::<f64>())
                .collect();
            let err = ((0..n)
                .map(|j| {
                    let e = h * (0..7).map(|s| E[s] * k[s][j]).sum::<f64>();
                    let sc = RTOL * y[j].abs().max(ynew[j].abs()).max(scale[j]);
                    (e / sc).powi(2)
                })
                .sum::<f64>()
                / n as f64)
                .sqrt();
            if !err.is_finite() || ynew.iter().any(|v| !v.is_finite()) {
                h *= 0.25;
            } else if err <= 1.0 {
                t += h;
                y = ynew;
                h *= (0.9 * err.max(1e-10).powf(-0.2)).min(5.0);
            } else {
                h *= (0.9 * err.powf(-0.2)).max(0.2);
            }
            if h.abs() < 1e-14 * span.abs() {
                return Err(format!(
                    "the step became too small near t = {t} (the solution may blow up there)"
                ));
            }
        }
        t = target;
        out.push((t, y.clone()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roots() {
        let mut f = |x: f64| Ok(x * x - 2.0);
        let r = roots_in(&mut f, -3.0, 3.0, 100);
        assert_eq!(r.len(), 2);
        assert!((r[1] - 2f64.sqrt()).abs() < 1e-14);
        let mut g = |x: f64| Ok(x.cos() - x);
        assert!((root_near(&mut g, 1.0).unwrap() - 0.739_085_133_215_160_6).abs() < 1e-14);
        let mut pole = |x: f64| Ok(1.0 / x);
        assert!(roots_in(&mut pole, -1.0, 1.0, 101).is_empty());
    }

    #[test]
    fn integrals_and_derivatives() {
        let mut sq = |x: f64| Ok(x * x);
        assert!((integrate(&mut sq, 0.0, 3.0).unwrap() - 9.0).abs() < 1e-12);
        let mut s = |x: f64| Ok(x.sin());
        assert!((integrate(&mut s, 0.0, std::f64::consts::PI).unwrap() - 2.0).abs() < 1e-12);
        let mut singular = |x: f64| Ok(1.0 / x.sqrt());
        assert!((integrate(&mut singular, 0.0, 1.0).unwrap() - 2.0).abs() < 1e-6);
        let mut cube = |x: f64| Ok(x * x * x);
        assert!((derivative(&mut cube, 2.0).unwrap() - 12.0).abs() < 1e-9);
        let mut e = |x: f64| Ok(x.exp());
        assert!((derivative(&mut e, 0.0).unwrap() - 1.0).abs() < 1e-10);
    }

    /// Roots of all sizes, and many of them: every one makes the polynomial zero.
    #[test]
    fn polynomial_roots_of_any_size() {
        let from_roots = |roots: &[f64]| {
            let mut c = vec![1.0];
            for r in roots {
                c.insert(0, 0.0);
                for k in 0..c.len() - 1 {
                    c[k] -= r * c[k + 1];
                }
            }
            c.into_iter().map(Scalar::number).collect::<Vec<_>>()
        };
        for scale in [1e-20, 1e-6, 1.0, 1e3, 1e9, 1e30] {
            let want: Vec<f64> = [-3.0, -1.5, 0.5, 1.0, 2.0, 4.0, 7.0, 8.5]
                .map(|r| r * scale)
                .into();
            let got = polyroots(&from_roots(&want)).unwrap();
            assert_eq!(got.len(), want.len());
            for (g, w) in got.iter().zip(&want) {
                assert!(g.im == 0.0 && (g.re / w - 1.0).abs() < 1e-9, "{g:?} {w}");
            }
        }
        // very different sizes in one polynomial
        let want = [1e-4, 0.1, 100.0, 1e5, 1e8, 1e11];
        let got = polyroots(&from_roots(&want)).unwrap();
        for (g, w) in got.iter().zip(&want) {
            assert!(g.im == 0.0 && (g.re / w - 1.0).abs() < 1e-12, "{g:?} {w}");
        }
        // 1 + 2x + … + 400x³⁹⁹: all complex but one, in pairs, just inside the unit circle
        let c: Vec<_> = (1..=400).map(|k| Scalar::number(k as f64)).collect();
        let got = polyroots(&c).unwrap();
        assert_eq!(got.len(), 399);
        assert!(got.iter().all(|r| (0.98..1.0).contains(&r.abs())));
        for pair in got[1..].chunks(2) {
            assert!(
                pair[0].re == pair[1].re && pair[0].im == -pair[1].im,
                "{pair:?}"
            );
        }
        // repeated roots are equal, of every size; roots that only lie close together are not
        for scale in [1e-9, 1.0, 1e6] {
            for roots in [
                &[1.0, 1.0][..],
                &[2.0; 3],
                &[1.0; 6],
                &[1.0, 1.0, 2.0, 2.0, 5.0],
            ] {
                let want: Vec<f64> = roots.iter().map(|r| r * scale).collect();
                for (g, w) in polyroots(&from_roots(&want)).unwrap().iter().zip(&want) {
                    assert!(g.im == 0.0 && (g.re / w - 1.0).abs() < 1e-14, "{g:?} {w}");
                }
            }
        }
        let got = polyroots(&from_roots(&[1.0, 1.000001])).unwrap();
        assert!((got[1].re - got[0].re - 1e-6).abs() < 1e-9);
        // (x² + 1)²
        let got = polyroots(&[1.0, 0.0, 2.0, 0.0, 1.0].map(Scalar::number)).unwrap();
        assert_eq!(
            got.iter().map(|r| (r.re, r.im)).collect::<Vec<_>>(),
            [(0.0, -1.0), (0.0, -1.0), (0.0, 1.0), (0.0, 1.0)]
        );
        // zeros are exact; small complex roots stay complex
        let c = [0.0, 0.0, 6.0, -5.0, 1.0].map(Scalar::number);
        assert_eq!(polyroots(&c).unwrap()[0].re, 0.0);
        let c = [2e-24, -2e-12, 1.0].map(Scalar::number);
        assert!((polyroots(&c).unwrap()[1].im / 1e-12 - 1.0).abs() < 1e-9);
        assert!(polyroots(&[1.0, f64::INFINITY].map(Scalar::number)).is_err());
    }

    #[test]
    fn polynomial_roots() {
        // x^2 - 3x + 2 = (x-1)(x-2)
        let c: Vec<Scalar> = [2.0, -3.0, 1.0]
            .iter()
            .map(|v| Scalar::number(*v))
            .collect();
        let r = polyroots(&c).unwrap();
        assert!((r[0].re - 1.0).abs() < 1e-12 && (r[1].re - 2.0).abs() < 1e-12 && r[0].im == 0.0);
        // x^2 + 1
        let c: Vec<Scalar> = [1.0, 0.0, 1.0].iter().map(|v| Scalar::number(*v)).collect();
        let r = polyroots(&c).unwrap();
        assert!((r[0].im.abs() - 1.0).abs() < 1e-12 && r[0].re.abs() < 1e-12);
    }
}
