//! Which windows show a log, and whether the mouse or a finger holds it there.
use super::VirtualLog;
use gpui::{
    AnyWindowHandle, App, Context, Entity, EntityId, FileDropEvent, Global, Hitbox, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollEvent, ScrollSource, Subscription,
    TouchPhase, WeakEntity, Window, WindowId, prelude::*,
};

#[derive(Clone, Copy, Default)]
struct Contacts {
    mouse: bool,
    touch: bool,
}

/// A window that paints the log.
pub(super) struct Mount {
    window: AnyWindowHandle,
    /// Held by the painted listeners, so GPUI releases it once a frame leaves the log out.
    painted: WeakEntity<()>,
    contacts: Contacts,
    _watch: [Subscription; 2],
}

/// A row can stop an event before later logs hear it, so the first log passes a release to every
/// log in its window.
#[derive(Default)]
struct Shared {
    /// The window receiving a tap as a left press and release, which say nothing about the mouse.
    tapping: Option<WindowId>,
    shown: Vec<(WindowId, WeakEntity<VirtualLog>)>,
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

fn change_all(change: fn(&mut Contacts), w: &mut Window, cx: &mut App) {
    let Some(shared) = cx.try_global::<Shared>() else {
        return;
    };
    let window = id(w);
    let shown = shared.shown.iter().filter(|(at, _)| *at == window);
    for log in shown.map(|(_, log)| log.clone()).collect::<Vec<_>>() {
        log.update(cx, |s, cx| s.change_contacts(change, w, cx))
            .ok();
    }
}

impl VirtualLog {
    pub(super) fn held(&self) -> bool {
        let mut contacts = self.mounts.iter().map(|m| m.contacts);
        contacts.any(|c| c.mouse || c.touch)
    }

    pub(super) fn press(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.log.release();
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
        let was = self.held();
        let window = w.window_handle();
        if let Some(mount) = self.mounts.iter_mut().find(|m| m.window == window) {
            change(&mut mount.contacts);
        }
        if self.held() != was {
            self.log.pointer(!was, cx.background_executor().now());
            self.tick(w, cx);
        }
    }

    fn mount(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Entity<()> {
        let window = w.window_handle();
        let mut here = self.mounts.iter().filter(|m| m.window == window);
        if let Some(painted) = here.find_map(|m| m.painted.upgrade()) {
            return painted;
        }
        let painted = cx.new(|_| ());
        let entity = painted.entity_id();
        cx.observe_release(&painted, move |s, _, cx| s.unmount(entity, cx))
            .detach();
        let active = cx.observe_window_activation(w, |s, w, cx| {
            if !w.is_window_active() {
                s.release(w, cx)
            }
        });
        let visible = cx.observe_window_visibility(w, |s, _, w, cx| {
            if w.is_visible() {
                s.schedule(w, cx);
            } else {
                s.release(w, cx);
                s.hand_over(w.window_handle(), cx);
            }
        });
        // First, ahead of a mount in this window that is about to be released.
        let mount = Mount {
            window,
            painted: painted.downgrade(),
            contacts: Contacts::default(),
            _watch: [active, visible],
        };
        self.mounts.insert(0, mount);
        let log = cx.weak_entity();
        let shown = &mut cx.default_global::<Shared>().shown;
        shown.retain(|(_, log)| log.upgrade().is_some());
        shown.push((window.window_id(), log));
        self.schedule(w, cx);
        painted
    }

    /// Lets go of what the window held, since it will not report a release.
    fn unmount(&mut self, painted: EntityId, cx: &mut Context<Self>) {
        let was = self.held();
        let mut mounts = self.mounts.iter();
        let Some(i) = mounts.position(|m| m.painted.entity_id() == painted) else {
            return;
        };
        let window = self.mounts.remove(i).window;
        let gone = (window.window_id(), cx.weak_entity());
        let shown = &mut cx.default_global::<Shared>().shown;
        if let Some(i) = shown.iter().position(|entry| *entry == gone) {
            shown.remove(i);
        }
        if was && !self.held() {
            self.log.pointer(false, cx.background_executor().now());
            cx.notify();
        }
        self.hand_over(window, cx);
    }

    /// A closed or hidden window never runs the frame that scrolling waits for.
    fn hand_over(&mut self, from: AnyWindowHandle, cx: &mut Context<Self>) {
        let others = self.mounts.iter().map(|m| m.window);
        for window in others.filter(|w| *w != from).collect::<Vec<_>>() {
            let log = cx.weak_entity();
            cx.defer(move |cx| {
                window
                    .update(cx, |_, w, cx| {
                        if w.is_visible() {
                            log.update(cx, |s, cx| s.schedule(w, cx)).ok();
                        }
                    })
                    .ok();
            });
        }
    }
}

/// Call before painting the rows, so none of them can stop a release first.
pub(super) fn listen(log: WeakEntity<VirtualLog>, hitbox: Hitbox, w: &mut Window, cx: &mut App) {
    let Ok(painted) = log.update(cx, |s, cx| s.mount(w, cx)) else {
        return;
    };
    w.on_mouse_event(|_: &MouseDownEvent, phase, w, cx| {
        if phase.capture() && w.last_input_was_touch() {
            start_tap(w, cx);
        }
    });
    w.on_mouse_event(|e: &MouseUpEvent, phase, w, cx| {
        if phase.capture() && e.button == MouseButton::Left && !tapping(w, cx) {
            change_all(|c| c.mouse = false, w, cx);
        }
    });
    w.on_mouse_event(|e: &MouseMoveEvent, phase, w, cx| {
        if phase.capture() && e.pressed_button.is_none() {
            change_all(|c| c.mouse = false, w, cx);
        }
    });
    // The platform takes over a drag that leaves the window, and reports no release.
    w.on_mouse_event(|e: &FileDropEvent, phase, w, cx| {
        if phase.capture() && matches!(e, FileDropEvent::Ended) {
            change_all(|c| c.mouse = false, w, cx);
        }
    });
    // GPUI reports no end for a touch cancelled before it pans, so contact starts with the pan.
    // Capture sees its end even if a child consumes the scroll.
    w.on_mouse_event(move |e: &ScrollEvent, phase, w, cx| {
        let _painted = &painted;
        if !phase.capture() || e.source != ScrollSource::Touch {
            return;
        }
        match e.touch_phase {
            TouchPhase::Started if hitbox.should_handle_scroll(w) => {
                log.update(cx, |s, cx| s.change_contacts(|c| c.touch = true, w, cx))
                    .ok();
            }
            TouchPhase::Ended | TouchPhase::Cancelled => change_all(|c| c.touch = false, w, cx),
            _ => {}
        }
    });
}
