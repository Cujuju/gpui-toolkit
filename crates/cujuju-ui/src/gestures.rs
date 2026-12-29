//! The one pointer gesture a workspace or dock runs at a time, followed across the whole window.
use crate::hooks::{DragEnd, DragReason, EscapeOwner, PointerDrag};
use crate::layer::{ModalOpened, modal_open};
use gpui::{
    Context, Entity, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Subscription,
    Window,
};

pub(crate) trait GestureOwner: Sized + 'static {
    fn pointer(&mut self) -> &mut PointerDrag;
    /// Owns Escape while a gesture runs.
    fn gesture_escape(&self) -> &EscapeOwner;
    fn tracking_touch(&self) -> bool {
        false
    }

    /// The button that must stay down.
    fn held_button(&self) -> MouseButton {
        MouseButton::Left
    }
    fn dragged(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>);
    /// Starts a gesture that takes a press before the controls under it see it.
    fn claim_press(&mut self, _: &MouseDownEvent, _: &mut Window, _: &mut Context<Self>) {}
    /// The gesture ended, whether or not it became a drag. Only `Release` commits it.
    fn settled(&mut self, end: DragEnd, window: &mut Window, cx: &mut Context<Self>);

    fn escaped(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_gesture(DragReason::Escape, window, cx);
    }

    fn blurred(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_gesture(DragReason::Blur, window, cx);
    }

    fn end_gesture(&mut self, reason: DragReason, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(end) = self.pointer().finish(reason) {
            self.settled(end, window, cx);
        }
    }

    fn pointer_moved(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tracking_touch() || !self.pointer().active() {
            return;
        }
        // The release happened where this window could not see it.
        if event.pressed_button != Some(self.held_button()) {
            self.end_gesture(DragReason::LostRelease, window, cx);
            return;
        }
        self.dragged(event, window, cx);
        if self.pointer().engaged() {
            cx.stop_propagation();
        }
    }

    fn pointer_released(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tracking_touch() || event.button != self.held_button() {
            return;
        }
        if let Some(end) = self.pointer().release(event) {
            // Pressed controls clear in the capture phase, before this. Ending there drops their click.
            if end.engaged {
                cx.stop_propagation();
            }
            self.settled(end, window, cx);
        } else if self.pointer().take_click() {
            // A cancelled drag still owns this release, even back over the control it began on.
            cx.stop_propagation();
        }
    }

    fn pointer_pressed(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tracking_touch() {
            return;
        }
        self.pointer().disarm();
        if event.button == MouseButton::Right {
            if self.pointer().engaged() {
                cx.stop_propagation();
            }
            self.end_gesture(DragReason::ContextMenu, window, cx);
        } else if event.button == self.held_button() {
            // The button went up where this window could not see it, or it could not go down again.
            self.end_gesture(DragReason::LostRelease, window, cx);
        }
        self.claim_press(event, window, cx);
    }
}

/// Listens to the whole window. Call after the owner's content has painted.
pub(crate) fn listen<T: GestureOwner>(owner: &Entity<T>, window: &mut Window) {
    let this = owner.downgrade();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase.capture() {
            this.update(cx, |this, cx| this.pointer_moved(event, window, cx))
                .ok();
        }
    });
    let this = owner.downgrade();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase.capture() {
            this.update(cx, |this, cx| this.pointer_released(event, window, cx))
                .ok();
        }
    });
    let this = owner.downgrade();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase.capture() {
            this.update(cx, |this, cx| this.pointer_pressed(event, window, cx))
                .ok();
        }
    });
}

/// Ends gestures when the window blurs or a dialog opens, and routes Escape to the owner. Keep
/// the subscriptions.
pub(crate) fn watch<T: GestureOwner>(
    window: &mut Window,
    cx: &mut Context<T>,
) -> [Subscription; 3] {
    let blur = cx.observe_window_activation(window, |this, window, cx| {
        if !window.is_window_active() {
            this.blurred(window, cx);
        }
    });
    let modal = cx.observe_global_in::<ModalOpened>(window, |this, window, cx| {
        if modal_open(window, cx) {
            this.end_gesture(DragReason::LostCapture, window, cx);
        }
    });
    let this = cx.weak_entity();
    let id = window.window_handle().window_id();
    let intercept = cx.intercept_keystrokes(move |event, window, cx| {
        if event.keystroke.key != "escape" || window.window_handle().window_id() != id {
            return;
        }
        let Ok(escape) = this.read_with(cx, |this, _| this.gesture_escape().clone()) else {
            return;
        };
        escape.dismiss(window, cx, |window, cx| {
            this.update(cx, |this, cx| this.escaped(window, cx)).ok();
        });
    });
    [blur, modal, intercept]
}
