//! Fonts for math: Libertinus Math is built in (SIL Open Font License, see
//! `assets/fonts/OFL-Libertinus.txt`), and so is the text font Plus Jakarta
//! Sans (same license, `assets/fonts/OFL-PlusJakartaSans.txt`). Any font installed in the system can be
//! chosen instead from the Home tab. Math text uses the egui font family
//! [`math_family`]: the chosen font first, then Libertinus Math and the
//! interface fonts for any glyph it lacks.

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};
use std::sync::{Arc, Mutex};

/// Name of the built-in math font, as shown in the font menu.
pub const BUILTIN: &str = "Libertinus Math";
static LIBERTINUS: &[u8] = include_bytes!("../assets/fonts/LibertinusMath-Regular.otf");

const FAMILY: &str = "math";
const USER_FONT: &str = "math-user";

/// The egui font family used for all math on the page.
pub fn math_family() -> FontFamily {
    FontFamily::Name(FAMILY.into())
}

struct Installed {
    collection: fontique::Collection,
    cache: fontique::SourceCache,
    names: Arc<Vec<String>>,
}

/// The fonts installed in the system: listed on a background thread at start-up
/// (that takes a moment), then loaded by family name on request.
#[derive(Clone, Default)]
pub struct FontLibrary {
    state: Arc<Mutex<Option<Installed>>>,
}

impl FontLibrary {
    pub fn start(ctx: &egui::Context) -> Self {
        let lib = Self::default();
        let state = lib.state.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut collection = fontique::Collection::new(fontique::CollectionOptions {
                shared: false,
                system_fonts: true,
            });
            let mut names: Vec<String> = collection
                .family_names()
                // "@Font" entries are the vertical-text variants of CJK fonts on Windows
                .filter(|n| !n.starts_with('@') && *n != BUILTIN)
                .map(String::from)
                .collect();
            names.sort_by_key(|n| n.to_lowercase());
            names.dedup();
            let cache = fontique::SourceCache::new(fontique::SourceCacheOptions::default());
            if let Ok(mut s) = state.lock() {
                *s = Some(Installed {
                    collection,
                    cache,
                    names: Arc::new(names),
                });
            }
            ctx.request_repaint();
        });
        lib
    }

    /// Installed family names, sorted; `None` while they are still being listed.
    pub fn names(&self) -> Option<Arc<Vec<String>>> {
        self.state.lock().ok()?.as_ref().map(|s| s.names.clone())
    }

    /// The regular face of an installed family (waits for the listing if needed).
    pub fn load(&self, family: &str) -> Option<FontData> {
        self.load_face(family, false, false)
    }

    /// The face of an installed family closest to bold / italic (the regular
    /// face when it has none).
    pub fn load_face(&self, family: &str, bold: bool, italic: bool) -> Option<FontData> {
        for _ in 0..200 {
            if self.state.lock().ok()?.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let mut guard = self.state.lock().ok()?;
        let s = guard.as_mut()?;
        let info = s.collection.family_by_name(family)?;
        let font = if bold || italic {
            let style = if italic {
                fontique::FontStyle::Italic
            } else {
                fontique::FontStyle::Normal
            };
            let weight = if bold {
                fontique::FontWeight::BOLD
            } else {
                fontique::FontWeight::NORMAL
            };
            info.match_font(fontique::FontWidth::NORMAL, style, weight, false)
                .or(info.default_font())?
                .clone()
        } else {
            info.default_font()?.clone()
        };
        let blob = font.load(Some(&mut s.cache))?;
        Some(FontData::from_blob(blob.into_raw_parts().0, font.index()))
    }
}

/// True when the font has the Unicode math italic letters (𝑥, 𝐹): then names are
/// drawn with those real italic glyphs instead of slanted upright letters.
fn has_math_italic(data: &FontData) -> bool {
    use skrifa::MetadataProvider;
    skrifa::FontRef::from_index((*data.font).as_ref(), data.index)
        .is_ok_and(|f| ['𝑥', '𝐹'].iter().all(|c| f.charmap().map(*c).is_some()))
}

/// Fonts set up so far: the math font and the text faces loaded for text
/// regions (kept so that changing one does not drop the others).
type LoadedFonts = (Option<FontData>, Vec<(String, FontData)>);
static INSTALLED: Mutex<LoadedFonts> = Mutex::new((None, Vec::new()));

/// The default font of text regions (has bold and italic faces).
pub const TEXT_DEFAULT: &str = engine::richtext::DEFAULT_FONT;

static JAKARTA: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/PlusJakartaSans-Regular.ttf"),
    include_bytes!("../assets/fonts/PlusJakartaSans-Bold.ttf"),
    include_bytes!("../assets/fonts/PlusJakartaSans-Italic.ttf"),
    include_bytes!("../assets/fonts/PlusJakartaSans-BoldItalic.ttf"),
];

/// A face of a font built into the app (the default text font), so text looks
/// the same on every computer whether or not the font is installed there.
pub fn bundled_text_face(family: &str, bold: bool, italic: bool) -> Option<FontData> {
    (family == TEXT_DEFAULT)
        .then(|| FontData::from_static(JAKARTA[usize::from(bold) + 2 * usize::from(italic)]))
}

/// The egui family of a text face: `family`, bold and/or italic.
pub fn text_family(family: &str, bold: bool, italic: bool) -> FontFamily {
    FontFamily::Name(
        format!(
            "text:{family}|{}{}",
            if bold { "b" } else { "" },
            if italic { "i" } else { "" }
        )
        .into(),
    )
}

/// Set up the fonts with `chosen` as the math font (`None`: Libertinus Math).
/// Returns whether the math font has real italic letters.
pub fn install(ctx: &egui::Context, chosen: Option<FontData>) -> bool {
    let builtin = FontData::from_static(LIBERTINUS);
    let primary = chosen.unwrap_or_else(|| builtin.clone());
    let italic = has_math_italic(&primary);
    if let Ok(mut g) = INSTALLED.lock() {
        g.0 = Some(primary);
    }
    apply(ctx);
    italic
}

/// Add a text face (once); usable from the next frame, see [`text_face_ready`].
pub fn add_text_face(ctx: &egui::Context, family: &FontFamily, data: FontData) {
    let FontFamily::Name(key) = family else {
        return;
    };
    if let Ok(mut g) = INSTALLED.lock() {
        if g.1.iter().any(|(k, _)| k == key.as_ref()) {
            return;
        }
        g.1.push((key.to_string(), data));
    }
    apply(ctx);
}

fn apply(ctx: &egui::Context) {
    let Ok(g) = INSTALLED.lock() else { return };
    let mut defs = FontDefinitions::default();
    let builtin = FontData::from_static(LIBERTINUS);
    let primary = g.0.clone().unwrap_or_else(|| builtin.clone());
    defs.font_data.insert(BUILTIN.into(), Arc::new(builtin));
    defs.font_data.insert(USER_FONT.into(), Arc::new(primary));
    let ui_fonts = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut family = vec![USER_FONT.to_string(), BUILTIN.to_string()];
    family.extend(ui_fonts.clone());
    defs.families.insert(math_family(), family);
    for (key, data) in &g.1 {
        defs.font_data.insert(key.clone(), Arc::new(data.clone()));
        let mut chain = vec![key.clone()];
        chain.extend(ui_fonts.clone());
        defs.families
            .insert(FontFamily::Name(key.as_str().into()), chain);
    }
    ctx.set_fonts(defs);
}

/// True once a text face added with [`add_text_face`] can be used for layout.
pub fn text_face_ready(ctx: &egui::Context, family: &FontFamily) -> bool {
    ctx.fonts(|f| f.families().contains(family))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_font_is_built_in() {
        for (b, i) in [(false, false), (true, false), (false, true), (true, true)] {
            assert!(bundled_text_face(TEXT_DEFAULT, b, i).is_some());
        }
        assert!(bundled_text_face("Arial", false, false).is_none());
    }

    #[test]
    fn libertinus_has_math_italics() {
        assert!(has_math_italic(&FontData::from_static(LIBERTINUS)));
    }
}
