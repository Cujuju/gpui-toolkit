//! Which presses a dialog acts on, and what never reaches the page beneath it.

use crate::rounds::{Stage, stacks, stage};
use crate::*;
use cujuju_ui::alert_dialog::{AlertDialogOptions, Confirm};
use cujuju_ui::hooks::drag_click_guard;
use cujuju_ui::popover::{PopoverState, anchored_popover, popover_anchor};
use gpui::{AnyView, MouseButton, StyleRefinement, deferred};
use std::cell::Cell;

const CONFIRM: &str = "alert-dialog-confirm";
const DOCK_PRIORITY: usize = 50;
const GPUI_ROUNDS: usize = 10;

fn hold(at: Point<Pixels>, button: MouseButton, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(at, button, Modifiers::default());
    cx.run_until_parked_with_frame();
}

fn release(at: Point<Pixels>, button: MouseButton, cx: &mut VisualTestContext) {
    cx.simulate_mouse_up(at, button, Modifiers::default());
    cx.run_until_parked_with_frame();
}

/// Closes the dialog and opens it again in the same place, before another frame.
fn ask_again(stage: &Stage, cx: &mut VisualTestContext) {
    let log = stage.pressed.clone();
    let options = AlertDialogOptions::new("Delete layout?").on_confirm(move |_, _| {
        note(&log, "second");
        Confirm::Done
    });
    cx.update(|window, cx| {
        stage.dialog.update(cx, |dialog, cx| {
            dialog.close(window, cx);
            dialog.open(options, window, cx);
        });
    });
    cx.run_until_parked_with_frame();
}

#[gpui::test]
fn a_press_belongs_to_the_opening_it_began_in(cx: &mut TestAppContext) {
    for button in [CONFIRM, "alert-dialog-cancel"] {
        let mut cx = cx.new_app();
        let (stage, ref mut cx) = stage(stacks(0, 0), &mut cx);
        stage.ask(cx);
        cx.run_until_parked_with_frame();
        let at = cx.bounds(button).center();
        hold(at, MouseButton::Left, cx);
        ask_again(&stage, cx);
        assert_eq!(at, cx.bounds(button).center());
        release(at, MouseButton::Left, cx);
        assert!(taken(&stage.pressed).is_empty() && stage.asks(cx));
        cx.click_on(button);
        assert!(!stage.asks(cx));
    }
}

#[gpui::test]
fn a_press_while_pending_does_not_retry_after_failure(cx: &mut TestAppContext) {
    const WORK: Duration = Duration::from_millis(200);
    let (stage, ref mut cx) = stage(stacks(0, 0), cx);
    let log = stage.pressed.clone();
    let options = AlertDialogOptions::new("Delete layout?")
        .on_confirm(move |_, cx| {
            note(&log, "attempt");
            let timer = cx.background_executor().timer(WORK);
            Confirm::Pending(cx.spawn(async move |_| {
                timer.await;
                Err("Server unavailable".into())
            }))
        })
        // The message would move the button.
        .on_confirm_error(|_, _, _| {});
    cx.update(|window, cx| {
        let dialog = &stage.dialog;
        dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
    });
    cx.run_until_parked_with_frame();
    cx.click_on(CONFIRM);
    for button in [CONFIRM, "alert-dialog-cancel"] {
        let at = cx.bounds(button).center();
        hold(at, MouseButton::Left, cx);
        cx.wait(WORK.as_millis() as u64);
        release(at, MouseButton::Left, cx);
        assert_eq!(taken(&stage.pressed), ["attempt"], "{button}");
        assert!(stage.asks(cx), "{button}");
        cx.click_on(CONFIRM);
    }
}

#[gpui::test]
fn releasing_another_button_does_not_confirm(cx: &mut TestAppContext) {
    let (stage, ref mut cx) = stage(stacks(0, 0), cx);
    stage.ask(cx);
    cx.run_until_parked_with_frame();
    let at = cx.bounds(CONFIRM).center();
    hold(at, MouseButton::Left, cx);
    hold(at, MouseButton::Right, cx);
    release(at, MouseButton::Right, cx);
    assert!(taken(&stage.pressed).is_empty() && stage.asks(cx));
}

/// The key went down while the popover was in front, so it was never meant for the button.
#[gpui::test]
fn a_key_released_after_the_cover_closes_does_not_confirm(cx: &mut TestAppContext) {
    let ((stage, state), _, ref mut cx) = host(
        cx,
        |window, cx| {
            let state = cx.new(|cx| PopoverState::new(window, cx));
            (Stage::new(&[], window, cx), state)
        },
        |(stage, state), _, _| {
            let anchor = popover_anchor(state, div().size(px(20.)));
            div()
                .size_full()
                .child(place(300., 180., 20., 20.).child(anchor))
                .child(anchored_popover(state, div().w(px(350.)).h(px(210.))))
                .child(stage.dialog.clone())
        },
    );
    stage.ask(cx);
    cx.run_until_parked_with_frame();
    cx.press("tab");
    for key in ["enter", "space"] {
        cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
        cx.run_until_parked_with_frame();
        let keystroke = Keystroke::parse(key).unwrap();
        cx.simulate_event(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        cx.click_at(10., 10.);
        assert!(!state.read_with(cx, |state, _| state.is_open()));
        cx.simulate_event(KeyUpEvent { keystroke });
        cx.run_until_parked_with_frame();
        assert!(taken(&stage.pressed).is_empty() && stage.asks(cx), "{key}");
    }
}

/// Opaque content that reaches round nine or ten lands above the hit area of the dialog.
#[gpui::test]
fn nothing_beneath_a_dialog_takes_its_presses(cx: &mut TestAppContext) {
    for depth in 1..GPUI_ROUNDS - 1 {
        for round in [GPUI_ROUNDS - 1, GPUI_ROUNDS] {
            for (guarded, reused) in [(false, false), (true, false), (false, true), (true, true)] {
                let mut cx = cx.new_app();
                let context = format!("{depth}, {round}, guarded: {guarded}, reused: {reused}");
                presses_stay_in_the_dialog(
                    depth,
                    round - depth,
                    guarded,
                    reused,
                    &context,
                    &mut cx,
                );
            }
        }
    }
}

fn presses_stay_in_the_dialog(
    depth: usize,
    wrappers: usize,
    guarded: bool,
    reused: bool,
    context: &str,
    cx: &mut TestAppContext,
) {
    let beneath = move |stage: &Stage| {
        let panel = || div().w(px(600.)).h(px(300.));
        let log = |entry: &'static str| {
            let log = stage.pressed.clone();
            move || note(&log, entry)
        };
        let (down, up, wheel) = (log("down"), log("up"), log("wheel"));
        let content = panel()
            .occlude()
            .on_mouse_down(MouseButton::Left, move |_, _, _| down())
            .on_mouse_up(MouseButton::Left, move |_, _, _| up())
            .on_scroll(move |_, _, _| wheel())
            .into_any_element();
        let content = (0..wrappers).fold(content, |inner, _| {
            deferred(inner)
                .with_priority(DOCK_PRIORITY)
                .into_any_element()
        });
        let nested = stage.chains[0].iter().rev();
        let nested = nested.fold(div().child(content), |inner, state| {
            div()
                .child(popover_anchor(state, div().w(px(40.)).h(px(5.))))
                .child(anchored_popover(state, panel().child(inner)))
        });
        place(100., 90., 40., 5.).child(nested)
    };
    let ((stage, _), _, ref mut cx) = host(
        cx,
        |window, cx| {
            let stage = Stage::new(&[depth], window, cx);
            let drawn = stage.clone();
            let content: Content = Box::new(move |_, _| beneath(&drawn).into_any_element());
            (stage, cx.new(|_| Host { content }))
        },
        move |(stage, view), _, _| {
            let view = AnyView::from(view.clone());
            let view = match reused {
                true => view
                    .cached(StyleRefinement::default().size_full())
                    .into_any_element(),
                false => view.into_any_element(),
            };
            div()
                .size_full()
                .child(view)
                .child(stage.dialog.clone())
                .when(guarded, |page| page.child(drag_click_guard()))
        },
    );
    stage.open_all(stacks(1, depth), cx);
    stage.ask(cx);
    cx.run_until_parked_with_frame();
    stage.dialog.update(cx, |_, cx| cx.notify());
    cx.run_until_parked_with_frame();
    let at = cx.bounds(CONFIRM).center();
    cx.wheel(at, -20.);
    cx.click_on(CONFIRM);
    let log = taken(&stage.pressed);
    let acted = if stage.asks(cx) {
        vec![]
    } else {
        vec!["confirmed"]
    };
    assert_eq!(log, acted, "{context}");
    // The keyboard reaches Confirm in any case.
    if stage.asks(cx) {
        cx.press("tab enter");
        assert_eq!(taken(&stage.pressed), ["confirmed"], "{context}");
    }
}

/// GPUI first reuses the dialog where it was, one or two rounds later.
#[gpui::test]
fn a_dialog_in_a_reused_view_can_move_into_deferred_content(cx: &mut TestAppContext) {
    for wrappers in [1, 2] {
        let mut cx = cx.new_app();
        let moved = Rc::new(Cell::new(false));
        let wrap = moved.clone();
        let ((stage, _), page, ref mut cx) = host(
            &mut cx,
            |window, cx| {
                let stage = Stage::new(&[1], window, cx);
                let dialog = stage.dialog.clone();
                let content: Content = Box::new(move |_, _| dialog.clone().into_any_element());
                (stage, cx.new(|_| Host { content }))
            },
            move |(stage, view), _, _| {
                let view = AnyView::from(view.clone())
                    .cached(StyleRefinement::default().size_full())
                    .into_any_element();
                let wrappers = if wrap.get() { wrappers } else { 0 };
                let view = (0..wrappers).fold(view, |inner, _| {
                    deferred(inner)
                        .with_priority(DOCK_PRIORITY)
                        .into_any_element()
                });
                div()
                    .size_full()
                    .child(stage.draw())
                    .child(view)
                    .child(drag_click_guard())
            },
        );
        stage.open_all(stacks(1, 1), cx);
        stage.ask(cx);
        cx.run_until_parked_with_frame();
        moved.set(true);
        page.update(cx, |_, cx| cx.notify());
        cx.run_until_parked_with_frame();
        cx.click_on(CONFIRM);
        assert_eq!(taken(&stage.pressed), ["confirmed"], "{wrappers}");
    }
}

/// GPUI starts the drag only once the pointer has moved some way.
#[gpui::test]
fn a_drag_pressed_before_a_dialog_opens_does_not_start_beneath_it(cx: &mut TestAppContext) {
    let (s, _, ref mut cx) = host(
        cx,
        |window, cx| Stage::new(&[], window, cx),
        |s, _, _| {
            div()
                .size_full()
                .child(
                    div()
                        .id("source")
                        .size(px(100.))
                        .on_drag((), |_, _, _, cx| {
                            cx.new(|_| Host {
                                content: Box::new(|_, _| div().into_any_element()),
                            })
                        }),
                )
                .child(s.dialog.clone())
                .child(drag_click_guard())
        },
    );
    hold(at(30., 30.), MouseButton::Left, cx);
    s.ask(cx);
    cx.run_until_parked_with_frame();
    assert!(cx.shows(CONFIRM));
    assert!(!cx.update(|_, cx| cx.has_active_drag()));
    cx.simulate_mouse_move(at(70., 70.), Some(MouseButton::Left), Modifiers::default());
    assert!(
        !cx.update(|_, cx| cx.has_active_drag()),
        "page drag started under modal"
    );
}
