//! Regions to the right of the page. With page view off the page grows to the
//! right to hold them, so everything that works on the page works there too;
//! they can be selected all at once and moved back onto the page. A drag near
//! the edge of the window scrolls the view.

use eframe::egui::{self, Rect, Vec2, pos2, vec2};

use crate::VnomenApp;
use crate::canvas::{CONTENT_WIDTH, GRID, PAGE_MARGIN, PAGE_WIDTH};
use crate::dialogs::count;
use crate::sections::SectionView;

/// Room to the right of the last region on a page that has grown.
const ROOM: f32 = 240.0;
/// Up to here a region is on the page: past it, it is cut off by the page's edge.
const PAGE_EDGE: f32 = PAGE_WIDTH - PAGE_MARGIN;
/// A drag this near to the edge of the view scrolls it (screen points).
const EDGE: f32 = 28.0;
/// Fastest scrolling by a drag, in screen points a second.
const EDGE_SPEED: f32 = 1100.0;
/// Grey kept beside a page as wide as the window.
pub(crate) const PAGE_SIDE: f32 = 16.0;

/// Width of the page when its rightmost region ends at `right`.
pub(crate) fn page_width(right: f32) -> f32 {
    if right > PAGE_EDGE {
        right + PAGE_MARGIN + ROOM
    } else {
        PAGE_WIDTH
    }
}

/// Grey to the left of the page, and the width of all there is to scroll. A
/// page that grew keeps its left edge where it was. On screen.
pub(crate) fn across(view: f32, normal: f32, page: f32) -> (f32, f32) {
    let side = ((view - normal) / 2.0).max(PAGE_SIDE);
    (side, (side + page + PAGE_SIDE).max(view))
}

/// Where the regions `moving` go when they are brought back onto the page: all
/// by the same distance to the left. A row of them that would lie on other
/// regions goes below that row, and what follows makes room, so that the order
/// from top to bottom (the order of calculation) stays. `items` are the boxes
/// of all regions; returns the new corners of the ones that move.
fn back_on_page(items: &[(u64, Rect)], moving: &[u64]) -> Vec<(u64, egui::Pos2)> {
    let mut boxes: Vec<(u64, Rect)> = items.to_vec();
    let of = |boxes: &[(u64, Rect)], id: u64| boxes.iter().find(|b| b.0 == id).map(|b| b.1);
    let block: Vec<(u64, Rect)> = boxes
        .iter()
        .filter(|b| moving.contains(&b.0))
        .copied()
        .collect();
    let left = block.iter().map(|b| b.1.min.x).fold(f32::MAX, f32::min);
    let right = block.iter().map(|b| b.1.max.x).fold(0.0, f32::max);
    // no further than needed; a block wider than the page starts at its left edge
    let need = ((right - CONTENT_WIDTH) / GRID).ceil() * GRID;
    let dx = need.clamp(0.0, left.max(0.0));
    for b in boxes.iter_mut().filter(|b| moving.contains(&b.0)) {
        b.1 = b.1.translate(vec2(-dx, 0.0));
    }
    // rows of the block: regions that overlap in height
    let mut sorted = block;
    sorted.sort_by(|a, b| a.1.min.y.total_cmp(&b.1.min.y));
    let mut rows: Vec<(f32, Vec<u64>)> = Vec::new();
    for (id, r) in sorted {
        match rows.last_mut() {
            Some((bottom, ids)) if r.min.y < *bottom => {
                *bottom = bottom.max(r.max.y);
                ids.push(id);
            }
            _ => rows.push((r.max.y, vec![id])),
        }
    }
    // from the last to the first: a row already placed moves with what is below
    for (_, ids) in rows.iter().rev() {
        let row: Vec<Rect> = ids.iter().filter_map(|id| of(&boxes, *id)).collect();
        let on_others = boxes
            .iter()
            .filter(|b| !ids.contains(&b.0))
            .any(|b| row.iter().any(|r| r.shrink(1.0).intersects(b.1)));
        if !on_others {
            continue;
        }
        let top = row.iter().map(|r| r.min.y).fold(f32::MAX, f32::min);
        let height = row.iter().map(|r| r.max.y).fold(0.0, f32::max) - top;
        // the bottom of everything it stands beside
        let mut bottom = top + height;
        while let Some(b) = boxes.iter().find(|b| {
            !ids.contains(&b.0) && b.1.min.y < bottom - 1.0 && b.1.max.y > top && b.1.max.y > bottom
        }) {
            bottom = b.1.max.y;
        }
        let beside = boxes
            .iter()
            .filter(|b| !ids.contains(&b.0) && b.1.min.y < bottom - 1.0 && b.1.max.y > top)
            .map(|b| b.1.max.y)
            .fold(top, f32::max);
        let to = (beside / GRID).ceil() * GRID + GRID;
        let room = (height / GRID).ceil() * GRID + GRID;
        for b in boxes.iter_mut() {
            if ids.contains(&b.0) {
                b.1 = b.1.translate(vec2(0.0, to - top));
            } else if b.1.min.y >= beside - 1.0 {
                b.1 = b.1.translate(vec2(0.0, room));
            }
        }
    }
    boxes
        .into_iter()
        .filter(|(id, r)| of(items, *id).is_some_and(|was| was.min != r.min))
        .map(|(id, r)| (id, r.min))
        .collect()
}

impl VnomenApp {
    /// Right end of region `id` as shown, without the message under it.
    fn right_end(&self, id: u64, r: &Rect) -> f32 {
        self.bare_sizes
            .get(&id)
            .map_or(r.max.x, |size| r.min.x + size.x)
    }

    /// Follow the rightmost region. The page does not shrink during a drag.
    pub(crate) fn grow_page(&mut self, mouse_down: bool) {
        let right = self
            .region_rects
            .iter()
            .map(|(id, r)| self.right_end(*id, r))
            .fold(0.0, f32::max);
        self.page_right = if mouse_down {
            self.page_right.max(right)
        } else {
            right
        };
    }

    /// The regions shown that reach past the right edge of the normal page.
    pub(crate) fn beyond_page(&self) -> Vec<u64> {
        if self.prefs.page_view {
            return Vec::new();
        }
        let mut ids: Vec<u64> = self
            .region_rects
            .iter()
            .filter(|(id, r)| self.right_end(**id, r) > PAGE_EDGE)
            .map(|(id, _)| *id)
            .collect();
        ids.sort_unstable();
        ids
    }

    pub(crate) fn select_regions(&mut self, mut ids: Vec<u64>) {
        self.stop_editing();
        self.prune_empty(None);
        ids.retain(|id| self.ws.regions.iter().any(|r| r.id == *id));
        self.status = format!("Selected {}", count(ids.len(), "region"));
        (self.selected, self.group) = match ids[..] {
            [one] => (Some(one), Vec::new()),
            _ => (None, ids),
        };
    }

    /// Ctrl+A: every region, but not what is folded away.
    pub(crate) fn select_all_regions(&mut self) {
        let view = SectionView::new(&self.ws);
        let shown = self
            .ws
            .regions
            .iter()
            .filter(|r| view.display_y(r.y).is_some());
        self.select_regions(shown.map(|r| r.id).collect());
    }

    /// Status bar "N regions right of the page": select them and go there.
    pub(crate) fn select_beyond(&mut self) {
        let ids = self.beyond_page();
        let first = self
            .ws
            .regions
            .iter()
            .filter(|r| ids.contains(&r.id))
            .min_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)))
            .map(|r| (r.id, r.y));
        if let Some((id, y)) = first {
            self.show_region(id, y);
            self.flash = None;
        }
        self.select_regions(ids);
        self.status += " — drag them, or right-click: Move onto the page";
    }

    /// Right-click → Move onto the page: the selection comes back.
    pub(crate) fn move_onto_page(&mut self) {
        let ids = self.selection();
        self.stop_editing();
        let boxes: Vec<(u64, Rect)> = self
            .ws
            .regions
            .iter()
            .map(|r| {
                let size = self
                    .region_rects
                    .get(&r.id)
                    .map_or(vec2(60.0, 30.0), Rect::size);
                (r.id, Rect::from_min_size(pos2(r.x, r.y), size))
            })
            .collect();
        let places = back_on_page(&boxes, &ids);
        if places.is_empty() {
            return;
        }
        let before = self.ws.clone();
        for (id, to) in &places {
            if let Some(r) = self.ws.region_mut(*id) {
                (r.x, r.y) = (to.x.max(0.0), to.y);
            }
        }
        // a section line stays above the first region that was below it
        for (i, s) in self.ws.sections.iter_mut().enumerate().skip(1) {
            let first = before
                .regions
                .iter()
                .filter(|r| before.section_at(r.y) == Some(i))
                .min_by(|a, b| a.y.total_cmp(&b.y));
            if let Some(was) = first
                && let Some(now) = self.ws.regions.iter().find(|r| r.id == was.id)
            {
                s.y += now.y - was.y;
            }
        }
        self.push_undo(before);
        self.dirty = true;
        self.scroll_to_x = Some(0.0);
        self.status = format!("Moved {} onto the page", count(ids.len(), "region"));
    }

    /// How far a selection box or dragged regions near the edge of the view
    /// scroll it this frame (screen points).
    pub(crate) fn edge_scroll(&self, ctx: &egui::Context) -> Vec2 {
        if (self.box_start.is_none() && self.moving.is_empty()) || !self.viewport.is_positive() {
            return Vec2::ZERO;
        }
        let (pos, dt) = ctx.input(|i| {
            let down = i.pointer.primary_down();
            (i.pointer.latest_pos().filter(|_| down), i.stable_dt)
        });
        let Some(p) = pos else { return Vec2::ZERO };
        let v = self.viewport;
        // the nearer to the edge (or past it), the faster
        let pull = |x: f32, lo: f32, hi: f32| {
            let past = (x - (hi - EDGE)).max(0.0) - ((lo + EDGE) - x).max(0.0);
            (past / EDGE).clamp(-1.0, 1.0)
        };
        let pull = vec2(pull(p.x, v.min.x, v.max.x), pull(p.y, v.min.y, v.max.y));
        pull * EDGE_SPEED * dt.min(0.05)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: u64, x: f32, y: f32, w: f32, h: f32) -> (u64, Rect) {
        (id, Rect::from_min_size(pos2(x, y), vec2(w, h)))
    }

    fn after(items: &[(u64, Rect)], moving: &[u64]) -> Vec<(u64, Rect)> {
        let places = back_on_page(items, moving);
        items
            .iter()
            .map(|(id, r)| {
                let at = places.iter().find(|p| p.0 == *id).map_or(r.min, |p| p.1);
                (*id, Rect::from_min_size(at, r.size()))
            })
            .collect()
    }

    fn overlapping(items: &[(u64, Rect)]) -> bool {
        items.iter().enumerate().any(|(i, a)| {
            items[i + 1..]
                .iter()
                .any(|b| a.1.shrink(1.0).intersects(b.1.shrink(1.0)))
        })
    }

    #[test]
    fn the_page_grows_without_moving_its_left_edge() {
        assert_eq!(page_width(300.0), PAGE_WIDTH);
        assert_eq!(page_width(1500.0), 1500.0 + PAGE_MARGIN + ROOM);
        // room on both sides: the page stays in the middle, all fits the view
        let (side, all) = across(1200.0, PAGE_WIDTH, PAGE_WIDTH);
        assert_eq!((side, all), ((1200.0 - PAGE_WIDTH) / 2.0, 1200.0));
        // grown: the same left edge, more to scroll
        let (grown, all) = across(1200.0, PAGE_WIDTH, 1800.0);
        assert_eq!((grown, all), (side, side + 1800.0 + PAGE_SIDE));
    }

    #[test]
    fn free_space_takes_the_block_as_it_is() {
        let items = [
            item(1, 0.0, 0.0, 80.0, 30.0),
            item(2, 1500.0, 0.0, 80.0, 30.0),
            item(3, 1500.0, 40.0, 80.0, 30.0),
        ];
        let now = after(&items, &[2, 3]);
        assert_eq!(now[0], items[0]);
        assert_eq!((now[1].1.min.y, now[2].1.min.y), (0.0, 40.0));
        assert_eq!(now[1].1.min.x, now[2].1.min.x);
        assert!(now[1].1.max.x <= CONTENT_WIDTH);
    }

    #[test]
    fn rows_in_the_way_keep_the_order_of_calculation() {
        // wide regions on the page, and two rows beside them
        let items = [
            item(1, 0.0, 0.0, 600.0, 30.0),
            item(2, 1000.0, 0.0, 200.0, 30.0),
            item(3, 0.0, 40.0, 600.0, 30.0),
            item(4, 1000.0, 40.0, 200.0, 30.0),
            item(5, 0.0, 80.0, 600.0, 30.0),
        ];
        let now = after(&items, &[2, 4]);
        assert!(!overlapping(&now), "{now:?}");
        let mut order = now.clone();
        order.sort_by(|a, b| a.1.min.y.total_cmp(&b.1.min.y));
        let ids: Vec<u64> = order.iter().map(|i| i.0).collect();
        assert_eq!(ids, [1, 2, 3, 4, 5]);
    }

    #[test]
    fn a_block_wider_than_the_page_starts_at_the_left() {
        let items = [
            item(1, 900.0, 0.0, 100.0, 30.0),
            item(2, 2000.0, 0.0, 100.0, 30.0),
        ];
        let now = after(&items, &[1, 2]);
        assert_eq!((now[0].1.min.x, now[1].1.min.x), (0.0, 1100.0));
    }
}
