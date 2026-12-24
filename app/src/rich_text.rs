//! Text regions with formatting, and their editor.
//!
//! The text stays plain in the worksheet (`RegionKind::Text::text`, one
//! paragraph per line) with a [`TextFormat`] beside it: bold, italic,
//! underline, super/subscript, font and size over ranges of characters, and
//! alignment and line spacing per paragraph, plus an optional wrap width.
//!
//! Each paragraph is laid out as one egui text job (so it wraps, aligns and
//! justifies) and the paragraphs are stacked. The editor works on character
//! indices over the whole text; Enter starts a new paragraph, Esc or a click
//! elsewhere ends editing, and the arrow keys move on into the next region at
//! the edges of the text.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use eframe::egui::{
    self, Align, Color32, CursorIcon, Event, FontFamily, FontId, Galley, Key, Painter, Pos2, Rect,
    Sense, Stroke, StrokeKind, Ui, Vec2, pos2,
    text::{CCursor, LayoutJob, TextFormat as Look},
    vec2,
};
use engine::{ParagraphStyle, RegionKind, Script, TextAlign, TextFormat, TextStyle};

use crate::VnomenApp;
use crate::canvas::{GRID, snap};
use crate::editor::Cursor;
use crate::fonts;

/// Default text size, in typographic points.
pub const TEXT_SIZE: f32 = engine::richtext::DEFAULT_SIZE;
/// Screen points (1/96 in) per typographic point.
const PT: f32 = 96.0 / 72.0;
/// Line spacing choices (× single).
pub const SPACINGS: [f32; 6] = [1.0, 1.15, 1.5, 2.0, 2.5, 3.0];
/// Font sizes offered in the ribbon.
pub const SIZES: [f32; 15] = [
    8.0, 9.0, 10.0, 10.5, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 36.0, 48.0, 72.0,
];
/// Padding around the text inside the region box (× zoom).
const PAD: f32 = 4.0;

/// Text faces that could not be found (the default face is used instead).
static MISSING: Mutex<Vec<FontFamily>> = Mutex::new(Vec::new());

/// Text faces asked for and ready, so each is loaded once.
#[derive(Default)]
pub(crate) struct TextFonts {
    requested: HashSet<FontFamily>,
    ready: HashSet<FontFamily>,
}

/// A formatting command from the ribbon or a shortcut.
#[derive(Debug, Clone, PartialEq)]
pub enum TextCommand {
    Bold,
    Italic,
    Underline,
    Super,
    Sub,
    Font(Option<String>),
    Size(f32),
    Align(TextAlign),
    Spacing(f32),
}

/// What the ribbon shows for the text being edited (or the selected text region).
#[derive(Debug, Clone, Default)]
pub struct TextState {
    pub style: TextStyle,
    pub paragraph: ParagraphStyle,
}

/// The editing state; the text itself lives in the worksheet.
pub(crate) struct TextEditor {
    pub region: u64,
    pub cursor: usize,
    pub anchor: usize,
    /// Style for the next typed characters, set by a command with nothing selected.
    pub pending: Option<TextStyle>,
    /// x (region-local, screen points) kept while moving up and down.
    h_pos: Option<f32>,
    /// Last frame's layout, region-local: for Up/Down/Home/End and clicks.
    layout: Option<TextLayout>,
}

impl TextEditor {
    pub fn new(region: u64, cursor: usize) -> Self {
        Self {
            region,
            cursor,
            anchor: cursor,
            pending: None,
            h_pos: None,
            layout: None,
        }
    }

    fn selection(&self) -> (usize, usize) {
        (self.cursor.min(self.anchor), self.cursor.max(self.anchor))
    }

    fn move_to(&mut self, idx: usize, extend: bool) {
        self.cursor = idx;
        if !extend {
            self.anchor = idx;
        }
        self.pending = None;
    }
}

// ── The text as characters, styles and paragraphs ─────────────────────

/// A text region opened up for editing.
#[derive(Clone)]
pub(crate) struct Doc {
    pub chars: Vec<char>,
    pub styles: Vec<TextStyle>,
    pub paras: Vec<ParagraphStyle>,
    pub width: Option<f32>,
}

impl Doc {
    pub fn new(text: &str, format: &TextFormat) -> Self {
        let chars: Vec<char> = text.chars().collect();
        let styles = format.char_styles(chars.len());
        let n = chars.iter().filter(|c| **c == '\n').count() + 1;
        let paras = (0..n).map(|k| format.paragraph(k)).collect();
        Self {
            chars,
            styles,
            paras,
            width: format.width,
        }
    }

    pub fn into_kind(self) -> RegionKind {
        let mut format = TextFormat {
            runs: TextFormat::runs_from(&self.styles),
            paragraphs: Vec::new(),
            width: self.width,
        };
        format.set_paragraphs(self.paras);
        RegionKind::Text {
            text: self.chars.into_iter().collect(),
            format,
        }
    }

    /// Paragraph holding character position `idx`.
    pub fn para_of(&self, idx: usize) -> usize {
        self.chars[..idx.min(self.chars.len())]
            .iter()
            .filter(|c| **c == '\n')
            .count()
    }

    /// Paragraphs touched by `a..b` (at least the one at `a`).
    fn paras_in(&self, a: usize, b: usize) -> std::ops::RangeInclusive<usize> {
        self.para_of(a)..=self.para_of(b)
    }

    /// Replace characters `a..b` with `text` in `style`.
    pub fn replace(&mut self, a: usize, b: usize, text: &str, style: &TextStyle) {
        let removed = self.chars[a..b].iter().filter(|c| **c == '\n').count();
        let k = self.para_of(a);
        self.paras
            .drain(k + 1..(k + 1 + removed).min(self.paras.len()));
        let new: Vec<char> = text.chars().filter(|c| *c != '\r').collect();
        let added = new.iter().filter(|c| **c == '\n').count();
        let here = self.paras.get(k).copied().unwrap_or_default();
        for _ in 0..added {
            self.paras.insert(k + 1, here);
        }
        self.styles
            .splice(a..b, std::iter::repeat_n(style.clone(), new.len()));
        self.chars.splice(a..b, new);
        let n = self.chars.iter().filter(|c| **c == '\n').count() + 1;
        self.paras.resize(n, ParagraphStyle::default());
    }

    /// The style typed text gets at `idx`: that of the character before it in
    /// the same paragraph, else the one after.
    fn style_at(&self, idx: usize) -> Option<TextStyle> {
        let before = idx.checked_sub(1).filter(|i| self.chars[*i] != '\n');
        let after = Some(idx).filter(|i| *i < self.chars.len() && self.chars[*i] != '\n');
        before.or(after).map(|i| self.styles[i].clone())
    }

    fn word_bounds(&self, idx: usize) -> (usize, usize) {
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let mut a = idx.min(self.chars.len());
        let mut b = a;
        while a > 0 && word(self.chars[a - 1]) {
            a -= 1;
        }
        while b < self.chars.len() && word(self.chars[b]) {
            b += 1;
        }
        (a, b)
    }

    fn para_bounds(&self, idx: usize) -> (usize, usize) {
        let mut a = idx.min(self.chars.len());
        let mut b = a;
        while a > 0 && self.chars[a - 1] != '\n' {
            a -= 1;
        }
        while b < self.chars.len() && self.chars[b] != '\n' {
            b += 1;
        }
        (a, b)
    }

    /// Next word boundary left (`dir < 0`) or right of `idx`.
    fn word_step(&self, idx: usize, dir: i32) -> usize {
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let mut i = idx;
        if dir < 0 {
            while i > 0 && !word(self.chars[i - 1]) {
                i -= 1;
            }
            while i > 0 && word(self.chars[i - 1]) {
                i -= 1;
            }
        } else {
            let n = self.chars.len();
            while i < n && word(self.chars[i]) {
                i += 1;
            }
            while i < n && !word(self.chars[i]) {
                i += 1;
            }
        }
        i
    }
}

// ── Layout ──────────────────────────────────────────────────────────────

struct Para {
    galley: Arc<Galley>,
    /// Where the galley's origin goes, region-local (before padding).
    offset: Vec2,
    start: usize,
    len: usize,
}

/// A laid-out text region (positions relative to the text's top-left).
pub(crate) struct TextLayout {
    paras: Vec<Para>,
    pub size: Vec2,
}

fn cursor_at(i: usize, next_row: bool) -> CCursor {
    let mut c = CCursor::new(i);
    c.prefer_next_row = next_row;
    c
}

/// Narrowest text in a box.
const MIN_WIDTH: f32 = 40.0;

/// A text box being resized by one of its edges.
pub(crate) struct TextResize {
    id: u64,
    /// Where the other edge stays, on the page.
    fixed: f32,
    /// Height of the region when the drag started.
    height: f32,
    /// Frames until the drag is finished, once the button is released.
    settle: u8,
}

/// Left edge of the region and width of its text, when one edge is dragged to
/// `to` and the other stays at `fixed`. The left edge keeps to the grid; the
/// right one goes no further than `limit`.
fn dragged_box(to: f32, fixed: f32, left: bool, limit: f32) -> (f32, f32) {
    let least = MIN_WIDTH + 2.0 * PAD;
    if left {
        let most = ((fixed - least) / GRID).floor() * GRID;
        let x = snap(to).min(most).max(0.0);
        (x, (fixed - x - 2.0 * PAD).max(MIN_WIDTH).round())
    } else {
        let width = to.min(limit) - fixed - 2.0 * PAD;
        (fixed, width.max(MIN_WIDTH).floor())
    }
}

/// Size of a sub- or superscript, and how far its baseline is above or below
/// that of the text beside it, as parts of the size of that text.
const SCRIPT_SIZE: f32 = 0.66;
const SUPER_UP: f32 = 0.36;
const SUB_DOWN: f32 = 0.16;

/// Where a font has its baseline below the top of its line, and the height of
/// that line.
fn font_metrics(ctx: &egui::Context, font: &FontId) -> (f32, f32) {
    let g = ctx.fonts_mut(|f| f.layout_no_wrap("x".into(), font.clone(), Color32::BLACK));
    let glyph = g.rows.first().and_then(|r| r.row.glyphs.first());
    glyph.map_or((font.size, font.size * 1.25), |g| {
        let ascent = g.font_face_ascent + 0.5 * (g.font_height - g.font_face_height);
        (ascent, g.font_height)
    })
}

/// The line height and alignment that put small text `up` above the baseline
/// (below it when negative) of the text it belongs to. egui has no setting for
/// that: it centres text in its own line height and lines that height up with
/// the top or the bottom of the row. `font` and `small` are [`font_metrics`],
/// `line` the line height of the text, `tallest` that of the row. The result is
/// not taller than the row, so that the lines keep their distance.
fn script_line(
    font: (f32, f32),
    small: (f32, f32),
    line: f32,
    up: f32,
    tallest: f32,
) -> (f32, Align) {
    // the baseline above the bottom of the row, for the text and the small text
    let base = line - font.0 - 0.5 * (line - font.1);
    let bottom = 2.0 * (base + up + small.0) - small.1;
    if bottom <= tallest {
        (bottom, Align::BOTTOM)
    } else {
        // from the top
        let y = tallest - base - up;
        (2.0 * (y - small.0) + small.1, Align::TOP)
    }
}

impl TextLayout {
    fn para_at_index(&self, idx: usize) -> Option<&Para> {
        self.paras
            .iter()
            .find(|p| idx >= p.start && idx <= p.start + p.len)
    }

    /// The caret rectangle before character `idx`, as tall as the text beside
    /// it (small in superscript, subscript or small text).
    pub fn caret(&self, idx: usize) -> Rect {
        let Some(p) = self.para_at_index(idx) else {
            return Rect::from_min_size(Pos2::ZERO, vec2(0.0, TEXT_SIZE * PT));
        };
        let at = idx - p.start;
        let rect = p.galley.pos_from_cursor(cursor_at(at, true));
        // the glyph before the caret (or after it at the start of a row) sets its height
        let mut start = 0;
        for row in &p.galley.rows {
            let n = row.char_count_including_newline().0;
            let glyphs = &row.row.glyphs;
            if at < start + n || (at == start + n && !row.ends_with_newline) {
                let col = at - start;
                let g = if col > 0 {
                    glyphs.get(col - 1)
                } else {
                    glyphs.first()
                };
                if let Some(g) = g {
                    let top = row.pos.y + g.pos.y - g.font_ascent;
                    let r = Rect::from_min_max(
                        pos2(rect.min.x, top),
                        pos2(rect.max.x, top + g.font_height),
                    );
                    return r.translate(p.offset);
                }
                break;
            }
            start += n;
        }
        rect.translate(p.offset)
    }

    /// The character position nearest to point `at` (region-local).
    pub fn index_at(&self, at: Vec2) -> usize {
        let p = self
            .paras
            .iter()
            .rev()
            .find(|p| at.y >= p.offset.y)
            .or(self.paras.first());
        match p {
            Some(p) => p.start + p.galley.cursor_from_pos(at - p.offset).index.0.min(p.len),
            None => 0,
        }
    }

    /// Highlight rectangles for characters `a..b`.
    fn selection_rects(&self, a: usize, b: usize) -> Vec<Rect> {
        let mut out = Vec::new();
        for p in &self.paras {
            let (lo, hi) = (a.max(p.start), b.min(p.start + p.len));
            if lo > hi || (lo == hi && !(a < p.start + p.len + 1 && b > p.start + p.len)) {
                continue;
            }
            let mut rs = 0;
            for row in &p.galley.rows {
                let n = row.char_count_including_newline().0;
                let (r0, r1) = (rs, rs + n);
                rs = r1;
                let (s, e) = ((lo - p.start).max(r0), (hi - p.start).min(r1));
                if s > e {
                    continue;
                }
                let r_a = p.galley.pos_from_cursor(cursor_at(s, true));
                let r_b = p.galley.pos_from_cursor(cursor_at(e, false));
                // a selected paragraph break: a little extra width
                let extra = if hi == p.start + p.len && b > hi && e == r1 {
                    5.0
                } else {
                    0.0
                };
                let r = Rect::from_min_max(
                    pos2(r_a.min.x, r_a.min.y),
                    pos2(r_b.min.x + extra, r_a.max.y),
                );
                if r.width() > 0.0 {
                    out.push(r.translate(p.offset));
                }
            }
        }
        out
    }

    fn paint(&self, painter: &Painter, at: Pos2, color: Color32) {
        for p in &self.paras {
            painter.galley(at + p.offset, p.galley.clone(), color);
        }
    }
}

impl VnomenApp {
    /// The egui family for a style's face; the default text face (or the
    /// interface font) while a face is still loading or is not installed.
    pub(crate) fn text_face(&mut self, ctx: &egui::Context, style: &TextStyle) -> FontFamily {
        let name = style.font.as_deref().unwrap_or(fonts::TEXT_DEFAULT);
        let family = fonts::text_family(name, style.bold, style.italic);
        if self.text_fonts.ready.contains(&family) {
            return family;
        }
        if self.text_fonts.requested.contains(&family) && fonts::text_face_ready(ctx, &family) {
            self.text_fonts.ready.insert(family.clone());
            return family;
        }
        if self.text_fonts.requested.insert(family.clone()) {
            let (lib, ctx2, fam, name) = (
                self.font_library.clone(),
                ctx.clone(),
                family.clone(),
                name.to_string(),
            );
            let (bold, italic) = (style.bold, style.italic);
            std::thread::spawn(move || {
                match fonts::bundled_text_face(&name, bold, italic)
                    .or_else(|| lib.load_face(&name, bold, italic))
                {
                    Some(data) => fonts::add_text_face(&ctx2, &fam, data),
                    None => {
                        if let Ok(mut m) = MISSING.lock() {
                            m.push(fam);
                        }
                    }
                }
                ctx2.request_repaint();
            });
        }
        let missing = MISSING.lock().is_ok_and(|m| m.contains(&family));
        if style.font.is_some() && (missing || !self.text_fonts.ready.contains(&family)) {
            // the chosen font is loading or not installed: the default face meanwhile
            return self.text_face(
                ctx,
                &TextStyle {
                    font: None,
                    ..style.clone()
                },
            );
        }
        FontFamily::Proportional
    }

    fn look(
        &mut self,
        ctx: &egui::Context,
        style: &TextStyle,
        z: f32,
        color: Color32,
        spacing: f32,
        tallest: f32,
    ) -> Look {
        let size = style.size.unwrap_or(TEXT_SIZE) * PT * z;
        let family = self.text_face(ctx, style);
        let base = FontId::new(size, family.clone());
        let mut look = Look::simple(base.clone(), color);
        if spacing != 1.0 {
            let row = ctx.fonts_mut(|f| f.row_height(&base));
            look.line_height = Some(row * spacing);
        }
        match style.script {
            Script::Super | Script::Sub => {
                let up = if style.script == Script::Super {
                    SUPER_UP
                } else {
                    -SUB_DOWN
                };
                look.font_id = FontId::new(size * SCRIPT_SIZE, family);
                let line = look
                    .line_height
                    .unwrap_or_else(|| ctx.fonts_mut(|f| f.row_height(&base)));
                let (height, valign) = script_line(
                    font_metrics(ctx, &base),
                    font_metrics(ctx, &look.font_id),
                    line,
                    up * size,
                    tallest,
                );
                look.line_height = Some(height);
                look.valign = valign;
            }
            Script::Normal => {}
        }
        if style.underline {
            look.underline = Stroke::new((size / 15.0).max(1.0), color);
        }
        look
    }

    /// The height of a line of text in this style (of the text it belongs to,
    /// for a sub- or superscript).
    fn line_height(&mut self, ctx: &egui::Context, style: &TextStyle, z: f32, spacing: f32) -> f32 {
        let size = style.size.unwrap_or(TEXT_SIZE) * PT * z;
        let font = FontId::new(size, self.text_face(ctx, style));
        ctx.fonts_mut(|f| f.row_height(&font)) * spacing
    }

    /// Lay out a text region at zoom `z`.
    pub(crate) fn layout_text(
        &mut self,
        ctx: &egui::Context,
        text: &str,
        format: &TextFormat,
        z: f32,
        color: Color32,
    ) -> TextLayout {
        let chars: Vec<char> = text.chars().collect();
        let styles = format.char_styles(chars.len());
        let wrap = format.width.map(|w| w * z);
        let mut paras = Vec::new();
        let mut start: usize = 0;
        for (k, line) in text.split('\n').enumerate() {
            let len = line.chars().count();
            let ps = format.paragraph(k);
            let mut job = LayoutJob {
                halign: Align::LEFT,
                ..Default::default()
            };
            job.wrap.max_width = wrap.unwrap_or(f32::INFINITY);
            job.halign = match ps.align {
                TextAlign::Center => Align::Center,
                TextAlign::Right => Align::RIGHT,
                _ => Align::LEFT,
            };
            job.justify = ps.align == TextAlign::Justify;
            // sub- and superscripts are placed in the height of the line
            let here = &styles[start..start + len];
            let mut tallest: f32 = 0.0;
            if here.iter().any(|s| s.script != Script::Normal) {
                for (i, s) in here.iter().enumerate() {
                    if i == 0 || here[i - 1] != *s {
                        tallest = tallest.max(self.line_height(ctx, s, z, ps.spacing));
                    }
                }
                if here[0].script != Script::Normal {
                    job.first_row_min_height = self.line_height(ctx, &here[0], z, ps.spacing);
                }
            }
            if len == 0 {
                // an empty paragraph still has the height of a line
                let s = styles
                    .get(start.saturating_sub(1))
                    .cloned()
                    .unwrap_or_default();
                let tallest = self.line_height(ctx, &s, z, ps.spacing);
                let look = self.look(ctx, &s, z, color, ps.spacing, tallest);
                job.append("", 0.0, look);
            }
            let mut i = start;
            while i < start + len {
                let mut j = i + 1;
                while j < start + len && styles[j] == styles[i] {
                    j += 1;
                }
                let look = self.look(ctx, &styles[i], z, color, ps.spacing, tallest);
                job.append(&chars[i..j].iter().collect::<String>(), 0.0, look);
                i = j;
            }
            let galley = ctx.fonts_mut(|f| f.layout_job(job));
            paras.push(Para {
                galley,
                offset: Vec2::ZERO,
                start,
                len,
            });
            start += len + 1;
        }
        let width =
            wrap.unwrap_or_else(|| paras.iter().map(|p| p.galley.size().x).fold(0.0, f32::max));
        let mut y = 0.0;
        for (k, p) in paras.iter_mut().enumerate() {
            let x = match format.paragraph(k).align {
                TextAlign::Center => width / 2.0,
                TextAlign::Right => width,
                _ => 0.0,
            };
            p.offset = vec2(x, y);
            y += p.galley.size().y;
        }
        TextLayout {
            paras,
            size: vec2(width.max(4.0 * z), y),
        }
    }

    fn text_doc(&self, id: u64) -> Option<Doc> {
        match self.ws.regions.iter().find(|r| r.id == id).map(|r| &r.kind) {
            Some(RegionKind::Text { text, format }) => Some(Doc::new(text, format)),
            _ => None,
        }
    }

    /// Handles on the left and right edge of a text region set its width: the
    /// lines wrap again, the font stays and the height follows the text.
    fn width_handles(&mut self, ui: &mut Ui, id: u64, rect: Rect, origin: Pos2) {
        let z = self.canvas_zoom;
        for (name, left) in [("vnomen-text-left", true), ("vnomen-text-width", false)] {
            let middle = if left {
                rect.left_center()
            } else {
                rect.right_center()
            };
            // wider outside the box than inside, where it would be in the way of the text
            let out = if left { -3.0 } else { 3.0 };
            let resp = ui
                .interact(
                    Rect::from_center_size(
                        middle + vec2(out, 0.0),
                        vec2(14.0, rect.height().max(14.0)),
                    ),
                    self.wid(name, id),
                    Sense::click_and_drag(),
                )
                .on_hover_text("Drag: width of the text box. Double-click: as wide as its text");
            let active = resp.hovered() || resp.dragged();
            if active {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
            }
            let knob = Rect::from_center_size(middle, vec2(7.0, 11.0));
            let accent = crate::palette::accent();
            let fill = if active { accent } else { Color32::WHITE };
            ui.painter()
                .rect(knob, 2, fill, Stroke::new(1.2, accent), StrokeKind::Inside);
            let (x0, x1) = ((rect.min.x - origin.x) / z, (rect.max.x - origin.x) / z);
            if resp.drag_started() {
                self.drag_snapshot = Some(self.ws.clone());
                self.text_resize = Some(TextResize {
                    id,
                    fixed: if left { x1 } else { x0 },
                    height: rect.height() / z,
                    settle: 2,
                });
            }
            let fixed = self
                .text_resize
                .as_ref()
                .filter(|t| t.id == id)
                .map(|t| t.fixed);
            if resp.dragged()
                && let (Some(p), Some(fixed)) = (resp.interact_pointer_pos(), fixed)
                && let Some(mut doc) = self.text_doc(id)
            {
                let geom = self.geom();
                let limit = if geom.paged {
                    geom.content_w
                } else {
                    f32::INFINITY
                };
                let (x, width) = dragged_box((p.x - origin.x) / z, fixed, left, limit);
                doc.width = Some(width);
                self.store_doc(id, doc);
                if let Some(r) = self.ws.region_mut(id) {
                    r.x = x;
                }
            }
            if resp.double_clicked()
                && let Some(mut doc) = self.text_doc(id)
                && doc.width.is_some()
            {
                if !self.text_editor.as_ref().is_some_and(|e| e.region == id) {
                    self.push_undo(self.ws.clone());
                }
                doc.width = None;
                self.store_doc(id, doc);
            }
        }
    }

    /// After the page is laid out: text that grew taller, by typing or in a
    /// narrower box, moves what it would cover down.
    pub(crate) fn make_room_for_text(&mut self, pointer_down: bool) {
        // while the box is resized: from the places at the start of the drag, so
        // that everything goes back when the box gets wider again
        if let Some(mut t) = self.text_resize.take() {
            if let Some(before) = &self.drag_snapshot {
                for r in self.ws.regions.iter_mut().filter(|r| r.id != t.id) {
                    if let Some(b) = before.regions.iter().find(|b| b.id == r.id) {
                        r.y = b.y;
                    }
                }
                for (s, b) in self.ws.sections.iter_mut().zip(&before.sections) {
                    s.y = b.y;
                }
            }
            self.make_room(t.id, t.height);
            // the last width shows a frame after the button is released
            if !pointer_down {
                t.settle -= 1;
            }
            if t.settle > 0 {
                self.text_resize = Some(t);
            } else {
                self.finish_drag();
            }
            self.relayout = true;
        }
        if let Some((id, height)) = self.text_wrapped.take() {
            self.make_room(id, height);
        }
        let typed = self.text_editor.as_ref().map(|e| e.region);
        let now = typed.and_then(|id| Some((id, self.region_rects.get(&id)?.height())));
        if let (Some((id, height)), Some((was, before))) = (now, self.text_height)
            && id == was
            && height > before + 1.0
            && self.text_resize.is_none()
        {
            self.make_room(id, before);
        }
        self.text_height = now;
    }

    /// Text region `id` was `before` high: if it now reaches over something
    /// that was below it, that and everything further down moves, in grid steps.
    fn make_room(&mut self, id: u64, before: f32) {
        let Some(rect) = self.region_rects.get(&id).copied() else {
            return;
        };
        let Some(top) = self.ws.regions.iter().find(|r| r.id == id).map(|r| r.y) else {
            return;
        };
        let bottom = top + before;
        let below = |y: f32| y >= bottom - 0.5 && y > top;
        let covered = |r: &engine::Region| {
            self.region_rects
                .get(&r.id)
                .is_none_or(|q| q.min.x < rect.max.x && q.max.x > rect.min.x)
        };
        let first = self
            .ws
            .regions
            .iter()
            .filter(|r| below(r.y) && covered(r))
            .map(|r| r.y)
            .chain(self.ws.sections.iter().map(|s| s.y).filter(|y| below(*y)))
            .fold(f32::INFINITY, f32::min);
        let d = ((top + rect.height() - first) / GRID - 0.01).ceil() * GRID;
        if d > 0.0 {
            for r in self.ws.regions.iter_mut().filter(|r| below(r.y)) {
                r.y += d;
            }
            for s in self.ws.sections.iter_mut().filter(|s| below(s.y)) {
                s.y += d;
            }
            self.dirty = true;
            self.relayout = true;
        }
    }

    fn store_doc(&mut self, id: u64, doc: Doc) {
        if let Some(r) = self.ws.region_mut(id) {
            let kind = doc.into_kind();
            if r.kind != kind {
                r.kind = kind;
                self.dirty = true;
            }
        }
    }

    /// Start editing text region `id` with the caret at `cursor` (end if `None`).
    pub(crate) fn start_text_edit(&mut self, id: u64, cursor: Option<usize>) {
        let len = self.text_doc(id).map_or(0, |d| d.chars.len());
        self.text_editor = Some(TextEditor::new(id, cursor.unwrap_or(len).min(len)));
        self.edit_snapshot = Some(self.ws.clone());
    }

    /// A text region on the page, shown or being edited. Returns its rect.
    pub(crate) fn text_region_ui(
        &mut self,
        ui: &mut Ui,
        id: u64,
        top_left: Pos2,
        origin: Pos2,
        ghost: Option<Pos2>,
        faded: bool,
    ) -> Rect {
        let z = self.canvas_zoom;
        let pad = PAD * z;
        let (text, format) = match self.ws.regions.iter().find(|r| r.id == id).map(|r| &r.kind) {
            Some(RegionKind::Text { text, format }) => (text.clone(), format.clone()),
            _ => return Rect::from_min_size(top_left, Vec2::ZERO),
        };
        let color = ui.visuals().strong_text_color();
        let weak = ui.visuals().weak_text_color();
        let layout = self.layout_text(ui.ctx(), &text, &format, z, color);
        let editing = self.text_editor.as_ref().is_some_and(|e| e.region == id);
        let content = layout
            .size
            .max(vec2(if editing { 60.0 } else { 24.0 }, 20.0) * z);
        let rect = Rect::from_min_size(top_left, content + Vec2::splat(2.0 * pad));
        let at = top_left + Vec2::splat(pad);
        let painter = ui.painter().clone();

        // entered with Up/Down from another region: the caret goes near the old x
        if let Some((gid, gx, from_above)) = self.caret_goal
            && gid == id
            && let Some(ed) = self.text_editor.as_mut().filter(|e| e.region == id)
        {
            let x = origin.x + gx * z - at.x;
            let y = if from_above { 1.0 } else { layout.size.y - 1.0 };
            let i = layout.index_at(vec2(x, y));
            ed.move_to(i, false);
            self.caret_goal = None;
        }

        let resp = ui.interact(rect, self.wid("vnomen-text", id), Sense::click_and_drag());
        if !self.printing && !editing {
            self.region_menu(&resp, id, |_, _| {});
        }
        // ── frame ──
        if editing {
            painter.rect_stroke(
                rect.expand(1.0),
                3,
                Stroke::new(1.5, crate::palette::accent()),
                StrokeKind::Outside,
            );
        } else if self.is_selected(id) {
            painter.rect_stroke(
                rect,
                2,
                Stroke::new(1.2, crate::palette::accent()),
                StrokeKind::Inside,
            );
            if self.group.contains(&id) {
                painter.rect_filled(rect, 2, crate::palette::accent().gamma_multiply(0.07));
            }
        } else if resp.hovered() {
            painter.rect_stroke(
                rect,
                2,
                Stroke::new(1.0, weak.gamma_multiply(0.5)),
                StrokeKind::Inside,
            );
        }
        if let Some(g) = ghost {
            let d = g - top_left;
            layout.paint(&painter, at + d, color.gamma_multiply(0.4));
            let r = rect.translate(d);
            let pts = [
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ];
            painter.extend(egui::Shape::dashed_line(
                &pts,
                Stroke::new(1.0, weak.gamma_multiply(0.8)),
                5.0,
                4.0,
            ));
        }

        // ── selection and caret ──
        if let Some(ed) = self.text_editor.as_ref().filter(|e| e.region == id) {
            let (a, b) = ed.selection();
            for r in layout.selection_rects(a, b) {
                painter.rect_filled(
                    r.translate(at.to_vec2()),
                    1,
                    crate::palette::accent().gamma_multiply(0.28),
                );
            }
        }
        layout.paint(
            &painter,
            at,
            if faded {
                color.gamma_multiply(0.45)
            } else {
                color
            },
        );
        if let Some(ed) = self.text_editor.as_ref().filter(|e| e.region == id) {
            let c = layout.caret(ed.cursor).translate(at.to_vec2());
            self.caret_page = Some(((c.left_center() - origin) / z).to_pos2());
            let cursor = Cursor {
                path: Vec::new(),
                idx: ed.cursor,
            };
            let alpha = self.caret_alpha(ui.ctx(), id, &cursor, text.len() + ed.anchor * 7919);
            if alpha > 0.0 {
                painter.line_segment(
                    [c.center_top(), c.center_bottom()],
                    Stroke::new(1.6, crate::palette::accent().gamma_multiply(alpha)),
                );
            }
        }

        // ── width of the box: a handle on the left and on the right edge ──
        if !self.printing && (editing || self.selected == Some(id)) {
            self.width_handles(ui, id, rect, origin);
        }

        // ── mouse ──
        let local = |p: Pos2| p - at;
        if editing {
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::Text);
            }
            let shift = ui.input(|i| i.modifiers.shift);
            let pressed = ui.input(|i| i.pointer.primary_pressed());
            if let Some(p) = ui
                .input(|i| i.pointer.interact_pos())
                .filter(|p| rect.contains(*p))
                && let Some(ed) = self.text_editor.as_mut()
            {
                let i = layout.index_at(local(p));
                if pressed && resp.hovered() {
                    ed.move_to(i, shift);
                    ed.h_pos = None;
                }
            }
            if resp.dragged()
                && let (Some(p), Some(ed)) =
                    (resp.interact_pointer_pos(), self.text_editor.as_mut())
            {
                ed.move_to(layout.index_at(local(p)), true);
            }
            if resp.double_clicked()
                && let (Some(p), Some(doc)) = (resp.interact_pointer_pos(), self.text_doc(id))
                && let Some(ed) = self.text_editor.as_mut()
            {
                let (a, b) = doc.word_bounds(layout.index_at(local(p)));
                ed.anchor = a;
                ed.cursor = b;
            }
            if resp.triple_clicked()
                && let (Some(p), Some(doc)) = (resp.interact_pointer_pos(), self.text_doc(id))
                && let Some(ed) = self.text_editor.as_mut()
            {
                let (a, b) = doc.para_bounds(layout.index_at(local(p)));
                ed.anchor = a;
                ed.cursor = b;
            }
        } else {
            if resp.dragged() {
                let alt = ui.input(|i| i.modifiers.alt);
                ui.ctx().set_cursor_icon(if alt {
                    CursorIcon::Copy
                } else {
                    CursorIcon::Grabbing
                });
            } else if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::Text);
            }
            if resp.drag_started() {
                self.begin_move(id);
            }
            if resp.dragged() {
                self.move_by(resp.drag_delta() / z);
            }
            if resp.drag_stopped() {
                let alt = ui.input(|i| i.modifiers.alt);
                self.end_move(alt);
            }
            if self.shift_click(&resp, id) {
                // added to the selection, not opened for typing
            } else if resp.clicked() {
                let i = resp
                    .interact_pointer_pos()
                    .map(|p| layout.index_at(local(p)));
                self.start_editing(
                    ui.ctx(),
                    id,
                    i.map(|idx| Cursor {
                        path: Vec::new(),
                        idx,
                    }),
                );
            }
        }
        if let Some(ed) = self.text_editor.as_mut().filter(|e| e.region == id) {
            ed.layout = Some(layout);
        }
        rect
    }

    /// Keyboard input for the text being edited (called at the start of a frame).
    pub(crate) fn text_keyboard(&mut self, ctx: &egui::Context) {
        let Some(id) = self.text_editor.as_ref().map(|e| e.region) else {
            return;
        };
        if ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        let events = ctx.input_mut(|i| {
            let mut taken = Vec::new();
            i.events.retain(|e| {
                let take = match e {
                    Event::Text(_) | Event::Paste(_) | Event::Copy | Event::Cut => true,
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => {
                        let cmd = modifiers.command && !modifiers.alt;
                        matches!(
                            key,
                            Key::ArrowLeft
                                | Key::ArrowRight
                                | Key::ArrowUp
                                | Key::ArrowDown
                                | Key::Home
                                | Key::End
                                | Key::Backspace
                                | Key::Delete
                                | Key::Enter
                                | Key::Escape
                                | Key::Tab
                        ) || (cmd
                            && matches!(
                                key,
                                Key::A
                                    | Key::B
                                    | Key::I
                                    | Key::U
                                    | Key::E
                                    | Key::L
                                    | Key::R
                                    | Key::J
                                    | Key::Num1
                                    | Key::Num2
                                    | Key::Num5
                            ))
                            || (cmd
                                && modifiers.shift
                                && matches!(key, Key::Equals | Key::Plus | Key::Minus))
                    }
                    _ => false,
                };
                if take {
                    taken.push(e.clone());
                }
                !take
            });
            taken
        });
        if events.is_empty() {
            return;
        }
        let Some(mut doc) = self.text_doc(id) else {
            self.text_editor = None;
            return;
        };
        let new_style = self.ws.text_default.style();
        let mut finish = false;
        let mut blank_enters = 0; // Enter in an empty text region: room above it
        let mut hop: Option<Key> = None;
        let mut commands = Vec::new();
        let mut events = events.into_iter();
        for e in events.by_ref() {
            let Some(ed) = self.text_editor.as_mut() else {
                break;
            };
            let n = doc.chars.len();
            let (a, b) = ed.selection();
            let typing = |ed: &TextEditor, doc: &Doc| {
                ed.pending
                    .clone()
                    .or_else(|| doc.style_at(a))
                    .unwrap_or_else(|| new_style.clone())
            };
            match e {
                Event::Text(t) => {
                    let style = typing(ed, &doc);
                    doc.replace(a, b, &t, &style);
                    let at = a + t.chars().count();
                    ed.cursor = at;
                    ed.anchor = at;
                    ed.h_pos = None;
                }
                Event::Paste(t) => {
                    let style = typing(ed, &doc);
                    doc.replace(a, b, &t, &style);
                    let at = a + t.replace('\r', "").chars().count();
                    ed.move_to(at, false);
                }
                Event::Copy | Event::Cut => {
                    if a < b {
                        ctx.copy_text(doc.chars[a..b].iter().collect());
                        if matches!(e, Event::Cut) {
                            doc.replace(a, b, "", &TextStyle::default());
                            ed.move_to(a, false);
                        }
                    }
                }
                Event::Key { key, modifiers, .. } => {
                    let shift = modifiers.shift;
                    let cmd = modifiers.command;
                    let layout = ed.layout.as_ref();
                    match key {
                        Key::A if cmd => {
                            ed.anchor = 0;
                            ed.cursor = n;
                        }
                        Key::B if cmd => commands.push(TextCommand::Bold),
                        Key::I if cmd => commands.push(TextCommand::Italic),
                        Key::U if cmd => commands.push(TextCommand::Underline),
                        Key::E if cmd => commands.push(TextCommand::Align(TextAlign::Center)),
                        Key::L if cmd => commands.push(TextCommand::Align(TextAlign::Left)),
                        Key::R if cmd => commands.push(TextCommand::Align(TextAlign::Right)),
                        Key::J if cmd => commands.push(TextCommand::Align(TextAlign::Justify)),
                        // Ctrl+Shift+"+": superscript, Ctrl+Shift+"-": subscript
                        Key::Equals | Key::Plus if cmd && shift => {
                            commands.push(TextCommand::Super)
                        }
                        Key::Minus if cmd && shift => commands.push(TextCommand::Sub),
                        Key::Num1 if cmd => commands.push(TextCommand::Spacing(1.0)),
                        Key::Num5 if cmd => commands.push(TextCommand::Spacing(1.5)),
                        Key::Num2 if cmd => commands.push(TextCommand::Spacing(2.0)),
                        Key::ArrowLeft | Key::ArrowRight => {
                            let right = key == Key::ArrowRight;
                            if !shift && a != b {
                                ed.move_to(if right { b } else { a }, false);
                            } else if (right && ed.cursor == n) || (!right && ed.cursor == 0) {
                                if !shift {
                                    hop = Some(key);
                                    break;
                                }
                            } else {
                                let to = if cmd {
                                    doc.word_step(ed.cursor, if right { 1 } else { -1 })
                                } else if right {
                                    ed.cursor + 1
                                } else {
                                    ed.cursor - 1
                                };
                                ed.move_to(to, shift);
                            }
                            ed.h_pos = None;
                        }
                        Key::ArrowUp | Key::ArrowDown => {
                            let Some(l) = layout else {
                                // not laid out yet: by paragraph, same column
                                let (p0, _) = doc.para_bounds(ed.cursor);
                                let col = ed.cursor - p0;
                                let to = if key == Key::ArrowUp {
                                    if p0 == 0 {
                                        hop = Some(key);
                                        break;
                                    }
                                    let (q0, q1) = doc.para_bounds(p0 - 1);
                                    (q0 + col).min(q1)
                                } else {
                                    let (_, p1) = doc.para_bounds(ed.cursor);
                                    if p1 >= n {
                                        hop = Some(key);
                                        break;
                                    }
                                    let (q0, q1) = doc.para_bounds(p1 + 1);
                                    (q0 + col).min(q1)
                                };
                                ed.move_to(to, shift);
                                continue;
                            };
                            let c = l.caret(ed.cursor);
                            let x = *ed.h_pos.get_or_insert(c.center().x);
                            let y = if key == Key::ArrowUp {
                                c.min.y - 2.0
                            } else {
                                c.max.y + 2.0
                            };
                            if y < 0.0 || y > l.size.y {
                                if !shift {
                                    hop = Some(key);
                                    break;
                                }
                                let to = if y < 0.0 { 0 } else { n };
                                ed.cursor = to;
                            } else {
                                let to = l.index_at(vec2(x, y));
                                let keep = ed.h_pos;
                                ed.move_to(to, shift);
                                ed.h_pos = keep;
                            }
                        }
                        Key::Home | Key::End => {
                            let to = if cmd {
                                if key == Key::Home { 0 } else { n }
                            } else if let Some(l) = layout {
                                let y = l.caret(ed.cursor).center().y;
                                l.index_at(vec2(if key == Key::Home { -1e6 } else { 1e6 }, y))
                            } else if key == Key::Home {
                                doc.para_bounds(ed.cursor).0
                            } else {
                                doc.para_bounds(ed.cursor).1
                            };
                            ed.move_to(to, shift);
                            ed.h_pos = None;
                        }
                        Key::Backspace => {
                            if a < b {
                                doc.replace(a, b, "", &TextStyle::default());
                                ed.move_to(a, false);
                            } else if a > 0 {
                                let from = if cmd { doc.word_step(a, -1) } else { a - 1 };
                                doc.replace(from, a, "", &TextStyle::default());
                                ed.move_to(from, false);
                            }
                        }
                        Key::Delete => {
                            if a < b {
                                doc.replace(a, b, "", &TextStyle::default());
                                ed.move_to(a, false);
                            } else if a < n {
                                let to = if cmd { doc.word_step(a, 1) } else { a + 1 };
                                doc.replace(a, to, "", &TextStyle::default());
                            }
                        }
                        Key::Enter if cmd => {
                            finish = true;
                            break;
                        }
                        Key::Enter if n == 0 => blank_enters += 1,
                        Key::Enter => {
                            let style = typing(ed, &doc);
                            doc.replace(a, b, "\n", &style);
                            ed.move_to(a + 1, false);
                            ed.pending = Some(style);
                        }
                        Key::Tab => {
                            let style = typing(ed, &doc);
                            doc.replace(a, b, "    ", &style);
                            ed.move_to(a + 4, false);
                        }
                        Key::Escape => {
                            finish = true;
                            break;
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        self.store_doc(id, doc);
        for c in commands {
            self.text_command(c);
        }
        let rest: Vec<Event> = events.collect();
        if !rest.is_empty() && (hop.is_some() || finish) {
            // keys typed after the hop (same frame) go to the next region
            ctx.input_mut(|i| {
                i.events.splice(0..0, rest);
            });
        }
        if let Some(key) = hop {
            self.hop_from(ctx, id, key);
            self.editor_keyboard(ctx);
            self.text_keyboard(ctx);
        }
        for _ in 0..blank_enters {
            self.push_blank_line(id);
        }
        if finish {
            self.stop_editing();
            self.prune_empty(None);
            if self.ws.regions.iter().any(|r| r.id == id) {
                self.selected = Some(id);
            }
        }
    }

    /// The text a formatting command applies to: the region being edited and
    /// its selection (empty: the caret), or a whole selected text region.
    fn text_target(&self) -> Option<(u64, usize, usize, bool)> {
        if let Some(ed) = &self.text_editor {
            let (a, b) = ed.selection();
            return Some((ed.region, a, b, true));
        }
        let id = self.selected?;
        match self.ws.regions.iter().find(|r| r.id == id).map(|r| &r.kind) {
            Some(RegionKind::Text { text, .. }) => Some((id, 0, text.chars().count(), false)),
            _ => None,
        }
    }

    /// What the ribbon shows: the style at the caret (or of the selection's
    /// first character) and the paragraph's alignment and spacing.
    pub(crate) fn text_state(&self) -> Option<TextState> {
        let (id, a, b, _) = self.text_target()?;
        let doc = self.text_doc(id)?;
        let style = match self.text_editor.as_ref().and_then(|e| e.pending.clone()) {
            Some(p) => p,
            None if a < b => doc.styles[a].clone(),
            None => doc
                .style_at(a)
                .unwrap_or_else(|| self.ws.text_default.style()),
        };
        Some(TextState {
            style,
            paragraph: doc.paras.get(doc.para_of(a)).copied().unwrap_or_default(),
        })
    }

    /// Fonts of this worksheet's text, most recently picked first (at most 3).
    pub(crate) fn document_fonts(&self) -> Vec<String> {
        let mut used: Vec<String> = Vec::new();
        let mut add = |f: &str| {
            if !used.iter().any(|u| u == f) {
                used.push(f.to_string());
            }
        };
        for r in &self.ws.regions {
            if let RegionKind::Text { format, .. } = &r.kind {
                add(fonts::TEXT_DEFAULT);
                for run in &format.runs {
                    if let Some(f) = &run.style.font {
                        add(f);
                    }
                }
            }
        }
        for r in &self.ws.regions {
            if let RegionKind::Plot(p) = &r.kind {
                for f in [&p.title_font.font, &p.number_font.font]
                    .into_iter()
                    .flatten()
                {
                    add(f);
                }
            }
        }
        add(&self.ws.text_default.font);
        let mut out: Vec<String> = self
            .recent_fonts
            .iter()
            .filter(|f| used.contains(f))
            .cloned()
            .collect();
        for f in used {
            if !out.contains(&f) {
                out.push(f);
            }
        }
        out.truncate(3);
        out
    }

    /// Apply a formatting command (ribbon or shortcut).
    pub(crate) fn text_command(&mut self, cmd: TextCommand) {
        let Some((id, a, b, editing)) = self.text_target() else {
            self.status = "Select a text region (or text in it) to format it".into();
            return;
        };
        let Some(mut doc) = self.text_doc(id) else {
            return;
        };
        if !editing {
            self.push_undo(self.ws.clone());
        }
        // font, size, alignment and spacing chosen become what new text starts with
        let d = &mut self.ws.text_default;
        match &cmd {
            TextCommand::Font(f) => {
                let name = f.clone().unwrap_or_else(|| fonts::TEXT_DEFAULT.to_string());
                self.recent_fonts.retain(|n| *n != name);
                self.recent_fonts.insert(0, name.clone());
                d.font = name;
            }
            TextCommand::Size(s) => d.size = *s,
            TextCommand::Align(a) => d.align = *a,
            TextCommand::Spacing(s) => d.spacing = *s,
            _ => {}
        }
        self.dirty = true;
        // paragraph commands: every paragraph the selection touches
        if let TextCommand::Align(_) | TextCommand::Spacing(_) = cmd {
            for k in doc.paras_in(a, b) {
                if let Some(p) = doc.paras.get_mut(k) {
                    match cmd {
                        TextCommand::Align(al) => p.align = al,
                        TextCommand::Spacing(s) => p.spacing = s,
                        _ => {}
                    }
                }
            }
            self.store_doc(id, doc);
            return;
        }
        let change = |s: &mut TextStyle, on: bool| match &cmd {
            TextCommand::Bold => s.bold = on,
            TextCommand::Italic => s.italic = on,
            TextCommand::Underline => s.underline = on,
            TextCommand::Super => s.script = if on { Script::Super } else { Script::Normal },
            TextCommand::Sub => s.script = if on { Script::Sub } else { Script::Normal },
            TextCommand::Font(f) => s.font = f.clone().filter(|f| f != fonts::TEXT_DEFAULT),
            TextCommand::Size(sz) => s.size = Some(*sz).filter(|sz| *sz != TEXT_SIZE),
            _ => {}
        };
        let has = |s: &TextStyle| match &cmd {
            TextCommand::Bold => s.bold,
            TextCommand::Italic => s.italic,
            TextCommand::Underline => s.underline,
            TextCommand::Super => s.script == Script::Super,
            TextCommand::Sub => s.script == Script::Sub,
            _ => false,
        };
        if a == b {
            // nothing selected: the style of what is typed next
            if let Some(ed) = self.text_editor.as_mut() {
                let mut s = ed
                    .pending
                    .clone()
                    .or_else(|| doc.style_at(a))
                    .unwrap_or_else(|| self.ws.text_default.style());
                let on = !has(&s);
                change(&mut s, on);
                ed.pending = Some(s);
            }
            return;
        }
        let on = !doc.styles[a..b].iter().filter(|_| true).all(has);
        for s in &mut doc.styles[a..b] {
            change(s, on);
        }
        self.store_doc(id, doc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_box_keeps_its_other_edge() {
        let far = f32::INFINITY;
        // right edge: up to the margin, never narrower than the least width
        assert_eq!(dragged_box(250.4, 50.0, false, far), (50.0, 192.0));
        assert_eq!(dragged_box(900.0, 50.0, false, 640.0), (50.0, 582.0));
        assert_eq!(dragged_box(-20.0, 50.0, false, far), (50.0, MIN_WIDTH));
        // left edge: on the grid and on the page, the right edge stays
        for to in [-30.0, 43.0, 118.0, 600.0] {
            let (x, w) = dragged_box(to, 400.0, true, far);
            assert!(x >= 0.0 && x % GRID == 0.0 && w >= MIN_WIDTH);
            assert_eq!(x + w + 2.0 * PAD, 400.0);
        }
    }

    /// Small text is `up` above the baseline beside it at any line spacing, and
    /// does not make the row taller.
    #[test]
    fn scripts_are_off_the_baseline() {
        let (font, small) = ((16.0, 20.0), (10.5, 13.0));
        // as egui places a glyph: from the top of the row to its baseline
        let place = |(ascent, height): (f32, f32), line: f32, align: Align, row: f32| {
            ascent + align.to_factor() * (row - line) + 0.5 * (line - height)
        };
        for spacing in [1.0, 1.15, 1.5, 2.0] {
            let line = font.1 * spacing;
            for row in [line, line + 3.0, line + 30.0] {
                for up in [SUPER_UP * 16.0, -SUB_DOWN * 16.0] {
                    let (h, align) = script_line(font, small, line, up, row);
                    let beside = place(font, line, Align::BOTTOM, row);
                    let y = place(small, h, align, row);
                    assert!((beside - y - up).abs() < 1e-3, "{spacing} {row} {up}: {y}");
                    assert!(h <= row, "{spacing} {row} {up}: {h}");
                }
            }
        }
    }
}
