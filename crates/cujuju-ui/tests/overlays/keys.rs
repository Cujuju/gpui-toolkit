//! Held keys, and keys that a surface above a dialog did not take.

use crate::rounds::{Stage, stacks, stage};
use crate::*;
use cujuju_ui::hooks::{track_activation_keys, track_held_space};
use cujuju_ui::{
    alert_dialog::{AlertDialog, AlertDialogOptions, Confirm},
    popover::{PopoverState, anchored_popover, popover_anchor},
};
use gpui::{KeyBinding, Task};

gpui::actions!(key_tests, [PageShortcut]);

/// A held key repeats without a release in between.
pub(crate) fn key_down(key: &'static str, is_held: bool, cx: &mut VisualTestContext) {
    cx.simulate_event(KeyDownEvent {
        keystroke: Keystroke::parse(key).unwrap(),
        is_held,
        prefer_character_input: false,
    });
    cx.run_until_parked_with_frame();
}

pub(crate) fn key_up(key: &'static str, cx: &mut VisualTestContext) {
    let keystroke = Keystroke::parse(key).unwrap();
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked_with_frame();
}

/// A popover over the buttons of a dialog. It does not take focus.
fn covered(cx: &mut TestAppContext) -> (Stage, Entity<PopoverState>, VisualTestContext) {
    let ((stage, state, page), _, mut visual) = host(
        cx,
        |window, cx| {
            let state = cx.new(|cx| PopoverState::new(window, cx));
            (Stage::new(&[], window, cx), state, cx.focus_handle())
        },
        |(stage, state, page), _, _| {
            let anchor = popover_anchor(state, div().size(px(20.)));
            let log = stage.pressed.clone();
            div()
                .size_full()
                .track_focus(page)
                .on_action(move |_: &PageShortcut, _, _| note(&log, "page"))
                .child(place(300., 180., 20., 20.).child(anchor))
                .child(anchored_popover(state, div().w(px(350.)).h(px(210.))))
                .child(stage.dialog.clone())
        },
    );
    let cx = &mut visual;
    cx.move_focus(&page);
    stage.ask(cx);
    cx.run_until_parked_with_frame();
    cx.press("tab");
    (stage, state, visual)
}

fn cover(state: &Entity<PopoverState>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
    cx.run_until_parked_with_frame();
    assert!(state.read_with(cx, |state, _| state.is_shown()));
}

#[gpui::test]
fn a_key_held_since_the_dialog_was_covered_does_not_confirm(cx: &mut TestAppContext) {
    let (stage, state, ref mut cx) = covered(cx);
    for key in ["enter", "space"] {
        cover(&state, cx);
        key_down(key, false, cx);
        cx.click_at(10., 10.);
        assert!(!state.read_with(cx, |state, _| state.is_open()));
        key_down(key, true, cx);
        assert!(taken(&stage.pressed).is_empty() && stage.asks(cx), "{key}");
        key_up(key, cx);
    }
    cx.press("enter");
    assert_eq!(taken(&stage.pressed), ["confirmed"]);
}

#[gpui::test]
fn a_key_held_in_one_dialog_does_not_press_the_next(cx: &mut TestAppContext) {
    let log = Log::default();
    let build = |window: &mut Window, cx: &mut App| cx.new(|cx| AlertDialog::new(window, cx));
    let ((first, second), _, ref mut cx) = host(
        cx,
        |window, cx| (build(window, cx), build(window, cx)),
        |(first, second), _, _| div().size_full().child(first.clone()).child(second.clone()),
    );
    let confirmed = log.clone();
    let options = AlertDialogOptions::new("Delete layout?").on_confirm(move |_, _| {
        note(&confirmed, "deleted");
        Confirm::Done
    });
    let open = |dialog: &Entity<AlertDialog>, options, cx: &mut VisualTestContext| {
        cx.update(|window, cx| dialog.update(cx, |dialog, cx| dialog.open(options, window, cx)));
        cx.run_until_parked_with_frame();
    };
    open(&first, options, cx);
    cx.press("tab");
    open(&second, AlertDialogOptions::new("Really?"), cx);
    key_down("enter", false, cx);
    assert!(!second.read_with(cx, |dialog, _| dialog.is_open()));
    key_down("enter", true, cx);
    assert!(taken(&log).is_empty() && first.read_with(cx, |dialog, _| dialog.is_open()));
    key_up("enter", cx);
    cx.press("enter");
    assert_eq!(taken(&log), ["deleted"]);
}

#[gpui::test]
fn a_held_key_tries_once(cx: &mut TestAppContext) {
    let (stage, ref mut cx) = stage(stacks(0, 0), cx);
    let log = stage.pressed.clone();
    let options = AlertDialogOptions::new("Delete layout?").on_confirm(move |_, _| {
        note(&log, "attempt");
        Confirm::Pending(Task::ready(Err("Try again".into())))
    });
    cx.update(|window, cx| {
        let dialog = &stage.dialog;
        dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
    });
    cx.run_until_parked_with_frame();
    cx.press("tab");
    key_down("enter", false, cx);
    key_down("enter", true, cx);
    key_down("enter", true, cx);
    assert_eq!(taken(&stage.pressed), ["attempt"]);
    key_up("enter", cx);
    cx.press("enter");
    assert_eq!(taken(&stage.pressed), ["attempt"]);
}

/// The release goes to another window.
#[gpui::test]
fn a_key_works_again_after_the_window_was_left(cx: &mut TestAppContext) {
    let (stage, ref mut cx) = stage(stacks(0, 0), cx);
    let log = stage.pressed.clone();
    let options = AlertDialogOptions::new("Delete layout?").on_confirm(move |_, _| {
        note(&log, "attempt");
        Confirm::Pending(Task::ready(Err("Try again".into())))
    });
    cx.update(|window, cx| {
        let dialog = &stage.dialog;
        dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
    });
    cx.run_until_parked_with_frame();
    cx.press("tab");
    key_down("enter", false, cx);
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked_with_frame();
    cx.press("enter");
    assert_eq!(taken(&stage.pressed), ["attempt", "attempt"]);
}

#[gpui::test]
fn page_shortcuts_stay_off_beneath_a_popover_over_a_dialog(cx: &mut TestAppContext) {
    cx.update(|cx| {
        cx.bind_keys(["enter", "a"].map(|key| KeyBinding::new(key, PageShortcut, None)));
    });
    let (stage, state, ref mut cx) = covered(cx);
    cover(&state, cx);
    cx.press("enter a");
    assert!(taken(&stage.pressed).is_empty() && stage.asks(cx));
    // Escape still closes the popover first.
    cx.press("escape");
    assert!(!state.read_with(cx, |state, _| state.is_open()) && stage.asks(cx));
    cx.press("enter");
    assert_eq!(taken(&stage.pressed), ["confirmed"]);
    // The page has its shortcut back.
    cx.press("a");
    assert_eq!(taken(&stage.pressed), ["page"]);
}

/// Shift+Escape is a shortcut like any other.
#[gpui::test]
fn modified_escape_does_not_reach_the_page(cx: &mut TestAppContext) {
    cx.update(|cx| cx.bind_keys([KeyBinding::new("shift-escape", PageShortcut, None)]));
    let (stage, state, ref mut cx) = covered(cx);
    cover(&state, cx);
    cx.press("shift-escape");
    assert!(taken(&stage.pressed).is_empty() && stage.asks(cx));
}

fn failing(stage: &Stage, cx: &mut VisualTestContext) {
    let log = stage.pressed.clone();
    let options = AlertDialogOptions::new("Retry?").on_confirm(move |_, _| {
        note(&log, "attempt");
        Confirm::Pending(Task::ready(Err("Try again".into())))
    });
    cx.update(|window, cx| {
        let dialog = &stage.dialog;
        dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
    });
    cx.run_until_parked_with_frame();
    cx.press("tab");
}

#[gpui::test]
fn releasing_one_key_does_not_renew_the_other(cx: &mut TestAppContext) {
    for (held, released) in [("enter", "space"), ("space", "enter")] {
        for is_marked in [true, false] {
            let mut cx = cx.new_app();
            let (stage, ref mut cx) = stage(stacks(0, 0), &mut cx);
            failing(&stage, cx);
            key_down(released, false, cx);
            key_down(held, false, cx);
            assert_eq!(taken(&stage.pressed), ["attempt", "attempt"]);
            key_up(released, cx);
            key_down(held, is_marked, cx);
            key_down(held, is_marked, cx);
            assert!(taken(&stage.pressed).is_empty(), "{held}, {is_marked}");
            key_up(held, cx);
            cx.press(held);
            assert_eq!(taken(&stage.pressed), ["attempt"], "{held}");
        }
    }
}

/// A page with its own key listeners, and a dialog that Enter has just closed.
fn closed_by_enter(is_tracked: bool, cx: &mut TestAppContext) -> (Stage, Log, VisualTestContext) {
    let keys = Log::default();
    let (captured, bubbled) = (keys.clone(), keys.clone());
    let ((stage, page), _, mut visual) = host(
        cx,
        |window, cx| (Stage::new(&[], window, cx), cx.focus_handle()),
        move |(stage, page), _, _| {
            let (captured, bubbled) = (captured.clone(), bubbled.clone());
            let root = div()
                .size_full()
                .capture_key_down(move |_, _, _| note(&captured, "captured"))
                .on_key_down(move |_, _, _| note(&bubbled, "page"))
                .child(div().size(px(20.)).track_focus(page))
                .child(stage.dialog.clone());
            if is_tracked {
                track_held_space(root)
            } else {
                root
            }
        },
    );
    let cx = &mut visual;
    cx.move_focus(&page);
    stage.ask(cx);
    cx.run_until_parked_with_frame();
    key_down("enter", false, cx);
    assert!(!stage.asks(cx) && cx.has_focus(&page));
    taken(&keys);
    (stage, keys, visual)
}

#[gpui::test]
fn a_held_key_does_not_act_on_the_next_opening(cx: &mut TestAppContext) {
    for on_confirm in [false, true] {
        let mut cx = cx.new_app();
        let (stage, keys, ref mut cx) = closed_by_enter(false, &mut cx);
        stage.ask(cx);
        cx.run_until_parked_with_frame();
        if on_confirm {
            cx.press("tab");
        }
        for _ in 0..3 {
            key_down("enter", true, cx);
        }
        assert!(stage.asks(cx) && taken(&stage.pressed).is_empty());
        assert!(!taken(&keys).contains(&"page".into()));
        key_up("enter", cx);
        cx.press("enter");
        assert!(!stage.asks(cx));
        assert_eq!(taken(&stage.pressed).len(), usize::from(on_confirm));
    }
}

/// Nothing sees the release while the page has focus, unless the root is tracked.
#[gpui::test]
fn a_key_released_between_openings_acts_again(cx: &mut TestAppContext) {
    for is_tracked in [false, true] {
        let mut cx = cx.new_app();
        let (stage, keys, ref mut cx) = closed_by_enter(is_tracked, &mut cx);
        key_up("enter", cx);
        stage.ask(cx);
        cx.run_until_parked_with_frame();
        cx.press("tab");
        taken(&keys);
        key_down("enter", false, cx);
        assert_eq!(taken(&stage.pressed), ["confirmed"], "{is_tracked}");
        assert!(!taken(&keys).contains(&"page".into()));
    }
}

/// The page's binding would run before the dialog could tell a repeat, so it must not see the key.
#[gpui::test]
fn a_bound_key_never_reaches_the_page_through_a_dialog(cx: &mut TestAppContext) {
    for is_tracked in [false, true] {
        let mut cx = cx.new_app();
        cx.update(track_activation_keys);
        cx.update(|cx| cx.bind_keys([KeyBinding::new("enter", PageShortcut, None)]));
        let (stage, keys, ref mut cx) = closed_by_enter(is_tracked, &mut cx);
        key_up("enter", cx);
        stage.ask(cx);
        cx.run_until_parked_with_frame();
        cx.press("tab");
        taken(&keys);
        key_down("enter", false, cx);
        // Only a tracked root has seen the release, so otherwise the first press is ignored.
        assert_eq!(taken(&stage.pressed).len(), usize::from(is_tracked));
        key_up("enter", cx);
        if !is_tracked {
            key_down("enter", false, cx);
            assert_eq!(taken(&stage.pressed), ["confirmed"]);
        }
        assert!(taken(&keys).iter().all(|key| key != "page"));
    }
}

/// A page where Enter opens a dialog that asks to remove something. `is_lazy` creates that dialog,
/// the first of the app, only then. A binding runs before any key listener.
fn opened_by_enter(is_lazy: bool, is_bound: bool, cx: &mut TestAppContext) {
    for on_confirm in [false, true] {
        let mut cx = cx.new_app();
        if is_bound {
            cx.update(|cx| cx.bind_keys([KeyBinding::new("enter", PageShortcut, None)]));
        }
        let ((page, slot, log), _, ref mut cx) = host(
            &mut cx,
            |window, cx| {
                let first = (!is_lazy).then(|| cx.new(|cx| AlertDialog::new(window, cx)));
                (
                    cx.focus_handle(),
                    Rc::new(RefCell::new(first)),
                    Log::default(),
                )
            },
            move |(page, slot, log), _, _| {
                let shown = slot.borrow().clone();
                let (slot, log) = (slot.clone(), log.clone());
                let open = Rc::new(move |window: &mut Window, cx: &mut App| {
                    let mut slot = slot.borrow_mut();
                    let dialog =
                        slot.get_or_insert_with(|| cx.new(|cx| AlertDialog::new(window, cx)));
                    let log = log.clone();
                    let options = AlertDialogOptions::new("Remove?").on_confirm(move |_, _| {
                        note(&log, "confirmed");
                        Confirm::Done
                    });
                    dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
                    window.refresh();
                });
                let bound = open.clone();
                let page = div().size(px(20.)).track_focus(page);
                let page = if is_bound {
                    page.on_action(move |_: &PageShortcut, window, cx| bound(window, cx))
                } else {
                    page.on_key_down(move |_, window, cx| open(window, cx))
                };
                track_held_space(div().size_full().child(page).children(shown))
            },
        );
        cx.move_focus(&page);
        key_down("enter", false, cx);
        let dialog = slot.borrow().clone().unwrap();
        let is_open =
            |cx: &mut VisualTestContext| dialog.read_with(cx, |dialog, _| dialog.is_shown());
        assert!(is_open(cx));
        if on_confirm {
            cx.press("tab");
        }
        key_down("enter", true, cx);
        key_down("enter", true, cx);
        assert!(is_open(cx) && taken(&log).is_empty(), "{on_confirm}");
        key_up("enter", cx);
        cx.press("enter");
        assert!(!is_open(cx));
        assert_eq!(taken(&log).len(), usize::from(on_confirm));
    }
}

#[gpui::test]
fn the_key_that_creates_the_first_dialog_does_not_act_in_it(cx: &mut TestAppContext) {
    opened_by_enter(true, false, cx);
    opened_by_enter(true, true, cx);
}

#[gpui::test]
fn the_key_that_opens_a_dialog_does_not_act_in_it(cx: &mut TestAppContext) {
    opened_by_enter(false, false, cx);
    opened_by_enter(false, true, cx);
}

/// No key was seen before. With a page binding, only an app that tracked keys from its start can
/// tell that this one is new.
#[gpui::test]
fn the_first_press_of_an_app_acts(cx: &mut TestAppContext) {
    for (is_tracked, is_bound) in [(true, true), (true, false), (false, true), (false, false)] {
        for key in ["enter", "space"] {
            let mut cx = cx.new_app();
            cx.update(|cx| {
                if is_tracked {
                    track_activation_keys(cx);
                }
                if is_bound {
                    cx.bind_keys([KeyBinding::new(key, PageShortcut, None)]);
                }
            });
            let (stage, ref mut cx) = stage(stacks(0, 0), &mut cx);
            stage.ask(cx);
            cx.run_until_parked_with_frame();
            cx.press("tab");
            cx.press(key);
            let acts = is_tracked || !is_bound;
            assert_eq!(taken(&stage.pressed).len(), usize::from(acts), "{key}");
            if !acts {
                cx.press(key);
                assert_eq!(taken(&stage.pressed), ["confirmed"], "{key}");
            }
        }
    }
}

#[gpui::test]
fn a_key_that_went_down_elsewhere_does_not_confirm(cx: &mut TestAppContext) {
    let (stage, ref mut cx) = stage(stacks(0, 0), cx);
    stage.ask(cx);
    cx.run_until_parked_with_frame();
    cx.press("tab");
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked_with_frame();
    key_down("enter", true, cx);
    assert!(taken(&stage.pressed).is_empty() && stage.asks(cx));
    key_up("enter", cx);
    cx.press("enter");
    assert_eq!(taken(&stage.pressed), ["confirmed"]);
}
