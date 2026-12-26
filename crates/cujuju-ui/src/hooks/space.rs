//! Space held as a modifier for a drag, tracked per window.
use crate::layer::{marks_repeats, modal_open, release_key};
use gpui::{App, AppContext, Context, Entity, InteractiveElement, Subscription, Window, WindowId};
use std::collections::HashMap;

const SPACE: &str = "space";

struct Hold {
    down: bool,
    /// A drag used this press, so its release must not click the focused control.
    spent: bool,
    /// The press belongs to a dialog, which may have closed since.
    claimed: bool,
    _lapse: Entity<Lapse>,
}

/// Lives as long as the window's record, so a hold ends even while nothing here reads it.
struct Lapse {
    _subscriptions: [Subscription; 2],
}

#[derive(Default)]
struct HeldSpace(HashMap<WindowId, Hold>);
impl gpui::Global for HeldSpace {}

/// Wrap the window's root element, once. GPUI sends keys to the focused element and its ancestors,
/// so only the root sees a release after focus moves. Dialogs also learn here that Enter or Space
/// was released on the page. Typing and Space clicks work as before.
pub fn track_held_space<E: InteractiveElement>(root: E) -> E {
    root.capture_key_down(|event, window, cx| {
        let stroke = &event.keystroke;
        if stroke.key != SPACE || event.is_held || stroke.modifiers.modified() {
            return;
        }
        if window.default_prevented() || modal_open(window, cx) {
            claim_space(window, cx);
        } else {
            press(window, cx);
        }
    })
    .capture_key_up(|event, window, cx| {
        release_key(&event.keystroke.key, cx);
        if event.keystroke.key != SPACE {
            return;
        }
        let spent = change(window, cx, |hold| {
            hold.down = false;
            hold.claimed = false;
            std::mem::take(&mut hold.spent)
        });
        if spent == Some(true) {
            window.prevent_default();
        }
    })
}

fn press(window: &mut Window, cx: &mut App) {
    start(window, cx, |hold| {
        if hold.claimed {
            return;
        }
        // X11 reports key repeats as new presses, which must not renew a spent one.
        hold.spent &= hold.down;
        hold.down = true;
    });
}

/// Keeps the page from using this press of Space until its release.
pub(crate) fn claim_space(window: &mut Window, cx: &mut App) {
    start(window, cx, |hold| {
        hold.down = false;
        hold.claimed = true;
    });
}

/// Changes the window's record, and creates it first if needed.
fn start(window: &mut Window, cx: &mut App, change: impl FnOnce(&mut Hold)) {
    if !cx.has_global::<HeldSpace>() {
        cx.set_global(HeldSpace::default());
        cx.on_window_closed(|cx, id| {
            cx.global_mut::<HeldSpace>().0.remove(&id);
        })
        .detach();
    }
    let id = window.window_handle().window_id();
    if !cx.global::<HeldSpace>().0.contains_key(&id) {
        let hold = Hold {
            down: false,
            spent: false,
            claimed: false,
            _lapse: cx.new(|cx| Lapse::new(window, cx)),
        };
        cx.global_mut::<HeldSpace>().0.insert(id, hold);
    }
    self::change(window, cx, change);
}

impl Lapse {
    /// Lost focus and an inactive window hide the release, so neither leaves Space held. A spent
    /// press stays spent, since its release may still arrive. A claim ends only where a later press
    /// cannot be a repeat of the same one.
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            _subscriptions: [
                cx.on_focus_lost(window, |_, window, cx| Self::lapse(window, cx)),
                cx.observe_window_activation(window, |_, window, cx| {
                    if !window.is_window_active() {
                        Self::lapse(window, cx);
                    }
                }),
            ],
        }
    }

    fn lapse(window: &Window, cx: &mut App) {
        let marks_repeats = marks_repeats(cx);
        change(window, cx, |hold| {
            hold.down = false;
            hold.claimed &= !marks_repeats;
        });
    }
}

fn change<R>(window: &Window, cx: &mut App, change: impl FnOnce(&mut Hold) -> R) -> Option<R> {
    let id = window.window_handle().window_id();
    if !cx.try_global::<HeldSpace>()?.0.contains_key(&id) {
        return None;
    }
    cx.global_mut::<HeldSpace>().0.get_mut(&id).map(change)
}

pub(crate) fn space_held(window: &Window, cx: &App) -> bool {
    let id = window.window_handle().window_id();
    cx.try_global::<HeldSpace>()
        .and_then(|held| held.0.get(&id))
        .is_some_and(|hold| hold.down)
}

/// Marks the held Space as spent on a drag.
pub(crate) fn use_held_space(window: &Window, cx: &mut App) {
    change(window, cx, |hold| hold.spent = true);
}

/// Redraws the view as Space goes down or up.
pub(crate) fn watch_held_space<T: 'static>(cx: &mut Context<T>) -> Subscription {
    cx.observe_global::<HeldSpace>(|_, cx| cx.notify())
}
