//! Everything that moves, following the Fluent 2 motion principles: functional,
//! natural, consistent, appealing. One set of durations and curves for the
//! whole program, and the switch that turns motion off.
//!
//! Motion is only drawn. The worksheet, the results and the layout are final at
//! once; a region that glides is drawn a little way off its place until it gets
//! there. Typing never waits, a new action cuts a running animation short, and
//! frames are asked for only while something moves. The PDF is drawn without.
//!
//! `VNOMEN_MOTION=20` turns motion on in screenshot runs, 20 times slower, to
//! catch a picture half-way.

use std::collections::HashMap;
use std::fmt::Debug;
use std::hash::Hash;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use eframe::egui::{
    self, Color32, Context, Id, LayerId, Order, Pos2, Rect, Vec2, epaint::ClippedShape,
};
use engine::RegionResult;
use engine::axis::{Axes, Axis};
use engine::plot::PlotData;

// ── Fluent's durations, in seconds ──────────────────────────────────
/// Small things: hover, menus and windows that leave.
pub(crate) const FASTER: f32 = 0.10;
/// Fades: pages, tabs, menus.
pub(crate) const FAST: f32 = 0.15;
/// Dialogs, the File window.
pub(crate) const NORMAL: f32 = 0.20;

// ── the canvas: half of Fluent's times, so that work is never waited for ──
/// Regions that appear or leave, the page itself; the shortest glide.
pub(crate) const CANVAS_FADE: f32 = 0.075;
/// The longest a region glides; scrolling to a place.
const CANVAS_GLIDE: f32 = 0.15;
/// The axes of a plot.
const CANVAS_PLOT: f32 = 0.10;
/// Wheel zoom: how fast the page follows the wheel, per second.
pub(crate) const FOLLOW: f32 = 44.0;

// ── signals: nothing waits for them, and they must be seen ──
/// A result that has changed.
const MARK: f32 = 0.8;
/// "Here it is": the outline around a region gone to.
pub(crate) const PULSE: f32 = 1.6;

/// A cubic Bézier curve from (0, 0) to (1, 1), as in CSS.
pub(crate) struct Curve(f32, f32, f32, f32);

/// Fluent's "decelerate mid": what comes in starts fast and settles.
pub(crate) const ENTER: Curve = Curve(0.0, 0.0, 0.0, 1.0);
/// "Accelerate min": what leaves starts slowly.
pub(crate) const LEAVE: Curve = Curve(0.8, 0.0, 0.78, 1.0);
/// "Easy ease": what stays on the screen and changes its place.
pub(crate) const MOVE: Curve = Curve(0.33, 0.0, 0.67, 1.0);

impl Curve {
    pub(crate) fn at(&self, x: f32) -> f32 {
        if x <= 0.0 || x >= 1.0 {
            return x.clamp(0.0, 1.0);
        }
        let bezier = |a: f32, b: f32, t: f32| {
            let u = 1.0 - t;
            3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
        };
        // x(t) only grows: halve the interval
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..16 {
            let mid = (lo + hi) / 2.0;
            if bezier(self.0, self.2, mid) < x {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        bezier(self.1, self.3, (lo + hi) / 2.0)
    }
}

// ── on or off ───────────────────────────────────────────────────────
/// File → Settings → Animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mode {
    /// As the desktop's own setting says.
    #[default]
    System,
    On,
    Off,
}

impl Mode {
    pub(crate) const ALL: [Self; 3] = [Self::System, Self::On, Self::Off];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::System => "As the system says",
            Self::On => "On",
            Self::Off => "Off",
        }
    }
}

static MODE: AtomicU8 = AtomicU8::new(0);
static SYSTEM: AtomicBool = AtomicBool::new(true);

/// Screenshot and recording runs: still, unless `VNOMEN_MOTION` says how slow.
fn test_run() -> Option<f32> {
    static RUN: OnceLock<Option<f32>> = OnceLock::new();
    *RUN.get_or_init(|| {
        let slow = std::env::var("VNOMEN_MOTION")
            .ok()
            .and_then(|v| v.parse::<f32>().ok());
        let still = ["VNOMEN_SCREENSHOT", "VNOMEN_GIF"]
            .iter()
            .any(|v| std::env::var_os(v).is_some());
        slow.or(still.then_some(0.0))
    })
}

pub(crate) fn set_mode(mode: Mode) {
    MODE.store(mode as u8, Ordering::Relaxed);
}

pub(crate) fn on() -> bool {
    if let Some(slow) = test_run() {
        return slow > 0.0;
    }
    match MODE.load(Ordering::Relaxed) {
        1 => true,
        2 => false,
        _ => SYSTEM.load(Ordering::Relaxed),
    }
}

/// `duration` as it is to be shown: 0 with motion off.
pub(crate) fn time(duration: f32) -> f32 {
    if on() {
        duration * test_run().unwrap_or(1.0)
    } else {
        0.0
    }
}

/// Each frame, first: the desktop's setting (it may have changed while another
/// window was in front), and egui's own animations with the same durations.
pub(crate) fn begin_frame(ctx: &Context) {
    static ASKED: AtomicBool = AtomicBool::new(false);
    let back = ctx.input(|i| {
        i.events
            .iter()
            .any(|e| matches!(e, egui::Event::WindowFocused(true)))
    });
    if !ASKED.swap(true, Ordering::Relaxed) || back {
        ask_system();
    }
    let t = time(FAST);
    if ctx.global_style().animation_time != t {
        ctx.all_styles_mut(|s| {
            s.animation_time = t;
            s.scroll_animation = if t > 0.0 {
                egui::style::ScrollAnimation::default()
            } else {
                egui::style::ScrollAnimation::none()
            };
        });
    }
}

/// Windows: Settings → Accessibility → Visual effects → Animation effects.
#[cfg(windows)]
fn ask_system() {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    let mut shown = windows::core::BOOL(1);
    // SAFETY: this call writes one BOOL to the pointer, which outlives it.
    let asked = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut shown).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if asked.is_ok() {
        SYSTEM.store(shown.as_bool(), Ordering::Relaxed);
    }
}

/// GNOME's "Animation effects" and the Mac's "Reduce motion", asked for beside
/// the window. A desktop without the setting keeps motion.
#[cfg(not(windows))]
fn ask_system() {
    std::thread::spawn(|| {
        let (program, args, still) = if cfg!(target_os = "macos") {
            (
                "defaults",
                ["read", "com.apple.universalaccess", "reduceMotion"],
                "1",
            )
        } else {
            (
                "gsettings",
                ["get", "org.gnome.desktop.interface", "enable-animations"],
                "false",
            )
        };
        if let Ok(out) = std::process::Command::new(program).args(args).output()
            && out.status.success()
        {
            let answer = String::from_utf8_lossy(&out.stdout);
            SYSTEM.store(answer.trim() != still, Ordering::Relaxed);
        }
    });
}

// ── small helpers for controls and pages ────────────────────────────
/// How far (0 to 1) an animation of `duration` that began at `start` is.
/// Asks for the next frame while it runs.
pub(crate) fn progress(ctx: &Context, start: f64, duration: f32, curve: &Curve) -> f32 {
    let length = time(duration);
    let age = (ctx.input(|i| i.time) - start) as f32;
    if length <= 0.0 || age >= length {
        return 1.0;
    }
    ctx.request_repaint();
    curve.at(age / length)
}

/// 1 when `on`, 0 when not, and on its way between them after a change.
pub(crate) fn ramp(ctx: &Context, id: Id, on: bool, duration: f32) -> f32 {
    ctx.animate_bool_with_time_and_easing(id, on, time(duration), |x| MOVE.at(x))
}

/// 0 to 1 from the moment `what` came on the screen, or began to show another `key`.
pub(crate) fn appear(
    ctx: &Context,
    what: impl Hash + Debug,
    key: impl Hash + Debug,
    duration: f32,
) -> f32 {
    if !on() {
        return 1.0;
    }
    let id = Id::unique(("vnomen-appear", Id::unique(what)));
    let key = Id::unique(key);
    let (now, frame) = (ctx.input(|i| i.time), ctx.cumulative_frame_nr());
    let start = ctx.data_mut(|d| {
        let last: &mut (Id, f64, u64) = d.get_temp_mut_or(id, (key, now, frame));
        if last.0 != key || frame > last.2 + 1 {
            *last = (key, now, frame);
        }
        last.2 = frame;
        last.1
    });
    progress(ctx, start, duration, &ENTER)
}

/// The strength (1 to 0) of an outline that says "here". Steady without motion.
pub(crate) fn pulse(ctx: &Context, start: f64) -> Option<f32> {
    let age = (ctx.input(|i| i.time) - start) as f32;
    let length = PULSE * test_run().filter(|s| *s > 0.0).unwrap_or(1.0);
    if age >= length {
        return None;
    }
    if on() {
        ctx.request_repaint();
        Some((1.0 - age / length).powf(1.5))
    } else {
        ctx.request_repaint_after(std::time::Duration::from_secs_f32(length - age));
        Some(1.0)
    }
}

fn fade(shape: &mut egui::Shape, alpha: f32) {
    egui::epaint::shape_transform::adjust_colors(shape, move |c| {
        // a placeholder stands for a colour chosen later
        if *c != Color32::PLACEHOLDER {
            *c = c.gamma_multiply(alpha);
        }
    });
}

// ── the worksheet ───────────────────────────────────────────────────
/// A region (or section line) as last drawn.
#[derive(Clone, Copy)]
struct Placed {
    at: Vec2,
    /// Drawn this far from its place at `start`, and nearer every frame.
    off: Vec2,
    start: f64,
    duration: f32,
    born: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mark {
    Changed,
    Passed,
    Failed,
}

/// Shapes of something that is gone, fading out.
struct Leaving {
    shapes: Vec<ClippedShape>,
    start: f64,
    /// Where the page was, to go on moving with it.
    page: Pos2,
}

struct Scroll {
    from: f32,
    to: f32,
    start: f64,
}

struct PlotMove {
    from: Axes,
    to: Axes,
    start: f64,
    /// The curves drawn last, and those kept while the axes move.
    last: PlotData,
    old: Option<PlotData>,
}

/// The axes at `t` (0 to 1) of the way, even on their scales; `None` between a
/// linear and a log one, or when the second y-axis comes or goes.
fn between(a: &Axes, b: &Axes, t: f64) -> Option<Axes> {
    let axis = |a: &Axis, b: &Axis| {
        let mix = |p: f64, q: f64| {
            if a.log {
                (p.ln() + (q.ln() - p.ln()) * t).exp()
            } else {
                p + (q - p) * t
            }
        };
        (a.log == b.log).then(|| Axis {
            min: mix(a.min, b.min),
            max: mix(a.max, b.max),
            log: a.log,
        })
    };
    Some(Axes {
        x: axis(&a.x, &b.x)?,
        y: axis(&a.y, &b.y)?,
        y2: match (&a.y2, &b.y2) {
            (Some(a), Some(b)) => Some(axis(a, b)?),
            (None, None) => None,
            _ => return None,
        },
    })
}

/// More regions than this leaving at once just go.
const MOST_LEAVING: usize = 200;

#[derive(Default)]
pub(crate) struct Motion {
    /// Goes up with each worksheet opened: the page fades in once.
    pub sheet: u64,
    /// Just opened: everything is where it belongs, nothing is new.
    fresh: bool,
    results_fresh: bool,
    placed: HashMap<u64, Placed>,
    next: HashMap<u64, Placed>,
    lines: Vec<Placed>,
    /// Which shapes of the page's layer belong to which region, this frame.
    drawn: Vec<(u64, usize, usize)>,
    layer: Option<LayerId>,
    /// The selected regions' shapes, from the last frame: Cut takes them away
    /// before they are drawn again.
    selected: HashMap<u64, Vec<ClippedShape>>,
    leaving: Vec<Leaving>,
    /// The last result of each region that was not an error.
    seen: HashMap<u64, Seen>,
    marks: HashMap<u64, (f64, Mark)>,
    plots: HashMap<u64, PlotMove>,
    scroll: Option<Scroll>,
    /// Windows and menus on the screen, bottom to top, and those leaving it.
    layers: Vec<(LayerId, Vec<ClippedShape>)>,
    layers_leaving: Vec<Leaving>,
}

fn place(last: Option<&Placed>, at: Vec2, now: f64, held: bool, fresh: bool) -> Placed {
    let still = Placed {
        at,
        off: Vec2::ZERO,
        start: now,
        duration: 0.0,
        born: f64::NEG_INFINITY,
    };
    let Some(last) = last else {
        return if fresh || held {
            still
        } else {
            Placed { born: now, ..still }
        };
    };
    if fresh {
        return still;
    }
    if held {
        return Placed {
            born: last.born,
            ..still
        };
    }
    if (last.at - at).length_sq() < 0.01 {
        return Placed { at, ..*last };
    }
    // from where it is drawn now, also in the middle of another way
    let off = last.at + last.offset(now) - at;
    Placed {
        at,
        off,
        start: now,
        // a longer way takes longer, but not much
        duration: egui::lerp(CANVAS_FADE..=CANVAS_GLIDE, (off.length() / 400.0).min(1.0)),
        born: last.born,
    }
}

impl Placed {
    fn offset(&self, now: f64) -> Vec2 {
        let length = time(self.duration);
        let age = (now - self.start) as f32;
        if length <= 0.0 || age >= length {
            Vec2::ZERO
        } else {
            self.off * (1.0 - MOVE.at(age / length))
        }
    }

    fn opacity(&self, now: f64) -> f32 {
        let length = time(CANVAS_FADE);
        let age = (now - self.born) as f32;
        if length <= 0.0 || age >= length {
            1.0
        } else {
            ENTER.at(age / length)
        }
    }
}

impl Motion {
    /// Another worksheet: nothing of the last one moves on.
    pub(crate) fn new_sheet(&mut self) {
        *self = Self {
            sheet: self.sheet + 1,
            fresh: true,
            results_fresh: true,
            layers: std::mem::take(&mut self.layers),
            layers_leaving: std::mem::take(&mut self.layers_leaving),
            ..Self::default()
        };
    }

    // ── regions ──
    /// Before the regions are drawn: those that are gone, fading out.
    pub(crate) fn begin_regions(&mut self, ctx: &Context, layer: LayerId, page: Pos2) {
        self.drawn.clear();
        self.next.clear();
        self.layer = Some(layer);
        for l in &self.leaving {
            let alpha = 1.0 - progress(ctx, l.start, CANVAS_FADE, &LEAVE);
            ctx.graphics_mut(|g| {
                let list = g.entry(layer);
                for s in &l.shapes {
                    let mut shape = s.shape.clone();
                    shape.translate(page - l.page);
                    fade(&mut shape, alpha);
                    list.add(s.clip_rect, shape);
                }
            });
        }
        self.leaving
            .retain(|l| progress(ctx, l.start, CANVAS_FADE, &LEAVE) < 1.0);
    }

    /// Region `id` belongs at `at`: how far from it to draw it now, and how
    /// opaque. `held`: it follows the mouse or is typed in, and never waits.
    pub(crate) fn region(&mut self, ctx: &Context, id: u64, at: Vec2, held: bool) -> (Vec2, f32) {
        let now = ctx.input(|i| i.time);
        let p = place(self.placed.get(&id), at, now, held || !on(), self.fresh);
        self.next.insert(id, p);
        let (off, alpha) = (p.offset(now), p.opacity(now));
        if off != Vec2::ZERO || alpha < 1.0 {
            ctx.request_repaint();
        }
        (off, alpha)
    }

    /// The shapes of the page's layer from `from` on belong to region `id`.
    pub(crate) fn region_drawn(&mut self, id: u64, from: usize, to: usize) {
        self.drawn.push((id, from, to));
    }

    pub(crate) fn end_regions(&mut self) {
        self.placed = std::mem::take(&mut self.next);
        self.plots.retain(|id, _| self.placed.contains_key(id));
        self.fresh = false;
    }

    /// Section lines at the heights `tops`: where to draw them now.
    pub(crate) fn section_lines(&mut self, ctx: &Context, tops: &mut [f32], held: bool) {
        let now = ctx.input(|i| i.time);
        // a section more or less: the numbers mean other lines now
        let known = self.lines.len() == tops.len() && !self.fresh;
        let lines: Vec<Placed> = tops
            .iter()
            .enumerate()
            .map(|(i, y)| {
                let last = self.lines.get(i).filter(|_| known);
                place(last, Vec2::new(0.0, *y), now, held || !on(), !known)
            })
            .collect();
        for (y, p) in tops.iter_mut().zip(&lines) {
            *y += p.offset(now).y;
        }
        self.lines = lines;
    }

    // ── results ──
    /// The page has new results: mark what is different from the last ones.
    /// An error in between (a formula half typed) does not count.
    pub(crate) fn results(&mut self, new: &HashMap<u64, RegionResult>, now: f64) {
        let fresh = std::mem::take(&mut self.results_fresh) || !on();
        self.seen.retain(|id, _| new.contains_key(id));
        for (id, r) in new {
            let Some(seen) = Seen::of(r) else { continue };
            let mark = self.seen.get(id).and_then(|old| old.mark(&seen));
            self.seen.insert(*id, seen);
            if let Some(mark) = mark.filter(|_| !fresh) {
                // typing changes a result with every key: no new start each time
                let start = match self.marks.get(id) {
                    Some((t, m)) if *m == mark && now - t < f64::from(MARK) => t.max(now - 0.3),
                    _ => now,
                };
                self.marks.insert(*id, (start, mark));
            }
        }
    }

    /// The mark on region `id` and its strength.
    pub(crate) fn mark(&mut self, ctx: &Context, id: u64) -> Option<(Mark, f32)> {
        let (start, mark) = *self.marks.get(&id)?;
        let left = 1.0 - progress(ctx, start, MARK, &MOVE);
        if left <= 0.0 {
            self.marks.remove(&id);
            return None;
        }
        Some((mark, left))
    }

    // ── plots ──
    /// Plot `id` has the axes `to`: the ones to draw now, while they are on
    /// their way there, and the curves to draw with them if not the new ones.
    /// `held`: they follow the mouse.
    pub(crate) fn plot(
        &mut self,
        ctx: &Context,
        id: u64,
        to: &Axes,
        data: &PlotData,
        held: bool,
    ) -> Option<(Axes, Option<PlotData>)> {
        let now = ctx.input(|i| i.time);
        let p = self.plots.entry(id).or_insert_with(|| PlotMove {
            from: *to,
            to: *to,
            start: f64::NEG_INFINITY,
            last: data.clone(),
            old: None,
        });
        if p.to != *to {
            let t = progress(ctx, p.start, CANVAS_PLOT, &ENTER) as f64;
            let shown = between(&p.from, &p.to, t).unwrap_or(p.to);
            // zooming in: the new curves end at the new edges, the old ones go on
            let wider = (shown.x.min < to.x.min || shown.x.max > to.x.max) && p.to.x != to.x;
            if wider {
                p.old = Some(p.last.clone());
            }
            (p.from, p.to, p.start) = (shown, *to, now);
        }
        if p.last != *data {
            p.last = data.clone();
        }
        let t = progress(ctx, p.start, CANVAS_PLOT, &ENTER) as f64;
        let shown = between(&p.from, &p.to, t).filter(|_| t < 1.0 && !held && on());
        if shown.is_none() {
            (p.from, p.start, p.old) = (p.to, f64::NEG_INFINITY, None);
        }
        let same = |o: &&PlotData| {
            o.traces.len() == data.traces.len()
                && o.traces
                    .iter()
                    .zip(&data.traces)
                    .all(|(a, b)| a.label == b.label)
        };
        shown.map(|s| (s, p.old.as_ref().filter(same).cloned()))
    }

    // ── scrolling ──
    /// Go to `to` (`None`: go on). Returns where the page is to be scrolled now.
    pub(crate) fn scroll(&mut self, ctx: &Context, now_at: f32, to: Option<f32>) -> Option<f32> {
        if let Some(to) = to {
            if !on() || self.fresh || (to - now_at).abs() < 1.0 {
                self.scroll = None;
                return Some(to);
            }
            self.scroll = Some(Scroll {
                from: now_at,
                to,
                start: ctx.input(|i| i.time),
            });
        }
        let s = self.scroll.as_ref()?;
        // the user scrolls: theirs counts
        if to.is_none()
            && ctx.input(|i| i.smooth_scroll_delta != Vec2::ZERO || i.pointer.any_pressed())
        {
            self.scroll = None;
            return None;
        }
        let t = progress(ctx, s.start, CANVAS_GLIDE, &MOVE);
        let y = egui::lerp(s.from..=s.to, t);
        if t >= 1.0 {
            self.scroll = None;
        }
        Some(y)
    }

    // ── the end of the frame ──
    /// After everything is drawn and done: what has gone since fades out.
    /// `there`: is this region still on the worksheet?
    pub(crate) fn end_frame(
        &mut self,
        ctx: &Context,
        page: Pos2,
        selection: &[u64],
        there: impl Fn(u64) -> bool,
    ) {
        if !on() {
            self.leaving.clear();
            self.selected.clear();
            self.layers.clear();
            self.layers_leaving.clear();
            return;
        }
        let now = ctx.input(|i| i.time);
        let copy = |drawn: &(u64, usize, usize)| -> Vec<ClippedShape> {
            let Some(layer) = self.layer else {
                return Vec::new();
            };
            ctx.graphics(|g| {
                g.get(layer).map_or_else(Vec::new, |l| {
                    l.all_entries()
                        .skip(drawn.1)
                        .take(drawn.2.saturating_sub(drawn.1))
                        .cloned()
                        .collect()
                })
            })
        };
        if !self.fresh {
            let mut shapes: Vec<ClippedShape> = Vec::new();
            let gone: Vec<_> = self.drawn.iter().filter(|d| !there(d.0)).collect();
            if gone.len() <= MOST_LEAVING {
                shapes.extend(gone.into_iter().flat_map(copy));
            }
            // cut before it was drawn: as it was in the last frame
            for (id, s) in &mut self.selected {
                if !there(*id) && !self.drawn.iter().any(|d| d.0 == *id) {
                    shapes.append(s);
                }
            }
            if !shapes.is_empty() {
                self.leaving.push(Leaving {
                    shapes,
                    start: now,
                    page,
                });
            }
        }
        self.selected = if selection.len() <= MOST_LEAVING {
            self.drawn
                .iter()
                .filter(|d| selection.contains(&d.0) && there(d.0))
                .map(|d| (d.0, copy(d)))
                .collect()
        } else {
            HashMap::new()
        };
        self.drawn.clear();
        self.marks.retain(|id, _| there(*id));
        self.end_layers(ctx, now);
        if !self.leaving.is_empty() || !self.marks.is_empty() {
            ctx.request_repaint();
        }
    }

    /// Windows, dialogs and menus fade in by themselves (egui); this fades out
    /// those that were there in the last frame. Tooltips just go, and so does the
    /// suggestion list: it comes and goes while typing.
    fn end_layers(&mut self, ctx: &Context, now: f64) {
        let order: Vec<LayerId> = ctx.memory(|m| {
            let typing = ["vnomen-complete", "vnomen-complete-detail"].map(Id::unique);
            m.layer_ids()
                .filter(|l| !typing.contains(&l.id))
                .filter(|l| matches!(l.order, Order::Middle | Order::Foreground))
                .collect()
        });
        let layers: Vec<(LayerId, Vec<ClippedShape>)> = ctx.graphics(|g| {
            order
                .into_iter()
                .filter_map(|l| {
                    let shapes: Vec<_> = g.get(l)?.all_entries().cloned().collect();
                    (!shapes.is_empty()).then_some((l, shapes))
                })
                .collect()
        });
        for (layer, shapes) in std::mem::take(&mut self.layers) {
            if !layers.iter().any(|(l, _)| *l == layer) {
                self.layers_leaving.push(Leaving {
                    shapes,
                    start: now,
                    page: Pos2::ZERO,
                });
            }
        }
        self.layers = layers;
        let painter = ctx.layer_painter(LayerId::new(
            Order::Foreground,
            Id::unique("vnomen-leaving"),
        ));
        self.layers_leaving.retain(|l| {
            let alpha = 1.0 - progress(ctx, l.start, FASTER, &LEAVE);
            for s in l.shapes.iter().filter(|_| alpha > 0.0) {
                let mut shape = s.shape.clone();
                fade(&mut shape, alpha);
                painter.with_clip_rect(s.clip_rect).add(shape);
            }
            alpha > 0.0
        });
    }
}

/// What can be seen of a result.
struct Seen {
    display: Option<String>,
    checks: usize,
    failed: usize,
}

impl Seen {
    fn of(r: &RegionResult) -> Option<Self> {
        (r.kind != engine::ResultKind::Error).then(|| Self {
            display: (r.kind == engine::ResultKind::Eval).then(|| format!("{:?}", r.display)),
            checks: r.checks(),
            failed: r.failed_checks(),
        })
    }

    /// How `new` differs from this.
    fn mark(&self, new: &Self) -> Option<Mark> {
        if self.checks > 0 && new.checks > 0 && self.failed != new.failed {
            return Some(if new.failed > self.failed {
                Mark::Failed
            } else {
                Mark::Passed
            });
        }
        (self.display.is_some() && new.display.is_some() && self.display != new.display)
            .then_some(Mark::Changed)
    }
}

/// Draw `mark` on a region's box.
pub(crate) fn paint_mark(painter: &egui::Painter, rect: Rect, (mark, left): (Mark, f32)) {
    let color = match mark {
        Mark::Changed => crate::palette::accent(),
        Mark::Passed => crate::palette::verdict(true),
        Mark::Failed => crate::palette::verdict(false),
    };
    painter.rect_filled(rect, 3, color.gamma_multiply(0.14 * left));
    if mark == Mark::Failed {
        painter.rect_stroke(
            rect.expand(2.0),
            4,
            egui::Stroke::new(2.0, color.gamma_multiply(left)),
            egui::StrokeKind::Outside,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_start_and_end_where_they_should() {
        for c in [ENTER, LEAVE, MOVE] {
            assert_eq!(
                (c.at(-1.0), c.at(0.0), c.at(1.0), c.at(2.0)),
                (0.0, 0.0, 1.0, 1.0)
            );
            let mut last = 0.0;
            for k in 1..=100 {
                let y = c.at(k as f32 / 100.0);
                assert!(y >= last - 1e-4 && y <= 1.0 + 1e-4, "{k}: {y} after {last}");
                last = y;
            }
        }
        // in: fast first. Out: slow first. Moving: the same both ways
        assert!(ENTER.at(0.3) > 0.6 && LEAVE.at(0.3) < 0.2);
        assert!((MOVE.at(0.5) - 0.5).abs() < 0.01);
    }

    #[test]
    fn a_region_glides_from_where_it_is_drawn() {
        set_mode(Mode::On);
        let (a, b, c) = (Vec2::ZERO, Vec2::new(0.0, 100.0), Vec2::new(50.0, 100.0));
        let first = place(None, a, 0.0, false, true);
        assert_eq!((first.offset(0.0), first.opacity(0.0)), (Vec2::ZERO, 1.0));
        // moved: drawn at the old place first, at the new one in the end
        let down = place(Some(&first), b, 1.0, false, false);
        assert_eq!(b + down.offset(1.0), a);
        assert_eq!(down.offset(1.0 + f64::from(CANVAS_GLIDE)), Vec2::ZERO);
        // sent elsewhere half-way: no jump
        let half = 1.0 + f64::from(down.duration) / 2.0;
        let seen = b + down.offset(half);
        let turn = place(Some(&down), c, half, false, false);
        assert!((c + turn.offset(half) - seen).length() < 0.01);
        // under the mouse, or being typed in: at its place at once
        assert_eq!(
            place(Some(&down), c, half, true, false).offset(half),
            Vec2::ZERO
        );
        // a new one fades in
        let new = place(None, a, 5.0, false, false);
        assert_eq!((new.opacity(5.0), new.opacity(6.0)), (0.0, 1.0));
        set_mode(Mode::Off);
        assert_eq!((down.offset(1.0), new.opacity(5.0)), (Vec2::ZERO, 1.0));
        set_mode(Mode::System);
    }

    #[test]
    fn axes_move_evenly_on_their_scales() {
        let axes = |min, max, log| Axes {
            x: Axis { min, max, log },
            y: Axis {
                min: 0.0,
                max: 1.0,
                log: false,
            },
            y2: None,
        };
        let half = between(&axes(0.0, 10.0, false), &axes(4.0, 6.0, false), 0.5).unwrap();
        assert_eq!((half.x.min, half.x.max), (2.0, 8.0));
        let half = between(&axes(1.0, 100.0, true), &axes(100.0, 1e4, true), 0.5).unwrap();
        assert!((half.x.min - 10.0).abs() < 1e-9 && (half.x.max - 1000.0).abs() < 1e-6);
        assert!(between(&axes(1.0, 9.0, true), &axes(1.0, 9.0, false), 0.5).is_none());
    }

    #[test]
    fn only_results_that_look_different_are_marked() {
        let run = |s: &str| -> HashMap<u64, RegionResult> {
            engine::Worksheet::from_script(s)
                .recalculate()
                .into_iter()
                .map(|r| (r.id, r))
                .collect()
        };
        let sheet = |a: &str| run(&format!("{a}\na =\na <= 2 =\n7 ="));
        set_mode(Mode::On);
        let mut m = Motion {
            results_fresh: true,
            ..Motion::default()
        };
        m.results(&sheet("a := 1"), 0.0);
        assert!(m.marks.is_empty(), "opened: nothing is new");
        m.results(&sheet("a := 1"), 1.0);
        m.results(&sheet("a := 1 +"), 2.0);
        assert!(m.marks.is_empty(), "the same, and half typed");
        m.results(&sheet("a := 1 + 2"), 3.0);
        let mut marks: Vec<_> = m.marks.iter().map(|(id, (_, k))| (*id, *k)).collect();
        marks.sort_by_key(|m| m.0);
        let kinds: Vec<Mark> = marks.iter().map(|m| m.1).collect();
        assert_eq!(kinds, [Mark::Changed, Mark::Failed]);
        set_mode(Mode::System);
    }
}
