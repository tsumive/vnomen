//! Copying and pasting whole regions: right-click menus, Ctrl+C / Ctrl+X /
//! Ctrl+V on selected regions (when nothing is being typed in).
//!
//! A copy goes on the system clipboard three ways at once, and each program
//! takes the one it understands:
//! - HTML with MathML: Word (and LibreOffice) paste each formula as a real,
//!   editable equation;
//! - plain text, `M := F·L/4 = 15 kN·m`, for everything else;
//! - the regions themselves (JSON, a private clipboard format), which a
//!   vNomen window pastes as regions.
//!
//! Elsewhere than Windows only the regions go on the clipboard, as text
//! after a marker line.

use eframe::egui::{self, Rect, Ui, Vec2, pos2, vec2};
use engine::Region;

use crate::VnomenApp;
use crate::canvas::{GRID, snap};

/// First line of copied regions on the system clipboard.
const MARK: &str = "vNomen regions\n";

/// Does the clipboard hold regions copied in vNomen (`text` is its plain text)?
pub(crate) fn holds_regions(text: &str) -> bool {
    text.starts_with(MARK) || system::regions().is_some()
}

/// Copied regions, placed relative to their top-left corner, and the size of
/// the box they fill.
#[derive(Clone, Default)]
pub(crate) struct RegionClip {
    pub regions: Vec<Region>,
    pub size: Vec2,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct OnClipboard {
    regions: Vec<Region>,
    width: f32,
    height: f32,
}

impl VnomenApp {
    /// The box of region `id` in worksheet coordinates.
    fn ws_rect(&self, r: &Region) -> Rect {
        let size = self
            .region_rects
            .get(&r.id)
            .map_or(vec2(200.0, 20.0), |rc| rc.size());
        Rect::from_min_size(pos2(r.x, r.y), size)
    }

    /// Copy the selected regions (and remove them when `cut`).
    pub(crate) fn copy_regions(&mut self, #[allow(unused)] ctx: &egui::Context, cut: bool) {
        self.stop_editing();
        let ids = self.selection();
        let mut chosen: Vec<Region> = self
            .ws
            .regions
            .iter()
            .filter(|r| ids.contains(&r.id))
            .cloned()
            .collect();
        if chosen.is_empty() {
            return;
        }
        let rects: Vec<Rect> = chosen.iter().map(|r| self.ws_rect(r)).collect();
        let bounds = rects.iter().skip(1).fold(rects[0], |a, b| a.union(*b));
        chosen.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        for r in &mut chosen {
            r.x -= bounds.min.x;
            r.y -= bounds.min.y;
        }
        let n = chosen.len();
        let (html, text) = self.clipboard_views(&chosen);
        let clip = RegionClip {
            regions: chosen,
            size: bounds.size(),
        };
        let wire = OnClipboard {
            regions: clip.regions.clone(),
            width: clip.size.x,
            height: clip.size.y,
        };
        if let Ok(json) = serde_json::to_string(&wire) {
            if let Err(e) = system::put(&html, &text, &json) {
                // the regions still paste within this window
                self.status = format!("Could not use the clipboard: {e}");
            }
            #[cfg(not(windows))]
            ctx.copy_text(format!("{MARK}{json}"));
        }
        self.region_clip = Some(clip);
        let what = if n == 1 {
            "1 region".to_string()
        } else {
            format!("{n} regions")
        };
        // say how definitions paste into other programs, and where to change it
        let math = self
            .ws
            .regions
            .iter()
            .any(|r| ids.contains(&r.id) && matches!(r.kind, engine::RegionKind::Math { .. }));
        let note = if !math {
            String::new()
        } else if self.prefs.copy_define {
            "  ·  ⚠ definitions paste with ':=' (File → Settings → Copying)".to_string()
        } else {
            "  ·  ⚠ definitions paste as '=', not ':=' (File → Settings → Copying)".to_string()
        };
        if cut {
            self.delete_selection();
            self.status = format!("Cut {what}{note}");
        } else {
            self.status = format!("Copied {what}{note}");
        }
    }

    /// Paste the copied regions with their top-left at `at` (worksheet
    /// point), or under the selected region, or under everything. Regions
    /// in the way move down to make room.
    pub(crate) fn paste_regions(&mut self, at: Option<egui::Pos2>) {
        let Some(clip) = self.region_clip.clone().filter(|c| !c.regions.is_empty()) else {
            self.status = "Nothing copied to paste".into();
            return;
        };
        self.stop_editing();
        self.prune_empty(None);
        let at = match at {
            Some(p) => pos2(snap(p.x.max(0.0)), snap(p.y.max(0.0))),
            None => match self
                .selected
                .and_then(|id| self.ws.regions.iter().find(|r| r.id == id))
            {
                Some(r) => {
                    let rc = self.ws_rect(r);
                    pos2(r.x, snap(rc.max.y + GRID))
                }
                None => {
                    let bottom = self
                        .ws
                        .regions
                        .iter()
                        .map(|r| self.ws_rect(r).max.y + 2.0 * GRID)
                        .fold(0.0, f32::max);
                    pos2(0.0, snap(bottom))
                }
            },
        };
        self.push_undo(self.ws.clone());
        let spot = Rect::from_min_size(at, clip.size);
        let taken = self
            .ws
            .regions
            .iter()
            .any(|r| self.ws_rect(r).intersects(spot));
        if taken {
            // everything from this height down moves below the pasted box
            let shift = snap(clip.size.y + GRID);
            for r in self.ws.regions.iter_mut().filter(|r| r.y >= at.y - 1.0) {
                r.y += shift;
            }
            for s in self.ws.sections.iter_mut().filter(|s| s.y > at.y) {
                s.y += shift;
            }
        }
        let mut ids = Vec::new();
        for r in &clip.regions {
            let placed = Region {
                x: r.x + at.x,
                y: r.y + at.y,
                ..r.clone()
            };
            ids.push(self.ws.add_copy(&placed));
        }
        self.selected = ids.first().copied();
        self.group = if ids.len() > 1 {
            ids.clone()
        } else {
            Vec::new()
        };
        self.dirty = true;
        self.relayout = true;
        self.recalculate();
        self.status = if ids.len() == 1 {
            "Pasted 1 region".into()
        } else {
            format!("Pasted {} regions", ids.len())
        };
    }

    /// The regions as HTML (formulas as MathML) and as plain text, in order.
    fn clipboard_views(&self, regions: &[Region]) -> (String, String) {
        use engine::RegionKind;
        let mut html = String::new();
        let mut text = Vec::new();
        for r in regions {
            match &r.kind {
                RegionKind::Math { source } => {
                    let result = self.results.get(&r.id);
                    let laid = engine::mathbox::region(source, result, r.fsa);
                    match laid.math {
                        Some(m) => {
                            html += &format!(
                                "<p>{}</p>",
                                engine::mathbox::math_element_with(&m, self.prefs.copy_define)
                            )
                        }
                        None => html += &format!("<p>{}</p>", engine::export::escape(source)),
                    }
                    let plain = engine::mathbox::plain_text(source, result);
                    text.push(if self.prefs.copy_define {
                        plain
                    } else {
                        plain.replacen(":=", "=", 1)
                    });
                }
                RegionKind::Text { text: t, format } => {
                    html += &format!("<p>{}</p>", engine::richtext::to_html(t, format));
                    text.push(t.clone());
                }
                RegionKind::Image(p) => {
                    html += &format!(
                        "<p><img src=\"data:{};base64,{}\" width=\"{:.0}\" height=\"{:.0}\"></p>",
                        p.mime(),
                        p.data,
                        p.width,
                        p.height
                    );
                }
                RegionKind::Plot(spec) => {
                    text.push(format!("(plot of {})", spec.traces.join(", ")))
                }
            }
        }
        (html, text.join("\r\n"))
    }

    /// Ctrl+C / Ctrl+X / Ctrl+V on the page when nothing is being typed in.
    pub(crate) fn region_clipboard_input(&mut self, ctx: &egui::Context) {
        // a new, still empty math region: copied regions are pasted in its place
        let fresh = self
            .editor
            .as_ref()
            .filter(|ed| ed.source().trim().is_empty())
            .and_then(|ed| {
                let r = self.ws.regions.iter().find(|r| r.id == ed.region)?;
                Some(egui::pos2(r.x, r.y))
            });
        if (self.editing.is_some() || self.editor.is_some() || self.text_editor.is_some())
            && fresh.is_none()
        {
            return;
        }
        let has_selection = !self.selection().is_empty();
        let mut copy = None;
        let mut pasted = None;
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                egui::Event::Copy | egui::Event::Cut if fresh.is_some() => true,
                egui::Event::Copy if has_selection => {
                    copy = Some(false);
                    false
                }
                egui::Event::Cut if has_selection => {
                    copy = Some(true);
                    false
                }
                egui::Event::Paste(t) => {
                    match system::regions().or_else(|| t.strip_prefix(MARK).map(str::to_string)) {
                        Some(json) => {
                            pasted = Some(json);
                            false
                        }
                        None => true,
                    }
                }
                _ => true,
            });
        });
        if let Some(cut) = copy {
            self.copy_regions(ctx, cut);
        }
        if let Some(json) = pasted {
            match serde_json::from_str::<OnClipboard>(&json) {
                Ok(w) => {
                    self.region_clip = Some(RegionClip {
                        regions: w.regions,
                        size: vec2(w.width, w.height),
                    });
                    self.paste_regions(fresh);
                }
                Err(_) => self.status = "The copied regions could not be read".into(),
            }
        }
    }

    /// Cut / Copy / Paste / Delete items of a region's right-click menu.
    /// The right-clicked region joins the selection (or becomes it).
    pub(crate) fn region_clip_menu(&mut self, ui: &mut Ui, id: u64) {
        let select = |app: &mut Self| {
            if !app.group.contains(&id) {
                app.group.clear();
                app.selected = Some(id);
            }
        };
        let n = if self.group.contains(&id) {
            self.group.len()
        } else {
            1
        };
        let many = if n > 1 {
            format!(" ({n} regions)")
        } else {
            String::new()
        };
        if ui.button(format!("Cut{many}")).clicked() {
            select(self);
            self.copy_regions(ui.ctx(), true);
            ui.close();
        }
        if ui.button(format!("Copy{many}")).clicked() {
            select(self);
            self.copy_regions(ui.ctx(), false);
            ui.close();
        }
        if ui
            .add_enabled(self.region_clip.is_some(), egui::Button::new("Paste below"))
            .on_hover_text("Paste the copied region(s) under this one; regions below move down")
            .clicked()
        {
            self.group.clear();
            self.selected = Some(id);
            self.paste_regions(None);
            ui.close();
        }
        ui.separator();
        if ui.button(format!("Delete{many}")).clicked() {
            select(self);
            self.delete_selection();
            ui.close();
        }
    }
}

/// The system clipboard, several formats at once.
#[cfg(windows)]
mod system {
    use clipboard_win::{Clipboard, formats, raw};

    /// Name of the private clipboard format that holds copied regions.
    const FORMAT: &str = "vNomen regions";

    /// Put HTML, plain text and the regions (JSON) on the clipboard together.
    pub fn put(html: &str, text: &str, regions: &str) -> Result<(), String> {
        let _open = Clipboard::new_attempts(10).map_err(|e| e.to_string())?;
        raw::empty().map_err(|e| e.to_string())?;
        raw::set_string_with(text, clipboard_win::options::NoClear).map_err(|e| e.to_string())?;
        if let Some(html_format) = formats::Html::new() {
            raw::set_without_clear(html_format.code(), cf_html(html).as_bytes())
                .map_err(|e| e.to_string())?;
        }
        if let Some(own) = raw::register_format(FORMAT) {
            raw::set_without_clear(own.get(), regions.as_bytes()).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// The "HTML Format" clipboard text: a header with byte offsets, then the
    /// page with the fragment between markers.
    pub fn cf_html(fragment: &str) -> String {
        const HEAD: &str = "Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n";
        let pre =
            "<html>\r\n<head><meta charset=\"utf-8\"></head>\r\n<body>\r\n<!--StartFragment-->";
        let post = "<!--EndFragment-->\r\n</body>\r\n</html>";
        let start_html = HEAD.len();
        let start_frag = start_html + pre.len();
        let end_frag = start_frag + fragment.len();
        let end_html = end_frag + post.len();
        format!(
            "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_frag:010}\r\nEndFragment:{end_frag:010}\r\n{pre}{fragment}{post}"
        )
    }

    #[test]
    fn cf_html_offsets_point_at_the_fragment() {
        let frag = "<p>a·b</p><p>c</p>";
        let s = cf_html(frag);
        let num = |key: &str| -> usize { s.split(key).nth(1).unwrap()[..10].parse().unwrap() };
        assert_eq!(&s[num("StartFragment:")..num("EndFragment:")], frag);
        assert!(s[num("StartHTML:")..].starts_with("<html>"));
        assert_eq!(num("EndHTML:"), s.len());
    }

    /// Regions copied by a vNomen window, if that is what the clipboard holds.
    pub fn regions() -> Option<String> {
        let own = raw::register_format(FORMAT)?;
        let _open = Clipboard::new_attempts(10).ok()?;
        if !raw::is_format_avail(own.get()) {
            return None;
        }
        let mut out = Vec::new();
        raw::get_vec(own.get(), &mut out).ok()?;
        String::from_utf8(out).ok()
    }
}

#[cfg(not(windows))]
mod system {
    pub fn put(_html: &str, _text: &str, _regions: &str) -> Result<(), String> {
        Ok(())
    }

    pub fn regions() -> Option<String> {
        None
    }
}
