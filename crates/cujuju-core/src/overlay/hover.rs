use std::time::{Duration, Instant};

/// Current tooltip settings. Pass fresh values on every call, including `tick`, because the
/// answer to `can_show` may change while a delay runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoverRules {
    pub show_delay: Duration,
    /// How long an interactive panel waits for the pointer to cross the gap.
    pub hide_delay: Duration,
    pub interactive: bool,
    pub hide_on_press: bool,
    pub can_show: bool,
}

impl Default for HoverRules {
    fn default() -> Self {
        Self {
            show_delay: Duration::ZERO,
            hide_delay: Duration::from_millis(100),
            interactive: false,
            hide_on_press: false,
            can_show: true,
        }
    }
}

/// Decides when a hover panel is visible. The view wakes it at `deadline`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HoverIntent {
    visible: bool,
    /// Set by a press and cleared only when the pointer leaves the trigger.
    suppressed: bool,
    show_at: Option<Instant>,
    hide_at: Option<Instant>,
}

impl HoverIntent {
    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.show_at.into_iter().chain(self.hide_at).min()
    }

    fn show(&mut self, rules: HoverRules) {
        if rules.can_show && !self.suppressed {
            self.visible = true;
        }
    }

    pub fn trigger_enter(&mut self, now: Instant, rules: HoverRules) {
        self.hide_at = None;
        if rules.show_delay.is_zero() {
            self.show(rules);
        } else {
            self.show_at = Some(now + rules.show_delay);
        }
    }

    pub fn trigger_leave(&mut self, now: Instant, rules: HoverRules) {
        self.show_at = None;
        self.suppressed = false;
        if rules.interactive {
            self.hide_at = Some(now + rules.hide_delay);
        } else {
            self.visible = false;
        }
    }

    pub fn panel_enter(&mut self, rules: HoverRules) {
        if rules.interactive {
            self.hide_at = None;
        }
    }

    pub fn panel_leave(&mut self, now: Instant, rules: HoverRules) {
        if rules.interactive {
            self.hide_at = Some(now + rules.hide_delay);
        }
    }

    pub fn press(&mut self, rules: HoverRules) {
        if rules.hide_on_press {
            self.hide();
            self.suppressed = true;
        }
    }

    /// Shows without the rest delay, for keyboard focus.
    pub fn show_now(&mut self, rules: HoverRules) {
        self.show_at = None;
        self.hide_at = None;
        self.show(rules);
    }

    pub fn hide(&mut self) {
        self.show_at = None;
        self.hide_at = None;
        self.visible = false;
    }

    /// Runs any delay that has finished.
    pub fn tick(&mut self, now: Instant, rules: HoverRules) {
        if self.show_at.is_some_and(|at| at <= now) {
            self.show_at = None;
            self.show(rules);
        }
        if self.hide_at.is_some_and(|at| at <= now) {
            self.hide_at = None;
            self.visible = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REST: Duration = Duration::from_millis(300);
    const GAP: Duration = Duration::from_millis(100);

    fn delayed() -> HoverRules {
        HoverRules {
            show_delay: REST,
            ..Default::default()
        }
    }

    fn interactive() -> HoverRules {
        HoverRules {
            interactive: true,
            ..Default::default()
        }
    }

    #[test]
    fn plain_tooltip_shows_and_hides_at_once() {
        let (now, rules) = (Instant::now(), HoverRules::default());
        let mut hover = HoverIntent::default();
        hover.trigger_enter(now, rules);
        assert!(hover.visible());
        hover.trigger_leave(now, rules);
        assert!(!hover.visible());
        assert_eq!(hover.deadline(), None);
    }

    #[test]
    fn rest_delay_ignores_a_passing_pointer() {
        let now = Instant::now();
        let mut hover = HoverIntent::default();
        hover.trigger_enter(now, delayed());
        assert_eq!(hover.deadline(), Some(now + REST));
        hover.tick(now + REST / 2, delayed());
        assert!(!hover.visible());
        hover.trigger_leave(now + REST / 2, delayed());
        hover.tick(now + REST, delayed());
        assert!(!hover.visible());
    }

    #[test]
    fn show_conditions_are_checked_when_the_delay_ends() {
        let now = Instant::now();
        let mut hover = HoverIntent::default();
        hover.trigger_enter(now, delayed());
        let blocked = HoverRules {
            can_show: false,
            ..delayed()
        };
        hover.tick(now + REST, blocked);
        assert!(!hover.visible());
    }

    #[test]
    fn interactive_panel_survives_the_gap_and_hides_after_both_are_left() {
        let (now, rules) = (Instant::now(), interactive());
        let mut hover = HoverIntent::default();
        hover.trigger_enter(now, rules);
        hover.trigger_leave(now, rules);
        hover.panel_enter(rules);
        hover.tick(now + GAP * 5, rules);
        assert!(hover.visible());
        hover.panel_leave(now + GAP * 5, rules);
        hover.tick(now + GAP * 6, rules);
        assert!(!hover.visible());
    }

    #[test]
    fn press_suppresses_until_the_pointer_leaves() {
        let now = Instant::now();
        let rules = HoverRules {
            hide_on_press: true,
            ..delayed()
        };
        let mut hover = HoverIntent::default();
        hover.trigger_enter(now, rules);
        hover.press(rules);
        hover.tick(now + REST, rules);
        hover.show_now(rules);
        assert!(!hover.visible());
        hover.trigger_leave(now + REST, rules);
        hover.show_now(rules);
        assert!(hover.visible());
    }

    #[test]
    fn press_is_ignored_unless_requested() {
        let (now, rules) = (Instant::now(), HoverRules::default());
        let mut hover = HoverIntent::default();
        hover.trigger_enter(now, rules);
        hover.press(rules);
        assert!(hover.visible());
    }

    #[test]
    fn hide_cancels_every_pending_delay() {
        let now = Instant::now();
        let mut hover = HoverIntent::default();
        hover.trigger_enter(now, delayed());
        hover.hide();
        assert_eq!(hover.deadline(), None);
        hover.show_now(interactive());
        hover.trigger_leave(now, interactive());
        hover.hide();
        assert_eq!(hover.deadline(), None);
        assert!(!hover.visible());
    }
}
