//! Numbers of a worksheet that no page can show, brought back to what can be.
//!
//! A file made by a script can hold any number. One too large for a position
//! becomes infinite when it is read, and would be saved as `null`, which
//! nothing can read again; a text a million points high fills the memory. The
//! limits are far from what the program itself makes, so its own worksheets
//! never change here.

use crate::richtext::TextStyle;
use crate::worksheet::{RegionKind, Worksheet};

/// How far from the page's corner something can be, in points.
const FAR: f32 = 1e7;
/// The largest picture, plot or column, in points.
const LARGE: f32 = 20_000.0;

fn hold(x: &mut f32, lo: f32, hi: f32) {
    *x = if x.is_nan() {
        lo.max(0.0)
    } else {
        x.clamp(lo, hi)
    };
}

fn hold_style(s: &mut TextStyle) {
    if let Some(size) = &mut s.size {
        hold(size, 1.0, 1000.0);
    }
}

impl Worksheet {
    /// Bring positions, sizes and the like into what can be shown and saved.
    pub fn repair_numbers(&mut self) {
        let m = &mut self.page.margins;
        for side in [&mut m.top, &mut m.bottom, &mut m.left, &mut m.right] {
            hold(side, 0.0, 1000.0);
        }
        hold(&mut self.text_default.size, 1.0, 1000.0);
        hold(&mut self.text_default.spacing, 0.1, 100.0);
        for s in &mut self.sections {
            hold(&mut s.y, -FAR, FAR);
        }
        for r in &mut self.regions {
            hold(&mut r.x, -FAR, FAR);
            hold(&mut r.y, -FAR, FAR);
            match &mut r.kind {
                RegionKind::Math { .. } => {}
                RegionKind::Text { format, .. } => {
                    for run in &mut format.runs {
                        hold_style(&mut run.style);
                    }
                    for p in &mut format.paragraphs {
                        hold(&mut p.spacing, 0.1, 100.0);
                    }
                    if let Some(w) = &mut format.width {
                        hold(w, 1.0, FAR);
                    }
                }
                RegionKind::Plot(p) => {
                    hold(&mut p.width, 1.0, LARGE);
                    hold(&mut p.height, 1.0, LARGE);
                }
                RegionKind::Image(p) => {
                    hold(&mut p.width, 1.0, LARGE);
                    hold(&mut p.height, 1.0, LARGE);
                }
                RegionKind::Table(t) => {
                    for c in &mut t.columns {
                        hold(&mut c.width, 1.0, LARGE);
                    }
                }
            }
        }
    }
}
