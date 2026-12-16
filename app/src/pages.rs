//! Page view: the worksheet split into sheets of paper with margins, the Page
//! setup window, and keeping regions off the margins (a region crossing the
//! end of a sheet moves to the next one, a region past the right margin moves
//! to the left edge below its row; everything below makes room).

use eframe::egui::{self, Color32, Painter, Pos2, Rect, Stroke, Ui, pos2, vec2};
use engine::{Margins, PageSetup, Paper, RegionKind, page::PX_PER_MM};

use crate::VnomenApp;
use crate::canvas::{CONTENT_WIDTH, PAGE_MARGIN, PAGE_WIDTH};

/// Gap between sheets on screen (× zoom).
const SHEET_GAP: f32 = 16.0;
/// Space kept above a region moved below its row.
const ROW_GAP: f32 = 10.0;

/// The page's geometry in page points (× zoom on screen). Region coordinates
/// start at the top-left corner of the area inside the margins.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PageGeom {
    pub paged: bool,
    pub width: f32,
    pub margin_left: f32,
    pub margin_top: f32,
    pub content_w: f32,
    pub content_h: f32,
    /// Distance from one sheet to the next (the paper height); ∞ when not paged.
    pub pitch: f32,
}

impl PageGeom {
    pub fn of(setup: &PageSetup, paged: bool) -> Self {
        if !paged {
            return Self {
                paged,
                width: PAGE_WIDTH,
                margin_left: PAGE_MARGIN,
                margin_top: PAGE_MARGIN,
                content_w: CONTENT_WIDTH,
                content_h: f32::INFINITY,
                pitch: f32::INFINITY,
            };
        }
        let (w, h) = setup.paper_pt();
        let (cw, ch) = setup.content_pt();
        Self {
            paged,
            width: w,
            margin_left: setup.margins.left * PX_PER_MM,
            margin_top: setup.margins.top * PX_PER_MM,
            content_w: cw,
            content_h: ch,
            pitch: h,
        }
    }

    /// Number of sheets for content reaching down to `bottom` (one more, empty, to add to).
    pub fn sheets(&self, bottom: f32) -> usize {
        ((bottom.max(0.0) / self.pitch).floor() as usize + 1) + 1
    }

    /// Total height of the drawn page.
    pub fn height(&self, bottom: f32, min_height: f32) -> f32 {
        if self.paged {
            self.sheets(bottom) as f32 * self.pitch
        } else {
            min_height.max(bottom + 2.0 * PAGE_MARGIN + 300.0)
        }
    }

    /// The sheet holding content height `y`, and whether `y` lies in the margins between sheets.
    pub fn sheet_of(&self, y: f32) -> (usize, bool) {
        let k = (y.max(0.0) / self.pitch).floor();
        (k as usize, y - k * self.pitch > self.content_h)
    }
}

/// Fields of the Page setup window.
#[derive(Default)]
pub(crate) struct PageSetupWindow {
    pub open: bool,
}

impl VnomenApp {
    pub(crate) fn geom(&self) -> PageGeom {
        PageGeom::of(&self.ws.page, self.prefs.page_view)
    }

    /// Draw the sheets (page view) over the page rect: gaps between sheets,
    /// the margins as faint lines, and page numbers.
    pub(crate) fn paint_sheets(
        &self,
        painter: &Painter,
        page: Rect,
        page_fill: Color32,
        background: Color32,
        dark: bool,
    ) {
        let g = self.geom();
        if !g.paged {
            return;
        }
        let z = self.canvas_zoom;
        let n = (page.height() / (g.pitch * z)).round() as usize;
        let gap = SHEET_GAP * z;
        let guide = if dark {
            Color32::from_gray(70)
        } else {
            Color32::from_gray(205)
        };
        let number = if dark {
            Color32::from_gray(110)
        } else {
            Color32::from_gray(150)
        };
        let clip = painter.clip_rect();
        for k in 0..n {
            let top = page.min.y + k as f32 * g.pitch * z;
            let sheet =
                Rect::from_min_max(pos2(page.min.x, top), pos2(page.max.x, top + g.pitch * z));
            if !sheet.expand(gap).intersects(clip) {
                continue;
            }
            if k > 0 {
                // the gap between this sheet and the one above
                let band = Rect::from_min_max(
                    pos2(page.min.x - 2.0, top - gap / 2.0),
                    pos2(page.max.x + 2.0, top + gap / 2.0),
                );
                painter.rect_filled(band, 0, background);
                let shadow = Color32::from_black_alpha(if dark { 90 } else { 30 });
                painter.rect_filled(
                    Rect::from_min_max(
                        pos2(page.min.x, band.min.y),
                        pos2(page.max.x, band.min.y + 3.0),
                    ),
                    0,
                    shadow,
                );
            }
            let _ = page_fill;
            // margins
            let content = Rect::from_min_size(
                pos2(page.min.x + g.margin_left * z, top + g.margin_top * z),
                vec2(g.content_w * z, g.content_h * z),
            );
            let corner = 10.0 * z;
            for (p, dx, dy) in [
                (content.left_top(), -1.0, -1.0),
                (content.right_top(), 1.0, -1.0),
                (content.left_bottom(), -1.0, 1.0),
                (content.right_bottom(), 1.0, 1.0),
            ] {
                painter.line_segment([p, p + vec2(dx * corner, 0.0)], Stroke::new(1.0, guide));
                painter.line_segment([p, p + vec2(0.0, dy * corner)], Stroke::new(1.0, guide));
            }
            painter.text(
                pos2(
                    sheet.center().x,
                    sheet.max.y - (g.pitch - g.margin_top - g.content_h) * z / 2.0 - gap / 4.0,
                ),
                egui::Align2::CENTER_CENTER,
                format!("{}", k + 1),
                egui::FontId::proportional(11.0 * z),
                number,
            );
        }
    }

    /// Keep regions inside the margins (page view). Runs after the regions are
    /// laid out, with their rects in `region_rects`; not while dragging.
    pub(crate) fn fit_to_pages(&mut self) {
        let g = self.geom();
        if !g.paged || !self.moving.is_empty() || self.ws.sections.iter().any(|s| s.collapsed) {
            return;
        }
        let mut rects: Vec<(u64, Rect)> = self
            .ws
            .regions
            .iter()
            .filter_map(|r| self.region_rects.get(&r.id).map(|rect| (r.id, *rect)))
            .collect();
        let mut changed = false;
        for _ in 0..500 {
            rects.sort_by(|a, b| {
                a.1.min
                    .y
                    .total_cmp(&b.1.min.y)
                    .then(a.1.min.x.total_cmp(&b.1.min.x))
            });
            let Some(i) = rects.iter().position(|(id, r)| self.misplaced(*id, r, &g)) else {
                break;
            };
            let (id, r) = rects[i];
            changed = true;
            if r.max.x > g.content_w + 0.5 && r.min.x > 0.5 {
                // past the right margin: to the left edge, below its row
                let row_bottom = rects
                    .iter()
                    .filter(|(o, q)| {
                        *o != id && q.min.y < r.max.y && q.max.y > r.min.y && q.min.x < r.width()
                    })
                    .map(|(_, q)| q.max.y)
                    .fold(f32::NEG_INFINITY, f32::max);
                if row_bottom.is_finite() {
                    let to_y = row_bottom + ROW_GAP;
                    let room = r.height() + ROW_GAP;
                    self.shift_from(&mut rects, to_y - 0.5, room, id);
                    self.place(&mut rects, id, pos2(0.0, to_y));
                } else {
                    self.place(&mut rects, id, pos2(0.0, r.min.y));
                }
                continue;
            }
            if r.max.x > g.content_w + 0.5 {
                // already at the left edge and still too wide: text wraps instead
                self.wrap_text(id, g.content_w - 10.0);
                // too wide to fit and not text: leave it
                rects[i].1.max.x = rects[i].1.min.x + g.content_w;
                continue;
            }
            // crossing the end of a sheet or in the margins: to the next sheet, with
            // everything from its row down
            let (k, _) = g.sheet_of(r.min.y);
            let next = (k + 1) as f32 * g.pitch;
            let d = next - r.min.y;
            self.shift_from(&mut rects, r.min.y - 0.5, d, u64::MAX);
            self.page_gaps.push((next, d));
        }
        if changed {
            self.dirty = true;
            for (id, r) in rects {
                self.region_rects.insert(id, r);
            }
        }
    }

    fn misplaced(&self, _id: u64, r: &Rect, g: &PageGeom) -> bool {
        if r.max.x > g.content_w + 0.5
            && (r.min.x > 0.5 || r.width() <= g.content_w + 0.5 || self.is_wrappable(_id))
        {
            return true;
        }
        let (k, in_margin) = g.sheet_of(r.min.y);
        let end = k as f32 * g.pitch + g.content_h;
        in_margin || (r.max.y > end + 0.5 && r.height() <= g.content_h)
    }

    fn is_wrappable(&self, id: u64) -> bool {
        self.ws.regions.iter().any(|r| {
            r.id == id
                && matches!(&r.kind, RegionKind::Text { format, .. } if format.width.is_none())
        })
    }

    fn wrap_text(&mut self, id: u64, width: f32) {
        if let Some(r) = self.ws.region_mut(id)
            && let RegionKind::Text { format, .. } = &mut r.kind
            && format.width.is_none()
        {
            format.width = Some(width.max(40.0).floor());
        }
    }

    /// Move region `id` (and its rect) so its rect's corner is at `to`.
    fn place(&mut self, rects: &mut [(u64, Rect)], id: u64, to: Pos2) {
        if let Some(e) = rects.iter_mut().find(|e| e.0 == id) {
            let d = to - e.1.min;
            e.1 = e.1.translate(d);
            if let Some(r) = self.ws.region_mut(id) {
                r.x = (r.x + d.x).max(0.0);
                r.y += d.y;
            }
        }
    }

    /// Move every region starting at or below `y` (except `skip`) down by `d`,
    /// and the section lines below `y` with them.
    fn shift_from(&mut self, rects: &mut [(u64, Rect)], y: f32, d: f32, skip: u64) {
        for e in rects.iter_mut().filter(|e| e.0 != skip && e.1.min.y >= y) {
            e.1 = e.1.translate(vec2(0.0, d));
            if let Some(r) = self.ws.region_mut(e.0) {
                r.y += d;
            }
        }
        for s in self.ws.sections.iter_mut().filter(|s| s.y >= y) {
            s.y += d;
        }
    }

    /// Leaving page view: close the space that was opened to push rows onto
    /// the next sheet (where it is still blank), newest first.
    pub(crate) fn undo_page_gaps(&mut self) {
        let gaps = std::mem::take(&mut self.page_gaps);
        if gaps.is_empty() {
            return;
        }
        let before = self.ws.clone();
        let mut total = 0.0;
        for (at, d) in gaps.into_iter().rev() {
            if let Some((top, bottom)) = self.blank_gap(at - d / 2.0)
                && top <= at - d + 0.5
                && (bottom - at).abs() < 1.0
            {
                self.shift_up(at - d, at, d);
                total += d;
            }
        }
        if total > 0.0 {
            self.push_undo(before);
            self.status = format!("Endless page — removed the {total:.0} pt added at page ends");
        }
    }

    /// The Page setup window (View → Page setup).
    pub(crate) fn page_setup_window(&mut self, ctx: &egui::Context) {
        if !self.page_setup.open {
            return;
        }
        let mut open = true;
        let before = self.ws.page;
        let mut setup = self.ws.page;
        egui::Window::new("Page setup")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                page_setup_ui(ui, &mut setup);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Reset to A4").clicked() {
                        setup = PageSetup::default();
                    }
                    if !self.prefs.page_view && ui.button("Show page view").clicked() {
                        self.prefs.page_view = true;
                        self.prefs.save();
                    }
                });
            });
        if setup != before {
            self.push_undo(self.ws.clone());
            self.ws.page = setup;
            self.dirty = true;
        }
        self.page_setup.open = open;
    }
}

/// Paper, orientation and margins (also used by the Print dialog).
pub(crate) fn page_setup_ui(ui: &mut Ui, setup: &mut PageSetup) {
    egui::Grid::new("vnomen-page-setup")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.label("Paper");
            egui::ComboBox::from_id_salt("vnomen-paper")
                .selected_text(setup.paper.name())
                .width(230.0)
                .show_ui(ui, |ui| {
                    for p in Paper::ALL {
                        ui.selectable_value(&mut setup.paper, p, p.name());
                    }
                });
            ui.end_row();
            ui.label("Orientation");
            ui.horizontal(|ui| {
                ui.radio_value(&mut setup.landscape, false, "Portrait");
                ui.radio_value(&mut setup.landscape, true, "Landscape");
            });
            ui.end_row();
            ui.label("Margins (mm)");
            let m: &mut Margins = &mut setup.margins;
            egui::Grid::new("vnomen-margins")
                .num_columns(4)
                .spacing([6.0, 4.0])
                .show(ui, |ui| {
                    let field = |ui: &mut Ui, label: &str, v: &mut f32| {
                        ui.label(label);
                        let mut mm = (*v * 10.0).round() / 10.0;
                        if ui
                            .add(
                                egui::DragValue::new(&mut mm)
                                    .range(0.0..=80.0)
                                    .speed(0.5)
                                    .max_decimals(1),
                            )
                            .changed()
                        {
                            *v = mm;
                        }
                    };
                    field(ui, "Top", &mut m.top);
                    field(ui, "Bottom", &mut m.bottom);
                    ui.end_row();
                    field(ui, "Left", &mut m.left);
                    field(ui, "Right", &mut m.right);
                    ui.end_row();
                });
            ui.end_row();
            ui.label("");
            ui.horizontal(|ui| {
                for (name, mm) in [("Narrow", 12.7), ("Normal", 25.4), ("Wide", 38.1)] {
                    if ui
                        .small_button(name)
                        .on_hover_text(format!("{mm} mm all round"))
                        .clicked()
                    {
                        *m = Margins {
                            top: mm,
                            bottom: mm,
                            left: mm,
                            right: mm,
                        };
                    }
                }
                if ui
                    .small_button("Default")
                    .on_hover_text("10.6 mm (40 pt), as the endless page")
                    .clicked()
                {
                    *m = Margins::default();
                }
            });
            ui.end_row();
        });
    let (w, h) = setup.paper_pt();
    let (cw, ch) = setup.content_pt();
    ui.weak(format!(
        "Sheet {:.0} × {:.0} mm, writing area {:.0} × {:.0} mm",
        w / PX_PER_MM,
        h / PX_PER_MM,
        cw / PX_PER_MM,
        ch / PX_PER_MM
    ));
}
