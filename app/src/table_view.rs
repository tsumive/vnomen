//! Table regions on the page. Click a cell to type in it: text, or a formula
//! beginning with `=`. Tab, Enter and the arrows go from cell to cell; each
//! cell is one undo step. Drag a column's edge to resize it, drag elsewhere
//! to move the table; rows and columns are added from the right-click menu.
//! Rows copied in Excel paste into the cells, or as a new table on the page.

use crate::VnomenApp;
use crate::canvas::{GRID, TEXT_FONT, snap};
use crate::math_render::{BASE_SIZE, MathBox, MathLayout, ResultView};
use crate::{icons, menu};
use eframe::egui::{
    self, Color32, CursorIcon, FontId, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind,
    TextEdit, Ui, pos2, vec2,
};
use engine::richtext::TextStyle;
use engine::table::{CellAlign, CellView, MIN_COLUMN, ROW_HEIGHT, TableSpec, from_tsv};
use engine::{RegionKind, RegionResult};
use std::sync::Arc;

const PAD_X: f32 = 6.0;
const PAD_Y: f32 = 3.0;

/// The cell being typed in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct CellAt {
    pub region: u64,
    pub row: usize,
    pub col: usize,
}

/// What the table views keep between frames.
#[derive(Default)]
pub(crate) struct TableState {
    pub cell: Option<CellAt>,
    /// Put the keyboard in the cell (it was just entered).
    focus: bool,
    /// The cell the right-click menu was opened on.
    menu: (usize, usize),
    /// A table changed by the user, for the next few frames: what is below
    /// moves when it grows or shrinks.
    touched: Option<(u64, u8)>,
}

impl TableState {
    pub fn is_touched(&self, id: u64) -> bool {
        self.touched.is_some_and(|t| t.0 == id)
    }

    /// Called once a frame, after the page is laid out.
    pub fn end_frame(&mut self) {
        self.touched = self
            .touched
            .and_then(|(id, n)| Some((id, n.checked_sub(1)?)));
    }

    /// No cell is typed in any more. Its answer, which now shows, can be
    /// taller than the formula was.
    pub fn leave(&mut self) {
        if let Some(c) = self.cell.take() {
            self.touch(c.region);
        }
    }

    fn touch(&mut self, id: u64) {
        self.touched = Some((id, 3));
    }
}

/// A command of the right-click menu, which is also on the Table tab.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TableChange {
    RowAbove,
    RowBelow,
    ColumnLeft,
    ColumnRight,
    DeleteRow,
    DeleteColumn,
    HeadingRows(usize),
    /// Of the texts in the column.
    Align(CellAlign),
    Borders(bool),
}

impl TableChange {
    /// At cell (`row`, `col`).
    fn apply(self, t: &mut TableSpec, row: usize, col: usize) {
        match self {
            Self::RowAbove => t.insert_row(row),
            Self::RowBelow => t.insert_row(row + 1),
            Self::ColumnLeft => t.insert_column(col),
            Self::ColumnRight => t.insert_column(col + 1),
            Self::DeleteRow => t.remove_row(row),
            Self::DeleteColumn => t.remove_column(col),
            Self::HeadingRows(n) => t.header_rows = n,
            Self::Align(a) => t.columns[col].align = a,
            Self::Borders(on) => t.borders = on,
        }
    }
}

/// The content of a cell, laid out.
enum Content {
    Text(Arc<egui::Galley>, Color32),
    Math(MathBox),
}

impl Content {
    fn size(&self) -> egui::Vec2 {
        match self {
            Content::Text(g, _) => g.size(),
            Content::Math(b) => b.size(),
        }
    }
}

/// Where the keyboard goes from a cell.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Go {
    Left,
    Right,
    Up,
    Down,
    /// Tab and Shift+Tab: along the row, then to the next one.
    Next,
    Back,
    Enter,
    Leave,
}

impl VnomenApp {
    fn table_mut(&mut self, id: u64) -> Option<&mut TableSpec> {
        match self.ws.region_mut(id).map(|r| &mut r.kind) {
            Some(RegionKind::Table(t)) => Some(t),
            _ => None,
        }
    }

    /// Change table `id` as one undo step.
    fn table_change(&mut self, id: u64, f: impl FnOnce(&mut TableSpec)) {
        self.edit_checkpoint();
        let before = self.ws.clone();
        let Some(t) = self.table_mut(id) else { return };
        f(t);
        let (rows, cols) = (t.rows(), t.cols());
        if before.regions == self.ws.regions {
            return;
        }
        if self.edit_snapshot.is_some() {
            self.edit_checkpoint();
        } else {
            self.push_undo(before);
        }
        if let Some(c) = self.tables.cell.as_mut().filter(|c| c.region == id) {
            c.row = c.row.min(rows - 1);
            c.col = c.col.min(cols - 1);
        }
        self.tables.touch(id);
        self.dirty = true;
    }

    /// Type in cell (`row`, `col`) of table `id`.
    pub(crate) fn start_table_edit(&mut self, id: u64, row: usize, col: usize) {
        if self.editing == Some(id) && self.edit_snapshot.is_some() {
            // from another cell of this table: what was typed there is one undo step
            self.edit_checkpoint();
            self.tables.leave();
        } else {
            self.group.clear();
            self.stop_editing();
            self.prune_empty(Some(id));
            self.edit_snapshot = Some(self.ws.clone());
        }
        self.editing = Some(id);
        self.selected = Some(id);
        self.tables.cell = Some(CellAt {
            region: id,
            row,
            col,
        });
        self.tables.focus = true;
    }

    /// Insert → Table.
    pub(crate) fn insert_table(&mut self) {
        self.stop_editing();
        self.prune_empty(None);
        let at = self.spot_below_selection();
        self.add_table(at, TableSpec::new(3, 3));
    }

    /// Rows copied from a spreadsheet as a new table, at `at` or under the selection.
    pub(crate) fn paste_table(&mut self, rows: Vec<Vec<String>>, at: Option<Pos2>) {
        self.stop_editing();
        self.prune_empty(None);
        let at = at.unwrap_or_else(|| self.spot_below_selection());
        let mut t = TableSpec::new(1, 1);
        if !t.paste(0, 0, &rows) {
            self.status = TOO_LARGE.into();
            return;
        }
        // columns as wide as their text, all inside the margins
        let page = self.ws.page.content_pt().0 - at.x;
        for (c, column) in t.columns.iter_mut().enumerate() {
            let longest = rows
                .iter()
                .filter_map(|r| r.get(c))
                .flat_map(|s| s.lines())
                .map(|l| l.chars().count())
                .max()
                .unwrap_or(0);
            column.width = snap(longest as f32 * 8.0 + 20.0).clamp(50.0, 260.0);
            // columns of numbers line up at the right
            let number = |s: &String| s.trim().replace(',', "").parse::<f64>().is_ok();
            let body = rows.iter().skip(1).filter_map(|r| r.get(c));
            let mut filled = body.filter(|s| !s.trim().is_empty()).peekable();
            if filled.peek().is_some() && filled.all(number) {
                column.align = CellAlign::Right;
            }
        }
        let wide = t.width();
        if wide > page {
            for column in &mut t.columns {
                column.width = (column.width * page / wide).max(MIN_COLUMN);
            }
        }
        let (r, c) = (t.rows(), t.cols());
        self.add_table(at, t);
        self.stop_editing();
        self.status = format!("Pasted a table of {r} × {c} cells");
    }

    fn add_table(&mut self, at: Pos2, table: TableSpec) {
        let size = vec2(table.width(), table.estimated_height(None) + GRID);
        let before = self.ws.clone();
        self.clear_spot(Rect::from_min_size(at, size));
        let id = self.ws.add_table(at.x, at.y, table);
        self.push_undo(before);
        self.start_table_edit(id, 0, 0);
        self.dirty = true;
    }

    /// Lay out cell (`row`, `col`), `width` wide on the screen.
    #[allow(clippy::too_many_arguments)]
    fn table_cell(
        &mut self,
        ui: &Ui,
        layout: &MathLayout,
        spec: &TableSpec,
        result: Option<&RegionResult>,
        (row, col): (usize, usize),
        width: f32,
        typing: bool,
    ) -> Content {
        let z = self.canvas_zoom;
        let color = ui.visuals().text_color();
        let bold = row < spec.header_rows && !typing;
        let style = TextStyle {
            bold,
            ..TextStyle::default()
        };
        let font = FontId::new(TEXT_FONT * z, self.text_face(ui.ctx(), &style));
        let text = |t: String, font: FontId, color: Color32| {
            Content::Text(ui.painter().layout(t, font, color, width), color)
        };
        if typing {
            return text(spec.cell(row, col).to_string(), font, color);
        }
        match spec.view(row, col, result) {
            CellView::Text(t) => text(t.to_string(), font, color),
            CellView::Error(_) if self.printing_leaves_errors_out() => {
                text(String::new(), font, color)
            }
            CellView::Error(e) => text(
                format!("⚠ {e}"),
                FontId::proportional(12.0 * z),
                ui.visuals().error_fg_color,
            ),
            CellView::Answer(a) => Content::Math(layout.answer(
                &ResultView {
                    symbolic: None,
                    display: a.display.as_deref().unwrap_or(""),
                    cells: a.cells.as_deref(),
                    unit: a.unit.as_deref(),
                    check: a.check,
                },
                BASE_SIZE * z,
            )),
        }
    }

    fn printing_leaves_errors_out(&self) -> bool {
        self.printing && self.print.settings.errors != crate::print::Flagged::Show
    }

    /// Draw table region `id` and handle its mouse and keyboard; returns its rect.
    pub(crate) fn table_region_ui(
        &mut self,
        ui: &mut Ui,
        id: u64,
        top_left: Pos2,
        spec: &TableSpec,
        result: Option<&RegionResult>,
        layout: &MathLayout,
    ) -> Rect {
        let z = self.canvas_zoom;
        let editing = self.editing == Some(id) && !self.printing;
        let cell = self
            .tables
            .cell
            .filter(|c| editing && c.region == id && c.row < spec.rows() && c.col < spec.cols());

        // ── lay out: column edges, then rows as tall as their tallest cell ──
        let mut xs = vec![top_left.x];
        for c in &spec.columns {
            xs.push(xs[xs.len() - 1] + c.width * z);
        }
        let mut ys = vec![top_left.y];
        let mut contents = Vec::new();
        for r in 0..spec.rows() {
            let mut tallest = (ROW_HEIGHT - 2.0 * PAD_Y) * z;
            for c in 0..spec.cols() {
                let width = (spec.columns[c].width - 2.0 * PAD_X) * z;
                let typing = cell.is_some_and(|e| (e.row, e.col) == (r, c));
                let content = self.table_cell(ui, layout, spec, result, (r, c), width, typing);
                tallest = tallest.max(content.size().y);
                contents.push(content);
            }
            ys.push(ys[r] + tallest + 2.0 * PAD_Y * z);
        }
        let outer = Rect::from_min_max(top_left, pos2(xs[spec.cols()], ys[spec.rows()]));
        let rect_of =
            |r: usize, c: usize| Rect::from_min_max(pos2(xs[c], ys[r]), pos2(xs[c + 1], ys[r + 1]));

        // ── draw ──
        let dark = ui.visuals().dark_mode;
        let color = ui.visuals().text_color();
        let weak = ui.visuals().weak_text_color();
        let painter = ui.painter().clone();
        let head = Rect::from_min_max(top_left, pos2(outer.max.x, ys[spec.header_rows]));
        if spec.header_rows > 0 {
            let fill = if dark { 48 } else { 241 };
            painter.rect_filled(head, 0, Color32::from_gray(fill));
        }
        let resp = ui.interact(outer, self.wid("vnomen-table", id), Sense::click_and_drag());
        let selected = self.is_selected(id);
        let active = !self.printing && (selected || editing || resp.hovered());
        if spec.borders || active {
            // without borders the grid only shows while the table is worked on
            let line = match (spec.borders, dark) {
                (true, false) => Color32::from_gray(150),
                (true, true) => Color32::from_gray(110),
                (false, _) => weak.gamma_multiply(0.35),
            };
            let stroke = Stroke::new((0.8 * z).max(0.6), line);
            for x in &xs {
                painter.line_segment([pos2(*x, outer.min.y), pos2(*x, outer.max.y)], stroke);
            }
            for y in &ys {
                painter.line_segment([pos2(outer.min.x, *y), pos2(outer.max.x, *y)], stroke);
            }
        }
        let mut contents = contents.into_iter();
        for r in 0..spec.rows() {
            for (c, column) in spec.columns.iter().enumerate() {
                let Some(content) = contents.next() else {
                    continue;
                };
                if cell.is_some_and(|e| (e.row, e.col) == (r, c)) {
                    continue; // the text field shows it
                }
                let area = rect_of(r, c).shrink2(vec2(PAD_X, PAD_Y) * z);
                let size = content.size();
                let free = (area.width() - size.x).max(0.0);
                let x = area.min.x
                    + match column.align {
                        CellAlign::Left => 0.0,
                        CellAlign::Center => free / 2.0,
                        CellAlign::Right => free,
                    };
                let at = pos2(x, area.center().y - size.y / 2.0);
                // a long number stays inside its cell
                let clipped = painter.with_clip_rect(rect_of(r, c).intersect(painter.clip_rect()));
                match content {
                    Content::Text(g, color) => {
                        clipped.galley(at, g, color);
                    }
                    Content::Math(b) => b.paint(&clipped, at + vec2(0.0, b.ascent), color),
                }
            }
        }
        if self.printing {
            return outer;
        }
        if selected || editing {
            painter.rect_stroke(
                outer.expand(1.0),
                2,
                Stroke::new(1.3, crate::palette::accent()),
                StrokeKind::Outside,
            );
        }

        // ── mouse: cells, column edges, moving ──
        let cell_at = |p: Pos2| {
            let find = |edges: &[f32], v: f32| {
                let k = edges.iter().skip(1).take_while(|e| **e <= v).count();
                k.min(edges.len() - 2)
            };
            (find(&ys, p.y), find(&xs, p.x))
        };
        if resp.secondary_clicked()
            && let Some(p) = resp.interact_pointer_pos()
        {
            self.tables.menu = cell_at(p);
        }
        if !self.printing {
            self.region_menu(&resp, id, |app, ui| app.table_menu(ui, id, spec));
        }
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
        } else if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }
        if resp.drag_stopped() {
            let alt = ui.input(|i| i.modifiers.alt);
            self.end_move(alt);
        }
        if self.editing != Some(id) && self.shift_click(&resp, id) {
            // added to the selection, not opened for typing
        } else if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos()
        {
            let (r, c) = cell_at(p);
            self.start_table_edit(id, r, c);
        }
        for c in 0..spec.cols() {
            let edge = Rect::from_min_max(
                pos2(xs[c + 1] - 3.0, outer.min.y),
                pos2(xs[c + 1] + 3.0, outer.max.y),
            );
            let hresp = ui.interact(
                edge,
                self.wid("vnomen-table-column", id).with(c),
                Sense::drag(),
            );
            if hresp.hovered() || hresp.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeColumn);
            }
            if hresp.drag_started() {
                self.drag_snapshot = Some(self.ws.clone());
            }
            if hresp.dragged()
                && let Some(p) = hresp.interact_pointer_pos()
            {
                let width = ((p.x - xs[c]) / z).max(MIN_COLUMN);
                if let Some(t) = self.table_mut(id) {
                    t.columns[c].width = width;
                }
                self.tables.touch(id);
            }
            if hresp.drag_stopped() {
                self.tables.touch(id);
                self.finish_drag();
            }
        }

        // ── the cell being typed in ──
        if let Some(c) = cell {
            let area = rect_of(c.row, c.col);
            self.cell_editor(ui, c, area, spec);
        }
        outer
    }

    fn cell_editor(&mut self, ui: &mut Ui, at: CellAt, area: Rect, spec: &TableSpec) {
        let z = self.canvas_zoom;
        let field = Id::unique(("vnomen-table-cell", at.region, at.row, at.col));
        let mut text = spec.cell(at.row, at.col).to_string();
        let go = cell_keys(ui.ctx(), field, &text);
        self.cell_paste(ui.ctx(), at);
        // a paste may just have changed this cell
        if let Some(t) = self.table_mut(at.region) {
            text = t.cell(at.row, at.col).to_string();
        }
        let before = text.clone();
        ui.painter().rect(
            area,
            0,
            ui.visuals().extreme_bg_color,
            Stroke::new(1.6, crate::palette::accent()),
            StrokeKind::Inside,
        );
        let font = FontId::new(
            TEXT_FONT * z,
            self.text_face(ui.ctx(), &TextStyle::default()),
        );
        let inner = area.shrink2(vec2(PAD_X, PAD_Y) * z);
        // several lines (from Excel) stay as they are; Enter goes to the next cell
        let edit = TextEdit::multiline(&mut text)
            .id(field)
            .font(font)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .desired_rows(1)
            .desired_width(inner.width())
            .lock_focus(true);
        let resp = ui.put(inner, edit);
        if std::mem::take(&mut self.tables.focus) {
            resp.request_focus();
        }
        if text != before {
            if let Some(t) = self.table_mut(at.region) {
                t.set(at.row, at.col, text);
            }
            self.tables.touch(at.region);
            self.dirty = true;
        }
        if let Some(go) = go {
            self.leave_cell(at, go);
        }
    }

    /// Rows copied in a spreadsheet, pasted from the cell being typed in on.
    fn cell_paste(&mut self, ctx: &egui::Context, at: CellAt) {
        let mut rows = None;
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                egui::Event::Paste(t) => {
                    rows = from_tsv(t).or_else(|| {
                        // one column: a line for each cell
                        let t = t.trim_end_matches(['\r', '\n']);
                        t.contains('\n')
                            .then(|| t.lines().map(|l| vec![l.to_string()]).collect())
                    });
                    rows.is_none()
                }
                _ => true,
            });
        });
        let Some(rows) = rows else { return };
        let mut fits = true;
        self.table_change(at.region, |t| fits = t.paste(at.row, at.col, &rows));
        if !fits {
            self.status = TOO_LARGE.into();
        }
    }

    fn leave_cell(&mut self, at: CellAt, go: Go) {
        let Some(t) = self.table_mut(at.region) else {
            return;
        };
        let (rows, cols) = (t.rows(), t.cols());
        let (r, c) = (at.row, at.col);
        let to = match go {
            Go::Left if c > 0 => Some((r, c - 1)),
            Go::Right if c + 1 < cols => Some((r, c + 1)),
            Go::Up if r > 0 => Some((r - 1, c)),
            Go::Down | Go::Enter if r + 1 < rows => Some((r + 1, c)),
            Go::Next if c + 1 < cols => Some((r, c + 1)),
            Go::Next => {
                // Tab after the last cell: a new row, as in Word
                if r + 1 == rows {
                    self.table_change(at.region, |t| t.insert_row(rows));
                }
                Some((r + 1, 0))
            }
            Go::Back if c > 0 => Some((r, c - 1)),
            Go::Back if r > 0 => Some((r - 1, cols - 1)),
            Go::Enter | Go::Leave => {
                self.stop_editing();
                return;
            }
            _ => None,
        };
        if let Some((r, c)) = to {
            self.start_table_edit(at.region, r, c);
        }
    }

    /// The selected table, for the ribbon.
    pub(crate) fn table_context(&self) -> Option<crate::ribbon::TableContext> {
        let id = self.selected?;
        let region = self.ws.regions.iter().find(|r| r.id == id)?;
        let RegionKind::Table(t) = &region.kind else {
            return None;
        };
        let cell = self.tables.cell.filter(|c| c.region == id);
        let column = cell.and_then(|c| t.columns.get(c.col));
        Some(crate::ribbon::TableContext {
            in_cell: cell.is_some(),
            rows: t.rows(),
            cols: t.cols(),
            header_rows: t.header_rows,
            borders: t.borders,
            align: column.map(|c| c.align).unwrap_or_default(),
        })
    }

    /// A command of the Table tab: at the cell being typed in. Without one, new
    /// rows and columns go to the outside of the table.
    pub(crate) fn table_command(&mut self, change: TableChange) {
        let Some(id) = self.selected else { return };
        let Some((rows, cols)) = self.table_mut(id).map(|t| (t.rows(), t.cols())) else {
            return;
        };
        let cell = self.tables.cell.filter(|c| c.region == id);
        let (row, col) = match (cell, change) {
            (Some(c), _) => (c.row, c.col),
            (None, TableChange::RowBelow | TableChange::ColumnRight) => (rows - 1, cols - 1),
            _ => (0, 0),
        };
        self.table_change(id, |t| change.apply(t, row, col));
        // the cell typed in goes with its row or column, and keeps the keyboard
        if let Some(c) = self.tables.cell.as_mut().filter(|c| c.region == id) {
            match change {
                TableChange::RowAbove => c.row += 1,
                TableChange::ColumnLeft => c.col += 1,
                _ => {}
            }
            self.tables.focus = true;
        }
    }

    /// Right-click menu of a table.
    fn table_menu(&mut self, ui: &mut Ui, id: u64, spec: &TableSpec) {
        let (row, col) = self.tables.menu;
        let (row, col) = (row.min(spec.rows() - 1), col.min(spec.cols() - 1));
        use TableChange as T;
        let mut change = None;
        menu::submenu(ui, icons::TABLE_INSERT, "Insert row or column", |ui| {
            if menu::item(ui, icons::ROW_ABOVE, "Row above", "").clicked() {
                change = Some(T::RowAbove);
            }
            if menu::item(ui, icons::ROW_BELOW, "Row below", "").clicked() {
                change = Some(T::RowBelow);
            }
            if menu::item(ui, icons::COLUMN_LEFT, "Column left", "").clicked() {
                change = Some(T::ColumnLeft);
            }
            if menu::item(ui, icons::COLUMN_RIGHT, "Column right", "").clicked() {
                change = Some(T::ColumnRight);
            }
        });
        menu::submenu(ui, icons::TABLE_DELETE, "Delete row or column", |ui| {
            if menu::item_if(ui, spec.rows() > 1, icons::ROW_DELETE, "Row", "").clicked() {
                change = Some(T::DeleteRow);
            }
            if menu::item_if(ui, spec.cols() > 1, icons::COLUMN_DELETE, "Column", "").clicked() {
                change = Some(T::DeleteColumn);
            }
        });
        menu::submenu(ui, icons::ALIGN_LEFT, "Text in this column", |ui| {
            for (a, name) in CellAlign::ALL.iter().zip(["Left", "Centre", "Right"]) {
                if menu::check(ui, spec.columns[col].align == *a, name).clicked() {
                    change = Some(T::Align(*a));
                }
            }
        });
        menu::submenu(ui, icons::HEADING_ROWS, "Heading rows", |ui| {
            for n in 0..=spec.rows().min(3) {
                let name = if n == 0 { "None".into() } else { n.to_string() };
                if menu::check(ui, spec.header_rows == n, &name).clicked() {
                    change = Some(T::HeadingRows(n));
                }
            }
        });
        if menu::check(ui, spec.borders, "Borders").clicked() {
            change = Some(T::Borders(!spec.borders));
        }
        if let Some(c) = change {
            self.table_change(id, |t| c.apply(t, row, col));
        }
        menu::separator(ui);
    }
}

const TOO_LARGE: &str = "That is too large for a table (at most 5000 cells)";

/// Take the keys that leave the cell away from its text field.
fn cell_keys(ctx: &egui::Context, field: Id, text: &str) -> Option<Go> {
    // left and right leave the cell only from the ends of its text
    let caret = egui::TextEdit::load_state(ctx, field)
        .and_then(|s| s.cursor.char_range())
        .filter(|r| r.is_empty())
        .map(|r| r.primary.index);
    let length = text.chars().count();
    ctx.input_mut(|i| {
        let mut key = |m: Modifiers, k: Key| i.consume_key(m, k);
        if key(Modifiers::SHIFT, Key::Tab) {
            Some(Go::Back)
        } else if key(Modifiers::NONE, Key::Tab) {
            Some(Go::Next)
        } else if key(Modifiers::NONE, Key::Enter) {
            Some(Go::Enter)
        } else if key(Modifiers::NONE, Key::Escape) {
            Some(Go::Leave)
        } else if key(Modifiers::NONE, Key::ArrowUp) {
            Some(Go::Up)
        } else if key(Modifiers::NONE, Key::ArrowDown) {
            Some(Go::Down)
        } else if caret.is_some_and(|c| c.0 == 0) && key(Modifiers::NONE, Key::ArrowLeft) {
            Some(Go::Left)
        } else if caret.is_some_and(|c| c.0 >= length) && key(Modifiers::NONE, Key::ArrowRight) {
            Some(Go::Right)
        } else {
            None
        }
    })
}
