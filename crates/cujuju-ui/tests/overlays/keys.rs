//! Held keys, and keys that a surface above a dialog did not take.

use crate::rounds::{Stage, stacks, stage};
use crate::*;
use cujuju_ui::{
    alert_dialog::{AlertDialog, AlertDialogOptions, Confirm},
    popover::{PopoverState, anchored_popover, popover_anchor},
};
use gpui::{KeyBinding, Task};

gpui::actions!(key_tests, [PageShortcut]);

/// A held key repeats without a release in between.
fn key_down(key: &'static str, is_held: bool, cx: &mut VisualTestContext) {
    cx.simulate_event(KeyDownEvent {
        keystroke: Keystroke::parse(key).unwrap(),
        is_held,
        prefer_character_input: false,
    });
    cx.run_until_parked();
}

fn key_up(key: &'static str, cx: &mut VisualTestContext) {
    let keystroke = Keystroke::parse(key).unwrap();
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

/// A popover over the buttons of a dialog. It does not take focus.
fn covered(cx: &mut TestAppContext) -> (Stage, Entity<PopoverState>, &mut VisualTestContext) {
    let ((stage, state, page), _, cx) = host(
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
    cx.move_focus(&page);
    stage.ask(cx);
    cx.run_until_parked();
    cx.press("tab");
    (stage, state, cx)
}

fn cover(state: &Entity<PopoverState>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
    cx.run_until_parked();
    assert!(state.read_with(cx, |state, _| state.is_shown()));
}

#[gpui::test]
fn a_key_held_since_the_dialog_was_covered_does_not_confirm(cx: &mut TestAppContext) {
    let (stage, state, cx) = covered(cx);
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
    let ((first, second), _, cx) = host(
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
        cx.run_until_parked();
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
    let (stage, cx) = stage(stacks(0, 0), cx);
    let log = stage.pressed.clone();
    let options = AlertDialogOptions::new("Delete layout?").on_confirm(move |_, _| {
        note(&log, "attempt");
        Confirm::Pending(Task::ready(Err("Try again".into())))
    });
    cx.update(|window, cx| {
        let dialog = &stage.dialog;
        dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
    });
    cx.run_until_parked();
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
    let (stage, cx) = stage(stacks(0, 0), cx);
    let log = stage.pressed.clone();
    let options = AlertDialogOptions::new("Delete layout?").on_confirm(move |_, _| {
        note(&log, "attempt");
        Confirm::Pending(Task::ready(Err("Try again".into())))
    });
    cx.update(|window, cx| {
        let dialog = &stage.dialog;
        dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
    });
    cx.run_until_parked();
    cx.press("tab");
    key_down("enter", false, cx);
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.press("enter");
    assert_eq!(taken(&stage.pressed), ["attempt", "attempt"]);
}

#[gpui::test]
fn page_shortcuts_stay_off_beneath_a_popover_over_a_dialog(cx: &mut TestAppContext) {
    cx.update(|cx| {
        cx.bind_keys(["enter", "a"].map(|key| KeyBinding::new(key, PageShortcut, None)));
    });
    let (stage, state, cx) = covered(cx);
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
