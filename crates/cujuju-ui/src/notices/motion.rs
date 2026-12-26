use super::*;
use gpui::{Pixels, Size, px, size};

const MORPH: Duration = Duration::from_millis(320);
const OPEN: (f32, f32) = (340., 52.);
const CHIP: (f32, f32) = (200., 26.);
const LIP: (f32, f32) = (120., 8.);

#[derive(Default)]
pub(super) struct Morph {
    from: (f32, f32),
    to: (f32, f32),
    start: Option<Instant>,
}

impl Morph {
    pub fn update(&mut self, shape: Drip, time: Instant, immediate: bool) -> Option<Duration> {
        let target = match shape {
            Drip::Open => OPEN,
            Drip::Chip => CHIP,
            Drip::Lip => LIP,
            Drip::Hidden => (0., 0.),
        };
        if target != self.to {
            self.from = self.current(time);
            self.to = target;
            self.start = Some(time);
        }
        let left = MORPH.saturating_sub(time.duration_since(self.start?));
        if immediate || left.is_zero() {
            self.start = None;
            None
        } else {
            Some(left)
        }
    }

    #[cfg(test)]
    pub fn moving(&self) -> bool {
        self.start.is_some()
    }

    fn current(&self, time: Instant) -> (f32, f32) {
        let Some(start) = self.start else {
            return self.to;
        };
        let remaining = (1. - time.duration_since(start).as_secs_f32() / MORPH.as_secs_f32())
            .clamp(0., 1.)
            .powi(3);
        let blend = |a: f32, b: f32| b + (a - b) * remaining;
        (blend(self.from.0, self.to.0), blend(self.from.1, self.to.1))
    }
    pub fn sample(&self, time: Instant, w: &Window) -> Size<Pixels> {
        if self.start.is_some() {
            w.request_animation_frame();
        }
        let (width, height) = self.current(time);
        size(px(width), px(height))
    }
    /// Keep the old frame while shrinking to avoid clipping the transition.
    pub fn frame(&self) -> (f32, f32) {
        if self.start.is_some() && self.from.0 > self.to.0 {
            self.from
        } else {
            self.to
        }
    }
    pub fn visible(&self) -> bool {
        self.frame().0 > 0.
    }
}
