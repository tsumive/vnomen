//! Vector icons. Each SVG is drawn in white and tinted at paint time, and
//! `Image::paint_at` rasterizes it at the exact pixel size, so icons stay
//! sharp at any DPI or zoom level.

use eframe::egui::{ImageSource, include_image};

pub const CLI: ImageSource<'static> = include_image!("../assets/icons/cli.svg");
pub const COPY: ImageSource<'static> = include_image!("../assets/icons/copy.svg");
pub const FIND: ImageSource<'static> = include_image!("../assets/icons/find.svg");
pub const DELETE: ImageSource<'static> = include_image!("../assets/icons/delete.svg");
pub const FACTORIAL: ImageSource<'static> = include_image!("../assets/icons/factorial.svg");
pub const FRACTION: ImageSource<'static> = include_image!("../assets/icons/fraction.svg");
pub const FUNCTION: ImageSource<'static> = include_image!("../assets/icons/function.svg");
pub const GRID: ImageSource<'static> = include_image!("../assets/icons/grid.svg");
pub const GUIDE: ImageSource<'static> = include_image!("../assets/icons/guide.svg");
pub const HELP: ImageSource<'static> = include_image!("../assets/icons/help.svg");
pub const MATH: ImageSource<'static> = include_image!("../assets/icons/math.svg");
pub const MATRIX: ImageSource<'static> = include_image!("../assets/icons/matrix.svg");
pub const NATURAL: ImageSource<'static> = include_image!("../assets/icons/natural.svg");
pub const NEW: ImageSource<'static> = include_image!("../assets/icons/new.svg");
pub const OPEN: ImageSource<'static> = include_image!("../assets/icons/open.svg");
pub const PI: ImageSource<'static> = include_image!("../assets/icons/pi.svg");
pub const PLOT: ImageSource<'static> = include_image!("../assets/icons/plot.svg");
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
pub const SECTIONS: ImageSource<'static> = include_image!("../assets/icons/sections.svg");
pub const PDF: ImageSource<'static> = include_image!("../assets/icons/pdf.svg");
pub const FSA: ImageSource<'static> = include_image!("../assets/icons/fsa.svg");
pub const ALIGN_LEFT: ImageSource<'static> = include_image!("../assets/icons/align_left.svg");
pub const ALIGN_CENTER: ImageSource<'static> = include_image!("../assets/icons/align_center.svg");
pub const ALIGN_RIGHT: ImageSource<'static> = include_image!("../assets/icons/align_right.svg");
pub const ALIGN_JUSTIFY: ImageSource<'static> = include_image!("../assets/icons/align_justify.svg");
pub const LINE_SPACING: ImageSource<'static> = include_image!("../assets/icons/line_spacing.svg");
