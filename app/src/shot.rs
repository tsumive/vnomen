//! Debug helper: `VNOMEN_SCREENSHOT=out.png` renders a few frames, saves a
//! PNG of the window and exits. Used to check layout and high-DPI rendering
//! without a human looking at the screen.
//!
//! Optional: `VNOMEN_ZOOM=2.0`, `VNOMEN_TAB=math`, `VNOMEN_EDIT=1`,
//! `VNOMEN_DARK=1`, `VNOMEN_KEYS="x^2{right}+1/2{left}"` (types into a new
//! math region; `{left}` `{right}` `{up}` `{down}` `{bs}` `{del}` `{home}` `{end}`).

use crate::ribbon::Tab;
use eframe::egui::{self, ColorImage, ViewportCommand};
use std::io::Write;
use std::sync::{Arc, Mutex};

pub struct ShotRequest {
    path: String,
    /// Interface scale (`VNOMEN_ZOOM`).
    pub zoom: f32,
    /// Page zoom (`VNOMEN_CANVAS_ZOOM`).
    pub canvas_zoom: f32,
    pub tab: Option<Tab>,
    pub edit_first: bool,
    pub dark: bool,
    keys: Option<String>,
    /// `VNOMEN_SCROLL=1200`: page scroll offset
    pub scroll: Option<f32>,
    frame: u32,
    image: Arc<Mutex<Option<Arc<ColorImage>>>>,
    requested: bool,
}

impl ShotRequest {
    pub fn from_env() -> Option<Self> {
        let path = std::env::var("VNOMEN_SCREENSHOT").ok()?;
        let tab = std::env::var("VNOMEN_TAB").ok().and_then(|t| match t.to_lowercase().as_str() {
            "home" => Some(Tab::Home),
            "insert" => Some(Tab::Insert),
            "math" => Some(Tab::Math),
            "units" => Some(Tab::Units),
            "matrix" => Some(Tab::Matrix),
            "solve" => Some(Tab::Solve),
            "plot" => Some(Tab::Plot),
            "view" => Some(Tab::View),
            "help" => Some(Tab::Help),
            _ => None,
        });
        Some(Self {
            path,
            zoom: std::env::var("VNOMEN_ZOOM").ok().and_then(|z| z.parse().ok()).unwrap_or(1.0),
            canvas_zoom: std::env::var("VNOMEN_CANVAS_ZOOM").ok().and_then(|z| z.parse().ok()).unwrap_or(1.0),
            tab,
            edit_first: std::env::var("VNOMEN_EDIT").is_ok(),
            dark: std::env::var("VNOMEN_DARK").is_ok(),
            keys: std::env::var("VNOMEN_KEYS").ok(),
            scroll: std::env::var("VNOMEN_SCROLL").ok().and_then(|z| z.parse().ok()),
            frame: 0,
            image: Arc::default(),
            requested: false,
        })
    }

    /// On frame 4, returns the scripted key events to type (once).
    pub fn take_key_events(&mut self) -> Option<Vec<egui::Event>> {
        if self.frame != 4 {
            return None;
        }
        let keys = self.keys.take()?;
        let mut events = Vec::new();
        let mut rest = keys.as_str();
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix('{')
                && let Some(end) = after.find('}')
            {
                let key = match &after[..end] {
                    "left" => egui::Key::ArrowLeft,
                    "right" => egui::Key::ArrowRight,
                    "up" => egui::Key::ArrowUp,
                    "down" => egui::Key::ArrowDown,
                    "bs" => egui::Key::Backspace,
                    "del" => egui::Key::Delete,
                    "home" => egui::Key::Home,
                    "end" => egui::Key::End,
                    "enter" => egui::Key::Enter,
                    _ => egui::Key::Escape,
                };
                events.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                });
                rest = &after[end + 1..];
            } else {
                let c = rest.chars().next().unwrap();
                events.push(egui::Event::Text(c.to_string()));
                rest = &rest[c.len_utf8()..];
            }
        }
        Some(events)
    }

    /// Call once per frame.
    pub fn tick(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        if self.frame == 2 && self.dark {
            ctx.set_visuals(egui::Visuals::dark());
        }
        // Give SVG loaders and layout a few frames to settle.
        // VNOMEN_SHOT_FRAME=n: take it at frame n instead (to wait for slow work)
        let at = std::env::var("VNOMEN_SHOT_FRAME").ok().and_then(|n| n.parse().ok()).unwrap_or(12);
        if self.frame >= at && !self.requested {
            self.requested = true;
            let slot = self.image.clone();
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                *slot.lock().unwrap() = Some(img);
            })));
        }
        if let Some(img) = self.image.lock().unwrap().take() {
            let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            match write_png(&self.path, img.size[0] as u32, img.size[1] as u32, &rgba) {
                Ok(()) => println!("saved screenshot to {}", self.path),
                Err(e) => eprintln!("screenshot failed: {e}"),
            }
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        ctx.request_repaint();
    }
}

/// Minimal PNG writer (uncompressed deflate), so no image crate is needed.
fn write_png(path: &str, w: u32, h: u32, rgba: &[u8]) -> std::io::Result<()> {
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend(&body);
        out.extend(crc32(&body).to_be_bytes());
    }

    let stride = w as usize * 4;
    let mut raw = Vec::with_capacity((stride + 1) * h as usize);
    for row in rgba.chunks(stride) {
        raw.push(0); // filter: none
        raw.extend_from_slice(row);
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (i, block) in blocks.iter().enumerate() {
        z.push(u8::from(i + 1 == blocks.len()));
        let len = block.len() as u16;
        z.extend(len.to_le_bytes());
        z.extend((!len).to_le_bytes());
        z.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in &raw {
        a = (a + byte as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    z.extend(((b << 16) | a).to_be_bytes());

    let mut ihdr = Vec::new();
    ihdr.extend(w.to_be_bytes());
    ihdr.extend(h.to_be_bytes());
    ihdr.extend([8, 6, 0, 0, 0]); // 8-bit RGBA
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    chunk(&mut png, b"IHDR", &ihdr);
    chunk(&mut png, b"IDAT", &z);
    chunk(&mut png, b"IEND", &[]);
    std::fs::File::create(path)?.write_all(&png)
}
