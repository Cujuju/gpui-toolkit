//! Returns focus to where it was before a surface opened.

use super::{KeyClaim, Layer, LayerKind, Layers, Record, surfaces};
use gpui::{App, FocusHandle, WeakFocusHandle, Window};
use std::rc::{Rc, Weak};

/// Where focus goes once a surface closes, or nowhere.
#[derive(Clone, Default)]
pub(super) struct ReturnFocus {
    focus: Option<WeakFocusHandle>,
    /// The surface that held it. GPUI cannot tell once that surface is off screen.
    within: Weak<Record>,
    /// Whether `within` is final, once a frame has shown what has focus.
    located: bool,
    /// Set when it came from an older surface that closed, whose opening order this is. Surfaces
    /// that share it hand the keyboard to each other before it returns.
    inherited: Option<usize>,
}

impl ReturnFocus {
    /// What has focus now, before `record` takes it.
    pub fn current(record: &Rc<Record>, window: &Window, cx: &App) -> Self {
        let Some(focus) = window.focused(cx) else {
            return Self::default();
        };
        let mut current = Self {
            focus: Some(focus.downgrade()),
            ..Self::default()
        };
        current.locate(record, window, cx);
        current
    }

    /// Finds the surface around a target of `record`. A field can have focus before it is drawn,
    /// and only a frame tells what is around it.
    fn locate(&mut self, record: &Rc<Record>, window: &Window, cx: &App) {
        let Some(focus) = self.handle() else { return };
        let within = cx
            .global::<Layers>()
            .all_in(window.window_handle().window_id())
            .filter(|(_, other)| !Rc::ptr_eq(other, record) && other.holds(&focus, window))
            .max_by_key(|(order, _)| *order);
        self.located = focus.is_rendered(window);
        // Off screen, a surface found earlier still counts.
        if self.located || within.is_some() {
            self.within = within.map_or_else(Weak::new, |(_, holder)| Rc::downgrade(&holder));
        }
    }

    /// Leads to `to` instead. It stays in its group unless `to` brings another.
    pub fn redirect(&mut self, to: &Self) {
        *self = Self {
            inherited: to.inherited.or(self.inherited),
            ..to.clone()
        };
    }

    fn is_within(&self, record: &Rc<Record>) -> bool {
        let within = self.within.upgrade();
        within.is_some_and(|within| Rc::ptr_eq(&within, record))
    }

    pub fn handle(&self) -> Option<FocusHandle> {
        self.focus.as_ref()?.upgrade()
    }

    /// The surfaces it leads through, starting with the one that held it.
    fn path(&self) -> Vec<Rc<Record>> {
        let mut path: Vec<Rc<Record>> = Vec::new();
        let mut next = self.within.upgrade();
        while let Some(holder) = next.filter(|next| !path.iter().any(|seen| Rc::ptr_eq(seen, next)))
        {
            next = holder.return_focus.borrow().within.upgrade();
            path.push(holder);
        }
        path
    }

    /// Where focus can go now. While the surface that held it is hidden, that is where the hidden
    /// one returns focus. The target itself stays, since the surface may be back before it is used.
    pub fn destination(&self) -> Option<FocusHandle> {
        let path = self.path();
        let hidden = path.iter().take_while(|holder| holder.passes_focus_on());
        match hidden.last() {
            Some(last) => last.return_focus.borrow().handle(),
            None => self.handle(),
        }
    }

    pub fn apply(&self, window: &mut Window, cx: &mut App) {
        match self.destination() {
            Some(focus) => window.focus(&focus, cx),
            None => window.blur(cx),
        }
    }
}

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
            let holds = |focus: FocusHandle| self.holds(&focus, window);
            let is_inside = target.is_within(self) || target.handle().is_some_and(holds);
            if is_inside {
                target.redirect(to);
            }
        }
    }

    /// Returns focus to `to` from now on. A surface on the way there that would return focus into
    /// this one returns it to where this one did so far, so that they do not lead to each other.
    pub(super) fn return_to(self: &Rc<Self>, to: ReturnFocus) {
        for holder in to.path() {
            let mut target = holder.return_focus.borrow_mut();
            if target.is_within(self) {
                target.redirect(&self.return_focus.borrow());
                break;
            }
        }
        *self.return_focus.borrow_mut() = to;
    }

    pub(super) fn needs_locating(&self) -> bool {
        let target = self.return_focus.borrow();
        !target.located && target.handle().is_some()
    }

    /// Finds the surface around its return target. Call after a frame.
    pub(super) fn locate_return(self: &Rc<Self>, window: &Window, cx: &App) {
        self.return_focus.borrow_mut().locate(self, window, cx);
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
        let destination = returns.destination();
        if let Some(previous) = &previous {
            let shared = ReturnFocus {
                inherited: inherited.or(Some(closed_order)),
                ..returns
            };
            // Hidden ones too, since they may return.
            for (order, newer) in cx.global::<Layers>().all_in(self.window_id()) {
                if order <= closed_order || newer.is_hint() {
                    continue;
                }
                let mut target = newer.return_focus.borrow_mut();
                let shares = target.inherited.is_some() || newer.key_claim.get() == KeyClaim::List;
                if target
                    .handle()
                    .is_none_or(|focus| shares && focus == *previous)
                {
                    target.clone_from(&shared);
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
        match destination.filter(|_| !surfaces(window, cx).iter().any(is_owed)) {
            Some(previous) => window.focus(&previous, cx),
            None if unfocused => {}
            None => window.blur(cx),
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
                .destination()
                .filter(|focus| focus.is_rendered(window))
            {
                Some(previous) => window.focus(&previous, cx),
                None => window.blur(cx),
            }
        });
    }
}
