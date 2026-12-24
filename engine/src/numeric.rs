//! Numeric algorithms on plain `f64` functions: root finding, integration,
//! differentiation and polynomial roots. Units are handled by the caller.

use crate::value::Scalar;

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

/// Roots of `c[0] + c[1]·x + … + c[n]·xⁿ` (Durand–Kerner), sorted by real then imaginary part.
pub fn polyroots(coeffs: &[Scalar]) -> Result<Vec<Scalar>, String> {
    let mut c: Vec<Scalar> = coeffs.iter().map(|s| Scalar::complex(s.re, s.im)).collect();
    while c.last().is_some_and(Scalar::is_zero) {
        c.pop();
    }
    let n = c.len().saturating_sub(1);
    if n == 0 {
        return Err("polyroots needs a polynomial of degree 1 or more".into());
    }
    let lead = c[n];
    let c: Vec<Scalar> = c
        .iter()
        .map(|x| x.div(lead).expect("nonzero lead"))
        .collect();
    let eval = |z: Scalar| {
        c.iter().rev().fold(Scalar::number(0.0), |acc, k| {
            acc.mul(z).add(*k).expect("unitless")
        })
    };
    let seed = Scalar::complex(0.4, 0.9);
    let mut z: Vec<Scalar> = (0..n)
        .map(|k| seed.pow(Scalar::number(k as f64)).expect("power"))
        .collect();
    for _ in 0..1000 {
        let mut change = 0.0f64;
        for i in 0..n {
            crate::stop::check()?;
            let mut den = Scalar::number(1.0);
            for j in 0..n {
                if i != j {
                    den = den.mul(z[i].sub(z[j]).expect("unitless"));
                }
            }
            let Ok(step) = eval(z[i]).div(den) else {
                continue;
            };
            z[i] = z[i].sub(step).expect("unitless");
            change = change.max(step.abs() / z[i].abs().max(1.0));
        }
        if change < 1e-15 {
            break;
        }
    }
    let mut out: Vec<Scalar> = z
        .into_iter()
        .map(|r| {
            let r = r.cleaned();
            // snap tiny imaginary parts of real roots
            if r.im.abs() <= 1e-10 * r.abs().max(1.0) {
                Scalar::number(r.re)
            } else {
                r
            }
        })
        .collect();
    out.sort_by(|p, q| {
        p.im.abs()
            .total_cmp(&q.im.abs())
            .then(p.re.total_cmp(&q.re))
            .then(p.im.total_cmp(&q.im))
    });
    Ok(out)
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
