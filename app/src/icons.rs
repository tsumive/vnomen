//! Vector icons. Each SVG is drawn in white and tinted at paint time, and
//! `Image::paint_at` rasterizes it at the exact pixel size, so icons stay
//! sharp at any DPI or zoom level.

use eframe::egui::{self, Color32, ImageSource, include_image};

pub const CLI: ImageSource<'static> = include_image!("../assets/icons/cli.svg");
pub const TABLE: ImageSource<'static> = include_image!("../assets/icons/table.svg");
pub const INCLUDE: ImageSource<'static> = include_image!("../assets/icons/include.svg");
pub const HEADER: ImageSource<'static> = include_image!("../assets/icons/header.svg");
pub const FOOTER: ImageSource<'static> = include_image!("../assets/icons/footer.svg");
pub const COPY: ImageSource<'static> = include_image!("../assets/icons/copy.svg");
pub const FIND: ImageSource<'static> = include_image!("../assets/icons/find.svg");
pub const DELETE: ImageSource<'static> = include_image!("../assets/icons/delete.svg");
pub const FACTORIAL: ImageSource<'static> = include_image!("../assets/icons/factorial.svg");
pub const FRACTION: ImageSource<'static> = include_image!("../assets/icons/fraction.svg");
pub const FUNCTION: ImageSource<'static> = include_image!("../assets/icons/function.svg");
pub const GRID: ImageSource<'static> = include_image!("../assets/icons/grid.svg");
pub const INTRODUCTION: ImageSource<'static> = include_image!("../assets/icons/introduction.svg");
pub const GUIDE: ImageSource<'static> = include_image!("../assets/icons/guide.svg");
pub const NAMES: ImageSource<'static> = include_image!("../assets/icons/names.svg");
pub const ABOUT: ImageSource<'static> = include_image!("../assets/icons/about.svg");
pub const HELP: ImageSource<'static> = include_image!("../assets/icons/help.svg");
pub const MATH: ImageSource<'static> = include_image!("../assets/icons/math.svg");
pub const MATRIX: ImageSource<'static> = include_image!("../assets/icons/matrix.svg");
pub const NATURAL: ImageSource<'static> = include_image!("../assets/icons/natural.svg");
pub const NEW: ImageSource<'static> = include_image!("../assets/icons/new.svg");
pub const OPEN: ImageSource<'static> = include_image!("../assets/icons/open.svg");
pub const PLOT: ImageSource<'static> = include_image!("../assets/icons/plot.svg");
pub const SURFACE: ImageSource<'static> = include_image!("../assets/icons/surface.svg");
pub const CONTOUR: ImageSource<'static> = include_image!("../assets/icons/contour.svg");
pub const PLOT_GRID: ImageSource<'static> = include_image!("../assets/icons/plot_grid.svg");
pub const PLOT_LINE: ImageSource<'static> = include_image!("../assets/icons/plot_line.svg");
pub const PLOT_LINE_DOTS: ImageSource<'static> =
    include_image!("../assets/icons/plot_line_dots.svg");
pub const LEGEND: ImageSource<'static> = include_image!("../assets/icons/legend.svg");
pub const POWER: ImageSource<'static> = include_image!("../assets/icons/power.svg");
pub const RECALC: ImageSource<'static> = include_image!("../assets/icons/recalc.svg");
pub const REDO: ImageSource<'static> = include_image!("../assets/icons/redo.svg");
pub const SAVE: ImageSource<'static> = include_image!("../assets/icons/save.svg");
pub const SQRT: ImageSource<'static> = include_image!("../assets/icons/sqrt.svg");
pub const TEXT: ImageSource<'static> = include_image!("../assets/icons/text.svg");
pub const THEME: ImageSource<'static> = include_image!("../assets/icons/theme.svg");
pub const UNDO: ImageSource<'static> = include_image!("../assets/icons/undo.svg");
pub const ZOOM_IN: ImageSource<'static> = include_image!("../assets/icons/zoom_in.svg");
pub const ZOOM_OUT: ImageSource<'static> = include_image!("../assets/icons/zoom_out.svg");
pub const ZOOM_RESET: ImageSource<'static> = include_image!("../assets/icons/zoom_reset.svg");
pub const UNITS_TABLE: ImageSource<'static> = include_image!("../assets/icons/units_table.svg");
pub const PICTURE: ImageSource<'static> = include_image!("../assets/icons/picture.svg");
pub const PAGES: ImageSource<'static> = include_image!("../assets/icons/pages.svg");
pub const PAGE_SETUP: ImageSource<'static> = include_image!("../assets/icons/page_setup.svg");
pub const SECTIONS: ImageSource<'static> = include_image!("../assets/icons/sections.svg");
pub const PDF: ImageSource<'static> = include_image!("../assets/icons/pdf.svg");
pub const FSA: ImageSource<'static> = include_image!("../assets/icons/fsa.svg");
pub const ALIGN_LEFT: ImageSource<'static> = include_image!("../assets/icons/align_left.svg");
pub const ALIGN_CENTER: ImageSource<'static> = include_image!("../assets/icons/align_center.svg");
pub const ALIGN_RIGHT: ImageSource<'static> = include_image!("../assets/icons/align_right.svg");
pub const ALIGN_JUSTIFY: ImageSource<'static> = include_image!("../assets/icons/align_justify.svg");
pub const LINE_SPACING: ImageSource<'static> = include_image!("../assets/icons/line_spacing.svg");
// right-click menus
pub const CUT: ImageSource<'static> = include_image!("../assets/icons/cut.svg");
pub const PASTE: ImageSource<'static> = include_image!("../assets/icons/paste.svg");
pub const REGIONS_LEFT: ImageSource<'static> = include_image!("../assets/icons/regions_left.svg");
pub const REGIONS_MIDDLE: ImageSource<'static> =
    include_image!("../assets/icons/regions_middle.svg");
pub const REGIONS_RIGHT: ImageSource<'static> = include_image!("../assets/icons/regions_right.svg");
pub const REGIONS_EQUAL: ImageSource<'static> = include_image!("../assets/icons/regions_equal.svg");
pub const TABLE_INSERT: ImageSource<'static> = include_image!("../assets/icons/table_insert.svg");
pub const TABLE_DELETE: ImageSource<'static> = include_image!("../assets/icons/table_delete.svg");
pub const ROW_ABOVE: ImageSource<'static> = include_image!("../assets/icons/row_above.svg");
pub const ROW_BELOW: ImageSource<'static> = include_image!("../assets/icons/row_below.svg");
pub const COLUMN_LEFT: ImageSource<'static> = include_image!("../assets/icons/column_left.svg");
pub const COLUMN_RIGHT: ImageSource<'static> = include_image!("../assets/icons/column_right.svg");
pub const ROW_DELETE: ImageSource<'static> = include_image!("../assets/icons/row_delete.svg");
pub const COLUMN_DELETE: ImageSource<'static> = include_image!("../assets/icons/column_delete.svg");
pub const HEADING_ROWS: ImageSource<'static> = include_image!("../assets/icons/heading_rows.svg");
pub const OPTIONS: ImageSource<'static> = include_image!("../assets/icons/options.svg");
pub const CLOSE_GAP: ImageSource<'static> = include_image!("../assets/icons/close_gap.svg");
pub const ORIGINAL_SIZE: ImageSource<'static> = include_image!("../assets/icons/original_size.svg");
pub const FIT_WIDTH: ImageSource<'static> = include_image!("../assets/icons/fit_width.svg");
pub const FOLD: ImageSource<'static> = include_image!("../assets/icons/fold.svg");
pub const UNFOLD: ImageSource<'static> = include_image!("../assets/icons/unfold.svg");
pub const SECTION_REMOVE: ImageSource<'static> =
    include_image!("../assets/icons/section_remove.svg");

// ── Colour accents ("accent detail") ─────────────────────────────────
// Each icon is split in two: the outline (tinted with the text colour, so it
// follows the theme) and one key part drawn in colour from the palette.

/// What an icon's coloured part stands for; the palette decides the colour.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    /// files, editing, view, help
    Blue,
    /// new, recalculate, pictures, the CLI
    Green,
    /// folders
    Amber,
    /// delete, PDF
    Red,
    /// math
    Purple,
    /// plots
    Orange,
    /// units (the page's unit colour)
    Teal,
    /// page layout
    Slate,
    /// theme
    Gold,
}

/// Colour only where it means something (as Fluent's system icons and SF
/// Symbols' multicolour do): danger red, folders mustard, creating and
/// calculating turquoise (the unit colour). Everything else stays in the
/// text colour.
fn role_color(role: Role) -> Option<Color32> {
    use crate::palette::{Hue, tone};
    match role {
        Role::Red => Some(tone(Hue::Red, 600, 400)),
        Role::Amber => Some(tone(Hue::Mustard, 500, 400)),
        Role::Green | Role::Teal => Some(tone(Hue::Turquoise, 600, 400)),
        Role::Blue | Role::Purple | Role::Orange | Role::Slate | Role::Gold => None,
    }
}

/// The coloured part of `icon`, if it has one.
fn accent(icon: &ImageSource<'_>) -> Option<(ImageSource<'static>, Role)> {
    let ImageSource::Bytes { uri, .. } = icon else {
        return None;
    };
    if uri.contains("/accent/") {
        return None;
    }
    let name = uri.strip_suffix(".svg")?.rsplit('/').next()?;
    Some(match name {
        "about" => (
            include_image!("../assets/icons/accent/about.svg"),
            Role::Blue,
        ),
        "cli" => (
            include_image!("../assets/icons/accent/cli.svg"),
            Role::Green,
        ),
        "copy" => (
            include_image!("../assets/icons/accent/copy.svg"),
            Role::Blue,
        ),
        "delete" => (
            include_image!("../assets/icons/accent/delete.svg"),
            Role::Red,
        ),
        "factorial" => (
            include_image!("../assets/icons/accent/factorial.svg"),
            Role::Purple,
        ),
        "find" => (
            include_image!("../assets/icons/accent/find.svg"),
            Role::Blue,
        ),
        "fraction" => (
            include_image!("../assets/icons/accent/fraction.svg"),
            Role::Purple,
        ),
        "fsa" => (
            include_image!("../assets/icons/accent/fsa.svg"),
            Role::Purple,
        ),
        "function" => (
            include_image!("../assets/icons/accent/function.svg"),
            Role::Purple,
        ),
        "guide" => (
            include_image!("../assets/icons/accent/guide.svg"),
            Role::Blue,
        ),
        "help" => (
            include_image!("../assets/icons/accent/help.svg"),
            Role::Blue,
        ),
        "line_spacing" => (
            include_image!("../assets/icons/accent/line_spacing.svg"),
            Role::Blue,
        ),
        "math" => (
            include_image!("../assets/icons/accent/math.svg"),
            Role::Purple,
        ),
        "table" => (
            include_image!("../assets/icons/accent/table.svg"),
            Role::Purple,
        ),
        "matrix" => (
            include_image!("../assets/icons/accent/matrix.svg"),
            Role::Purple,
        ),
        "names" => (
            include_image!("../assets/icons/accent/names.svg"),
            Role::Teal,
        ),
        "natural" => (
            include_image!("../assets/icons/accent/natural.svg"),
            Role::Purple,
        ),
        "new" => (
            include_image!("../assets/icons/accent/new.svg"),
            Role::Green,
        ),
        "open" => (
            include_image!("../assets/icons/accent/open.svg"),
            Role::Amber,
        ),
        "page_setup" => (
            include_image!("../assets/icons/accent/page_setup.svg"),
            Role::Slate,
        ),
        "pages" => (
            include_image!("../assets/icons/accent/pages.svg"),
            Role::Slate,
        ),
        "pdf" => (include_image!("../assets/icons/accent/pdf.svg"), Role::Red),
        "picture" => (
            include_image!("../assets/icons/accent/picture.svg"),
            Role::Green,
        ),
        "plot" => (
            include_image!("../assets/icons/accent/plot.svg"),
            Role::Orange,
        ),
        "surface" => (
            include_image!("../assets/icons/accent/surface.svg"),
            Role::Orange,
        ),
        "contour" => (
            include_image!("../assets/icons/accent/contour.svg"),
            Role::Orange,
        ),
        "power" => (
            include_image!("../assets/icons/accent/power.svg"),
            Role::Purple,
        ),
        "recalc" => (
            include_image!("../assets/icons/accent/recalc.svg"),
            Role::Green,
        ),
        "redo" => (
            include_image!("../assets/icons/accent/redo.svg"),
            Role::Blue,
        ),
        "save" => (
            include_image!("../assets/icons/accent/save.svg"),
            Role::Blue,
        ),
        "sections" => (
            include_image!("../assets/icons/accent/sections.svg"),
            Role::Blue,
        ),
        "sqrt" => (
            include_image!("../assets/icons/accent/sqrt.svg"),
            Role::Purple,
        ),
        "text" => (
            include_image!("../assets/icons/accent/text.svg"),
            Role::Blue,
        ),
        "theme" => (
            include_image!("../assets/icons/accent/theme.svg"),
            Role::Gold,
        ),
        "undo" => (
            include_image!("../assets/icons/accent/undo.svg"),
            Role::Blue,
        ),
        "units_table" => (
            include_image!("../assets/icons/accent/units_table.svg"),
            Role::Teal,
        ),
        "zoom_in" => (
            include_image!("../assets/icons/accent/zoom_in.svg"),
            Role::Blue,
        ),
        "zoom_out" => (
            include_image!("../assets/icons/accent/zoom_out.svg"),
            Role::Blue,
        ),
        "cut" => (include_image!("../assets/icons/accent/cut.svg"), Role::Blue),
        "paste" => (
            include_image!("../assets/icons/accent/paste.svg"),
            Role::Amber,
        ),
        "regions_left" => (
            include_image!("../assets/icons/accent/regions_left.svg"),
            Role::Blue,
        ),
        "regions_middle" => (
            include_image!("../assets/icons/accent/regions_middle.svg"),
            Role::Blue,
        ),
        "regions_right" => (
            include_image!("../assets/icons/accent/regions_right.svg"),
            Role::Blue,
        ),
        "regions_equal" => (
            include_image!("../assets/icons/accent/regions_equal.svg"),
            Role::Blue,
        ),
        "table_insert" => (
            include_image!("../assets/icons/accent/table_insert.svg"),
            Role::Green,
        ),
        "table_delete" => (
            include_image!("../assets/icons/accent/table_delete.svg"),
            Role::Red,
        ),
        "row_above" => (
            include_image!("../assets/icons/accent/row_above.svg"),
            Role::Green,
        ),
        "row_below" => (
            include_image!("../assets/icons/accent/row_below.svg"),
            Role::Green,
        ),
        "column_left" => (
            include_image!("../assets/icons/accent/column_left.svg"),
            Role::Green,
        ),
        "column_right" => (
            include_image!("../assets/icons/accent/column_right.svg"),
            Role::Green,
        ),
        "row_delete" => (
            include_image!("../assets/icons/accent/row_delete.svg"),
            Role::Red,
        ),
        "column_delete" => (
            include_image!("../assets/icons/accent/column_delete.svg"),
            Role::Red,
        ),
        "heading_rows" => (
            include_image!("../assets/icons/accent/heading_rows.svg"),
            Role::Blue,
        ),
        "options" => (
            include_image!("../assets/icons/accent/options.svg"),
            Role::Blue,
        ),
        "close_gap" => (
            include_image!("../assets/icons/accent/close_gap.svg"),
            Role::Blue,
        ),
        "original_size" => (
            include_image!("../assets/icons/accent/original_size.svg"),
            Role::Blue,
        ),
        "fit_width" => (
            include_image!("../assets/icons/accent/fit_width.svg"),
            Role::Blue,
        ),
        "fold" => (
            include_image!("../assets/icons/accent/fold.svg"),
            Role::Blue,
        ),
        "unfold" => (
            include_image!("../assets/icons/accent/unfold.svg"),
            Role::Blue,
        ),
        "section_remove" => (
            include_image!("../assets/icons/accent/section_remove.svg"),
            Role::Red,
        ),
        "zoom_reset" => (
            include_image!("../assets/icons/accent/zoom_reset.svg"),
            Role::Blue,
        ),
        _ => return None,
    })
}

/// Draw a ribbon icon: the outline in `color`, the accent part in its palette
/// colour (in `color` too when the button is unavailable or the scheme has no
/// colour for it).
pub fn paint(
    ui: &egui::Ui,
    icon: ImageSource<'static>,
    rect: egui::Rect,
    color: Color32,
    enabled: bool,
) {
    draw(ui, icon, rect, color, enabled.then_some(color));
}

/// The same for a menu, as in Word: a part without a colour of its own is blue.
pub fn paint_in_menu(
    ui: &egui::Ui,
    icon: ImageSource<'static>,
    rect: egui::Rect,
    color: Color32,
    enabled: bool,
) {
    let accent = enabled.then(crate::palette::accent);
    draw(ui, icon, rect, color, accent);
}

/// `plain`: the colour of an accent part without its own; `None`: unavailable,
/// all in `color`.
fn draw(
    ui: &egui::Ui,
    icon: ImageSource<'static>,
    rect: egui::Rect,
    color: Color32,
    plain: Option<Color32>,
) {
    let part = accent(&icon);
    egui::Image::new(icon).tint(color).paint_at(ui, rect);
    if let Some((part, role)) = part {
        let tint = plain.map_or(color, |p| role_color(role).unwrap_or(p));
        egui::Image::new(part).tint(tint).paint_at(ui, rect);
    }
}
