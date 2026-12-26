//! Open state with an external override that a manual toggle can beat.

/// What the owner must do after a transition.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CollapsibleChange {
    /// Save this value.
    pub persist: Option<bool>,
    /// The effective state changed to this value.
    pub open: Option<bool>,
}

/// A forced value wins until the user toggles. Their choice then holds until the forced value
/// changes, so re-asserting the same value does nothing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CollapsibleState {
    local: bool,
    forced: Option<bool>,
    manually_toggled: bool,
}

impl CollapsibleState {
    #[must_use]
    pub fn new(open: bool, forced: Option<bool>) -> Self {
        Self {
            local: open,
            forced,
            manually_toggled: false,
        }
    }

    #[must_use]
    pub fn is_open(&self) -> bool {
        match self.forced {
            Some(forced) if !self.manually_toggled => forced,
            _ => self.local,
        }
    }

    #[must_use]
    pub fn manually_toggled(&self) -> bool {
        self.manually_toggled
    }

    pub fn toggle(&mut self) -> CollapsibleChange {
        self.set_open(!self.is_open())
    }

    pub fn set_open(&mut self, open: bool) -> CollapsibleChange {
        self.transition(Some(open), |state| {
            state.local = open;
            state.manually_toggled = true;
        })
    }

    /// Applies the owner's current forced value.
    pub fn set_forced(&mut self, forced: Option<bool>) -> CollapsibleChange {
        if forced == self.forced {
            return CollapsibleChange::default();
        }
        self.transition(forced, |state| {
            state.forced = forced;
            state.manually_toggled = false;
            state.local = forced.unwrap_or(state.local);
        })
    }

    /// Hands control back to the forced value.
    pub fn reset(&mut self) -> CollapsibleChange {
        self.transition(None, |state| state.manually_toggled = false)
    }

    fn transition(
        &mut self,
        persist: Option<bool>,
        apply: impl FnOnce(&mut Self),
    ) -> CollapsibleChange {
        let before = self.is_open();
        apply(self);
        let open = self.is_open();
        CollapsibleChange {
            persist,
            open: (open != before).then_some(open),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manual_toggle_holds_until_the_forced_value_changes() {
        let mut state = CollapsibleState::new(false, None);
        assert_eq!(state.set_forced(Some(true)).open, Some(true));
        assert_eq!(
            state.toggle(),
            CollapsibleChange {
                persist: Some(false),
                open: Some(false)
            }
        );
        assert!(state.manually_toggled());
        assert_eq!(state.set_forced(Some(true)), CollapsibleChange::default());
        assert!(!state.is_open());
        let closed = state.set_forced(Some(false));
        assert_eq!(
            closed,
            CollapsibleChange {
                persist: Some(false),
                open: None
            }
        );
        assert!(!state.manually_toggled());
        assert_eq!(state.set_forced(Some(true)).open, Some(true));
        assert_eq!(state.set_forced(None), CollapsibleChange::default());
        assert!(state.is_open());
    }

    #[test]
    fn reset_returns_to_the_forced_value() {
        let mut state = CollapsibleState::new(false, Some(true));
        assert!(state.is_open());
        assert_eq!(state.set_open(false).open, Some(false));
        assert_eq!(
            state.reset(),
            CollapsibleChange {
                persist: None,
                open: Some(true)
            }
        );
        assert_eq!(state.set_forced(None).open, Some(false));
    }
}
