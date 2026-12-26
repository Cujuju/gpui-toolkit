//! Which logs the mouse or a finger holds.
use super::VirtualLog;
use gpui::{
    App, Context, Global, Hitbox, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ScrollEvent, ScrollSource, Subscription, TouchPhase, WeakEntity, Window, WindowId,
};
use std::rc::{Rc, Weak};

#[derive(Clone, Copy, Default)]
pub(super) struct Contacts {
    mouse: bool,
    touch: bool,
}

impl Contacts {
    pub(super) fn held(self) -> bool {
        self.mouse || self.touch
    }
}

/// Shared by every log. A row can stop an event before later logs hear it, so the first log
/// passes a release to all logs held in its window.
#[derive(Default)]
struct Shared {
    /// The window receiving a tap as a left press and release, which say nothing about the mouse.
    tapping: Option<WindowId>,
    held: Vec<(WindowId, WeakEntity<VirtualLog>)>,
}
impl Global for Shared {}

fn id(w: &Window) -> WindowId {
    w.window_handle().window_id()
}

fn tapping(w: &Window, cx: &App) -> bool {
    cx.try_global::<Shared>()
        .is_some_and(|shared| shared.tapping == Some(id(w)))
}

fn start_tap(w: &Window, cx: &mut App) {
    cx.default_global::<Shared>().tapping = Some(id(w));
    cx.defer(|cx| cx.default_global::<Shared>().tapping = None);
}

fn change_held(change: fn(&mut Contacts), w: &mut Window, cx: &mut App) {
    let Some(shared) = cx.try_global::<Shared>() else {
        return;
    };
    let window = id(w);
    let held = shared.held.iter().filter(|(at, _)| *at == window);
    for log in held.map(|(_, log)| log.clone()).collect::<Vec<_>>() {
        log.update(cx, |s, cx| s.change_contacts(change, w, cx))
            .ok();
    }
}

/// The window that shows the log.
pub(super) struct Mount {
    window: WindowId,
    /// Alive while the listeners of the last frame that painted the log are.
    painted: Weak<()>,
    _watch: [Subscription; 2],
}

impl Mount {
    pub(super) fn new(w: &mut Window, cx: &mut Context<VirtualLog>) -> Self {
        let active = cx.observe_window_activation(w, |s, w, cx| {
            if !w.is_window_active() {
                s.release(w, cx)
            }
        });
        let visible = cx.observe_window_visibility(w, |s, _, w, cx| {
            if !w.is_visible() {
                s.release(w, cx)
            }
        });
        Self {
            window: id(w),
            painted: Weak::new(),
            _watch: [active, visible],
        }
    }
}

impl VirtualLog {
    pub(super) fn press(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !tapping(w, cx) {
            self.change_contacts(|c| c.mouse = true, w, cx);
        }
    }

    fn release(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.change_contacts(|c| *c = Contacts::default(), w, cx);
    }

    fn change_contacts(
        &mut self,
        change: fn(&mut Contacts),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was = self.contacts.held();
        change(&mut self.contacts);
        let held = self.contacts.held();
        if was == held {
            return;
        }
        let this = cx.weak_entity();
        let logs = &mut cx.default_global::<Shared>().held;
        logs.retain(|(_, log)| *log != this && log.upgrade().is_some());
        if held {
            logs.push((id(w), this));
        }
        self.log.pointer(held, cx.background_executor().now());
        self.tick(w, cx);
    }

    /// GPUI drops the old listeners after a frame without the log, and another window never hears
    /// them, so a release can go unseen.
    fn painted(&mut self, listener: Weak<()>, w: &mut Window, cx: &mut Context<Self>) {
        let moved = self.mount.window != id(w);
        let missed = self.mount.painted.strong_count() == 0;
        if moved {
            self.mount = Mount::new(w, cx);
            // The last window may close before it runs the frame that scrolling waits for. Two
            // windows can briefly share the log, so do not make each redraw the other.
            self.schedule(w, cx);
        }
        self.mount.painted = listener;
        if self.contacts.held() && (moved || missed) {
            cx.defer_in(w, |s, w, cx| s.release(w, cx));
        }
    }
}

/// Call before painting the rows, so none of them can stop a release first.
pub(super) fn listen(log: WeakEntity<VirtualLog>, hitbox: Hitbox, w: &mut Window, cx: &mut App) {
    let listener = Rc::new(());
    log.update(cx, |s, cx| s.painted(Rc::downgrade(&listener), w, cx))
        .ok();
    w.on_mouse_event(|_: &MouseDownEvent, phase, w, cx| {
        if phase.capture() && w.last_input_was_touch() {
            start_tap(w, cx);
        }
    });
    w.on_mouse_event(|e: &MouseUpEvent, phase, w, cx| {
        if phase.capture() && e.button == MouseButton::Left && !tapping(w, cx) {
            change_held(|c| c.mouse = false, w, cx);
        }
    });
    w.on_mouse_event(|e: &MouseMoveEvent, phase, w, cx| {
        if phase.capture() && e.pressed_button.is_none() {
            change_held(|c| c.mouse = false, w, cx);
        }
    });
    // GPUI reports no end for a touch cancelled before it pans, so contact starts with the pan.
    // Capture sees its end even if a child consumes the scroll.
    w.on_mouse_event(move |e: &ScrollEvent, phase, w, cx| {
        let _painted = &listener;
        if !phase.capture() || e.source != ScrollSource::Touch {
            return;
        }
        match e.touch_phase {
            TouchPhase::Started if hitbox.should_handle_scroll(w) => {
                log.update(cx, |s, cx| s.change_contacts(|c| c.touch = true, w, cx))
                    .ok();
            }
            TouchPhase::Ended | TouchPhase::Cancelled => change_held(|c| c.touch = false, w, cx),
            _ => {}
        }
    });
}
