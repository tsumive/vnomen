//! Page setup: paper size, orientation and margins, for page view and printing.

use serde::{Deserialize, Serialize};

/// Points (CSS px) per millimetre at 96 dpi: page coordinates are points.
pub const PX_PER_MM: f32 = 96.0 / 25.4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Paper {
    #[default]
    A4,
    A3,
    A5,
    B5,
    Letter,
    Legal,
    /// ANSI B, 11 × 17 in.
    Tabloid,
    /// ANSI C, 17 × 22 in.
    AnsiC,
}

impl Paper {
    pub const ALL: [Paper; 8] = [
        Paper::A4,
        Paper::A3,
        Paper::A5,
        Paper::B5,
        Paper::Letter,
        Paper::Legal,
        Paper::Tabloid,
        Paper::AnsiC,
    ];

    /// Width × height in millimetres (portrait).
    pub fn size_mm(self) -> (f32, f32) {
        const IN: f32 = 25.4;
        match self {
            Paper::A4 => (210.0, 297.0),
            Paper::A3 => (297.0, 420.0),
            Paper::A5 => (148.0, 210.0),
            Paper::B5 => (176.0, 250.0),
            Paper::Letter => (8.5 * IN, 11.0 * IN),
            Paper::Legal => (8.5 * IN, 14.0 * IN),
            Paper::Tabloid => (11.0 * IN, 17.0 * IN),
            Paper::AnsiC => (17.0 * IN, 22.0 * IN),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Paper::A4 => "A4 (210 × 297 mm)",
            Paper::A3 => "A3 (297 × 420 mm)",
            Paper::A5 => "A5 (148 × 210 mm)",
            Paper::B5 => "B5 (176 × 250 mm)",
            Paper::Letter => "Letter / ANSI A (8.5 × 11 in)",
            Paper::Legal => "Legal (8.5 × 14 in)",
            Paper::Tabloid => "Tabloid / ANSI B (11 × 17 in)",
            Paper::AnsiC => "ANSI C (17 × 22 in)",
        }
    }
}

/// Margins in millimetres.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Margins {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

impl Margins {
    /// Margins to choose from, the same on every side.
    pub const PRESETS: [(&str, Margins); 4] = [
        ("Default", Margins::all(40.0 / PX_PER_MM)),
        ("Narrow", Margins::all(12.7)),
        ("Normal", Margins::all(25.4)),
        ("Wide", Margins::all(38.1)),
    ];

    pub const fn all(mm: f32) -> Self {
        Self {
            top: mm,
            bottom: mm,
            left: mm,
            right: mm,
        }
    }
}

impl Default for Margins {
    fn default() -> Self {
        // 40 pt at 96 dpi, the margin of the endless page
        Self::all(40.0 / PX_PER_MM)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct PageSetup {
    #[serde(default)]
    pub paper: Paper,
    #[serde(default)]
    pub landscape: bool,
    #[serde(default)]
    pub margins: Margins,
}

impl PageSetup {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Paper width × height in points, as oriented.
    pub fn paper_pt(&self) -> (f32, f32) {
        let (w, h) = self.paper.size_mm();
        let (w, h) = if self.landscape { (h, w) } else { (w, h) };
        (w * PX_PER_MM, h * PX_PER_MM)
    }

    /// Width × height of the area inside the margins, in points.
    pub fn content_pt(&self) -> (f32, f32) {
        let (w, h) = self.paper_pt();
        let m = self.margins;
        (
            (w - (m.left + m.right) * PX_PER_MM).max(50.0),
            (h - (m.top + m.bottom) * PX_PER_MM).max(50.0),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a4_default() {
        let p = PageSetup::default();
        let (w, h) = p.paper_pt();
        assert!((w - 793.7).abs() < 0.1 && (h - 1122.5).abs() < 0.1);
        let (cw, _) = p.content_pt();
        assert!((cw - 713.7).abs() < 0.1);
        let l = PageSetup {
            landscape: true,
            paper: Paper::Letter,
            ..Default::default()
        };
        assert!((l.paper_pt().0 - 1056.0).abs() < 0.1);
    }
}
