//! Work that takes a while, and how the window shows it: after 100 ms the
//! canvas turns grey (and takes no clicks), and the status bar names the work
//! with a moving bar (no percentage).
//!
//! - Recalculation runs on a worker thread. When it is done within 100 ms
//!   the results are used at once, as if it had run in place; otherwise they
//!   arrive in a later frame while the window keeps drawing.
//! - After a second the calculation can be stopped, with a button beside the bar
//!   or Esc. What was calculated by then stays. A new calculation stops the one before.
//! - Work that has to run on the window's thread (drawing the PDF, opening a
//!   file, pasting a picture) is timed. Once a kind of work has taken over
//!   100 ms, the next time the grey canvas and its name are shown first and the
//!   work runs in the frame after (the window cannot draw while it runs).

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Color32, CursorIcon, Id, Key, LayerId, Modifiers, Order, Rect, Sense, Ui, vec2,
};
use engine::{RegionResult, Stop};

use crate::VnomenApp;

/// Longer than this, work is shown as loading.
pub(crate) const SLOW: Duration = Duration::from_millis(100);

/// Longer than this, a calculation can be stopped. Not from the start: Esc
/// pressed to finish typing would hit a calculation about to be done.
const STOPPABLE: Duration = Duration::from_secs(1);

/// Slow work run on the window's thread.
type Work = Box<dyn FnOnce(&mut VnomenApp, &egui::Context)>;

/// A recalculation on a worker thread.
pub(crate) struct CalcJob {
    rx: Receiver<Vec<RegionResult>>,
    started: Instant,
    stop: Stop,
}

impl Drop for CalcJob {
    /// Nobody waits for its results any more: it must not go on in the background.
    fn drop(&mut self) {
        self.stop.stop();
    }
}

/// Work waiting for the frame after the loading look has been drawn.
pub(crate) struct Deferred {
    key: &'static str,
    label: String,
    since: Instant,
    /// Frames drawn since it was asked for (it runs once one has been shown).
    frames: u32,
    run: Work,
}

impl VnomenApp {
    /// Recalculate on a worker thread; wait up to [`SLOW`] for it.
    pub(crate) fn recalculate(&mut self) {
        let started = Instant::now();
        self.ws.strict_names = self.prefs.strict_names;
        self.dirty = false;
        // its results would be out of date
        self.calc_job = None;
        let ws = self.ws.clone();
        let (tx, rx) = mpsc::channel();
        let stop = Stop::new();
        let job = stop.clone();
        let spawned = std::thread::Builder::new()
            .name("recalculate".into())
            .stack_size(16 << 20)
            .spawn(move || {
                let _ = tx.send(job.run(|| ws.recalculate()));
            });
        if spawned.is_err() {
            // no thread to be had: work here
            let results = self.ws.recalculate();
            self.use_results(results, started);
            return;
        }
        // screenshots and printing from the command line want the results now
        // (VNOMEN_ASYNC=1: as in the window, to see the loading look)
        let wait = if self.shot.is_some() && std::env::var_os("VNOMEN_ASYNC").is_none() {
            Duration::from_secs(600)
        } else {
            SLOW
        };
        match rx.recv_timeout(wait) {
            Ok(results) => self.use_results(results, started),
            Err(RecvTimeoutError::Timeout) => self.calc_job = Some(CalcJob { rx, started, stop }),
            Err(RecvTimeoutError::Disconnected) => self.calc_failed(),
        }
    }

    fn use_results(&mut self, results: Vec<RegionResult>, started: Instant) {
        self.results = results.into_iter().map(|r| (r.id, r)).collect();
        self.motion.results(&self.results, self.frame_time);
        self.relayout = true;
        self.calc_time_ms = started.elapsed().as_secs_f64() * 1000.0;
    }

    /// Can the running calculation be stopped (by now)?
    pub(crate) fn can_stop(&self) -> bool {
        self.calc_job
            .as_ref()
            .is_some_and(|j| j.started.elapsed() >= STOPPABLE && !j.stop.is_stopped())
    }

    /// End the running calculation; its results come in a moment later.
    pub(crate) fn stop_calculation(&mut self) {
        if let Some(job) = &self.calc_job {
            job.stop.stop();
        }
    }

    /// The results for an export, calculated anew if they are out of date.
    /// `None` while a calculation runs: the window would stand still for it.
    pub(crate) fn results_for_export(&mut self) -> Option<Vec<RegionResult>> {
        if self.dirty {
            self.recalculate();
        }
        if self.calc_job.is_some() {
            self.status = "Still calculating — export again when it is done, or stop it".into();
            return None;
        }
        let order = self.ws.evaluation_order();
        Some(
            order
                .iter()
                .filter_map(|id| self.results.get(id).cloned())
                .collect(),
        )
    }

    fn calc_failed(&mut self) {
        self.calc_job = None;
        self.status =
            "The calculation stopped with an internal error (the results shown are from before)"
                .into();
    }

    /// Each frame: pick up a finished recalculation; run deferred work once
    /// the loading look has been on screen.
    pub(crate) fn busy_tick(&mut self, ctx: &egui::Context) {
        if self.can_stop()
            && self.top_dialog().is_none()
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.stop_calculation();
        }
        if let Some(job) = &self.calc_job {
            match job.rx.try_recv() {
                Ok(results) => {
                    let (started, stopped) = (job.started, job.stop.is_stopped());
                    self.calc_job = None;
                    self.use_results(results, started);
                    if stopped {
                        self.status = "Calculation stopped — F9 calculates again".into();
                    }
                }
                Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(16)),
                Err(TryRecvError::Disconnected) => self.calc_failed(),
            }
        }
        if let Some(d) = &mut self.deferred {
            if d.frames >= 2 {
                let d = self.deferred.take().expect("checked above");
                self.time_slow(d.key, ctx, d.run);
            } else {
                d.frames += 1;
                ctx.request_repaint();
            }
        }
    }

    /// Run `work` (on this thread). When this kind of work (`key`) took over
    /// [`SLOW`] last time, the loading look is drawn first and it runs a frame
    /// later.
    pub(crate) fn run_slow(
        &mut self,
        key: &'static str,
        label: impl Into<String>,
        work: impl FnOnce(&mut Self, &egui::Context) + 'static,
        ctx: &egui::Context,
    ) {
        let slow = self
            .slow_ms
            .get(key)
            .is_some_and(|ms| *ms > SLOW.as_secs_f64() * 1000.0);
        if slow && self.deferred.is_none() {
            self.deferred = Some(Deferred {
                key,
                label: label.into(),
                since: Instant::now() - SLOW,
                frames: 0,
                run: Box::new(work),
            });
            ctx.request_repaint();
        } else {
            self.time_slow(key, ctx, Box::new(work));
        }
    }

    fn time_slow(&mut self, key: &'static str, ctx: &egui::Context, work: Work) {
        let t = Instant::now();
        work(self, ctx);
        self.slow_ms.insert(key, t.elapsed().as_secs_f64() * 1000.0);
    }

    /// What is loading, once it has taken longer than [`SLOW`].
    pub(crate) fn busy(&self) -> Option<String> {
        if let Some(d) = &self.deferred
            && d.since.elapsed() >= SLOW
        {
            return Some(d.label.clone());
        }
        self.calc_job
            .as_ref()
            .filter(|j| j.started.elapsed() >= SLOW)
            .map(|_| "Calculating…".to_string())
    }

    /// Grey over the canvas while something loads; it takes the clicks.
    /// It lies right on the page (`page_layer`), below every window: as a
    /// foreground layer it covered About or Variables & units, when open, while
    /// a slow calculation ran.
    pub(crate) fn busy_overlay(&self, ctx: &egui::Context, canvas: Rect, page_layer: LayerId) {
        if self.busy().is_none() {
            return;
        }
        let id = Id::unique("vnomen-busy");
        ctx.set_sublayer(page_layer, LayerId::new(Order::Background, id));
        egui::Area::new(id)
            .order(Order::Background)
            .fixed_pos(canvas.min)
            .interactable(true)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(canvas.size(), Sense::click_and_drag());
                let grey = if ui.visuals().dark_mode {
                    Color32::from_black_alpha(120)
                } else {
                    Color32::from_gray(128).gamma_multiply(0.45)
                };
                ui.painter().rect_filled(rect, 0, grey);
                resp.on_hover_cursor(CursorIcon::Progress);
            });
    }
}

/// A bar with a block sliding across it: something is loading, not how much.
pub(crate) fn loading_bar(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(110.0, 6.0), Sense::hover());
    let v = ui.visuals();
    ui.painter().rect_filled(rect, 3, v.extreme_bg_color);
    let t = (ui.input(|i| i.time) * 0.9).fract() as f32;
    let w = rect.width() * 0.35;
    // from just off the left end to just off the right end
    let x0 = rect.left() - w + t * (rect.width() + w);
    let block = Rect::from_min_max(
        egui::pos2(x0.max(rect.left()), rect.top()),
        egui::pos2((x0 + w).min(rect.right()), rect.bottom()),
    );
    if block.width() > 0.0 {
        ui.painter().rect_filled(block, 3, v.selection.bg_fill);
    }
    ui.painter().rect_stroke(
        rect,
        3,
        egui::Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color),
        egui::StrokeKind::Inside,
    );
    ui.ctx().request_repaint();
}
