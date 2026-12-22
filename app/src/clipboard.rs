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
//! Linux and macOS have no private formats here: there the regions travel
//! inside the HTML, in a comment other programs skip. If the desktop's
//! clipboard cannot take HTML, only the regions go on it, as text after a
//! marker line.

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

/// The regions as HTML (formulas as MathML) and as plain text, in order.
pub(crate) fn clipboard_views(
    regions: &[Region],
    results: &std::collections::HashMap<u64, engine::RegionResult>,
    copy_define: bool,
) -> (String, String) {
    use engine::RegionKind;
    let mut html = String::new();
    let mut text = Vec::new();
    for r in regions {
        match &r.kind {
            RegionKind::Math { source } => {
                let result = results.get(&r.id);
                let laid = engine::mathbox::region(source, result, r.fsa);
                match laid.math {
                    Some(m) => {
                        html += &format!(
                            "<p>{}</p>",
                            engine::mathbox::math_element_with(&m, copy_define)
                        )
                    }
                    None => html += &format!("<p>{}</p>", engine::export::escape(source)),
                }
                let plain = engine::mathbox::plain_text(source, result);
                text.push(if copy_define {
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
            RegionKind::Plot(spec) => text.push(format!("(plot of {})", spec.traces.join(", "))),
            RegionKind::Table(t) => {
                let result = results.get(&r.id);
                html += &engine::table::to_html(t, result);
                text.push(t.to_tsv(result));
            }
        }
    }
    (html, text.join("\r\n"))
}

/// Copied regions as they go on the system clipboard (JSON).
fn to_wire(clip: &RegionClip) -> Option<String> {
    serde_json::to_string(&OnClipboard {
        regions: clip.regions.clone(),
        width: clip.size.x,
        height: clip.size.y,
    })
    .ok()
}

/// Regions read back from the system clipboard.
fn from_wire(json: &str) -> Option<RegionClip> {
    let w: OnClipboard = serde_json::from_str(json).ok()?;
    Some(RegionClip {
        regions: w.regions,
        size: vec2(w.width, w.height),
    })
}

/// Copied regions, sorted top to bottom then left to right, moved so the box
/// around them (`bounds`, in worksheet points) starts at 0, 0.
fn place_at_origin(mut regions: Vec<Region>, bounds: Rect) -> RegionClip {
    regions.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    for r in &mut regions {
        r.x -= bounds.min.x;
        r.y -= bounds.min.y;
    }
    RegionClip {
        regions,
        size: bounds.size(),
    }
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
        let chosen: Vec<Region> = self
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
        let clip = place_at_origin(chosen, bounds);
        let n = clip.regions.len();
        let (html, text) = clipboard_views(&clip.regions, &self.results, self.prefs.copy_define);
        if let Some(json) = to_wire(&clip)
            && let Err(e) = system::put(&html, &text, &json)
        {
            // the regions still paste within this window
            self.status = format!("Could not use the clipboard: {e}");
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
        let mut rows = None;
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
                        // rows copied in a spreadsheet: a table
                        None => {
                            rows = engine::table::from_tsv(t);
                            rows.is_none()
                        }
                    }
                }
                _ => true,
            });
        });
        if let Some(cut) = copy {
            self.copy_regions(ctx, cut);
        }
        if let Some(rows) = rows {
            self.paste_table(rows, fresh);
        }
        if let Some(json) = pasted {
            match from_wire(&json) {
                Some(clip) => {
                    self.region_clip = Some(clip);
                    self.paste_regions(fresh);
                }
                None => self.status = "The copied regions could not be read".into(),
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

/// Called when the program ends.
pub(crate) fn release() {
    #[cfg(not(windows))]
    system::release();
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
    use std::sync::{Mutex, MutexGuard};

    /// Kept while the program runs: on Linux what was copied is served by the
    /// program it was copied in.
    static OPEN: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

    fn open() -> Result<MutexGuard<'static, Option<arboard::Clipboard>>, String> {
        let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
        if open.is_none() {
            *open = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
        }
        Ok(open)
    }

    /// Put HTML (with the regions inside) and plain text on the clipboard together.
    pub fn put(html: &str, text: &str, regions: &str) -> Result<(), String> {
        let mut open = open()?;
        let clipboard = open.as_mut().ok_or("no clipboard")?;
        clipboard
            .set_html(
                super::in_html::wrap(html, regions),
                Some(text.replace("\r\n", "\n")),
            )
            .map_err(|e| e.to_string())
    }

    /// Regions copied by a vNomen window, if that is what the clipboard holds.
    pub fn regions() -> Option<String> {
        let mut open = open().ok()?;
        let html = open.as_mut()?.get().html().ok()?;
        super::in_html::unwrap(&html)
    }

    /// Let go of the clipboard; on X11 a clipboard manager then keeps the copy.
    pub fn release() {
        *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// Copied regions inside the HTML on the clipboard, in a comment.
#[cfg(any(not(windows), test))]
mod in_html {
    const START: &str = "<!--vNomen regions:";
    const END: &str = "-->";

    pub fn wrap(html: &str, regions: &str) -> String {
        // base64: worksheet text may itself contain "-->"
        let data = engine::base64::encode(regions.as_bytes());
        format!("<meta charset=\"utf-8\">{START}{data}{END}{html}")
    }

    pub fn unwrap(html: &str) -> Option<String> {
        let (_, rest) = html.split_once(START)?;
        let (data, _) = rest.split_once(END)?;
        String::from_utf8(engine::base64::decode(data)?).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::{RegionKind, Worksheet};
    use std::collections::HashMap;

    fn sheet(script: &str) -> (Worksheet, HashMap<u64, engine::RegionResult>) {
        let ws = Worksheet::from_script(script);
        let res = ws.recalculate().into_iter().map(|r| (r.id, r)).collect();
        (ws, res)
    }

    #[test]
    fn copies_as_mathml_for_word_and_as_plain_text() {
        let (mut ws, res) = sheet("L := 5 m\nL = mm");
        ws.regions.push(Region {
            id: 99,
            x: 0.0,
            y: 100.0,
            kind: RegionKind::Text {
                text: "Beam span".into(),
                format: Default::default(),
            },
            fsa: false,
        });
        let (html, text) = clipboard_views(&ws.regions, &res, false);
        // one paragraph per region, each formula a MathML <math> Word turns into an equation
        assert_eq!(html.matches("<p>").count(), 3, "{html}");
        assert_eq!(
            html.matches(r#"<math xmlns="http://www.w3.org/1998/Math/MathML""#)
                .count(),
            2,
            "{html}"
        );
        // a one-letter unit stays upright in Word
        assert!(
            html.contains(r#"<mi mathvariant="normal">m</mi>"#),
            "{html}"
        );
        assert!(html.contains("Beam span"));
        // plain text, one line per region (CRLF), definitions written with "="
        let lines: Vec<&str> = text.split("\r\n").collect();
        assert_eq!(lines.len(), 3, "{text:?}");
        assert!(
            !lines[0].contains(":=") && lines[0].contains('5'),
            "{text:?}"
        );
        assert!(lines[1].contains("5000"), "{text:?}");
        assert_eq!(lines[2], "Beam span");
        // with the "Keep := when copying" setting
        let (html2, text2) = clipboard_views(&ws.regions, &res, true);
        assert!(
            text2.starts_with("L :=") || text2.starts_with("L:="),
            "{text2:?}"
        );
        assert_ne!(html, html2);
    }

    #[test]
    fn regions_go_round_the_clipboard_unchanged() {
        let (mut ws, _) = sheet("a := 1\nb := a + 1\nb =");
        ws.regions[0].x = 140.0;
        ws.regions[0].y = 200.0;
        ws.regions[1].x = 100.0;
        ws.regions[1].y = 180.0;
        ws.regions[2].x = 100.0;
        ws.regions[2].y = 240.0;
        ws.regions[2].fsa = true;
        let bounds = Rect::from_min_max(pos2(100.0, 180.0), pos2(260.0, 260.0));
        let clip = place_at_origin(ws.regions.clone(), bounds);
        // top to bottom, from the box's corner
        let at: Vec<(f32, f32)> = clip.regions.iter().map(|r| (r.x, r.y)).collect();
        assert_eq!(at, vec![(0.0, 0.0), (40.0, 20.0), (0.0, 60.0)]);
        assert_eq!(clip.size, vec2(160.0, 80.0));
        // through the JSON on the system clipboard and back
        let json = to_wire(&clip).unwrap();
        let back = from_wire(&json).unwrap();
        assert_eq!(back.regions, clip.regions);
        assert_eq!(back.size, clip.size);
        assert!(back.regions[2].fsa);
        // anything else is not regions
        assert!(from_wire("not json").is_none());
        assert!(from_wire("{\"regions\": 3}").is_none());
    }

    #[test]
    fn regions_travel_inside_the_html() {
        let json = "{\"text\":\"a --> b · η\"}";
        let html = in_html::wrap("<p>a --&gt; b</p>", json);
        assert!(html.ends_with("--><p>a --&gt; b</p>"), "{html}");
        assert_eq!(in_html::unwrap(&html).as_deref(), Some(json));
        assert_eq!(in_html::unwrap("<p>something else</p>"), None);
    }

    /// The real clipboard of a Linux desktop, as another program sees it.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs a desktop; CI runs it with xvfb-run"]
    fn linux_clipboard_holds_html_text_and_regions() {
        system::put("<p>x</p>", "x\r\ny", "{\"regions\":[]}").unwrap();
        let mut other = arboard::Clipboard::new().unwrap();
        assert_eq!(other.get_text().unwrap(), "x\ny");
        assert!(other.get().html().unwrap().ends_with("<p>x</p>"));
        assert_eq!(system::regions().as_deref(), Some("{\"regions\":[]}"));
        system::release();
    }

    #[test]
    fn copied_regions_are_recognised() {
        assert!(holds_regions(&format!("{MARK}{{}}")));
    }
}
