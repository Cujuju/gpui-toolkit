use super::*;
use crate::{controls::*, input::bind_input_keys};
use cujuju_core::number::{CommitMode, NumberSpec, StepDirection};
use gpui::{Entity, MouseDownEvent, MouseUpEvent, ScrollDelta, ScrollEvent, point};

type Setup = fn(NumberPicker, &Log<String>) -> NumberPicker;

struct Number {
    value: f64,
    setup: Setup,
    open: Option<bool>,
    log: Log<String>,
}

type View = Entity<Harness<Number>>;

fn number(cx: &mut TestAppContext, value: f64, setup: Setup) -> (View, VisualTestContext) {
    cx.update(bind_input_keys);
    let state = Number {
        value,
        setup,
        open: None,
        log: Log::default(),
    };
    open(cx, state, |state, _, cx| {
        let view = cx.entity();
        let spec = NumberSpec {
            min: 0.,
            max: 20.,
            ..Default::default()
        };
        let picker = number_picker("qty", "Quantity", state.value, spec, move |value, _, cx| {
            view.update(cx, |view, cx| {
                view.state.log.push(value.to_string());
                view.state.value = value;
                cx.notify();
            });
        });
        let picker = (state.setup)(picker, &state.log);
        let picker = match state.open {
            Some(open) => picker.open(open),
            None => picker,
        };
        div()
            .pt(px(60.))
            .child(picker)
            .child(
                div()
                    .debug_selector(|| "other".into())
                    .child(seg_button("other", "Other")),
            )
            .into_any_element()
    })
}

fn log(view: &View, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |view, _| view.state.log.take())
}

fn shows(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn hold(cx: &mut VisualTestContext, selector: &'static str) -> Point<gpui::Pixels> {
    let position = center(cx, selector);
    cx.simulate_mouse_move(position, None, Modifiers::none());
    cx.simulate_event(MouseDownEvent {
        position,
        button: LEFT,
        click_count: 1,
        ..Default::default()
    });
    position
}

fn release(cx: &mut VisualTestContext, position: Point<gpui::Pixels>) {
    cx.simulate_event(MouseUpEvent {
        position,
        button: LEFT,
        click_count: 1,
        ..Default::default()
    });
    cx.run_until_parked_with_frame();
}

fn wait(cx: &mut VisualTestContext, millis: u64) {
    cx.advance_clock(Duration::from_millis(millis));
    cx.run_until_parked_with_frame();
}

fn wheel(cx: &mut VisualTestContext, position: Point<gpui::Pixels>, y: f32) {
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(y))),
        ..Default::default()
    });
    cx.run_until_parked_with_frame();
}

fn collapsed(picker: NumberPicker, log: &Log<String>) -> NumberPicker {
    let (commit, cancel, change) = (log.clone(), log.clone(), log.clone());
    picker
        .collapsible()
        .on_commit(move |value, _, _| commit.push(format!("commit {value}")))
        .on_cancel(move |value, _, _| cancel.push(format!("cancel {value}")))
        .on_open_change(move |open, _, _| change.push(format!("open {open}")))
}

#[gpui::test]
fn keys_step_page_and_jump_within_bounds(cx: &mut TestAppContext) {
    let (view, ref mut cx) = number(cx, 5., |picker, _| picker);
    focus_next(cx);
    for key in [
        "up", "down", "pageup", "pageup", "end", "pagedown", "home", "down",
    ] {
        press(cx, key);
    }
    // PageUp stops at the maximum, and moves that change nothing are silent.
    assert_eq!(log(&view, cx), ["6", "5", "15", "20", "10", "0"]);
}

#[gpui::test]
fn a_held_button_repeats_after_a_delay_and_swallows_its_click(cx: &mut TestAppContext) {
    let (view, ref mut cx) = number(cx, 5., |picker, _| picker);
    let at = hold(cx, "number-inc");
    wait(cx, 390);
    assert!(log(&view, cx).is_empty());
    wait(cx, 10);
    wait(cx, 60);
    wait(cx, 60);
    assert_eq!(log(&view, cx), ["6", "7", "8"]);
    release(cx, at);
    wait(cx, 500);
    assert!(log(&view, cx).is_empty());
    // A short press is one step.
    click(cx, "number-inc");
    assert_eq!(log(&view, cx), ["9"]);
    // Leaving the button stops it.
    let at = hold(cx, "number-dec");
    wait(cx, 400);
    cx.simulate_mouse_move(at + point(px(200.), px(0.)), LEFT, Modifiers::none());
    wait(cx, 300);
    assert_eq!(log(&view, cx), ["8"]);
    release(cx, at + point(px(200.), px(0.)));
}

#[gpui::test]
fn a_repeat_stops_at_the_bound_and_when_disabled(cx: &mut TestAppContext) {
    let (view, ref mut cx) = number(cx, 18., |picker, _| picker);
    let at = hold(cx, "number-inc");
    wait(cx, 400);
    for _ in 0..5 {
        wait(cx, 60);
    }
    assert_eq!(log(&view, cx), ["19", "20"]);
    release(cx, at);
    click(cx, "number-inc");
    assert!(log(&view, cx).is_empty());
    let at = hold(cx, "number-dec");
    wait(cx, 400);
    view.update(cx, |view, cx| {
        view.state.setup = |picker, _| picker.disabled(true);
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    wait(cx, 300);
    assert_eq!(log(&view, cx), ["19"]);
    release(cx, at);
    click(cx, "number-value");
    cx.simulate_input("3");
    assert!(log(&view, cx).is_empty());
}

#[gpui::test]
fn acceleration_halves_the_interval(cx: &mut TestAppContext) {
    let (view, ref mut cx) = number(cx, 0., |picker, _| {
        picker.auto_repeat(AutoRepeat {
            delay: Duration::from_millis(1500),
            interval: Duration::from_millis(60),
            accelerate: true,
        })
    });
    let at = hold(cx, "number-inc");
    wait(cx, 1500);
    assert_eq!(log(&view, cx), ["1"]);
    wait(cx, 30);
    wait(cx, 30);
    assert_eq!(log(&view, cx), ["2", "3"]);
    release(cx, at);
}

#[gpui::test]
fn typed_text_commits_cancels_or_is_dropped(cx: &mut TestAppContext) {
    let (view, ref mut cx) = number(cx, 5., |picker, _| picker);
    // Typing replaces the selected value.
    click(cx, "number-value");
    cx.simulate_input("12");
    press(cx, "enter");
    assert_eq!(log(&view, cx), ["12"]);
    // The keyboard stays on the value.
    press(cx, "up");
    press(cx, "f2");
    cx.simulate_input("99");
    press(cx, "enter");
    assert_eq!(log(&view, cx), ["13", "20"]);
    press(cx, "enter");
    cx.simulate_input("3");
    press(cx, "escape");
    press(cx, "space");
    cx.simulate_input("abc");
    press(cx, "enter");
    assert!(log(&view, cx).is_empty());
    // Leaving the field takes the text.
    press(cx, "enter");
    cx.simulate_input("4");
    click(cx, "other");
    assert_eq!(log(&view, cx), ["4"]);
    // Stepping while typing replaces the text, and Home goes to the bound.
    click(cx, "number-value");
    press(cx, "up");
    press(cx, "enter");
    press(cx, "enter");
    press(cx, "home");
    press(cx, "enter");
    assert_eq!(log(&view, cx), ["5", "0"]);
}

#[gpui::test]
fn the_wheel_steps_and_respects_its_modes(cx: &mut TestAppContext) {
    let (view, ref mut cx) = number(cx, 19., |picker, _| picker);
    let at = center(cx, "number-value");
    for y in [10., 10., 0., -10.] {
        wheel(cx, at, y);
    }
    assert_eq!(log(&view, cx), ["20", "19"]);
    view.update(cx, |view, cx| {
        view.state.setup = |picker, _| {
            picker.wheel(WheelMode::Enabled {
                inverted: true,
                needs_focus: true,
            })
        };
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    wheel(cx, at, 10.);
    assert!(log(&view, cx).is_empty());
    focus_next(cx);
    wheel(cx, at, 10.);
    assert_eq!(log(&view, cx), ["18"]);
    view.update(cx, |view, cx| {
        view.state.setup = |picker, _| picker.wheel(WheelMode::Disabled);
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    wheel(cx, at, 10.);
    assert!(log(&view, cx).is_empty());
}

#[gpui::test]
fn a_collapsed_picker_steps_in_place_and_commits_its_editor(cx: &mut TestAppContext) {
    let (view, ref mut cx) = number(cx, 5., collapsed);
    assert!(!shows(cx, "number-inc"));
    focus_next(cx);
    press(cx, "up");
    let at = center(cx, "number-value");
    wheel(cx, at, 10.);
    assert_eq!(log(&view, cx), ["6", "7"]);
    let anchor = cx.debug_bounds("number-value").unwrap();
    press(cx, "enter");
    assert!(shows(cx, "number-inc"));
    assert_eq!(
        cx.debug_bounds("number-anchor").unwrap(),
        anchor,
        "the row keeps its layout"
    );
    assert!(
        center(cx, "number-inc").y < anchor.top(),
        "it prefers to open above"
    );
    cx.simulate_input("9");
    press(cx, "enter");
    assert_eq!(log(&view, cx), ["open true", "9", "open false", "commit 9"]);
    assert!(!shows(cx, "number-inc"));
    // Focus is back on the value.
    press(cx, "down");
    assert_eq!(log(&view, cx), ["8"]);
    // Using a button takes the typed text without ending the session.
    press(cx, "space");
    cx.simulate_input("3");
    click(cx, "number-inc");
    assert_eq!(log(&view, cx), ["open true", "3", "4"]);
    click(cx, "number-anchor");
    assert_eq!(log(&view, cx), ["open false", "commit 4"]);
}

#[gpui::test]
fn canceling_restores_the_first_value(cx: &mut TestAppContext) {
    let (view, ref mut cx) = number(cx, 5., collapsed);
    focus_next(cx);
    press(cx, "enter");
    press(cx, "up");
    press(cx, "up");
    press(cx, "escape");
    assert_eq!(
        log(&view, cx),
        ["open true", "6", "7", "5", "cancel 5", "open false"]
    );
    press(cx, "up");
    assert_eq!(log(&view, cx), ["6"], "focus returned");
    // An outside press cancels too, and typed text is not published.
    press(cx, "enter");
    cx.simulate_input("17");
    cx.simulate_click(point(px(700.), px(500.)), Modifiers::none());
    cx.run_until_parked_with_frame();
    assert_eq!(log(&view, cx), ["open true", "cancel 6", "open false"]);
    view.update(cx, |view, cx| {
        view.state.setup = |picker, log| collapsed(picker, log).revert_on_cancel(false);
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    click(cx, "number-value");
    click(cx, "number-inc");
    press(cx, "escape");
    assert_eq!(log(&view, cx), ["open true", "7", "cancel 7", "open false"]);
}

#[gpui::test]
fn a_finish_session_publishes_once(cx: &mut TestAppContext) {
    let (view, ref mut cx) = number(cx, 5., |picker, log| {
        collapsed(picker, log).commit_mode(CommitMode::Finish)
    });
    focus_next(cx);
    press(cx, "enter");
    for _ in 0..3 {
        press(cx, "up");
    }
    assert_eq!(log(&view, cx), ["open true"]);
    press(cx, "enter");
    assert_eq!(log(&view, cx), ["8", "open false", "commit 8"]);
    press(cx, "enter");
    press(cx, "up");
    press(cx, "escape");
    assert_eq!(log(&view, cx), ["open true", "cancel 8", "open false"]);
}

#[gpui::test]
fn the_owner_can_open_and_close_the_editor(cx: &mut TestAppContext) {
    let (view, ref mut cx) = number(cx, 5., |picker, log| {
        collapsed(picker, log).commit_mode(CommitMode::Finish)
    });
    let set_open = |open, cx: &mut VisualTestContext| {
        view.update(cx, |view, cx| {
            view.state.open = Some(open);
            cx.notify();
        });
        settle(cx);
    };
    set_open(true, cx);
    assert!(shows(cx, "number-inc"));
    press(cx, "up");
    // Closing from outside cancels, and the owner's own change is not echoed.
    set_open(false, cx);
    assert!(!shows(cx, "number-inc"));
    assert_eq!(log(&view, cx), ["cancel 5"]);
}

#[gpui::test]
fn segments_act_through_the_session(cx: &mut TestAppContext) {
    let (view, ref mut cx) = number(cx, 5., |picker, log| {
        let double = NumberSegment::new("double", "×2", "Double", |api, window, cx| {
            api.set_value(api.value * 2., window, cx);
        })
        .disabled_when(|value| value * 2. > 20.);
        let done = NumberSegment::new("done", "✓", "Confirm", |api, window, cx| {
            api.commit(window, cx);
        })
        .at_start();
        collapsed(picker, log)
            .commit_mode(CommitMode::Finish)
            .segments([double, done])
            .reset_to(1.)
    });
    click(cx, "number-value");
    let order = [
        "number-segment-done",
        "number-inc",
        "number-segment-double",
        "number-segment-reset",
    ];
    let xs = order.map(|name| center(cx, name).x);
    assert!(xs.is_sorted());
    click(cx, "number-segment-double");
    click(cx, "number-segment-double");
    click(cx, "number-segment-double");
    assert_eq!(log(&view, cx), ["open true"]);
    click(cx, "number-segment-done");
    assert_eq!(log(&view, cx), ["20", "open false", "commit 20"]);
    click(cx, "number-value");
    click(cx, "number-segment-reset");
    click(cx, "number-segment-reset");
    press(cx, "escape");
    assert_eq!(log(&view, cx), ["open true", "cancel 20", "open false"]);
}

#[gpui::test]
fn a_custom_ladder_replaces_steps_and_bounds(cx: &mut TestAppContext) {
    let (view, ref mut cx) = number(cx, 1., |picker, _| {
        picker.resolve_move(|value, direction| match direction {
            StepDirection::Up => Some(value * 3.),
            StepDirection::Down => None,
        })
    });
    focus_next(cx);
    for key in ["up", "end", "down", "home", "pageup"] {
        press(cx, key);
    }
    assert_eq!(log(&view, cx), ["3", "9"]);
}

#[gpui::test]
fn right_to_left_mirrors_the_row_and_keeps_vertical_keys(cx: &mut TestAppContext) {
    cx.update(rtl);
    let (view, ref mut cx) = number(cx, 5., |picker, _| picker);
    let value = center(cx, "number-value").x;
    assert!(center(cx, "number-inc").x < value);
    assert!(center(cx, "number-dec").x < center(cx, "number-inc").x);
    focus_next(cx);
    press(cx, "up");
    assert_eq!(log(&view, cx), ["6"]);
}

#[gpui::test]
fn the_value_is_a_named_spinbutton_that_assistive_tools_can_step(cx: &mut TestAppContext) {
    let (view, ref mut cx) = number(cx, 5., |picker, _| picker.suffix("lots"));
    let tree = a11y_tree(cx);
    for part in ["SpinButton", "Quantity", "Increase", "Decrease"] {
        assert!(tree.contains(part), "{part} in {tree}");
    }
    let names = tree.matches("Quantity").count();
    // Tests cannot send an assistive request, so check that the steps are offered.
    for action in ["\"Increment\"", "\"Decrement\""] {
        assert!(tree.contains(action), "{action} in {tree}");
    }
    assert!(log(&view, cx).is_empty());
    click(cx, "number-value");
    let editing = a11y_tree(cx);
    assert!(editing.matches("Quantity").count() > names, "{editing}");
}

#[gpui::test]
fn confirming_takes_text_typed_just_before(cx: &mut TestAppContext) {
    use gpui::{PlatformInput, TouchPhase};
    let finish: Setup = |picker, log| collapsed(picker, log).commit_mode(CommitMode::Finish);
    let (view, ref mut cx) = number(cx, 5., finish);
    // Both halves of a quick press can arrive before the field reports that it lost focus.
    let quick = |cx: &mut VisualTestContext, position| {
        cx.update(|window, cx| {
            let down = MouseDownEvent {
                position,
                button: LEFT,
                click_count: 1,
                ..Default::default()
            };
            let up = MouseUpEvent {
                position,
                button: LEFT,
                click_count: 1,
                ..Default::default()
            };
            window.dispatch_event(PlatformInput::MouseDown(down), cx);
            window.dispatch_event(PlatformInput::MouseUp(up), cx);
        });
        cx.run_until_parked_with_frame();
    };
    click(cx, "number-value");
    cx.simulate_input("13");
    let anchor = center(cx, "number-anchor");
    quick(cx, anchor);
    assert_eq!(
        log(&view, cx),
        ["open true", "13", "open false", "commit 13"]
    );
    press(cx, "up");
    assert_eq!(log(&view, cx), ["14"], "focus returned to the value");
    // A touch arrives the same way.
    click(cx, "number-value");
    cx.simulate_input("3");
    let anchor = center(cx, "number-anchor");
    touch(cx, TouchPhase::Started, anchor);
    touch(cx, TouchPhase::Ended, anchor);
    assert_eq!(log(&view, cx), ["open true", "3", "open false", "commit 3"]);
    // A step counts from the typed text.
    click(cx, "number-value");
    cx.simulate_input("7");
    let plus = center(cx, "number-inc");
    quick(cx, plus);
    press(cx, "enter");
    click(cx, "number-anchor");
    assert_eq!(log(&view, cx), ["open true", "9", "open false", "commit 9"]);
}

#[gpui::test]
fn a_touch_steps_once_or_repeats_while_held(cx: &mut TestAppContext) {
    use gpui::TouchPhase::{Ended, Moved, Started};
    let (view, ref mut cx) = number(cx, 5., |picker, _| picker);
    let at = center(cx, "number-inc");
    touch(cx, Started, at);
    touch(cx, Ended, at);
    assert_eq!(log(&view, cx), ["6"]);
    touch(cx, Started, at);
    wait(cx, 400);
    wait(cx, 60);
    touch(cx, Ended, at);
    wait(cx, 500);
    assert_eq!(log(&view, cx), ["7", "8"]);
    touch(cx, Started, at);
    touch(cx, Moved, at + point(px(200.), px(0.)));
    touch(cx, Ended, at + point(px(200.), px(0.)));
    wait(cx, 500);
    assert!(log(&view, cx).is_empty());
}

#[gpui::test]
fn a_repeat_ends_with_its_button(cx: &mut TestAppContext) {
    let (view, ref mut cx) = number(cx, 5., |picker, _| picker);
    let set = |cx: &mut VisualTestContext, setup: Setup| {
        view.update(cx, |view, cx| {
            view.state.setup = setup;
            cx.notify();
        });
        cx.run_until_parked_with_frame();
    };
    // Enabling the picker again does not revive it.
    let at = hold(cx, "number-inc");
    set(cx, |picker, _| picker.disabled(true));
    release(cx, at);
    set(cx, |picker, _| picker);
    wait(cx, 400);
    wait(cx, 60);
    assert!(log(&view, cx).is_empty());
    // The release can happen outside the window.
    let at = hold(cx, "number-inc");
    cx.simulate_mouse_move(at + point(px(1.), px(0.)), None, Modifiers::none());
    wait(cx, 400);
    assert!(log(&view, cx).is_empty());
    release(cx, at);
    log(&view, cx);
    // Escape closes the pop-out and drops what the button did.
    set(cx, |picker, log| {
        collapsed(picker, log).commit_mode(CommitMode::Finish)
    });
    click(cx, "number-value");
    let at = hold(cx, "number-inc");
    wait(cx, 400);
    press(cx, "escape");
    assert!(!shows(cx, "number-inc"));
    let events = log(&view, cx);
    assert_eq!(events.last().unwrap(), "open false");
    wait(cx, 60);
    wait(cx, 60);
    release(cx, at);
    assert!(log(&view, cx).is_empty());
}

#[gpui::test]
fn a_disabled_pop_out_cannot_be_confirmed(cx: &mut TestAppContext) {
    let (view, ref mut cx) = number(cx, 5., |picker, log| {
        collapsed(picker, log).commit_mode(CommitMode::Finish)
    });
    click(cx, "number-value");
    press(cx, "up");
    view.update(cx, |view, cx| {
        view.state.setup = |picker, log| {
            let picker = collapsed(picker, log).commit_mode(CommitMode::Finish);
            picker.disabled(true)
        };
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    click(cx, "number-anchor");
    assert_eq!(log(&view, cx), ["open true"]);
}

#[gpui::test]
fn an_owner_that_keeps_the_pop_out_open_hears_the_next_confirm(cx: &mut TestAppContext) {
    let (view, ref mut cx) = number(cx, 5., collapsed);
    view.update(cx, |view, cx| {
        view.state.open = Some(true);
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    cx.simulate_input("8");
    press(cx, "enter");
    assert_eq!(log(&view, cx), ["8", "open false", "commit 8"]);
    // The keyboard stays in the panel.
    press(cx, "enter");
    cx.simulate_input("9");
    press(cx, "enter");
    assert_eq!(log(&view, cx), ["9", "open false", "commit 9"]);
    press(cx, "up");
    press(cx, "escape");
    assert_eq!(log(&view, cx), ["10", "9", "cancel 9", "open false"]);
}

#[gpui::test]
fn a_removed_picker_is_silent(cx: &mut TestAppContext) {
    use std::rc::Rc;
    struct Removable {
        shown: bool,
        alive: Rc<()>,
        log: Log<String>,
    }
    cx.update(bind_input_keys);
    let state = Removable {
        shown: true,
        alive: Rc::new(()),
        log: Log::default(),
    };
    let (view, ref mut cx) = open(cx, state, |state, _, _| {
        let (log, alive) = (state.log.clone(), state.alive.clone());
        let picker = number_picker("qty", "Quantity", 5., NumberSpec::default(), {
            move |value, _, _| {
                let _ = &alive;
                log.push(value.to_string());
            }
        });
        let picker = collapsed(picker, &state.log);
        div()
            .pt(px(60.))
            .children(state.shown.then_some(picker))
            .into_any_element()
    });
    let (log, alive) = view.read_with(cx, |view, _| {
        (view.state.log.clone(), Rc::downgrade(&view.state.alive))
    });
    click(cx, "number-value");
    let at = hold(cx, "number-inc");
    cx.advance_clock(Duration::from_millis(400));
    assert_eq!(log.take(), ["open true", "6"]);
    view.update(cx, |view, cx| {
        view.state.shown = false;
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    // GPUI keeps the elements of the previous frame until one more is drawn.
    view.update(cx, |_, cx| cx.notify());
    cx.run_until_parked_with_frame();
    for _ in 0..3 {
        wait(cx, 60);
    }
    release(cx, at);
    press(cx, "escape");
    assert!(log.take().is_empty());
    assert_eq!(alive.strong_count(), 1, "nothing keeps its callbacks");
}

#[gpui::test]
fn a_held_touch_starts_from_the_typed_text(cx: &mut TestAppContext) {
    use gpui::TouchPhase::{Ended, Started};
    let (view, ref mut cx) = number(cx, 5., |picker, log| {
        collapsed(picker, log).commit_mode(CommitMode::Finish)
    });
    click(cx, "number-value");
    cx.simulate_input("12");
    let at = center(cx, "number-inc");
    touch(cx, Started, at);
    wait(cx, 400);
    touch(cx, Ended, at);
    press(cx, "enter");
    assert_eq!(
        log(&view, cx),
        ["open true", "13", "open false", "commit 13"]
    );
}

#[gpui::test]
fn an_owner_that_keeps_the_pop_out_open_hears_every_dismissal(cx: &mut TestAppContext) {
    let (view, ref mut cx) = number(cx, 5., collapsed);
    view.update(cx, |view, cx| {
        view.state.open = Some(true);
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    for _ in 0..2 {
        press(cx, "escape");
        assert_eq!(log(&view, cx), ["cancel 5", "open false"]);
    }
}

#[gpui::test]
fn the_mouse_does_not_end_a_touch_repeat(cx: &mut TestAppContext) {
    use gpui::TouchPhase::{Ended, Started};
    let (view, ref mut cx) = number(cx, 5., |picker, _| picker);
    let at = center(cx, "number-inc");
    touch(cx, Started, at);
    cx.simulate_mouse_move(at, None, Modifiers::none());
    wait(cx, 400);
    wait(cx, 60);
    touch(cx, Ended, at);
    assert_eq!(log(&view, cx), ["6", "7"]);
}

#[gpui::test]
fn only_its_own_release_ends_a_repeat(cx: &mut TestAppContext) {
    use gpui::TouchPhase::{Ended, Started};
    let (view, ref mut cx) = number(cx, 5., |picker, _| picker);
    let at = hold(cx, "number-inc");
    let elsewhere = at + point(px(200.), px(0.));
    wait(cx, 400);
    touch(cx, Started, elsewhere);
    touch(cx, Ended, elsewhere);
    wait(cx, 60);
    assert_eq!(log(&view, cx), ["6", "7"]);
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    wait(cx, 60);
    assert_eq!(log(&view, cx), ["8"]);
    release(cx, at);
    wait(cx, 1000);
    assert!(log(&view, cx).is_empty());
}

#[gpui::test]
fn a_touch_that_reaches_the_bound_is_over(cx: &mut TestAppContext) {
    use gpui::TouchPhase::{Ended, Started};
    let (view, ref mut cx) = number(cx, 19., |picker, _| picker);
    focus_next(cx);
    let at = center(cx, "number-inc");
    touch(cx, Started, at);
    wait(cx, 400);
    assert_eq!(log(&view, cx), ["20"]);
    touch(cx, Ended, at);
    press(cx, "down");
    wait(cx, 1000);
    assert_eq!(log(&view, cx), ["19"], "it does not go on");
    click(cx, "number-dec");
    click(cx, "number-dec");
    assert_eq!(log(&view, cx), ["18", "17"]);
}

#[gpui::test]
fn a_repeat_ends_when_the_window_loses_the_pointer(cx: &mut TestAppContext) {
    type Lose = fn(Point<gpui::Pixels>, &mut VisualTestContext);
    let causes: [Lose; 2] = [
        |_, cx| cx.deactivate_window(),
        |at, cx| {
            cx.simulate_event(gpui::MouseExitEvent {
                position: at + point(px(1000.), px(0.)),
                pressed_button: Some(LEFT),
                modifiers: Modifiers::none(),
            });
        },
    ];
    for lose in causes {
        let (view, ref mut cx) = number(cx, 5., |picker, _| picker);
        let at = hold(cx, "number-inc");
        wait(cx, 400);
        assert_eq!(log(&view, cx), ["6"]);
        lose(at, cx);
        wait(cx, 500);
        assert!(log(&view, cx).is_empty());
    }
}

struct Sectioned {
    open: Option<bool>,
    value: f64,
    /// Opens a dialog on each change.
    asks: bool,
    collapsible: bool,
    log: Log<String>,
}

fn sectioned(
    cx: &mut TestAppContext,
    asks: bool,
    collapsible: bool,
) -> (Entity<Harness<Sectioned>>, VisualTestContext) {
    use crate::alert_dialog::{AlertDialog, AlertDialogOptions};
    let state = Sectioned {
        open: None,
        value: 5.,
        asks,
        collapsible,
        log: Log::default(),
    };
    open(cx, state, |state, window, cx| {
        let view = cx.entity();
        let dialog = window.use_keyed_state("dialog", cx, AlertDialog::new);
        let asked = dialog.clone();
        let picker = number_picker(
            "n",
            "Count",
            state.value,
            NumberSpec::default(),
            move |value, window, cx| {
                let asks = view.update(cx, |view, cx| {
                    view.state.log.push(value.to_string());
                    view.state.value = value;
                    cx.notify();
                    view.state.asks
                });
                if asks {
                    let options = AlertDialogOptions::new("Continue?");
                    asked.update(cx, |dialog, cx| dialog.open(options, window, cx));
                }
            },
        );
        let picker = if state.collapsible {
            picker.collapsible()
        } else {
            picker
        };
        let section =
            crate::controls::collapsible("s", "Filters", |_, _| picker).force_open(state.open);
        div().child(section).child(dialog).into_any_element()
    })
}

#[gpui::test]
fn a_repeat_ends_out_of_sight_and_beneath_a_dialog(cx: &mut TestAppContext) {
    for asks in [false, true] {
        let (view, ref mut cx) = sectioned(cx, asks, false);
        let log = view.read_with(cx, |view, _| view.state.log.clone());
        hold(cx, "number-inc");
        wait(cx, 400);
        assert_eq!(log.take(), ["6"]);
        if !asks {
            view.update(cx, |view, cx| {
                view.state.open = Some(false);
                cx.notify();
            });
            cx.run_until_parked_with_frame();
        }
        assert_eq!(cx.debug_bounds("alert-dialog").is_some(), asks);
        wait(cx, 500);
        assert!(log.take().is_empty(), "dialog {asks}");
    }
}

#[gpui::test]
fn an_open_picker_closes_with_its_section(cx: &mut TestAppContext) {
    let (view, ref mut cx) = sectioned(cx, false, true);
    let set = |open, cx: &mut VisualTestContext| {
        view.update(cx, |view, cx| {
            view.state.open = Some(open);
            cx.notify();
        });
        cx.run_until_parked_with_frame();
    };
    set(true, cx);
    click(cx, "number-value");
    assert!(cx.debug_bounds("number-anchor").is_some());
    set(false, cx);
    set(true, cx);
    assert!(cx.debug_bounds("number-anchor").is_none());
}

#[gpui::test]
fn a_repeat_ends_once_its_button_is_leaving_the_view(cx: &mut TestAppContext) {
    for way in Away::ALL {
        let state = (way, false, Log::<String>::default());
        let (view, ref mut cx) = open(cx, state, |(way, away, log), window, cx| {
            let log = log.clone();
            let picker = number_picker(
                "n",
                "Count",
                5.,
                NumberSpec::default(),
                move |value, _, _| log.push(value.to_string()),
            );
            way.place(*away, |_, _| picker.into_any_element(), window, cx)
        });
        let log = view.read_with(cx, |view, _| view.state.2.clone());
        hold(cx, "number-inc");
        wait(cx, 400);
        assert_eq!(log.take(), ["6"]);
        view.update(cx, |view, cx| {
            view.state.1 = true;
            cx.notify();
        });
        cx.run_until_parked_with_frame();
        wait(cx, 500);
        assert!(log.take().is_empty(), "{way:?}");
    }
}

#[gpui::test]
fn a_repeat_ends_once_its_own_button_is_out_of_view(cx: &mut TestAppContext) {
    let state = (px(400.), Log::<String>::default());
    let (view, ref mut cx) = open(cx, state, |(width, log), _, _| {
        let log = log.clone();
        let picker = number_picker(
            "n",
            "Count",
            5.,
            NumberSpec::default(),
            move |value, _, _| log.push(value.to_string()),
        );
        div()
            .w(*width)
            .h(px(100.))
            .overflow_hidden()
            .child(div().flex().flex_none().child(picker))
            .into_any_element()
    });
    let log = view.read_with(cx, |view, _| view.state.1.clone());
    hold(cx, "number-inc");
    wait(cx, 400);
    assert_eq!(log.take(), ["6"]);
    let before_button = cx.debug_bounds("number-inc").unwrap().left() - px(40.);
    view.update(cx, |view, cx| {
        view.state.0 = before_button;
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    wait(cx, 500);
    assert!(log.take().is_empty());
}

/// A long suffix stays in view when the value is scrolled away.
#[gpui::test]
fn a_pop_out_closes_once_its_value_is_out_of_view(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let state = (false, Log::<String>::default());
    let (view, ref mut cx) = open(cx, state, |(away, log), _, _| {
        let changes = log.clone();
        let picker = number_picker(
            "n",
            "Count",
            5.,
            NumberSpec::default(),
            move |value, _, _| {
                changes.push(value.to_string());
            },
        );
        let picker = collapsed(picker.suffix("units remaining in storage"), log);
        // Farther than the value is wide.
        let left = if *away { px(-100.) } else { px(0.) };
        div()
            .relative()
            .size(px(300.))
            .overflow_hidden()
            .child(div().absolute().top(px(100.)).left(left).child(picker))
            .into_any_element()
    });
    let log = view.read_with(cx, |view, _| view.state.1.clone());
    click(cx, "number-value");
    cx.simulate_input("12");
    cx.run_until_parked_with_frame();
    assert_eq!(log.take(), ["open true"]);
    for away in [true, false] {
        view.update(cx, |view, cx| {
            view.state.0 = away;
            cx.notify();
        });
        cx.run_until_parked_with_frame();
        let expected = if away {
            vec!["cancel 5", "open false"]
        } else {
            vec![]
        };
        assert_eq!(log.take(), expected);
        assert!(!shows(cx, "number-inc"));
    }
}

#[gpui::test]
fn touch_scrub_increases_up_decreases_down_and_respects_opt_out(cx: &mut TestAppContext) {
    use gpui::TouchPhase::{Ended, Moved, Started};
    let (view, ref mut cx) = open(cx, (50_f64, true), |(value, scrub), _, cx| {
        let entity = cx.entity();
        number_picker(
            "n",
            "Zoom",
            *value,
            NumberSpec {
                min: 25.,
                max: 100.,
                step: 5.,
                ..Default::default()
            },
            move |next, _, cx| {
                entity.update(cx, |this, cx| {
                    this.state.0 = next;
                    cx.notify();
                });
            },
        )
        .wheel(WheelMode::Disabled)
        .touch_scrub(*scrub)
        .into_any_element()
    });
    let at = cx.debug_bounds("number-value").unwrap().center();
    // Drag up 16px (2 steps of 8px) -> 50 + 10 = 60.
    touch(cx, Started, at);
    touch(cx, Moved, at - point(px(0.), px(16.)));
    assert_eq!(view.read_with(cx, |view, _| view.state.0), 60.);
    // Drag down 24px (3 steps) -> 60 - 15 = 45.
    touch(cx, Moved, at + point(px(0.), px(8.)));
    assert_eq!(view.read_with(cx, |view, _| view.state.0), 45.);
    touch(cx, Ended, at + point(px(0.), px(8.)));
    // Releasing after a scrub does not enter text-editing mode (value cell remains visible).
    assert!(shows(cx, "number-value"));

    // Opt-out disables touch scrubbing.
    view.update(cx, |view, cx| {
        view.state.1 = false;
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    let at = cx.debug_bounds("number-value").unwrap().center();
    touch(cx, Started, at);
    touch(cx, Moved, at - point(px(0.), px(24.)));
    touch(cx, Ended, at - point(px(0.), px(24.)));
    assert_eq!(view.read_with(cx, |view, _| view.state.0), 45.);
}
