//! Symbolic expressions in canonical form.
//!
//! Subtraction is `a + (-1)·b`, division is `a·b^-1`, sums and products are
//! flat and sorted. The constructors [`add`], [`mul`], [`pow`] and [`func`]
//! simplify as they build: numbers are combined exactly, like terms are
//! collected (`2x + 3x → 5x`), equal bases are merged (`x·x² → x³`), and
//! trivial cases vanish (`x^0 → 1`, `x·1 → x`, `ln(e) → 1`, `i² → −1`).

use super::number::{Number, extract_power};
use std::cmp::Ordering;

#[derive(Clone, Debug, PartialEq)]
pub enum Sym {
    Num(Number),
    /// A free symbol, a unit, or one of the constants `π`, `e`, `i`.
    Var(String),
    Add(Vec<Sym>),
    Mul(Vec<Sym>),
    Pow(Box<Sym>, Box<Sym>),
    /// A function call such as `sin(x)`; `eq(a, b)` is the equation `a == b`.
    Func(String, Vec<Sym>),
}

impl Sym {
    pub fn int(n: i128) -> Sym {
        Sym::Num(Number::int(n))
    }

    pub fn rat(p: i128, q: i128) -> Sym {
        Sym::Num(Number::rat(p, q))
    }

    pub fn var(name: &str) -> Sym {
        Sym::Var(name.to_string())
    }

    pub fn num(&self) -> Option<Number> {
        match self {
            Sym::Num(n) => Some(*n),
            _ => None,
        }
    }

    pub fn is_zero(&self) -> bool {
        self.num().is_some_and(Number::is_zero)
    }

    pub fn is_one(&self) -> bool {
        self.num().is_some_and(Number::is_one)
    }
}

fn rank(s: &Sym) -> u8 {
    match s {
        Sym::Num(_) => 0,
        Sym::Var(_) => 1,
        Sym::Func(..) => 2,
        Sym::Pow(..) => 3,
        Sym::Mul(_) => 4,
        Sym::Add(_) => 5,
    }
}

/// Total order used to sort terms and factors into canonical form.
pub fn cmp(a: &Sym, b: &Sym) -> Ordering {
    rank(a).cmp(&rank(b)).then_with(|| match (a, b) {
        (Sym::Num(x), Sym::Num(y)) => x.to_f64().total_cmp(&y.to_f64()),
        (Sym::Var(x), Sym::Var(y)) => x.cmp(y),
        (Sym::Func(f, xs), Sym::Func(g, ys)) => f.cmp(g).then_with(|| cmp_list(xs, ys)),
        (Sym::Pow(b1, e1), Sym::Pow(b2, e2)) => cmp(b1, b2).then_with(|| cmp(e1, e2)),
        (Sym::Mul(xs), Sym::Mul(ys)) | (Sym::Add(xs), Sym::Add(ys)) => cmp_list(xs, ys),
        _ => Ordering::Equal,
    })
}

fn cmp_list(a: &[Sym], b: &[Sym]) -> Ordering {
    for (x, y) in a.iter().zip(b) {
        let o = cmp(x, y);
        if o != Ordering::Equal {
            return o;
        }
    }
    a.len().cmp(&b.len())
}

pub fn neg(a: Sym) -> Sym {
    mul(vec![Sym::int(-1), a])
}

pub fn sub(a: Sym, b: Sym) -> Sym {
    add(vec![a, neg(b)])
}

pub fn div(a: Sym, b: Sym) -> Sym {
    mul(vec![a, pow(b, Sym::int(-1))])
}

/// Numeric coefficient and the rest of a term: `3·x·y` → (3, x·y).
pub fn split_coeff(t: Sym) -> (Number, Sym) {
    match t {
        Sym::Num(n) => (n, Sym::int(1)),
        Sym::Mul(mut fs) if matches!(fs.first(), Some(Sym::Num(_))) => {
            let Sym::Num(c) = fs.remove(0) else {
                unreachable!()
            };
            let rest = if fs.len() == 1 {
                fs.pop().expect("one factor")
            } else {
                Sym::Mul(fs)
            };
            (c, rest)
        }
        t => (Number::ONE, t),
    }
}

fn with_coeff(c: Number, rest: Sym) -> Sym {
    if c.is_one() {
        return rest;
    }
    match rest {
        Sym::Mul(mut fs) => {
            fs.insert(0, Sym::Num(c));
            Sym::Mul(fs)
        }
        r if r.is_one() => Sym::Num(c),
        r => Sym::Mul(vec![Sym::Num(c), r]),
    }
}

pub fn add(terms: Vec<Sym>) -> Sym {
    let mut constant = Number::ZERO;
    let mut groups: Vec<(Sym, Number)> = Vec::new();
    let mut stack = terms;
    while let Some(t) = stack.pop() {
        // many different terms take long; the result is not used then (see `stop`)
        if crate::stop::requested() {
            break;
        }
        match t {
            Sym::Add(ts) => stack.extend(ts),
            Sym::Num(n) => constant = constant.add(n),
            t => {
                let (c, rest) = split_coeff(t);
                match groups.iter_mut().find(|(r, _)| *r == rest) {
                    Some((_, k)) => *k = k.add(c),
                    None => groups.push((rest, c)),
                }
            }
        }
    }
    let mut out: Vec<Sym> = groups
        .into_iter()
        .filter(|(_, c)| !c.is_zero())
        .map(|(r, c)| with_coeff(c, r))
        .collect();
    out.sort_by(cmp);
    if !constant.is_zero() {
        out.insert(0, Sym::Num(constant));
    }
    match out.len() {
        0 => Sym::Num(constant),
        1 => out.pop().expect("one term"),
        _ => Sym::Add(out),
    }
}

fn split_pow(f: Sym) -> (Sym, Sym) {
    match f {
        Sym::Pow(b, e) => (*b, *e),
        f => (f, Sym::int(1)),
    }
}

pub fn mul(factors: Vec<Sym>) -> Sym {
    let mut coef = Number::ONE;
    let mut groups: Vec<(Sym, Vec<Sym>)> = Vec::new();
    let mut stack = factors;
    while let Some(f) = stack.pop() {
        match f {
            Sym::Mul(fs) => stack.extend(fs),
            Sym::Num(n) => coef = coef.mul(n),
            f => {
                let (b, e) = split_pow(f);
                match groups.iter_mut().find(|(gb, _)| *gb == b) {
                    Some((_, es)) => es.push(e),
                    None => groups.push((b, vec![e])),
                }
            }
        }
    }
    if coef.is_zero() {
        return Sym::Num(coef);
    }
    let mut out = Vec::new();
    for (b, mut es) in groups {
        let e = if es.len() == 1 {
            es.pop().expect("one exponent")
        } else {
            add(es)
        };
        match pow(b, e) {
            Sym::Num(n) => coef = coef.mul(n),
            Sym::Mul(fs) => {
                for f in fs {
                    match f {
                        Sym::Num(n) => coef = coef.mul(n),
                        f => out.push(f),
                    }
                }
            }
            p => out.push(p),
        }
    }
    // Merging can expose equal bases again (√8·√2 → 2·√2·√2): combine once more.
    let base = |f: &Sym| match f {
        Sym::Pow(b, _) => (**b).clone(),
        f => f.clone(),
    };
    let has_dupes = out
        .iter()
        .enumerate()
        .any(|(i, f)| out[i + 1..].iter().any(|g| base(f) == base(g)));
    if has_dupes {
        out.push(Sym::Num(coef));
        return mul(out);
    }
    if coef.is_zero() {
        return Sym::Num(coef);
    }
    out.sort_by(cmp);
    match (out.len(), coef.is_one()) {
        (0, _) => Sym::Num(coef),
        (1, true) => out.pop().expect("one factor"),
        (_, true) => Sym::Mul(out),
        _ => {
            out.insert(0, Sym::Num(coef));
            Sym::Mul(out)
        }
    }
}

pub fn pow(b: Sym, e: Sym) -> Sym {
    if e.is_zero() {
        return Sym::int(1);
    }
    if e.is_one() || b.is_one() {
        return b;
    }
    match (&b, &e) {
        (Sym::Num(x), Sym::Num(n)) => {
            if let Some(r) = pow_num(*x, *n) {
                return r;
            }
        }
        (Sym::Pow(b0, e0), Sym::Num(n)) if n.is_integer() => {
            return pow((**b0).clone(), mul(vec![(**e0).clone(), e.clone()]));
        }
        (Sym::Mul(fs), Sym::Num(n)) if n.is_integer() => {
            return mul(fs.iter().map(|f| pow(f.clone(), e.clone())).collect());
        }
        (Sym::Var(v), Sym::Num(n)) if v == "i" && n.is_integer() => {
            return match n.as_integer().expect("integer").rem_euclid(4) {
                0 => Sym::int(1),
                1 => b,
                2 => Sym::int(-1),
                _ => Sym::Mul(vec![Sym::int(-1), b]),
            };
        }
        (Sym::Var(v), Sym::Func(f, a)) if v == "e" && f == "ln" && a.len() == 1 => {
            return a[0].clone();
        }
        // Euler: e^(k·i·π) for whole or half k
        (Sym::Var(v), Sym::Mul(fs))
            if v == "e" && fs.contains(&Sym::var("i")) && fs.contains(&Sym::var("π")) =>
        {
            let k = match fs.len() {
                2 => Some(Number::ONE),
                3 => fs[0].num(),
                _ => None,
            };
            if let Some(k) = k
                .map(|k| k.mul(Number::int(2)))
                .and_then(Number::as_integer)
            {
                return pow(Sym::var("i"), Sym::int(k));
            }
        }
        _ => {}
    }
    if b.is_zero() && e.num().is_some_and(|n| !n.is_negative()) {
        return Sym::int(0);
    }
    Sym::Pow(Box::new(b), Box::new(e))
}

/// Exact powers of numbers: `2^10`, `(4/9)^(1/2) → 2/3`, `8^(1/2) → 2·√2`, `(-4)^(1/2) → 2i`.
/// `None` keeps the power as it is.
fn pow_num(x: Number, n: Number) -> Option<Sym> {
    if let Some(k) = n.as_integer() {
        return x.pow_int(k).map(Sym::Num);
    }
    let (Number::Rat(p, q), Number::Rat(a, b)) = (n, x) else {
        let v = x.to_f64().powf(n.to_f64());
        return v.is_finite().then_some(Sym::Num(Number::Float(v)));
    };
    if a < 0 {
        // (-a)^(p/2) · i^p; other roots of negative numbers stay as they are
        return (q == 2).then(|| {
            mul(vec![
                pow(Sym::rat(-a, b), Sym::rat(p, q)),
                pow(Sym::var("i"), Sym::int(p)),
            ])
        });
    }
    let whole = p.div_euclid(q);
    let r = p.rem_euclid(q);
    let k = u32::try_from(q).ok()?;
    let (ar, br) = (a.checked_pow(r as u32)?, b.checked_pow(r as u32)?);
    let (ka, ma) = extract_power(ar, k);
    let (kb, mb) = extract_power(br, k);
    if whole == 0 && ka == 1 && kb == 1 {
        return None;
    }
    let mut factors = vec![Sym::Num(x.pow_int(whole)?.mul(Number::rat(ka, kb)))];
    let root = Sym::rat(1, q);
    if ma != 1 {
        factors.push(Sym::Pow(Box::new(Sym::int(ma)), Box::new(root.clone())));
    }
    if mb != 1 {
        factors.push(Sym::Pow(Box::new(Sym::int(mb)), Box::new(Sym::rat(-1, q))));
    }
    Some(mul(factors))
}

/// Elementary function with obvious values worked out: `sin(0)`, `cos(π)`, `ln(e)`, …
/// Float arguments are evaluated numerically.
pub fn func(name: &str, args: Vec<Sym>) -> Sym {
    let a0 = args.first();
    let zero = a0.is_some_and(Sym::is_zero);
    let pi = a0 == Some(&Sym::var("π"));
    match name {
        "sin" | "tan" | "asin" | "atan" | "sinh" | "tanh" if zero => return Sym::int(0),
        "cos" | "cosh" if zero => return Sym::int(1),
        "sin" | "tan" if pi => return Sym::int(0),
        "cos" if pi => return Sym::int(-1),
        "ln" if a0.is_some_and(Sym::is_one) => return Sym::int(0),
        "ln" if a0 == Some(&Sym::var("e")) => return Sym::int(1),
        "ln" => {
            if let Some(Sym::Pow(b, x)) = a0
                && **b == Sym::var("e")
            {
                return (**x).clone();
            }
        }
        "abs" => {
            if let Some(Sym::Num(n)) = a0 {
                return Sym::Num(n.abs());
            }
        }
        _ => {}
    }
    let all_num = args.iter().all(|a| matches!(a, Sym::Num(_)));
    if all_num && args.iter().any(|a| matches!(a, Sym::Num(Number::Float(_)))) {
        let qs: Vec<crate::units::Quantity> = args
            .iter()
            .map(|a| crate::units::Quantity::number(a.num().expect("number").to_f64()))
            .collect();
        if let Some(Ok(q)) = crate::builtins::call(name, &qs) {
            return Sym::Num(Number::Float(q.value));
        }
    }
    Sym::Func(name.to_string(), args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn x() -> Sym {
        Sym::var("x")
    }

    #[test]
    fn collects_terms_and_powers() {
        // 2x + 3x = 5x
        assert_eq!(
            add(vec![
                mul(vec![Sym::int(2), x()]),
                mul(vec![Sym::int(3), x()])
            ]),
            mul(vec![Sym::int(5), x()])
        );
        // x - x = 0
        assert_eq!(sub(x(), x()), Sym::int(0));
        // x·x² = x³
        assert_eq!(mul(vec![x(), pow(x(), Sym::int(2))]), pow(x(), Sym::int(3)));
        // x/x = 1
        assert_eq!(div(x(), x()), Sym::int(1));
        // (x²)³ = x⁶
        assert_eq!(
            pow(pow(x(), Sym::int(2)), Sym::int(3)),
            pow(x(), Sym::int(6))
        );
        // i² = -1
        assert_eq!(pow(Sym::var("i"), Sym::int(2)), Sym::int(-1));
    }

    #[test]
    fn exact_roots() {
        assert_eq!(pow(Sym::int(9), Sym::rat(1, 2)), Sym::int(3));
        assert_eq!(pow(Sym::rat(4, 9), Sym::rat(1, 2)), Sym::rat(2, 3));
        let r8 = pow(Sym::int(8), Sym::rat(1, 2));
        assert_eq!(
            r8,
            mul(vec![
                Sym::int(2),
                Sym::Pow(Box::new(Sym::int(2)), Box::new(Sym::rat(1, 2)))
            ])
        );
        // √2·√2 = 2
        let r2 = pow(Sym::int(2), Sym::rat(1, 2));
        assert_eq!(mul(vec![r2.clone(), r2]), Sym::int(2));
        // √-4 = 2i
        assert_eq!(
            pow(Sym::int(-4), Sym::rat(1, 2)),
            mul(vec![Sym::int(2), Sym::var("i")])
        );
    }
}
