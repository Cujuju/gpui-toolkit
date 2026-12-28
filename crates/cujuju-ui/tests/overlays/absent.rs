//! Focus that would return to something that is no longer drawn, or not yet.

use crate::{
    returning::{Parts, ask, close_menu, dismiss, is_open, open_menu, parts, set, show},
    *,
};
use cujuju_ui::alert_dialog::{AlertDialog, AlertDialogOptions, Confirm};
use gpui::Focusable;
use std::cell::Cell;

/// Draws two frames, after which focus has left what is still absent.
fn next_frames(cx: &mut VisualTestContext) {
    for _ in 0..2 {
        cx.update(|window, cx| window.run_next_frame_callbacks(cx));
        cx.redraw();
    }
}

fn open_dialog(
    dialog: &Entity<AlertDialog>,
    options: AlertDialogOptions,
    cx: &mut VisualTestContext,
) {
    cx.update(|window, cx| dialog.update(cx, |dialog, cx| dialog.open(options, window, cx)));
    cx.run_until_parked_with_frame();
}

fn close_popover(parts: &Parts, cx: &mut VisualTestContext) {
    let popover = &parts.popover;
    cx.update(|window, cx| popover.update(cx, |popover, cx| popover.close(window, cx)));
    cx.run_until_parked_with_frame();
}

fn has_panel_focus(parts: &Parts, cx: &mut VisualTestContext) -> bool {
    let panel = parts
        .popover
        .read_with(cx, |state, cx| state.focus_handle(cx));
    cx.has_focus(&panel)
}

#[gpui::test]
fn a_popover_gets_focus_for_a_field_it_no_longer_has(cx: &mut TestAppContext) {
    for (returns, closes) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut cx = cx.new_app();
        let (parts, ref mut cx) = parts(&mut cx);
        show(&parts.popover, cx);
        cx.move_focus(&parts.field);
        ask(&parts.first, &parts.log, cx);
        set(&parts.field_removed, true, cx);
        assert!(!cx.shows("field"));
        set(&parts.field_removed, !returns, cx);
        if closes {
            close_popover(&parts, cx);
        }
        dismiss(&parts.first, cx);
        next_frames(cx);
        let case = format!("returns: {returns}, closes: {closes}");
        assert_eq!(cx.has_focus(&parts.page), closes, "{case}");
        assert_eq!(cx.has_focus(&parts.field), returns && !closes, "{case}");
        assert_eq!(has_panel_focus(&parts, cx), !returns && !closes, "{case}");
    }
}

#[gpui::test]
fn confirming_can_remove_the_field_that_had_focus(cx: &mut TestAppContext) {
    let (parts, ref mut cx) = parts(cx);
    show(&parts.popover, cx);
    cx.move_focus(&parts.field);
    let removed = parts.field_removed.clone();
    let options = AlertDialogOptions::new("Delete layout?").on_confirm(move |_, _| {
        removed.set(true);
        Confirm::Done
    });
    open_dialog(&parts.first, options, cx);
    cx.press("tab enter");
    assert!(!is_open(&parts.first, cx) && !cx.shows("field"));
    next_frames(cx);
    assert!(has_panel_focus(&parts, cx));
}

/// When the popover closes, compared with the dialog.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Closes {
    Earlier,
    /// In the dialog's `on_close`, while focus is still on its way back.
    Meanwhile,
    Later,
}

#[gpui::test]
fn a_popover_that_closes_passes_on_focus_for_an_absent_field(cx: &mut TestAppContext) {
    for key in ["escape", "tab enter"] {
        for removed in [false, true] {
            for closes in [Closes::Earlier, Closes::Meanwhile, Closes::Later] {
                let mut cx = cx.new_app();
                let (parts, ref mut cx) = parts(&mut cx);
                show(&parts.popover, cx);
                cx.move_focus(&parts.field);
                let popover = parts.popover.clone();
                let options = AlertDialogOptions::new("Delete layout?")
                    .on_confirm(|_, _| Confirm::Done)
                    .on_close(move |window, cx| {
                        if closes == Closes::Meanwhile {
                            popover.update(cx, |popover, cx| popover.close(window, cx));
                        }
                    });
                open_dialog(&parts.first, options, cx);
                set(&parts.field_removed, removed, cx);
                if closes == Closes::Earlier {
                    close_popover(&parts, cx);
                }
                cx.press(key);
                next_frames(cx);
                if closes == Closes::Later {
                    close_popover(&parts, cx);
                    next_frames(cx);
                }
                assert!(!is_open(&parts.first, cx));
                let case = format!("{key}, removed: {removed}, {closes:?}");
                assert!(cx.has_focus(&parts.page), "{case}");
                taken(&parts.log);
                cx.press("enter");
                assert_eq!(taken(&parts.log), ["enter"], "{case}");
            }
        }
    }
}

/// The second dialog opens before a frame shows that the field is absent.
#[gpui::test]
fn a_dialog_opened_by_a_closing_one_returns_focus_to_the_popover(cx: &mut TestAppContext) {
    for closes in [false, true] {
        let mut cx = cx.new_app();
        let (parts, ref mut cx) = parts(&mut cx);
        show(&parts.popover, cx);
        cx.move_focus(&parts.field);
        let second = parts.second.clone();
        let options = AlertDialogOptions::new("Delete layout?").on_close(move |window, cx| {
            let options = AlertDialogOptions::new("Delete its rows?");
            second.update(cx, |dialog, cx| dialog.open(options, window, cx));
        });
        open_dialog(&parts.first, options, cx);
        set(&parts.field_removed, true, cx);
        dismiss(&parts.first, cx);
        next_frames(cx);
        assert!(is_open(&parts.second, cx));
        if closes {
            close_popover(&parts, cx);
        }
        dismiss(&parts.second, cx);
        next_frames(cx);
        assert_eq!(has_panel_focus(&parts, cx), !closes);
        assert_eq!(cx.has_focus(&parts.page), closes);
    }
}

#[gpui::test]
fn a_field_drawn_once_the_dialog_has_closed_keeps_focus(cx: &mut TestAppContext) {
    let (parts, ref mut cx) = parts(cx);
    show(&parts.popover, cx);
    cx.move_focus(&parts.field);
    ask(&parts.first, &parts.log, cx);
    set(&parts.field_removed, true, cx);
    parts.field_removed.set(false);
    dismiss(&parts.first, cx);
    next_frames(cx);
    assert!(cx.has_focus(&parts.field));
}

#[gpui::test]
fn focus_leaves_a_page_field_that_was_removed(cx: &mut TestAppContext) {
    let ((dialog, field, removed), _, ref mut cx) = host(
        cx,
        |window, cx| {
            let dialog = cx.new(|cx| AlertDialog::new(window, cx));
            (dialog, cx.focus_handle(), Rc::new(Cell::new(false)))
        },
        |(dialog, field, removed), _, _| {
            let field = div().size(px(20.)).track_focus(field);
            div()
                .child(dialog.clone())
                .when(!removed.get(), |page| page.child(field))
        },
    );
    cx.move_focus(&field);
    ask(&dialog, &Log::default(), cx);
    set(&removed, true, cx);
    dismiss(&dialog, cx);
    next_frames(cx);
    assert!(cx.update(|window, cx| window.focused(cx).is_none()));
}

#[gpui::test]
fn a_field_hidden_before_its_first_frame_does_not_get_focus(cx: &mut TestAppContext) {
    let (parts, ref mut cx) = parts(cx);
    parts.popover_hidden.set(true);
    cx.update(|window, cx| {
        parts.popover.update(cx, |state, cx| state.open(window, cx));
        window.focus(&parts.field, cx);
        let options = AlertDialogOptions::new("Delete layout?");
        let dialog = &parts.first;
        dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
    });
    cx.run_until_parked_with_frame();
    assert!(!cx.shows("field") && is_open(&parts.first, cx));
    dismiss(&parts.first, cx);
    next_frames(cx);
    assert!(cx.has_focus(&parts.page));
}

/// The dialog comes back while the field is absent, so the popover around it is found later.
#[gpui::test]
fn a_dialog_and_a_popover_do_not_return_focus_to_each_other(cx: &mut TestAppContext) {
    for restores in [false, true] {
        for popover_first in [false, true] {
            let mut cx = cx.new_app();
            let (parts, ref mut cx) = parts(&mut cx);
            ask(&parts.first, &parts.log, cx);
            show(&parts.popover, cx);
            cx.move_focus(&parts.field);
            set(&parts.first_hidden, true, cx);
            assert!(cx.has_focus(&parts.field));
            parts.field_removed.set(true);
            set(&parts.first_hidden, false, cx);
            assert!(!cx.shows("field") && !cx.has_focus(&parts.field));
            set(&parts.field_removed, !restores, cx);
            let case = format!("restores: {restores}, popover first: {popover_first}");
            if popover_first {
                close_popover(&parts, cx);
                dismiss(&parts.first, cx);
            } else {
                dismiss(&parts.first, cx);
                assert!(!restores || cx.has_focus(&parts.field), "{case}");
                close_popover(&parts, cx);
            }
            next_frames(cx);
            assert!(cx.has_focus(&parts.page), "{case}");
        }
    }
}

#[gpui::test]
fn a_closing_menu_does_not_hand_a_popover_its_own_field(cx: &mut TestAppContext) {
    let (parts, ref mut cx) = parts(cx);
    open_menu(&parts, cx);
    set(&parts.menu_hidden, true, cx);
    cx.update(|window, cx| window.blur(cx));
    show(&parts.popover, cx);
    cx.move_focus(&parts.field);
    open_menu(&parts, cx);
    assert!(!cx.has_focus(&parts.field));
    close_menu(&parts, cx);
    assert!(cx.has_focus(&parts.field));
    close_popover(&parts, cx);
    assert!(cx.update(|window, cx| window.focused(cx).is_none()));
}
