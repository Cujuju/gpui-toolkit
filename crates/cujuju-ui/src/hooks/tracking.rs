use super::{DragEnd, DragReason, PointerDrag, escape_pressed};
use crate::layer::{ModalOpened, Page, mark_page, modal_open, overlay_probe, watch_window};
use gpui::{
    App, Context, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Point, Styled, TouchDragEvent, TouchPhase, Window, canvas,
    div,
};

/// Use one tracker per gesture. Mount drag_target last inside its relative press target.
pub trait DragTarget: Sized + 'static {
    fn drag(&mut self) -> &mut PointerDrag;
    fn started(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>);
    fn moved(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>);
    fn ended(&mut self, end: DragEnd, window: &mut Window, cx: &mut App);

    fn cancel(&mut self, reason: DragReason, window: &mut Window, cx: &mut App) {
        if let Some(end) = self.drag().finish(reason) {
            self.drag().release_capture(window);
            self.ended(end, window, cx);
        }
    }

    fn escape_drag(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if escape_pressed(event, window) && self.drag().active() {
            if self.drag().engaged() {
                window.prevent_default();
                cx.stop_propagation();
            }
            self.cancel(DragReason::Escape, window, cx);
            cx.notify();
        }
    }
}

pub fn observe_drag<T: DragTarget>(window: &mut Window, cx: &mut Context<T>) {
    cx.observe_window_activation(window, |s, w, cx| {
        if !w.is_window_active() {
            s.cancel(DragReason::Blur, w, cx);
            cx.notify();
        }
    })
    .detach();
    // A dialog keeps the release of a touch from the page beneath it.
    cx.observe_global_in::<ModalOpened>(window, |s, w, cx| {
        if s.drag().active() && modal_open(w, cx) {
            s.cancel(DragReason::LostCapture, w, cx);
            cx.notify();
        }
    })
    .detach();
    cx.on_release_in(window, |s, w, cx| {
        s.cancel(DragReason::Dispose, w, cx);
        if !s.drag().touch && s.drag().take_click() {
            cx.default_global::<OrphanReleases>()
                .0
                .insert(w.window_handle().window_id());
        }
    })
    .detach();
}

pub fn drag_target<T: DragTarget>(cx: &Context<T>) -> impl IntoElement + use<T> {
    let view = cx.weak_entity();
    canvas(
        |bounds, w, _| w.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
        move |_, hit, w, _| {
            let weak = view.clone();
            let target = hit.id;
            w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                if !phase.capture() {
                    return;
                }
                weak.update(cx, |s, cx| {
                    if e.button == MouseButton::Left && s.drag().active() && !s.drag().touch {
                        s.cancel(DragReason::LostRelease, w, cx);
                        cx.notify();
                    }
                    s.drag().disarm();
                    if e.button == MouseButton::Right && s.drag().engaged() {
                        s.cancel(DragReason::ContextMenu, w, cx);
                        cx.notify();
                    } else if e.button == MouseButton::Left && hit.is_hovered(w) {
                        if s.drag().touch && s.drag().active() {
                            return;
                        }
                        s.drag().press(false);
                        s.drag().capture(hit.id, w);
                        s.started(e.position, w, cx);
                        cx.notify();
                    }
                })
                .ok();
            });
            let weak = view.clone();
            w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                if !phase.capture() {
                    return;
                }
                weak.update(cx, |s, cx| {
                    if !s.drag().active() || s.drag().touch {
                        return;
                    }
                    if s.drag().lost_capture(w) {
                        s.cancel(DragReason::LostCapture, w, cx);
                    } else if e.pressed_button.is_none() {
                        s.cancel(DragReason::LostRelease, w, cx);
                    } else if e.pressed_button == Some(MouseButton::Left) {
                        s.moved(e.position, w, cx);
                    }
                    cx.notify();
                })
                .ok();
            });
            let weak = view.clone();
            w.on_mouse_event(move |e: &MouseUpEvent, phase, w, cx| {
                if !phase.capture() || e.button != MouseButton::Left {
                    return;
                }
                weak.update(cx, |s, cx| {
                    if s.drag().touch || (!s.drag().active() && !s.drag().awaiting_click()) {
                        return;
                    }
                    if s.drag().lost_capture(w) {
                        s.cancel(DragReason::LostCapture, w, cx);
                    } else if let Some(end) = s.drag().release(e) {
                        s.drag().release_capture(w);
                        s.ended(end, w, cx);
                    }
                    if s.drag().take_click() {
                        w.prevent_default();
                        cx.stop_propagation();
                    }
                    cx.notify();
                })
                .ok();
            });
            w.on_mouse_event(move |e: &TouchDragEvent, phase, w, cx| {
                if !phase.bubble() {
                    return;
                }
                view.update(cx, |s, cx| {
                    match e.phase {
                        TouchPhase::Started if target.is_hovered(w) && !s.drag().active() => {
                            w.prevent_default();
                            cx.stop_propagation();
                            s.drag().press(false);
                            s.drag().touch = true;
                            s.started(e.position, w, cx);
                        }
                        _ if !s.drag().touch || !s.drag().active() => return,
                        TouchPhase::Moved => s.moved(e.position, w, cx),
                        TouchPhase::Cancelled => s.cancel(DragReason::PointerCancel, w, cx),
                        TouchPhase::Ended => {
                            s.moved(e.position, w, cx);
                            if let Some(mut end) = s.drag().finish(DragReason::Release) {
                                end.touch_release = Some(e.clone());
                                s.ended(end, w, cx);
                            }
                        }
                        _ => return,
                    }
                    cx.notify();
                })
                .ok();
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

#[derive(Default)]
struct OrphanReleases(std::collections::HashSet<gpui::WindowId>);
impl gpui::Global for OrphanReleases {}

/// Mount once at the window root to intercept releases after a drag view unmounts. Dialogs also
/// learn here that the window lost the keyboard before they were created.
pub fn drag_click_guard() -> impl IntoElement {
    // GPUI clears pending presses in capture order. Intercept after that cleanup, before bubble dispatches clicks.
    const AFTER_CLICK_TARGETS: usize = usize::MAX;
    let guard = canvas(
        |_, _, _| (),
        |_, _, w, cx| {
            watch_window(w, cx);
            if !cx.has_global::<OrphanReleases>() {
                cx.set_global(OrphanReleases::default());
                cx.on_window_closed(|cx, id| {
                    cx.global_mut::<OrphanReleases>().0.remove(&id);
                })
                .detach();
            }
            let id = w.window_handle().window_id();
            w.on_mouse_event(move |_: &MouseDownEvent, phase, _, cx| {
                if phase.capture() {
                    cx.global_mut::<OrphanReleases>().0.remove(&id);
                }
            });
            w.on_mouse_event(move |e: &MouseUpEvent, phase, w, cx| {
                if phase.capture()
                    && e.button == MouseButton::Left
                    && cx.global_mut::<OrphanReleases>().0.remove(&id)
                {
                    w.prevent_default();
                    cx.stop_propagation();
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full();
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .child(overlay_probe(|_, w, cx| mark_page(Page::Root, w, cx)))
        .child(gpui::deferred(guard).with_priority(AFTER_CLICK_TARGETS))
}
