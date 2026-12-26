//! Where a surface returns focus, worked out when it is used.

use super::{LayerKind, Layers, Record};
use gpui::{App, FocusHandle, WeakFocusHandle, Window};
use std::rc::{Rc, Weak};

/// Where focus goes once a surface closes, or nowhere.
#[derive(Clone, Default)]
pub(super) struct ReturnFocus {
    pub focus: Option<WeakFocusHandle>,
    /// The surface that held it. GPUI cannot tell once that surface is off screen.
    within: Weak<Record>,
    /// Whether `within` is final, once a frame has shown what has focus.
    located: bool,
    /// The target before this one, until a frame shows that this one is not in the surface itself
    /// and does not lead back to it.
    earlier: Option<Rc<ReturnFocus>>,
    /// Set when it came from an older surface that closed, whose opening order this is. Surfaces
    /// that share it hand the keyboard to each other before it returns.
    pub inherited: Option<usize>,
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

    /// The target to use where this one would lead a surface to itself.
    fn before(&self) -> Self {
        self.earlier.as_deref().cloned().unwrap_or_default()
    }

    pub fn is_within(&self, record: &Rc<Record>) -> bool {
        let within = self.within.upgrade();
        within.is_some_and(|within| Rc::ptr_eq(&within, record))
    }

    /// Whether `record` holds it, or is on the way to it.
    pub fn leads_into(&self, record: &Rc<Record>, window: &Window) -> bool {
        self.path().iter().any(|holder| Rc::ptr_eq(holder, record))
            || self
                .handle()
                .is_some_and(|focus| record.holds(&focus, window))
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
    pub fn resolved(&self) -> Self {
        let path = self.path();
        let hidden = path.iter().take_while(|holder| holder.passes_focus_on());
        match hidden.last() {
            Some(last) => last.return_focus.borrow().clone(),
            None => self.clone(),
        }
    }

    pub fn apply(&self, window: &mut Window, cx: &mut App) {
        let target = self.resolved();
        let Some(focus) = target.handle() else {
            window.blur(cx);
            return;
        };
        window.focus(&focus, cx);
        let focus = Rc::new(focus);
        if let Some(holder) = target.within.upgrade() {
            *holder.regained.borrow_mut() = Rc::downgrade(&focus);
        }
        // Closing can draw it for the first time, or remove it. These callbacks run before a frame
        // is drawn, so the second one follows the next frame.
        window.on_next_frame(move |window, _| {
            window.on_next_frame(move |window, cx| target.leave_absent(&focus, window, cx));
        });
    }

    /// Moves focus off a target that is not on screen, where keys would do nothing.
    fn leave_absent(&self, focus: &FocusHandle, window: &mut Window, cx: &mut App) {
        if window.focused(cx).as_ref() != Some(focus) || focus.is_rendered(window) {
            return;
        }
        match self.stand_in(window, cx) {
            Some(focus) => window.focus(&focus, cx),
            None => window.blur(cx),
        }
    }

    /// What gets focus when the target itself is absent: the surface that held it, or else what
    /// that surface or an earlier target leads to.
    fn stand_in(&self, window: &Window, cx: &App) -> Option<FocusHandle> {
        let target = match self.within.upgrade() {
            Some(holder) if holder.passes_focus_on() => self.resolved(),
            Some(holder) => return holder.main_focus(window),
            None if self.located => return None,
            None if self.earlier.is_some() => self.before().resolved(),
            // It was never drawn. Like other focus that a hidden surface takes along, it counts as
            // part of the newest one.
            None => {
                let (_, hidden) = cx
                    .global::<Layers>()
                    .all_in(window.window_handle().window_id())
                    .filter(|(_, record)| !record.is_hint() && record.passes_focus_on())
                    .max_by_key(|(order, _)| *order)?;
                let target = hidden.return_focus.borrow().clone();
                target.resolved()
            }
        };
        target.handle().filter(|focus| focus.is_rendered(window))
    }
}

impl Record {
    /// What takes focus for this surface as a whole.
    fn main_focus(&self, window: &Window) -> Option<FocusHandle> {
        let first = match self.kind {
            LayerKind::Modal => self.first_focus.borrow().clone(),
            _ => None,
        };
        let scopes = self.scopes.borrow();
        let mut parts = first.iter().chain(scopes.iter());
        parts.find(|part| part.is_rendered(window)).cloned()
    }

    /// Returns focus to `to` from now on.
    pub(super) fn return_to(self: &Rc<Self>, mut to: ReturnFocus) {
        let earlier = self.return_focus.take();
        if !to.located {
            if to.handle() == earlier.handle() {
                // More may be known about it from when it was drawn.
                to = ReturnFocus {
                    inherited: to.inherited,
                    ..earlier.clone()
                };
            } else {
                to.earlier = Some(Rc::new(earlier.clone()));
            }
        }
        *self.return_focus.borrow_mut() = to;
        self.untangle(&earlier);
    }

    /// A surface on the way to this one's target that would return focus into this one returns it
    /// to `earlier`, where this one did so far, so that they do not lead to each other.
    fn untangle(self: &Rc<Self>, earlier: &ReturnFocus) {
        let path = self.return_focus.borrow().path();
        for holder in path {
            let mut target = holder.return_focus.borrow_mut();
            if target.is_within(self) {
                target.redirect(earlier);
                break;
            }
        }
    }

    pub(super) fn needs_locating(&self) -> bool {
        let target = self.return_focus.borrow();
        !target.located && target.handle().is_some()
    }

    /// Finds the surface around its return target. Call after a frame.
    pub(super) fn locate_return(self: &Rc<Self>, window: &Window, cx: &App) {
        let mut target = self.return_focus.borrow().clone();
        let earlier = target.before();
        if target
            .handle()
            .is_some_and(|focus| self.holds(&focus, window))
        {
            *self.return_focus.borrow_mut() = earlier;
            return;
        }
        target.locate(self, window, cx);
        if target.located {
            target.earlier = None;
        }
        *self.return_focus.borrow_mut() = target;
        self.untangle(&earlier);
    }

    /// Returns focus to `to`, which another surface used so far, unless that is in here.
    pub(super) fn take_over(self: &Rc<Self>, to: &ReturnFocus, window: &Window) {
        let leads_back = to.leads_into(self, window);
        let mut target = self.return_focus.borrow_mut();
        if leads_back {
            target.redirect(&to.before());
        } else {
            target.redirect(to);
        }
    }
}
