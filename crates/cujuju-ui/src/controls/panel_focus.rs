//! Keeps the keyboard with an open panel while its parts come and go.

use crate::{
    layer::{KeyClaim, Overlay, replace_part},
    popover::PopoverState,
};
use gpui::{App, Entity, FocusHandle, Focusable, Window};
use std::{cell::RefCell, rc::Rc};

/// Focus for the parts of one panel. GPUI leaves focus on a part that is no longer rendered, where
/// keys do nothing and closing does not return it. A panel also never takes focus while a newer
/// surface is open, since a newer list gets the keys only while nothing has focus.
#[derive(Clone)]
pub(crate) struct PanelFocus {
    popover: Entity<PopoverState>,
    held: Rc<RefCell<HeldFocus>>,
}

#[derive(Default)]
struct HeldFocus {
    /// Parts that had focus since the panel opened. A closing dialog can return focus to any.
    parts: Vec<FocusHandle>,
    /// What had focus in the panel when it was last on screen.
    last: Option<FocusHandle>,
    waiting: Option<Waiting>,
}

/// A part that gets focus once it is on screen and no newer surface is open.
struct Waiting {
    part: FocusHandle,
    /// Where focus is meanwhile. Any other focus was moved by the user or the owner.
    moved_to: Option<FocusHandle>,
}

impl HeldFocus {
    fn note(&mut self, part: &FocusHandle) {
        if !self.parts.contains(part) {
            self.parts.push(part.clone());
        }
    }
}

impl PanelFocus {
    pub fn new(popover: &Entity<PopoverState>) -> Self {
        Self {
            popover: popover.clone(),
            held: Rc::default(),
        }
    }

    /// The panel itself, which has focus when none of its parts does.
    pub fn panel(&self, cx: &App) -> FocusHandle {
        self.popover.focus_handle(cx)
    }

    /// Call it on every render, also while the panel is closed.
    pub fn follow(&self, window: &Window, cx: &mut App) {
        if !self.popover.read(cx).is_open() {
            self.held.take();
            self.update_claim(cx);
            return;
        }
        let this = self.clone();
        window.defer(cx, move |window, cx| {
            // After surfaces that were hidden, or are back, have moved their focus.
            window.defer(cx, move |window, cx| this.check(window, cx));
        });
    }

    /// Closes the panel. Focus on a part that just went away returns like any other.
    pub fn close(&self, window: &mut Window, cx: &mut App) {
        self.check(window, cx);
        // A newer dialog may stay open. Closing only finds parts that are still rendered.
        let panel = self.panel(cx);
        for part in &self.held.borrow().parts {
            replace_part(part, &panel, window, cx);
        }
        (self.popover).update(cx, |popover, cx| popover.close(window, cx));
    }

    /// Another surface may return focus to this part of the panel.
    pub fn expect(&self, part: &FocusHandle) {
        self.held.borrow_mut().note(part);
    }

    /// `part` is gone for good, and `next` stands in its place.
    pub fn replace(&self, part: &FocusHandle, next: &FocusHandle) {
        self.expect(next);
        let mut held = self.held.borrow_mut();
        if let Some(waiting) = held
            .waiting
            .as_mut()
            .filter(|waiting| waiting.part == *part)
        {
            waiting.part = next.clone();
        }
    }

    /// Focuses a part as the panel opens. It may be gone before it was ever rendered.
    pub fn start(&self, part: &FocusHandle, window: &mut Window, cx: &mut App) {
        self.expect(part);
        window.focus(part, cx);
    }

    /// Focuses a part of the open panel, once no newer surface is open.
    pub fn give(&self, part: &FocusHandle, window: &mut Window, cx: &mut App) {
        if self.is_on_top(cx) {
            self.start(part, window, cx);
        } else {
            self.held.borrow_mut().waiting = Some(Waiting {
                part: part.clone(),
                moved_to: window.focused(cx),
            });
            self.update_claim(cx);
        }
    }

    /// Lets closing surfaces know whether this panel waits for the keyboard.
    fn update_claim(&self, cx: &App) {
        let claim = match self.held.borrow().waiting {
            Some(_) => KeyClaim::Waiting,
            None => KeyClaim::None,
        };
        self.popover.read(cx).layer().set_key_claim(claim);
    }

    /// Whether this part had focus. It needs the same handle when it returns.
    pub fn had(&self, part: &FocusHandle) -> bool {
        self.held.borrow().parts.contains(part)
    }

    fn is_on_top(&self, cx: &App) -> bool {
        self.popover.read(cx).layer().owner().is_top()
    }

    fn check(&self, window: &mut Window, cx: &mut App) {
        self.settle(window, cx);
        self.update_claim(cx);
    }

    fn settle(&self, window: &mut Window, cx: &mut App) {
        let focused = window.focused(cx);
        let mut held = self.held.borrow_mut();
        if !self.popover.read(cx).is_shown() {
            // Hiding took the focus. The layer gives it back, but not beneath a newer list, and
            // only to a part that comes back too.
            let released_to = self.popover.read(cx).layer().released_to();
            if let Some(moved_to) = released_to
                && let Some(last) = held.last.take()
            {
                match &mut held.waiting {
                    None => {
                        held.waiting = Some(Waiting {
                            part: last,
                            moved_to,
                        });
                    }
                    // The panel had the keyboard for a part that is still to return.
                    Some(waiting) if waiting.moved_to.as_ref() == Some(&last) => {
                        waiting.moved_to = moved_to;
                    }
                    Some(_) => {}
                }
            }
            return;
        }
        let on_top = self.is_on_top(cx);
        let panel = self.panel(cx);
        if let Some(part) = &focused
            && held.parts.contains(part)
            && !part.is_rendered(window)
        {
            let moved_to = on_top.then_some(panel);
            match &moved_to {
                Some(panel) => window.focus(panel, cx),
                None => window.blur(cx),
            }
            held.last.clone_from(&moved_to);
            held.waiting = Some(Waiting {
                part: part.clone(),
                moved_to,
            });
            return;
        }
        if let Some(waiting) = &mut held.waiting {
            if focused.as_ref() == Some(&panel) {
                // The panel only keeps the keyboard for its parts.
                waiting.moved_to.clone_from(&focused);
            } else if waiting.moved_to != focused {
                held.waiting = None;
            }
        }
        let ready = |waiting: &mut Waiting| on_top && waiting.part.is_rendered(window);
        if let Some(Waiting { part, .. }) = held.waiting.take_if(ready) {
            window.focus(&part, cx);
            held.last = Some(part);
            return;
        }
        if on_top
            && focused.as_ref() != Some(&panel)
            && let Some(waiting) = &mut held.waiting
        {
            // The panel has the keys until the part is back.
            window.focus(&panel, cx);
            waiting.moved_to = Some(panel.clone());
            held.last = Some(panel);
            return;
        }
        held.last = focused.filter(|part| panel.contains(part, window));
        if let Some(part) = held.last.clone().filter(|part| *part != panel) {
            held.note(&part);
        }
    }
}
