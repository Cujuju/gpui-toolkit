//! Controls inside a part of the page that another part of the app hides.

use super::*;
use crate::{
    alert_dialog::{AlertDialog, AlertDialogOptions},
    controls::*,
    input::bind_input_keys,
    popover::{PopoverState, anchored_popover, popover_anchor},
};
use cujuju_core::{date::CalendarDate, number::NumberSpec};
use gpui::{AnyView, Entity, FocusHandle, StyleRefinement, Task};

/// More than the nested pairs that once upset the order of layers.
const PAIRS: usize = 12;

struct Page {
    hidden: bool,
    cached: bool,
    content: AnyView,
    outside: FocusHandle,
}

type Draw<S> = fn(&S, &mut Window, &mut Context<Harness<S>>) -> AnyElement;

/// Places `content` in a view of its own, which GPUI does not render while its parent is hidden.
fn page<S>(
    cx: &mut TestAppContext,
    cached: bool,
    state: S,
    content: Draw<S>,
) -> (Entity<Harness<Page>>, &mut VisualTestContext) {
    cx.update(bind_input_keys);
    let state = cx.update(|cx| Page {
        hidden: false,
        cached,
        content: AnyView::from(cx.new(|_| Harness {
            state,
            render: content,
        })),
        outside: cx.focus_handle(),
    });
    open(cx, state, |page, _, _| {
        let content = page.content.clone();
        let content = if page.cached {
            let size = StyleRefinement::default().w(px(600.)).h(px(400.));
            content.cached(size).into_any_element()
        } else {
            content.into_any_element()
        };
        div()
            .size_full()
            .child(
                div()
                    .id("outside")
                    .size(px(10.))
                    .track_focus(&page.outside)
                    .tab_stop(true),
            )
            .child(div().when(page.hidden, |part| part.hidden()).child(content))
            .into_any_element()
    })
}

/// Draws one frame. Work that GPUI left for later has not run when this returns.
fn hide(view: &Entity<Harness<Page>>, hidden: bool, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| {
        view.state.hidden = hidden;
        cx.notify();
    });
}

fn shows(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn focus_is_reachable(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        window
            .focused(cx)
            .is_none_or(|focus| focus.is_rendered(window))
    })
}

fn deletable(
    log: &Log<String>,
    _: &mut Window,
    _: &mut Context<Harness<Log<String>>>,
) -> AnyElement {
    let log = log.clone();
    editable_list_row("row", "a")
        .on_delete(move |_, _| {
            log.push("delete".into());
            Task::ready(())
        })
        .into_any_element()
}

#[gpui::test]
fn a_question_hidden_for_one_frame_deletes_nothing(cx: &mut TestAppContext) {
    for cached in [false, true] {
        // What the keys do before, or in, the frame that hides the question.
        for armed in [false, true] {
            let log = Log::<String>::default();
            let (view, cx) = page(cx, cached, log.clone(), deletable);
            click(cx, "row-delete");
            assert!(shows(cx, "alert-dialog"));
            if armed {
                press(cx, "tab");
            }
            hide(&view, true, cx);
            cx.update(|window, cx| {
                let keys: &[&str] = if armed { &["enter"] } else { &["tab", "enter"] };
                for key in keys {
                    window.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
                }
            });
            cx.run_until_parked();
            // Later keys find no question either, nor the button that asked it.
            for key in ["enter", "space", "enter"] {
                press(cx, key);
            }
            assert!(log.take().is_empty(), "cached {cached}, armed {armed}");
            assert!(!cx.update(|window, cx| crate::layer::modal_open(window, cx)));

            hide(&view, false, cx);
            cx.run_until_parked();
            // Whether or not the question is back, Enter must not confirm it.
            press(cx, "enter");
            assert!(log.take().is_empty(), "cached {cached}, armed {armed}");
            press(cx, "escape");
            assert!(!shows(cx, "alert-dialog"));
            click(cx, "row-delete");
            press(cx, "tab");
            press(cx, "enter");
            assert_eq!(log.take(), ["delete"], "cached {cached}, armed {armed}");
        }
    }
}

/// The list opened first, so the dialog in front of it would return focus to it.
#[gpui::test]
fn a_dialog_does_not_return_focus_to_a_hidden_list(cx: &mut TestAppContext) {
    for cached in [false, true] {
        let log = Log::<String>::default();
        let (view, cx) = page(cx, cached, log.clone(), |log, _, _| {
            let log = log.clone();
            let trigger = div().size(px(30.));
            let items = [EditableItem::new("a", "a")];
            editable_list_flyout("l", "Lists", trigger, true, items, |_, _| {})
                .on_activate(move |_, _, _| log.push("activate".into()))
                .on_rename(|_, _, _, _| Task::ready(false))
                .into_any_element()
        });
        click(cx, "row-rename");
        assert!(shows(cx, "row-field"));
        let dialog = cx.update(|window, cx| cx.new(|cx| AlertDialog::new(window, cx)));
        cx.update(|window, cx| {
            let options = AlertDialogOptions::new("Continue?");
            dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
        });
        hide(&view, true, cx);
        cx.run_until_parked();
        cx.update(|window, cx| dialog.update(cx, |dialog, cx| dialog.close(window, cx)));
        cx.run_until_parked();
        assert!(!shows(cx, "list-panel"));
        assert!(focus_is_reachable(cx), "cached {cached}");
        press(cx, "enter");
        assert!(log.take().is_empty(), "cached {cached}");
    }
}

fn date(log: &Log<String>) -> DatePicker {
    let log = log.clone();
    let today = CalendarDate::parse("2026-01-12").unwrap();
    let dates = [Expiration::new("2026-01-16")];
    date_picker("p", "Expiration", None, dates, today, move |date, _, _| {
        log.push(date.key.to_string());
    })
    .open(true)
}

/// Its own trigger is not clipped, so only the parent tells that it is hidden.
#[gpui::test]
fn open_panels_hide_with_a_parent_that_only_hides_them(cx: &mut TestAppContext) {
    let controls: [(&str, &str, Draw<Log<String>>); 3] = [
        ("date", "option-2026-01-16", |log, _, _| {
            date(log).into_any_element()
        }),
        ("list", "list-panel", |_, _, _| {
            let items = [EditableItem::new("a", "a")];
            let trigger = div().size(px(30.));
            editable_list_flyout("l", "Lists", trigger, true, items, |_, _| {}).into_any_element()
        }),
        ("number", "number-inc", |log, _, _| {
            let log = log.clone();
            number_picker(
                "n",
                "Count",
                5.,
                NumberSpec::default(),
                move |value, _, _| {
                    log.push(value.to_string());
                },
            )
            .collapsible()
            .open(true)
            .into_any_element()
        }),
    ];
    for (name, part, content) in controls {
        for cached in [false, true] {
            let log = Log::<String>::default();
            let (view, cx) = page(cx, cached, log.clone(), content);
            assert!(shows(cx, part), "{name}, cached {cached}");
            hide(&view, true, cx);
            cx.run_until_parked();
            assert!(!shows(cx, part), "{name}, cached {cached}");
            let outside = view.read_with(cx, |view, _| view.state.outside.clone());
            cx.update(|window, cx| window.focus(&outside, cx));
            for key in ["down", "up", "enter"] {
                press(cx, key);
            }
            assert!(log.take().is_empty(), "{name}, cached {cached}");
            assert!(cx.update(|window, _| outside.is_focused(window)));
            hide(&view, false, cx);
            cx.run_until_parked();
            assert!(shows(cx, part), "{name}, cached {cached}");
        }
    }
}

#[gpui::test]
fn many_lists_with_open_pickers_can_be_shown_at_once(cx: &mut TestAppContext) {
    let log = Log::<String>::default();
    let (view, cx) = page(cx, false, log, |log, _, _| {
        let lists = (0..PAIRS).map(|index| {
            let log = log.clone();
            let trigger = div().size(px(20.));
            let items = [EditableItem::new("a", "a")];
            editable_list_flyout(("l", index), "Lists", trigger, true, items, |_, _| {})
                .configure(move |_, row| row.trailing(date(&log)))
        });
        div().flex().children(lists).into_any_element()
    });
    for hidden in [true, false] {
        hide(&view, hidden, cx);
        cx.run_until_parked();
        assert_eq!(shows(cx, "option-2026-01-16"), !hidden);
    }
}

struct Beside {
    clipped: bool,
    now: bool,
    log: Log<String>,
}

/// The owner keeps the pop-out open. Focus left in it would take the keys from a visible picker.
#[gpui::test]
fn a_hidden_pop_out_leaves_the_keys_alone(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for clipped in [true, false] {
        let state = Beside {
            clipped,
            now: false,
            log: Log::default(),
        };
        let (view, cx) = open(cx, state, |state, window, cx| {
            let number = number_picker("n", "Count", 5., NumberSpec::default(), |_, _, _| {})
                .collapsible()
                .open(true);
            let number = if state.clipped {
                let number = |_: &mut Window, _: &mut App| number.into_any_element();
                Away::Clipped.place(state.now, number, window, cx)
            } else {
                div()
                    .when(state.now, |part| part.hidden())
                    .child(number)
                    .into_any_element()
            };
            div()
                .child(number)
                .child(date(&state.log).open(state.now))
                .into_any_element()
        });
        let log = view.read_with(cx, |view, _| view.state.log.clone());
        // An owner that opens it puts the focus in its field.
        cx.simulate_input("12");
        view.update(cx, |view, cx| {
            view.state.now = true;
            cx.notify();
        });
        cx.run_until_parked();
        frame(cx, Duration::from_secs(1));
        press(cx, "down");
        press(cx, "enter");
        assert_eq!(log.take(), ["2026-01-16"], "clipped {clipped}");
    }
}

/// A row's question is above every open panel, also above those of other stacks (#48).
#[gpui::test]
fn a_question_over_stacks_of_panels_gets_its_click(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for (stacks, depth) in [(1, 6), (3, 4), (2, 5), (5, 2)] {
        let log = Log::<String>::default();
        let panels = Vec::<Vec<Entity<PopoverState>>>::new();
        let (view, cx) = open(cx, (panels, log.clone()), |(stacks, log), _, _| {
            let stacks = stacks.iter().enumerate().map(|(index, panels)| {
                let stack = panels.iter().rev().fold(div(), |inner, panel| {
                    let presses = log.clone();
                    // Covers the buttons of a centered dialog.
                    let content = div()
                        .w(px(290.))
                        .h(px(190.))
                        .on_mouse_down(gpui::MouseButton::Left, move |_, _, _| {
                            presses.push(format!("panel of {index}"));
                        })
                        .child(inner);
                    div()
                        .child(popover_anchor(panel, div().w(px(40.)).h(px(10.))))
                        .child(anchored_popover(panel, content).veto_dismiss(|_, _, _| true))
                });
                div().absolute().left(px(350.)).top(px(195.)).child(stack)
            });
            let deletes = log.clone();
            let row = editable_list_row("r", "name").on_delete(move |_, _| {
                deletes.push("delete".into());
                Task::ready(())
            });
            div().child(row).children(stacks).into_any_element()
        });
        cx.simulate_resize(gpui::size(px(800.), px(600.)));
        for _ in 0..stacks {
            let panels: Vec<_> = (0..depth)
                .map(|_| cx.update(|window, cx| cx.new(|cx| PopoverState::new(window, cx))))
                .collect();
            view.update(cx, |view, _| view.state.0.push(panels.clone()));
            for panel in panels {
                cx.update(|window, cx| panel.update(cx, |panel, cx| panel.open(window, cx)));
                view.update(cx, |_, cx| cx.notify());
                cx.run_until_parked();
            }
        }
        click(cx, "row-delete");
        log.take();
        click(cx, "alert-dialog-confirm");
        assert_eq!(log.take(), ["delete"], "{stacks} stacks of {depth}");
        assert!(!shows(cx, "alert-dialog"), "{stacks} stacks of {depth}");
    }
}
