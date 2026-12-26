//! Routes window pointer events to the workspace's one active gesture.
use super::workspace::{Gesture, TilingWorkspace};
use crate::gestures::GestureOwner;
use crate::hooks::{DragEnd, DragReason, EscapeOwner, PointerDrag};
use gpui::{Context, MouseMoveEvent, Window};

impl TilingWorkspace {
    /// Starts a gesture from a press. A press still in progress is abandoned.
    pub(super) fn begin_gesture(
        &mut self,
        gesture: Gesture,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.end_gesture(DragReason::Dispose, window, cx);
        self.pointer.press(false);
        self.gesture = gesture;
        self.escape.open(None, false);
        self.sync_overlay(cx);
    }
}

impl GestureOwner for TilingWorkspace {
    fn pointer(&mut self) -> &mut PointerDrag {
        &mut self.pointer
    }

    fn gesture_escape(&self) -> &EscapeOwner {
        &self.escape
    }

    fn dragged(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        match self.gesture {
            Gesture::Idle => {}
            Gesture::Dock(_) => self.move_dock(event.position, window, cx),
            Gesture::Resize(_) => self.move_resize(event.position, event.modifiers, window, cx),
            Gesture::Tab(_) => self.move_tab_drag(event.position, window, cx),
        }
        self.sync_overlay(cx);
    }

    fn settled(&mut self, end: DragEnd, window: &mut Window, cx: &mut Context<Self>) {
        if self.placing.is_none() {
            self.escape.close();
        }
        match std::mem::take(&mut self.gesture) {
            Gesture::Idle => {}
            Gesture::Dock(drag) => self.finish_dock(drag, end, window, cx),
            Gesture::Resize(drag) => self.finish_resize(*drag, end, window, cx),
            Gesture::Tab(drag) => self.finish_tab(drag, end, cx),
        }
        self.sync_overlay(cx);
    }

    fn escaped(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pointer.active() {
            self.end_gesture(DragReason::Escape, window, cx);
        } else {
            self.cancel_placing(window, cx);
        }
    }

    fn blurred(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_gesture(DragReason::Blur, window, cx);
        self.cancel_placing(window, cx);
    }
}
