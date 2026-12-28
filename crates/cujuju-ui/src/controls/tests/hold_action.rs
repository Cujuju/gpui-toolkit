use super::*;
use crate::controls::{HoldAction, HoldShape, chip_flyout, hold_indicator};
use cujuju_core::hold::{HoldConfig, HoldTrigger};
use gpui::{Entity, point};

pub(super) const STEP: Duration = Duration::from_millis(100);

pub(super) struct Hold {
    action: Entity<HoldAction>,
    clicks: Log<&'static str>,
}

fn target(hold: &Hold, _: &mut Window, cx: &mut Context<Harness<Hold>>) -> AnyElement {
    let (action, clicks) = (hold.action.clone(), hold.clicks.clone());
    let shape = [HoldShape::Circle, HoldShape::Rect, HoldShape::Bar];
    let progress = hold.action.read(cx).progress();
    div()
        .id("target")
        .debug_selector(|| "target".into())
        .size(px(100.))
        .on_click(move |_, _, cx| {
            if !action.update(cx, |action, _| action.take_suppressed_click()) {
                clicks.push("click");
            }
        })
        .map(|target| HoldAction::target(&hold.action, target))
        .children(shape.map(|shape| hold_indicator(progress, gpui::white()).shape(shape)))
        .into_any_element()
}

pub(super) fn hold(
    cx: &mut TestAppContext,
    config: HoldConfig,
) -> (Log<&'static str>, Entity<HoldAction>, VisualTestContext) {
    configured_hold(cx, config, |hold| hold)
}

pub(super) fn configured_hold(
    cx: &mut TestAppContext,
    config: HoldConfig,
    configure: fn(HoldAction) -> HoldAction,
) -> (Log<&'static str>, Entity<HoldAction>, VisualTestContext) {
    let log = Log::default();
    let events = log.clone();
    let window = cx.add_window(move |window, cx| {
        let on = |name| {
            let log = events.clone();
            move || log.push(name)
        };
        let (complete, stage, cancel) = (on("complete"), on("stage"), on("cancel"));
        let action = cx.new(|cx| {
            configure(HoldAction::new(config, window, cx, move |_, _| complete()))
                .on_stage(move |_, _, _| stage())
                .on_cancel(move |_, _| cancel())
        });
        cx.observe(&action, |_, _, cx| cx.notify()).detach();
        Harness {
            state: Hold {
                action,
                clicks: events.clone(),
            },
            render: target,
        }
    });
    let action = window
        .read_with(cx, |view, _| view.state.action.clone())
        .unwrap();
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked_with_frame();
    (log, action, cx)
}

pub(super) fn staged() -> HoldConfig {
    HoldConfig {
        stages: vec![STEP * 2],
        ..HoldConfig::new(STEP * 4)
    }
}

#[gpui::test]
fn a_held_press_reaches_its_stages_and_swallows_the_click(cx: &mut TestAppContext) {
    let (log, action, ref mut cx) = hold(cx, staged());
    let at = center(cx, "target");
    cx.simulate_mouse_down(at, LEFT, Modifiers::none());
    frame(cx, STEP);
    // Moving inside the target must not end the hold.
    cx.simulate_mouse_move(at + point(px(3.), px(3.)), LEFT, Modifiers::none());
    assert!(log.take().is_empty());
    action.read_with(cx, |action, _| assert_eq!(action.progress(), 0.25));
    for _ in 0..3 {
        frame(cx, STEP);
    }
    assert_eq!(log.take(), ["stage", "complete"]);
    cx.simulate_mouse_up(at, LEFT, Modifiers::none());
    assert!(log.take().is_empty());
    click(cx, "target");
    assert_eq!(log.take(), ["cancel", "click"]);
}

#[gpui::test]
fn leaving_or_releasing_cancels_once(cx: &mut TestAppContext) {
    let (log, action, ref mut cx) = hold(cx, staged());
    let at = center(cx, "target");
    let outside = at + point(px(200.), px(0.));
    cx.simulate_mouse_down(at, LEFT, Modifiers::none());
    frame(cx, STEP);
    cx.simulate_mouse_move(outside, LEFT, Modifiers::none());
    cx.simulate_mouse_up(outside, LEFT, Modifiers::none());
    assert_eq!(log.take(), ["cancel"]);
    action.update(cx, |action, _| action.set_enabled(false));
    cx.simulate_mouse_down(at, LEFT, Modifiers::none());
    action.read_with(cx, |action, _| assert!(!action.is_holding()));
    cx.simulate_mouse_up(at, LEFT, Modifiers::none());
    assert_eq!(log.take(), ["click"]);
    action.update(cx, |action, _| action.set_enabled(true));
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    action.read_with(cx, |action, _| assert!(!action.is_holding()));
}

#[gpui::test]
fn a_hold_can_survive_leaving_until_a_release_anywhere(cx: &mut TestAppContext) {
    let config = HoldConfig {
        cancel_on_leave: false,
        ..staged()
    };
    let (log, action, ref mut cx) = hold(cx, config);
    let at = center(cx, "target");
    let outside = at + point(px(200.), px(0.));
    cx.simulate_mouse_down(at, LEFT, Modifiers::none());
    cx.simulate_mouse_move(outside, LEFT, Modifiers::none());
    action.read_with(cx, |action, _| assert!(action.is_holding()));
    cx.simulate_mouse_up(outside, LEFT, Modifiers::none());
    assert_eq!(log.take(), ["cancel"]);
}

#[gpui::test]
fn hovering_starts_and_leaving_cancels(cx: &mut TestAppContext) {
    let (log, _, ref mut cx) = hold(
        cx,
        HoldConfig {
            trigger: HoldTrigger::Hover,
            ..staged()
        },
    );
    let at = center(cx, "target");
    let outside = at + point(px(200.), px(0.));
    cx.simulate_mouse_move(at, None, Modifiers::none());
    frame(cx, STEP);
    cx.simulate_mouse_move(outside, None, Modifiers::none());
    assert_eq!(log.take(), ["cancel"]);
    cx.simulate_mouse_move(at, None, Modifiers::none());
    frame(cx, STEP * 5);
    assert_eq!(log.take(), ["stage", "complete"]);
    cx.simulate_mouse_move(outside, None, Modifiers::none());
    assert!(log.take().is_empty());
}

#[gpui::test]
fn a_touch_holds_like_a_press_and_a_tap_still_clicks(cx: &mut TestAppContext) {
    use gpui::TouchPhase::{Cancelled, Ended, Moved, Started};
    let (log, action, ref mut cx) = hold(cx, staged());
    let at = center(cx, "target");
    touch(cx, Started, at);
    frame(cx, STEP * 2);
    frame(cx, STEP * 2);
    assert_eq!(log.take(), ["stage", "complete"]);
    touch(cx, Ended, at);
    assert!(log.take().is_empty(), "the completed hold takes the click");
    // A tap cancels its hold and clicks once.
    touch(cx, Started, at);
    frame(cx, STEP);
    touch(cx, Ended, at);
    assert_eq!(log.take(), ["cancel", "click"]);
    assert!(!action.read_with(cx, |action, _| action.is_holding()));
    // Moving off the target ends the hold without a click.
    touch(cx, Started, at);
    touch(cx, Moved, at + point(px(200.), px(0.)));
    touch(cx, Ended, at + point(px(200.), px(0.)));
    assert_eq!(log.take(), ["cancel"]);
    touch(cx, Started, at);
    touch(cx, Cancelled, at);
    frame(cx, STEP * 5);
    assert_eq!(log.take(), ["cancel"]);
}

#[gpui::test]
fn a_release_nobody_saw_ends_the_hold(cx: &mut TestAppContext) {
    let (log, _, ref mut cx) = hold(cx, staged());
    let at = center(cx, "target");
    cx.simulate_mouse_down(at, LEFT, Modifiers::none());
    frame(cx, STEP);
    cx.simulate_mouse_move(at + point(px(1.), px(0.)), None, Modifiers::none());
    frame(cx, STEP * 5);
    assert_eq!(log.take(), ["cancel"]);
}

#[gpui::test]
fn a_second_pointer_neither_restarts_nor_ends_a_hold(cx: &mut TestAppContext) {
    use gpui::{TouchEvent, TouchId, TouchPhase};
    let (log, _, ref mut cx) = hold(cx, staged());
    let at = center(cx, "target");
    touch(cx, TouchPhase::Started, at);
    frame(cx, STEP);
    for phase in [TouchPhase::Started, TouchPhase::Ended] {
        cx.simulate_event(TouchEvent {
            id: TouchId(2),
            phase,
            position: at,
            ..Default::default()
        });
    }
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    frame(cx, STEP);
    frame(cx, STEP * 2);
    assert_eq!(log.take(), ["stage", "complete"]);
    touch(cx, TouchPhase::Ended, at);
}

#[gpui::test]
fn the_mouse_does_not_disturb_a_touch(cx: &mut TestAppContext) {
    let (log, _, ref mut cx) = hold(cx, staged());
    let at = center(cx, "target");
    let outside = at + point(px(200.), px(0.));
    touch(cx, gpui::TouchPhase::Started, at);
    frame(cx, STEP);
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_move(outside, None, Modifiers::none());
    cx.simulate_mouse_down(outside, LEFT, Modifiers::none());
    cx.simulate_mouse_up(outside, LEFT, Modifiers::none());
    frame(cx, STEP);
    frame(cx, STEP * 2);
    touch(cx, gpui::TouchPhase::Ended, at);
    assert_eq!(log.take(), ["stage", "complete"]);
}

#[gpui::test]
fn a_key_press_does_not_hide_where_the_mouse_was_released(cx: &mut TestAppContext) {
    let config = HoldConfig {
        cancel_on_release_outside: false,
        ..staged()
    };
    let (log, _, ref mut cx) = hold(cx, config);
    let at = center(cx, "target");
    cx.simulate_mouse_down(at, LEFT, Modifiers::none());
    frame(cx, STEP);
    cx.simulate_keystrokes("a");
    cx.simulate_mouse_up(at, LEFT, Modifiers::none());
    frame(cx, STEP * 5);
    // An early release is a click, as without the key.
    assert_eq!(log.take(), ["cancel", "click"]);
}

#[gpui::test]
fn a_touch_does_not_disturb_the_mouse(cx: &mut TestAppContext) {
    let (log, _, ref mut cx) = hold(cx, staged());
    let at = center(cx, "target");
    cx.simulate_mouse_down(at, LEFT, Modifiers::none());
    frame(cx, STEP);
    touch(cx, TouchPhase::Started, at);
    touch(cx, TouchPhase::Ended, at);
    frame(cx, STEP * 4);
    cx.simulate_mouse_up(at, LEFT, Modifiers::none());
    assert_eq!(log.take(), ["stage", "complete"]);
}

#[gpui::test]
fn a_completed_touch_does_not_press_what_appeared(cx: &mut TestAppContext) {
    let log = Log::default();
    let events = log.clone();
    let window = cx.add_window(move |window, cx| {
        let complete = events.clone();
        let action = cx
            .new(|cx| HoldAction::new(staged(), window, cx, move |_, _| complete.push("complete")));
        cx.observe(&action, |_, _, cx| cx.notify()).detach();
        Harness {
            state: Hold {
                action,
                clicks: events.clone(),
            },
            render: |state, window, cx| {
                let clicks = state.clicks.clone();
                let covered = !state.clicks.0.borrow().is_empty();
                div()
                    .relative()
                    .child(target(state, window, cx))
                    .when(covered, |root| {
                        root.child(
                            div()
                                .id("above")
                                .absolute()
                                .inset_0()
                                .occlude()
                                .on_click(move |_, _, _| clicks.push("above")),
                        )
                    })
                    .into_any_element()
            },
        }
    });
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked_with_frame();
    let at = center(cx, "target");
    touch(cx, TouchPhase::Started, at);
    frame(cx, STEP * 5);
    touch(cx, TouchPhase::Ended, at);
    assert_eq!(log.take(), ["complete"]);
}

#[gpui::test]
fn a_tap_elsewhere_does_not_end_a_mouse_hold(cx: &mut TestAppContext) {
    let (log, _, ref mut cx) = hold(cx, staged());
    let at = center(cx, "target");
    let outside = at + point(px(200.), px(0.));
    cx.simulate_mouse_down(at, LEFT, Modifiers::none());
    frame(cx, STEP);
    touch(cx, TouchPhase::Started, outside);
    touch(cx, TouchPhase::Ended, outside);
    // The real release still counts, even right after the tap.
    let position = at;
    frame(cx, STEP * 2);
    assert_eq!(log.take(), ["stage"]);
    cx.simulate_mouse_up(position, LEFT, Modifiers::none());
    assert_eq!(log.take(), ["cancel"]);
}

#[gpui::test]
fn a_tap_on_another_target_does_not_end_a_mouse_hold(cx: &mut TestAppContext) {
    let log = Log::<&'static str>::default();
    let events = log.clone();
    let window = cx.add_window(move |window, cx| {
        let mut action = |name| {
            let (complete, cancel) = (events.clone(), events.clone());
            cx.new(|cx| {
                HoldAction::new(staged(), window, cx, move |_, _| complete.push(name))
                    .on_cancel(move |_, _| cancel.push("cancel"))
            })
        };
        let state = [action("first"), action("second")];
        Harness {
            state: (state, events.clone()),
            render: |(actions, log), _, _| {
                let targets = [0, 1].map(|index| {
                    let log = log.clone();
                    div()
                        .id(index)
                        .debug_selector(move || format!("target-{index}"))
                        .relative()
                        .size(px(100.))
                        .on_click(move |_, _, _| log.push("click"))
                        .child(HoldAction::sensor(&actions[index]))
                });
                div().flex().children(targets).into_any_element()
            },
        }
    });
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked_with_frame();
    let (first, second) = (center(cx, "target-0"), center(cx, "target-1"));
    cx.simulate_mouse_down(first, LEFT, Modifiers::none());
    frame(cx, STEP);
    touch(cx, TouchPhase::Started, second);
    touch(cx, TouchPhase::Ended, second);
    // The tap cancels its own short hold and clicks.
    assert_eq!(log.take(), ["cancel", "click"]);
    frame(cx, STEP * 4);
    assert_eq!(log.take(), ["first"]);
}

/// A hold in a section. The state says whether the section is open and keeps closed content.
#[gpui::test]
fn a_hold_ends_when_its_target_goes_out_of_sight(cx: &mut TestAppContext) {
    for keep in [true, false] {
        let log = Log::<&'static str>::default();
        let events = log.clone();
        let window = cx.add_window(move |window, cx| {
            let cancel = events.clone();
            let action = cx.new(|cx| {
                HoldAction::new(staged(), window, cx, move |_, _| events.push("complete"))
                    .on_cancel(move |_, _| cancel.push("cancel"))
            });
            Harness {
                state: (action, None, keep),
                render: |(action, open, keep), _, _| {
                    let action = action.clone();
                    let target = move |_: &mut Window, _: &mut App| {
                        div()
                            .relative()
                            .size(px(100.))
                            .debug_selector(|| "target".into())
                            .child(HoldAction::sensor(&action))
                    };
                    crate::controls::collapsible("s", "Filters", target)
                        .force_open(*open)
                        .keep_mounted(*keep)
                        .into_any_element()
                },
            }
        });
        let view = window.root(cx).unwrap();
        let cx = &mut VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked_with_frame();
        let at = center(cx, "target");
        let set = |open, cx: &mut VisualTestContext| {
            view.update(cx, |view, cx| {
                view.state.1 = Some(open);
                cx.notify();
            });
            cx.run_until_parked_with_frame();
        };
        cx.simulate_mouse_down(at, LEFT, Modifiers::none());
        frame(cx, STEP);
        set(false, cx);
        assert_eq!(log.take(), ["cancel"], "keep {keep}");
        cx.simulate_mouse_up(at, LEFT, Modifiers::none());
        frame(cx, STEP * 5);
        assert!(log.take().is_empty());
        set(true, cx);
        cx.simulate_mouse_down(at, LEFT, Modifiers::none());
        frame(cx, STEP * 5);
        assert_eq!(log.take(), ["complete"], "it works again");
    }
}

#[gpui::test]
fn a_dialog_ends_the_hold_that_opened_it(cx: &mut TestAppContext) {
    use crate::alert_dialog::{AlertDialog, AlertDialogOptions};
    // The second time, the stage and the completion fall in the same frame.
    for step in [STEP * 2, STEP * 5] {
        let log = Log::<&'static str>::default();
        let events = log.clone();
        let window = cx.add_window(move |window, cx| {
            let dialog = cx.new(|cx| AlertDialog::new(window, cx));
            let opened = dialog.clone();
            let action = cx.new(|cx| {
                HoldAction::new(staged(), window, cx, move |_, _| events.push("complete")).on_stage(
                    move |_, window, cx| {
                        let options = AlertDialogOptions::new("Continue?");
                        opened.update(cx, |dialog, cx| dialog.open(options, window, cx));
                    },
                )
            });
            Harness {
                state: (action, dialog),
                render: |(action, dialog), _, _| {
                    let target = div()
                        .relative()
                        .size(px(100.))
                        .debug_selector(|| "target".into())
                        .child(HoldAction::sensor(action));
                    div().child(target).child(dialog.clone()).into_any_element()
                },
            }
        });
        let cx = &mut VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked_with_frame();
        let at = center(cx, "target");
        cx.simulate_mouse_down(at, LEFT, Modifiers::none());
        frame(cx, step);
        assert!(cx.debug_bounds("alert-dialog").is_some());
        frame(cx, STEP * 5);
        assert!(log.take().is_empty());
    }
}

#[gpui::test]
fn a_touch_the_window_lost_leaves_the_mouse_free(cx: &mut TestAppContext) {
    let (log, _, ref mut cx) = hold(cx, staged());
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked_with_frame();
    let at = center(cx, "target");
    touch(cx, TouchPhase::Started, at);
    frame(cx, STEP);
    cx.deactivate_window();
    assert_eq!(log.take(), ["cancel"]);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked_with_frame();
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, LEFT, Modifiers::none());
    frame(cx, STEP * 5);
    assert_eq!(log.take(), ["stage", "complete"]);
}

/// Shows `action` in a new window with a dialog that opens on request.
fn stage(
    cx: &mut TestAppContext,
    action: Entity<HoldAction>,
) -> (Entity<Harness<Stage>>, VisualTestContext) {
    let window = cx.add_window(move |window, cx| {
        let dialog = cx.new(|cx| crate::alert_dialog::AlertDialog::new(window, cx));
        Harness {
            state: Stage {
                action,
                dialog,
                way: Away::Clipped,
                away: false,
                shown: true,
                height: 100.,
            },
            render: |state, window, cx| {
                let action = state.action.clone();
                let target = div()
                    .relative()
                    // Away from the edge of the clipping area.
                    .mt(px(10.))
                    .w(px(100.))
                    .h(px(state.height))
                    .debug_selector(|| "target".into())
                    .children(state.shown.then(|| HoldAction::sensor(&action)));
                let placed =
                    (state.way).place(state.away, |_, _| target.into_any_element(), window, cx);
                div()
                    .child(placed)
                    .child(state.dialog.clone())
                    .into_any_element()
            },
        }
    });
    let view = window.root(cx).unwrap();
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked_with_frame();
    (view, cx)
}

struct Stage {
    action: Entity<HoldAction>,
    dialog: Entity<crate::alert_dialog::AlertDialog>,
    way: Away,
    away: bool,
    shown: bool,
    height: f32,
}

impl Stage {
    fn ask(dialog: &Entity<crate::alert_dialog::AlertDialog>, window: &mut Window, cx: &mut App) {
        let options = crate::alert_dialog::AlertDialogOptions::new("Continue?");
        dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
    }
}

fn change(
    view: &Entity<Harness<Stage>>,
    cx: &mut VisualTestContext,
    change: impl FnOnce(&mut Stage),
) {
    view.update(cx, |view, cx| {
        change(&mut view.state);
        cx.notify();
    });
    cx.run_until_parked_with_frame();
}

/// An action made by a window that does not show it.
fn detached(
    cx: &mut TestAppContext,
    config: HoldConfig,
) -> (Log<&'static str>, Entity<HoldAction>) {
    let log = Log::<&'static str>::default();
    let (complete, cancel) = (log.clone(), log.clone());
    let owner = cx.add_window(|_, _| gpui::Empty);
    let action = owner.update(cx, |_, window, cx| {
        cx.new(|cx| {
            HoldAction::new(config, window, cx, move |_, _| complete.push("complete"))
                .on_cancel(move |_, _| cancel.push("cancel"))
        })
    });
    (log, action.unwrap())
}

#[gpui::test]
fn a_hold_ends_once_its_target_is_leaving_the_view(cx: &mut TestAppContext) {
    for way in Away::ALL {
        let (log, action) = detached(cx, staged());
        let (view, ref mut cx) = stage(cx, action);
        change(&view, cx, |state| state.way = way);
        frame(cx, STEP * 3);
        let at = center(cx, "target");
        cx.simulate_mouse_down(at, LEFT, Modifiers::none());
        frame(cx, STEP * 3);
        change(&view, cx, |state| state.away = true);
        assert_eq!(log.take(), ["cancel"], "{way:?}");
        frame(cx, STEP * 2);
        assert!(log.take().is_empty(), "{way:?}");
    }
}

#[gpui::test]
fn a_dialog_ends_a_hold_before_it_completes_in_the_same_frame(cx: &mut TestAppContext) {
    let (log, action) = detached(cx, staged());
    let (view, ref mut cx) = stage(cx, action);
    let at = center(cx, "target");
    let dialog = view.read_with(cx, |view, _| view.state.dialog.clone());
    cx.simulate_mouse_move(at, None, Modifiers::none());
    // Runs before the frame of the hold, which is requested later.
    cx.update(|window, cx| {
        window.on_next_frame(move |window, cx| Stage::ask(&dialog, window, cx));
        // Direct dispatch keeps the scheduled dialog and hold on the same tick.
        window.dispatch_event(
            gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                position: at,
                button: LEFT,
                click_count: 1,
                ..Default::default()
            }),
            cx,
        );
    });
    frame(cx, STEP * 5);
    assert!(cx.debug_bounds("alert-dialog").is_some());
    assert_eq!(log.take(), ["cancel"]);
}

#[gpui::test]
fn a_hold_listens_in_the_window_that_shows_it(cx: &mut TestAppContext) {
    for deactivates in [false, true] {
        let (log, action) = detached(cx, staged());
        let (view, ref mut cx) = stage(cx, action);
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked_with_frame();
        let at = center(cx, "target");
        cx.simulate_mouse_down(at, LEFT, Modifiers::none());
        frame(cx, STEP);
        if deactivates {
            cx.deactivate_window();
        } else {
            let dialog = view.read_with(cx, |view, _| view.state.dialog.clone());
            cx.update(|window, cx| Stage::ask(&dialog, window, cx));
            cx.run_until_parked_with_frame();
        }
        assert_eq!(log.take(), ["cancel"], "deactivates {deactivates}");
        frame(cx, STEP * 4);
        assert!(log.take().is_empty());
    }
}

#[gpui::test]
fn a_hover_hold_starts_again_after_its_target_returns(cx: &mut TestAppContext) {
    let config = HoldConfig {
        trigger: HoldTrigger::Hover,
        ..staged()
    };
    let (log, action) = detached(cx, config);
    let (view, ref mut cx) = stage(cx, action);
    let at = center(cx, "target");
    cx.simulate_mouse_move(at, None, Modifiers::none());
    frame(cx, STEP);
    change(&view, cx, |state| state.shown = false);
    assert_eq!(log.take(), ["cancel"]);
    cx.simulate_mouse_move(point(px(900.), px(700.)), None, Modifiers::none());
    change(&view, cx, |state| state.shown = true);
    cx.simulate_mouse_move(at, None, Modifiers::none());
    frame(cx, STEP * 5);
    assert_eq!(log.take(), ["complete"]);
}

#[gpui::test]
fn a_hold_ends_once_its_target_has_no_size(cx: &mut TestAppContext) {
    let (log, action) = detached(cx, staged());
    let (view, ref mut cx) = stage(cx, action);
    let at = center(cx, "target");
    cx.simulate_mouse_down(at, LEFT, Modifiers::none());
    frame(cx, STEP);
    change(&view, cx, |state| state.height = 1.);
    assert!(log.take().is_empty(), "a part of it is still there");
    change(&view, cx, |state| state.height = 0.);
    assert_eq!(log.take(), ["cancel"]);
    frame(cx, STEP * 5);
    assert!(log.take().is_empty());
}

/// The panel is drawn outside the section, after it.
#[gpui::test]
fn a_hold_in_a_panel_ends_with_the_section_around_the_panel(cx: &mut TestAppContext) {
    let (log, action) = detached(cx, staged());
    let (view, ref mut cx) = open(cx, (action, false), |(action, away), window, cx| {
        let action = action.clone();
        let panel = chip_flyout("t", "Tags", Default::default(), [], |_, _, _| {})
            .open(true)
            .top_slot(move |_, _| {
                div()
                    .relative()
                    .size(px(100.))
                    .debug_selector(|| "target".into())
                    .child(HoldAction::sensor(&action))
                    .into_any_element()
            });
        Away::Closing.place(*away, |_, _| panel.into_any_element(), window, cx)
    });
    let at = center(cx, "target");
    cx.simulate_mouse_down(at, LEFT, Modifiers::none());
    frame(cx, STEP * 3);
    assert!(log.take().is_empty());
    view.update(cx, |view, cx| {
        view.state.1 = true;
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    assert_eq!(log.take(), ["cancel"]);
    assert!(cx.debug_bounds("target").is_none(), "the panel left");
    cx.simulate_mouse_up(at, LEFT, Modifiers::none());
    cx.simulate_mouse_down(at, LEFT, Modifiers::none());
    frame(cx, STEP * 5);
    assert!(log.take().is_empty(), "no hold starts there either");
}

#[gpui::test]
fn a_late_frame_of_another_window_leaves_a_hold_alone(cx: &mut TestAppContext) {
    let (log, action) = detached(cx, staged());
    let mut app = cx.clone();
    let (first, ref mut before) = stage(cx, action.clone());
    let at = center(before, "target");
    before.simulate_mouse_down(at, LEFT, Modifiers::none());
    change(&first, before, |state| state.shown = false);
    assert_eq!(log.take(), ["cancel"]);
    let (_second, ref mut after) = stage(&mut app, action);
    after.simulate_mouse_down(at, LEFT, Modifiers::none());
    let dialog = first.read_with(before, |view, _| view.state.dialog.clone());
    before.update(|window, cx| {
        Stage::ask(&dialog, window, cx);
        window.run_next_frame_callbacks(cx);
    });
    before.run_until_parked_with_frame();
    assert!(log.take().is_empty());
    frame(after, STEP * 5);
    assert_eq!(log.take(), ["complete"]);
}
