//! An SVG drawn to PNG (plots and SVG pictures in Word documents). Shared
//! with the command-line program, which includes this file.

use resvg::{tiny_skia, usvg};
use std::sync::{Arc, OnceLock};

/// Pixels per page unit (1/96 in): 3 gives 288 dpi.
const SCALE: f32 = 3.0;

const JAKARTA: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/PlusJakartaSans-Regular.ttf"),
    include_bytes!("../assets/fonts/PlusJakartaSans-Bold.ttf"),
    include_bytes!("../assets/fonts/PlusJakartaSans-Italic.ttf"),
    include_bytes!("../assets/fonts/PlusJakartaSans-BoldItalic.ttf"),
];

/// `svg` drawn on white at `w` × `h` page units, as PNG bytes.
pub fn svg_to_png(svg: &str, w: f32, h: f32) -> Option<Vec<u8>> {
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    let options = usvg::Options {
        fontdb: FONTS
            .get_or_init(|| {
                let mut db = usvg::fontdb::Database::new();
                db.load_system_fonts();
                // the text font of the app, which need not be installed
                for face in JAKARTA {
                    db.load_font_data(face.to_vec());
                }
                Arc::new(db)
            })
            .clone(),
        ..usvg::Options::default()
    };
    let tree = usvg::Tree::from_str(svg, &options).ok()?;
    let (pw, ph) = (
        (w * SCALE).ceil().max(1.0) as u32,
        (h * SCALE).ceil().max(1.0) as u32,
    );
    let mut pixmap = tiny_skia::Pixmap::new(pw, ph)?;
    pixmap.fill(tiny_skia::Color::WHITE);
    let size = tree.size();
    let transform =
        tiny_skia::Transform::from_scale(pw as f32 / size.width(), ph as f32 / size.height());
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    pixmap.encode_png().ok()
}
