use gpui::{App, Bounds, Global, Pixels, Point, Window, WindowId};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::{Rc, Weak},
};

#[derive(Default)]
struct Registry(HashMap<WindowId, Weak<Stack>>);
impl Global for Registry {}

#[derive(Default)]
struct Stack {
    entries: RefCell<Vec<Weak<Entry>>>,
    dismissing: Cell<bool>,
}

#[derive(Default)]
struct Entry {
    transparent: Cell<bool>,
    /// Open but not on screen, so skipped by routing.
    suspended: Cell<bool>,
    parent: RefCell<Weak<Entry>>,
    bounds: RefCell<Vec<Bounds<Pixels>>>,
}

/// Keep this in the owning view. Only live, open entries participate in routing.
#[derive(Clone)]
pub struct EscapeOwner {
    stack: Rc<Stack>,
    entry: Rc<Entry>,
}

impl EscapeOwner {
    pub fn new(window: &Window, cx: &mut App) -> Self {
        let registry = &mut cx.default_global::<Registry>().0;
        registry.retain(|_, stack| stack.strong_count() > 0);
        let slot = registry
            .entry(window.window_handle().window_id())
            .or_default();
        let stack = slot.upgrade().unwrap_or_default();
        *slot = Rc::downgrade(&stack);
        Self {
            stack,
            entry: Rc::default(),
        }
    }

    pub fn open(&self, parent: Option<&Self>, transparent: bool) {
        let mut entries = self.stack.entries.borrow_mut();
        entries.retain(|e| e.strong_count() > 0);
        if entries.iter().any(|e| self.is(e)) {
            return;
        }
        self.entry.transparent.set(transparent);
        *self.entry.parent.borrow_mut() =
            parent.map(|p| Rc::downgrade(&p.entry)).unwrap_or_default();
        entries.push(Rc::downgrade(&self.entry));
    }

    /// Links an owner that is already open. `open` clears the link.
    pub(crate) fn set_parent(&self, parent: Option<&Self>) {
        *self.entry.parent.borrow_mut() =
            parent.map(|p| Rc::downgrade(&p.entry)).unwrap_or_default();
    }

    /// False once the owner it was linked to has closed. True without a link.
    pub(crate) fn is_parent_open(&self) -> bool {
        let parent = self.entry.parent.borrow();
        parent.ptr_eq(&Weak::new())
            || self
                .stack
                .entries
                .borrow()
                .iter()
                .any(|entry| entry.strong_count() > 0 && entry.ptr_eq(&parent))
    }

    pub(crate) fn set_suspended(&self, suspended: bool) {
        self.entry.suspended.set(suspended);
    }

    /// Moves an open owner in front of the others.
    pub(crate) fn raise(&self) {
        let mut entries = self.stack.entries.borrow_mut();
        if let Some(index) = entries.iter().position(|e| self.is(e)) {
            let entry = entries.remove(index);
            entries.push(entry);
        }
    }

    pub fn close(&self) {
        self.stack.entries.borrow_mut().retain(|e| !self.is(e));
        self.entry.bounds.borrow_mut().clear();
    }

    fn is(&self, e: &Weak<Entry>) -> bool {
        e.as_ptr() == Rc::as_ptr(&self.entry)
    }

    pub fn set_bounds(&self, bounds: Vec<Bounds<Pixels>>) {
        *self.entry.bounds.borrow_mut() = bounds;
    }

    pub fn is_open(&self) -> bool {
        self.stack.entries.borrow().iter().any(|e| self.is(e))
    }

    /// Transparent hints own Escape but let the picker beneath keep its other shortcuts.
    pub fn is_top(&self) -> bool {
        for entry in self
            .stack
            .entries
            .borrow()
            .iter()
            .rev()
            .filter_map(Weak::upgrade)
            .filter(|entry| !entry.suspended.get())
        {
            if Rc::ptr_eq(&self.entry, &entry) {
                return true;
            }
            if !entry.transparent.get() {
                return false;
            }
        }
        false
    }

    pub fn owns_above(&self, position: Point<Pixels>) -> bool {
        let entries = self.stack.entries.borrow();
        let Some(i) = entries.iter().position(|e| self.is(e)) else {
            return false;
        };
        entries[i + 1..]
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|child| !child.suspended.get())
            .any(|child| {
                if !child.bounds.borrow().iter().any(|b| b.contains(&position)) {
                    return false;
                }
                let mut parent = child.parent.borrow().upgrade();
                for _ in 0..entries.len() {
                    let Some(entry) = parent else {
                        return false;
                    };
                    if Rc::ptr_eq(&entry, &self.entry) {
                        return true;
                    }
                    parent = entry.parent.borrow().upgrade();
                }
                false
            })
    }

    pub fn is_dismissing(&self) -> bool {
        self.stack.dismissing.get()
    }

    /// Call on Escape capture outside owned focus, or bubble inside it. The callback may veto by leaving the owner open.
    pub fn dismiss(
        &self,
        window: &mut Window,
        cx: &mut App,
        callback: impl FnOnce(&mut Window, &mut App),
    ) -> bool {
        if window.default_prevented()
            || self.is_dismissing()
            || !self
                .stack
                .entries
                .borrow()
                .iter()
                .rev()
                .filter_map(Weak::upgrade)
                .find(|e| !e.suspended.get())
                .is_some_and(|e| Rc::ptr_eq(&e, &self.entry))
        {
            return false;
        }
        window.prevent_default();
        cx.stop_propagation();
        self.stack.dismissing.set(true);
        callback(window, cx);
        self.stack.dismissing.set(false);
        true
    }
}

impl EscapeOwner {
    pub(super) fn inside(&self, event: super::OutsideEvent) -> bool {
        let bounds = self.entry.bounds.borrow();
        match event {
            super::OutsideEvent::Press(p) => super::contains(&bounds, p),
            super::OutsideEvent::Scroll(p) => bounds.first().is_none_or(|panel| panel.contains(&p)),
        }
    }
}
