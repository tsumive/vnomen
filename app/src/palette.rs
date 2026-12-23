//! The colour palette: five hues (red, mustard, turquoise, azure, fuchsia),
//! each in nine levels from 100 (palest) to 900 (darkest), all at matched
//! OKLCH lightness so they sit together. Every coloured thing in the app (icon
//! accents, units, results, badges, plots, sections) takes its colour from
//! here, with one level for the light theme and one for the dark theme.

use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::Color32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hue {
    Red,
    Mustard,
    Turquoise,
    Azure,
    Fuchsia,
}

const fn c(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// `LEVELS[hue][0]` is level 100, `[8]` level 900.
const LEVELS: [[Color32; 9]; 5] = [
    [
        c(0xff, 0xef, 0xef),
        c(0xff, 0xda, 0xd9),
        c(0xff, 0xbc, 0xbb),
        c(0xff, 0x9d, 0x9e),
        c(0xfc, 0x75, 0x7a),
        c(0xd1, 0x5f, 0x63),
        c(0xa9, 0x4b, 0x4f),
        c(0x79, 0x34, 0x36),
        c(0x4d, 0x1f, 0x20),
    ], // Red
    [
        c(0xf8, 0xf3, 0xe5),
        c(0xef, 0xe3, 0xc2),
        c(0xe3, 0xcd, 0x8f),
        c(0xd8, 0xb6, 0x55),
        c(0xc9, 0x9a, 0x00),
        c(0xa5, 0x7e, 0x00),
        c(0x85, 0x65, 0x00),
        c(0x5f, 0x47, 0x00),
        c(0x3c, 0x2c, 0x00),
    ], // Mustard
    [
        c(0xe6, 0xf7, 0xf3),
        c(0xc2, 0xec, 0xe3),
        c(0x8d, 0xdd, 0xcd),
        c(0x43, 0xce, 0xb8),
        c(0x00, 0xb8, 0x9d),
        c(0x00, 0x98, 0x81),
        c(0x00, 0x7a, 0x67),
        c(0x00, 0x56, 0x48),
        c(0x00, 0x36, 0x2c),
    ], // Turquoise
    [
        c(0xea, 0xf4, 0xff),
        c(0xcd, 0xe6, 0xff),
        c(0xa5, 0xd3, 0xff),
        c(0x7a, 0xbf, 0xff),
        c(0x3f, 0xa4, 0xff),
        c(0x32, 0x87, 0xd5),
        c(0x26, 0x6c, 0xad),
        c(0x18, 0x4c, 0x7c),
        c(0x0c, 0x2f, 0x4f),
    ], // Azure
    [
        c(0xfa, 0xf0, 0xfc),
        c(0xf3, 0xdc, 0xf8),
        c(0xea, 0xc0, 0xf4),
        c(0xe1, 0xa4, 0xef),
        c(0xd3, 0x81, 0xe6),
        c(0xae, 0x69, 0xbe),
        c(0x8d, 0x54, 0x9a),
        c(0x64, 0x3a, 0x6e),
        c(0x3f, 0x23, 0x46),
    ], // Fuchsia
];

/// `level` is 100, 200 … 900.
pub const fn level(hue: Hue, level: u16) -> Color32 {
    LEVELS[hue as usize][(level / 100 - 1) as usize]
}

static DARK: AtomicBool = AtomicBool::new(false);

/// Called once a frame with the current theme.
pub fn set_dark(dark: bool) {
    DARK.store(dark, Ordering::Relaxed);
}

pub fn dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

/// `light` level on the light theme, `dark` level on the dark theme.
pub fn tone(hue: Hue, light: u16, dark_level: u16) -> Color32 {
    level(hue, if dark() { dark_level } else { light })
}

// ── Roles ───────────────────────────────────────────────────────────

/// Selection, the box around the region being typed, links.
pub fn accent() -> Color32 {
    tone(Hue::Azure, 600, 500)
}
/// The main button of a dialog and File: white text on it reads well (over 5:1).
pub fn main_button() -> Color32 {
    level(Hue::Azure, 700)
}
/// Units on the page (`5 kN`).
pub fn unit() -> Color32 {
    tone(Hue::Turquoise, 700, 400)
}
/// The `=` before a result.
pub fn result_eq() -> Color32 {
    tone(Hue::Azure, 600, 400)
}
/// The answer of a check: OK or NOT OK.
pub fn verdict(ok: bool) -> Color32 {
    match (ok, dark()) {
        (true, false) => c(0x1b, 0x7f, 0x3b),
        (true, true) => c(0x5f, 0xd0, 0x8a),
        (false, false) => c(0xc6, 0x28, 0x28),
        (false, true) => c(0xff, 0x8a, 0x80),
    }
}
/// VAR badge in the suggestion list and Variables window.
pub fn var() -> Color32 {
    tone(Hue::Red, 700, 400)
}
/// FUNC badge.
pub fn func() -> Color32 {
    tone(Hue::Fuchsia, 700, 400)
}
/// Find: the outline round a match.
pub fn search_match() -> Color32 {
    tone(Hue::Mustard, 500, 400)
}
const SERIES: [Hue; 5] = [
    Hue::Azure,
    Hue::Red,
    Hue::Turquoise,
    Hue::Mustard,
    Hue::Fuchsia,
];

/// Plot traces and sections, in turn: azure, red, turquoise, mustard, fuchsia,
/// then the same five a step darker.
pub fn series(k: usize) -> Color32 {
    let hue = SERIES[k % SERIES.len()];
    let deeper = (k / SERIES.len()) % 2 == 1;
    match (dark(), deeper) {
        (false, false) => level(hue, 600),
        (false, true) => level(hue, 800),
        (true, false) => level(hue, 400),
        (true, true) => level(hue, 300),
    }
}

/// egui's own colours on the palette: selection, links, warnings, errors.
/// Returns true if anything changed.
pub fn apply(v: &mut eframe::egui::Visuals) -> bool {
    let dark = v.dark_mode;
    let pick = |h: Hue, l: u16, d: u16| level(h, if dark { d } else { l });
    let before = (
        v.error_fg_color,
        v.warn_fg_color,
        v.hyperlink_color,
        v.selection.bg_fill,
        v.selection.stroke.color,
        v.weak_text_color,
        v.widgets.noninteractive.fg_stroke.color,
    );
    v.error_fg_color = pick(Hue::Red, 600, 500);
    v.warn_fg_color = pick(Hue::Mustard, 600, 400);
    v.hyperlink_color = pick(Hue::Azure, 600, 400);
    v.selection.bg_fill = pick(Hue::Azure, 200, 800);
    v.selection.stroke.color = pick(Hue::Azure, 800, 200);
    // notes and captions: at least 4.5:1 on the window, still quieter than the text
    v.weak_text_color = Some(Color32::from_gray(if dark { 152 } else { 104 }));
    if dark {
        v.widgets.noninteractive.fg_stroke.color = Color32::from_gray(200);
    }
    before
        != (
            v.error_fg_color,
            v.warn_fg_color,
            v.hyperlink_color,
            v.selection.bg_fill,
            v.selection.stroke.color,
            v.weak_text_color,
            v.widgets.noninteractive.fg_stroke.color,
        )
}
