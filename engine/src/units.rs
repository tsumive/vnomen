//! Units of measurement.
//!
//! Every quantity is stored in SI base units as `value` plus a dimension
//! vector of exponents over (length, mass, time, current, temperature,
//! amount, luminous intensity). `12 kN` is stored as 12000 with dimension
//! L¹M¹T⁻².
//!
//! Unit names are looked up only after user variables, so `m := 3` still works.
//! SI prefixes (k, M, m, µ, …) are applied to prefixable units: `kN`, `mm`, `MPa`.

use std::f64::consts::PI;

pub type Dim = [i8; 7];
pub const DIMENSIONLESS: Dim = [0; 7];

const fn dim(l: i8, m: i8, t: i8, i: i8, th: i8, n: i8, j: i8) -> Dim {
    [l, m, t, i, th, n, j]
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quantity {
    /// Value in SI base units.
    pub value: f64,
    pub dim: Dim,
}

impl Quantity {
    pub fn number(value: f64) -> Self {
        Self {
            value,
            dim: DIMENSIONLESS,
        }
    }

    pub fn is_dimensionless(&self) -> bool {
        self.dim == DIMENSIONLESS
    }
}

pub struct UnitInfo {
    pub symbol: &'static str,
    /// Size of one unit in SI base units.
    pub factor: f64,
    pub dim: Dim,
    /// Accepts SI prefixes (kN, mm, MPa).
    pub prefixable: bool,
    pub name: &'static str,
}

const fn u(
    symbol: &'static str,
    factor: f64,
    dim: Dim,
    prefixable: bool,
    name: &'static str,
) -> UnitInfo {
    UnitInfo {
        symbol,
        factor,
        dim,
        prefixable,
        name,
    }
}

const LENGTH: Dim = dim(1, 0, 0, 0, 0, 0, 0);
const MASS: Dim = dim(0, 1, 0, 0, 0, 0, 0);
const TIME: Dim = dim(0, 0, 1, 0, 0, 0, 0);
const FORCE: Dim = dim(1, 1, -2, 0, 0, 0, 0);
const PRESSURE: Dim = dim(-1, 1, -2, 0, 0, 0, 0);
const ENERGY: Dim = dim(2, 1, -2, 0, 0, 0, 0);
const POWER: Dim = dim(2, 1, -3, 0, 0, 0, 0);

/// All named units. Single letters that are common variable names (C, F, L, H, T, S, d)
/// are deliberately left out so a typo does not silently become a unit.
pub const UNITS: &[UnitInfo] = &[
    // SI base
    u("m", 1.0, LENGTH, true, "metre"),
    u("g", 1e-3, MASS, true, "gram"),
    u("s", 1.0, TIME, true, "second"),
    u("A", 1.0, dim(0, 0, 0, 1, 0, 0, 0), true, "ampere"),
    u("K", 1.0, dim(0, 0, 0, 0, 1, 0, 0), false, "kelvin"),
    u("mol", 1.0, dim(0, 0, 0, 0, 0, 1, 0), true, "mole"),
    u("cd", 1.0, dim(0, 0, 0, 0, 0, 0, 1), false, "candela"),
    // SI derived
    u("N", 1.0, FORCE, true, "newton"),
    u("Pa", 1.0, PRESSURE, true, "pascal"),
    u("J", 1.0, ENERGY, true, "joule"),
    u("W", 1.0, POWER, true, "watt"),
    u("Hz", 1.0, dim(0, 0, -1, 0, 0, 0, 0), true, "hertz"),
    u("V", 1.0, dim(2, 1, -3, -1, 0, 0, 0), true, "volt"),
    u("Ω", 1.0, dim(2, 1, -3, -2, 0, 0, 0), true, "ohm"),
    u("ohm", 1.0, dim(2, 1, -3, -2, 0, 0, 0), false, "ohm"),
    // Length, area, volume
    u("in", 0.0254, LENGTH, false, "inch"),
    u("ft", 0.3048, LENGTH, false, "foot"),
    u("yd", 0.9144, LENGTH, false, "yard"),
    u("mi", 1609.344, LENGTH, false, "mile"),
    u("ha", 1e4, dim(2, 0, 0, 0, 0, 0, 0), false, "hectare"),
    u("liter", 1e-3, dim(3, 0, 0, 0, 0, 0, 0), false, "litre"),
    u("mL", 1e-6, dim(3, 0, 0, 0, 0, 0, 0), false, "millilitre"),
    u(
        "gal",
        3.785_411_784e-3,
        dim(3, 0, 0, 0, 0, 0, 0),
        false,
        "US gallon",
    ),
    u(
        "acre",
        4_046.856_422_4,
        dim(2, 0, 0, 0, 0, 0, 0),
        false,
        "acre",
    ),
    // Mass
    u("t", 1000.0, MASS, false, "tonne"),
    u("lb", 0.453_592_37, MASS, false, "pound"),
    u("oz", 0.028_349_523_125, MASS, false, "ounce"),
    u("ton", 907.184_74, MASS, false, "short ton (2000 lb)"),
    // US loads used in structural work
    u(
        "plf",
        14.593_902_937_206,
        dim(0, 1, -2, 0, 0, 0, 0),
        false,
        "pound-force per foot",
    ),
    u(
        "klf",
        14_593.902_937_206,
        dim(0, 1, -2, 0, 0, 0, 0),
        false,
        "kip per foot",
    ),
    u(
        "psf",
        47.880_258_980_336,
        PRESSURE,
        false,
        "pound-force per square foot",
    ),
    u(
        "ksf",
        47_880.258_980_336,
        PRESSURE,
        false,
        "kip per square foot",
    ),
    u(
        "pcf",
        157.087_463_844_3,
        dim(-2, 1, -2, 0, 0, 0, 0),
        false,
        "pound-force per cubic foot",
    ),
    u(
        "kcf",
        157_087.463_844_3,
        dim(-2, 1, -2, 0, 0, 0, 0),
        false,
        "kip per cubic foot",
    ),
    u(
        "mph",
        0.447_04,
        dim(1, 0, -1, 0, 0, 0, 0),
        false,
        "mile per hour",
    ),
    u(
        "BTU",
        1_055.055_852_62,
        ENERGY,
        false,
        "British thermal unit",
    ),
    // Time
    u("min", 60.0, TIME, false, "minute"),
    u("h", 3600.0, TIME, false, "hour"),
    u("hr", 3600.0, TIME, false, "hour"),
    u("day", 86400.0, TIME, false, "day"),
    u("yr", 3.155_76e7, TIME, false, "year"),
    u(
        "rpm",
        1.0 / 60.0,
        dim(0, 0, -1, 0, 0, 0, 0),
        false,
        "revolutions per minute",
    ),
    // Force
    u("kgf", 9.806_65, FORCE, false, "kilogram-force"),
    u("tf", 9806.65, FORCE, false, "tonne-force"),
    u("lbf", 4.448_221_615_260_5, FORCE, false, "pound-force"),
    u("kip", 4_448.221_615_260_5, FORCE, false, "kip"),
    // Pressure
    u("bar", 1e5, PRESSURE, true, "bar"),
    u("atm", 101_325.0, PRESSURE, false, "atmosphere"),
    u(
        "psi",
        6_894.757_293_168,
        PRESSURE,
        false,
        "pound per square inch",
    ),
    u(
        "ksi",
        6_894_757.293_168,
        PRESSURE,
        false,
        "kip per square inch",
    ),
    // Energy, power
    u("Wh", 3600.0, ENERGY, true, "watt-hour"),
    u("cal", 4.184, ENERGY, true, "calorie"),
    u("hp", 745.699_871_582_270_2, POWER, false, "horsepower"),
    // Angles (dimensionless)
    u("rad", 1.0, DIMENSIONLESS, false, "radian"),
    u("deg", PI / 180.0, DIMENSIONLESS, false, "degree"),
    u("°", PI / 180.0, DIMENSIONLESS, false, "degree"),
];

const PREFIXES: &[(&str, f64)] = &[
    ("T", 1e12),
    ("G", 1e9),
    ("M", 1e6),
    ("k", 1e3),
    ("d", 1e-1),
    ("c", 1e-2),
    ("m", 1e-3),
    ("µ", 1e-6),
    ("μ", 1e-6),
    ("u", 1e-6),
    ("n", 1e-9),
    ("p", 1e-12),
];

/// One `name` of the unit as a quantity, e.g. `kN` → 1000 N.
pub fn lookup_unit(name: &str) -> Option<Quantity> {
    if let Some(info) = UNITS.iter().find(|u| u.symbol == name) {
        return Some(Quantity {
            value: info.factor,
            dim: info.dim,
        });
    }
    for (prefix, scale) in PREFIXES {
        if let Some(rest) = name.strip_prefix(prefix)
            && let Some(info) = UNITS.iter().find(|u| u.symbol == rest && u.prefixable)
        {
            return Some(Quantity {
                value: info.factor * scale,
                dim: info.dim,
            });
        }
    }
    None
}

/// What a unit symbol stands for: `A` → "ampere", `kN` → "kilonewton".
pub fn unit_long_name(name: &str) -> Option<String> {
    if let Some(info) = UNITS.iter().find(|u| u.symbol == name) {
        return Some(info.name.to_string());
    }
    PREFIXES.iter().find_map(|(prefix, _)| {
        let rest = name.strip_prefix(prefix)?;
        let info = UNITS.iter().find(|u| u.symbol == rest && u.prefixable)?;
        let word = match *prefix {
            "T" => "tera",
            "G" => "giga",
            "M" => "mega",
            "k" => "kilo",
            "d" => "deci",
            "c" => "centi",
            "m" => "milli",
            "µ" | "μ" | "u" => "micro",
            "n" => "nano",
            "p" => "pico",
            _ => return Some(info.name.to_string()),
        };
        Some(format!("{word}{}", info.name))
    })
}

pub fn is_unit(name: &str) -> bool {
    lookup_unit(name).is_some()
}

pub fn dim_mul(a: Dim, b: Dim) -> Dim {
    std::array::from_fn(|i| a[i] + b[i])
}

pub fn dim_div(a: Dim, b: Dim) -> Dim {
    std::array::from_fn(|i| a[i] - b[i])
}

/// `dim^p`, if every resulting exponent is a whole number.
pub fn dim_pow(a: Dim, p: f64) -> Option<Dim> {
    let mut out = DIMENSIONLESS;
    for i in 0..7 {
        let e = a[i] as f64 * p;
        if (e - e.round()).abs() > 1e-9 || e.abs() > 100.0 {
            return None;
        }
        out[i] = e.round() as i8;
    }
    Some(out)
}

/// A unit's name and its size in SI.
type NamedUnit = (&'static str, f64);

/// The units results are shown in when no unit is typed after `=`. Saved
/// with the worksheet (in its number format); only the display changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitSystem {
    /// Base SI units: N, Pa, N*m, m.
    #[default]
    Si,
    /// kN, m: kN*m, kN/m, kPa.
    KnM,
    /// N, mm: N*mm, N/mm, MPa.
    NMm,
    /// kip, ft: kip*ft, klf, ksf.
    KipFt,
    /// kip, in: kip*in, kip/in, ksi.
    KipIn,
}

impl UnitSystem {
    pub const ALL: [UnitSystem; 5] = [
        UnitSystem::Si,
        UnitSystem::KnM,
        UnitSystem::NMm,
        UnitSystem::KipFt,
        UnitSystem::KipIn,
    ];

    pub fn is_si(&self) -> bool {
        *self == UnitSystem::Si
    }

    pub fn label(self) -> &'static str {
        match self {
            UnitSystem::Si => "SI (N, m, Pa)",
            UnitSystem::KnM => "kN, m (kN*m, kPa)",
            UnitSystem::NMm => "N, mm (N*mm, MPa)",
            UnitSystem::KipFt => "kip, ft (kip*ft, ksf)",
            UnitSystem::KipIn => "kip, in (kip*in, ksi)",
        }
    }

    /// Force and length units: (name, size in SI).
    fn base(self) -> Option<(NamedUnit, NamedUnit)> {
        let kip = 4_448.221_615_260_5;
        Some(match self {
            UnitSystem::Si => return None,
            UnitSystem::KnM => (("kN", 1e3), ("m", 1.0)),
            UnitSystem::NMm => (("N", 1.0), ("mm", 1e-3)),
            UnitSystem::KipFt => (("kip", kip), ("ft", 0.3048)),
            UnitSystem::KipIn => (("kip", kip), ("in", 0.0254)),
        })
    }

    /// The display unit for results of dimension `d`: (unit text, size in SI).
    /// `None` keeps SI: plain numbers, and quantities that are not built from
    /// force and length (mass, time, velocity, current, …).
    pub fn display(self, d: &Dim) -> Option<(String, f64)> {
        let ((fu, fs), (lu, ls)) = self.base()?;
        if d[3..].iter().any(|e| *e != 0) {
            return None;
        }
        // force^a · length^b has mass a, time −2a and length a + b
        let a = d[1];
        if d[2] != -2 * a {
            return None;
        }
        let b = d[0] - a;
        if a == 0 && b == 0 {
            return None;
        }
        let size = fs.powi(a as i32) * ls.powi(b as i32);
        let named = match (self, a, b) {
            (UnitSystem::KnM, 1, -2) => Some("kPa"),
            (UnitSystem::NMm, 1, -2) => Some("MPa"),
            (UnitSystem::KipFt, 1, -2) => Some("ksf"),
            (UnitSystem::KipFt, 1, -1) => Some("klf"),
            (UnitSystem::KipFt, 1, -3) => Some("kcf"),
            (UnitSystem::KipIn, 1, -2) => Some("ksi"),
            _ => None,
        };
        if let Some(n) = named {
            return Some((n.to_string(), size));
        }
        let part = |u: &str, e: i8| match e.abs() {
            1 => u.to_string(),
            k => format!("{u}^{k}"),
        };
        let mut num = Vec::new();
        let mut den = Vec::new();
        for (u, e) in [(fu, a), (lu, b)] {
            match e.cmp(&0) {
                std::cmp::Ordering::Greater => num.push(part(u, e)),
                std::cmp::Ordering::Less => den.push(part(u, e)),
                std::cmp::Ordering::Equal => {}
            }
        }
        let num = if num.is_empty() {
            "1".to_string()
        } else {
            num.join("*")
        };
        let text = match den.len() {
            0 => num,
            1 => format!("{num}/{}", den[0]),
            _ => format!("{num}/({})", den.join("*")),
        };
        Some((text, size))
    }
}

/// Named units used for automatic result display, most preferred first.
const DISPLAY_UNITS: &[(&str, Dim)] = &[
    ("N", FORCE),
    ("Pa", PRESSURE),
    ("N*m", ENERGY), // also J; N*m reads better for moments
    ("W", POWER),
    ("N/m", dim(0, 1, -2, 0, 0, 0, 0)),
    ("V", dim(2, 1, -3, -1, 0, 0, 0)),
    ("Ω", dim(2, 1, -3, -2, 0, 0, 0)),
];

/// SI unit text for a dimension, in the engine's own syntax so it can be
/// parsed back: `N`, `m^2`, `kg/m^3`, `m/s^2`, `1/s`.
pub fn dim_text(d: &Dim) -> String {
    if let Some((name, _)) = DISPLAY_UNITS.iter().find(|(_, dd)| dd == d) {
        return (*name).to_string();
    }
    // mass first, as in kg·m²/s²
    const ORDER: [(usize, &str); 7] = [
        (1, "kg"),
        (0, "m"),
        (2, "s"),
        (3, "A"),
        (4, "K"),
        (5, "mol"),
        (6, "cd"),
    ];
    let part = |sym: &str, e: i8| {
        if e == 1 {
            sym.to_string()
        } else {
            format!("{sym}^{e}")
        }
    };
    let num: Vec<String> = ORDER
        .iter()
        .filter(|(i, _)| d[*i] > 0)
        .map(|(i, s)| part(s, d[*i]))
        .collect();
    let den: Vec<String> = ORDER
        .iter()
        .filter(|(i, _)| d[*i] < 0)
        .map(|(i, s)| part(s, -d[*i]))
        .collect();
    let num_text = if num.is_empty() {
        "1".to_string()
    } else {
        num.join("*")
    };
    match den.len() {
        0 => num_text,
        1 => format!("{num_text}/{}", den[0]),
        _ => format!("{num_text}/({})", den.join("*")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_systems() {
        let force = dim(1, 1, -2, 0, 0, 0, 0);
        let moment = dim(2, 1, -2, 0, 0, 0, 0);
        let show = |s: UnitSystem, d: Dim| s.display(&d).map(|(t, f)| (t, (f * 1e6).round() / 1e6));
        assert_eq!(show(UnitSystem::Si, force), None);
        assert_eq!(show(UnitSystem::KnM, force), Some(("kN".into(), 1000.0)));
        assert_eq!(show(UnitSystem::KnM, moment), Some(("kN*m".into(), 1000.0)));
        assert_eq!(
            show(UnitSystem::KnM, PRESSURE),
            Some(("kPa".into(), 1000.0))
        );
        assert_eq!(show(UnitSystem::NMm, PRESSURE), Some(("MPa".into(), 1e6)));
        assert_eq!(show(UnitSystem::NMm, moment), Some(("N*mm".into(), 0.001)));
        assert_eq!(
            show(UnitSystem::NMm, dim(4, 0, 0, 0, 0, 0, 0)).unwrap().0,
            "mm^4"
        );
        assert_eq!(
            show(UnitSystem::KipFt, dim(0, 1, -2, 0, 0, 0, 0))
                .unwrap()
                .0,
            "klf"
        );
        assert_eq!(show(UnitSystem::KipIn, PRESSURE).unwrap().0, "ksi");
        assert_eq!(
            show(UnitSystem::KnM, dim(-2, 1, -2, 0, 0, 0, 0)).unwrap().0,
            "kN/m^3"
        );
        // not force and length: stays SI
        assert_eq!(show(UnitSystem::KnM, MASS), None);
        assert_eq!(show(UnitSystem::KnM, dim(1, 0, -1, 0, 0, 0, 0)), None);
        assert_eq!(show(UnitSystem::KnM, DIMENSIONLESS), None);
        // every text reads back as the same unit
        for s in UnitSystem::ALL {
            for d in [
                force,
                moment,
                PRESSURE,
                LENGTH,
                dim(2, 0, 0, 0, 0, 0, 0),
                dim(-2, 1, -2, 0, 0, 0, 0),
            ] {
                if let Some((t, f)) = s.display(&d) {
                    let e = crate::parser::parse_expression(&format!("1 ({t})"))
                        .or_else(|_| crate::parser::parse_expression(&format!("1 {t}")))
                        .unwrap();
                    let v = crate::eval::Env::new().eval(&e).unwrap();
                    let q = v.quantity().unwrap();
                    assert_eq!(q.dim, d, "{t}");
                    assert!((q.value - f).abs() <= 1e-9 * f, "{t}");
                }
            }
        }
    }

    #[test]
    fn lookup_with_prefixes() {
        assert_eq!(lookup_unit("kN").unwrap().value, 1000.0);
        assert_eq!(lookup_unit("mm").unwrap().value, 1e-3);
        assert_eq!(
            lookup_unit("kg").unwrap(),
            Quantity {
                value: 1.0,
                dim: MASS
            }
        );
        assert_eq!(lookup_unit("MPa").unwrap().value, 1e6);
        assert_eq!(lookup_unit("min").unwrap().value, 60.0); // not milli-inch
        assert!((lookup_unit("kWh").unwrap().value - 3.6e6).abs() < 1e-6);
        assert!(lookup_unit("x").is_none());
        assert!(lookup_unit("kmin").is_none()); // min is not prefixable
        assert!(lookup_unit("F").is_none()); // reserved for variables
    }

    #[test]
    fn dimension_text() {
        assert_eq!(dim_text(&FORCE), "N");
        assert_eq!(dim_text(&dim(2, 0, 0, 0, 0, 0, 0)), "m^2");
        assert_eq!(dim_text(&dim(-3, 1, 0, 0, 0, 0, 0)), "kg/m^3");
        assert_eq!(dim_text(&dim(1, 0, -2, 0, 0, 0, 0)), "m/s^2");
        assert_eq!(dim_text(&dim(0, 0, -1, 0, 0, 0, 0)), "1/s");
        assert_eq!(dim_text(&dim(-1, 1, -1, 0, 0, 0, 0)), "kg/(m*s)");
    }

    #[test]
    fn powers() {
        assert_eq!(dim_pow(dim(2, 0, 0, 0, 0, 0, 0), 0.5), Some(LENGTH));
        assert_eq!(dim_pow(LENGTH, 0.5), None);
    }
}

/// One row of the metric ↔ US customary table: `1 metric = factor us`.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Conversion {
    pub quantity: &'static str,
    pub metric: &'static str,
    pub us: &'static str,
    /// How many `us` make one `metric`.
    pub factor: f64,
}

/// (quantity, metric unit, US customary unit), units written as in a worksheet.
const CONVERSIONS: &[(&str, &str, &str)] = &[
    ("Length", "mm", "in"),
    ("Length", "m", "ft"),
    ("Length", "m", "yd"),
    ("Length", "km", "mi"),
    ("Area", "mm^2", "in^2"),
    ("Area", "m^2", "ft^2"),
    ("Area", "ha", "acre"),
    ("Volume", "mm^3", "in^3"),
    ("Volume", "m^3", "ft^3"),
    ("Volume", "m^3", "yd^3"),
    ("Volume", "liter", "gal"),
    ("Mass", "g", "oz"),
    ("Mass", "kg", "lb"),
    ("Mass", "t", "ton"),
    ("Force", "N", "lbf"),
    ("Force", "kN", "kip"),
    ("Line load", "N/m", "plf"),
    ("Line load", "kN/m", "klf"),
    ("Pressure, stress", "kPa", "psi"),
    ("Pressure, stress", "MPa", "ksi"),
    ("Pressure, stress", "kPa", "psf"),
    ("Pressure, stress", "kPa", "ksf"),
    ("Unit weight", "kN/m^3", "pcf"),
    ("Density", "kg/m^3", "lb/ft^3"),
    ("Moment, torque", "N*m", "lbf*ft"),
    ("Moment, torque", "kN*m", "kip*ft"),
    ("Moment, torque", "kN*m", "kip*in"),
    ("Section modulus", "mm^3", "in^3"),
    ("Moment of inertia", "mm^4", "in^4"),
    ("Velocity", "m/s", "ft/s"),
    ("Velocity", "km/h", "mph"),
    ("Flow", "m^3/s", "ft^3/s"),
    ("Flow", "liter/s", "gal/min"),
    ("Energy", "kJ", "BTU"),
    ("Energy", "J", "lbf*ft"),
    ("Power", "kW", "hp"),
];

/// Size of a unit expression such as `kN*m`, `kN/m^3` or `mm^4` (SI value, dimension).
pub fn unit_expr(src: &str) -> Option<Quantity> {
    let mut q = Quantity::number(1.0);
    let mut divide = false;
    let mut rest = src.trim();
    while !rest.is_empty() {
        let end = rest.find(['*', '/']).unwrap_or(rest.len());
        let (term, tail) = rest.split_at(end);
        let (name, power) = match term.split_once('^') {
            Some((n, p)) => (n.trim(), p.trim().parse::<i32>().ok()?),
            None => (term.trim(), 1),
        };
        let one = lookup_unit(name)?;
        let p = if divide { -power } else { power };
        q.value *= one.value.powi(p);
        for (d, e) in q.dim.iter_mut().zip(one.dim) {
            *d += e * p as i8;
        }
        divide = tail.starts_with('/');
        rest = tail.get(1..).unwrap_or("");
    }
    Some(q)
}

/// A conversion factor to 6 significant digits, e.g. `0.0393701`, `16387.1`.
pub fn format_factor(x: f64) -> String {
    let magnitude = x.abs().log10().floor() as i32;
    let decimals = (5 - magnitude).clamp(0, 12) as usize;
    let s = format!("{x:.decimals$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

/// The metric ↔ US customary table (temperature is a formula, see [`fahrenheit`]).
pub fn conversions() -> Vec<Conversion> {
    CONVERSIONS
        .iter()
        .filter_map(|&(quantity, metric, us)| {
            let (m, u) = (unit_expr(metric)?, unit_expr(us)?);
            debug_assert_eq!(m.dim, u.dim, "{metric} vs {us}");
            Some(Conversion {
                quantity,
                metric,
                us,
                factor: m.value / u.value,
            })
        })
        .collect()
}

#[cfg(test)]
mod conversion_tests {
    use super::*;

    #[test]
    fn table_is_complete_and_right() {
        let t = conversions();
        assert_eq!(
            t.len(),
            CONVERSIONS.len(),
            "every row has known, matching units"
        );
        let f = |m: &str, u: &str| {
            t.iter()
                .find(|c| c.metric == m && c.us == u)
                .unwrap()
                .factor
        };
        let close = |a: f64, b: f64| (a - b).abs() < 1e-6 * b.abs();
        assert!(close(f("mm", "in"), 1.0 / 25.4));
        assert!(close(f("kN", "kip"), 0.224_808_943));
        assert!(close(f("MPa", "ksi"), 0.145_037_738));
        assert!(close(f("kN/m^3", "pcf"), 6.365_880_2));
        assert!(close(f("kN*m", "kip*ft"), 0.737_562_149));
        assert!(close(f("mm^4", "in^4"), 1.0 / 416_231.425_6));
    }
}
