use super::{END_SLOP, Log};
use std::time::{Duration, Instant};

const QUIET_TIME: Duration = Duration::from_millis(150);
const QUIET_FRAMES: u8 = 3;
const FOLD_ZONE_PER_PIXEL: f64 = 2.;
const VISIBLE_CORRECTION: f64 = 1.;

#[derive(Default)]
pub(super) struct Motion {
    active: Option<Instant>,
    held: bool,
    quiet: u8,
}

impl Log {
    pub fn is_scrolling(&self) -> bool {
        self.motion.active.is_some()
    }

    pub fn pointer(&mut self, down: bool, now: Instant) {
        if self.motion.held == down {
            return;
        }
        self.motion.held = down;
        self.activity(now);
    }

    fn activity(&mut self, now: Instant) {
        self.release();
        self.motion.active = Some(now);
        self.motion.quiet = 0;
        self.paging.retry();
    }

    /// GPUI supplies momentum as additional scroll deltas. Positive is toward history.
    pub fn scroll(&mut self, delta: f64, now: Instant) {
        if !delta.is_finite() {
            return;
        }
        self.activity(now);
        let before = self.offset;
        self.offset = (before + delta).clamp(0., self.max_offset());
        self.last_delta = self.offset - before;
        let zone = self.height + FOLD_ZONE_PER_PIXEL * self.shift.abs();
        if self.offset < before && self.offset < zone {
            // Consume at most one extra pixel per pixel scrolled, avoiding a false bottom.
            let step = before - self.offset;
            let folded = self.shift * self.offset / before.min(zone);
            self.shift += (folded - self.shift).clamp(-step, step);
        }
    }

    /// Tick once per frame while scrolling. A resting finger suspends commits indefinitely.
    pub fn frame(&mut self, now: Instant) {
        let Some(last) = self.motion.active else {
            return;
        };
        let blocked = self.offset <= END_SLOP && self.shift.abs() >= VISIBLE_CORRECTION;
        if self.motion.held || (!blocked && now.duration_since(last) < QUIET_TIME) {
            return;
        }
        self.motion.quiet += 1;
        if self.motion.quiet < QUIET_FRAMES {
            return;
        }
        self.motion.active = None;
        self.relayout(|s| {
            s.rows.calibrate();
            true
        });
    }
}
