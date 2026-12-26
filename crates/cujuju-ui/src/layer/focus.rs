//! Returns focus to where it was before a surface opened.

use super::{KeyClaim, Layer, LayerKind, Layers, Record, return_focus::ReturnFocus, surfaces};
use gpui::{App, FocusHandle, Window};
use std::rc::Rc;

/// `part` is going away, and `next` stands in for it in the same surface or on the page. Surfaces
/// that would return focus into `part` return it there.
pub(crate) fn replace_part(part: &FocusHandle, next: &FocusHandle, window: &Window, cx: &App) {
    let Some(layers) = cx.try_global::<Layers>() else {
        return;
    };
    for (_, record) in layers.all_in(window.window_handle().window_id()) {
        let mut target = record.return_focus.borrow_mut();
        let focus = target.handle();
        if focus.is_some_and(|focus| part.contains(&focus, window)) {
            target.focus = Some(next.downgrade());
        }
    }
}

impl Record {
    /// Whether focus is inside. Its own handles count also before a frame has drawn them, and what
    /// has just regained focus counts even if it is gone.
    pub(super) fn holds(&self, focus: &FocusHandle, window: &Window) -> bool {
        if self.regained.borrow().upgrade().as_deref() == Some(focus) {
            return true;
        }
        let scopes = self.scopes.borrow();
        scopes.iter().any(|scope| scope.contains(focus, window))
    }

    /// Surfaces of this window can no longer return focus into this one.
    pub(super) fn redirect_to(self: &Rc<Self>, to: &ReturnFocus, window: &Window, cx: &App) {
        let id = window.window_handle().window_id();
        for (_, other) in cx.global::<Layers>().all_in(id) {
            let target = other.return_focus.borrow().clone();
            let holds = |focus: FocusHandle| self.holds(&focus, window);
            if target.is_within(self) || target.handle().is_some_and(holds) {
                other.take_over(to, window);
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

    /// Returns focus to where it was before opening, unless the user has moved it elsewhere. While
    /// another surface is owed the keyboard, that one returns it instead.
    pub fn restore_focus(&self, window: &mut Window, cx: &mut App) {
        let record = &self.record;
        let returns = record.return_focus.take();
        let closed_order = record.closed_order.get();
        record.redirect_to(&returns, window, cx);
        let (previous, inherited) = (returns.handle(), returns.inherited);
        let destination = returns.resolved();
        if let Some(previous) = &previous {
            let mut shared = returns;
            shared.inherited = inherited.or(Some(closed_order));
            // Hidden ones too, since they may return.
            for (order, newer) in cx.global::<Layers>().all_in(self.window_id()) {
                if order <= closed_order || newer.is_hint() {
                    continue;
                }
                let target = newer.return_focus.borrow().clone();
                let shares = target.inherited.is_some() || newer.key_claim.get() == KeyClaim::List;
                let takes_over = target
                    .handle()
                    .is_none_or(|focus| shares && focus == *previous);
                if takes_over && !shared.leads_into(&newer, window) {
                    *newer.return_focus.borrow_mut() = shared.clone();
                }
            }
        }
        let focused = window.focused(cx);
        let unfocused = focused.is_none();
        if focused.is_some_and(|focus| !record.holds(&focus, window)) {
            return;
        }
        let is_owed = |other: &Rc<Record>| {
            let is_newer = other.order.get() > Some(closed_order);
            let takes_keys =
                other.key_claim.get() == KeyClaim::List || other.kind == LayerKind::Modal;
            let is_shared = other.return_focus.borrow().inherited == inherited;
            let had_keys = inherited.is_some() && is_shared && takes_keys;
            had_keys || unfocused && (is_newer || other.key_claim.get() == KeyClaim::Waiting)
        };
        let is_kept = surfaces(window, cx).iter().any(is_owed);
        if !is_kept && destination.handle().is_some() {
            destination.apply(window, cx);
        } else if !unfocused {
            window.blur(cx);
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
            match previous
                .resolved()
                .handle()
                .filter(|focus| focus.is_rendered(window))
            {
                Some(previous) => window.focus(&previous, cx),
                None => window.blur(cx),
            }
        });
    }
}
