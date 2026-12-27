//! Follows Enter and Space, so that one press never acts twice.

use super::{Layers, Record, modal_open, presence::end_gestures};
use cujuju_core::overlay::{HeldKeys, KeyPress};
use gpui::{
    App, AppContext, Context, Entity, KeyDownEvent, KeystrokeEvent, Subscription, Window, WindowId,
};
use std::collections::HashMap;

/// What GPUI calls the one desktop platform that reports repeats as new presses.
const WITHOUT_REPEATS: &str = "X11";

#[derive(Default)]
pub(super) struct Keys {
    held: HeldKeys,
    /// What the key-down being handled is.
    current: Option<KeyPress>,
    is_watching: bool,
    windows: HashMap<WindowId, Entity<WindowWatch>>,
}

/// Notices when a window loses the keyboard, whether or not it has a dialog yet.
struct WindowWatch {
    /// Whether another window or app had the keyboard since.
    was_left: bool,
    _subscriptions: [Subscription; 2],
}

impl WindowWatch {
    fn new(was_left: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let id = window.window_handle().window_id();
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            let is_active = window.is_window_active();
            // Both, since another window of this app may have seen some of the keys meanwhile.
            if !is_active || this.was_left {
                doubt_keys(cx);
            }
            this.was_left = !is_active;
            // A dialog that opened while another window was in use has left its drag alone.
            if is_active && modal_open(window, cx) {
                end_gestures(window, cx);
            }
        });
        let closed = cx.on_window_closed(move |cx, closed| {
            if closed == id {
                cx.global_mut::<Layers>().keys.windows.remove(&id);
            }
        });
        Self {
            was_left,
            _subscriptions: [activation, closed],
        }
    }
}

/// Map only Tab and Shift-Tab, leaving window-switching shortcuts alone.
pub(crate) fn tab_arrow(stroke: &gpui::Keystroke) -> Option<&'static str> {
    let mods = stroke.modifiers;
    (stroke.key == "tab" && !mods.control && !mods.platform && !mods.alt && !mods.function)
        .then_some(if mods.shift { "up" } else { "down" })
}

/// The keys that press a focused button.
const ACTIVATION: [&str; 2] = ["enter", "space"];

pub(crate) fn is_activation(key: &str) -> bool {
    ACTIVATION.contains(&key)
}

/// Whether this event may start an action: an unmodified Enter or Space that is not a repeat.
/// Call `watch_keys` first.
pub(crate) fn is_new_activation(event: &KeyDownEvent, cx: &App) -> bool {
    let stroke = &event.keystroke;
    is_activation(&stroke.key)
        && !stroke.modifiers.modified()
        && !current_press(cx).is_repeat(marks_repeats(cx).then_some(event.is_held))
}

/// Follows Enter and Space from now on. Call once while the app starts, before it opens a window.
///
/// Otherwise the first dialog starts this, when either key may be down already. That dialog then
/// ignores the first press of a key if it cannot tell the press from a repeat.
pub fn track_activation_keys(cx: &mut App) {
    start_watching(cx);
}

/// Call before intercepting keys, since interceptors run in the order they were added.
pub(crate) fn watch_keys(cx: &mut App) {
    if start_watching(cx) {
        doubt_keys(cx);
    }
}

/// Call as early in the life of a window as possible. Later calls do nothing.
pub(crate) fn watch_window(window: &mut Window, cx: &mut App) {
    let handle = window.window_handle();
    let id = handle.window_id();
    if cx.default_global::<Layers>().keys.windows.contains_key(&id) {
        return;
    }
    // GPUI lists a window once it has drawn its first frame. No key reached it before.
    let may_have_missed_keys = cx.windows().contains(&handle);
    if may_have_missed_keys {
        doubt_keys(cx);
    }
    let was_left = may_have_missed_keys && !window.is_window_active();
    let watch = cx.new(|cx| WindowWatch::new(was_left, window, cx));
    cx.global_mut::<Layers>().keys.windows.insert(id, watch);
}

/// Call when Enter or Space may have gone down or up unseen, such as while a window was inactive.
fn doubt_keys(cx: &mut App) {
    cx.default_global::<Layers>().keys.held.doubt(&ACTIVATION);
}

/// Returns whether this was the first call.
fn start_watching(cx: &mut App) -> bool {
    let keys = &mut cx.default_global::<Layers>().keys;
    if std::mem::replace(&mut keys.is_watching, true) {
        return false;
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
    true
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

/// Call when focus may leave a surface, after which a release would go unseen.
pub(crate) fn lose_sight_of_keys(cx: &mut App) {
    cx.default_global::<Layers>().keys.held.lose_sight();
}
