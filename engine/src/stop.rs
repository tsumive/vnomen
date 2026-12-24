//! Stopping a calculation that takes too long.
//!
//! Whoever starts a calculation runs it inside [`Stop::run`] and keeps the
//! [`Stop`]; [`Stop::stop`], from any thread, ends it soon after. The
//! evaluator asks [`requested`] at every step and gives up with an error, as do
//! the long loops that evaluate nothing (matrices, symbolic algebra); what they
//! return then is not used: a region that was not done when the stop came
//! says so instead of showing a result ([`crate::Worksheet::recalculate`]).

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The error of a region that was not calculated because of a stop.
pub const MESSAGE: &str = "stopped before this was calculated";

thread_local! {
    static CURRENT: RefCell<Option<Stop>> = const { RefCell::new(None) };
}

/// Ends the calculations run with it. Copies stop the same calculation.
#[derive(Debug, Clone, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    pub fn new() -> Self {
        Self::default()
    }

    /// Stops by itself after `limit`.
    pub fn after(limit: Duration) -> Self {
        let stop = Self::new();
        let flag = Arc::downgrade(&stop.0);
        std::thread::spawn(move || {
            std::thread::sleep(limit);
            // the calculation may be long done
            if let Some(flag) = flag.upgrade() {
                flag.store(true, Ordering::Relaxed);
            }
        });
        stop
    }

    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    /// Run `work` on this thread so that this can stop it.
    pub fn run<T>(&self, work: impl FnOnce() -> T) -> T {
        /// Puts back what was there, also when `work` panics.
        struct Restore(Option<Stop>);
        impl Drop for Restore {
            fn drop(&mut self) {
                CURRENT.with(|c| *c.borrow_mut() = self.0.take());
            }
        }
        let _restore = Restore(CURRENT.with(|c| c.borrow_mut().replace(self.clone())));
        work()
    }
}

/// Should the calculation on this thread end?
#[inline]
pub fn requested() -> bool {
    CURRENT.with(|c| c.borrow().as_ref().is_some_and(Stop::is_stopped))
}

/// [`requested`] as an error, for code that gives up with `?`.
#[inline]
pub fn check() -> Result<(), String> {
    if requested() {
        Err(MESSAGE.into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ResultKind, Worksheet};
    use std::time::Instant;

    /// Each would take minutes or more; all must end soon after the stop.
    #[test]
    fn long_calculations_stop() {
        let work = [
            // loops in loops, within the limit of each
            "f(n) := line(t := 0, for(k, 1..n, t := t + k), t)\nfor(j, 1..900000, f(900000)) =",
            "for(i := 0, i < 900000, i := i + 1, for(j := 0, j < 900000, j := j + 1, j)) =",
            "sum(sum(i*j, i, 1, 900000), j, 1, 900000) =",
            // exponential recursion
            "g(n) := if(n < 2, n, g(n - 1) + g(n - 2))\ng(60) =",
            // solvers around slow functions
            "h(x) := sum(x^k/k^2, k, 1, 900000)\nintegral(integral(h(x*y), x, 0, 0.9), y, 0, 0.9) =",
            "h(x) := sum(x^k/k^2, k, 1, 900000)\nsolve(h(x) - 0.3, x, 0, 0.9) =",
            "odesolve(sum(sin(k*t), k, 1, 900000), t, y, 0, 0, 1) =",
            // no evaluation inside
            "det(identity(1000)*2) =",
            "identity(1000)^64 =",
            "polyroots(1..20000) =",
            // symbolic
            "[a, b, c, d; b, c, d, a; c, d, a, b; d, a, b, c]^40 ->",
            "@surface sum(sin(k*x*y), k, 1, 900000) | -2, 2, -1, 1",
            "@plot sum(sin(k*x), k, 1, 900000) | -2, 2",
        ];
        // each on its own thread, so that the slowest one decides how long this takes
        let (tx, rx) = std::sync::mpsc::channel();
        for src in work {
            let tx = tx.clone();
            let run = move || {
                let mut ws = Worksheet::new();
                let lines = src.split('\n').chain(["1 + 1 ="]);
                for (i, line) in ["a_0 := 3"].into_iter().chain(lines).enumerate() {
                    let Some((form, plot)) = line.split_once(' ').filter(|p| p.0.starts_with('@'))
                    else {
                        ws.add_math(0.0, i as f32, line);
                        continue;
                    };
                    let mut spec = crate::worksheet::parse_plot_line(plot);
                    if form == "@surface" {
                        spec.set_form(crate::PlotForm::Surface);
                    }
                    ws.add_plot(0.0, i as f32, spec);
                }
                let stop = Stop::after(Duration::from_millis(300));
                let start = Instant::now();
                let r = stop.run(|| ws.recalculate());
                let _ = tx.send((src, start.elapsed(), r));
            };
            let t = std::thread::Builder::new().stack_size(64 << 20);
            t.spawn(run).unwrap();
        }
        let mut left = work.to_vec();
        while !left.is_empty() {
            let Ok((src, took, r)) = rx.recv_timeout(Duration::from_secs(20)) else {
                panic!("not stopped: {left:#?}");
            };
            left.retain(|w| *w != src);
            // what was done stays; the rest says that it was stopped
            assert_eq!(r[0].kind, ResultKind::Define, "{src}");
            let last = r.last().unwrap();
            assert_eq!(last.kind, ResultKind::Error, "{src} took only {took:?}");
            assert_eq!(last.error.as_ref().unwrap().message, MESSAGE, "{src}");
            assert!(took < Duration::from_secs(5), "{src}: {took:?}");
        }
    }

    #[test]
    fn a_long_script_opens() {
        let start = Instant::now();
        let ws = Worksheet::from_script("sum(sum(i*j, i, 1, 900000), j, 1, 900000) =\n1 + 1 =");
        assert_eq!(ws.regions.len(), 2);
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_stop_ends_with_its_calculation() {
        let stop = Stop::new();
        stop.stop();
        let ws = Worksheet::from_script("1 + 1 =");
        assert!(stop.run(|| ws.recalculate())[0].error.is_some());
        assert!(!requested());
        assert_eq!(ws.recalculate()[0].display.as_deref(), Some("2"));
    }
}
