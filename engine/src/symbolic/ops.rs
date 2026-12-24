//! Symbolic operations: expand, substitute, differentiate, integrate,
//! factor and solve (polynomials).

use super::number::{Number, gcd};
use super::sym::{Sym, add, div, func, mul, neg, pow, split_coeff, sub};

const CONSTANTS: [&str; 3] = ["π", "e", "i"];

/// True if `x` does not occur in `s`.
pub fn free_of(s: &Sym, x: &str) -> bool {
    match s {
        Sym::Num(_) => true,
        Sym::Var(v) => v != x,
        Sym::Add(ts) | Sym::Mul(ts) | Sym::Func(_, ts) => ts.iter().all(|t| free_of(t, x)),
        Sym::Pow(b, e) => free_of(b, x) && free_of(e, x),
    }
}

/// Free symbols in order of appearance (constants π, e, i excluded).
pub fn free_vars(s: &Sym) -> Vec<String> {
    fn walk(s: &Sym, out: &mut Vec<String>) {
        match s {
            Sym::Num(_) => {}
            Sym::Var(v) => {
                if !CONSTANTS.contains(&v.as_str()) && !out.contains(v) {
                    out.push(v.clone());
                }
            }
            Sym::Add(ts) | Sym::Mul(ts) | Sym::Func(_, ts) => ts.iter().for_each(|t| walk(t, out)),
            Sym::Pow(b, e) => {
                walk(b, out);
                walk(e, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(s, &mut out);
    out
}

/// Rebuild `s` bottom-up through the simplifying constructors; `f` may replace a node.
pub fn map_sym(s: &Sym, f: &dyn Fn(&Sym) -> Option<Sym>) -> Sym {
    if let Some(r) = f(s) {
        return r;
    }
    match s {
        Sym::Add(ts) => add(ts.iter().map(|t| map_sym(t, f)).collect()),
        Sym::Mul(ts) => mul(ts.iter().map(|t| map_sym(t, f)).collect()),
        Sym::Pow(b, e) => pow(map_sym(b, f), map_sym(e, f)),
        Sym::Func(n, ts) => func(n, ts.iter().map(|t| map_sym(t, f)).collect()),
        other => other.clone(),
    }
}

pub fn substitute(s: &Sym, x: &str, v: &Sym) -> Sym {
    map_sym(s, &|n| {
        matches!(n, Sym::Var(name) if name == x).then(|| v.clone())
    })
}

/// Multiply out products and whole powers of sums: `(x + 1)^2 → x² + 2x + 1`.
pub fn expand(s: &Sym) -> Sym {
    // the result is not used then (see `stop`)
    if crate::stop::requested() {
        return s.clone();
    }
    match s {
        Sym::Add(ts) => add(ts.iter().map(expand).collect()),
        Sym::Mul(fs) => {
            let mut acc = vec![Sym::int(1)];
            for f in fs.iter().map(expand) {
                let terms = match f {
                    Sym::Add(ts) => ts,
                    f => vec![f],
                };
                if acc.len() * terms.len() > 20_000 {
                    return s.clone();
                }
                acc = acc
                    .iter()
                    .flat_map(|a| terms.iter().map(move |t| mul(vec![a.clone(), t.clone()])))
                    .collect();
            }
            add(acc)
        }
        Sym::Pow(b, e) => {
            let b = expand(b);
            match (e.num().and_then(Number::as_integer), &b) {
                (Some(n), Sym::Add(_)) if (2..=40).contains(&n) => {
                    expand(&Sym::Mul(vec![b; n as usize]))
                }
                _ => pow(b, expand(e)),
            }
        }
        Sym::Func(n, args) => func(n, args.iter().map(expand).collect()),
        other => other.clone(),
    }
}

fn ln(u: Sym) -> Sym {
    func("ln", vec![u])
}

/// Symbolic derivative d s / d x.
pub fn diff(s: &Sym, x: &str) -> Result<Sym, String> {
    Ok(match s {
        _ if free_of(s, x) => Sym::int(0),
        Sym::Var(_) => Sym::int(1),
        Sym::Add(ts) => add(ts.iter().map(|t| diff(t, x)).collect::<Result<_, _>>()?),
        Sym::Mul(fs) => {
            let mut terms = Vec::new();
            for i in 0..fs.len() {
                let mut parts = fs.clone();
                parts[i] = diff(&fs[i], x)?;
                terms.push(mul(parts));
            }
            add(terms)
        }
        Sym::Pow(b, e) => {
            let (b, e) = ((**b).clone(), (**e).clone());
            if free_of(&e, x) {
                mul(vec![
                    e.clone(),
                    pow(b.clone(), add(vec![e, Sym::int(-1)])),
                    diff(&b, x)?,
                ])
            } else if free_of(&b, x) {
                mul(vec![s.clone(), ln(b), diff(&e, x)?])
            } else {
                let inner = add(vec![
                    mul(vec![diff(&e, x)?, ln(b.clone())]),
                    mul(vec![e, diff(&b, x)?, pow(b, Sym::int(-1))]),
                ]);
                mul(vec![s.clone(), inner])
            }
        }
        Sym::Func(name, args) if args.len() == 1 => {
            let u = args[0].clone();
            let du = diff(&u, x)?;
            let sq = |v: Sym| pow(v, Sym::int(2));
            let outer = match name.as_str() {
                "sin" => func("cos", vec![u]),
                "cos" => neg(func("sin", vec![u])),
                "tan" => pow(func("cos", vec![u]), Sym::int(-2)),
                "ln" => pow(u, Sym::int(-1)),
                "log" => pow(mul(vec![u, ln(Sym::int(10))]), Sym::int(-1)),
                "asin" => pow(sub(Sym::int(1), sq(u)), Sym::rat(-1, 2)),
                "acos" => neg(pow(sub(Sym::int(1), sq(u)), Sym::rat(-1, 2))),
                "atan" => pow(add(vec![Sym::int(1), sq(u)]), Sym::int(-1)),
                "sinh" => func("cosh", vec![u]),
                "cosh" => func("sinh", vec![u]),
                "tanh" => pow(func("cosh", vec![u]), Sym::int(-2)),
                "abs" => func("sign", vec![u]),
                _ => return Err(format!("cannot differentiate {name} symbolically")),
            };
            mul(vec![outer, du])
        }
        Sym::Func(name, _) => return Err(format!("cannot differentiate {name} symbolically")),
        Sym::Num(_) => Sym::int(0),
    })
}

/// Power of `x` in one term and the rest: `3·a·x²` → (2, 3·a).
fn term_degree(t: &Sym, x: &str) -> Option<(usize, Sym)> {
    let xpow = |f: &Sym| -> Option<usize> {
        match f {
            Sym::Var(v) if v == x => Some(1),
            Sym::Pow(b, e) if matches!(&**b, Sym::Var(v) if v == x) => e
                .num()
                .and_then(Number::as_integer)
                .filter(|n| (1..=1000).contains(n))
                .map(|n| n as usize),
            _ => None,
        }
    };
    if free_of(t, x) {
        return Some((0, t.clone()));
    }
    if let Some(d) = xpow(t) {
        return Some((d, Sym::int(1)));
    }
    let Sym::Mul(fs) = t else { return None };
    let mut degree = 0;
    let mut rest = Vec::new();
    for f in fs {
        match xpow(f) {
            Some(d) => degree += d,
            None if free_of(f, x) => rest.push(f.clone()),
            None => return None,
        }
    }
    Some((degree, mul(rest)))
}

/// Coefficients `c[k]` of `xᵏ` if `s` is a polynomial in `x` (after expanding).
pub fn poly_coeffs(s: &Sym, x: &str) -> Option<Vec<Sym>> {
    let e = expand(s);
    let terms = match e {
        Sym::Add(ts) => ts,
        t => vec![t],
    };
    let mut c: Vec<Vec<Sym>> = Vec::new();
    for t in &terms {
        let (d, k) = term_degree(t, x)?;
        if c.len() <= d {
            c.resize(d + 1, Vec::new());
        }
        c[d].push(k);
    }
    let mut c: Vec<Sym> = c.into_iter().map(add).collect();
    while c.len() > 1 && c.last().is_some_and(Sym::is_zero) {
        c.pop();
    }
    if c.is_empty() {
        c.push(Sym::int(0));
    }
    Some(c)
}

fn from_coeffs(c: &[Sym], x: &str) -> Sym {
    add(c
        .iter()
        .enumerate()
        .map(|(k, ck)| mul(vec![ck.clone(), pow(Sym::var(x), Sym::int(k as i128))]))
        .collect())
}

fn exact(c: &[Sym]) -> Option<Vec<Number>> {
    c.iter().map(|s| s.num().filter(|n| n.is_exact())).collect()
}

fn horner(c: &[Number], x: Number) -> Number {
    c.iter()
        .rev()
        .fold(Number::ZERO, |acc, k| acc.mul(x).add(*k))
}

/// Divide by `(x − r)` (r a root): quotient coefficients.
fn deflate(c: &[Number], r: Number) -> Vec<Number> {
    let n = c.len() - 1;
    let mut q = vec![Number::ZERO; n];
    let mut carry = Number::ZERO;
    for k in (1..=n).rev() {
        carry = c[k].add(carry.mul(r));
        q[k - 1] = carry;
    }
    q
}

fn divisors(n: i128) -> Vec<i128> {
    let n = n.abs();
    if n == 0 {
        return vec![1];
    }
    let mut out = Vec::new();
    let mut d = 1;
    while d * d <= n && d <= 2_000_000 && !crate::stop::requested() {
        if n % d == 0 {
            out.push(d);
            out.push(n / d);
        }
        d += 1;
    }
    out
}

/// Rational roots of an exact polynomial (with multiplicity), and what is left.
pub(crate) fn rational_roots(mut c: Vec<Number>) -> (Vec<Number>, Vec<Number>) {
    let mut roots = Vec::new();
    'search: while c.len() > 1 {
        if c[0].is_zero() {
            roots.push(Number::ZERO);
            c.remove(0);
            continue;
        }
        // scale to whole numbers to list candidates p/q (p | a0, q | an)
        let lcm = c.iter().fold(1i128, |l, k| match k {
            Number::Rat(_, q) => (l / gcd(l, *q)).saturating_mul(*q),
            Number::Float(_) => l,
        });
        let int = |k: Number| match k {
            Number::Rat(p, q) => p.saturating_mul(lcm / q),
            Number::Float(_) => 0,
        };
        let (a0, an) = (int(c[0]), int(*c.last().expect("non-empty")));
        for p in divisors(a0) {
            if crate::stop::requested() {
                break;
            }
            for q in divisors(an) {
                for r in [Number::rat(p, q), Number::rat(-p, q)] {
                    if horner(&c, r).is_zero() {
                        roots.push(r);
                        c = deflate(&c, r);
                        continue 'search;
                    }
                }
            }
        }
        break;
    }
    (roots, c)
}

/// Roots of `a x² + b x + c` by the quadratic formula.
fn quadratic(a: Sym, b: Sym, c: Sym) -> Vec<Sym> {
    let d = sub(
        pow(b.clone(), Sym::int(2)),
        mul(vec![Sym::int(4), a.clone(), c]),
    );
    let two_a = mul(vec![Sym::int(2), a]);
    if d.is_zero() {
        return vec![div(neg(b), two_a)];
    }
    let sq = pow(d, Sym::rat(1, 2));
    vec![
        div(sub(neg(b.clone()), sq.clone()), two_a.clone()),
        div(add(vec![neg(b), sq]), two_a),
    ]
}

/// Denominators of a term that contain `x`, as (base, power): `3/(x·(x+1)²)` → [(x, 1), (x+1, 2)].
fn denominators(t: &Sym, x: &str) -> Vec<(Sym, Sym)> {
    let fs = match t {
        Sym::Mul(fs) => fs.clone(),
        t => vec![t.clone()],
    };
    fs.into_iter()
        .filter_map(|f| match f {
            Sym::Pow(b, e) if !free_of(&b, x) && e.num().is_some_and(Number::is_negative) => {
                Some((*b, neg(*e)))
            }
            _ => None,
        })
        .collect()
}

/// Clear denominators that contain `x`: `1/x − 2 = 0` ⇒ `1 − 2x = 0`.
/// Roots that make a denominator zero are removed later by [`solve`].
fn clear_denominators(f: Sym, x: &str) -> (Sym, Vec<Sym>) {
    let terms = match &f {
        Sym::Add(ts) => ts.clone(),
        t => vec![t.clone()],
    };
    let mut dens: Vec<(Sym, Sym)> = Vec::new();
    for t in &terms {
        for (b, e) in denominators(t, x) {
            match dens.iter_mut().find(|(db, _)| *db == b) {
                Some((_, de)) if de.num().map(Number::to_f64) < e.num().map(Number::to_f64) => {
                    *de = e
                }
                Some(_) => {}
                None => dens.push((b, e)),
            }
        }
    }
    if dens.is_empty() {
        return (f, Vec::new());
    }
    let factor: Vec<Sym> = dens
        .iter()
        .map(|(b, e)| pow(b.clone(), e.clone()))
        .collect();
    let cleared = add(terms
        .into_iter()
        .map(|t| {
            expand(&mul(std::iter::once(t)
                .chain(factor.iter().cloned())
                .collect()))
        })
        .collect());
    (cleared, dens.into_iter().map(|(b, _)| b).collect())
}

/// Solutions of `f = 0` (or `a == b`) for `x`: exact for polynomials of degree ≤ 2,
/// and for higher degrees with rational roots; numeric for the rest.
pub fn solve(f: &Sym, x: &str) -> Result<Vec<Sym>, String> {
    let f = match f {
        Sym::Func(n, a) if n == "eq" && a.len() == 2 => sub(a[0].clone(), a[1].clone()),
        f => f.clone(),
    };
    let (f, dens) = clear_denominators(f, x);
    let roots = solve_poly(&f, x)?;
    // drop roots that make a denominator zero
    let roots: Vec<Sym> = roots
        .into_iter()
        .filter(|r| !dens.iter().any(|d| substitute(d, x, r).is_zero()))
        .collect();
    if roots.is_empty() {
        return Err("no solution: every root makes a denominator zero".into());
    }
    Ok(roots)
}

fn solve_poly(f: &Sym, x: &str) -> Result<Vec<Sym>, String> {
    let c = poly_coeffs(f, x).ok_or_else(|| {
        format!("can only solve polynomial equations in {x} symbolically — use solve(f, {x}, a, b) with '='")
    })?;
    match c.len() {
        1 if c[0].is_zero() => return Err(format!("every {x} is a solution")),
        1 => return Err(format!("{x} does not appear, so there is no solution")),
        2 => return Ok(vec![div(neg(c[0].clone()), c[1].clone())]),
        _ => {}
    }
    if let Some(nums) = exact(&c) {
        let (mut roots, rest) = rational_roots(nums);
        roots.sort_by(|a, b| a.to_f64().total_cmp(&b.to_f64()));
        roots.dedup();
        let mut out: Vec<Sym> = roots.into_iter().map(Sym::Num).collect();
        let exact_roots = match rest.len() {
            4 => super::exact::cubic(&rest),
            5 => super::exact::quartic(&rest),
            _ => None,
        };
        let rest: Vec<Sym> = rest.into_iter().map(Sym::Num).collect();
        match rest.len() {
            0 | 1 => {}
            _ if exact_roots.is_some() => out.extend(exact_roots.unwrap_or_default()),
            2 => out.push(div(neg(rest[0].clone()), rest[1].clone())),
            3 => out.extend(
                quadratic(rest[2].clone(), rest[1].clone(), rest[0].clone())
                    .iter()
                    .map(expand),
            ),
            _ => {
                let coeffs: Vec<crate::value::Scalar> = rest
                    .iter()
                    .map(|s| crate::value::Scalar::number(s.num().expect("number").to_f64()))
                    .collect();
                for r in crate::numeric::polyroots(&coeffs)? {
                    let re = Sym::Num(Number::Float(r.re));
                    out.push(if r.im == 0.0 {
                        re
                    } else {
                        add(vec![
                            re,
                            mul(vec![Sym::Num(Number::Float(r.im)), Sym::var("i")]),
                        ])
                    });
                }
            }
        }
        return Ok(out);
    }
    if c.len() == 3 {
        return Ok(quadratic(c[2].clone(), c[1].clone(), c[0].clone()));
    }
    Err(format!(
        "cannot solve degree {} with symbolic coefficients — use solve(f, {x}, a, b) with '='",
        c.len() - 1
    ))
}

/// Factor a polynomial in one variable over the rationals (`x² − 1 → (x − 1)·(x + 1)`);
/// otherwise take out common factors (`2a·x + 4a → 2a·(x + 2)`).
pub fn factor(f: &Sym) -> Sym {
    let vars = free_vars(f);
    if vars.len() == 1
        && let Some(r) = factor_poly(f, &vars[0])
    {
        return r;
    }
    common_factor(f)
}

fn factor_poly(f: &Sym, x: &str) -> Option<Sym> {
    let c = exact(&poly_coeffs(f, x)?)?;
    if c.len() < 3 {
        return None;
    }
    let lead = *c.last()?;
    let monic: Vec<Number> = c
        .iter()
        .map(|k| k.div(lead).expect("nonzero lead"))
        .collect();
    let (roots, rest) = rational_roots(monic);
    if roots.is_empty() {
        return None;
    }
    let mut constant = lead;
    let mut factors = Vec::new();
    for r in roots {
        // (x − p/q) = (q·x − p)/q
        let (p, q) = match r {
            Number::Rat(p, q) => (p, q),
            Number::Float(_) => return None,
        };
        constant = constant.div(Number::int(q))?;
        factors.push(sub(mul(vec![Sym::int(q), Sym::var(x)]), Sym::int(p)));
    }
    if rest.len() > 1 {
        factors.push(from_coeffs(
            &rest.into_iter().map(Sym::Num).collect::<Vec<_>>(),
            x,
        ));
    }
    factors.push(Sym::Num(constant));
    Some(mul(factors))
}

fn common_factor(f: &Sym) -> Sym {
    let Sym::Add(ts) = f else { return f.clone() };
    // gcd of the numeric coefficients
    let mut num_gcd = 0i128;
    let mut den_lcm = 1i128;
    let mut exact = true;
    for t in ts {
        match split_coeff(t.clone()).0 {
            Number::Rat(p, q) => {
                num_gcd = gcd(num_gcd, p);
                den_lcm = (den_lcm / gcd(den_lcm, q)).saturating_mul(q);
            }
            Number::Float(_) => exact = false,
        }
    }
    let mut common = vec![if exact && num_gcd > 1 || den_lcm > 1 {
        Sym::rat(num_gcd.max(1), den_lcm)
    } else {
        Sym::int(1)
    }];
    // symbols that appear in every term, to their smallest whole power
    let factors_of = |t: &Sym| -> Vec<(Sym, i128)> {
        let fs = match split_coeff(t.clone()).1 {
            Sym::Mul(fs) => fs,
            f => vec![f],
        };
        fs.into_iter()
            .filter_map(|f| match f {
                Sym::Pow(b, e) => e
                    .num()
                    .and_then(Number::as_integer)
                    .filter(|n| *n > 0)
                    .map(|n| (*b, n)),
                Sym::Num(_) => None,
                f => Some((f, 1)),
            })
            .collect()
    };
    for (base, _) in factors_of(&ts[0]) {
        let min = ts
            .iter()
            .map(|t| {
                factors_of(t)
                    .into_iter()
                    .find(|(b, _)| *b == base)
                    .map_or(0, |(_, n)| n)
            })
            .min();
        if let Some(n) = min.filter(|n| *n > 0) {
            common.push(pow(base, Sym::int(n)));
        }
    }
    let common = mul(common);
    if common.is_one() {
        return f.clone();
    }
    let inner = add(ts.iter().map(|t| div(t.clone(), common.clone())).collect());
    match common {
        Sym::Mul(mut fs) => {
            fs.push(inner);
            Sym::Mul(fs)
        }
        c => Sym::Mul(vec![c, inner]),
    }
}

/// `a` if `u = a·x + b` with `a ≠ 0` free of `x`.
fn linear(u: &Sym, x: &str) -> Option<Sym> {
    let c = poly_coeffs(u, x)?;
    (c.len() == 2).then(|| c[1].clone())
}

fn integrate_direct(f: &Sym, x: &str) -> Option<Sym> {
    if free_of(f, x) {
        return Some(mul(vec![f.clone(), Sym::var(x)]));
    }
    match f {
        Sym::Add(ts) => Some(add(ts
            .iter()
            .map(|t| integrate_direct(t, x))
            .collect::<Option<_>>()?)),
        Sym::Mul(fs) => {
            let (consts, vars): (Vec<Sym>, Vec<Sym>) =
                fs.iter().cloned().partition(|g| free_of(g, x));
            if consts.is_empty() || vars.is_empty() {
                return None;
            }
            let inner = integrate_direct(&mul(vars), x)?;
            Some(mul(consts.into_iter().chain([inner]).collect()))
        }
        Sym::Var(_) => Some(div(pow(f.clone(), Sym::int(2)), Sym::int(2))),
        Sym::Pow(b, e) if free_of(e, x) => {
            let a = linear(b, x)?;
            if e.num().is_some_and(|n| n == Number::int(-1)) {
                return Some(div(ln((**b).clone()), a));
            }
            let e1 = add(vec![(**e).clone(), Sym::int(1)]);
            Some(div(pow((**b).clone(), e1.clone()), mul(vec![a, e1])))
        }
        Sym::Pow(b, e) if free_of(b, x) => {
            let a = linear(e, x)?;
            Some(div(f.clone(), mul(vec![a, ln((**b).clone())])))
        }
        Sym::Func(name, args) if args.len() == 1 => {
            let u = args[0].clone();
            let a = linear(&u, x)?;
            let r = match name.as_str() {
                "sin" => neg(func("cos", vec![u])),
                "cos" => func("sin", vec![u]),
                "sinh" => func("cosh", vec![u]),
                "cosh" => func("sinh", vec![u]),
                _ => return None,
            };
            Some(div(r, a))
        }
        _ => None,
    }
}

/// Antiderivative ∫ f dx for polynomials, powers and simple elementary functions
/// of a linear argument.
pub fn integrate(f: &Sym, x: &str) -> Result<Sym, String> {
    integrate_direct(f, x)
        .or_else(|| integrate_direct(&expand(f), x))
        .ok_or_else(|| {
            format!("cannot integrate this symbolically — use integral(f, {x}, a, b) with '='")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn x() -> Sym {
        Sym::var("x")
    }

    #[test]
    fn expand_and_diff() {
        // (x + 1)^2 = x² + 2x + 1
        let e = expand(&pow(add(vec![x(), Sym::int(1)]), Sym::int(2)));
        assert_eq!(
            e,
            add(vec![
                pow(x(), Sym::int(2)),
                mul(vec![Sym::int(2), x()]),
                Sym::int(1)
            ])
        );
        // d/dx x³ = 3x²
        assert_eq!(
            diff(&pow(x(), Sym::int(3)), "x").unwrap(),
            mul(vec![Sym::int(3), pow(x(), Sym::int(2))])
        );
        // d/dx e^(2x) = 2·e^(2x)
        let f = pow(Sym::var("e"), mul(vec![Sym::int(2), x()]));
        assert_eq!(diff(&f, "x").unwrap(), mul(vec![Sym::int(2), f]));
    }

    #[test]
    fn solving() {
        // x² - 5x + 6 = 0 → 2, 3
        let f = add(vec![
            pow(x(), Sym::int(2)),
            mul(vec![Sym::int(-5), x()]),
            Sym::int(6),
        ]);
        assert_eq!(solve(&f, "x").unwrap(), vec![Sym::int(2), Sym::int(3)]);
        // 2x - 1 = 0 → 1/2
        assert_eq!(
            solve(&sub(mul(vec![Sym::int(2), x()]), Sym::int(1)), "x").unwrap(),
            vec![Sym::rat(1, 2)]
        );
    }

    #[test]
    fn factoring() {
        // x² - 1 = (x - 1)(x + 1)
        let f = sub(pow(x(), Sym::int(2)), Sym::int(1));
        let got = factor(&f);
        assert_eq!(expand(&got), f);
        assert!(matches!(got, Sym::Mul(ref fs) if fs.len() == 2), "{got:?}");
    }
}
