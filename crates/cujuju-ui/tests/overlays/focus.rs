//! Where keys and focus go when a surface is covered, clipped or closed out of order.

use crate::rounds::{Stage, stacks};
use crate::*;
use cujuju_ui::alert_dialog::AlertDialogOptions;
use cujuju_ui::popover::{PopoverState, anchored_popover, popover_anchor};
use std::cell::Cell;

#[gpui::test]
fn keys_do_not_press_a_button_that_a_newer_popover_covers(cx: &mut TestAppContext) {
    let ((stage, state), _, cx) = host(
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
    cx.run_until_parked();
    let open = |open: bool, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            state.update(cx, |state, cx| match open {
                true => state.open(window, cx),
                false => state.close(window, cx),
            })
        });
        cx.run_until_parked();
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
    let ((stage, page, field), _, cx) = host(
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
        cx.run_until_parked();
        let state = &stage.chains[0][closed];
        cx.update(|window, cx| state.update(cx, |state, cx| state.close(window, cx)));
        cx.run_until_parked();
        cx.press("escape");
        assert!(!stage.asks(cx) && cx.has_focus(&page), "{closed}");
    }
}

#[gpui::test]
fn focus_returns_from_a_dialog_that_closed_before_it_was_drawn(cx: &mut TestAppContext) {
    let ((first, second, page), _, cx) = host(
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
            cx.run_until_parked();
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
            cx.run_until_parked();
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
    let (stage, cx) = crate::rounds::stage(stacks(0, 0), cx);
    let mut confirmed = Vec::new();
    for height in (80..=200).step_by(5) {
        cx.simulate_resize(size(px(320.), px(height as f32)));
        stage.ask(cx);
        cx.run_until_parked();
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
        let ((stage, page, field), _, cx) = host(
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
        cx.run_until_parked();
        hidden.iter().for_each(|part| part.set(true));
        cx.redraw();
        assert!(!is_shown(0, cx) && !is_shown(1, cx));
        if closes {
            let first = stage.chains[0][0].clone();
            cx.update(|window, cx| first.update(cx, |state, cx| state.close(window, cx)));
            cx.run_until_parked();
        }
        hidden[1].set(false);
        cx.redraw();
        assert!(is_shown(1, cx));
        cx.press("escape");
        assert!(!stage.asks(cx) && cx.has_focus(&page), "{closes}");
    }
}
