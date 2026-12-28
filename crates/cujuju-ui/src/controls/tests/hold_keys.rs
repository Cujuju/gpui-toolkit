//! Holds of Enter and Space on a focused target.
use super::hold_action::{STEP, hold, staged};
use super::*;
use crate::alert_dialog::{AlertDialog, AlertDialogOptions};
use crate::controls::HoldAction;
use cujuju_core::hold::{HoldConfig, HoldTrigger};
use gpui::{KeyDownEvent, point};

const KEYS: [&str; 2] = ["enter", "space"];

fn key_down(cx: &mut VisualTestContext, key: &'static str, is_held: bool) {
    cx.simulate_event(KeyDownEvent {
        keystroke: Keystroke::parse(key).unwrap(),
        is_held,
        prefer_character_input: false,
    });
    cx.run_until_parked_with_frame();
}

fn key_up(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = Keystroke::parse(key).unwrap();
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked_with_frame();
}

#[gpui::test]
fn a_held_key_completes_once_and_swallows_its_click(cx: &mut TestAppContext) {
    for key in KEYS {
        let (log, action, ref mut cx) = hold(cx, staged());
        focus_next(cx);
        key_down(cx, key, false);
        frame(cx, STEP);
        key_down(cx, key, true);
        // A repeat does not start the hold again.
        action.read_with(cx, |action, _| assert_eq!(action.progress(), 0.25));
        frame(cx, STEP * 4);
        assert_eq!(log.take(), ["stage", "complete"], "{key}");
        key_down(cx, key, true);
        frame(cx, STEP * 5);
        key_up(cx, key);
        assert!(log.take().is_empty(), "{key}");
        press(cx, key);
        assert_eq!(log.take(), ["cancel", "click"], "{key}");
    }
}

#[gpui::test]
fn only_the_held_key_ends_a_hold_early(cx: &mut TestAppContext) {
    let (log, action, ref mut cx) = hold(cx, staged());
    focus_next(cx);
    key_down(cx, "enter", false);
    frame(cx, STEP);
    key_up(cx, "a");
    action.read_with(cx, |action, _| assert!(action.is_holding()));
    key_down(cx, "enter", false);
    key_up(cx, "enter");
    assert_eq!(log.take(), ["cancel", "click"]);
    frame(cx, STEP * 5);
    assert!(log.take().is_empty());
}

#[gpui::test]
fn a_key_held_since_before_the_target_had_focus_does_nothing(cx: &mut TestAppContext) {
    let (log, action, ref mut cx) = hold(cx, staged());
    focus_next(cx);
    key_down(cx, "enter", true);
    key_down(cx, "ctrl-enter", false);
    key_down(cx, "a", false);
    action.read_with(cx, |action, _| assert!(!action.is_holding()));
    frame(cx, STEP * 5);
    assert!(log.take().is_empty());
}

#[gpui::test]
fn losing_focus_or_the_window_ends_a_key_hold(cx: &mut TestAppContext) {
    for deactivates in [false, true] {
        let (log, _, ref mut cx) = hold(cx, staged());
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked_with_frame();
        focus_next(cx);
        key_down(cx, "space", false);
        frame(cx, STEP);
        if deactivates {
            cx.deactivate_window();
        } else {
            cx.update(|window, cx| window.blur(cx));
        }
        // Long enough to complete, had the hold gone on.
        frame(cx, STEP * 5);
        assert_eq!(log.take(), ["cancel"], "deactivates {deactivates}");
    }
}

#[gpui::test]
fn the_pointer_leaves_a_key_hold_alone(cx: &mut TestAppContext) {
    let (log, _, ref mut cx) = hold(cx, staged());
    let at = center(cx, "target");
    let outside = at + point(px(200.), px(0.));
    cx.simulate_mouse_move(at, None, Modifiers::none());
    focus_next(cx);
    key_down(cx, "enter", false);
    frame(cx, STEP);
    cx.simulate_mouse_move(outside, None, Modifiers::none());
    cx.simulate_click(outside, Modifiers::none());
    touch(cx, TouchPhase::Started, outside);
    touch(cx, TouchPhase::Ended, outside);
    assert!(log.take().is_empty());
    frame(cx, STEP * 4);
    assert_eq!(log.take(), ["stage", "complete"]);
    // The mouse works again though the key is still down.
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, LEFT, Modifiers::none());
    frame(cx, STEP * 5);
    assert_eq!(log.take(), ["stage", "complete"]);
}

#[gpui::test]
fn keys_do_not_hold_a_disabled_or_hover_target(cx: &mut TestAppContext) {
    let hover = HoldConfig {
        trigger: HoldTrigger::Hover,
        ..staged()
    };
    for (config, enabled) in [(staged(), false), (hover, true)] {
        let (log, action, ref mut cx) = hold(cx, config);
        action.update(cx, |action, _| action.set_enabled(enabled));
        focus_next(cx);
        key_down(cx, "enter", false);
        frame(cx, STEP * 5);
        key_up(cx, "enter");
        assert_eq!(log.take(), ["click"]);
    }
}

#[gpui::test]
fn a_dialog_ends_the_key_hold_that_opened_it(cx: &mut TestAppContext) {
    let log = Log::<&'static str>::default();
    let events = log.clone();
    let window = cx.add_window(move |window, cx| {
        let dialog = cx.new(|cx| AlertDialog::new(window, cx));
        let opened = dialog.clone();
        let cancel = events.clone();
        let action = cx.new(|cx| {
            HoldAction::new(staged(), window, cx, move |_, _| events.push("complete"))
                .on_stage(move |_, window, cx| {
                    let options = AlertDialogOptions::new("Continue?");
                    opened.update(cx, |dialog, cx| dialog.open(options, window, cx));
                })
                .on_cancel(move |_, _| cancel.push("cancel"))
        });
        Harness {
            state: (action, dialog),
            render: |(action, dialog), _, _| {
                let target = HoldAction::target(action, div().id("target").size(px(100.)));
                div().child(target).child(dialog.clone()).into_any_element()
            },
        }
    });
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked_with_frame();
    focus_next(cx);
    key_down(cx, "enter", false);
    // The stage and the completion fall in the same frame.
    frame(cx, STEP * 5);
    assert!(cx.debug_bounds("alert-dialog").is_some());
    assert_eq!(log.take(), ["cancel"]);
    key_down(cx, "enter", true);
    frame(cx, STEP * 5);
    assert!(cx.debug_bounds("alert-dialog").is_some());
    assert!(log.take().is_empty());
}

#[gpui::test]
fn key_interrupts_pointer_before_completion_and_discards_the_queued_frame(cx: &mut TestAppContext) {
    use super::hold_action::configured_hold;
    let duration = STEP * 4;
    let (log, action, ref mut cx) = configured_hold(
        cx,
        HoldConfig::new(duration),
        HoldAction::cancel_pointer_on_keydown,
    );
    let at = center(cx, "target");
    let left = MouseButton::Left;
    let almost = duration - Duration::from_millis(1);
    for key in ["f6", "enter", "space"] {
        cx.simulate_mouse_down(at, left, Modifiers::none());
        frame(cx, almost);
        assert!(action.read_with(cx, |h, _| h.progress() > 0.99));
        key_down(cx, key, false);
        assert_eq!(action.read_with(cx, |h, _| h.progress()), 0.);
        frame(cx, duration);
        key_up(cx, key);
        cx.simulate_mouse_up(at, left, Modifiers::none());
        frame(cx, duration);
        assert_eq!(log.take(), ["cancel"], "{key}");
    }
    cx.simulate_mouse_down(at, left, Modifiers::none());
    assert_eq!(action.read_with(cx, |h, _| h.progress()), 0.);
    frame(cx, almost);
    assert!(log.take().is_empty());
    frame(cx, duration - almost);
    cx.simulate_mouse_up(at, left, Modifiers::none());
    assert_eq!(log.take(), ["complete"]);
}

#[gpui::test]
fn keyboard_holds_ignore_pointer_cancellation_policy(cx: &mut TestAppContext) {
    let (log, _, ref mut cx) = super::hold_action::configured_hold(
        cx,
        HoldConfig::new(STEP),
        HoldAction::cancel_pointer_on_keydown,
    );
    focus_next(cx);
    for key in KEYS {
        key_down(cx, key, false);
        press(cx, "f6");
        frame(cx, STEP);
        key_up(cx, key);
        assert_eq!(log.take(), ["complete"]);
    }
}

#[gpui::test]
fn interrupted_touch_does_not_tap_or_advance_the_next_hold(cx: &mut TestAppContext) {
    let (log, action, ref mut cx) = super::hold_action::configured_hold(
        cx,
        HoldConfig::new(STEP * 2),
        HoldAction::cancel_pointer_on_keydown,
    );
    let at = center(cx, "target");
    touch(cx, TouchPhase::Started, at);
    frame(cx, STEP);
    press(cx, "f6");
    touch(cx, TouchPhase::Ended, at);
    assert_eq!(log.take(), ["cancel"]);
    touch(cx, TouchPhase::Started, at);
    frame(cx, STEP);
    assert_eq!(action.read_with(cx, |h, _| h.progress()), 0.5);
    assert!(log.take().is_empty());
    frame(cx, STEP);
    touch(cx, TouchPhase::Ended, at);
    assert_eq!(log.take(), ["complete"]);
}

#[gpui::test]
fn default_pointer_hold_continues_after_a_keystroke(cx: &mut TestAppContext) {
    let (log, _, ref mut cx) = hold(cx, HoldConfig::new(STEP));
    let at = center(cx, "target");
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    press(cx, "f6");
    frame(cx, STEP);
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    assert_eq!(log.take(), ["complete"]);
}

#[gpui::test]
fn key_cancels_a_hold_configured_to_outlive_outside_release(cx: &mut TestAppContext) {
    let config = HoldConfig {
        cancel_on_leave: false,
        cancel_on_release_outside: false,
        ..HoldConfig::new(STEP * 2)
    };
    let (log, action, ref mut cx) =
        super::hold_action::configured_hold(cx, config, HoldAction::cancel_pointer_on_keydown);
    let at = center(cx, "target");
    let outside = at + point(px(200.), px(0.));
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(outside, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::none());
    frame(cx, STEP);
    assert_eq!(action.read_with(cx, |h, _| h.progress()), 0.5);
    press(cx, "f6");
    frame(cx, STEP);
    assert_eq!(log.take(), ["cancel"]);
}

#[gpui::test]
fn outside_release_after_interruption_leaves_no_click_to_suppress(cx: &mut TestAppContext) {
    let (_, action, ref mut cx) = super::hold_action::configured_hold(
        cx,
        HoldConfig::new(STEP),
        HoldAction::cancel_pointer_on_keydown,
    );
    let at = center(cx, "target");
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    press(cx, "f6");
    cx.simulate_mouse_up(
        at + point(px(200.), px(0.)),
        MouseButton::Left,
        Modifiers::none(),
    );
    assert!(!action.update(cx, |action, _| action.take_suppressed_click()));
}
