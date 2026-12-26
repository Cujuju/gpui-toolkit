use super::Rect;
use std::time::{Duration, Instant};

/// Pointer positions may be rounded, so an aim gets one pixel of slack.
const ROUNDING: f32 = 1.;
/// An unhurried pointer covers this distance each second.
const POINTER_SPEED: f32 = 200.;

/// The area a pointer may cross while it travels from a trigger to its flyout.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Aim {
    apex: (f32, f32),
    base_x: f32,
    base: (f32, f32),
    expires: Instant,
}

impl Aim {
    fn new(exit: (f32, f32), flyout: Rect, now: Instant) -> Option<Self> {
        let (base_x, direction) = if exit.0 < flyout.left {
            (flyout.left, 1.)
        } else if exit.0 > flyout.right() {
            (flyout.right(), -1.)
        } else {
            return None;
        };
        let reach = |corner: f32| (base_x - exit.0).hypot(corner - exit.1);
        let distance = reach(flyout.top).max(reach(flyout.bottom()));
        Some(Self {
            apex: (exit.0 - direction * ROUNDING, exit.1),
            base_x,
            base: (flyout.top, flyout.bottom()),
            expires: now + Duration::from_secs_f32(distance / POINTER_SPEED),
        })
    }

    fn contains(&self, (x, y): (f32, f32)) -> bool {
        let t = (x - self.apex.0) / (self.base_x - self.apex.0);
        let top = self.apex.1 - ROUNDING;
        let bottom = self.apex.1 + ROUNDING;
        (0. ..=1.).contains(&t)
            && y >= top + t * (self.base.0 - top)
            && y <= bottom + t * (self.base.1 - bottom)
    }
}

/// One pointer move, described from the point of view of a single menu level.
#[derive(Clone, Copy, Debug)]
pub struct PointerSample {
    pub position: (f32, f32),
    /// The enabled submenu row under the pointer.
    pub trigger: Option<usize>,
    pub over_menu: bool,
    pub over_flyout: bool,
    /// The open flyout, once it has been placed.
    pub flyout: Option<Rect>,
    pub now: Instant,
}

/// Chooses the open submenu of one menu level. A pointer heading for the flyout may cross
/// sibling rows without switching to them.
#[derive(Clone, Copy, Debug, Default)]
pub struct SubmenuHover {
    active: Option<usize>,
    waiting: Option<usize>,
    inside: Option<(usize, (f32, f32))>,
    aim: Option<Aim>,
}

impl SubmenuHover {
    pub fn active(&self) -> Option<usize> {
        self.active
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.aim.map(|aim| aim.expires)
    }

    /// Opens a row by click or keyboard, or closes with `None`.
    pub fn set(&mut self, row: Option<usize>) {
        self.active = row;
        self.waiting = None;
        self.aim = None;
    }

    pub fn pointer_moved(&mut self, sample: PointerSample) {
        let left = self
            .inside
            .take()
            .filter(|(row, _)| sample.trigger != Some(*row));
        self.inside = sample.trigger.map(|row| (row, sample.position));

        if let Some((row, exit)) = left
            && self.active == Some(row)
            && self.aim.is_none()
            && !sample.over_flyout
        {
            // Without a corridor to follow, the checks below close or switch at once.
            self.aim = sample
                .flyout
                .and_then(|flyout| Aim::new(exit, flyout, sample.now));
            if self.aim.is_none() {
                self.active = None;
            }
        }

        if let Some(aim) = self.aim {
            if sample.over_flyout || (sample.trigger.is_some() && sample.trigger == self.active) {
                self.set(self.active);
            } else if sample.now < aim.expires && aim.contains(sample.position) {
                self.waiting = sample.trigger;
            } else {
                self.set(sample.trigger);
            }
        } else if sample.trigger.is_some() || sample.over_menu {
            self.set(sample.trigger);
        }
    }

    /// Ends an aim whose pointer stopped on the way. A waiting sibling opens instead.
    pub fn tick(&mut self, now: Instant) {
        if self.aim.is_some_and(|aim| aim.expires <= now) {
            self.set(self.waiting);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLYOUT: Rect = Rect {
        left: 200.,
        top: 100.,
        width: 150.,
        height: 200.,
    };

    fn sample(position: (f32, f32), trigger: Option<usize>, now: Instant) -> PointerSample {
        PointerSample {
            position,
            trigger,
            over_menu: position.0 < FLYOUT.left,
            over_flyout: position.0 >= FLYOUT.left,
            flyout: Some(FLYOUT),
            now,
        }
    }

    fn opened(now: Instant) -> SubmenuHover {
        let mut hover = SubmenuHover::default();
        hover.pointer_moved(sample((150., 110.), Some(1), now));
        assert_eq!(hover.active(), Some(1));
        hover
    }

    #[test]
    fn diagonal_travel_crosses_a_sibling_without_switching() {
        let now = Instant::now();
        let mut hover = opened(now);
        hover.pointer_moved(sample((170., 135.), Some(2), now));
        assert_eq!(hover.active(), Some(1));
        hover.pointer_moved(sample((205., 170.), None, now));
        assert_eq!(hover.active(), Some(1));
        assert_eq!(hover.deadline(), None);
    }

    #[test]
    fn leaving_the_corridor_switches_or_closes_at_once() {
        let now = Instant::now();
        let mut hover = opened(now);
        hover.pointer_moved(sample((145., 135.), Some(2), now));
        assert_eq!(hover.active(), Some(2));

        let mut hover = opened(now);
        hover.pointer_moved(sample((170., 130.), None, now));
        assert_eq!(hover.active(), Some(1));
        hover.pointer_moved(sample((160., 180.), None, now));
        assert_eq!(hover.active(), None);
    }

    #[test]
    fn pausing_in_the_corridor_hands_off_to_the_waiting_sibling() {
        let now = Instant::now();
        let mut hover = opened(now);
        hover.pointer_moved(sample((170., 135.), Some(2), now));
        let deadline = hover.deadline().unwrap();
        hover.tick(deadline - Duration::from_millis(1));
        assert_eq!(hover.active(), Some(1));
        hover.tick(deadline);
        assert_eq!(hover.active(), Some(2));
    }

    #[test]
    fn leaving_a_waiting_sibling_withdraws_it() {
        let now = Instant::now();
        let mut hover = opened(now);
        hover.pointer_moved(sample((170., 135.), Some(2), now));
        hover.pointer_moved(sample((175., 138.), None, now));
        hover.tick(hover.deadline().unwrap());
        assert_eq!(hover.active(), None);
    }

    #[test]
    fn grace_lasts_as_long_as_the_trip_to_the_far_corner() {
        let now = Instant::now();
        let mut hover = opened(now);
        hover.pointer_moved(sample((170., 120.), None, now));
        let grace = hover.deadline().unwrap() - now;
        let expected = 50_f32.hypot(190.) / POINTER_SPEED;
        assert!((grace.as_secs_f32() - expected).abs() < 0.001);
    }

    #[test]
    fn returning_to_the_trigger_keeps_the_flyout() {
        let now = Instant::now();
        let mut hover = opened(now);
        hover.pointer_moved(sample((170., 120.), None, now));
        hover.pointer_moved(sample((165., 112.), Some(1), now));
        assert_eq!((hover.active(), hover.deadline()), (Some(1), None));
    }

    #[test]
    fn a_flyout_on_the_left_has_a_mirrored_corridor() {
        let now = Instant::now();
        let mut hover = SubmenuHover::default();
        let left = |position, trigger| PointerSample {
            over_menu: true,
            over_flyout: false,
            ..sample(position, trigger, now)
        };
        hover.pointer_moved(left((400., 110.), Some(1)));
        hover.pointer_moved(left((380., 130.), Some(2)));
        assert_eq!(hover.active(), Some(1));
        hover.pointer_moved(left((405., 130.), Some(2)));
        assert_eq!(hover.active(), Some(2));
    }

    #[test]
    fn an_unplaced_or_overlapping_flyout_has_no_corridor() {
        let now = Instant::now();
        let mut hover = opened(now);
        hover.pointer_moved(PointerSample {
            flyout: None,
            ..sample((170., 120.), None, now)
        });
        assert_eq!(hover.active(), None);

        let mut hover = opened(now);
        hover.pointer_moved(PointerSample {
            flyout: Some(Rect::new(100., 100., 150., 200.)),
            ..sample((170., 120.), None, now)
        });
        assert_eq!(hover.active(), None);
    }

    #[test]
    fn keyboard_opening_survives_until_the_pointer_enters_the_menu() {
        let now = Instant::now();
        let mut hover = SubmenuHover::default();
        hover.set(Some(3));
        hover.pointer_moved(PointerSample {
            over_menu: false,
            ..sample((10., 500.), None, now)
        });
        assert_eq!(hover.active(), Some(3));
        hover.pointer_moved(sample((10., 120.), None, now));
        assert_eq!(hover.active(), None);
    }
}
