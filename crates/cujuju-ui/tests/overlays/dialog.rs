use crate::*;
use cujuju_ui::{
    alert_dialog::{AlertDialog, AlertDialogOptions, Confirm},
    popover::{PopoverState, anchored_popover, popover_anchor},
};
use gpui::{SharedString, Task};

type Dialog = Entity<AlertDialog>;
type Outcome = Result<(), SharedString>;

const CANCEL: &str = "alert-dialog-cancel";
const CONFIRM: &str = "alert-dialog-confirm";

/// A focused trigger and a closed dialog.
fn page(cx: &mut TestAppContext) -> (Dialog, FocusHandle, VisualTestContext) {
    let ((dialog, trigger), _, mut visual) = host(
        cx,
        |window, cx| {
            (
                cx.new(|cx| AlertDialog::new(window, cx)),
                cx.focus_handle().tab_stop(true),
            )
        },
        |(dialog, trigger), _, _| {
            div()
                .child(place(20., 20., 100., 30.).track_focus(trigger))
                .child(dialog.clone())
        },
    );
    let cx = &mut visual;
    cx.move_focus(&trigger);
    (dialog, trigger, visual)
}

fn open(dialog: &Dialog, options: AlertDialogOptions, cx: &mut VisualTestContext) {
    cx.update(|window, cx| dialog.update(cx, |dialog, cx| dialog.open(options, window, cx)));
    cx.run_until_parked_with_frame();
}

fn is_open(dialog: &Dialog, cx: &mut VisualTestContext) -> bool {
    dialog.read_with(cx, |dialog, _| dialog.is_open())
}

fn is_pending(dialog: &Dialog, cx: &mut VisualTestContext) -> bool {
    dialog.read_with(cx, |dialog, _| dialog.is_pending())
}

fn delete() -> AlertDialogOptions {
    AlertDialogOptions::new("Delete layout?")
        .description("This cannot be undone.")
        .confirm_label("Delete")
        .destructive()
}

/// Confirms with a task that ends after `milliseconds`.
fn after(milliseconds: u64, outcome: Outcome) -> impl Fn(&mut Window, &mut App) -> Confirm {
    move |_, cx| {
        let outcome = outcome.clone();
        let timer = cx
            .background_executor()
            .timer(Duration::from_millis(milliseconds));
        Confirm::Pending(cx.spawn(async move |_| {
            timer.await;
            outcome
        }))
    }
}

#[gpui::test]
fn enter_on_a_new_dialog_cancels_and_focus_returns(cx: &mut TestAppContext) {
    let log = Log::default();
    let (confirmed, closed) = (log.clone(), log.clone());
    let (dialog, trigger, ref mut cx) = page(cx);
    let options = delete()
        .on_confirm(move |_, _| {
            note(&confirmed, "confirmed");
            Confirm::Done
        })
        .on_close(move |_, _| note(&closed, "closed"));
    open(&dialog, options.clone(), cx);
    assert!(!cx.has_focus(&trigger));
    cx.press("enter");
    assert!(!is_open(&dialog, cx) && cx.has_focus(&trigger));
    assert_eq!(taken(&log), ["closed"]);

    open(&dialog, options, cx);
    cx.simulate_keystrokes("tab");
    cx.press("enter");
    assert!(!is_open(&dialog, cx) && cx.has_focus(&trigger));
    assert_eq!(taken(&log), ["confirmed", "closed"]);
}

#[gpui::test]
fn tab_stays_between_the_two_buttons(cx: &mut TestAppContext) {
    let log = Log::default();
    let confirmed = log.clone();
    let (dialog, trigger, ref mut cx) = page(cx);
    let options = delete().on_confirm(move |_, _| {
        note(&confirmed, "confirmed");
        Confirm::Done
    });
    for keys in ["tab", "shift-tab", "tab tab tab", "shift-tab tab tab"] {
        open(&dialog, options.clone(), cx);
        cx.simulate_keystrokes(keys);
        assert!(!cx.has_focus(&trigger));
        cx.press("space");
        assert_eq!(taken(&log), ["confirmed"], "{keys}");
    }
}

#[gpui::test]
fn focus_cannot_be_taken_from_an_open_dialog(cx: &mut TestAppContext) {
    let (dialog, trigger, ref mut cx) = page(cx);
    open(&dialog, delete(), cx);
    cx.move_focus(&trigger);
    assert!(!cx.has_focus(&trigger));
    cx.press("enter");
    assert!(!is_open(&dialog, cx));
}

#[gpui::test]
fn the_backdrop_blocks_the_page_and_does_not_close(cx: &mut TestAppContext) {
    let log = Log::default();
    let ((dialog, clicks), _, ref mut cx) = host(
        cx,
        |window, cx| (cx.new(|cx| AlertDialog::new(window, cx)), log.clone()),
        |(dialog, clicks), _, _| {
            let clicks = clicks.clone();
            div()
                .child(
                    place(20., 20., 100., 30.)
                        .id("behind")
                        .on_click(move |_, _, _| note(&clicks, "behind")),
                )
                .child(dialog.clone())
        },
    );
    cx.click_at(50., 30.);
    assert_eq!(taken(&clicks), ["behind"]);
    open(&dialog, delete(), cx);
    cx.click_at(50., 30.);
    assert!(is_open(&dialog, cx) && taken(&clicks).is_empty());
    cx.click_on(CANCEL);
    assert!(!is_open(&dialog, cx));
}

#[gpui::test]
fn pending_blocks_every_way_out_until_it_settles(cx: &mut TestAppContext) {
    let (dialog, trigger, ref mut cx) = page(cx);
    open(&dialog, delete().on_confirm(after(500, Ok(()))), cx);
    cx.click_on(CONFIRM);
    assert!(is_pending(&dialog, cx));
    cx.simulate_keystrokes("escape");
    cx.click_on(CANCEL);
    cx.click_on(CONFIRM);
    cx.click_at(5., 5.);
    assert!(is_open(&dialog, cx) && is_pending(&dialog, cx));
    cx.wait(499);
    assert!(is_open(&dialog, cx));
    cx.wait(1);
    assert!(!is_open(&dialog, cx) && !is_pending(&dialog, cx));
    assert!(cx.has_focus(&trigger));
}

#[gpui::test]
fn a_failed_confirmation_can_be_retried(cx: &mut TestAppContext) {
    let (dialog, _, ref mut cx) = page(cx);
    let attempts = Rc::new(RefCell::new(0));
    let count = attempts.clone();
    let (fails, succeeds) = (after(100, Err("Server is away".into())), after(100, Ok(())));
    let options = delete().on_confirm(move |window, cx| {
        *count.borrow_mut() += 1;
        if *count.borrow() == 1 {
            fails(window, cx)
        } else {
            succeeds(window, cx)
        }
    });
    open(&dialog, options, cx);
    let height = cx.bounds("alert-dialog").size.height;
    cx.click_on(CONFIRM);
    cx.wait(100);
    assert!(is_open(&dialog, cx) && !is_pending(&dialog, cx));
    // The message takes a line of its own.
    assert!(cx.bounds("alert-dialog").size.height > height);
    cx.click_on(CONFIRM);
    cx.wait(100);
    assert!(!is_open(&dialog, cx));
    assert_eq!(*attempts.borrow(), 2);
}

#[gpui::test]
fn a_result_after_closing_leaves_the_next_dialog_alone(cx: &mut TestAppContext) {
    let log = Log::default();
    let errors = log.clone();
    let (dialog, _, ref mut cx) = page(cx);
    let options = delete()
        .on_confirm(after(500, Err("late".into())))
        .on_confirm_error(move |error, _, _| note(&errors, error.to_string()));
    open(&dialog, options, cx);
    cx.click_on(CONFIRM);
    cx.update(|window, cx| dialog.update(cx, |dialog, cx| dialog.close(window, cx)));
    open(&dialog, AlertDialogOptions::new("Another"), cx);
    cx.wait(500);
    assert!(is_open(&dialog, cx) && !is_pending(&dialog, cx));
    // The host that asked still hears about the failure.
    assert_eq!(taken(&log), ["late"]);
}

#[gpui::test]
fn confirming_may_close_and_reopen_the_dialog(cx: &mut TestAppContext) {
    let (dialog, _, ref mut cx) = page(cx);
    let own = dialog.clone();
    let settle = after(100, Ok(()));
    let options = delete().on_confirm(move |window, cx| {
        own.update(cx, |dialog, cx| {
            dialog.close(window, cx);
            dialog.open(AlertDialogOptions::new("Next"), window, cx);
        });
        settle(window, cx)
    });
    open(&dialog, options, cx);
    cx.click_on(CONFIRM);
    assert!(is_open(&dialog, cx) && !is_pending(&dialog, cx));
    cx.wait(100);
    assert!(is_open(&dialog, cx));
}

#[gpui::test]
fn removing_an_open_dialog_returns_focus(cx: &mut TestAppContext) {
    let ((slot, trigger), view, ref mut cx) = host(
        cx,
        |window, cx| {
            let dialog = cx.new(|cx| AlertDialog::new(window, cx));
            (Rc::new(RefCell::new(Some(dialog))), cx.focus_handle())
        },
        |(slot, trigger), _, _| {
            div()
                .child(place(20., 20., 100., 30.).track_focus(trigger))
                .children(slot.borrow().clone())
        },
    );
    cx.move_focus(&trigger);
    let dialog = slot.borrow().clone().unwrap();
    open(&dialog, delete(), cx);
    drop(dialog);
    slot.borrow_mut().take();
    view.update(cx, |_, cx| cx.notify());
    cx.run_until_parked_with_frame();
    assert!(!cx.shows("alert-dialog"));
    assert!(cx.has_focus(&trigger));
}

#[gpui::test]
fn opens_above_a_popover_it_was_started_from(cx: &mut TestAppContext) {
    let ((state, dialog), _, ref mut cx) = host(
        cx,
        |window, cx| {
            (
                cx.new(|cx| PopoverState::new(window, cx)),
                cx.new(|cx| AlertDialog::new(window, cx)),
            )
        },
        |(state, dialog), _, _| {
            // The popover covers the middle of the window, where the dialog goes.
            let content = div().w(px(500.)).h(px(500.)).child(dialog.clone());
            div()
                .child(
                    place(150., 10., 100., 30.)
                        .child(popover_anchor(state, div().w(px(100.)).h(px(30.)))),
                )
                .child(anchored_popover(state, content))
        },
    );
    cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
    open(&dialog, delete(), cx);
    cx.click_on(CANCEL);
    assert!(!is_open(&dialog, cx));
    assert!(state.read_with(cx, |state, _| state.is_open()));
}

#[gpui::test]
fn long_text_wraps_and_stays_inside_a_small_window(cx: &mut TestAppContext) {
    let (dialog, _, ref mut cx) = page(cx);
    cx.simulate_resize(size(px(320.), px(200.)));
    let text = "A long explanation of what will be lost. ".repeat(20);
    open(&dialog, delete().description(text), cx);
    assert_eq!(corners(cx.bounds("alert-dialog")), (16., 16., 304., 184.));
}

#[gpui::test]
fn is_named_and_described_for_screen_readers(cx: &mut TestAppContext) {
    let (dialog, _, ref mut cx) = page(cx);
    open(&dialog, delete().on_confirm(after(500, Ok(()))), cx);
    let tree = cx.accessible();
    for text in [
        "AlertDialog",
        "Delete layout?",
        "This cannot be undone.",
        "Cancel",
        "\"Delete\"",
    ] {
        assert!(tree.contains(text), "{text} missing from {tree}");
    }
    let unavailable = "Unavailable while the action is running";
    assert!(!tree.contains(unavailable));
    cx.click_on(CONFIRM);
    assert!(cx.accessible().contains(unavailable));
}

#[gpui::test]
fn an_open_dialog_keeps_escape_and_all_pointer_input_from_the_page(cx: &mut TestAppContext) {
    let log = Log::default();
    let ((dialog, page, _), _, ref mut cx) = host(
        cx,
        |window, cx| {
            let dialog = cx.new(|cx| AlertDialog::new(window, cx));
            (dialog, cx.focus_handle(), log.clone())
        },
        |(dialog, page, log), _, _| {
            let seen = |name: &'static str| {
                let log = log.clone();
                move || note(&log, name)
            };
            let (key, left, right, wheel) =
                (seen("key"), seen("left"), seen("right"), seen("wheel"));
            div()
                .size_full()
                .track_focus(page)
                .on_key_down(move |_, _, _| key())
                .on_mouse_down(gpui::MouseButton::Left, move |_, _, _| left())
                .on_mouse_down(gpui::MouseButton::Right, move |_, _, _| right())
                .on_scroll(move |_, _, _| wheel())
                .child(dialog.clone())
        },
    );
    cx.move_focus(&page);
    let everything = |cx: &mut VisualTestContext| {
        cx.click_at(50., 30.);
        let right = gpui::MouseButton::Right;
        cx.simulate_mouse_down(at(50., 30.), right, Modifiers::default());
        cx.simulate_mouse_up(at(50., 30.), right, Modifiers::default());
        cx.wheel(at(50., 30.), -20.);
    };
    everything(cx);
    cx.simulate_keystrokes("escape");
    assert_eq!(taken(&log), ["left", "right", "wheel", "key"]);

    open(&dialog, delete(), cx);
    everything(cx);
    assert!(is_open(&dialog, cx));
    assert!(taken(&log).is_empty());
    cx.simulate_keystrokes("escape");
    assert!(!is_open(&dialog, cx) && cx.has_focus(&page));
    assert!(taken(&log).is_empty(), "the page must not see the Escape");
}

gpui::actions!(dialog_tests, [PageShortcut]);

/// A page that logs a bound shortcut and raw key presses and releases, with two dialogs.
#[allow(clippy::type_complexity)]
fn listening_page(
    cx: &mut TestAppContext,
) -> ((Dialog, Dialog, FocusHandle, Log), VisualTestContext) {
    cx.update(|cx| {
        cujuju_ui::hooks::track_activation_keys(cx);
        cx.bind_keys(
            ["ctrl-k", "enter", "space", "escape", "tab", "a"]
                .map(|key| gpui::KeyBinding::new(key, PageShortcut, None)),
        )
    });
    let (state, _, mut visual) = host(
        cx,
        |window, cx| {
            let dialog =
                |cx: &mut App, window: &mut Window| cx.new(|cx| AlertDialog::new(window, cx));
            let (first, second) = (dialog(cx, window), dialog(cx, window));
            (first, second, cx.focus_handle(), Log::default())
        },
        |(first, second, page, log), _, _| {
            let (action, down, up) = (log.clone(), log.clone(), log.clone());
            div()
                .size_full()
                .track_focus(page)
                .on_action(move |_: &PageShortcut, _, _| note(&action, "action"))
                .on_key_down(move |event, _, _| {
                    note(&down, format!("down {}", event.keystroke.key))
                })
                .on_key_up(move |event, _, _| note(&up, format!("up {}", event.keystroke.key)))
                .child(first.clone())
                .child(second.clone())
        },
    );
    let cx = &mut visual;
    let page = state.2.clone();
    cx.move_focus(&page);
    (state, visual)
}

#[gpui::test]
fn shortcuts_and_keys_of_the_page_stop_while_a_dialog_is_open(cx: &mut TestAppContext) {
    let ((dialog, _, page, log), ref mut cx) = listening_page(cx);
    cx.press("ctrl-k");
    assert_eq!(taken(&log), ["action", "up k"]);

    let confirmed = log.clone();
    let options = delete().on_confirm(move |_, _| {
        note(&confirmed, "confirmed");
        Confirm::Pending(Task::ready(Err("Try again".into())))
    });
    open(&dialog, options, cx);
    cx.press("ctrl-k a f5 tab");
    assert!(taken(&log).is_empty() && is_open(&dialog, cx));
    // The buttons still work although the page binds the same keys.
    cx.press("enter");
    assert_eq!(taken(&log), ["confirmed"]);
    cx.press("space");
    assert_eq!(taken(&log), ["confirmed"]);
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: gpui::Keystroke::parse("escape").unwrap(),
        is_held: false,
        prefer_character_input: false,
    });
    assert!(!is_open(&dialog, cx) && cx.has_focus(&page));
    assert!(taken(&log).is_empty());
}

#[cfg(not(target_os = "macos"))]
#[gpui::test]
fn a_dialog_leaves_window_shortcuts_to_the_system(cx: &mut TestAppContext) {
    let ((dialog, _, _, log), ref mut cx) = listening_page(cx);
    open(&dialog, delete(), cx);
    // Windows closes the window only when the app lets the key pass.
    for (key, passes) in [("alt-f4", true), ("alt-space", true), ("alt-a", false)] {
        cx.press(key);
        assert_eq!(!taken(&log).is_empty(), passes, "{key}");
    }
    assert!(is_open(&dialog, cx));
}

#[gpui::test]
fn a_second_dialog_takes_focus_and_gives_it_back(cx: &mut TestAppContext) {
    let ((first, second, page, log), ref mut cx) = listening_page(cx);
    let confirmed = log.clone();
    open(
        &first,
        delete().on_confirm(move |_, _| {
            note(&confirmed, "first");
            Confirm::Done
        }),
        cx,
    );
    cx.simulate_keystrokes("tab");
    let confirmed = log.clone();
    open(
        &second,
        AlertDialogOptions::new("Really?").on_confirm(move |_, _| {
            note(&confirmed, "second");
            Confirm::Done
        }),
        cx,
    );
    cx.press("tab enter");
    // One press closes one dialog, and focus is back on the first one's Delete button.
    assert!(is_open(&first, cx) && !is_open(&second, cx));
    assert_eq!(taken(&log), ["second"]);
    cx.press("enter");
    assert!(!is_open(&first, cx) && cx.has_focus(&page));
    assert_eq!(taken(&log), ["first", "up enter"]);
}

#[gpui::test]
fn a_slider_drag_ends_when_a_dialog_opens(cx: &mut TestAppContext) {
    let ((dialog, value), _, ref mut cx) = host(
        cx,
        |window, cx| {
            let dialog = cx.new(|cx| AlertDialog::new(window, cx));
            (dialog, Rc::new(RefCell::new(0.)))
        },
        |(dialog, value), _, _| {
            let store = value.clone();
            let shown = *value.borrow();
            let slider = cujuju_ui::slider::slider(
                "zoom",
                "Zoom",
                shown,
                0. ..=100.,
                move |to, window, _| {
                    *store.borrow_mut() = to;
                    window.refresh();
                },
            );
            div()
                .child(place(100., 20., 212., 16.).child(slider))
                .child(dialog.clone())
        },
    );
    let left = gpui::MouseButton::Left;
    let drag = |cx: &mut VisualTestContext, x: f32| {
        cx.simulate_mouse_move(at(x, 28.), Some(left), Modifiers::default());
        cx.run_until_parked_with_frame();
    };
    cx.simulate_mouse_down(at(156., 28.), left, Modifiers::default());
    drag(cx, 206.);
    assert_eq!(*value.borrow(), 50.);
    open(&dialog, delete(), cx);
    drag(cx, 256.);
    assert_eq!(*value.borrow(), 50.);
    // Closing during the same press does not bring the drag back.
    cx.simulate_keystrokes("escape");
    drag(cx, 256.);
    assert_eq!(*value.borrow(), 50.);
    cx.simulate_mouse_up(at(256., 28.), left, Modifiers::default());
    cx.simulate_mouse_down(at(256., 28.), left, Modifiers::default());
    assert_eq!(*value.borrow(), 75.);
}

#[gpui::test]
fn a_closed_dialog_forgets_its_callbacks(cx: &mut TestAppContext) {
    let (dialog, _, ref mut cx) = page(cx);
    let held = Rc::new(());
    let options = [held.clone(), held.clone()];
    open(&dialog, delete().on_close(move |_, _| _ = &options), cx);
    assert_eq!(Rc::strong_count(&held), 3);
    cx.simulate_keystrokes("escape");
    assert_eq!(Rc::strong_count(&held), 1);
}

#[gpui::test]
fn the_buttons_stay_in_view_below_a_long_description(cx: &mut TestAppContext) {
    let (dialog, _, ref mut cx) = page(cx);
    cx.simulate_resize(size(px(320.), px(200.)));
    let log = Log::default();
    let confirmed = log.clone();
    let text = "A long explanation of what will be lost. ".repeat(20);
    let options = delete().description(text).on_confirm(move |_, _| {
        note(&confirmed, "confirmed");
        Confirm::Done
    });
    open(&dialog, options, cx);
    let panel = cx.bounds("alert-dialog");
    for button in [CANCEL, CONFIRM] {
        let bounds = cx.bounds(button);
        assert!(panel.contains(&bounds.origin) && panel.contains(&bounds.bottom_right()));
    }
    cx.press("tab enter");
    assert_eq!(taken(&log), ["confirmed"]);
}

#[gpui::test]
fn styled_dialog_respects_the_host_width_limit_and_button_sizes(cx: &mut TestAppContext) {
    use cujuju_ui::alert_dialog::AlertDialogStyle;
    let (dialog, _, ref mut cx) = page(cx);
    open(
        &dialog,
        delete().with_style(AlertDialogStyle {
            panel: gpui::StyleRefinement::default().max_w(px(240.)),
            confirm: gpui::StyleRefinement::default().h(px(38.)),
            ..Default::default()
        }),
        cx,
    );
    assert_eq!(cx.bounds("alert-dialog").size.width, px(240.));
    assert_eq!(cx.bounds(CONFIRM).size.height, px(38.));
}

#[gpui::test]
fn backdrop_dismissal_is_optional_and_respects_pending(cx: &mut TestAppContext) {
    let (dialog, trigger, ref mut cx) = page(cx);
    let options = delete().dismiss_on_backdrop(true);
    open(&dialog, options.clone(), cx);
    cx.click_on("alert-dialog-title");
    assert!(is_open(&dialog, cx));
    cx.click_at(10., 10.);
    assert!(!is_open(&dialog, cx));
    assert!(cx.has_focus(&trigger));
    open(&dialog, options.on_confirm(after(100, Ok(()))), cx);
    cx.click_on(CONFIRM);
    assert!(is_pending(&dialog, cx));
    cx.click_at(10., 10.);
    assert!(is_pending(&dialog, cx));
    cx.wait(100);
    assert!(!is_open(&dialog, cx));
}
