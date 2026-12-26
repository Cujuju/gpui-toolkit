//! Routes window pointer events to the workspace's one active gesture.
use super::workspace::{Gesture, TilingWorkspace};
use crate::hooks::{DragEnd, DragReason};
use gpui::{Context, Entity, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Window};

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
        cx.notify();
    }

    pub(super) fn end_gesture(
        &mut self,
        reason: DragReason,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(end) = self.pointer.finish(reason) {
            self.settle(end, window, cx);
        }
    }

    fn settle(&mut self, end: DragEnd, window: &mut Window, cx: &mut Context<Self>) {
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

    fn pointer_moved(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.pointer.active() {
            return;
        }
        // The release happened where this window could not see it.
        if event.pressed_button != Some(MouseButton::Left) {
            self.end_gesture(DragReason::LostRelease, window, cx);
            return;
        }
        match self.gesture {
            Gesture::Idle => {}
            Gesture::Dock(_) => self.move_dock(event.position, window, cx),
            Gesture::Resize(_) => self.move_resize(event.position, event.modifiers, window, cx),
            Gesture::Tab(_) => self.move_tab_drag(event.position, window, cx),
        }
        if self.pointer.engaged() {
            cx.stop_propagation();
        }
        self.sync_overlay(cx);
    }

    fn pointer_released(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left {
            return;
        }
        if let Some(end) = self.pointer.release(event) {
            // Pressed controls clear in the capture phase, before this. Ending there drops their click.
            if end.engaged {
                cx.stop_propagation();
            }
            self.settle(end, window, cx);
        }
    }
}

/// Listens to the whole window. Call after the workspace's content has painted.
pub(super) fn listen(workspace: &Entity<TilingWorkspace>, window: &mut Window) {
    let this = workspace.downgrade();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase.capture() {
            this.update(cx, |this, cx| this.pointer_moved(event, window, cx))
                .ok();
        }
    });
    let this = workspace.downgrade();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase.capture() {
            this.update(cx, |this, cx| this.pointer_released(event, window, cx))
                .ok();
        }
    });
    let this = workspace.downgrade();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase.capture() && event.button == MouseButton::Right {
            this.update(cx, |this, cx| {
                if this.pointer.engaged() {
                    cx.stop_propagation();
                }
                this.end_gesture(DragReason::ContextMenu, window, cx);
            })
            .ok();
        }
    });
}
