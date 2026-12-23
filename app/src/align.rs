//! Lining regions up, and the right-click menu every region has.

use eframe::egui::{Response, Ui};

use crate::{VnomenApp, dialogs::count, icons, menu};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum How {
    Left,
    /// The `=` (or `:=`) of each under the other.
    Equal,
    Middle,
    Right,
}

/// A region to line up, in page points.
#[derive(Clone, Copy)]
struct Item {
    id: u64,
    x: f32,
    width: f32,
    /// From its left edge to its `=`.
    equal: Option<f32>,
}

/// New x of each region that has a place to go. Several regions line up with
/// each other, inside the room they take now; a single one lines up on the
/// page, `page` wide.
fn lined_up(how: How, items: &[Item], page: f32) -> Vec<(u64, f32)> {
    let edges = |items: &[Item]| {
        let left = items.iter().map(|i| i.x).fold(f32::INFINITY, f32::min);
        let right = items.iter().map(|i| i.x + i.width).fold(0.0, f32::max);
        (left, right)
    };
    let (left, right) = if items.len() == 1 {
        (0.0, page)
    } else {
        edges(items)
    };
    if how == How::Equal {
        let with: Vec<(Item, f32)> = items.iter().filter_map(|i| Some((*i, i.equal?))).collect();
        if with.len() < 2 {
            return Vec::new();
        }
        // the longest left side stays at the left edge of them all
        let left = with.iter().map(|(i, _)| i.x).fold(f32::INFINITY, f32::min);
        let at = left + with.iter().map(|(_, e)| *e).fold(0.0, f32::max);
        return with.iter().map(|(i, e)| (i.id, at - e)).collect();
    }
    items
        .iter()
        .map(|i| {
            let x = match how {
                How::Left | How::Equal => left,
                How::Middle => (left + right - i.width) / 2.0,
                How::Right => right - i.width,
            };
            (i.id, x.max(0.0))
        })
        .collect()
}

impl VnomenApp {
    fn items_to_align(&self) -> Vec<Item> {
        self.selection()
            .into_iter()
            .filter_map(|id| {
                let x = self.ws.regions.iter().find(|r| r.id == id)?.x;
                Some(Item {
                    id,
                    x,
                    width: self.region_rects.get(&id)?.width(),
                    equal: self.equals.get(&id).copied(),
                })
            })
            .collect()
    }

    /// Line up the selected regions, as one undo step.
    pub(crate) fn align_selection(&mut self, how: How) {
        self.stop_editing();
        let items = self.items_to_align();
        let places = lined_up(how, &items, self.geom().content_w);
        let before = self.ws.clone();
        // each moved region's box, before and after
        let mut boxes = self.region_rects.clone();
        for (id, x) in &places {
            if let (Some(r), Some(b)) = (self.ws.region_mut(*id), boxes.get_mut(id)) {
                *b = b.translate(eframe::egui::vec2(x - r.x, 0.0));
                r.x = *x;
            }
        }
        let what = match how {
            How::Left => "left",
            How::Equal => "on “=”",
            How::Middle => "in the middle",
            How::Right => "right",
        };
        if before.regions == self.ws.regions {
            self.status = format!("Already aligned {what}");
            return;
        }
        let overlap = |all: &std::collections::HashMap<u64, eframe::egui::Rect>, id: &u64| {
            all.get(id).is_some_and(|a| {
                all.iter()
                    .any(|(o, b)| o != id && a.shrink(1.0).intersects(b.shrink(1.0)))
            })
        };
        let worse = places
            .iter()
            .filter(|(id, _)| overlap(&boxes, id) && !overlap(&self.region_rects, id))
            .count();
        self.push_undo(before);
        self.dirty = true;
        self.status = format!("Aligned {} {what}", count(places.len(), "region"));
        if worse > 0 {
            self.status += &crate::keys(&format!("  ·  ⚠ {worse} overlap (Ctrl+Z)"));
        }
    }

    /// The right-click menu of region `id`: clipboard, then `own` (what only this
    /// kind of region has), aligning and Delete. It works on the selection; a
    /// region outside of it becomes the selection.
    pub(crate) fn region_menu(
        &mut self,
        resp: &Response,
        id: u64,
        own: impl FnOnce(&mut Self, &mut Ui),
    ) {
        if resp.secondary_clicked() && !self.is_selected(id) {
            if self.editing != Some(id) {
                self.stop_editing();
            }
            self.group.clear();
            self.selected = Some(id);
        }
        menu::show(resp, |ui| {
            self.region_clip_menu(ui, id);
            menu::separator(ui);
            own(self, ui);
            self.align_menu(ui);
            let beyond = self.beyond_page();
            if self.selection().iter().any(|id| beyond.contains(id))
                && menu::item(ui, icons::FIT_WIDTH, "Move onto the page", "")
                    .on_hover_text("Bring the selection back from the right of the page. What would lie on another region goes below that row")
                    .clicked()
            {
                self.move_onto_page();
            }
            menu::separator(ui);
            let n = self.selection().len();
            let text = if n > 1 {
                format!("Delete {n} regions")
            } else {
                let table = |r: &engine::Region| {
                    r.id == id && matches!(r.kind, engine::RegionKind::Table(_))
                };
                // a table also has "Delete row or column"
                let what = if self.ws.regions.iter().any(table) {
                    "Delete table"
                } else {
                    "Delete"
                };
                what.into()
            };
            if menu::item(ui, icons::DELETE, &text, "Del").clicked() {
                self.delete_selection();
            }
        });
    }

    /// Regions selected, and how many of them have an “=” to line up on.
    pub(crate) fn to_align(&self) -> (usize, usize) {
        let items = self.items_to_align();
        let equals = items.iter().filter(|i| i.equal.is_some()).count();
        (items.len(), equals)
    }

    fn align_menu(&mut self, ui: &mut Ui) {
        let items = self.items_to_align();
        let several = items.len() > 1;
        let equals = items.iter().filter(|i| i.equal.is_some()).count();
        let (name, tips) = if several {
            (
                format!("Align {} regions:", items.len()),
                [
                    "Left edges in line with the leftmost",
                    "Each “=” (or “:=”) under the other",
                    "Middles in line",
                    "Right edges in line with the rightmost",
                ],
            )
        } else {
            (
                "Align on the page:".to_string(),
                [
                    "To the left margin",
                    "Each “=” under the other",
                    "To the middle of the page",
                    "To the right margin",
                ],
            )
        };
        let equal_tip = if equals < 2 {
            "Select two or more regions with “=” to line them up on it"
        } else {
            tips[1]
        };
        menu::heading(ui, &name, None);
        let all = [How::Left, How::Equal, How::Middle, How::Right];
        let clicked = menu::choices(
            ui,
            [
                (icons::REGIONS_LEFT, "Left", tips[0], true),
                (icons::REGIONS_EQUAL, "On =", equal_tip, equals > 1),
                (icons::REGIONS_MIDDLE, "Middle", tips[2], true),
                (icons::REGIONS_RIGHT, "Right", tips[3], true),
            ],
        );
        if let Some(k) = clicked {
            self.align_selection(all[k]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: u64, x: f32, width: f32, equal: Option<f32>) -> Item {
        Item {
            id,
            x,
            width,
            equal,
        }
    }

    #[test]
    fn several_regions_line_up_with_each_other() {
        let items = [
            item(1, 30.0, 100.0, Some(20.0)),
            item(2, 60.0, 40.0, Some(35.0)),
            item(3, 90.0, 60.0, None),
        ];
        let xs = |how| -> Vec<f32> { lined_up(how, &items, 600.0).iter().map(|p| p.1).collect() };
        assert_eq!(xs(How::Left), [30.0, 30.0, 30.0]);
        assert_eq!(xs(How::Right), [50.0, 110.0, 90.0]);
        assert_eq!(xs(How::Middle), [40.0, 70.0, 60.0]);
        // the third has no "=" and stays; the longest left side sets the place
        let on = lined_up(How::Equal, &items, 600.0);
        assert_eq!(on, [(1, 45.0), (2, 30.0)]);
        assert!(lined_up(How::Equal, &items[1..], 600.0).is_empty());
    }

    #[test]
    fn one_region_lines_up_on_the_page() {
        let one = [item(1, 30.0, 100.0, Some(20.0))];
        let x = |how| lined_up(how, &one, 600.0).first().map(|p| p.1);
        assert_eq!(x(How::Left), Some(0.0));
        assert_eq!(x(How::Middle), Some(250.0));
        assert_eq!(x(How::Right), Some(500.0));
        assert_eq!(x(How::Equal), None);
        // wider than the page: it starts at the margin
        let wide = [item(1, 30.0, 700.0, None)];
        assert_eq!(lined_up(How::Right, &wide, 600.0), [(1, 0.0)]);
    }
}
