//! Keeps open surfaces in step with what is on screen.
//!
//! A surface stays open inside a hidden parent, or while its anchor is clipped. Until it is drawn
//! again it takes no keys, blocks nothing and holds no focus.

use super::{
    Layer, LayerKind, Layers, ModalOpened, Record, focus::ReturnFocus, lose_sight_of_keys,
    watch_window,
};
use gpui::{App, AsyncWindowContext, FocusHandle, GlobalElementId, WeakFocusHandle, Window};
use std::rc::{Rc, Weak};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Stage {
    /// Not drawn since it opened. It already counts, so no key slips past it.
    #[default]
    Opened,
    Drawn,
    /// Open, but absent from the last frame.
    Hidden,
    /// Drawn again. It takes focus back when the frame ends.
    Returning,
}

/// Where focus was when a surface was hidden.
pub(super) struct Released {
    /// What held it inside the surface.
    held: Option<WeakFocusHandle>,
    /// Where it went.
    left: Option<WeakFocusHandle>,
    /// Newer surfaces that would have returned focus into this one.
    redirected: Vec<Redirected>,
    /// It was to return once there is room, so newer surfaces may still return focus into it.
    waiting: bool,
}

struct Redirected {
    record: Weak<Record>,
    /// The opening of `record` that this belongs to.
    session: usize,
    /// Where it would have returned focus.
    target: ReturnFocus,
}

/// GPUI drops this element state after the first frame without the surface. Reused views keep it.
struct Presence {
    record: Weak<Record>,
    token: Rc<()>,
    cx: AsyncWindowContext,
}

impl Drop for Presence {
    fn drop(&mut self) {
        let Some(record) = self.record.upgrade() else {
            return;
        };
        // Another place in the tree may draw the surface by now.
        let current = std::ptr::eq(record.presence.borrow().as_ptr(), Rc::as_ptr(&self.token));
        if current && record.order.get().is_some() {
            record.placement.suspended.set(false);
            record.hide();
            let release = async move |cx: &mut AsyncWindowContext| {
                cx.update(release_focus).ok();
            };
            self.cx.spawn(release).detach();
        }
    }
}

impl Record {
    pub(super) fn is_hidden(&self) -> bool {
        self.stage.get() == Stage::Hidden
    }

    pub(super) fn set_stage(&self, stage: Stage) {
        self.stage.set(stage);
        self.owner.borrow().set_suspended(stage == Stage::Hidden);
    }

    /// Starts an opening, or a stay in another window.
    pub(super) fn new_session(&self) {
        self.session.set(self.session.get() + 1);
    }

    /// Open, but not in the last completed frame.
    fn is_absent(&self) -> bool {
        matches!(self.stage.get(), Stage::Hidden | Stage::Returning)
    }

    /// Whether `focus` disappeared with this surface. A hint owns only focus inside its panel.
    pub(super) fn stranded(&self, focus: &FocusHandle, window: &Window) -> bool {
        (!self.is_hint() || self.holds_focus.get()) && !focus.is_rendered(window)
    }

    /// Whether focus went, since this was last drawn, to something that no frame has shown.
    fn is_ahead(&self, focus: &FocusHandle, window: &Window) -> bool {
        let last = self
            .last_focus
            .borrow()
            .as_ref()
            .and_then(|last| last.upgrade());
        last.as_ref() != Some(focus) && !focus.is_rendered(window) && !self.holds(focus, window)
    }

    /// Gives surfaces that would have returned focus through this hidden one its new target.
    fn pass_on_return(&self) {
        let released = self.released.borrow();
        for redirected in released.iter().flat_map(|released| &released.redirected) {
            if let Some(newer) = redirected.record.upgrade()
                && newer.session.get() == redirected.session
                && newer.order > self.order
                // It has its own target back already.
                && !newer.return_focus.borrow().is_above(self)
            {
                let own = self.return_focus.borrow();
                newer.return_focus.borrow_mut().redirect(&own);
                newer.pass_on_return();
            }
        }
    }

    /// Makes newer surfaces return focus to where this hidden one would. Returns what it changed.
    fn redirect_newer(&self, open: &[Rc<Record>], window: &Window) -> Vec<Redirected> {
        let mut redirected = Vec::new();
        for record in open.iter().filter(|record| record.order > self.order) {
            let mut target = record.return_focus.borrow_mut();
            if target.is_lost_with(self, window) {
                redirected.push(Redirected {
                    record: Rc::downgrade(record),
                    session: record.session.get(),
                    target: target.clone(),
                });
                target.redirect(&self.return_focus.borrow());
            }
        }
        redirected
    }

    /// Whether it or a surface around it is suspended.
    fn is_waiting(&self) -> bool {
        let outer = self.outer.borrow().upgrade();
        self.placement.suspended.get() || outer.is_some_and(|outer| outer.is_waiting())
    }

    /// Hidden, and focus has not been moved out of it for the reason it is hidden now.
    fn holds_back_focus(&self) -> bool {
        let released = self.released.borrow();
        let handled = released
            .as_ref()
            .is_some_and(|released| !released.waiting || self.is_waiting());
        self.is_hidden() && !handled
    }

    /// Ends the claim of touches that began on it.
    pub(super) fn leave_screen(&self) {
        self.absences.set(self.absences.get() + 1);
    }

    fn hide(&self) {
        self.set_stage(Stage::Hidden);
        self.drawn.set(false);
        self.leave_screen();
        self.bounds.borrow_mut().clear();
        self.owner.borrow().set_bounds(Vec::new());
    }
}

/// Moves focus out of surfaces that were hidden. Call between frames.
pub(super) fn release_focus(window: &mut Window, cx: &mut App) {
    let open = records(window, cx);
    let mut hidden = open.clone();
    hidden.retain(|record| record.holds_back_focus());
    if hidden.is_empty() {
        return;
    }
    lose_sight_of_keys(cx);
    // A field that has just taken focus may first be drawn in the next frame.
    let ahead = window
        .focused(cx)
        .is_some_and(|focus| hidden.iter().all(|record| record.is_ahead(&focus, window)));
    if ahead && hidden.iter().any(|record| !record.waited.replace(true)) {
        // These callbacks run before a frame is drawn, so the second one follows the next frame.
        window.on_next_frame(|window, _| window.on_next_frame(release_focus));
        window.refresh();
        return;
    }
    for record in &hidden {
        record.waited.set(false);
    }
    let mut held = Vec::new();
    // Newest first: focus in a nested surface returns to the one around it, then to the page.
    for record in hidden.iter().rev() {
        let stranded = window
            .focused(cx)
            .filter(|focus| record.stranded(focus, window));
        if stranded.is_some() {
            let previous = record.return_focus.borrow().clone();
            previous.apply(window, cx);
        }
        // A dialog that hides this one for want of a round returns focus into it on closing.
        let redirected = match record.is_waiting() {
            true => Vec::new(),
            false => record.redirect_newer(&open, window),
        };
        let earlier = record.released.take().and_then(|released| released.held);
        held.push((
            stranded.map(|focus| focus.downgrade()).or(earlier),
            redirected,
        ));
    }
    let left = window.focused(cx).map(|focus| focus.downgrade());
    for (record, (held, redirected)) in hidden.iter().rev().zip(held) {
        *record.released.borrow_mut() = Some(Released {
            held,
            left: left.clone(),
            redirected,
            waiting: record.is_waiting(),
        });
    }
    // Content that waited for these surfaces can draw again.
    window.refresh();
}

/// Open surfaces of this window, oldest first, including hidden ones.
fn records(window: &Window, cx: &App) -> Vec<Rc<Record>> {
    let id = window.window_handle().window_id();
    let mut records: Vec<_> = cx.global::<Layers>().all_in(id).collect();
    records.sort_by_key(|(order, _)| *order);
    records.into_iter().map(|(_, record)| record).collect()
}

/// Repeats what opening did for surfaces that are back, oldest first.
fn finish_return(window: &mut Window, cx: &mut App) {
    let open = records(window, cx);
    let mut back = open.clone();
    back.retain(|record| record.stage.get() == Stage::Returning);
    if back.is_empty() {
        return;
    }
    for record in &back {
        record.set_stage(Stage::Drawn);
    }
    if back.iter().any(|record| record.kind == LayerKind::Modal) {
        end_gestures(window, cx);
    }
    let start = window.focused(cx);
    // Dialogs among `back` take focus after what they cover, as they did when they opened. A list
    // that its owner opened takes the keys while nothing has focus.
    let covered = |record: &Record| {
        let newer = open.iter().filter(|other| other.order > record.order);
        newer.filter(|other| !other.is_hidden()).any(|other| {
            if other.kind == LayerKind::Modal {
                !back.iter().any(|back| Rc::ptr_eq(back, other))
            } else {
                start.is_none() && !other.is_hint()
            }
        })
    };
    for record in &back {
        let Some(released) = record.released.take() else {
            continue;
        };
        // A dialog has come to the front, so only what opened from it is still newer.
        for redirected in released.redirected {
            let newer = redirected.record.upgrade().filter(|newer| {
                newer.order > record.order && newer.session.get() == redirected.session
            });
            let Some(newer) = newer else { continue };
            // A surface that returned before this one may have taken its focus back already.
            let mut target = newer.return_focus.borrow_mut();
            if !target.is_above(record) && !redirected.target.is_lost(window) {
                *target = redirected.target;
                drop(target);
                newer.pass_on_return();
            }
        }
        let held = released.held.and_then(|focus| focus.upgrade());
        let held = held.filter(|focus| focus.is_rendered(window));
        let left = released.left.and_then(|focus| focus.upgrade());
        let target = if record.kind == LayerKind::Modal {
            record.first_focus.borrow().clone().or(held)
        } else {
            // The user may have moved on while a popover or menu was hidden.
            held.filter(|_| left == start && !covered(record))
        };
        let Some(target) = target else { continue };
        if window.focused(cx).is_some_and(|current| current != target) {
            let current = ReturnFocus::current(record, window, cx);
            *record.return_focus.borrow_mut() = current;
        }
        window.focus(&target, cx);
    }
    window.refresh();
}

/// Ends drags and other gestures, which must not go on beneath a dialog.
pub(super) fn end_gestures(window: &mut Window, cx: &mut App) {
    // Ends the drag later if this window is not in use now.
    watch_window(window, cx);
    cx.set_global(ModalOpened);
    window.release_pointer();
    // GPUI has one drag for the whole app. It belongs to the window in use.
    let id = window.window_handle().window_id();
    let is_elsewhere = cx
        .active_window()
        .is_some_and(|active| active.window_id() != id);
    if !is_elsewhere {
        cx.stop_active_drag(window);
    }
}

impl Layer {
    /// Where focus went when this surface was hidden, if it was inside.
    pub fn released_to(&self) -> Option<Option<FocusHandle>> {
        let released = self.record.released.borrow();
        let released = released.as_ref()?;
        released.held.as_ref()?;
        Some(released.left.as_ref().and_then(|focus| focus.upgrade()))
    }

    /// Focuses part of this surface, or waits until a hidden one is shown again.
    pub fn focus(&self, target: &FocusHandle, window: &mut Window, cx: &mut App) {
        if !self.record.is_hidden() {
            window.focus(target, cx);
            return;
        }
        release_focus(window, cx);
        if let Some(released) = &mut *self.record.released.borrow_mut() {
            released.held = Some(target.downgrade());
            released.left = window.focused(cx).map(|focus| focus.downgrade());
        }
    }

    /// Notes that the surface is in this frame's tree, where it is still to be placed.
    pub(super) fn track(&self, id: &GlobalElementId, window: &mut Window, cx: &mut App) {
        window.with_element_state(id, |state: Option<Presence>, window| {
            let state = state.unwrap_or_else(|| Presence {
                record: Rc::downgrade(&self.record),
                token: Rc::default(),
                cx: window.to_async(cx),
            });
            *self.record.presence.borrow_mut() = Rc::downgrade(&state.token);
            ((), state)
        });
        // Its front place must be known before it is queued.
        let suspended = self.record.placement.suspended.get();
        if self.record.is_hidden() && self.record.kind == LayerKind::Modal && !suspended {
            self.raise(window, cx);
        }
    }

    pub(super) fn mark_drawn(&self, window: &Window, cx: &mut App) {
        // Moving focus redraws the window, so this is never out of date.
        let focused = window.focused(cx);
        let inside = focused.is_some_and(|focus| self.record.holds(&focus, window));
        self.record.holds_focus.set(inside);
        *self.record.last_focus.borrow_mut() = window.focused(cx).map(|focus| focus.downgrade());
        self.record.drawn.set(true);
        self.record.placement.suspended.set(false);
        match self.record.stage.get() {
            Stage::Opened => self.record.set_stage(Stage::Drawn),
            Stage::Hidden => {
                self.record.set_stage(Stage::Returning);
                self.note_shown(cx);
                self.record.pointer_moved.set(false);
                window.defer(cx, finish_return);
            }
            Stage::Drawn | Stage::Returning => {}
        }
    }

    /// Notes that this frame has no place for the surface, such as while its anchor is clipped.
    pub(super) fn mark_unplaced(&self, window: &Window, cx: &mut App) {
        let was_suspended = self.record.placement.suspended.replace(false);
        if was_suspended || !self.record.is_hidden() {
            self.record.hide();
            window.defer(cx, release_focus);
        }
    }

    /// Leaves one part out of this frame. Without its first part, the surface is hidden.
    pub(super) fn suspend(&self, part: usize, window: &Window, cx: &mut App) {
        self.set_part(part, None);
        if part > 0 {
            return;
        }
        self.record.placement.suspended.set(true);
        if !self.record.is_hidden() {
            self.record.hide();
            window.defer(cx, release_focus);
        }
    }

    /// Puts a returning dialog in front of what opened meanwhile. What opened from it stays above
    /// it, as do newer dialogs, which would come to the front themselves. Another hidden surface
    /// goes along only if nothing on screen is newer, so it never passes a dialog it was beneath.
    fn raise(&self, window: &Window, cx: &mut App) {
        let open = records(window, cx);
        let visible = open.iter().filter(|r| !r.is_absent() && !r.is_hint());
        let newest_visible = visible.filter_map(|record| record.order.get()).max();
        let mut group: Vec<Rc<Record>> = Vec::new();
        for record in open {
            if !record.is_absent() || record.order < self.record.order {
                continue;
            }
            if record.kind == LayerKind::Modal
                || record.order.get() > newest_visible
                || group.iter().any(|member| record.opened_from(member))
            {
                group.push(record);
            }
        }
        let layers = cx.global_mut::<Layers>();
        for record in group {
            layers.last_order += 1;
            record.order.set(Some(layers.last_order));
            record.owner.borrow().raise();
        }
    }

    /// Hides the surface if no frame has drawn it since it opened. Call after a frame.
    pub(super) fn check_drawn(&self, window: &mut Window, cx: &mut App) {
        let record = &self.record;
        if self.is_open() && self.is_in(window) && record.stage.get() == Stage::Opened {
            record.hide();
            release_focus(window, cx);
        }
    }

    /// Covers a surface whose view is not rendered at all.
    pub(super) fn check_next_frame(&self, window: &Window) {
        let layer = self.clone();
        // These callbacks run before a frame is drawn, so the second one follows the first frame.
        window.on_next_frame(move |window, _| {
            if layer.record.stage.get() == Stage::Opened {
                window.on_next_frame(move |window, cx| layer.check_drawn(window, cx));
            }
        });
    }
}
