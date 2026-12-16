//! Exact rational numbers with a floating-point fallback (used when a
//! calculation overflows or a decimal has no short exact form).

// `add`/`mul`/`div` return plain values or `Option`, unlike the std::ops traits.
#![allow(clippy::should_implement_trait)]

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    /// numerator, denominator (> 0), in lowest terms
    Rat(i128, i128),
    Float(f64),
}

/// Rationals beyond this size switch to floats, so products cannot overflow i128.
const LIMIT: i128 = 1 << 62;

pub fn gcd(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.abs(), b.abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Number {
    pub const ZERO: Number = Number::Rat(0, 1);
    pub const ONE: Number = Number::Rat(1, 1);

    pub fn int(n: i128) -> Self {
        Self::rat(n, 1)
    }

    pub fn rat(p: i128, q: i128) -> Self {
        if q == 0 {
            return Number::Float(f64::NAN);
        }
        let g = gcd(p, q).max(1);
        let (mut p, mut q) = (p / g, q / g);
        if q < 0 {
            (p, q) = (-p, -q);
        }
        if p.abs() > LIMIT || q > LIMIT {
            Number::Float(p as f64 / q as f64)
        } else {
            Number::Rat(p, q)
        }
    }

    /// Exact form of a decimal such as `0.25` or `1.5e3`; other values stay floats.
    pub fn from_f64(v: f64) -> Self {
        if !v.is_finite() {
            return Number::Float(v);
        }
        let mut scale = 1i128;
        for _ in 0..=12 {
            let m = v * scale as f64;
            if m.abs() < 1e15 && (m - m.round()).abs() <= 1e-6 {
                return Self::rat(m.round() as i128, scale);
            }
            scale *= 10;
        }
        Number::Float(v)
    }

    pub fn to_f64(self) -> f64 {
        match self {
            Number::Rat(p, q) => p as f64 / q as f64,
            Number::Float(f) => f,
        }
    }

    pub fn is_zero(self) -> bool {
        self.to_f64() == 0.0
    }

    pub fn is_one(self) -> bool {
        matches!(self, Number::Rat(1, 1)) || self == Number::Float(1.0)
    }

    pub fn is_negative(self) -> bool {
        self.to_f64() < 0.0
    }

    pub fn as_integer(self) -> Option<i128> {
        match self {
            Number::Rat(p, 1) => Some(p),
            _ => None,
        }
    }

    pub fn is_integer(self) -> bool {
        self.as_integer().is_some()
    }

    pub fn is_exact(self) -> bool {
        matches!(self, Number::Rat(..))
    }

    pub fn neg(self) -> Self {
        match self {
            Number::Rat(p, q) => Number::Rat(-p, q),
            Number::Float(f) => Number::Float(-f),
        }
    }

    pub fn abs(self) -> Self {
        if self.is_negative() { self.neg() } else { self }
    }

    pub fn add(self, o: Self) -> Self {
        if let (Number::Rat(a, b), Number::Rat(c, d)) = (self, o)
            && let (Some(x), Some(y), Some(q)) =
                (a.checked_mul(d), c.checked_mul(b), b.checked_mul(d))
            && let Some(p) = x.checked_add(y)
        {
            return Self::rat(p, q);
        }
        Number::Float(self.to_f64() + o.to_f64())
    }

    pub fn mul(self, o: Self) -> Self {
        if let (Number::Rat(a, b), Number::Rat(c, d)) = (self, o)
            && let (Some(p), Some(q)) = (a.checked_mul(c), b.checked_mul(d))
        {
            return Self::rat(p, q);
        }
        Number::Float(self.to_f64() * o.to_f64())
    }

    /// `1/self`, or `None` for zero.
    pub fn recip(self) -> Option<Self> {
        match self {
            _ if self.is_zero() => None,
            Number::Rat(p, q) => Some(Self::rat(q, p)),
            Number::Float(f) => Some(Number::Float(1.0 / f)),
        }
    }

    pub fn div(self, o: Self) -> Option<Self> {
        o.recip().map(|r| self.mul(r))
    }

    /// `self^n` for a whole `n`; `None` for `0^negative`.
    pub fn pow_int(self, n: i128) -> Option<Self> {
        let base = if n < 0 { self.recip()? } else { self };
        let mut k = n.unsigned_abs();
        if k > 10_000 {
            return Some(Number::Float(base.to_f64().powf(k as f64)));
        }
        let (mut acc, mut sq) = (Number::ONE, base);
        while k > 0 {
            if k & 1 == 1 {
                acc = acc.mul(sq);
            }
            k >>= 1;
            if k > 0 {
                sq = sq.mul(sq);
            }
        }
        Some(acc)
    }
}

/// `n = out^k · rest` with `out` as large as small trial factors allow.
pub fn extract_power(n: i128, k: u32) -> (i128, i128) {
    let (mut out, mut rest) = (1i128, n);
    let mut d: i128 = 2;
    while d <= 100_000 {
        let Some(dk) = d.checked_pow(k) else { break };
        if dk > rest {
            break;
        }
        while rest % dk == 0 {
            rest /= dk;
            out *= d;
        }
        d += 1;
    }
    (out, rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_arithmetic() {
        assert_eq!(
            Number::from_f64(0.1).add(Number::from_f64(0.2)),
            Number::rat(3, 10)
        );
        assert_eq!(Number::rat(1, 3).add(Number::rat(1, 6)), Number::rat(1, 2));
        assert_eq!(Number::rat(2, 3).pow_int(-2), Some(Number::rat(9, 4)));
        assert_eq!(Number::from_f64(1.5e3), Number::int(1500));
        assert!(matches!(
            Number::from_f64(std::f64::consts::PI),
            Number::Float(_)
        ));
        assert_eq!(extract_power(72, 2), (6, 2));
        assert_eq!(extract_power(54, 3), (3, 2));
    }
}
