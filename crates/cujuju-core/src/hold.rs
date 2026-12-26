//! Timed holds and the geometry of their progress stroke.

use std::time::{Duration, Instant};

/// What starts a hold.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum HoldTrigger {
    #[default]
    Press,
    Hover,
}

#[derive(Clone, Debug)]
pub struct HoldConfig {
    pub duration: Duration,
    /// Times from the start of the hold. Each is reported once per hold.
    pub stages: Vec<Duration>,
    pub trigger: HoldTrigger,
    pub cancel_on_leave: bool,
    /// Cancel when the pointer is released outside the target.
    pub cancel_on_release_outside: bool,
    pub suppress_click_after_complete: bool,
}

impl HoldConfig {
    #[must_use]
    pub fn new(duration: Duration) -> Self {
        Self {
            duration,
            stages: Vec::new(),
            trigger: HoldTrigger::Press,
            cancel_on_leave: true,
            cancel_on_release_outside: true,
            suppress_click_after_complete: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HoldEvent {
    Progress(f32),
    /// The index of a stage in [`HoldConfig::stages`].
    Stage(usize),
    Completed,
}

/// Identifies one hold, so a stale frame cannot advance a later one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HoldId(u64);

#[derive(Clone, Debug)]
struct ActiveHold {
    started_at: Instant,
    reached: Vec<bool>,
    last_frame: Option<Instant>,
    progress: f32,
}

/// A hold in progress, if any. The owner supplies the clock and delivers the events.
#[derive(Clone, Debug)]
pub struct HoldState {
    pub config: HoldConfig,
    active: Option<ActiveHold>,
    id: u64,
    just_completed: bool,
}

impl HoldState {
    #[must_use]
    pub fn new(config: HoldConfig) -> Self {
        Self {
            config,
            active: None,
            id: 0,
            just_completed: false,
        }
    }

    #[must_use]
    pub fn is_holding(&self) -> bool {
        self.active.is_some()
    }

    /// Whether this hold is still in progress.
    #[must_use]
    pub fn is_current(&self, id: HoldId) -> bool {
        id.0 == self.id && self.is_holding()
    }

    #[must_use]
    pub fn progress(&self) -> f32 {
        self.active.as_ref().map_or(0., |hold| hold.progress)
    }

    /// Starts a hold. Call [`Self::cancel`] first to report a hold this would replace.
    pub fn start(&mut self, now: Instant) -> HoldId {
        self.id += 1;
        self.just_completed = false;
        self.active = Some(ActiveHold {
            started_at: now,
            reached: Vec::new(),
            last_frame: None,
            progress: 0.,
        });
        HoldId(self.id)
    }

    /// Ends a hold in progress. Returns whether there was one to report as canceled.
    pub fn cancel(&mut self) -> bool {
        self.id += 1;
        self.active.take().is_some()
    }

    /// Returns the next event due at `now`. Call it until it returns `None`, delivering each event
    /// before asking for the next: a callback that cancels or restarts the hold ends the frame.
    pub fn next_event(&mut self, id: HoldId, now: Instant) -> Option<HoldEvent> {
        if id.0 != self.id {
            return None;
        }
        let hold = self.active.as_mut()?;
        let elapsed = now.saturating_duration_since(hold.started_at);
        if hold.last_frame != Some(now) {
            hold.last_frame = Some(now);
            hold.progress = if self.config.duration.is_zero() {
                1.
            } else {
                elapsed.div_duration_f32(self.config.duration).min(1.)
            };
            return Some(HoldEvent::Progress(hold.progress));
        }
        hold.reached.resize(self.config.stages.len(), false);
        for (index, at) in self.config.stages.iter().enumerate() {
            if !hold.reached[index] && elapsed >= *at {
                hold.reached[index] = true;
                return Some(HoldEvent::Stage(index));
            }
        }
        if hold.progress >= 1. {
            self.active = None;
            self.just_completed = true;
            return Some(HoldEvent::Completed);
        }
        None
    }

    /// True once after a completed hold, so its release does not also count as a click.
    pub fn take_suppressed_click(&mut self) -> bool {
        self.config.suppress_click_after_complete && std::mem::take(&mut self.just_completed)
    }
}

/// Where a progress stroke sits relative to its parent's border.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum StrokePlacement {
    /// Beyond the border.
    #[default]
    Outside,
    /// Straddling the border's outer edge.
    Center,
    /// Inward from the border's outer edge.
    OnBorder,
    /// Inward from the border's inner edge.
    Inside,
}

impl StrokePlacement {
    /// Distance from the border's outer edge to the stroke's outer edge. Positive is outward.
    #[must_use]
    pub fn outset(self, stroke_width: f32, border_width: f32, inset: f32) -> f32 {
        let base = match self {
            Self::Outside => stroke_width,
            Self::Center => stroke_width / 2.,
            Self::OnBorder => 0.,
            Self::Inside => -border_width,
        };
        base - inset
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    fn events(hold: &mut HoldState, id: HoldId, now: Instant) -> Vec<HoldEvent> {
        std::iter::from_fn(|| hold.next_event(id, now)).collect()
    }

    fn staged() -> HoldState {
        HoldState::new(HoldConfig {
            stages: vec![ms(250), ms(500)],
            ..HoldConfig::new(ms(1000))
        })
    }

    #[test]
    fn stages_and_completion_fire_once_in_order() {
        use HoldEvent::*;
        let start = Instant::now();
        let mut hold = staged();
        let id = hold.start(start);
        assert_eq!(events(&mut hold, id, start), [Progress(0.)]);
        assert_eq!(
            events(&mut hold, id, start + ms(250)),
            [Progress(0.25), Stage(0)]
        );
        assert_eq!(events(&mut hold, id, start + ms(300)), [Progress(0.3)]);
        assert_eq!(hold.progress(), 0.3);
        assert_eq!(
            events(&mut hold, id, start + ms(1200)),
            [Progress(1.), Stage(1), Completed]
        );
        assert!(!hold.is_holding());
        assert_eq!(hold.progress(), 0.);
        assert_eq!(events(&mut hold, id, start + ms(1300)), []);
        assert!(!hold.cancel());
    }

    #[test]
    fn canceling_or_restarting_mid_frame_ends_the_frame() {
        let start = Instant::now();
        let end = start + ms(1000);
        let mut hold = staged();
        let id = hold.start(start);
        assert_eq!(hold.next_event(id, end), Some(HoldEvent::Progress(1.)));
        assert_eq!(hold.next_event(id, end), Some(HoldEvent::Stage(0)));
        assert!(hold.cancel());
        assert_eq!(hold.next_event(id, end), None);
        let first = hold.start(start);
        let second = hold.start(end);
        assert_eq!(hold.next_event(first, end), None);
        assert_eq!(hold.next_event(second, end), Some(HoldEvent::Progress(0.)));
    }

    #[test]
    fn a_completed_hold_suppresses_one_click() {
        let start = Instant::now();
        let mut hold = HoldState::new(HoldConfig::new(ms(100)));
        assert!(!hold.take_suppressed_click());
        let id = hold.start(start);
        events(&mut hold, id, start + ms(100));
        assert!(hold.take_suppressed_click());
        assert!(!hold.take_suppressed_click());
        let id = hold.start(start);
        events(&mut hold, id, start + ms(100));
        hold.start(start);
        assert!(!hold.take_suppressed_click());
        hold.config.suppress_click_after_complete = false;
        let id = hold.start(start);
        events(&mut hold, id, start + ms(100));
        assert!(!hold.take_suppressed_click());
    }

    #[test]
    fn stroke_outsets_follow_the_border() {
        use StrokePlacement::*;
        for (placement, expected) in [(Outside, 4.), (Center, 2.), (OnBorder, 0.), (Inside, -1.)] {
            assert_eq!(placement.outset(4., 1., 0.), expected);
            assert_eq!(placement.outset(4., 1., 3.), expected - 3.);
            assert_eq!(placement.outset(4., 1., -3.), expected + 3.);
        }
    }
}
