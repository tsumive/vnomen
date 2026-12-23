//! Printing: the sheets of the worksheet are drawn off screen at print
//! resolution, rasterized here, laid out on paper (fit / actual size / poster
//! tiles / several per sheet / booklet) and written to a PDF that any PDF
//! viewer prints. The Print dialog previews the paper sheets.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{
    self, Color32, ColorImage, Id, LayerId, Order, Pos2, Rect, Stroke, StrokeKind, TextureHandle,
    TextureId, Ui, UiBuilder, Vec2,
    epaint::{ClippedShape, Primitive},
    pos2, vec2,
};
use engine::Paper;

use crate::VnomenApp;
use crate::dialogs::Ticks as _;
use crate::dialogs::{self, Answer, Dialog, Problem};
use crate::pages::PageGeom;
use crate::pdf::{self, PdfImage, PdfPage, PdfText, Placement};
use crate::ribbon::{Arrow, arrow_button};

/// Points (1/72 in) per page point (1/96 in).
const PT: f32 = 72.0 / 96.0;
/// Where the sheets are drawn while printing (far off screen).
const FAR: f32 = -60000.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Range {
    All,
    Current,
    Pages,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Size,
    Poster,
    Multiple,
    Booklet,
    Labels,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SizeMode {
    Fit,
    Actual,
    Shrink,
    Custom,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Orient {
    Auto,
    Portrait,
    Landscape,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Order2 {
    Horizontal,
    HorizontalReversed,
    Vertical,
    VerticalReversed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum BookletSides {
    Both,
    Front,
    Back,
}

/// What the PDF does with regions that have an error, or that overlap.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Flagged {
    /// As on screen: the error message (red mark), or the orange outline.
    Show,
    /// The regions, without the message or outline.
    Unmarked,
    /// Those regions are left out of the PDF.
    LeaveOut,
}

#[derive(Clone, PartialEq)]
pub(crate) struct PrintSettings {
    pub errors: Flagged,
    pub overlaps: Flagged,
    pub grayscale: bool,
    pub paper: Paper,
    pub range: Range,
    pub pages: String,
    pub mode: Mode,
    pub size_mode: SizeMode,
    pub scale: f32,
    pub orient: Orient,
    pub poster_scale: f32,
    pub overlap_mm: f32,
    pub cut_marks: bool,
    pub tile_labels: bool,
    pub per_sheet: usize,
    pub order: Order2,
    pub borders: bool,
    pub booklet: BookletSides,
    pub bind_right: bool,
    pub label_numbers: bool,
    pub label_name: bool,
    pub label_date: bool,
    pub dpi: u32,
    pub open_after: bool,
}

/// What the preview pictures were made from: the regions, the page, its header
/// and footer with the file name, grayscale, and how errors and overlaps show.
type PreviewKey = (
    Vec<engine::Region>,
    engine::PageSetup,
    (engine::Report, String),
    bool,
    Flagged,
    Flagged,
);

impl Default for PrintSettings {
    fn default() -> Self {
        Self {
            errors: Flagged::Show,
            overlaps: Flagged::Show,
            grayscale: false,
            paper: Paper::A4,
            range: Range::All,
            pages: String::new(),
            mode: Mode::Size,
            size_mode: SizeMode::Fit,
            scale: 100.0,
            orient: Orient::Auto,
            poster_scale: 200.0,
            overlap_mm: 10.0,
            cut_marks: true,
            tile_labels: true,
            per_sheet: 2,
            order: Order2::Horizontal,
            borders: false,
            booklet: BookletSides::Both,
            bind_right: false,
            label_numbers: false,
            label_name: false,
            label_date: false,
            dpi: 300,
            open_after: true,
        }
    }
}

/// A source sheet placed on paper: `rect` in points from the paper's top-left corner.
#[derive(Clone)]
pub(crate) struct Item {
    pub sheet: usize,
    pub rect: [f32; 4],
    pub clip: Option<[f32; 4]>,
}

/// One side of paper.
#[derive(Clone, Default)]
pub(crate) struct OutSheet {
    pub size: [f32; 2],
    pub items: Vec<Item>,
    pub lines: Vec<[f32; 4]>,
    pub frames: Vec<[f32; 4]>,
    pub labels: Vec<(f32, f32, f32, String)>,
}

pub(crate) struct PrintDialog {
    /// The text of each sheet from the last drawing (for the PDF's text layer).
    pub texts: Vec<Vec<PdfText>>,
    pub open: bool,
    pub settings: PrintSettings,
    /// Preview pictures of the worksheet's sheets, and what they were made from.
    preview: Vec<TextureHandle>,
    preview_of: Option<PreviewKey>,
    preview_sizes: Vec<[f32; 2]>,
    pub shown: usize,
    /// Set by the dialog: write the PDF at the start of the next frame.
    pub save_requested: bool,
    pub page_count: usize,
}

impl Default for PrintDialog {
    fn default() -> Self {
        Self {
            open: false,
            settings: PrintSettings::default(),
            preview: Vec::new(),
            texts: Vec::new(),
            preview_of: None,
            preview_sizes: Vec::new(),
            shown: 0,
            save_requested: false,
            page_count: 1,
        }
    }
}

// ── Rasterizing egui meshes ───────────────────────────────────────────────

struct Texture<'a> {
    size: [usize; 2],
    pixels: &'a [Color32],
}

impl Texture<'_> {
    /// Bilinear sample at normalized `uv`, premultiplied, as 0..1 floats.
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let (w, h) = (self.size[0], self.size[1]);
        let x = (u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
        let y = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let px = |x: usize, y: usize| {
            let c = self.pixels[y * w + x];
            [c.r() as f32, c.g() as f32, c.b() as f32, c.a() as f32]
        };
        let (a, b, c, d) = (px(x0, y0), px(x1, y0), px(x0, y1), px(x1, y1));
        let mut out = [0.0; 4];
        for i in 0..4 {
            let top = a[i] + (b[i] - a[i]) * fx;
            let bot = c[i] + (d[i] - c[i]) * fx;
            out[i] = (top + (bot - top) * fy) / 255.0;
        }
        out
    }
}

/// Draw the tessellated meshes into an RGB image (white paper) `size` px;
/// mesh point `p` lands on pixel `(p - offset) * scale`.
fn rasterize(
    prims: &[egui::ClippedPrimitive],
    textures: &HashMap<TextureId, Arc<ColorImage>>,
    offset: Pos2,
    scale: f32,
    size: [usize; 2],
) -> Vec<[f32; 3]> {
    let (w, h) = (size[0], size[1]);
    let mut img = vec![[1.0f32; 3]; w * h];
    let to_px = |p: Pos2| ((p - offset) * scale).to_pos2();
    for prim in prims {
        let Primitive::Mesh(mesh) = &prim.primitive else {
            continue;
        };
        let Some(tex) = textures.get(&mesh.texture_id) else {
            continue;
        };
        let tex = Texture {
            size: tex.size,
            pixels: &tex.pixels,
        };
        let clip = Rect::from_min_max(to_px(prim.clip_rect.min), to_px(prim.clip_rect.max))
            .intersect(Rect::from_min_max(Pos2::ZERO, pos2(w as f32, h as f32)));
        if !clip.is_positive() {
            continue;
        }
        for tri in mesh.indices.as_chunks::<3>().0 {
            let v = [
                &mesh.vertices[tri[0] as usize],
                &mesh.vertices[tri[1] as usize],
                &mesh.vertices[tri[2] as usize],
            ];
            let p = [to_px(v[0].pos), to_px(v[1].pos), to_px(v[2].pos)];
            let area =
                (p[1].x - p[0].x) * (p[2].y - p[0].y) - (p[2].x - p[0].x) * (p[1].y - p[0].y);
            if area.abs() < 1e-6 {
                continue;
            }
            let bb = Rect::from_min_max(
                pos2(
                    p[0].x.min(p[1].x).min(p[2].x),
                    p[0].y.min(p[1].y).min(p[2].y),
                ),
                pos2(
                    p[0].x.max(p[1].x).max(p[2].x),
                    p[0].y.max(p[1].y).max(p[2].y),
                ),
            )
            .intersect(clip);
            if !bb.is_positive() {
                continue;
            }
            let cols: Vec<[f32; 4]> = v
                .iter()
                .map(|v| {
                    [
                        v.color.r() as f32 / 255.0,
                        v.color.g() as f32 / 255.0,
                        v.color.b() as f32 / 255.0,
                        v.color.a() as f32 / 255.0,
                    ]
                })
                .collect();
            let (x0, x1) = (bb.min.x.floor() as usize, (bb.max.x.ceil() as usize).min(w));
            let (y0, y1) = (bb.min.y.floor() as usize, (bb.max.y.ceil() as usize).min(h));
            for y in y0..y1 {
                let py = y as f32 + 0.5;
                for x in x0..x1 {
                    let px = x as f32 + 0.5;
                    let w0 = ((p[1].x - px) * (p[2].y - py) - (p[2].x - px) * (p[1].y - py)) / area;
                    let w1 = ((p[2].x - px) * (p[0].y - py) - (p[0].x - px) * (p[2].y - py)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                        continue;
                    }
                    let u = w0 * v[0].uv.x + w1 * v[1].uv.x + w2 * v[2].uv.x;
                    let vv = w0 * v[0].uv.y + w1 * v[1].uv.y + w2 * v[2].uv.y;
                    let t = tex.sample(u, vv);
                    let mut c = [0.0f32; 4];
                    for i in 0..4 {
                        c[i] = (w0 * cols[0][i] + w1 * cols[1][i] + w2 * cols[2][i]) * t[i];
                    }
                    let a = c[3].clamp(0.0, 1.0);
                    if a <= 0.0 && c[0] <= 0.0 && c[1] <= 0.0 && c[2] <= 0.0 {
                        continue;
                    }
                    let d = &mut img[y * w + x];
                    for i in 0..3 {
                        d[i] = (c[i] + d[i] * (1.0 - a)).clamp(0.0, 1.0);
                    }
                }
            }
        }
    }
    img
}

fn to_color_image(px: &[[f32; 3]], size: [usize; 2], gray: bool) -> ColorImage {
    let pixels = px
        .iter()
        .map(|c| {
            if gray {
                let l = (0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]) * 255.0;
                Color32::from_gray(l.round() as u8)
            } else {
                Color32::from_rgb(
                    (c[0] * 255.0).round() as u8,
                    (c[1] * 255.0).round() as u8,
                    (c[2] * 255.0).round() as u8,
                )
            }
        })
        .collect();
    ColorImage::new(size, pixels)
}

impl VnomenApp {
    /// The sheets of paper the worksheet fills (at least one).
    pub(crate) fn sheet_count(&self) -> usize {
        let g = PageGeom::of(&self.ws.page, true);
        let bottom = self
            .region_rects
            .values()
            .map(|r| r.max.y)
            .fold(0.0, f32::max);
        ((bottom - 1.0).max(0.0) / g.pitch).floor() as usize + 1
    }

    /// Draw every sheet of the worksheet at `dpi`; returns their pixels.
    /// Done at the start of a frame, off screen, on a layer of its own.
    pub(crate) fn render_sheets(
        &mut self,
        ctx: &egui::Context,
        dpi: f32,
        gray: bool,
    ) -> Vec<ColorImage> {
        let g = PageGeom::of(&self.ws.page, true);
        let ppp = ctx.pixels_per_point();
        let z = dpi / 96.0 / ppp;
        // what the drawing changes, put back afterwards
        let saved = (
            self.canvas_zoom,
            self.region_rects.clone(),
            self.selected,
            self.group.clone(),
            self.enter_ready,
            self.flash,
            self.caret_page,
        );
        let saved_overlapping = self.overlapping.clone();
        let saved_sheet = (self.ws.clone(), self.page_gaps.clone(), self.dirty);
        let saved_page_view = self.prefs.page_view;
        self.selected = None;
        self.group.clear();
        self.enter_ready = None;
        self.flash = None;
        self.canvas_zoom = z;
        self.prefs.page_view = true;
        self.printing = true;
        let warn = ctx.options(|o| o.warn_on_id_clash);
        ctx.options_mut(|o| o.warn_on_id_clash = false);

        let layer = LayerId::new(Order::Background, Id::unique("vnomen-print-layer"));
        let base = pos2(FAR, FAR);
        let origin = base + vec2(g.margin_left, g.margin_top) * z;
        // rows that cross the end of a sheet go to the next one, as in page
        // view (only for this drawing: the worksheet is put back below)
        self.dirty = false;
        self.fit_to_pages();
        if self.dirty {
            // text may have wrapped: measure it again
            let n = self.sheet_count() + 1;
            let area = Rect::from_min_size(base, vec2(g.width, g.pitch * n as f32) * z);
            let mut ui = Ui::new(
                ctx.clone(),
                Id::unique("vnomen-print-measure"),
                UiBuilder::new().layer_id(layer).max_rect(area).invisible(),
            );
            ui.set_clip_rect(area);
            self.regions_ui(&mut ui, origin);
            self.fit_to_pages();
        }
        let n = self.sheet_count();
        let area = Rect::from_min_size(base, vec2(g.width, g.pitch * n as f32) * z);
        let mut ui = Ui::new(
            ctx.clone(),
            Id::unique("vnomen-print"),
            UiBuilder::new().layer_id(layer).max_rect(area),
        );
        ui.set_clip_rect(area);
        ui.style_mut().visuals = egui::Visuals::light();
        for k in 0..n {
            let top = base + vec2(0.0, k as f32 * g.pitch) * z;
            let sheet = Rect::from_min_size(top, vec2(g.width, g.pitch) * z);
            self.paint_page_lines(ui.painter(), sheet, &g, k + 1, n, false);
        }
        self.regions_ui(&mut ui, origin);
        let shapes: Vec<ClippedShape> = ctx.graphics_mut(|gr| {
            let list = gr.entry(layer);
            let shapes: Vec<ClippedShape> = list.all_entries().cloned().collect();
            for i in 0..shapes.len() {
                list.reset_shape(egui::layers::ShapeIdx(i));
            }
            shapes
        });
        self.print.texts = sheet_texts(&shapes, base, z, g.pitch, n);
        let prims = ctx.tessellate(shapes, ppp);

        ctx.options_mut(|o| o.warn_on_id_clash = warn);
        self.printing = false;
        self.prefs.page_view = saved_page_view;
        (
            self.canvas_zoom,
            self.region_rects,
            self.selected,
            self.group,
            self.enter_ready,
            self.flash,
            self.caret_page,
        ) = saved;
        self.overlapping = saved_overlapping;
        (self.ws, self.page_gaps, self.dirty) = saved_sheet;

        let mut textures: HashMap<TextureId, Arc<ColorImage>> = self.pictures.all_pixels();
        textures.insert(TextureId::default(), Arc::new(ctx.fonts(|f| f.image())));
        let size = [
            (g.width * dpi / 96.0).round() as usize,
            (g.pitch * dpi / 96.0).round() as usize,
        ];
        (0..n)
            .map(|k| {
                let top = base + vec2(0.0, k as f32 * g.pitch * z);
                let px = rasterize(&prims, &textures, top, ppp, size);
                to_color_image(&px, size, gray)
            })
            .collect()
    }

    /// The sheet the page is scrolled to (or that holds the selected region).
    fn current_sheet(&self) -> usize {
        let g = PageGeom::of(&self.ws.page, true);
        let y = match self.selected.and_then(|id| self.region_rects.get(&id)) {
            Some(r) => r.center().y,
            None => (self.scroll_offset.y - 24.0) / self.canvas_zoom - g.margin_top + 40.0,
        };
        g.sheet_of(y.max(0.0)).0
    }

    /// Start of a frame: refresh the dialog's preview, and write the PDF if asked.
    pub(crate) fn print_frame(&mut self, ctx: &egui::Context) {
        if !self.print.open {
            return;
        }
        let s = &self.print.settings;
        let key = (
            self.ws.regions.clone(),
            self.ws.page,
            (self.ws.report.clone(), self.sheet_name()),
            s.grayscale,
            s.errors,
            s.overlaps,
        );
        if self.print.preview_of.as_ref() != Some(&key) && !self.region_rects.is_empty() {
            let images = self.render_sheets(ctx, 60.0, self.print.settings.grayscale);
            let g = PageGeom::of(&self.ws.page, true);
            self.print.preview_sizes = vec![[g.width * PT, g.pitch * PT]; images.len()];
            self.print.preview = images
                .into_iter()
                .enumerate()
                .map(|(i, im)| {
                    ctx.load_texture(
                        format!("print-preview-{i}"),
                        im,
                        egui::TextureOptions::LINEAR,
                    )
                })
                .collect();
            self.print.preview_of = Some(key);
            self.print.page_count = self.print.preview.len();
        }
        if !self.region_rects.is_empty() && std::mem::take(&mut self.print.save_requested) {
            self.save_pdf(ctx);
        }
    }

    fn save_pdf(&mut self, ctx: &egui::Context) {
        let stem = self
            .file
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "worksheet".into());
        let test_path = std::env::var_os("VNOMEN_PDF").map(std::path::PathBuf::from);
        let Some(path) = test_path.or_else(|| {
            rfd::FileDialog::new()
                .add_filter("PDF", &["pdf"])
                .set_file_name(format!("{stem}.pdf"))
                .save_file()
        }) else {
            return;
        };
        // drawing the sheets takes a while: shown as loading (after the file dialog)
        self.run_slow(
            "pdf",
            "Saving as PDF…",
            move |app, ctx| app.write_pdf(ctx, path),
            ctx,
        );
    }

    fn write_pdf(&mut self, ctx: &egui::Context, path: std::path::PathBuf) {
        let stem = self
            .file
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "worksheet".into());
        let s = self.print.settings.clone();
        let images = self.render_sheets(ctx, s.dpi as f32, s.grayscale);
        let g = PageGeom::of(&self.ws.page, true);
        let sizes = vec![[g.width * PT, g.pitch * PT]; images.len()];
        let sheets = layout(&s, &sizes, self.current_sheet(), &stem);
        let pdf_images: Vec<PdfImage> = images
            .iter()
            .map(|im| {
                let data = if s.grayscale {
                    im.pixels.iter().map(|c| c.r()).collect()
                } else {
                    im.pixels
                        .iter()
                        .flat_map(|c| [c.r(), c.g(), c.b()])
                        .collect()
                };
                PdfImage {
                    width: im.size[0],
                    height: im.size[1],
                    gray: s.grayscale,
                    data,
                    size: [g.width * PT, g.pitch * PT],
                    texts: Vec::new(),
                }
            })
            .collect();
        let mut pdf_images = pdf_images;
        for (img, texts) in pdf_images.iter_mut().zip(&self.print.texts) {
            img.texts = texts.clone();
        }
        let pages: Vec<PdfPage> = sheets
            .iter()
            .map(|o| PdfPage {
                width: o.size[0],
                height: o.size[1],
                placements: o
                    .items
                    .iter()
                    .map(|it| Placement {
                        image: it.sheet,
                        rect: it.rect,
                        clip: it.clip,
                    })
                    .collect(),
                lines: o.lines.clone(),
                frames: o.frames.clone(),
                labels: o.labels.clone(),
            })
            .collect();
        let duplex = if s.mode == Mode::Booklet {
            pdf::Duplex::ShortEdge
        } else {
            pdf::Duplex::Simplex
        };
        let bytes = pdf::write(&pdf_images, &pages, duplex, &stem);
        match std::fs::write(&path, bytes) {
            Ok(()) => {
                self.status = format!(
                    "Saved {} ({} sheet{} of paper) — print it from your PDF viewer",
                    path.display(),
                    pages.len(),
                    if pages.len() == 1 { "" } else { "s" }
                );
                self.print.open = false;
                if s.open_after && std::env::var_os("VNOMEN_PDF").is_none() {
                    open_file(&path);
                }
            }
            Err(e) => {
                self.error = Some(Problem::with_file(
                    "The PDF could not be saved",
                    &path,
                    &format!("cannot write {}: {e}", path.display()),
                ))
            }
        }
    }

    /// The Print dialog.
    pub(crate) fn print_dialog(&mut self, ctx: &egui::Context) {
        if !self.print.open {
            return;
        }
        let answer = self.dialog_answer(ctx, Dialog::Print);
        let mut open = answer != Some(Answer::Close);
        let current = self.current_sheet();
        let count = self.print.page_count.max(1);
        let stem = self
            .file
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "worksheet".into());
        let paged = self.prefs.page_view;
        let mut page_setup = false;
        let errors = self
            .results
            .values()
            .filter(|r| r.kind == engine::ResultKind::Error)
            .count();
        let overlaps = self.overlapping.len();
        let sheet = PageGeom::of(&self.ws.page, true);
        let edge = sheet.width - sheet.margin_left;
        let cut = self
            .region_rects
            .values()
            .filter(|r| r.max.x > edge + 1.0)
            .count();
        let screen = ctx.content_rect();
        let shown = dialogs::dialog(ctx, "Save as PDF", egui::vec2(880.0, 600.0))
            .open(&mut open)
            .resizable(true)
            .show(ctx, |ui| {
                let p = &mut self.print;
                let sheets = layout(&p.settings, &p.preview_sizes, current, &stem);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(440.0);
                        // the buttons stay in sight in a low window
                        egui::ScrollArea::vertical().id_salt("vnomen-pdf-settings").max_height((screen.height() - 110.0).max(150.0)).show(ui, |ui| {
                        settings_ui(ui, &mut p.settings, count, current, &mut page_setup, errors, overlaps);
                        if !paged {
                            ui.add_space(4.0);
                            ui.colored_label(ui.visuals().warn_fg_color, "Page view is off: regions crossing the end of a sheet are cut. View → Page view keeps them whole.");
                        }
                        let warn = ui.visuals().warn_fg_color;
                        let err = ui.visuals().error_fg_color;
                        if errors > 0 {
                            ui.add_space(4.0);
                            let what = match p.settings.errors {
                                Flagged::Show => "they are in the PDF with their messages",
                                Flagged::Unmarked => "they are in the PDF without their messages",
                                Flagged::LeaveOut => "they are left out of the PDF",
                            };
                            ui.colored_label(err, format!("⚠ The worksheet has {errors} error{}: {what}.", if errors == 1 { "" } else { "s" }));
                        }
                        if overlaps > 0 {
                            ui.add_space(4.0);
                            let what = match p.settings.overlaps {
                                Flagged::Show => "they are in the PDF, outlined in orange",
                                Flagged::Unmarked => "they are in the PDF without an outline",
                                Flagged::LeaveOut => "they are left out of the PDF",
                            };
                            ui.colored_label(warn, format!("⚠ {} overlap{}: {what}.", dialogs::count(overlaps, "region"), if overlaps == 1 { "s" } else { "" }));
                        }
                        if cut > 0 {
                            ui.add_space(4.0);
                            ui.colored_label(warn, format!("⚠ {} wider than the sheet: the rest is cut off. Move or split {}, or choose larger paper.", if cut == 1 { "1 region is".into() } else { format!("{cut} regions are") }, if cut == 1 { "it" } else { "them" }));
                        }
                        });
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let save = dialogs::main_button("Save PDF…");
                            if ui.add_enabled(!sheets.is_empty(), save).on_hover_text("Write the sheets to a PDF file, to print from any PDF viewer (Enter)").clicked()
                                || (answer == Some(Answer::Accept) && !sheets.is_empty())
                            {
                                p.save_requested = true;
                            }
                            if ui.button("Cancel").clicked() {
                                p.open = false;
                            }
                        });
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        preview_ui(ui, p, &sheets);
                    });
                });
            });
        dialogs::block_behind(ctx, shown);
        if page_setup {
            self.page_setup.open = true;
        }
        if !open {
            self.print.open = false;
        }
        if self.print.save_requested {
            ctx.request_repaint();
        }
    }

    pub(crate) fn open_print(&mut self) {
        self.stop_editing();
        self.print.open = true;
        self.print.preview_of = None;
        self.print.shown = 0;
        self.print.settings.paper = self.ws.page.paper;
    }
}

/// The user guide, built from docs/manual by build.rs.
static GUIDE: &str = include_str!(concat!(env!("OUT_DIR"), "/guide.html"));

/// Write the user guide to the temp folder (once per version) and open it in
/// the browser, at `chapter` when given.
pub(crate) fn open_guide(chapter: Option<&str>) -> std::io::Result<()> {
    let dir = std::env::temp_dir().join("vNomen");
    std::fs::create_dir_all(&dir)?;
    let name = format!("user-guide-{}.html", env!("CARGO_PKG_VERSION"));
    let page = dir.join(&name);
    if std::fs::metadata(&page).map(|m| m.len()).ok() != Some(GUIDE.len() as u64) {
        std::fs::write(&page, GUIDE)?;
    }
    let target = match chapter {
        // a file name cannot carry "#chapter" to the browser: a tiny page that goes there
        Some(c) => {
            let jump = dir.join(format!("user-guide-{c}.html"));
            std::fs::write(
                &jump,
                format!(
                    r#"<!DOCTYPE html><meta charset="utf-8"><meta http-equiv="refresh" content="0; url={name}#{c}"><a href="{name}#{c}">User guide</a>"#
                ),
            )?;
            jump
        }
        None => page,
    };
    open_file(&target);
    Ok(())
}

/// Write `content` to `name` in the temp folder and open it with its program.
pub(crate) fn open_document(name: &str, content: &str) -> std::io::Result<()> {
    let dir = std::env::temp_dir().join("vNomen");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(name);
    std::fs::write(&path, content)?;
    open_file(&path);
    Ok(())
}

fn open_file(path: &std::path::Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000; // no console flashing up
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(path)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

/// "1-3, 5, 8-" → sheet indices (0-based) within `count`.
pub(crate) fn parse_pages(text: &str, count: usize) -> Result<Vec<usize>, String> {
    let mut out = Vec::new();
    for part in text
        .split([',', ';'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        let num = |s: &str| {
            s.trim()
                .parse::<usize>()
                .map_err(|_| format!("“{part}” is not a page or a range"))
        };
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => (
                if a.trim().is_empty() { 1 } else { num(a)? },
                if b.trim().is_empty() { count } else { num(b)? },
            ),
            None => (num(part)?, num(part)?),
        };
        if a == 0 || b < a {
            return Err(format!("“{part}” is not a page or a range"));
        }
        for i in a..=b.min(count) {
            out.push(i - 1);
        }
    }
    if out.is_empty() {
        return Err("No pages in the range".into());
    }
    Ok(out)
}

/// Math letters (italic 𝑥, bold 𝐱, 𝛽 …, from the Mathematical Alphanumeric
/// Symbols block) as the plain letters they are, so the PDF text can be searched.
fn plain_letter(c: char) -> char {
    let u = c as u32;
    let greek = |i: u32| match i {
        0..=16 => char::from_u32(0x391 + i),
        17 => Some('ϴ'),
        18..=24 => char::from_u32(0x391 + i),
        25 => Some('∇'),
        26..=50 => char::from_u32(0x3B1 + i - 26),
        51 => Some('∂'),
        _ => ['ϵ', 'ϑ', 'ϰ', 'ϕ', 'ϱ', 'ϖ']
            .get((i - 52) as usize)
            .copied(),
    };
    let mapped = match u {
        0x210E => Some('h'),
        0x1D400..=0x1D6A3 => {
            let i = (u - 0x1D400) % 52;
            char::from_u32(if i < 26 {
                'A' as u32 + i
            } else {
                'a' as u32 + i - 26
            })
        }
        0x1D6A8..=0x1D7C9 => greek((u - 0x1D6A8) % 58),
        0x1D7CE..=0x1D7FF => char::from_u32('0' as u32 + (u - 0x1D7CE) % 10),
        _ => None,
    };
    mapped.unwrap_or(c)
}

/// The text drawn on each sheet, as lines in sheet points: each galley row
/// is a run, and runs on one baseline that nearly touch are joined (math is
/// drawn a symbol at a time).
fn sheet_texts(
    shapes: &[ClippedShape],
    base: Pos2,
    z: f32,
    pitch: f32,
    n: usize,
) -> Vec<Vec<PdfText>> {
    fn walk(shape: &egui::Shape, clip: Rect, out: &mut Vec<(Pos2, f32, f32, String)>) {
        match shape {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, clip, out)),
            egui::Shape::Text(t) if t.angle == 0.0 => {
                for row in &t.galley.rows {
                    let glyphs = &row.row.glyphs;
                    let (Some(first), Some(last)) = (glyphs.first(), glyphs.last()) else {
                        continue;
                    };
                    let text: String = glyphs.iter().map(|g| plain_letter(g.chr)).collect();
                    if text.trim().is_empty() {
                        continue;
                    }
                    let at = t.pos + row.pos.to_vec2() + first.pos.to_vec2();
                    if !clip.contains(at) {
                        continue;
                    }
                    let width = last.pos.x + last.advance_width - first.pos.x;
                    out.push((at, width, first.font_height / 1.2, text));
                }
            }
            _ => {}
        }
    }
    let mut runs = Vec::new();
    for s in shapes {
        walk(&s.shape, s.clip_rect, &mut runs);
    }
    let mut sheets: Vec<Vec<PdfText>> = vec![Vec::new(); n];
    for (at, width, size, text) in runs {
        // screen → page points → sheet and its own points
        let (x, y) = ((at.x - base.x) / z, (at.y - base.y) / z);
        let k = (y / pitch).floor();
        if k < 0.0 || k as usize >= n {
            continue;
        }
        sheets[k as usize].push(PdfText {
            x: x * PT,
            baseline: (y - k * pitch) * PT,
            size: size / z * PT,
            width: width / z * PT,
            text,
        });
    }
    for list in &mut sheets {
        // lines: baselines close together, then left to right
        list.sort_by(|a, b| a.baseline.total_cmp(&b.baseline));
        let mut lines: Vec<Vec<PdfText>> = Vec::new();
        for t in list.drain(..) {
            match lines.last_mut() {
                Some(line)
                    if (t.baseline - line[0].baseline).abs() < 0.3 * line[0].size.max(t.size) =>
                {
                    line.push(t)
                }
                _ => lines.push(vec![t]),
            }
        }
        for mut line in lines {
            line.sort_by(|a, b| a.x.total_cmp(&b.x));
            let mut cur: Option<PdfText> = None;
            for t in line {
                match cur.as_mut() {
                    Some(c)
                        if t.x - (c.x + c.width) < 0.6 * c.size.max(t.size)
                            && t.x + 0.1 >= c.x + c.width - 0.3 * c.size =>
                    {
                        if t.x - (c.x + c.width) > 0.2 * c.size {
                            c.text.push(' ');
                        }
                        c.text.push_str(&t.text);
                        c.width = (t.x + t.width - c.x).max(c.width);
                        c.size = c.size.max(t.size);
                    }
                    _ => {
                        if let Some(done) = cur.take() {
                            list.push(done);
                        }
                        cur = Some(t);
                    }
                }
            }
            list.extend(cur);
        }
    }
    sheets
}

/// Which worksheet sheets to print, in order.
fn chosen(s: &PrintSettings, count: usize, current: usize) -> Vec<usize> {
    match s.range {
        Range::All => (0..count).collect(),
        Range::Current => vec![current.min(count.saturating_sub(1))],
        Range::Pages => parse_pages(&s.pages, count).unwrap_or_default(),
    }
}

fn paper_pt(p: Paper, landscape: bool) -> [f32; 2] {
    let (w, h) = p.size_mm();
    let (w, h) = (w / 25.4 * 72.0, h / 25.4 * 72.0);
    if landscape { [h, w] } else { [w, h] }
}

/// `src` (w × h) scaled by `k` and centred in the box (x, y, w, h).
fn centred(src: [f32; 2], k: f32, b: [f32; 4]) -> [f32; 4] {
    let (w, h) = (src[0] * k, src[1] * k);
    [b[0] + (b[2] - w) / 2.0, b[1] + (b[3] - h) / 2.0, w, h]
}

/// Lay the chosen sheets (`sizes` in points) out on paper.
pub(crate) fn layout(
    s: &PrintSettings,
    sizes: &[[f32; 2]],
    current: usize,
    name: &str,
) -> Vec<OutSheet> {
    let pick = chosen(s, sizes.len(), current);
    if pick.is_empty() {
        return Vec::new();
    }
    let land_of = |src: [f32; 2]| match s.orient {
        Orient::Auto => src[0] > src[1],
        Orient::Portrait => false,
        Orient::Landscape => true,
    };
    let mut out: Vec<OutSheet> = Vec::new();
    match s.mode {
        Mode::Size | Mode::Labels => {
            for &i in &pick {
                let src = sizes[i];
                let paper = paper_pt(s.paper, land_of(src));
                let fit = (paper[0] / src[0]).min(paper[1] / src[1]);
                let k = match s.size_mode {
                    SizeMode::Fit => fit,
                    SizeMode::Actual => 1.0,
                    SizeMode::Shrink => fit.min(1.0),
                    SizeMode::Custom => s.scale.clamp(10.0, 400.0) / 100.0,
                };
                out.push(OutSheet {
                    size: paper,
                    items: vec![Item {
                        sheet: i,
                        rect: centred(src, k, [0.0, 0.0, paper[0], paper[1]]),
                        clip: None,
                    }],
                    ..Default::default()
                });
            }
        }
        Mode::Poster => {
            let k = s.poster_scale.clamp(100.0, 800.0) / 100.0;
            let o = s.overlap_mm.max(0.0) / 25.4 * 72.0;
            for &i in &pick {
                let src = sizes[i];
                let paper = paper_pt(s.paper, land_of(src));
                let (big_w, big_h) = (src[0] * k, src[1] * k);
                let (sx, sy) = ((paper[0] - o).max(10.0), (paper[1] - o).max(10.0));
                let nx = (((big_w - o) / sx).ceil() as usize).max(1);
                let ny = (((big_h - o) / sy).ceil() as usize).max(1);
                for ty in 0..ny {
                    for tx in 0..nx {
                        let (x0, y0) = (tx as f32 * sx, ty as f32 * sy);
                        let mut sheet = OutSheet {
                            size: paper,
                            items: vec![Item {
                                sheet: i,
                                rect: [-x0, -y0, big_w, big_h],
                                clip: Some([0.0, 0.0, paper[0], paper[1]]),
                            }],
                            ..Default::default()
                        };
                        if s.cut_marks && o > 0.0 {
                            // where the next tile starts: cut or glue along these lines
                            let m = 12.0;
                            if tx + 1 < nx {
                                let x = paper[0] - o;
                                sheet.lines.push([x, 0.0, x, m]);
                                sheet.lines.push([x, paper[1] - m, x, paper[1]]);
                            }
                            if ty + 1 < ny {
                                let y = paper[1] - o;
                                sheet.lines.push([0.0, y, m, y]);
                                sheet.lines.push([paper[0] - m, y, paper[0], y]);
                            }
                        }
                        if s.tile_labels {
                            sheet.labels.push((
                                8.0,
                                paper[1] - 6.0,
                                7.0,
                                format!(
                                    "{name} - page {}, tile row {} column {}",
                                    i + 1,
                                    ty + 1,
                                    tx + 1
                                ),
                            ));
                        }
                        out.push(sheet);
                    }
                }
            }
        }
        Mode::Multiple => {
            let src0 = sizes[pick[0]];
            let n = s.per_sheet.max(1);
            let wide_grid = matches!(n, 2 | 6 | 8);
            let src_land = src0[0] > src0[1];
            let land = match s.orient {
                Orient::Auto => {
                    if wide_grid {
                        !src_land
                    } else {
                        src_land
                    }
                }
                Orient::Portrait => false,
                Orient::Landscape => true,
            };
            let paper = paper_pt(s.paper, land);
            let (a, b) = match n {
                2 => (2, 1),
                4 => (2, 2),
                6 => (3, 2),
                8 => (4, 2),
                9 => (3, 3),
                16 => (4, 4),
                _ => (1, 1),
            };
            let (cols, rows) = if land { (a, b) } else { (b, a) };
            let gap = 8.0;
            let (cw, ch) = (
                (paper[0] - gap * (cols as f32 + 1.0)) / cols as f32,
                (paper[1] - gap * (rows as f32 + 1.0)) / rows as f32,
            );
            for chunk in pick.chunks(cols * rows) {
                let mut sheet = OutSheet {
                    size: paper,
                    ..Default::default()
                };
                for (j, &i) in chunk.iter().enumerate() {
                    let (c, r) = match s.order {
                        Order2::Horizontal => (j % cols, j / cols),
                        Order2::HorizontalReversed => (cols - 1 - j % cols, j / cols),
                        Order2::Vertical => (j / rows, j % rows),
                        Order2::VerticalReversed => (cols - 1 - j / rows, j % rows),
                    };
                    let cell = [
                        gap + c as f32 * (cw + gap),
                        gap + r as f32 * (ch + gap),
                        cw,
                        ch,
                    ];
                    let src = sizes[i];
                    let k = (cw / src[0]).min(ch / src[1]);
                    let rect = centred(src, k, cell);
                    if s.borders {
                        sheet.frames.push(rect);
                    }
                    sheet.items.push(Item {
                        sheet: i,
                        rect,
                        clip: None,
                    });
                }
                out.push(sheet);
            }
        }
        Mode::Booklet => {
            // saddle stitch: fold a stack of sheets in the middle, two pages a side
            let src0 = sizes[pick[0]];
            let paper = paper_pt(s.paper, src0[0] <= src0[1]);
            let mut seq: Vec<Option<usize>> = pick.iter().map(|i| Some(*i)).collect();
            while !seq.len().is_multiple_of(4) {
                seq.push(None);
            }
            let n = seq.len();
            let half = [0.0, 0.0, paper[0] / 2.0, paper[1]];
            let right = [paper[0] / 2.0, 0.0, paper[0] / 2.0, paper[1]];
            for sh in 0..n / 4 {
                let sides = [
                    (seq[n - 1 - 2 * sh], seq[2 * sh]),
                    (seq[2 * sh + 1], seq[n - 2 - 2 * sh]),
                ];
                for (side, (l, r)) in sides.into_iter().enumerate() {
                    let want = match s.booklet {
                        BookletSides::Both => true,
                        BookletSides::Front => side == 0,
                        BookletSides::Back => side == 1,
                    };
                    if !want {
                        continue;
                    }
                    let (l, r) = if s.bind_right { (r, l) } else { (l, r) };
                    let mut sheet = OutSheet {
                        size: paper,
                        ..Default::default()
                    };
                    for (slot, page) in [(half, l), (right, r)] {
                        if let Some(i) = page {
                            let src = sizes[i];
                            let k = (slot[2] / src[0]).min(slot[3] / src[1]);
                            sheet.items.push(Item {
                                sheet: i,
                                rect: centred(src, k, slot),
                                clip: None,
                            });
                        }
                    }
                    out.push(sheet);
                }
            }
        }
    }
    // labels: page numbers, file name, date along the bottom edge
    if s.label_numbers || s.label_name || s.label_date {
        let total = out.len();
        let date = engine::date::today();
        for (k, sheet) in out.iter_mut().enumerate() {
            let mut parts = Vec::new();
            if s.label_name {
                parts.push(name.to_string());
            }
            if s.label_date {
                parts.push(date.clone());
            }
            if s.label_numbers {
                parts.push(format!("Page {} of {total}", k + 1));
            }
            let text = parts.join("   |   ");
            let w = text.len() as f32 * 4.2;
            sheet
                .labels
                .push(((sheet.size[0] - w) / 2.0, sheet.size[1] - 14.0, 8.0, text));
        }
    }
    out
}

fn settings_ui(
    ui: &mut Ui,
    s: &mut PrintSettings,
    count: usize,
    current: usize,
    page_setup: &mut bool,
    errors: usize,
    overlaps: usize,
) {
    egui::Grid::new("vnomen-print-grid")
        .num_columns(2)
        .spacing([10.0, 7.0])
        .show(ui, |ui| {
            let flagged = |ui: &mut Ui, id: &str, v: &mut Flagged, names: [&str; 3], n: usize| {
                let name = |f: Flagged| names[f as usize];
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt(id)
                        .selected_text(name(*v))
                        .width(250.0)
                        .show_ui(ui, |ui| {
                            for f in [Flagged::Show, Flagged::Unmarked, Flagged::LeaveOut] {
                                ui.selectable_value(v, f, name(f));
                            }
                        });
                    if n == 0 {
                        ui.weak("none now");
                    }
                });
            };
            ui.label("Errors");
            flagged(
                ui,
                "vnomen-pdf-errors",
                &mut s.errors,
                [
                    "Include, with the messages",
                    "Include, without the messages",
                    "Leave those regions out",
                ],
                errors,
            );
            ui.end_row();
            ui.label("Overlaps");
            flagged(
                ui,
                "vnomen-pdf-overlaps",
                &mut s.overlaps,
                [
                    "Include, outlined in orange",
                    "Include, without the outline",
                    "Leave those regions out",
                ],
                overlaps,
            );
            ui.end_row();
            ui.label("Colour");
            ui.tick(&mut s.grayscale, "Grayscale");
            ui.end_row();
            ui.label("Paper");
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("vnomen-print-paper")
                    .selected_text(s.paper.name())
                    .width(250.0)
                    .show_ui(ui, |ui| {
                        for p in Paper::ALL {
                            ui.selectable_value(&mut s.paper, p, p.name());
                        }
                    });
                if ui
                    .button("Page setup…")
                    .on_hover_text("Paper and margins of the worksheet's pages")
                    .clicked()
                {
                    *page_setup = true;
                }
            });
            ui.end_row();
        });
    ui.add_space(6.0);
    ui.group(|ui| {
        ui.set_width(ui.available_width());
        ui.strong("Pages to print");
        ui.dot_value(&mut s.range, Range::All, format!("All ({count})"));
        ui.dot_value(
            &mut s.range,
            Range::Current,
            format!("Current page ({})", current.min(count - 1) + 1),
        );
        ui.horizontal(|ui| {
            ui.dot_value(&mut s.range, Range::Pages, "Pages");
            let r = ui.add(
                egui::TextEdit::singleline(&mut s.pages)
                    .hint_text("e.g. 1-3, 5")
                    .desired_width(140.0),
            );
            if r.changed() {
                s.range = Range::Pages;
            }
            if s.range == Range::Pages
                && let Err(e) = parse_pages(&s.pages, count)
            {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
        });
        egui::CollapsingHeader::new("More options")
            .id_salt("vnomen-print-more")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Resolution");
                    for d in [150, 200, 300] {
                        ui.dot_value(&mut s.dpi, d, format!("{d} dpi"));
                    }
                });
                ui.tick(&mut s.open_after, "Open the PDF after saving");
            });
    });
    ui.add_space(6.0);
    ui.group(|ui| {
        ui.set_width(ui.available_width());
        ui.strong("Page sizing & handling");
        ui.horizontal(|ui| {
            for (m, label) in [
                (Mode::Size, "Size"),
                (Mode::Poster, "Poster"),
                (Mode::Multiple, "Multiple"),
                (Mode::Booklet, "Booklet"),
                (Mode::Labels, "Labels"),
            ] {
                ui.selectable_value(&mut s.mode, m, label);
            }
        });
        ui.separator();
        match s.mode {
            Mode::Size => {
                ui.horizontal(|ui| {
                    ui.dot_value(&mut s.size_mode, SizeMode::Fit, "Fit");
                    ui.dot_value(&mut s.size_mode, SizeMode::Actual, "Actual size");
                    ui.dot_value(&mut s.size_mode, SizeMode::Shrink, "Shrink oversized pages");
                });
                ui.horizontal(|ui| {
                    ui.dot_value(&mut s.size_mode, SizeMode::Custom, "Custom scale:");
                    let r = ui.add(
                        egui::DragValue::new(&mut s.scale)
                            .range(10.0..=400.0)
                            .suffix(" %"),
                    );
                    if r.changed() {
                        s.size_mode = SizeMode::Custom;
                    }
                });
            }
            Mode::Poster => {
                ui.horizontal(|ui| {
                    ui.label("Tile scale");
                    ui.add(
                        egui::DragValue::new(&mut s.poster_scale)
                            .range(100.0..=800.0)
                            .speed(5.0)
                            .suffix(" %"),
                    );
                    ui.label("Overlap");
                    ui.add(
                        egui::DragValue::new(&mut s.overlap_mm)
                            .range(0.0..=50.0)
                            .suffix(" mm"),
                    );
                });
                ui.horizontal(|ui| {
                    ui.tick(&mut s.cut_marks, "Cut marks");
                    ui.tick(&mut s.tile_labels, "Labels");
                });
            }
            Mode::Multiple => {
                ui.horizontal(|ui| {
                    ui.label("Pages per sheet");
                    egui::ComboBox::from_id_salt("vnomen-nup")
                        .selected_text(format!("{}", s.per_sheet))
                        .width(50.0)
                        .show_ui(ui, |ui| {
                            for n in [2, 4, 6, 8, 9, 16] {
                                ui.selectable_value(&mut s.per_sheet, n, format!("{n}"));
                            }
                        });
                    ui.label("Page order");
                    egui::ComboBox::from_id_salt("vnomen-nup-order")
                        .selected_text(match s.order {
                            Order2::Horizontal => "Horizontal",
                            Order2::HorizontalReversed => "Horizontal reversed",
                            Order2::Vertical => "Vertical",
                            Order2::VerticalReversed => "Vertical reversed",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut s.order, Order2::Horizontal, "Horizontal");
                            ui.selectable_value(
                                &mut s.order,
                                Order2::HorizontalReversed,
                                "Horizontal reversed",
                            );
                            ui.selectable_value(&mut s.order, Order2::Vertical, "Vertical");
                            ui.selectable_value(
                                &mut s.order,
                                Order2::VerticalReversed,
                                "Vertical reversed",
                            );
                        });
                });
                ui.tick(&mut s.borders, "Page border");
            }
            Mode::Booklet => {
                ui.horizontal(|ui| {
                    ui.label("Booklet subset");
                    egui::ComboBox::from_id_salt("vnomen-booklet")
                        .selected_text(match s.booklet {
                            BookletSides::Both => "Both sides",
                            BookletSides::Front => "Front side only",
                            BookletSides::Back => "Back side only",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut s.booklet, BookletSides::Both, "Both sides");
                            ui.selectable_value(
                                &mut s.booklet,
                                BookletSides::Front,
                                "Front side only",
                            );
                            ui.selectable_value(
                                &mut s.booklet,
                                BookletSides::Back,
                                "Back side only",
                            );
                        });
                    ui.label("Binding");
                    ui.dot_value(&mut s.bind_right, false, "Left");
                    ui.dot_value(&mut s.bind_right, true, "Right");
                });
            }
            Mode::Labels => {
                ui.label("Print along the bottom of each sheet of paper:");
                ui.horizontal(|ui| {
                    ui.tick(&mut s.label_numbers, "Page numbers");
                    ui.tick(&mut s.label_name, "File name");
                    ui.tick(&mut s.label_date, "Date");
                });
                ui.weak(
                    "For a header and footer on the pages themselves, use the Header & Footer tab.",
                );
                ui.weak("Pages are sized as on the Size tab.");
            }
        }
        if !matches!(s.mode, Mode::Booklet) {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Orientation");
                ui.dot_value(&mut s.orient, Orient::Auto, "Auto");
                ui.dot_value(&mut s.orient, Orient::Portrait, "Portrait");
                ui.dot_value(&mut s.orient, Orient::Landscape, "Landscape");
            });
        }
    });
}

fn preview_ui(ui: &mut Ui, p: &mut PrintDialog, sheets: &[OutSheet]) {
    let screen = ui.ctx().content_rect();
    let avail = vec2(
        ui.available_width()
            .max(300.0_f32.min(screen.width() - 500.0)),
        (ui.available_height() - 40.0).max(380.0_f32.min(screen.height() - 120.0)),
    );
    let n = sheets.len();
    p.shown = p.shown.min(n.saturating_sub(1));
    let (rect, _) = ui.allocate_exact_size(avail, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4, ui.visuals().extreme_bg_color);
    if let Some(sheet) = sheets.get(p.shown) {
        let k = ((avail.x - 30.0) / sheet.size[0]).min((avail.y - 30.0) / sheet.size[1]);
        let paper = Rect::from_center_size(rect.center(), vec2(sheet.size[0], sheet.size[1]) * k);
        painter.rect_filled(
            paper.translate(vec2(2.0, 3.0)),
            1,
            Color32::from_black_alpha(40),
        );
        painter.rect_filled(paper, 0, Color32::WHITE);
        let to = |x: f32, y: f32| paper.min + vec2(x, y) * k;
        let clipped = painter.with_clip_rect(paper);
        for it in &sheet.items {
            let [x, y, w, h] = it.rect;
            let r = Rect::from_min_max(to(x, y), to(x + w, y + h));
            let pp = match it.clip {
                Some([cx, cy, cw, ch]) => clipped.with_clip_rect(
                    Rect::from_min_max(to(cx, cy), to(cx + cw, cy + ch)).intersect(paper),
                ),
                None => clipped.clone(),
            };
            match p.preview.get(it.sheet) {
                Some(t) => {
                    pp.image(
                        t.id(),
                        r,
                        Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                None => {
                    pp.rect_stroke(r, 0, Stroke::new(1.0, Color32::GRAY), StrokeKind::Inside);
                }
            }
            pp.rect_stroke(
                r,
                0,
                Stroke::new(0.5, Color32::from_gray(225)),
                StrokeKind::Inside,
            );
        }
        for [x0, y0, x1, y1] in &sheet.lines {
            clipped.line_segment(
                [to(*x0, *y0), to(*x1, *y1)],
                Stroke::new(1.0, Color32::GRAY),
            );
        }
        for [x, y, w, h] in &sheet.frames {
            clipped.rect_stroke(
                Rect::from_min_max(to(*x, *y), to(x + w, y + h)),
                0,
                Stroke::new(1.0, Color32::GRAY),
                StrokeKind::Inside,
            );
        }
        for (x, y, size, text) in &sheet.labels {
            clipped.text(
                to(*x, *y),
                egui::Align2::LEFT_BOTTOM,
                text,
                egui::FontId::proportional((size * k).max(5.0)),
                Color32::DARK_GRAY,
            );
        }
        let _ = Vec2::ZERO;
    } else {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "No pages to print",
            egui::FontId::proportional(14.0),
            ui.visuals().weak_text_color(),
        );
    }
    ui.horizontal(|ui| {
        if ui
            .add_enabled_ui(p.shown > 0, |ui| arrow_button(ui, Arrow::Left))
            .inner
            .on_hover_text("Previous sheet")
            .clicked()
        {
            p.shown -= 1;
        }
        ui.label(format!(
            "Sheet {} of {}",
            if n == 0 { 0 } else { p.shown + 1 },
            n
        ));
        if ui
            .add_enabled_ui(p.shown + 1 < n, |ui| arrow_button(ui, Arrow::Right))
            .inner
            .on_hover_text("Next sheet")
            .clicked()
        {
            p.shown += 1;
        }
        if let Some(s) = sheets.get(p.shown) {
            ui.weak(format!(
                "{:.0} × {:.0} mm",
                s.size[0] / 72.0 * 25.4,
                s.size[1] / 72.0 * 25.4
            ));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_ranges() {
        assert_eq!(parse_pages("1-3, 5", 9).unwrap(), vec![0, 1, 2, 4]);
        assert_eq!(parse_pages("8-", 9).unwrap(), vec![7, 8]);
        assert!(parse_pages("x", 9).is_err());
        assert!(parse_pages("3-1", 9).is_err());
    }

    #[test]
    fn layouts() {
        let a4 = [595.3, 841.9];
        let sizes = vec![a4; 5];
        let mut s = PrintSettings::default();
        assert_eq!(layout(&s, &sizes, 0, "w").len(), 5);
        s.mode = Mode::Multiple;
        s.per_sheet = 4;
        let m = layout(&s, &sizes, 0, "w");
        assert_eq!((m.len(), m[0].items.len(), m[1].items.len()), (2, 4, 1));
        s.mode = Mode::Booklet;
        let b = layout(&s, &sizes, 0, "w");
        // 5 pages → 8 (padded) → 2 sheets × 2 sides; the first side has pages 8 (blank) and 1
        assert_eq!(b.len(), 4);
        assert_eq!(
            b[0].items.iter().map(|i| i.sheet).collect::<Vec<_>>(),
            vec![0]
        );
        assert!(b[0].size[0] > b[0].size[1]);
        s.mode = Mode::Poster;
        s.poster_scale = 200.0;
        s.range = Range::Current;
        // 200 %: 2 × 2 sheets of paper, one more each way for the 10 mm overlap
        assert_eq!(layout(&s, &sizes, 2, "w").len(), 9);
    }

    #[test]
    fn math_letters_become_plain() {
        let t: String = "𝑀𝑛 ℎ𝑏 𝛽1 𝜑 𝟐".chars().map(plain_letter).collect();
        assert_eq!(t, "Mn hb β1 φ 2");
    }
}
