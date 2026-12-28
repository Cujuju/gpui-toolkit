//! Where keys and focus go when a surface is covered, clipped or closed out of order.

use crate::rounds::{Stage, stacks};
use crate::*;
use cujuju_ui::alert_dialog::AlertDialogOptions;
use cujuju_ui::popover::{PopoverState, anchored_popover, popover_anchor};
use std::cell::Cell;

#[gpui::test]
fn keys_do_not_press_a_button_that_a_newer_popover_covers(cx: &mut TestAppContext) {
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
    let open = |open: bool, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            state.update(cx, |state, cx| match open {
                true => state.open(window, cx),
                false => state.close(window, cx),
            })
        });
        cx.run_until_parked_with_frame();
    };
    // On Cancel, then on Confirm.
    open(true, cx);
    cx.press("enter");
    cx.press("space");
    assert!(stage.asks(cx));
    open(false, cx);
    cx.press("tab");
    open(true, cx);
    cx.press("enter");
    cx.press("space");
    assert!(taken(&stage.pressed).is_empty() && stage.asks(cx));
    open(false, cx);
    cx.press("enter");
    assert_eq!(taken(&stage.pressed), ["confirmed"]);
}

/// The dialog was opened from a field in the ninth popover, which it then hides.
#[gpui::test]
fn focus_skips_a_popover_that_closed_beneath_a_dialog(cx: &mut TestAppContext) {
    let ((stage, page, field), _, ref mut cx) = host(
        cx,
        |window, cx| {
            let stage = Stage::new(&[9], window, cx);
            (stage, cx.focus_handle(), cx.focus_handle())
        },
        |(stage, page, field), _, _| {
            let field = div().size(px(40.)).track_focus(field);
            let nested = stage.chains[0].iter().rev().fold(field, |inner, state| {
                div()
                    .child(popover_anchor(state, div().size(px(20.))))
                    .child(anchored_popover(state, inner))
            });
            div()
                .size_full()
                .child(div().track_focus(page).size(px(10.)))
                .child(nested)
                .child(stage.dialog.clone())
        },
    );
    // Closing the outermost closes the rest as well.
    for closed in [8, 0] {
        cx.move_focus(&page);
        stage.open_all(stacks(1, 9), cx);
        cx.move_focus(&field);
        stage.ask(cx);
        cx.run_until_parked_with_frame();
        let state = &stage.chains[0][closed];
        cx.update(|window, cx| state.update(cx, |state, cx| state.close(window, cx)));
        cx.run_until_parked_with_frame();
        cx.press("escape");
        assert!(!stage.asks(cx) && cx.has_focus(&page), "{closed}");
    }
}

#[gpui::test]
fn focus_returns_from_a_dialog_that_closed_before_it_was_drawn(cx: &mut TestAppContext) {
    let ((first, second, page), _, ref mut cx) = host(
        cx,
        |window, cx| {
            let first = Stage::new(&[], window, cx);
            (first, Stage::new(&[], window, cx), cx.focus_handle())
        },
        |(first, second, page), _, _| {
            div()
                .size_full()
                .track_focus(page)
                .child(first.dialog.clone())
                .child(second.dialog.clone())
        },
    );
    for starts_on_page in [true, false] {
        for both in [false, true] {
            cx.update(|window, cx| match starts_on_page {
                true => window.focus(&page, cx),
                false => window.blur(cx),
            });
            cx.run_until_parked_with_frame();
            cx.update(|window, cx| {
                for stage in [&first, &second].into_iter().take(1 + usize::from(both)) {
                    let options = AlertDialogOptions::new("Delete layout?");
                    let dialog = &stage.dialog;
                    dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
                }
                first
                    .dialog
                    .update(cx, |dialog, cx| dialog.close(window, cx));
            });
            cx.run_until_parked_with_frame();
            if both {
                assert!(second.asks(cx));
                cx.press("escape");
            }
            let focused = cx.update(|window, cx| window.focused(cx));
            assert_eq!(focused, starts_on_page.then(|| page.clone()), "{both}");
        }
    }
}

#[gpui::test]
fn confirm_needs_a_line_of_text_in_view(cx: &mut TestAppContext) {
    let (stage, ref mut cx) = crate::rounds::stage(stacks(0, 0), cx);
    let mut confirmed = Vec::new();
    for height in (80..=200).step_by(5) {
        cx.simulate_resize(size(px(320.), px(height as f32)));
        stage.ask(cx);
        cx.run_until_parked_with_frame();
        let (padding, title_line) = (20., 26.);
        let room = cx.bounds("alert-dialog-confirm").top() - cx.bounds("alert-dialog").top();
        cx.press("tab enter");
        if taken(&stage.pressed).is_empty() {
            // Cancel always works.
            cx.press("escape");
        } else {
            assert!(
                room >= px(padding + title_line),
                "no text at {height}: {room}"
            );
            confirmed.push(height);
        }
        assert!(!stage.asks(cx));
    }
    assert_eq!(confirmed.first(), Some(&130));
}

/// The dialog was opened from a field in the first of two popovers, which hide together.
#[gpui::test]
fn focus_skips_a_popover_that_stays_hidden(cx: &mut TestAppContext) {
    for closes in [false, true] {
        let mut cx = cx.new_app();
        let hidden = Rc::new([Cell::new(false), Cell::new(false)]);
        let hide = hidden.clone();
        let ((stage, page, field), _, ref mut cx) = host(
            &mut cx,
            |window, cx| {
                let stage = Stage::new(&[1, 1], window, cx);
                (stage, cx.focus_handle(), cx.focus_handle())
            },
            move |(stage, page, field), _, _| {
                let part = |i: usize| {
                    let state = &stage.chains[i][0];
                    let panel = div()
                        .size(px(40.))
                        .when(i == 0, |panel| panel.track_focus(field));
                    div()
                        .when(hide[i].get(), |part| part.hidden())
                        .child(popover_anchor(state, div().size(px(15.))))
                        .child(anchored_popover(state, panel))
                };
                div()
                    .size_full()
                    .track_focus(page)
                    .child(part(0))
                    .child(part(1))
                    .child(stage.dialog.clone())
            },
        );
        let is_shown = |i: usize, cx: &mut VisualTestContext| {
            stage.chains[i][0].read_with(cx, |state, _| state.is_shown())
        };
        cx.move_focus(&page);
        stage.open_all(stacks(2, 1), cx);
        cx.move_focus(&field);
        stage.ask(cx);
        cx.run_until_parked_with_frame();
        hidden.iter().for_each(|part| part.set(true));
        cx.redraw();
        assert!(!is_shown(0, cx) && !is_shown(1, cx));
        if closes {
            let first = stage.chains[0][0].clone();
            cx.update(|window, cx| first.update(cx, |state, cx| state.close(window, cx)));
            cx.run_until_parked_with_frame();
        }
        hidden[1].set(false);
        cx.redraw();
        assert!(is_shown(1, cx));
        cx.press("escape");
        assert!(!stage.asks(cx) && cx.has_focus(&page), "{closes}");
    }
}

/// Three popovers, each opened from the field of the one before, and a dialog opened from the last.
#[gpui::test]
fn focus_returns_through_popovers_hidden_in_any_order(cx: &mut TestAppContext) {
    let orders = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    for hiding in orders {
        // Any number of them may return, in any order.
        let returns = orders
            .iter()
            .flat_map(|order| (0..=order.len()).map(move |count| &order[..count]));
        for returning in returns {
            let mut cx = cx.new_app();
            let hidden = Rc::new([(); 3].map(|_| Cell::new(false)));
            let hide = hidden.clone();
            let ((stage, page, fields), _, ref mut cx) = host(
                &mut cx,
                |window, cx| {
                    let fields = [(); 3].map(|_| cx.focus_handle());
                    let stage = Stage::new(&[1, 1, 1], window, cx);
                    (stage, cx.focus_handle(), fields)
                },
                move |(stage, page, fields), _, _| {
                    let part = |i: usize| {
                        let state = &stage.chains[i][0];
                        let field = div().size(px(40.)).track_focus(&fields[i]);
                        div()
                            .when(hide[i].get(), |part| part.hidden())
                            .child(popover_anchor(state, div().size(px(15.))))
                            .child(anchored_popover(state, field))
                    };
                    div()
                        .size_full()
                        .track_focus(page)
                        .children((0..3).map(part))
                        .child(stage.dialog.clone())
                },
            );
            cx.move_focus(&page);
            for (chain, field) in stage.chains.iter().zip(&fields) {
                cx.update(|window, cx| chain[0].update(cx, |state, cx| state.open(window, cx)));
                cx.run_until_parked_with_frame();
                cx.move_focus(field);
            }
            stage.ask(cx);
            cx.run_until_parked_with_frame();
            for i in hiding {
                hidden[i].set(true);
                cx.redraw();
            }
            for i in returning {
                hidden[*i].set(false);
                cx.redraw();
            }
            cx.press("escape");
            let expected = returning.iter().max().map_or(&page, |i| &fields[*i]);
            assert!(cx.has_focus(expected), "{hiding:?}, then {returning:?}");
        }
    }
}

/// Clips a popover that holds focus. In the same update another field takes focus, if there is one,
/// which is first drawn a frame later.
#[gpui::test]
fn a_new_field_keeps_focus_when_a_popover_is_hidden_with_it(cx: &mut TestAppContext) {
    for drawn in [true, false] {
        let mut cx = cx.new_app();
        let step = Rc::new(Cell::new(0));
        let at_step = step.clone();
        let ((state, trigger, inside, field), page, ref mut cx) = host(
            &mut cx,
            |window, cx| {
                let state = cx.new(|cx| PopoverState::new(window, cx));
                (
                    state,
                    cx.focus_handle(),
                    cx.focus_handle(),
                    cx.focus_handle(),
                )
            },
            move |(state, trigger, inside, field), window, _| {
                if at_step.get() == 1 {
                    let next = at_step.clone();
                    window.on_next_frame(move |window, _| {
                        next.set(2);
                        window.refresh();
                    });
                }
                let anchor = popover_anchor(state, div().size(px(20.)));
                let panel = div().size(px(40.)).track_focus(inside);
                div()
                    .size_full()
                    .child(place(20., 20., 20., 20.).track_focus(trigger))
                    .child(
                        div()
                            .when(at_step.get() > 0, |part| part.hidden())
                            .child(anchor)
                            .child(anchored_popover(state, panel)),
                    )
                    .when(drawn && at_step.get() == 2, |page| {
                        page.child(place(200., 20., 20., 20.).track_focus(field))
                    })
            },
        );
        cx.move_focus(&trigger);
        cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
        cx.run_until_parked_with_frame();
        cx.move_focus(&inside);
        cx.update(|window, cx| {
            step.set(1);
            page.update(cx, |_, cx| cx.notify());
            window.focus(&field, cx);
        });
        cx.settle();
        for _ in 0..3 {
            cx.update(|window, cx| window.run_next_frame_callbacks(cx));
            cx.run_until_parked_with_frame();
        }
        assert!(
            cx.has_focus(if drawn { &field } else { &trigger }),
            "{drawn}"
        );
    }
}

#[gpui::test]
fn tab_skips_directly_focusable_editors(cx: &mut TestAppContext) {
    use cujuju_ui::input::TextInput;
    use gpui::Focusable;
    let ((before, editor, after), _, ref mut cx) = host(
        cx,
        |_, cx| {
            (
                cx.focus_handle().tab_stop(true),
                cx.new(|cx| {
                    TextInput::multiline("", 2, cx)
                        .tab_index(-1)
                        .tab_stop(false)
                }),
                cx.focus_handle().tab_stop(true),
            )
        },
        |(before, editor, after), _, _| {
            div()
                .child(div().id("before").track_focus(before))
                .child(editor.clone())
                .child(div().id("after").track_focus(after))
        },
    );
    cx.update(|w, cx| {
        w.focus(&before, cx);
        w.focus_next(cx);
    });
    assert!(cx.has_focus(&after));
    let field = cx.update(|w, cx| {
        let field = editor.read(cx).focus_handle(cx);
        w.focus(&field, cx);
        field
    });
    assert!(cx.has_focus(&field));
    cx.update(|w, cx| w.focus_next(cx));
    assert!(cx.has_focus(&before));
}
