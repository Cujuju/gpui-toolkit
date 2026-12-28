use super::*;
use crate::controls::presence::on_gesture_lost;
pub(super) type OnDrag = Rc<dyn Fn(SliderDrag, &mut Window, &mut App)>;

pub(super) struct SliderState {
    pub focus: FocusHandle,
    pub drag: PointerDrag,
    pub bounds: Bounds<Pixels>,
    pub hitbox: Option<HitboxId>,
    // Keep the listener that began this edit across controlled re-renders.
    pub listener: Option<OnDrag>,
    keys: Option<gpui::Subscription>,
    _lost: [gpui::Subscription; 2],
}

impl SliderState {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.on_release_in(window, |state, window, cx| {
            if let Some(listener) = state.finish(DragReason::Dispose, window) {
                listener(SliderDrag::Cancel, window, cx);
            }
        })
        .detach();
        Self {
            focus: cx.focus_handle(),
            drag: PointerDrag::default(),
            bounds: Bounds::default(),
            hitbox: None,
            listener: None,
            keys: None,
            _lost: on_gesture_lost(window, cx, |state, w, cx| {
                Self::cancel(state, DragReason::Blur, w, cx)
            }),
        }
    }

    pub fn finish(&mut self, reason: DragReason, window: &mut Window) -> Option<OnDrag> {
        self.drag.finish(reason)?;
        self.drag.release_capture(window);
        self.keys = None;
        self.listener.take()
    }

    pub fn cancel(state: &Entity<Self>, reason: DragReason, window: &mut Window, cx: &mut App) {
        if let Some(listener) = state.update(cx, |s, _| s.finish(reason, window)) {
            listener(SliderDrag::Cancel, window, cx);
        }
    }

    pub fn start(
        state: &Entity<Self>,
        listener: Option<OnDrag>,
        change: &Change,
        x: Pixels,
        window: &mut Window,
        cx: &mut App,
    ) {
        Self::cancel(state, DragReason::LostRelease, window, cx);
        // A preview can outlive focus on the slider, for example after Tab.
        let keys = listener.as_ref().map(|_| {
            let source = window.window_handle();
            let weak = state.downgrade();
            cx.intercept_keystrokes(move |event, window, cx| {
                if source != window.window_handle() || window.default_prevented() {
                    return;
                }
                let key = event.keystroke.key.as_str();
                if !matches!(
                    key,
                    "escape" | "up" | "down" | "left" | "right" | "home" | "end"
                ) {
                    return;
                }
                let Some(state) = weak.upgrade() else { return };
                if state.read(cx).listener.is_none() {
                    return;
                }
                cx.stop_propagation();
                window.prevent_default();
                if key == "escape" {
                    Self::cancel(&state, DragReason::Escape, window, cx);
                }
            })
        });
        state.update(cx, |s, _| {
            s.keys = keys;
            s.listener = listener;
            s.capture(window);
        });
        Self::preview(state, change, x, window, cx);
    }

    pub fn capture(&mut self, window: &mut Window) {
        self.drag.press(true);
        if let Some(id) = self.hitbox {
            self.drag.capture(id, window);
        }
    }

    fn preview(
        state: &Entity<Self>,
        change: &Change,
        x: Pixels,
        window: &mut Window,
        cx: &mut App,
    ) {
        let s = state.read(cx);
        let value = change.pointer_value(x, s.bounds);
        if let Some(listener) = s.listener.clone() {
            listener(SliderDrag::Preview(value), window, cx);
        } else if change.mixed || value != change.value {
            (change.listener)(value, window, cx);
        }
    }

    pub fn watch(state: Entity<Self>, change: Change, window: &mut Window) {
        let preview = change.clone();
        Self::track(
            state,
            window,
            move |state, event, window, cx| {
                Self::preview(state, &preview, event.position.x, window, cx);
            },
            Some(change),
        );
    }

    pub fn track(
        state: Entity<Self>,
        window: &mut Window,
        on_move: impl Fn(&Entity<Self>, &MouseMoveEvent, &mut Window, &mut App) + 'static,
        transaction: Option<Change>,
    ) {
        let moved = state.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Capture || !moved.read(cx).drag.active() {
                return;
            }
            if moved.read(cx).drag.lost_capture(window) {
                Self::cancel(&moved, DragReason::LostCapture, window, cx);
            } else if event.pressed_button == Some(MouseButton::Left) {
                on_move(&moved, event, window, cx);
            } else {
                Self::cancel(&moved, DragReason::LostRelease, window, cx);
            }
        });
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase != DispatchPhase::Capture
                || event.button != MouseButton::Left
                || !state.read(cx).drag.active()
            {
                return;
            }
            if state.read(cx).drag.lost_capture(window) {
                Self::cancel(&state, DragReason::LostCapture, window, cx);
            } else if let Some(listener) =
                state.update(cx, |s, _| s.finish(DragReason::Release, window))
            {
                let result = match &transaction {
                    Some(change) => SliderDrag::Commit(
                        change.pointer_value(event.position.x, state.read(cx).bounds),
                    ),
                    None => SliderDrag::Cancel,
                };
                listener(result, window, cx);
            }
        });
    }
}
