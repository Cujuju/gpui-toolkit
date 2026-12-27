//! Controlled shortcut recording. The host decides which bindings to accept and how to store them.

use super::{Button, presence::Presence, support::On};
use crate::{HostStyle, theme::theme};
use gpui::{
    App, Context, Element, ElementId, FocusHandle, FontWeight, IntoElement, KeybindingKeystroke,
    RenderOnce, SharedString, StyleRefinement, Subscription, Window, div, prelude::*, px,
};
use std::rc::Rc;

const MIN_WIDTH: f32 = 21.;
const PADDING: f32 = 5.;
const RADIUS: f32 = 4.;
const FONT_SIZE: f32 = 11.;
const LINE_HEIGHT: f32 = 19.;

#[derive(IntoElement)]
pub struct Keycap {
    label: SharedString,
    style: Option<Box<StyleRefinement>>,
}

/// Draw a preformatted key name or platform glyph.
pub fn keycap(label: impl Into<SharedString>) -> Keycap {
    Keycap {
        label: label.into(),
        style: None,
    }
}

impl Keycap {
    #[must_use]
    pub fn with_style(mut self, style: StyleRefinement) -> Self {
        self.style = Some(Box::new(style));
        self
    }
}
impl RenderOnce for Keycap {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = theme(window, cx);
        div()
            .min_w(px(MIN_WIDTH))
            .text_center()
            .px(px(PADDING))
            .rounded(px(RADIUS))
            .bg(t.surface_2)
            .border_1()
            .border_b_2()
            .border_color(t.border)
            .text_size(px(FONT_SIZE))
            .line_height(px(LINE_HEIGHT))
            .font_weight(FontWeight::MEDIUM)
            .host_style(self.style.as_deref())
            .child(self.label)
    }
}

#[derive(Debug, Clone)]
pub enum ShortcutEvent {
    Start,
    Cancel,
    /// Mapped by the active keyboard layout. Keep recording to reject an invalid binding.
    Key(KeybindingKeystroke),
}

#[derive(IntoElement)]
pub struct ShortcutRecorder {
    target: Button,
    recording: bool,
    scope: Option<FocusHandle>,
    listener: On<ShortcutEvent>,
}

/// Supply a named button with the desired keycaps, prompt and styling. Tab stays with
/// the host. Escape and leaving the focus scope request cancellation.
pub fn shortcut_recorder(
    target: Button,
    recording: bool,
    on_event: impl Fn(ShortcutEvent, &mut Window, &mut App) + 'static,
) -> ShortcutRecorder {
    ShortcutRecorder {
        target,
        recording,
        scope: None,
        listener: Rc::new(on_event),
    }
}

impl ShortcutRecorder {
    /// Include sibling controls such as Clear. Track this handle on the enclosing row.
    /// Handle outside presses on that row with `on_mouse_down_out` instead of on the button.
    #[must_use]
    pub fn focus_scope(mut self, scope: &FocusHandle) -> Self {
        self.scope = Some(scope.clone());
        self
    }
}

struct Recorder {
    presence: Presence,
    focus: FocusHandle,
    scope: FocusHandle,
    listener: Option<On<ShortcutEvent>>,
    _keys: Subscription,
    blur: Option<Subscription>,
}
impl Recorder {
    fn new(window: &Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let source = window.window_handle();
        let weak = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            let key = event.keystroke.key.as_str();
            if key == "tab" || source != window.window_handle() || window.default_prevented() {
                return;
            }
            let Some(state) = weak.upgrade() else { return };
            let recorder = state.read(cx);
            if !recorder.presence.is_shown() {
                return;
            }
            let Some(listener) = recorder.listener.clone() else {
                return;
            };
            let action = if key == "escape" && recorder.scope.contains_focused(window, cx) {
                ShortcutEvent::Cancel
            } else if recorder.focus.is_focused(window) {
                ShortcutEvent::Key(
                    cx.keyboard_mapper()
                        .map_key_equivalent(event.keystroke.clone(), false),
                )
            } else {
                return;
            };
            window.prevent_default();
            cx.stop_propagation();
            listener(action, window, cx);
        });
        Self {
            presence: Presence::default(),
            scope: focus.clone(),
            focus,
            listener: None,
            _keys: keys,
            blur: None,
        }
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(listener) = self.listener.take() {
            listener(ShortcutEvent::Cancel, window, cx);
        }
    }

    fn watch(&mut self, scope: FocusHandle, window: &mut Window, cx: &mut Context<Self>) {
        if self.scope == scope && self.blur.is_some() {
            return;
        }
        self.blur = Some(cx.on_focus_out(&scope, window, |recorder, _, window, cx| {
            recorder.cancel(window, cx);
        }));
        self.scope = scope;
    }
}

impl RenderOnce for ShortcutRecorder {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let disabled = self.target.disabled;
        let target = self.target.into_div();
        if disabled {
            return target;
        }
        let standalone = self.scope.is_none();
        let id = Element::id(&target).expect("stateful recorder target");
        let state = window.use_keyed_state(ElementId::from((id, "recorder")), cx, |w, cx| {
            Recorder::new(w, cx)
        });
        let focus = state.update(cx, |state, cx| {
            state.watch(
                self.scope.unwrap_or_else(|| state.focus.clone()),
                window,
                cx,
            );
            state.listener = self.recording.then(|| self.listener.clone());
            state.focus.clone()
        });
        let presence = state.read(cx).presence.clone();
        let weak = state.downgrade();
        let sensor = presence.track(window, cx, move |window, cx| {
            weak.update(cx, |recorder, cx| recorder.cancel(window, cx))
                .ok();
        });
        target
            .when(standalone && self.recording, |target| {
                target.on_mouse_down_out(move |_, window, cx| {
                    state.update(cx, |recorder, cx| recorder.cancel(window, cx));
                })
            })
            .track_focus(&focus)
            .child(sensor)
            .on_click(move |_, window, cx| {
                window.focus(&focus, cx);
                if !self.recording {
                    (self.listener)(ShortcutEvent::Start, window, cx);
                }
            })
    }
}
