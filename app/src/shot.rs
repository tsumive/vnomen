//! Debug helper: `VNOMEN_SCREENSHOT=out.png` renders a few frames, saves a
//! PNG of the window and exits. Used to check layout and high-DPI rendering
//! without a human looking at the screen.
//!
//! Optional: `VNOMEN_ZOOM=2.0`, `VNOMEN_TAB=math`, `VNOMEN_EDIT=1`,
//! `VNOMEN_DARK=1`, `VNOMEN_KEYS="x^2{right}+1/2{left}"` (types into a new
//! math region; `{left}` `{right}` `{up}` `{down}` `{bs}` `{del}` `{home}` `{end}`
//! `{enter}` `{esc}` `{tab}`, `{ctrl+f}`, `{shift+enter}`); `{wheel:x,y,dy}` turns the
//! mouse wheel at a screen point (dy < 0 scrolls the page down).
//!
//! `VNOMEN_STEPS=1`: one step (a character or a `{…}` token) every few frames, as
//! a person would, instead of all of them in one frame and commands last. Start
//! with `{new:x,y}` to type math. Needs a late `VNOMEN_SHOT_FRAME`.
//!
//! `VNOMEN_KEYS=@keys.txt`: the keys are in this file, for a script too long for
//! a variable. `VNOMEN_SHOT_AFTER=600`: play for so many seconds, then stop typing
//! and take the picture, whatever the frame (tools/soak_check.py).
//!
//! `VNOMEN_PREFS=settings.json`: read and write these settings, and start as a
//! user does (the introduction, once per version); see tools/start_check.py.
//!
//! `VNOMEN_GIF=dir`: record instead of one screenshot. The keys are typed one
//! step at a time (a character or a `{…}` token) and the window is saved as
//! `dir/f0000.png`, `f0001.png`, … after each step; `tools/make_gifs.py` turns
//! them into the GIFs of the user guide. Extra tokens: `{wait}` (one more
//! frame of the same picture), `{new:x,y}` (a math region at page x, y,
//! instead of the automatic one), `{paste:a\tb}` (paste this text) and `{!name}` (a ribbon command, see
//! `script_action` in main.rs).

use crate::ribbon::Tab;
use eframe::egui::{self, ColorImage, ViewportCommand};
use std::collections::VecDeque;
use std::io::Write;
use std::sync::{Arc, Mutex};

/// One step of a key script.
pub enum Step {
    Events(Vec<egui::Event>),
    /// A ribbon command by name.
    Action(String),
    /// A new math region at this page position.
    NewRegion(f32, f32),
}

/// Frames a recording step is given to settle before its picture is taken.
const SETTLE: u32 = 3;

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
    /// `VNOMEN_GIF`: the folder frames are recorded to.
    gif: Option<String>,
    steps: VecDeque<Step>,
    settle: u32,
    shots: u32,
}

impl ShotRequest {
    pub fn from_env() -> Option<Self> {
        let gif = std::env::var("VNOMEN_GIF").ok();
        let path = std::env::var("VNOMEN_SCREENSHOT")
            .ok()
            .or_else(|| gif.clone())?;
        let tab = std::env::var("VNOMEN_TAB")
            .ok()
            .and_then(|t| match t.to_lowercase().as_str() {
                "home" => Some(Tab::Home),
                "insert" => Some(Tab::Insert),
                "math" => Some(Tab::Math),
                "units" => Some(Tab::Units),
                "matrix" => Some(Tab::Matrix),
                "solve" => Some(Tab::Solve),
                "plot" => Some(Tab::Plot),
                "page" => Some(Tab::Page),
                "table" => Some(Tab::Table),
                "view" => Some(Tab::View),
                "help" => Some(Tab::Help),
                _ => None,
            });
        Some(Self {
            path,
            zoom: std::env::var("VNOMEN_ZOOM")
                .ok()
                .and_then(|z| z.parse().ok())
                .unwrap_or(1.0),
            canvas_zoom: std::env::var("VNOMEN_CANVAS_ZOOM")
                .ok()
                .and_then(|z| z.parse().ok())
                .unwrap_or(1.0),
            tab,
            edit_first: std::env::var("VNOMEN_EDIT").is_ok(),
            dark: std::env::var("VNOMEN_DARK").is_ok(),
            keys: std::env::var("VNOMEN_KEYS").ok().map(|k| {
                let file = k.strip_prefix('@').map(std::fs::read_to_string);
                file.and_then(Result::ok).unwrap_or(k)
            }),
            scroll: std::env::var("VNOMEN_SCROLL")
                .ok()
                .and_then(|z| z.parse().ok()),
            frame: 0,
            image: Arc::default(),
            requested: false,
            gif,
            steps: VecDeque::new(),
            settle: 0,
            shots: 0,
        })
    }

    /// The scripted steps for this frame (see the module notes).
    pub fn take_steps(&mut self) -> Vec<Step> {
        if self.gif.is_none() && std::env::var_os("VNOMEN_STEPS").is_some() {
            if self.frame == 4 {
                let keys = self.keys.take().unwrap_or_default();
                self.steps = parse(&keys).into();
            }
            let due = self.frame.is_multiple_of(SETTLE) && !self.requested;
            return due
                .then(|| self.steps.pop_front())
                .flatten()
                .into_iter()
                .collect();
        }
        if self.gif.is_none() {
            // all at once on frame 4, typed into a new region
            if self.frame != 4 {
                return Vec::new();
            }
            let Some(keys) = self.keys.take() else {
                return Vec::new();
            };
            // keys go into a new region; ribbon commands (`{!name}`) run after them
            let mut events = Vec::new();
            let mut actions = Vec::new();
            for step in parse(&keys) {
                match step {
                    Step::Events(e) => events.extend(e),
                    Step::Action(name) => actions.push(Step::Action(name)),
                    Step::NewRegion(..) => {}
                }
            }
            let mut steps = Vec::new();
            if !events.is_empty() {
                steps.push(Step::NewRegion(420.0, 40.0));
                steps.push(Step::Events(events));
            }
            steps.extend(actions);
            return steps;
        }
        if self.frame == 6 {
            // the first picture: the starting state
            self.steps = self
                .keys
                .take()
                .map(|k| parse(&k))
                .unwrap_or_default()
                .into();
            self.steps.push_front(Step::Events(Vec::new()));
        }
        if self.frame < 6 || self.settle > 0 || self.requested {
            return Vec::new();
        }
        match self.steps.pop_front() {
            Some(step) => {
                self.settle = SETTLE;
                vec![step]
            }
            None => Vec::new(),
        }
    }

    /// Call once per frame.
    pub fn tick(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        if self.frame == 2 && self.dark {
            ctx.set_visuals(egui::Visuals::dark());
        }
        if let Some(dir) = self.gif.clone() {
            self.record(ctx, &dir);
            ctx.request_repaint();
            return;
        }
        // Give SVG loaders and layout a few frames to settle.
        // VNOMEN_SHOT_FRAME=n: take it at frame n instead (to wait for slow work)
        let at = std::env::var("VNOMEN_SHOT_FRAME")
            .ok()
            .and_then(|n| n.parse().ok())
            .unwrap_or(12);
        let after = std::env::var("VNOMEN_SHOT_AFTER")
            .ok()
            .and_then(|s| s.parse::<f64>().ok());
        let due = match after {
            Some(seconds) => ctx.input(|i| i.time) >= seconds,
            None => self.frame >= at,
        };
        if due && !self.requested {
            self.requested = true;
            let slot = self.image.clone();
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::ScreenshotCallback::new(
                move |img| {
                    *slot.lock().unwrap() = Some(img);
                },
            )));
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

impl ShotRequest {
    /// Recording: a picture once each step has settled; close after the last.
    fn record(&mut self, ctx: &egui::Context, dir: &str) {
        if self.settle > 0 {
            self.settle -= 1;
            if self.settle == 0 && !self.requested {
                self.requested = true;
                let slot = self.image.clone();
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::ScreenshotCallback::new(
                    move |img| {
                        *slot.lock().unwrap() = Some(img);
                    },
                )));
            }
        }
        if let Some(img) = self.image.lock().unwrap().take() {
            let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            let path = format!("{dir}/f{:04}.png", self.shots);
            if let Err(e) = write_png(&path, img.size[0] as u32, img.size[1] as u32, &rgba) {
                eprintln!("frame {path} failed: {e}");
            }
            self.shots += 1;
            self.requested = false;
            if self.steps.is_empty() {
                println!("recorded {} frames to {dir}", self.shots);
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }
}

/// A key script as steps: one per character or `{…}` token.
fn parse(keys: &str) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut rest = keys;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('{')
            && let Some(end) = after.find('}')
        {
            let token = &after[..end];
            rest = &after[end + 1..];
            if token == "wait" {
                steps.push(Step::Events(Vec::new()));
                continue;
            }
            if let Some(name) = token.strip_prefix('!') {
                steps.push(Step::Action(name.to_string()));
                continue;
            }
            // text pasted from another program; \t and \n stand for tab and line end
            if let Some(text) = token.strip_prefix("paste:") {
                let text = text.replace("\\t", "\t").replace("\\n", "\n");
                steps.push(Step::Events(vec![egui::Event::Paste(text)]));
                continue;
            }
            if let Some(at) = token.strip_prefix("new:") {
                let mut xy = at.split(',').filter_map(|v| v.trim().parse::<f32>().ok());
                if let (Some(x), Some(y)) = (xy.next(), xy.next()) {
                    steps.push(Step::NewRegion(x, y));
                }
                continue;
            }
            // mouse wheel, in screen points: {wheel:x,y,dy} (dy < 0 scrolls the page down)
            if let Some(at) = token.strip_prefix("wheel:") {
                let mut v = at.split(',').filter_map(|v| v.trim().parse::<f32>().ok());
                if let (Some(x), Some(y), Some(dy)) = (v.next(), v.next(), v.next()) {
                    let pos = egui::pos2(x, y);
                    steps.push(Step::Events(vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::MouseWheel {
                            unit: egui::MouseWheelUnit::Point,
                            delta: egui::vec2(0.0, dy),
                            phase: egui::TouchPhase::Move,
                            source: egui::MouseWheelSource::Wheel,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ]));
                }
                continue;
            }
            // mouse, in screen points: {press:x,y} {move:x,y} {release:x,y},
            // {click:x,y} {sclick:x,y} (with Shift) {dclick:x,y} {tclick:x,y}
            // (double / triple click, in one frame)
            if let Some((what, at)) = token.split_once(':')
                && matches!(
                    what,
                    "press"
                        | "move"
                        | "release"
                        | "click"
                        | "sclick"
                        | "dclick"
                        | "tclick"
                        | "rclick"
                )
            {
                let mut xy = at.split(',').filter_map(|v| v.trim().parse::<f32>().ok());
                if let (Some(x), Some(y)) = (xy.next(), xy.next()) {
                    let pos = egui::pos2(x, y);
                    let mut events = vec![egui::Event::PointerMoved(pos)];
                    let clicks = match what {
                        "click" | "sclick" => 1,
                        "dclick" => 2,
                        "tclick" => 3,
                        _ => 0,
                    };
                    let modifiers = match what {
                        "sclick" => egui::Modifiers::SHIFT,
                        _ => egui::Modifiers::NONE,
                    };
                    if modifiers.shift {
                        events.push(egui::Event::ModifiersChanged(modifiers));
                    }
                    for _ in 0..clicks {
                        for pressed in [true, false] {
                            events.push(egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers,
                            });
                        }
                    }
                    // the right button, pressed and released
                    if what == "rclick" {
                        for pressed in [true, false] {
                            events.push(egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Secondary,
                                pressed,
                                modifiers: egui::Modifiers::NONE,
                            });
                        }
                    }
                    if matches!(what, "press" | "release") {
                        let pressed = what == "press";
                        events.push(egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        });
                    }
                    steps.push(Step::Events(events));
                    if modifiers.shift {
                        let up = egui::Event::ModifiersChanged(egui::Modifiers::NONE);
                        steps.push(Step::Events(vec![up]));
                    }
                }
                continue;
            }
            let (mods, name) = match token.rsplit_once('+') {
                Some((m, k)) if !k.is_empty() => (m, k),
                _ => ("", token),
            };
            let mut modifiers = egui::Modifiers::NONE;
            for m in mods.split('+') {
                match m {
                    "ctrl" => modifiers |= egui::Modifiers::COMMAND,
                    "shift" => modifiers |= egui::Modifiers::SHIFT,
                    "alt" => modifiers |= egui::Modifiers::ALT,
                    _ => {}
                }
            }
            let key = match name {
                "left" => egui::Key::ArrowLeft,
                "right" => egui::Key::ArrowRight,
                "up" => egui::Key::ArrowUp,
                "down" => egui::Key::ArrowDown,
                "bs" => egui::Key::Backspace,
                "del" => egui::Key::Delete,
                "home" => egui::Key::Home,
                "end" => egui::Key::End,
                "enter" => egui::Key::Enter,
                "tab" => egui::Key::Tab,
                other => egui::Key::from_name(other).unwrap_or(egui::Key::Escape),
            };
            steps.push(Step::Events(vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }]));
        } else {
            let c = rest.chars().next().unwrap();
            steps.push(Step::Events(vec![egui::Event::Text(c.to_string())]));
            rest = &rest[c.len_utf8()..];
        }
    }
    steps
}

/// Minimal PNG writer (uncompressed deflate), so no image crate is needed.
fn write_png(path: &str, w: u32, h: u32, rgba: &[u8]) -> std::io::Result<()> {
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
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
