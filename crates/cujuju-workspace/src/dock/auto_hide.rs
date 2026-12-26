//! When hovering opens a flyout and when leaving closes it.

use std::collections::HashMap;
use std::time::Duration;

use super::state::DockState;

/// Longer than the pointer rests on a button while crossing the rail.
pub const HOVER_OPEN_DELAY: Duration = Duration::from_millis(350);
/// Shorter than the opening delay, since reopening is the cheaper mistake.
pub const HOVER_LEAVE_GRACE: Duration = Duration::from_millis(260);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenCause {
    /// Stays until dismissed. Restored flyouts count as clicked.
    #[default]
    Click,
    /// Closes when the pointer leaves.
    Hover,
}

/// A wait the view runs, then hands back to [`AutoHide::fire`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HoverTimer {
    pub delay: Duration,
    id: String,
    opens: bool,
    serial: u64,
}

/// Hover intent for a dock's flyouts. A timer that was canceled or replaced does nothing.
#[derive(Debug, Default)]
pub struct AutoHide {
    hovered: HashMap<String, OpenCause>,
    /// The pointer is on one activator at a time.
    opening: Option<(String, u64)>,
    closing: HashMap<String, u64>,
    serial: u64,
}

impl AutoHide {
    pub fn cause(&self, id: &str) -> OpenCause {
        self.hovered.get(id).copied().unwrap_or_default()
    }

    fn timer(&mut self, id: &str, opens: bool, delay: Duration) -> HoverTimer {
        self.serial += 1;
        HoverTimer {
            delay,
            id: id.to_owned(),
            opens,
            serial: self.serial,
        }
    }

    /// The pointer reached a rail button or header. `busy` is a touch, reorder, resize or
    /// open menu.
    pub fn activator_entered(
        &mut self,
        id: &str,
        busy: bool,
        state: &DockState,
    ) -> Option<HoverTimer> {
        self.closing.remove(id);
        let options = &state.options;
        if !options.auto_hide || !options.hover_to_open || busy {
            return None;
        }
        if state.is_pinned(id) || state.is_open(id) {
            return None;
        }
        let delay = options.hover_open_delay.unwrap_or(HOVER_OPEN_DELAY);
        let timer = self.timer(id, true, delay);
        self.opening = Some((timer.id.clone(), timer.serial));
        Some(timer)
    }

    pub fn activator_left(&mut self, id: &str) -> Option<HoverTimer> {
        if self
            .opening
            .as_ref()
            .is_some_and(|(opening, _)| opening == id)
        {
            self.opening = None;
        }
        self.surface_left(id)
    }

    /// Drops a pending open, as when a menu or drag takes over from the button under the pointer.
    pub fn cancel_opening(&mut self) {
        self.opening = None;
    }

    pub fn surface_entered(&mut self, id: &str) {
        self.closing.remove(id);
    }

    pub fn surface_left(&mut self, id: &str) -> Option<HoverTimer> {
        if self.cause(id) != OpenCause::Hover {
            return None;
        }
        let timer = self.timer(id, false, HOVER_LEAVE_GRACE);
        self.closing.insert(timer.id.clone(), timer.serial);
        Some(timer)
    }

    /// A press inside a hovered flyout keeps it open.
    pub fn commit(&mut self, id: &str) {
        self.hovered.remove(id);
    }

    /// Runs a finished timer. Returns the flyout to dismiss, which the view does with its focus.
    pub fn fire(&mut self, timer: &HoverTimer, state: &mut DockState) -> Option<String> {
        let HoverTimer { id, serial, .. } = timer;
        if !timer.opens {
            if self.closing.get(id) != Some(serial) {
                return None;
            }
            self.closing.remove(id);
            return (self.cause(id) == OpenCause::Hover && state.is_flyout(id)).then(|| id.clone());
        }
        if self.opening.as_ref() != Some(&(id.clone(), *serial)) {
            return None;
        }
        self.opening = None;
        // The panel may have opened, been pinned or gone away during the wait.
        if !state.is_open(id) && !state.is_pinned(id) && state.spec(id).is_some() {
            state.set_open(id, true);
            self.hovered.insert(id.clone(), OpenCause::Hover);
        }
        None
    }

    /// Forgets closed panels, so reopening one by click does not inherit a hover.
    pub fn sync(&mut self, state: &DockState) {
        self.hovered.retain(|id, _| state.is_open(id));
        self.closing.retain(|id, _| state.is_open(id));
    }
}
