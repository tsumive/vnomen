//! Picture regions: PNG, JPEG and SVG files placed on the page.
//!
//! A picture is stored inside the worksheet (base64), so the file stays
//! self-contained. Pasted bitmaps and pasted JPEG files are stored as PNG; SVG
//! stays vector and is rasterized at the size it is shown.
//!
//! Ways in: Insert → Picture (from a file, or paste), Ctrl+V with a bitmap on the
//! clipboard, and dropping image files onto the page.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use eframe::egui::{
    self, Color32, ColorImage, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle,
    Ui, pos2, vec2,
};
use engine::{Picture, RegionKind};

use crate::VnomenApp;
use crate::canvas::{CONTENT_WIDTH, GRID, snap};
use crate::{icons, menu};

/// Smallest shown side of a picture, in points.
const MIN_SIDE: f32 = 20.0;

/// Decoded pictures, by region: a texture for the screen and the pixels (for printing).
#[derive(Default)]
pub(crate) struct PictureCache {
    entries: HashMap<u64, Entry>,
    /// Pixels already at hand for new picture data (a pasted bitmap), by
    /// fingerprint, so it is not decoded again from the PNG just made.
    seeded: HashMap<u64, Arc<ColorImage>>,
}

struct Entry {
    /// What the texture was made from: data hash and (for SVG) pixel size.
    key: (u64, [usize; 2]),
    texture: TextureHandle,
    pub image: Arc<ColorImage>,
    /// Pixel size of the picture itself (for raster pictures, the image's size).
    natural: [usize; 2],
}

/// A cheap fingerprint of picture data (checked every frame): where the shared
/// data lives, its length, and a sample of its bytes.
fn fingerprint(data: &Arc<str>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (Arc::as_ptr(data) as *const u8 as usize, data.len()).hash(&mut h);
    let b = data.as_bytes();
    let step = (b.len() / 256).max(1);
    for i in (0..b.len()).step_by(step) {
        b[i].hash(&mut h);
    }
    h.finish()
}

/// Pixels of a picture. Raster pictures decode at their own size; SVG is drawn
/// at `want` pixels (width, height).
pub(crate) fn decode(picture: &Picture, want: [usize; 2]) -> Result<ColorImage, String> {
    let bytes = picture.bytes();
    if picture.format == "svg" {
        let hint = egui::SizeHint::Size {
            width: want[0].max(1) as u32,
            height: want[1].max(1) as u32,
            maintain_aspect_ratio: false,
        };
        return egui_extras::image::load_svg_bytes_with_size(
            &bytes,
            hint,
            &resvg::usvg::Options::default(),
        );
    }
    let img = image::load_from_memory(&bytes)
        .map_err(|e| e.to_string())?
        .to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
}

/// The shown size for a picture `w × h` pixels: 1 px = 1 pt, at most the
/// page's content width and 600 pt high.
fn natural_size(w: f32, h: f32) -> (f32, f32) {
    let scale = (CONTENT_WIDTH / w).min(600.0 / h).min(1.0);
    (
        (w * scale).round().max(MIN_SIDE),
        (h * scale).round().max(MIN_SIDE),
    )
}

/// PNG bytes of an RGBA image.
fn encode_png(image: &ColorImage) -> Result<Vec<u8>, String> {
    let [w, h] = image.size;
    let rgba: Vec<u8> = image
        .pixels
        .iter()
        .flat_map(|c| c.to_srgba_unmultiplied())
        .collect();
    // lossless either way; the fast setting only makes the file a little bigger
    use image::ImageEncoder;
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new_with_quality(
        &mut out,
        image::codecs::png::CompressionType::Fast,
        image::codecs::png::FilterType::Adaptive,
    )
    .write_image(&rgba, w as u32, h as u32, image::ExtendedColorType::Rgba8)
    .map_err(|e| e.to_string())?;
    Ok(out)
}

/// A picture from a bitmap (pasted): stored as PNG.
pub(crate) fn from_bitmap(image: &ColorImage) -> Result<Picture, String> {
    let png = encode_png(image)?;
    let (width, height) = natural_size(image.size[0] as f32, image.size[1] as f32);
    Ok(Picture {
        format: "png".into(),
        data: engine::base64::encode(&png).into(),
        width,
        height,
    })
}

/// A picture from a file. `to_png`: store anything but PNG and SVG as PNG
/// (used for pasted files).
pub(crate) fn from_file(path: &Path, to_png: bool) -> Result<Picture, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "svg" => {
            let tree = resvg::usvg::Tree::from_data(&bytes, &resvg::usvg::Options::default())
                .map_err(|e| format!("not a readable SVG: {e}"))?;
            let (width, height) = natural_size(tree.size().width(), tree.size().height());
            Ok(Picture {
                format: "svg".into(),
                data: engine::base64::encode(&bytes).into(),
                width,
                height,
            })
        }
        "png" | "jpg" | "jpeg" => {
            let img = image::load_from_memory(&bytes)
                .map_err(|e| format!("not a readable picture: {e}"))?;
            let (width, height) = natural_size(img.width() as f32, img.height() as f32);
            if ext == "png" || !to_png {
                let format = if ext == "png" { "png" } else { "jpeg" };
                Ok(Picture {
                    format: format.into(),
                    data: engine::base64::encode(&bytes).into(),
                    width,
                    height,
                })
            } else {
                let rgba = img.to_rgba8();
                let ci = ColorImage::from_rgba_unmultiplied(
                    [rgba.width() as usize, rgba.height() as usize],
                    rgba.as_raw(),
                );
                Ok(Picture {
                    format: "png".into(),
                    data: engine::base64::encode(&encode_png(&ci)?).into(),
                    width,
                    height,
                })
            }
        }
        _ => Err(format!("{} is not a PNG, JPEG or SVG file", path.display())),
    }
}

pub(crate) fn is_picture_file(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("png" | "jpg" | "jpeg" | "svg")
    )
}

impl PictureCache {
    /// The texture for region `id`, decoding (or re-rasterizing an SVG for
    /// `px`, its pixel size on screen) when needed.
    fn texture(
        &mut self,
        ctx: &egui::Context,
        id: u64,
        picture: &Picture,
        px: [usize; 2],
    ) -> Option<&TextureHandle> {
        // SVG: re-draw in steps of ~25 %, so zooming does not redraw every frame
        let bucket = |v: usize| {
            if picture.format == "svg" {
                (v.max(8) as f32).log(1.25).round() as usize
            } else {
                0
            }
        };
        let key = (fingerprint(&picture.data), [bucket(px[0]), bucket(px[1])]);
        if self.entries.get(&id).is_none_or(|e| e.key != key) {
            let image = match self.seeded.remove(&key.0) {
                Some(img) if picture.format != "svg" => img,
                _ => Arc::new(decode(picture, px).ok()?),
            };
            let texture = ctx.load_texture(
                format!("picture-{id}"),
                image.clone(),
                egui::TextureOptions::LINEAR,
            );
            let natural = image.size;
            self.entries.insert(
                id,
                Entry {
                    key,
                    texture,
                    image,
                    natural,
                },
            );
        }
        self.entries.get(&id).map(|e| &e.texture)
    }

    /// The pixels of every picture shown, by texture (for printing).
    pub(crate) fn all_pixels(&self) -> HashMap<egui::TextureId, Arc<ColorImage>> {
        self.entries
            .values()
            .map(|e| (e.texture.id(), e.image.clone()))
            .collect()
    }

    /// Pixel size of the picture shown for region `id` (raster pictures).
    fn natural_px(&self, id: u64) -> Option<[usize; 2]> {
        self.entries.get(&id).map(|e| e.natural)
    }

    fn seed(&mut self, picture: &Picture, image: Arc<ColorImage>) {
        self.seeded.insert(fingerprint(&picture.data), image);
    }

    /// Forget pictures of regions that are gone.
    pub(crate) fn retain(&mut self, alive: impl Fn(u64) -> bool) {
        self.entries.retain(|id, _| alive(*id));
    }
}

impl VnomenApp {
    fn picture_mut(&mut self, id: u64) -> Option<&mut Picture> {
        match self.ws.region_mut(id).map(|r| &mut r.kind) {
            Some(RegionKind::Image(p)) => Some(p),
            _ => None,
        }
    }

    /// A picture region on the page: click selects, drag moves (Alt copies),
    /// the corner handle resizes (keeping the shape; Shift frees it).
    pub(crate) fn picture_region_ui(
        &mut self,
        ui: &mut Ui,
        id: u64,
        top_left: Pos2,
        picture: &Picture,
    ) -> Rect {
        let z = self.canvas_zoom;
        let outer = Rect::from_min_size(top_left, vec2(picture.width, picture.height) * z);
        let ppp = ui.ctx().pixels_per_point();
        let px = [
            (outer.width() * ppp).round() as usize,
            (outer.height() * ppp).round() as usize,
        ];
        let painter = ui.painter().clone();
        let weak = ui.visuals().weak_text_color();
        match self.pictures.texture(ui.ctx(), id, picture, px) {
            Some(t) => {
                painter.image(
                    t.id(),
                    outer,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            None => {
                painter.rect_filled(outer, 2, weak.gamma_multiply(0.1));
                painter.text(
                    outer.center(),
                    egui::Align2::CENTER_CENTER,
                    "picture can't be read",
                    egui::FontId::proportional(13.0 * z),
                    weak,
                );
            }
        }

        let selected = self.is_selected(id);
        let resp = ui.interact(
            outer,
            self.wid("vnomen-picture", id),
            Sense::click_and_drag(),
        );
        // a handle on each corner; the opposite corner stays put
        const NAMES: [&str; 4] = [
            "vnomen-picture-nw",
            "vnomen-picture-ne",
            "vnomen-picture-sw",
            "vnomen-picture-se",
        ];
        let corners = [
            outer.left_top(),
            outer.right_top(),
            outer.left_bottom(),
            outer.right_bottom(),
        ];
        let mut any_handle = false;
        let mut handles = Vec::new();
        for (k, c) in corners.iter().enumerate() {
            let hresp = ui.interact(
                Rect::from_center_size(*c, vec2(14.0, 14.0)),
                self.wid(NAMES[k], id),
                Sense::drag(),
            );
            any_handle |= hresp.hovered() || hresp.dragged();
            handles.push(hresp);
        }
        if selected {
            painter.rect_stroke(
                outer,
                2,
                Stroke::new(1.5, crate::palette::accent()),
                StrokeKind::Outside,
            );
            for c in corners {
                let h = Rect::from_center_size(c, vec2(9.0, 9.0));
                painter.rect_filled(h, 1, Color32::WHITE);
                painter.rect_stroke(
                    h,
                    1,
                    Stroke::new(1.5, crate::palette::accent()),
                    StrokeKind::Inside,
                );
            }
        } else if resp.hovered() || any_handle {
            painter.rect_stroke(
                outer,
                2,
                Stroke::new(1.0, weak.gamma_multiply(0.6)),
                StrokeKind::Outside,
            );
        }

        // ── resize from a corner ──
        let (rx, ry) = self
            .ws
            .regions
            .iter()
            .find(|r| r.id == id)
            .map_or((0.0, 0.0), |r| (r.x, r.y));
        let to_page = |p: Pos2| pos2(rx, ry) + (p - outer.min) / z;
        for (k, hresp) in handles.iter().enumerate() {
            let (left, top) = (k % 2 == 0, k < 2);
            if hresp.hovered() || hresp.dragged() {
                ui.ctx().set_cursor_icon(if left == top {
                    CursorIcon::ResizeNwSe
                } else {
                    CursorIcon::ResizeNeSw
                });
            }
            if hresp.drag_started() {
                self.drag_snapshot = Some(self.ws.clone());
                self.resize_aspect = picture.width / picture.height.max(1.0);
                // the corner across from the one dragged
                self.resize_fixed = to_page(corners[3 - k]);
            }
            if hresp.dragged()
                && let Some(p) = hresp.interact_pointer_pos()
            {
                let free = ui.input(|i| i.modifiers.shift);
                let aspect = self.resize_aspect;
                let fixed = self.resize_fixed;
                let at = to_page(p);
                let (mut w, mut h) = (
                    (at.x - fixed.x).abs().max(MIN_SIDE),
                    (at.y - fixed.y).abs().max(MIN_SIDE),
                );
                if !free {
                    // follow whichever side the pointer pulls further
                    w = w.max(h * aspect);
                    h = w / aspect;
                }
                let x = if left { fixed.x - w } else { fixed.x };
                let y = if top { fixed.y - h } else { fixed.y };
                if let Some(r) = self.ws.region_mut(id) {
                    (r.x, r.y) = (x.max(0.0), y.max(0.0));
                }
                if let Some(pic) = self.picture_mut(id) {
                    (pic.width, pic.height) = (w, h);
                }
                self.dirty = true;
            }
            if hresp.drag_stopped() {
                if let Some(pic) = self.picture_mut(id) {
                    (pic.width, pic.height) = (pic.width.round(), pic.height.round());
                }
                self.finish_drag();
            }
        }
        let hresp_hovered = any_handle;

        // ── select and move ──
        if resp.drag_started() {
            self.begin_move(id);
        }
        if resp.dragged() {
            let alt = ui.input(|i| i.modifiers.alt);
            ui.ctx().set_cursor_icon(if alt {
                CursorIcon::Copy
            } else {
                CursorIcon::Move
            });
            self.move_by(resp.drag_delta() / z);
        } else if resp.hovered() && !hresp_hovered {
            ui.ctx().set_cursor_icon(CursorIcon::Move);
        }
        if resp.drag_stopped() {
            let alt = ui.input(|i| i.modifiers.alt);
            self.end_move(alt);
        }
        if self.shift_click(&resp, id) {
            // added to the selection
        } else if resp.clicked() {
            self.stop_editing();
            self.prune_empty(None);
            self.group.clear();
            self.selected = Some(id);
        }
        self.region_menu(&resp, id, |app, ui| {
            let original = app
                .pictures
                .natural_px(id)
                .map(|[w, h]| natural_size(w as f32, h as f32));
            if picture.format != "svg"
                && let Some((w, h)) = original
                && menu::item(ui, icons::ORIGINAL_SIZE, "Original size", "").clicked()
            {
                app.resize_picture(id, w, h);
            }
            if menu::item(ui, icons::FIT_WIDTH, "Fit the page width", "").clicked() {
                let aspect = picture.width / picture.height.max(1.0);
                let w = app.geom().content_w;
                app.resize_picture(id, w, w / aspect);
            }
            menu::separator(ui);
        });
        outer
    }

    fn resize_picture(&mut self, id: u64, w: f32, h: f32) {
        self.push_undo(self.ws.clone());
        if let Some(pic) = self.picture_mut(id) {
            (pic.width, pic.height) = (w.round(), h.round());
        }
        self.dirty = true;
    }

    /// Put a picture on the page: at `at` (page points), or below the selected
    /// region, or after the last one; regions in the way move down.
    pub(crate) fn insert_picture(&mut self, picture: Picture, at: Option<Pos2>) {
        // pasted while writing in an empty region: the picture takes its place
        let replaced = self
            .editing
            .and_then(|id| {
                self.ws
                    .regions
                    .iter()
                    .find(|r| r.id == id && crate::canvas::is_blank(&r.kind))
            })
            .map(|r| (r.id, pos2(r.x, r.y)));
        let at = at.or(replaced.map(|r| r.1));
        if let Some((id, _)) = replaced {
            self.region_rects.remove(&id);
        }
        self.stop_editing();
        self.prune_empty(None);
        let anchor = self
            .selected
            .and_then(|id| self.region_rects.get(&id).copied());
        let (x, y) = match (at, anchor) {
            (Some(p), _) => (snap(p.x).max(0.0), snap(p.y).max(0.0)),
            (None, Some(r)) => (r.min.x, snap(r.max.y + GRID)),
            (None, None) => (
                0.0,
                snap(
                    self.region_rects
                        .values()
                        .map(|r| r.max.y + 2.0 * GRID)
                        .fold(0.0, f32::max),
                ),
            ),
        };
        let x = x.min((self.geom().content_w - picture.width).max(0.0));
        self.push_undo(self.ws.clone());
        let spot = Rect::from_min_size(pos2(x, y), vec2(picture.width, picture.height));
        if self.region_rects.values().any(|r| r.intersects(spot)) {
            let shift = snap(picture.height + GRID);
            for r in self.ws.regions.iter_mut().filter(|r| r.y >= y - 1.0) {
                r.y += shift;
            }
            for s in self.ws.sections.iter_mut().filter(|s| s.y > y) {
                s.y += shift;
            }
        }
        let id = self.ws.add_picture(x, y, picture);
        self.group.clear();
        self.selected = Some(id);
        self.dirty = true;
        self.status = "Picture added — drag a corner to resize (Shift: free shape)".into();
    }

    /// Insert → Picture → From file.
    pub(crate) fn insert_picture_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Insert picture")
            .add_filter("Pictures", &["png", "jpg", "jpeg", "svg"])
            .pick_file()
        else {
            return;
        };
        match from_file(&path, false) {
            Ok(p) => self.insert_picture(p, None),
            Err(e) => self.status = e,
        }
    }

    /// Insert → Picture → Paste: a bitmap, or picture files copied in Explorer.
    pub(crate) fn paste_picture(&mut self) {
        let mut clip = match arboard::Clipboard::new() {
            Ok(c) => c,
            Err(e) => {
                self.status = format!("clipboard: {e}");
                return;
            }
        };
        if let Ok(files) = clip.get().file_list() {
            let pictures: Vec<_> = files.iter().filter(|p| is_picture_file(p)).collect();
            if pictures.is_empty() {
                self.status = "The copied files are not PNG, JPEG or SVG pictures".into();
            }
            for path in pictures {
                match from_file(path, true) {
                    Ok(p) => self.insert_picture(p, None),
                    Err(e) => self.status = e,
                }
            }
            return;
        }
        match clip.get_image() {
            Ok(img) => {
                let ci = Arc::new(ColorImage::from_rgba_unmultiplied(
                    [img.width, img.height],
                    &img.bytes,
                ));
                match from_bitmap(&ci) {
                    Ok(p) => {
                        self.pictures.seed(&p, ci);
                        self.insert_picture(p, None)
                    }
                    Err(e) => self.status = e,
                }
            }
            Err(_) => self.status = "There is no picture on the clipboard".into(),
        }
    }

    /// Bitmaps pasted with Ctrl+V and image files dropped on the page.
    /// `page_at`: screen point → page point, for drops.
    pub(crate) fn picture_input(&mut self, ctx: &egui::Context, page_at: impl Fn(Pos2) -> Pos2) {
        let pasted: Vec<Arc<ColorImage>> = ctx.input_mut(|i| {
            let mut out = Vec::new();
            i.events.retain(|e| match e {
                egui::Event::PasteImage(img) => {
                    out.push(img.clone());
                    false
                }
                _ => true,
            });
            out
        });
        for img in pasted {
            match from_bitmap(&img) {
                Ok(p) => {
                    self.pictures.seed(&p, img);
                    self.insert_picture(p, None)
                }
                Err(e) => self.status = e,
            }
        }
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if dropped.is_empty() {
            return;
        }
        let at = ctx.input(|i| i.pointer.hover_pos()).map(&page_at);
        let mut offset = 0.0;
        for path in dropped {
            if !is_picture_file(&path) {
                continue;
            }
            match from_file(&path, false) {
                Ok(p) => {
                    let h = p.height;
                    self.insert_picture(p, at.map(|a| a + vec2(0.0, offset)));
                    offset += h + GRID;
                }
                Err(e) => self.status = e,
            }
        }
    }
}
/// Put a PNG on the clipboard as a bitmap.
pub(crate) fn copy_png(png: &[u8]) -> Result<(), String> {
    let img = image::load_from_memory(png)
        .map_err(|e| e.to_string())?
        .to_rgba8();
    let (width, height) = (img.width() as usize, img.height() as usize);
    arboard::Clipboard::new()
        .and_then(|mut c| {
            c.set_image(arboard::ImageData {
                width,
                height,
                bytes: img.into_raw().into(),
            })
        })
        .map_err(|e| e.to_string())
}
