//! What other code queues inside popovers, around them, or in a view that GPUI reuses.

use crate::rounds::{Setup, Stage, stacks, stage, wrapped};
use crate::*;
use cujuju_ui::hooks::drag_click_guard;
use cujuju_ui::popover::{PopoverState, anchored_popover, popover_anchor};
use gpui::{AnyView, MouseButton, StyleRefinement, deferred};
use std::cell::Cell;

const CONFIRM: &str = "alert-dialog-confirm";
/// As the floating panels of a dock have.
const DOCK_PRIORITY: usize = 50;
/// Content deferred inside a tenth popover would need a round that GPUI does not have.
const DEEPEST: usize = 9;

fn cached(view: &Entity<Host>) -> impl IntoElement + use<> {
    AnyView::from(view.clone()).cached(StyleRefinement::default().size_full())
}

fn open(state: &Entity<PopoverState>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
    cx.run_until_parked_with_frame();
}

fn is_shown(state: &Entity<PopoverState>, cx: &mut VisualTestContext) -> bool {
    state.read_with(cx, |state, _| state.is_shown())
}

/// Opaque panels, one inside the other. The innermost defers its content.
fn deferring_stack(stage: &Stage) -> gpui::Div {
    let log = stage.pressed.clone();
    let panel = || div().w(px(600.)).h(px(300.));
    let content = panel()
        .occlude()
        .on_mouse_down(MouseButton::Left, move |_, _, _| note(&log, "beneath"));
    let content = div().child(deferred(content).with_priority(DOCK_PRIORITY));
    let nested = stage.chains[0]
        .iter()
        .rev()
        .fold(content, |content, state| {
            let trigger = div().w(px(40.)).h(px(5.));
            div()
                .child(popover_anchor(state, trigger))
                .child(anchored_popover(state, panel().child(content)))
        });
    place(100., 90., 40., 5.).child(nested)
}

#[gpui::test]
fn a_dialog_covers_what_the_innermost_popover_defers(cx: &mut TestAppContext) {
    for depth in 1..=DEEPEST {
        for (reuse, guarded) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut cx = cx.new_app();
            let ((stage, _), _, ref mut cx) = host(
                &mut cx,
                |window, cx| {
                    let stage = Stage::new(&[depth], window, cx);
                    let drawn = stage.clone();
                    let content: Content =
                        Box::new(move |_, _| deferring_stack(&drawn).into_any_element());
                    (stage, cx.new(|_| Host { content }))
                },
                move |(stage, view), _, _| {
                    div()
                        .size_full()
                        .map(|page| match reuse {
                            true => page.child(cached(view)),
                            false => page.child(view.clone()),
                        })
                        .child(stage.dialog.clone())
                        .when(guarded, |page| page.child(drag_click_guard()))
                },
            );
            stage.open_all(stacks(1, depth), cx);
            stage.ask(cx);
            cx.run_until_parked_with_frame();
            let context = format!("{depth} deep, cached: {reuse}, guarded: {guarded}");
            let shown = stage.chains[0].iter().filter(|state| is_shown(state, cx));
            assert_eq!(shown.count(), depth.min(8), "{context}");
            // Only the dialog redraws, so GPUI may reuse everything else.
            stage.dialog.update(cx, |_, cx| cx.notify());
            cx.run_until_parked_with_frame();
            cx.click_on(CONFIRM);
            assert_eq!(taken(&stage.pressed), ["confirmed"], "{context}");
            let returned = stage.chains[0].iter().all(|state| is_shown(state, cx));
            assert!(returned, "{context}");
        }
    }
}

/// Drawn inside the panel of a dialog, so that popovers can open from it.
#[gpui::test]
fn a_popover_newer_than_the_dialog_stays_on_top(cx: &mut TestAppContext) {
    for depth in 1..=DEEPEST {
        let mut cx = cx.new_app();
        let ((stage, newer), _, ref mut cx) = host(
            &mut cx,
            |window, cx| {
                let stage = Stage::new(&[depth], window, cx);
                (stage, cx.new(|cx| PopoverState::new(window, cx)))
            },
            |(stage, newer), _, _| {
                let log = stage.pressed.clone();
                let panel = div()
                    .w(px(600.))
                    .h(px(300.))
                    .on_mouse_down(MouseButton::Left, move |_, _, _| note(&log, "newer"));
                let anchor = popover_anchor(newer, div().w(px(40.)).h(px(5.)));
                div()
                    .size_full()
                    .child(deferring_stack(stage))
                    .child(place(100., 90., 40., 5.).child(anchor))
                    .child(anchored_popover(newer, panel))
                    .child(stage.dialog.clone())
            },
        );
        stage.open_all(stacks(1, depth), cx);
        stage.ask(cx);
        cx.run_until_parked_with_frame();
        open(&newer, cx);
        let confirm = cx.bounds(CONFIRM).center();
        cx.click_at(confirm.x.into(), confirm.y.into());
        assert_eq!(taken(&stage.pressed), ["newer"], "{depth}");
        assert!(stage.asks(cx) && is_shown(&newer, cx), "{depth}");
    }
}

/// GPUI first reuses the popovers with their old priorities, one round later.
#[gpui::test]
fn a_dialog_covers_a_reused_view_that_moves_into_deferred_content(cx: &mut TestAppContext) {
    for (chains, depth) in [(1, 1), (2, 1), (7, 2), (1, 8)] {
        let mut cx = cx.new_app();
        let moved = Rc::new(Cell::new(false));
        let wrap = moved.clone();
        let ((stage, _), page, ref mut cx) = host(
            &mut cx,
            |window, cx| {
                let stage = Stage::new(&vec![depth; chains], window, cx);
                let drawn = stage.clone();
                let content: Content = Box::new(move |_, _| drawn.draw().into_any_element());
                (stage, cx.new(|_| Host { content }))
            },
            move |(stage, view), _, _| {
                let view = match wrap.get() {
                    true => deferred(cached(view))
                        .with_priority(DOCK_PRIORITY)
                        .into_any_element(),
                    false => cached(view).into_any_element(),
                };
                div().size_full().child(view).child(stage.dialog.clone())
            },
        );
        stage.open_all(stacks(chains, depth), cx);
        stage.ask(cx);
        cx.run_until_parked_with_frame();
        for wrapped in [true, false, true] {
            moved.set(wrapped);
            page.update(cx, |_, cx| cx.notify());
            cx.run_until_parked_with_frame();
            cx.click_on(CONFIRM);
            assert_eq!(taken(&stage.pressed), ["confirmed"], "{chains} of {depth}");
            stage.ask(cx);
            cx.run_until_parked_with_frame();
        }
    }
}

#[gpui::test]
fn the_newer_popover_stays_on_top_when_a_reused_view_moves(cx: &mut TestAppContext) {
    let moved = Rc::new(Cell::new(false));
    let wrap = moved.clone();
    let ((older, newer, _), page, ref mut cx) = host(
        cx,
        |window, cx| {
            let older = Stage::new(&[1], window, cx);
            let newer = Stage::new(&[1], window, cx);
            let drawn = older.clone();
            let content: Content = Box::new(move |_, _| drawn.draw().into_any_element());
            (older, newer, cx.new(|_| Host { content }))
        },
        move |(_, newer, view), _, _| {
            let view = match wrap.get() {
                true => deferred(cached(view)).into_any_element(),
                false => cached(view).into_any_element(),
            };
            div()
                .size_full()
                .child(view)
                .child(place(0., 0., 800., 600.).child(newer.draw()))
        },
    );
    older.open_all(stacks(1, 1), cx);
    newer.open_all(stacks(1, 1), cx);
    moved.set(true);
    page.update(cx, |_, cx| cx.notify());
    cx.run_until_parked_with_frame();
    cx.click_at(480., 270.);
    assert_eq!(taken(&newer.pressed), ["0-0"]);
    assert!(taken(&older.pressed).is_empty());
}

/// Drawing again without reuse must happen once, not in every frame.
#[gpui::test]
fn a_reused_view_is_drawn_once_more_and_then_rests(cx: &mut TestAppContext) {
    let setup = Setup {
        cached: true,
        ..stacks(2, 1)
    };
    let (stage, ref mut cx) = stage(setup, cx);
    stage.open_all(setup, cx);
    stage.painted.borrow_mut().clear();
    stage.dialog.update(cx, |_, cx| cx.notify());
    cx.run_until_parked_with_frame();
    assert_eq!(stage.painted.borrow().len(), 2);
    cx.run_until_parked_with_frame();
    assert_eq!(stage.painted.borrow().len(), 2);
}

#[gpui::test]
fn a_popover_deep_in_deferred_content_appears_or_stays_hidden(cx: &mut TestAppContext) {
    for wrappers in 1..=9 {
        for guarded in [false, true] {
            let mut cx = cx.new_app();
            let setup = Setup {
                wrappers,
                ..wrapped(1, 1, DOCK_PRIORITY)
            };
            let ((stage, _), _, ref mut cx) = host(
                &mut cx,
                |window, cx| (Stage::new(&[1], window, cx), ()),
                move |(stage, ()), _, _| {
                    let content =
                        (0..wrappers).fold(stage.draw().into_any_element(), |inner, _| {
                            deferred(inner)
                                .with_priority(DOCK_PRIORITY)
                                .into_any_element()
                        });
                    div()
                        .size_full()
                        .child(content)
                        .child(stage.dialog.clone())
                        .when(guarded, |page| page.child(drag_click_guard()))
                },
            );
            stage.open_all(setup, cx);
            // Only the guard counts all ten rounds. After nine, the last may have begun already.
            let deepest = if guarded { 8 } else { 7 };
            let shown = is_shown(&stage.chains[0][0], cx);
            assert_eq!(shown, wrappers <= deepest, "{wrappers}, {guarded}");
        }
    }
}

/// GPUI places the tenth wrapper before our marker of that round, so the count is one short.
#[gpui::test]
fn a_popover_stays_hidden_once_its_wrappers_leave_no_round(cx: &mut TestAppContext) {
    let wrappers = Rc::new(Cell::new(8));
    let count = wrappers.clone();
    let (stage, _, ref mut cx) = host(
        cx,
        |window, cx| Stage::new(&[1], window, cx),
        move |stage, _, _| {
            let content = (0..count.get()).fold(stage.draw().into_any_element(), |inner, _| {
                deferred(inner).into_any_element()
            });
            div()
                .size_full()
                .child(content)
                .child(stage.dialog.clone())
                .child(drag_click_guard())
        },
    );
    stage.open_all(stacks(1, 1), cx);
    for (count, shown) in [(8, true), (9, true), (10, false), (9, true), (8, true)] {
        wrappers.set(count);
        cx.redraw();
        cx.redraw();
        assert_eq!(is_shown(&stage.chains[0][0], cx), shown, "{count}");
    }
}

#[gpui::test]
fn a_hidden_popover_returns_once_its_view_leaves_deferred_content(cx: &mut TestAppContext) {
    let wrappers = Rc::new(Cell::new(8));
    let count = wrappers.clone();
    let ((stage, _), page, ref mut cx) = host(
        cx,
        |window, cx| {
            let stage = Stage::new(&[1], window, cx);
            let drawn = stage.clone();
            let content: Content = Box::new(move |_, _| drawn.draw().into_any_element());
            (stage, cx.new(|_| Host { content }))
        },
        move |(stage, view), _, _| {
            let view = (0..count.get()).fold(cached(view).into_any_element(), |inner, _| {
                deferred(inner)
                    .with_priority(DOCK_PRIORITY)
                    .into_any_element()
            });
            div()
                .size_full()
                .child(view)
                .child(stage.dialog.clone())
                .child(drag_click_guard())
        },
    );
    stage.open_all(stacks(1, 1), cx);
    stage.ask(cx);
    cx.run_until_parked_with_frame();
    assert!(!is_shown(&stage.chains[0][0], cx));
    wrappers.set(0);
    page.update(cx, |_, cx| cx.notify());
    cx.run_until_parked_with_frame();
    assert!(is_shown(&stage.chains[0][0], cx));
    cx.click_on(CONFIRM);
    assert_eq!(taken(&stage.pressed), ["confirmed"]);
}

/// Nothing else is open that would make GPUI draw the view again.
#[gpui::test]
fn a_lone_popover_in_a_reused_view_returns_once_there_is_room(cx: &mut TestAppContext) {
    let wrappers = Rc::new(Cell::new(DEEPEST));
    let count = wrappers.clone();
    let ((stage, _), page, ref mut cx) = host(
        cx,
        |window, cx| {
            let stage = Stage::new(&[1], window, cx);
            let drawn = stage.clone();
            let content: Content = Box::new(move |_, _| drawn.draw().into_any_element());
            (stage, cx.new(|_| Host { content }))
        },
        move |(_, view), _, _| {
            let view = (0..count.get()).fold(cached(view).into_any_element(), |inner, _| {
                deferred(inner)
                    .with_priority(DOCK_PRIORITY)
                    .into_any_element()
            });
            div().size_full().child(view).child(drag_click_guard())
        },
    );
    stage.open_all(stacks(1, 1), cx);
    cx.run_until_parked_with_frame();
    assert!(!is_shown(&stage.chains[0][0], cx));
    wrappers.set(0);
    page.update(cx, |_, cx| cx.notify());
    cx.settle();
    assert!(is_shown(&stage.chains[0][0], cx));
}
