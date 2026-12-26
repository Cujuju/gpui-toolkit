//! What happens when GPUI has no round left. A dialog is never covered, and nothing panics.

use crate::rounds::{Setup, Stage, stacks, stage, wrapped};
use crate::*;
use cujuju_ui::alert_dialog::AlertDialogOptions;
use cujuju_ui::popover::{PopoverState, anchored_popover, popover_anchor};
use gpui::{Focusable, MouseButton, StyleRefinement, deferred};
use std::cell::Cell;

const CONFIRM: &str = "alert-dialog-confirm";
/// As the floating panels of a dock have.
const DOCK_PRIORITY: usize = 50;

fn shown(chain: &[Entity<PopoverState>], cx: &mut VisualTestContext) -> usize {
    let is_shown = |state: &&Entity<PopoverState>| state.read_with(cx, |state, _| state.is_shown());
    chain.iter().filter(is_shown).count()
}

fn all_open(chain: &[Entity<PopoverState>], cx: &mut VisualTestContext) -> bool {
    chain
        .iter()
        .all(|state| state.read_with(cx, |state, _| state.is_open()))
}

#[gpui::test]
fn a_dialog_suspends_what_cannot_go_beneath_it(cx: &mut TestAppContext) {
    for (depth, beneath) in [(8, 8), (9, 8), (10, 8)] {
        for cached in [false, true] {
            let mut cx = cx.new_app();
            let setup = Setup {
                cached,
                ..stacks(1, depth)
            };
            let (stage, cx) = stage(setup, &mut cx);
            let chain = stage.chains[0].clone();
            stage.open_all(setup, cx);
            assert_eq!(shown(&chain, cx), depth, "{setup:?}");
            // Focus is inside the deepest panel, which a dialog may suspend.
            let focused = cx.update(|window, cx| {
                let focus = chain[depth - 1].focus_handle(cx);
                window.focus(&focus, cx);
                Some(focus)
            });

            stage.ask(cx);
            // The first frame with the dialog must be right already.
            cx.redraw();
            assert_eq!(shown(&chain, cx), beneath, "{setup:?}");
            cx.run_until_parked();
            assert_eq!(shown(&chain, cx), beneath, "{setup:?}");
            assert!(all_open(&chain, cx), "{setup:?}");

            // Cancelling brings the rest back, with focus where it was.
            cx.press("enter");
            cx.run_until_parked();
            assert!(!stage.asks(cx), "{setup:?}");
            assert_eq!(shown(&chain, cx), depth, "{setup:?}");
            assert_eq!(
                cx.update(|window, cx| window.focused(cx)),
                focused,
                "{setup:?}"
            );

            stage.ask(cx);
            cx.run_until_parked();
            cx.click_on(CONFIRM);
            assert_eq!(taken(&stage.pressed), ["confirmed"], "{setup:?}");
            stage.ask(cx);
            cx.run_until_parked();
            cx.press("tab enter");
            assert_eq!(taken(&stage.pressed), ["confirmed"], "{setup:?}");
        }
    }
}

#[gpui::test]
fn a_suspended_popover_takes_no_keys_and_may_go_away(cx: &mut TestAppContext) {
    let setup = stacks(1, 9);
    let (stage, cx) = stage(setup, cx);
    stage.open_all(setup, cx);
    stage.ask(cx);
    cx.run_until_parked();
    let last = &stage.chains[0][8];
    cx.update(|window, cx| last.update(cx, |state, cx| state.close(window, cx)));
    cx.run_until_parked();
    // Escape closes the dialog, then the topmost popover that is left.
    cx.press("escape");
    cx.run_until_parked();
    assert!(!stage.asks(cx));
    assert_eq!(shown(&stage.chains[0], cx), 8);
    cx.press("escape");
    cx.run_until_parked();
    assert_eq!(shown(&stage.chains[0], cx), 7);
}

#[gpui::test]
fn surfaces_opened_at_once_all_appear_when_there_is_room(cx: &mut TestAppContext) {
    for setup in [stacks(2, 4), stacks(1, 8), wrapped(3, 4, 0)] {
        let mut cx = cx.new_app();
        let (stage, cx) = stage(setup, &mut cx);
        let options = AlertDialogOptions::new("Delete layout?");
        cx.update(|window, cx| {
            for state in stage.chains.iter().flatten() {
                state.update(cx, |state, cx| state.open(window, cx));
            }
            stage
                .dialog
                .update(cx, |dialog, cx| dialog.open(options, window, cx));
        });
        cx.run_until_parked();
        for chain in stage.chains.iter() {
            assert_eq!(shown(chain, cx), setup.depth, "{setup:?}");
        }
    }
}

/// GPUI panics past ten rounds.
#[gpui::test]
fn deep_stacks_never_exceed_the_rounds_gpui_has(cx: &mut TestAppContext) {
    for (chains, depth, wrappers) in [(1, 13, 0), (3, 3, 3), (1, 7, 3), (1, 12, 3), (2, 12, 1)] {
        for (priority, at_once) in [
            (0, false),
            (0, true),
            (DOCK_PRIORITY, false),
            (DOCK_PRIORITY, true),
        ] {
            let mut cx = cx.new_app();
            let setup = Setup {
                wrappers,
                at_once,
                ..wrapped(chains, depth, priority)
            };
            let (stage, cx) = stage(setup, &mut cx);
            stage.open_all(setup, cx);
            let fits = depth.min(10 - wrappers);
            assert_eq!(shown(&stage.chains[0], cx), fits, "{setup:?}");
            stage.ask(cx);
            cx.run_until_parked();
            cx.click_on(CONFIRM);
            assert_eq!(taken(&stage.pressed), ["confirmed"], "{setup:?}");
        }
    }
}

#[gpui::test]
fn a_dialog_covers_what_a_popover_defers_itself(cx: &mut TestAppContext) {
    let ((state, stage), _, cx) = host(
        cx,
        |window, cx| {
            let state = cx.new(|cx| PopoverState::new(window, cx));
            (state, Stage::new(&[], window, cx))
        },
        |(state, stage), _, _| {
            let log = stage.pressed.clone();
            let beneath = div()
                .occlude()
                .w(px(290.))
                .h(px(190.))
                .on_mouse_down(MouseButton::Left, move |_, _, _| note(&log, "beneath"));
            let anchor = popover_anchor(state, div().w(px(40.)).h(px(10.)));
            let panel = deferred(beneath).with_priority(DOCK_PRIORITY);
            div()
                .size_full()
                .child(place(350., 195., 40., 40.).child(anchor))
                .child(anchored_popover(state, panel))
                .child(stage.dialog.clone())
        },
    );
    cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
    cx.run_until_parked();
    stage.ask(cx);
    cx.run_until_parked();
    cx.click_on(CONFIRM);
    assert_eq!(taken(&stage.pressed), ["confirmed"]);
}

/// GPUI then reuses the popover with its old priority, one round later.
#[gpui::test]
fn a_dialog_covers_a_reused_view_that_moves_into_deferred_content(cx: &mut TestAppContext) {
    let moved = Rc::new(Cell::new(false));
    let wrap = moved.clone();
    let ((stage, _), page, cx) = host(
        cx,
        |window, cx| {
            let stage = Stage::new(&[1], window, cx);
            let drawn = stage.clone();
            let content: Content = Box::new(move |_, _| drawn.draw().into_any_element());
            (stage, cx.new(|_| Host { content }))
        },
        move |(stage, view), _, _| {
            let style = StyleRefinement::default().size_full();
            let view = gpui::AnyView::from(view.clone()).cached(style);
            let view = match wrap.get() {
                true => deferred(view)
                    .with_priority(DOCK_PRIORITY)
                    .into_any_element(),
                false => view.into_any_element(),
            };
            div().size_full().child(view).child(stage.dialog.clone())
        },
    );
    stage.open_all(stacks(1, 1), cx);
    stage.ask(cx);
    cx.run_until_parked();
    stage.painted.borrow_mut().clear();
    moved.set(true);
    page.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    assert!(stage.painted.borrow().is_empty(), "the view was not reused");
    cx.click_on(CONFIRM);
    assert_eq!(taken(&stage.pressed), ["confirmed"]);
}

#[gpui::test]
fn hidden_stacks_leave_their_rounds_to_others(cx: &mut TestAppContext) {
    let hidden = Rc::new([Cell::new(false), Cell::new(false)]);
    let hide = hidden.clone();
    let ((first, second), _, cx) = host(
        cx,
        |window, cx| {
            let first = Stage::new(&[4], window, cx);
            let second = Stage::new(&[6], window, cx);
            (first, second)
        },
        move |(first, second), _, _| {
            let part = |i: usize, stage: &Stage| {
                div()
                    .when(hide[i].get(), |part| part.hidden())
                    .child(stage.draw())
            };
            div()
                .size_full()
                .child(part(0, first))
                .child(first.dialog.clone())
                .child(part(1, second))
        },
    );
    first.open_all(stacks(1, 4), cx);
    first.ask(cx);
    cx.run_until_parked();
    hidden[0].set(true);
    cx.redraw();
    second.open_all(stacks(1, 6), cx);
    hidden[1].set(true);
    cx.redraw();
    hidden[0].set(false);
    cx.redraw();
    cx.run_until_parked();
    assert_eq!(shown(&first.chains[0], cx), 4);
    assert_eq!(shown(&second.chains[0], cx), 0);
    cx.click_on(CONFIRM);
    assert_eq!(taken(&first.pressed), ["confirmed"]);
}

#[gpui::test]
fn a_partly_clipped_confirm_does_nothing(cx: &mut TestAppContext) {
    let (stage, cx) = stage(stacks(0, 0), cx);
    let normal = size(px(WINDOW.0), px(WINDOW.1));
    stage.ask(cx);
    cx.run_until_parked();
    cx.press("tab");
    // At 320 by 30 a few pixels of the button are inside the window.
    for clipped in [size(px(320.), px(30.)), size(px(30.), px(20.))] {
        cx.simulate_resize(clipped);
        cx.run_until_parked();
        cx.press("enter");
        cx.press("space");
        assert!(taken(&stage.pressed).is_empty() && stage.asks(cx));
    }
    cx.simulate_resize(size(px(320.), px(30.)));
    cx.run_until_parked();
    let button = cx.bounds(CONFIRM);
    cx.click_at(button.center().x.into(), f32::from(button.top()) + 1.);
    assert!(taken(&stage.pressed).is_empty() && stage.asks(cx));

    cx.simulate_resize(normal);
    cx.run_until_parked();
    cx.press("enter");
    assert_eq!(taken(&stage.pressed), ["confirmed"]);
}

/// The suspended popover leaves the page, so focus cannot return into what was nested in it.
#[gpui::test]
fn focus_skips_a_suspended_popover_that_left_the_page(cx: &mut TestAppContext) {
    let removed = Rc::new(Cell::new(false));
    let remove = removed.clone();
    let ((stage, page), _, cx) = host(
        cx,
        |window, cx| (Stage::new(&[10], window, cx), cx.focus_handle()),
        move |(stage, page), _, _| {
            div()
                .size_full()
                .child(div().track_focus(page).size(px(10.)))
                .when(!remove.get(), |page| page.child(stage.draw()))
                .child(stage.dialog.clone())
        },
    );
    cx.update(|window, cx| window.focus(&page, cx));
    stage.open_all(stacks(1, 10), cx);
    let last = stage.chains[0][9].clone();
    cx.update(|window, cx| window.focus(&last.focus_handle(cx), cx));
    stage.ask(cx);
    cx.run_until_parked();
    removed.set(true);
    cx.redraw();
    cx.run_until_parked();
    cx.press("enter");
    cx.run_until_parked();
    assert!(!stage.asks(cx));
    assert!(cx.update(|window, _| page.is_focused(window)));
}

#[gpui::test]
fn confirm_works_at_fractional_window_sizes(cx: &mut TestAppContext) {
    let (stage, cx) = stage(stacks(0, 0), cx);
    for step in 0..40 {
        let extra = step as f32 * 0.37;
        cx.simulate_resize(size(px(320.1 + extra), px(200.3 + extra)));
        stage.ask(cx);
        cx.run_until_parked();
        cx.press("tab enter");
        assert_eq!(taken(&stage.pressed), ["confirmed"], "{extra}");
    }
}
