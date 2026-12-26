//! Space held as a modifier for a drag, tracked per window.
use gpui::{App, Context, InteractiveElement, Subscription, Window, WindowId};
use std::collections::HashMap;

const SPACE: &str = "space";

/// Windows where Space is down, and whether a drag used it.
#[derive(Default)]
struct HeldSpace(HashMap<WindowId, bool>);
impl gpui::Global for HeldSpace {}

/// Wrap the window's root element, once. GPUI sends keys to the focused element and its ancestors,
/// so only the root sees a release after focus moves. Typing and Space clicks work as before.
pub fn track_held_space<E: InteractiveElement>(root: E) -> E {
    root.capture_key_down(|event, window, cx| {
        let stroke = &event.keystroke;
        if stroke.key == SPACE && !event.is_held && !stroke.modifiers.modified() {
            let id = window.window_handle().window_id();
            cx.default_global::<HeldSpace>().0.insert(id, false);
        }
    })
    .capture_key_up(|event, window, cx| {
        // A drag used this press, so its release must not click the focused control.
        if event.keystroke.key == SPACE && forget(window, cx) == Some(true) {
            window.prevent_default();
        }
    })
}

pub(crate) fn space_held(window: &Window, cx: &App) -> bool {
    cx.try_global::<HeldSpace>()
        .is_some_and(|held| held.0.contains_key(&window.window_handle().window_id()))
}

/// Marks the held Space as spent on a drag.
pub(crate) fn use_held_space(window: &Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    if let Some(used) = cx.default_global::<HeldSpace>().0.get_mut(&id) {
        *used = true;
    }
}

fn forget(window: &Window, cx: &mut App) -> Option<bool> {
    if !space_held(window, cx) {
        return None;
    }
    let id = window.window_handle().window_id();
    cx.global_mut::<HeldSpace>().0.remove(&id)
}

/// Redraws the view as Space goes down or up. Lost focus and an inactive window hide the release,
/// so both count as one.
pub(crate) fn watch_held_space<T: 'static>(
    window: &mut Window,
    cx: &mut Context<T>,
) -> [Subscription; 3] {
    [
        cx.observe_global::<HeldSpace>(|_, cx| cx.notify()),
        cx.on_focus_lost(window, |_, window, cx| {
            forget(window, cx);
        }),
        cx.observe_window_activation(window, |_, window, cx| {
            if !window.is_window_active() {
                forget(window, cx);
            }
        }),
    ]
}
