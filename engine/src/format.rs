//! Number formatting for display.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FormatOptions {
    /// Maximum digits after the decimal point (trailing zeros are removed).
    pub decimals: usize,
    /// Use scientific notation at or above this magnitude.
    pub sci_above: f64,
    /// Use scientific notation below this magnitude (except zero).
    pub sci_below: f64,
    /// Units for results shown without a typed unit (SI by default).
    #[serde(skip_serializing_if = "crate::units::UnitSystem::is_si")]
    pub units: crate::units::UnitSystem,
}

impl Default for FormatOptions {
    fn default() -> Self {
        Self {
            decimals: 6,
            sci_above: 1e12,
            sci_below: 1e-4,
            units: crate::units::UnitSystem::Si,
        }
    }
}

fn trim_zeros(s: &str) -> String {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s.to_string()
    }
}

/// `1234.5000` → `"1234.5"`, `1e15` → `"1e15"`, `0.000012` → `"1.2e-5"`.
pub fn format_number(x: f64, opts: &FormatOptions) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "∞".into() } else { "-∞".into() };
    }
    let ax = x.abs();
    // Rust's own formatting panics on tens of thousands
    let decimals = opts.decimals.min(300);
    let s = if ax != 0.0 && (ax >= opts.sci_above || ax < opts.sci_below) {
        let e = format!("{:.*e}", decimals, x);
        match e.split_once('e') {
            Some((mant, exp)) => format!("{}e{}", trim_zeros(mant), exp),
            None => e,
        }
    } else {
        trim_zeros(&format!("{:.*}", decimals, x))
    };
    if s == "-0" { "0".into() } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting() {
        let o = FormatOptions::default();
        let cases = [
            (0.0, "0"),
            (-0.0, "0"),
            (14.0, "14"),
            (1234.5, "1234.5"),
            (1.0 / 3.0, "0.333333"),
            (-2.5, "-2.5"),
            (1e15, "1e15"),
            (0.000012, "1.2e-5"),
            (-1e-7, "-1e-7"),
            (0.1 + 0.2, "0.3"),
        ];
        for (x, want) in cases {
            assert_eq!(format_number(x, &o), want, "x = {x}");
        }
        let o2 = FormatOptions { decimals: 2, ..o };
        assert_eq!(format_number(1.23456, &o2), "1.23");
    }
}
