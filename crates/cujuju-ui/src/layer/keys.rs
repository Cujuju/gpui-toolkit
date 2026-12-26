//! Follows Enter and Space, so that one press never acts twice.

use super::{Layers, Record};
use cujuju_core::overlay::{HeldKeys, KeyPress};
use gpui::{App, KeystrokeEvent, Window};

/// What GPUI calls the one desktop platform that reports repeats as new presses.
const WITHOUT_REPEATS: &str = "X11";

#[derive(Default)]
pub(super) struct Keys {
    held: HeldKeys,
    /// What the key-down being handled is.
    current: Option<KeyPress>,
    is_watching: bool,
}

/// Whether a key presses the focused button.
pub(crate) fn is_activation(key: &str) -> bool {
    matches!(key, "enter" | "space")
}

/// Call before intercepting keys, since interceptors run in the order they were added.
pub(crate) fn watch_keys(cx: &mut App) {
    let keys = &mut cx.default_global::<Layers>().keys;
    if std::mem::replace(&mut keys.is_watching, true) {
        return;
    }
    cx.intercept_keystrokes(|event, window, cx| {
        let key = &event.keystroke.key;
        if is_activation(key) {
            let watched = sees_release(window, cx);
            let keys = &mut cx.global_mut::<Layers>().keys;
            keys.current = Some(keys.held.press(key, watched));
        }
    })
    .detach();
}

/// Keys go to what has focus, so a surface sees the release only while it holds focus.
fn sees_release(window: &Window, cx: &App) -> bool {
    let Some(focus) = window.focused(cx) else {
        return false;
    };
    let id = window.window_handle().window_id();
    let mut open = cx.global::<Layers>().open_in(id);
    open.any(|(_, record): (_, std::rc::Rc<Record>)| record.holds(&focus, window))
}

/// What the Enter or Space being handled is.
pub(crate) fn current_press(cx: &App) -> KeyPress {
    let current = cx.global::<Layers>().keys.current;
    current.unwrap_or(KeyPress::New)
}

pub(crate) fn marks_repeats(cx: &App) -> bool {
    cx.compositor_name() != WITHOUT_REPEATS
}

/// Whether a key binding could take this key before the focused element sees it.
pub(crate) fn is_bound(event: &KeystrokeEvent, window: &Window, cx: &App) -> bool {
    let keymap = cx.key_bindings();
    let input = std::slice::from_ref(&event.keystroke);
    let (bindings, is_pending) = keymap
        .borrow()
        .bindings_for_input(input, &event.context_stack);
    window.has_pending_keystrokes() || is_pending || !bindings.is_empty()
}

pub(crate) fn release_key(key: &str, cx: &mut App) {
    if is_activation(key) && cx.has_global::<Layers>() {
        cx.global_mut::<Layers>().keys.held.release(key);
    }
}

/// Call when focus may leave a surface or its window, where a release would go unseen.
pub(crate) fn lose_sight_of_keys(cx: &mut App) {
    cx.default_global::<Layers>().keys.held.lose_sight();
}
