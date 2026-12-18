//! Exact roots of cubics and quartics with rational coefficients that have
//! no rational roots left (those are taken out first by `ops::solve`).
//!
//! - Cubic: Cardano's formula when there is one real root; with three real
//!   roots the trigonometric form `2·sqrt(−p/3)·cos(…)`, which stays real
//!   (Cardano's form would need cube roots of complex numbers there).
//! - Quartic: a biquadratic `x⁴ + p·x² + r` as a quadratic in x²; otherwise
//!   Ferrari's method through the resolvent cubic.

use super::number::Number;
use super::sym::{Sym, add, div, func, mul, neg, pow, sub};
use crate::value::Scalar;

/// The numeric value of a symbolic expression without free symbols.
pub fn value(s: &Sym) -> Option<Scalar> {
    let e = super::to_expr(s, crate::error::Span::new(0, 0));
    crate::eval::Env::new().eval(&e).ok()?.scalar()
}

fn num(n: Number) -> Sym {
    Sym::Num(n)
}

fn half() -> Sym {
    Sym::rat(1, 2)
}

fn sqrt(s: Sym) -> Sym {
    pow(s, half())
}

/// The real cube root (of a negative number too).
fn cbrt_real(s: Sym) -> Option<Sym> {
    let v = value(&s)?;
    Some(if v.re < 0.0 {
        neg(pow(neg(s), Sym::rat(1, 3)))
    } else {
        pow(s, Sym::rat(1, 3))
    })
}

/// Sort roots: real ones first by value, then complex ones by real, imaginary part.
fn sorted(mut roots: Vec<Sym>) -> Option<Vec<Sym>> {
    let mut keyed = Vec::with_capacity(roots.len());
    for r in roots.drain(..) {
        let v = value(&r)?;
        if !v.re.is_finite() || !v.im.is_finite() {
            return None;
        }
        keyed.push((v, r));
    }
    let tol = |v: &Scalar| v.im.abs() <= 1e-9 * v.re.abs().max(1.0);
    keyed.sort_by(|(a, _), (b, _)| {
        tol(b)
            .cmp(&tol(a))
            .then(a.re.total_cmp(&b.re))
            .then(a.im.total_cmp(&b.im))
    });
    Some(keyed.into_iter().map(|(_, r)| r).collect())
}

/// Roots of c[0] + c[1]·x + c[2]·x² + c[3]·x³ (c[3] ≠ 0).
pub fn cubic(c: &[Number]) -> Option<Vec<Sym>> {
    let [d, cc, b, a] = c else { return None };
    let (a, b, cc, d) = (num(*a), num(*b), num(*cc), num(*d));
    // x = t − b/(3a): t³ + p·t + q = 0
    let shift = div(b.clone(), mul(vec![Sym::int(3), a.clone()]));
    let p = div(
        sub(
            mul(vec![Sym::int(3), a.clone(), cc.clone()]),
            pow(b.clone(), Sym::int(2)),
        ),
        mul(vec![Sym::int(3), pow(a.clone(), Sym::int(2))]),
    );
    let q = div(
        add(vec![
            mul(vec![Sym::int(2), pow(b.clone(), Sym::int(3))]),
            mul(vec![Sym::int(-9), a.clone(), b.clone(), cc]),
            mul(vec![Sym::int(27), pow(a.clone(), Sym::int(2)), d]),
        ]),
        mul(vec![Sym::int(27), pow(a, Sym::int(3))]),
    );
    let pn = p.num()?;
    let qn = q.num()?;
    let disc = add(vec![
        pow(div(q.clone(), Sym::int(2)), Sym::int(2)),
        pow(div(p.clone(), Sym::int(3)), Sym::int(3)),
    ]);
    let dn = disc.num()?.to_f64();
    let ts: Vec<Sym> = if dn > 0.0 {
        let sq = sqrt(disc);
        let mq2 = neg(div(q, Sym::int(2)));
        let u = cbrt_real(add(vec![mq2.clone(), sq.clone()]))?;
        let v = cbrt_real(sub(mq2, sq))?;
        let s = add(vec![u.clone(), v.clone()]);
        let re = neg(div(s.clone(), Sym::int(2)));
        let im = mul(vec![
            div(sqrt(Sym::int(3)), Sym::int(2)),
            sub(u, v),
            Sym::var("i"),
        ]);
        vec![s, add(vec![re.clone(), im.clone()]), sub(re, im)]
    } else if dn < 0.0 && pn.to_f64() < 0.0 {
        // three real roots: t_k = 2·sqrt(−p/3)·cos(acos(3q/(2p)·sqrt(−3/p))/3 − 2πk/3)
        let r = mul(vec![Sym::int(2), sqrt(neg(div(p.clone(), Sym::int(3))))]);
        let arg = mul(vec![
            div(
                mul(vec![Sym::int(3), num(qn)]),
                mul(vec![Sym::int(2), p.clone()]),
            ),
            sqrt(div(Sym::int(-3), p)),
        ]);
        let phi = div(func("acos", vec![arg]), Sym::int(3));
        (0..3)
            .map(|k| {
                let angle = sub(phi.clone(), mul(vec![Sym::rat(2 * k, 3), Sym::var("π")]));
                mul(vec![r.clone(), func("cos", vec![angle])])
            })
            .collect()
    } else {
        return None; // a repeated root is rational: already taken out
    };
    sorted(ts.into_iter().map(|t| sub(t, shift.clone())).collect())
}

/// Roots of c[0] + c[1]·x + … + c[4]·x⁴ (c[4] ≠ 0).
pub fn quartic(c: &[Number]) -> Option<Vec<Sym>> {
    let [e, d, cc, b, a] = c else { return None };
    let a = num(*a);
    let (b, cc, d, e) = (
        div(num(*b), a.clone()),
        div(num(*cc), a.clone()),
        div(num(*d), a.clone()),
        div(num(*e), a),
    );
    // x = y − b/4: y⁴ + p·y² + q·y + r = 0
    let shift = div(b.clone(), Sym::int(4));
    let b2 = pow(b.clone(), Sym::int(2));
    let p = sub(cc.clone(), mul(vec![Sym::rat(3, 8), b2.clone()]));
    let q = add(vec![
        d.clone(),
        mul(vec![Sym::rat(-1, 2), b.clone(), cc.clone()]),
        mul(vec![Sym::rat(1, 8), pow(b.clone(), Sym::int(3))]),
    ]);
    let r = add(vec![
        e,
        mul(vec![Sym::rat(-1, 4), b.clone(), d]),
        mul(vec![Sym::rat(1, 16), b2, cc]),
        mul(vec![Sym::rat(-3, 256), pow(b, Sym::int(4))]),
    ]);
    let (pn, qn, rn) = (p.num()?, q.num()?, r.num()?);
    let ys: Vec<Sym> = if qn.is_zero() {
        // biquadratic: z = y², z² + p·z + r = 0
        let disc = sub(pow(num(pn), Sym::int(2)), mul(vec![Sym::int(4), num(rn)]));
        let sq = sqrt(disc);
        let zs = [
            div(sub(neg(num(pn)), sq.clone()), Sym::int(2)),
            div(add(vec![neg(num(pn)), sq]), Sym::int(2)),
        ];
        zs.iter()
            .flat_map(|z| [neg(sqrt(z.clone())), sqrt(z.clone())])
            .collect()
    } else {
        // Ferrari: a root m > 0 of 8m³ + 8p·m² + (2p² − 8r)·m − q² = 0
        let rc = [
            qn.mul(qn).neg(),
            Number::int(2).mul(pn).mul(pn).add(Number::int(-8).mul(rn)),
            Number::int(8).mul(pn),
            Number::int(8),
        ];
        if rc.iter().any(|n| !n.is_exact()) {
            return None;
        }
        let (rational, rest) = super::ops::rational_roots(rc.to_vec());
        let mut ms: Vec<Sym> = rational.into_iter().map(num).collect();
        match rest.len() {
            0 | 1 => {}
            3 => {
                let disc = sub(
                    pow(num(rest[1]), Sym::int(2)),
                    mul(vec![Sym::int(4), num(rest[2]), num(rest[0])]),
                );
                let sq = sqrt(disc);
                let two_a = mul(vec![Sym::int(2), num(rest[2])]);
                ms.push(div(sub(neg(num(rest[1])), sq.clone()), two_a.clone()));
                ms.push(div(add(vec![neg(num(rest[1])), sq]), two_a));
            }
            4 => ms.extend(cubic(&rest)?),
            _ => return None,
        }
        let m = ms
            .into_iter()
            .filter_map(|m| value(&m).map(|v| (v, m)))
            .filter(|(v, _)| v.im.abs() <= 1e-12 * v.re.abs().max(1.0) && v.re > 0.0)
            .max_by(|(a, _), (b, _)| a.re.total_cmp(&b.re))?
            .1;
        let s = sqrt(mul(vec![Sym::int(2), m.clone()]));
        let base = add(vec![div(p, Sym::int(2)), m]);
        let k = div(q, mul(vec![Sym::int(2), s.clone()]));
        // y² + s·y + (p/2 + m − q/(2s)) = 0 and y² − s·y + (p/2 + m + q/(2s)) = 0
        let mut out = Vec::new();
        for (bs, c0) in [
            (s.clone(), sub(base.clone(), k.clone())),
            (neg(s), add(vec![base, k])),
        ] {
            let disc = sub(pow(bs.clone(), Sym::int(2)), mul(vec![Sym::int(4), c0]));
            let sq = sqrt(disc);
            out.push(div(sub(neg(bs.clone()), sq.clone()), Sym::int(2)));
            out.push(div(add(vec![neg(bs), sq]), Sym::int(2)));
        }
        out
    };
    let roots = sorted(ys.into_iter().map(|y| sub(y, shift.clone())).collect())?;
    // Ferrari's roots can run to pages; past this length decimals read better
    let length: usize = roots
        .iter()
        .map(|r| {
            super::to_expr(r, crate::error::Span::new(0, 0))
                .to_string()
                .len()
        })
        .sum();
    (length <= MAX_LENGTH).then_some(roots)
}

/// Longest exact answer for a quartic (all roots, as text) before decimals are used.
pub const MAX_LENGTH: usize = 600;

#[cfg(test)]
mod tests {
    use super::*;

    fn check(c: &[i128], want_real: usize) {
        let nums: Vec<Number> = c.iter().map(|k| Number::int(*k)).collect();
        let roots = if c.len() == 4 {
            cubic(&nums)
        } else {
            quartic(&nums)
        }
        .unwrap_or_else(|| panic!("no exact roots for {c:?}"));
        assert_eq!(roots.len(), c.len() - 1);
        let mut real = 0;
        for r in &roots {
            let z = value(r).unwrap();
            // p(z) by Horner, in complex arithmetic
            let (mut re, mut im) = (0.0, 0.0);
            for k in c.iter().rev() {
                (re, im) = (re * z.re - im * z.im + *k as f64, re * z.im + im * z.re);
            }
            let size = c.iter().map(|k| (*k as f64).abs()).sum::<f64>()
                * z.abs().max(1.0).powi(c.len() as i32);
            assert!(
                (re * re + im * im).sqrt() <= 1e-9 * size,
                "{c:?}: {r:?} = {z:?} gives {re} + {im}i"
            );
            if z.im.abs() < 1e-9 {
                real += 1;
            }
        }
        assert_eq!(real, want_real, "{c:?}");
    }

    #[test]
    fn cubics() {
        check(&[-2, 0, 0, 1], 1); // x³ = 2
        check(&[1, -3, 0, 1], 3); // three real roots (trigonometric form)
        check(&[1, 1, 1, 2], 1);
        check(&[-1, 3, -2, 5], 1);
    }

    #[test]
    fn quartics() {
        check(&[-2, 0, 0, 0, 1], 2); // x⁴ = 2
        check(&[1, 0, -5, 0, 1], 4); // biquadratic, four real roots
        check(&[-6, 0, 1, 0, 1], 2); // x⁴ + x² − 6 = (x² + 3)(x² − 2)
        check(&[-3, -4, 1, 0, 1], 2); // Ferrari with a rational resolvent root: (x² + x + 3)(x² − x − 1)
        // Ferrari's general form is far too long to read: decimals instead
        assert!(
            quartic(&[
                Number::int(-1),
                Number::int(1),
                Number::ZERO,
                Number::ZERO,
                Number::int(1)
            ])
            .is_none()
        );
    }
}
