//! Returns focus to where it was before a surface opened.

use super::{Layer, Layers, Record};
use gpui::{App, FocusHandle, WeakFocusHandle, Window};
use std::rc::{Rc, Weak};

/// Where focus goes once a surface closes, or nowhere.
#[derive(Clone, Default)]
pub(super) struct ReturnFocus {
    focus: Option<WeakFocusHandle>,
    /// The surface that held it. GPUI cannot tell once that surface is off screen.
    within: Weak<Record>,
}

impl ReturnFocus {
    /// What has focus now, before `record` takes it.
    pub fn current(record: &Rc<Record>, window: &Window, cx: &App) -> Self {
        let Some(focus) = window.focused(cx) else {
            return Self::default();
        };
        let within = cx
            .global::<Layers>()
            .all_in(window.window_handle().window_id())
            .filter(|(_, other)| !Rc::ptr_eq(other, record) && other.holds(&focus, window))
            .max_by_key(|(order, _)| *order);
        Self {
            focus: Some(focus.downgrade()),
            within: within.map_or_else(Weak::new, |(_, holder)| Rc::downgrade(&holder)),
        }
    }

    /// Whether focus could no longer return there once `record` is hidden.
    pub fn is_lost_with(&self, record: &Record, window: &Window) -> bool {
        let within = self.within.upgrade();
        within.is_some_and(|within| std::ptr::eq(&*within, record)) || self.is_lost(window)
    }

    /// Whether it is off screen, and in no known surface that would bring it back.
    pub fn is_lost(&self, window: &Window) -> bool {
        let hidden = |focus: FocusHandle| !focus.is_rendered(window);
        self.within.strong_count() == 0 && self.handle().is_some_and(hidden)
    }

    /// Whether it points into a surface newer than `record`.
    pub fn is_above(&self, record: &Record) -> bool {
        let within = self.within.upgrade();
        within.is_some_and(|within| within.order > record.order)
    }

    pub fn handle(&self) -> Option<FocusHandle> {
        self.focus.as_ref()?.upgrade()
    }

    pub fn apply(&self, window: &mut Window, cx: &mut App) {
        match self.handle() {
            Some(focus) => window.focus(&focus, cx),
            None => window.blur(cx),
        }
    }
}

impl Record {
    /// Whether focus is inside. Its own handles count also before a frame has drawn them.
    pub(super) fn holds(&self, focus: &FocusHandle, window: &Window) -> bool {
        let scopes = self.scopes.borrow();
        scopes.iter().any(|scope| scope.contains(focus, window))
    }

    /// Surfaces of this window can no longer return focus into this one.
    pub(super) fn redirect_to(self: &Rc<Self>, to: &ReturnFocus, window: &Window, cx: &App) {
        let id = window.window_handle().window_id();
        for (_, other) in cx.global::<Layers>().all_in(id) {
            let mut target = other.return_focus.borrow_mut();
            let within = target.within.upgrade();
            let is_inside = within.is_some_and(|within| Rc::ptr_eq(&within, self))
                || target
                    .handle()
                    .is_some_and(|focus| self.holds(&focus, window));
            if is_inside {
                *target = to.clone();
            }
        }
    }

    /// Moves focus out of a surface that has gone to another window.
    pub(super) fn take_back_focus(
        self: &Rc<Self>,
        previous: &ReturnFocus,
        window: &mut Window,
        cx: &mut App,
    ) {
        let left = window
            .focused(cx)
            .is_some_and(|focus| self.holds(&focus, window) || !focus.is_rendered(window));
        self.redirect_to(previous, window, cx);
        if left {
            previous.apply(window, cx);
        }
    }
}

impl Layer {
    /// Whether focus is inside this surface.
    pub fn holds_focus(&self, window: &Window, cx: &App) -> bool {
        let focused = window.focused(cx);
        focused.is_some_and(|focus| self.record.holds(&focus, window))
    }

    /// Names what takes focus each time this dialog appears.
    pub fn with_first_focus(self, focus: &FocusHandle) -> Self {
        *self.record.first_focus.borrow_mut() = Some(focus.clone());
        self
    }

    /// Names the parts that may hold focus, so that focus inside them is returned.
    pub fn with_scopes(self, scopes: &[&FocusHandle]) -> Self {
        *self.record.scopes.borrow_mut() = scopes.iter().map(|scope| (*scope).clone()).collect();
        self
    }

    /// Returns focus to where it was before opening, unless the user has moved it elsewhere.
    pub fn restore_focus(&self, window: &mut Window, cx: &mut App) {
        let previous = self.record.return_focus.take();
        self.record.redirect_to(&previous, window, cx);
        let focused = window.focused(cx);
        if focused.is_none_or(|focus| self.record.holds(&focus, window)) {
            previous.apply(window, cx);
        }
    }

    /// Returns focus from the panel of a hint that has closed.
    pub fn leave_scope(&self, window: &mut Window, cx: &mut App) {
        if self.record.scopes.borrow().is_empty() {
            return;
        }
        let previous = self.record.return_focus.borrow().clone();
        self.record.redirect_to(&previous, window, cx);
        let layer = self.clone();
        // The panel may be closing in the middle of a frame.
        window.defer(cx, move |window, cx| {
            let record = &layer.record;
            let inside = window.focused(cx).is_some_and(|focus| {
                record.holds(&focus, window) || record.stranded(&focus, window)
            });
            if !inside || layer.is_open() {
                return;
            }
            match previous.handle().filter(|focus| focus.is_rendered(window)) {
                Some(previous) => window.focus(&previous, cx),
                None => window.blur(cx),
            }
        });
    }
}
