use super::*;
use crate::{
    controls::*,
    dock::{Dock, DockLook, DockPanel},
};
use cujuju_core::{chips::ChipOption, date::CalendarDate, number::NumberSpec};
use cujuju_workspace::dock::{DockOptions, Orientation, PanelSpec};
use gpui::{Entity, SharedString, point};

struct Select {
    value: Option<SharedString>,
    options: Vec<(&'static str, &'static str, bool)>,
    disabled: bool,
    log: Log<String>,
}

fn select<'a>(
    cx: &'a mut TestAppContext,
    value: &'static str,
) -> (Entity<Harness<Select>>, &'a mut VisualTestContext) {
    let options = vec![
        ("day", "Day", false),
        ("gtc", "Good till cancelled", false),
        ("gtd", "Good till date", true),
        ("ioc", "Immediate or cancel", false),
    ];
    let state = Select {
        value: Some(value.into()),
        options,
        disabled: false,
        log: Log::default(),
    };
    open(cx, state, |state, _, cx| {
        let options = state
            .options
            .iter()
            .map(|(value, label, disabled)| SelectOption::new(*value, *label).disabled(*disabled));
        let view = cx.entity();
        div()
            .child(
                select_flyout("tif", "Time in force", state.value.clone(), options, {
                    move |value, _, cx| {
                        view.update(cx, |view, cx| {
                            view.state.log.push(value.to_string());
                            view.state.value = Some(value.clone());
                            cx.notify();
                        });
                    }
                })
                .disabled(state.disabled),
            )
            .child(seg_button("after", "After"))
            .into_any_element()
    })
}

fn is_open(cx: &mut VisualTestContext, option: &'static str) -> bool {
    cx.debug_bounds(option).is_some()
}

fn picked(view: &Entity<Harness<Select>>, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |view, _| view.state.log.take())
}

#[gpui::test]
fn select_moves_past_disabled_options_and_returns_focus(cx: &mut TestAppContext) {
    let (view, cx) = select(cx, "gtc");
    focus_next(cx);
    let trigger = cx.update(|window, cx| window.focused(cx));
    assert!(trigger.is_some());
    press(cx, "down");
    assert!(is_open(cx, "option-day"));
    // From the selection, Down skips the disabled option, and then wraps.
    press(cx, "down");
    press(cx, "enter");
    assert_eq!(picked(&view, cx), ["ioc"]);
    assert!(
        !is_open(cx, "option-day"),
        "Enter closes and does not reopen"
    );
    assert_eq!(cx.update(|window, cx| window.focused(cx)), trigger);
    press(cx, "space");
    press(cx, "down");
    press(cx, "space");
    assert_eq!(picked(&view, cx), ["day"]);
    press(cx, "up");
    press(cx, "end");
    press(cx, "enter");
    assert_eq!(picked(&view, cx), ["ioc"]);
    press(cx, "enter");
    press(cx, "home");
    press(cx, "escape");
    assert!(!is_open(cx, "option-day"));
    assert!(picked(&view, cx).is_empty());
    assert_eq!(cx.update(|window, cx| window.focused(cx)), trigger);
}

#[gpui::test]
fn select_typeahead_builds_a_prefix_then_starts_over(cx: &mut TestAppContext) {
    let (view, cx) = select(cx, "day");
    focus_next(cx);
    press(cx, "enter");
    cx.simulate_input("GOOD");
    press(cx, "enter");
    assert_eq!(picked(&view, cx), ["gtc"]);
    press(cx, "enter");
    cx.simulate_input("g");
    cx.executor().advance_clock(Duration::from_millis(600));
    cx.simulate_input("i");
    press(cx, "enter");
    assert_eq!(picked(&view, cx), ["ioc"]);
}

#[gpui::test]
fn select_works_with_the_pointer(cx: &mut TestAppContext) {
    let (view, cx) = select(cx, "day");
    let trigger = cx.update(|window, _| window.viewport_size());
    assert!(trigger.width > px(0.));
    let at = gpui::point(px(60.), px(54.));
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
    assert!(is_open(cx, "option-day"));
    click(cx, "option-gtd");
    assert!(picked(&view, cx).is_empty(), "disabled options do nothing");
    assert!(is_open(cx, "option-day"));
    // Hover moves the active row, so Enter takes it.
    let row = center(cx, "option-ioc");
    cx.simulate_mouse_move(row, None, Modifiers::none());
    press(cx, "enter");
    assert_eq!(picked(&view, cx), ["ioc"]);
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
    click(cx, "option-gtc");
    assert_eq!(picked(&view, cx), ["gtc"]);
    assert!(!is_open(cx, "option-day"));
    // A second click on the trigger closes, and so does one outside.
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
    assert!(!is_open(cx, "option-day"));
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
    cx.simulate_click(gpui::point(px(700.), px(500.)), Modifiers::none());
    cx.run_until_parked();
    assert!(!is_open(cx, "option-day"));
}

#[gpui::test]
fn select_adapts_to_changes_while_open(cx: &mut TestAppContext) {
    let (view, cx) = select(cx, "ioc");
    focus_next(cx);
    press(cx, "enter");
    view.update(cx, |view, cx| {
        view.state.options.truncate(2);
        view.state.options[0].2 = true;
        cx.notify();
    });
    cx.run_until_parked();
    press(cx, "enter");
    assert_eq!(picked(&view, cx), ["gtc"]);
    // Leaving with Tab closes it.
    press(cx, "enter");
    assert!(is_open(cx, "option-gtc"));
    focus_next(cx);
    assert!(!is_open(cx, "option-gtc"));
    cx.update(|window, cx| window.focus_prev(cx));
    press(cx, "enter");
    view.update(cx, |view, cx| {
        view.state.disabled = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(!is_open(cx, "option-gtc"));
    // With nothing to choose it does not open.
    view.update(cx, |view, cx| {
        view.state.disabled = false;
        view.state
            .options
            .iter_mut()
            .for_each(|option| option.2 = true);
        cx.notify();
    });
    cx.run_until_parked();
    press(cx, "enter");
    assert!(!is_open(cx, "option-gtc"));
}

struct Dates {
    value: Option<SharedString>,
    items: Vec<Expiration>,
    disabled: bool,
    open: Option<bool>,
    log: Log<String>,
}

fn dates<'a>(
    cx: &'a mut TestAppContext,
    value: Option<&'static str>,
    open_state: Option<bool>,
) -> (Entity<Harness<Dates>>, &'a mut VisualTestContext) {
    let items = vec![
        Expiration::new("2026-01-16").note("Weekly"),
        Expiration::new("2026-01-23").state(ExpirationState::Disabled),
        Expiration::new("2026-01-16")
            .key("adjusted")
            .state(ExpirationState::Adjusted),
        Expiration::new("2026-02-20"),
    ];
    let state = Dates {
        value: value.map(Into::into),
        items,
        disabled: false,
        open: open_state,
        log: Log::default(),
    };
    open(cx, state, |state, _, cx| {
        let today = CalendarDate::parse("2026-01-12").unwrap();
        let (view, log) = (cx.entity(), state.log.clone());
        let picker = date_picker(
            "expiry",
            "Expiration",
            state.value.clone(),
            state.items.clone(),
            today,
            move |item, _, cx| {
                view.update(cx, |view, cx| {
                    view.state.log.push(item.key.to_string());
                    view.state.value = Some(item.key.clone());
                    cx.notify();
                });
            },
        )
        .disabled(state.disabled)
        .on_open_change(move |open, _, _| log.push(format!("open {open}")));
        match state.open {
            Some(open) => picker.open(open),
            None => picker,
        }
        .into_any_element()
    })
}

fn events(view: &Entity<Harness<Dates>>, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |view, _| view.state.log.take())
}

#[gpui::test]
fn date_picker_starts_without_a_cursor_and_keeps_owner_order(cx: &mut TestAppContext) {
    let (view, cx) = dates(cx, None, None);
    focus_next(cx);
    press(cx, "enter");
    // Enter with no active row is owned but picks nothing.
    press(cx, "enter");
    assert_eq!(events(&view, cx), ["open true"]);
    press(cx, "down");
    press(cx, "down");
    press(cx, "enter");
    assert_eq!(events(&view, cx), ["adjusted", "open false"]);
    press(cx, "space");
    press(cx, "down");
    press(cx, "down");
    press(cx, "space");
    assert_eq!(events(&view, cx), ["open true", "2026-01-16", "open false"]);
}

#[gpui::test]
fn date_picker_refuses_a_disabled_selection_and_closes_when_disabled(cx: &mut TestAppContext) {
    let (view, cx) = dates(cx, Some("2026-01-23"), None);
    focus_next(cx);
    press(cx, "down");
    press(cx, "enter");
    assert!(is_open(cx, "option-adjusted"));
    assert_eq!(events(&view, cx), ["open true"]);
    // The cursor follows its entry when the ladder changes.
    press(cx, "end");
    view.update(cx, |view, cx| {
        view.state.items.insert(0, Expiration::new("2026-01-14"));
        cx.notify();
    });
    cx.run_until_parked();
    view.update(cx, |view, cx| {
        view.state.disabled = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(!is_open(cx, "option-adjusted"));
    assert_eq!(events(&view, cx), ["open false"]);
}

#[gpui::test]
fn date_picker_can_be_opened_by_its_owner(cx: &mut TestAppContext) {
    let (view, cx) = dates(cx, None, Some(true));
    assert!(is_open(cx, "option-adjusted"));
    assert!(
        events(&view, cx).is_empty(),
        "the owner's own change is not reported"
    );
    // A request is only a request.
    click(cx, "option-2026-02-20");
    assert_eq!(events(&view, cx), ["2026-02-20", "open false"]);
    assert!(is_open(cx, "option-adjusted"));
    view.update(cx, |view, cx| {
        view.state.open = Some(false);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(!is_open(cx, "option-adjusted"));
}

#[gpui::test]
fn a_disabled_picker_stays_closed_and_asks_once(cx: &mut TestAppContext) {
    let (view, cx) = dates(cx, None, Some(true));
    view.update(cx, |view, cx| {
        view.state.disabled = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(!is_open(cx, "option-adjusted"));
    assert_eq!(events(&view, cx), ["open false"]);
}

#[gpui::test]
fn the_cursor_finds_a_selection_that_arrives_late(cx: &mut TestAppContext) {
    let (view, cx) = dates(cx, Some("late"), None);
    focus_next(cx);
    press(cx, "down");
    view.update(cx, |view, cx| {
        let late = Expiration::new("2026-03-20").key("late");
        view.state.items.insert(0, late);
        cx.notify();
    });
    cx.run_until_parked();
    press(cx, "enter");
    assert_eq!(events(&view, cx), ["open true", "late", "open false"]);
}

#[gpui::test]
fn the_active_option_is_announced(cx: &mut TestAppContext) {
    let (_, cx) = select(cx, "day");
    cx.simulate_accessibility_activation();
    focus_next(cx);
    press(cx, "down");
    press(cx, "down");
    let tree = a11y_tree(cx);
    assert!(
        !tree.contains("\"active_descendant_focus\": null"),
        "{tree}"
    );
    press(cx, "escape");
    let tree = a11y_tree(cx);
    assert!(tree.contains("\"active_descendant_focus\": null"));
}

#[gpui::test]
fn custom_rows_keep_their_own_input(cx: &mut TestAppContext) {
    cx.update(crate::input::bind_input_keys);
    let (view, cx) = open(cx, Log::<String>::default(), |log, window, cx| {
        let (picked, keys) = (log.clone(), log.clone());
        let input = window.use_keyed_state("field", cx, |_, cx| {
            crate::input::TextInput::new("Note", cx)
        });
        date_picker(
            "picker",
            "Date",
            Some("2026-02-20".into()),
            [Expiration::new("2026-02-20")],
            CalendarDate::parse("2026-01-01").unwrap(),
            move |item, _, _| picked.push(item.key.to_string()),
        )
        .render_row(move |_, _, _| {
            let keys = keys.clone();
            div()
                .flex()
                .child(
                    div()
                        .debug_selector(|| "input".into())
                        .w(px(120.))
                        .child(input.clone()),
                )
                .child(
                    div()
                        .id("button")
                        .debug_selector(|| "button".into())
                        .size(px(20.))
                        .focusable()
                        .tab_stop(true)
                        .on_key_down(move |event, _, cx| {
                            keys.push(event.keystroke.key.clone());
                            cx.stop_propagation();
                        }),
                )
                .into_any_element()
        })
        .into_any_element()
    });
    let log = view.read_with(cx, |view, _| view.state.clone());
    focus_next(cx);
    press(cx, "down");
    for selector in ["input", "button"] {
        let at = center(cx, selector);
        cx.simulate_mouse_down(at, LEFT, Modifiers::none());
        cx.simulate_mouse_up(point(px(700.), px(600.)), LEFT, Modifiers::none());
        cx.run_until_parked();
        log.take();
        press(cx, "a");
        press(cx, "space");
        assert!(is_open(cx, "option-2026-02-20"));
        let expected: &[&str] = if selector == "button" {
            &["a", "space"]
        } else {
            &[]
        };
        assert_eq!(log.take(), expected);
    }
}

#[gpui::test]
fn a_long_list_scrolls_to_the_cursor_and_typeahead_has_a_time_limit(cx: &mut TestAppContext) {
    let (view, cx) = select(cx, "day");
    view.update(cx, |view, cx| {
        let options = &mut view.state.options;
        options.push(("blue", "Blue", false));
        options.push(("black", "Black", false));
        for row in 0..50 {
            let name: &'static str = Box::leak(format!("row{row}").into_boxed_str());
            options.push((name, name, false));
        }
        cx.notify();
    });
    cx.run_until_parked();
    focus_next(cx);
    press(cx, "down");
    press(cx, "end");
    let last = center(cx, "option-row49").y;
    assert!(last < cx.update(|window, _| window.viewport_size().height));
    press(cx, "enter");
    assert_eq!(picked(&view, cx), ["row49"]);
    for (pause, then, expected) in [(499, "a", "black"), (500, "d", "day")] {
        press(cx, "down");
        cx.simulate_input("bl");
        cx.executor().advance_clock(Duration::from_millis(pause));
        cx.simulate_input(then);
        press(cx, "enter");
        assert_eq!(picked(&view, cx), [expected]);
    }
}

#[gpui::test]
fn the_trigger_shows_the_icon_or_the_placeholder(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, None::<SharedString>, |value, _, _| {
        let options = [
            SelectOption::new("a", "Alpha")
                .icon(|| div().size(px(10.)).debug_selector(|| "icon".into())),
            SelectOption::new("b", "")
                .icon(|| div().size(px(10.)).debug_selector(|| "icon".into())),
        ];
        select_flyout("s", "Choice", value.clone(), options, |_, _, _| {})
            .placeholder("Pick one")
            .into_any_element()
    });
    let show = |cx: &mut VisualTestContext, value: &'static str| {
        view.update(cx, |view, cx| {
            view.state = Some(value.into());
            cx.notify();
        });
        cx.run_until_parked();
        let tree = a11y_tree(cx);
        (is_open(cx, "icon"), tree.contains("Pick one"))
    };
    assert_eq!(show(cx, "a"), (true, false));
    assert_eq!(show(cx, "b"), (false, true));
    assert_eq!(show(cx, "missing"), (false, true));
}

#[gpui::test]
fn a_picker_that_was_always_disabled_asks_its_owner_once(cx: &mut TestAppContext) {
    let (view, cx) = dates(cx, None, None);
    let set = |cx: &mut VisualTestContext, disabled, open| {
        view.update(cx, |view, cx| {
            (view.state.disabled, view.state.open) = (disabled, Some(open));
            cx.notify();
        });
        cx.run_until_parked();
    };
    set(cx, true, false);
    assert!(events(&view, cx).is_empty());
    for _ in 0..2 {
        set(cx, true, true);
        set(cx, true, true);
        assert_eq!(events(&view, cx), ["open false"]);
        assert!(!is_open(cx, "option-adjusted"));
        set(cx, true, false);
    }
    set(cx, false, true);
    assert!(is_open(cx, "option-adjusted") && events(&view, cx).is_empty());
}

struct Pair {
    open: [bool; 2],
    shown: bool,
    log: Log<String>,
}

fn pair(cx: &mut TestAppContext) -> (Entity<Harness<Pair>>, &mut VisualTestContext) {
    let state = Pair {
        open: [false; 2],
        shown: true,
        log: Log::default(),
    };
    open(cx, state, |state, _, cx| {
        let view = cx.entity();
        let pickers = [0, 1].map(|index| {
            let (picks, changes, view) = (state.log.clone(), state.log.clone(), view.clone());
            let today = CalendarDate::parse("2026-01-12").unwrap();
            let items = [Expiration::new("2026-01-16"), Expiration::new("2026-02-20")];
            date_picker(("p", index), "Expiration", None, items, today, {
                move |item, _, _| picks.push(format!("{index} {}", item.key))
            })
            .open(state.open[index])
            .on_open_change(move |open, _, cx| {
                changes.push(format!("{index} open {open}"));
                view.update(cx, |view, cx| {
                    view.state.open[index] = open;
                    cx.notify();
                });
            })
        });
        div()
            .children(state.shown.then_some(pickers).into_iter().flatten())
            .into_any_element()
    })
}

fn set_pair(
    view: &Entity<Harness<Pair>>,
    cx: &mut VisualTestContext,
    change: impl FnOnce(&mut Pair),
) -> Vec<String> {
    view.update(cx, |view, cx| {
        change(&mut view.state);
        cx.notify();
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| view.state.log.take())
}

#[gpui::test]
fn the_topmost_picker_takes_keys_while_nothing_has_focus(cx: &mut TestAppContext) {
    let (view, cx) = pair(cx);
    set_pair(&view, cx, |pair| pair.open[0] = true);
    set_pair(&view, cx, |pair| pair.open[1] = true);
    press(cx, "down");
    press(cx, "enter");
    // One key reaches one picker. The other closes as the first takes focus.
    let events = set_pair(&view, cx, |_| {});
    assert_eq!(events, ["1 2026-01-16", "1 open false", "0 open false"]);
}

#[gpui::test]
fn a_covered_picker_does_not_commit(cx: &mut TestAppContext) {
    let (view, cx) = pair(cx);
    focus_next(cx);
    press(cx, "enter");
    press(cx, "down");
    let events = set_pair(&view, cx, |pair| pair.open[1] = true);
    assert_eq!(events, ["0 open true"]);
    press(cx, "down");
    press(cx, "enter");
    let events = set_pair(&view, cx, |_| {});
    assert_eq!(events, ["0 open false"], "its trigger is still a button");
}

#[gpui::test]
fn a_removed_open_picker_is_silent(cx: &mut TestAppContext) {
    let (view, cx) = pair(cx);
    set_pair(&view, cx, |pair| pair.open[0] = true);
    set_pair(&view, cx, |pair| pair.shown = false);
    set_pair(&view, cx, |_| {});
    for key in ["down", "enter", "escape", "escape"] {
        press(cx, key);
    }
    assert!(set_pair(&view, cx, |_| {}).is_empty());
}

#[gpui::test]
fn focus_going_elsewhere_closes_a_list_its_owner_opened(cx: &mut TestAppContext) {
    let (view, cx) = pair(cx);
    set_pair(&view, cx, |pair| pair.open[1] = true);
    press(cx, "down");
    focus_next(cx);
    let events = set_pair(&view, cx, |_| {});
    press(cx, "enter");
    let next = set_pair(&view, cx, |_| {});
    assert!(next.contains(&"0 open true".to_owned()));
    assert_eq!(events, ["1 open false"]);
}

fn letters(log: &Log<String>) -> SelectFlyout {
    let log = log.clone();
    let options = ["a", "b"].map(|value| SelectOption::new(value, value));
    select_flyout("letters", "Letters", None, options, move |value, _, _| {
        log.push(value.to_string());
    })
}

#[gpui::test]
fn a_dialog_keeps_its_keys_from_a_picker_without_focus(cx: &mut TestAppContext) {
    use crate::alert_dialog::{AlertDialog, AlertDialogOptions};
    let window = cx.add_window(|window, cx| Harness {
        state: (
            cx.new(|cx| AlertDialog::new(window, cx)),
            Log::<String>::default(),
        ),
        render: |(dialog, log), _, _| {
            let (picks, changes) = (log.clone(), log.clone());
            let today = CalendarDate::parse("2026-01-12").unwrap();
            let items = [Expiration::new("2026-01-16"), Expiration::new("2026-02-20")];
            let picker = date_picker("p", "Expiration", None, items, today, move |item, _, _| {
                picks.push(item.key.to_string());
            });
            let picker = picker
                .open(true)
                .on_open_change(move |open, _, _| changes.push(format!("open {open}")));
            div().child(picker).child(dialog.clone()).into_any_element()
        },
    });
    let (dialog, log) = window.read_with(cx, |view, _| view.state.clone()).unwrap();
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    cx.run_until_parked();
    dialog.update_in(cx, |dialog, window, cx| {
        dialog.open(AlertDialogOptions::new("Sure?"), window, cx);
        window.blur(cx);
    });
    for key in ["down", "enter", "space"] {
        press(cx, key);
        cx.update(|window, cx| window.blur(cx));
    }
    assert!(log.take().is_empty());
    dialog.update_in(cx, |dialog, window, cx| dialog.close(window, cx));
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();
    press(cx, "down");
    press(cx, "enter");
    assert_eq!(log.take(), ["2026-01-16", "open false"]);
}

#[gpui::test]
fn a_list_closes_with_the_panel_around_it(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, (true, Log::<String>::default()), |state, _, _| {
        let log = state.1.clone();
        chip_flyout("tags", "Tags", Default::default(), [], |_, _, _| {})
            .open(state.0)
            .top_slot(move |_, _| {
                let picker = div()
                    .debug_selector(|| "letters".into())
                    .child(letters(&log));
                picker.into_any_element()
            })
            .into_any_element()
    });
    let set = |open: bool, cx: &mut VisualTestContext| {
        view.update(cx, |view, cx| {
            view.state.0 = open;
            cx.notify();
        });
        cx.run_until_parked();
    };
    click(cx, "letters");
    assert!(cx.debug_bounds("option-a").is_some());
    set(false, cx);
    assert!(cx.debug_bounds("option-a").is_none());
    set(true, cx);
    assert!(cx.debug_bounds("chip-panel").is_some());
    assert!(cx.debug_bounds("option-a").is_none(), "it starts closed");
}

type Docked = fn(Log<String>) -> AnyElement;

/// Each control that opens a panel, with a part of that panel to press.
const DOCKED: [(&str, Docked); 5] = [
    ("option-b", |log| letters(&log).into_any_element()),
    ("option-2026-02-20", |log| {
        let items = ["2026-01-16", "2026-02-20"].map(Expiration::new);
        let today = CalendarDate::parse("2026-01-12").unwrap();
        date_picker("p", "Expiration", None, items, today, move |item, _, _| {
            log.push(item.key.to_string());
        })
        .into_any_element()
    }),
    ("chip-panel", |_| {
        chip_flyout("tags", "Tags", Default::default(), [], |_, _, _| {}).into_any_element()
    }),
    ("number-inc", |log| {
        let spec = NumberSpec::default();
        number_picker("n", "Count", 5., spec, move |value, _, _| {
            log.push(value.to_string());
        })
        .value_width(260.)
        .collapsible()
        .into_any_element()
    }),
    ("list-panel", |_| {
        editable_list_flyout("list", "Lists", "Lists", true, [], |_, _| {}).into_any_element()
    }),
];

struct Body {
    control: Docked,
    log: Log<String>,
}

impl Render for Body {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let control = (self.control)(self.log.clone());
        let control = div().debug_selector(|| "control".into()).child(control);
        div().flex().items_start().child(control)
    }
}

#[gpui::test]
fn a_press_in_a_controls_panel_keeps_the_docked_panel_around_it(cx: &mut TestAppContext) {
    cx.update(crate::input::bind_input_keys);
    for (part, control) in DOCKED {
        let log = Log::default();
        let changes = log.clone();
        let window = cx.add_window(|window, cx| {
            let options = DockOptions {
                auto_hide: true,
                orientation: Orientation::Horizontal,
                ..DockOptions::default()
            };
            let dock = cx.new(|cx| Dock::new(options, DockLook::default(), window, cx));
            let body = cx.new(|_| Body {
                control,
                log: changes,
            });
            let panel = DockPanel::new(PanelSpec::new("a"), "a", body);
            dock.update(cx, |dock, cx| dock.add_panel(panel, cx))
                .unwrap();
            Harness {
                state: dock,
                render: |dock, _, _| div().size_full().child(dock.clone()).into_any_element(),
            }
        });
        let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        click(cx, "activator-a");
        if cx.debug_bounds(part).is_none() {
            click(cx, "control");
        }
        let bounds = cx.debug_bounds(part).unwrap_or_else(|| panic!("{part}"));
        let inside = bounds.bottom_right() - point(px(4.), px(4.));
        let docked = cx.debug_bounds("flyout-a").unwrap();
        assert!(
            !docked.contains(&inside),
            "{part} is outside the dock panel"
        );
        cx.simulate_click(inside, Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds("flyout-a").is_some(), "{part}");
        let changed = match part {
            "option-b" => vec!["b"],
            "option-2026-02-20" => vec!["2026-02-20"],
            "number-inc" => vec!["6"],
            _ => vec![],
        };
        assert_eq!(log.take(), changed);
        if part == "option-b" {
            click(cx, "control");
            press(cx, "escape");
            assert!(cx.debug_bounds(part).is_none());
            assert!(cx.debug_bounds("flyout-a").is_some());
        }
    }
}

#[gpui::test]
fn a_list_its_owner_opened_returns_the_keyboard_to_its_trigger(cx: &mut TestAppContext) {
    for (keys, expected) in [
        (vec!["escape"], vec!["1 open false"]),
        (vec!["down", "enter"], vec!["1 2026-01-16", "1 open false"]),
    ] {
        let (view, cx) = pair(cx);
        set_pair(&view, cx, |pair| pair.open[1] = true);
        for key in keys {
            press(cx, key);
        }
        assert_eq!(set_pair(&view, cx, |_| {}), expected);
        press(cx, "enter");
        assert_eq!(set_pair(&view, cx, |_| {}), ["1 open true"]);
    }
}

#[gpui::test]
fn a_reopened_list_without_a_selection_starts_at_the_top(cx: &mut TestAppContext) {
    let (view, cx) = dates(cx, None, None);
    view.update(cx, |view, cx| {
        let item = |index| Expiration::new("2026-01-16").key(format!("date{index}"));
        view.state.items = (0..80).map(item).collect();
        cx.notify();
    });
    cx.run_until_parked();
    focus_next(cx);
    press(cx, "down");
    let first = center(cx, "option-date0");
    press(cx, "end");
    assert!(center(cx, "option-date0").y < px(0.));
    press(cx, "escape");
    press(cx, "down");
    assert_eq!(center(cx, "option-date0"), first);
}

#[gpui::test]
fn a_pointer_choice_returns_the_keyboard_to_an_owners_list(cx: &mut TestAppContext) {
    let outside = point(px(900.), px(700.));
    for commits in [true, false] {
        let (view, cx) = pair(cx);
        set_pair(&view, cx, |pair| pair.open[1] = true);
        let at = center(cx, "option-2026-01-16");
        cx.simulate_mouse_down(at, LEFT, Modifiers::none());
        let up = if commits { at } else { outside };
        cx.simulate_mouse_up(up, LEFT, Modifiers::none());
        cx.run_until_parked();
        if !commits {
            press(cx, "escape");
        }
        let events = set_pair(&view, cx, |_| {});
        assert_eq!(events.last().unwrap(), "1 open false");
        assert_eq!(events.len(), if commits { 2 } else { 1 });
        press(cx, "enter");
        assert_eq!(set_pair(&view, cx, |_| {}), ["1 open true"]);
    }
}

/// Each control that opens a panel, in a section its owner closes.
#[gpui::test]
fn a_panel_closes_when_its_control_goes_out_of_sight(cx: &mut TestAppContext) {
    struct Section {
        open: Option<bool>,
        panel: bool,
        /// Whether the owner closes the panel when asked.
        agrees: bool,
        which: usize,
        log: Log<String>,
    }
    for (which, part) in ["option-2026-01-16", "chip-panel", "list-panel"]
        .into_iter()
        .enumerate()
    {
        for agrees in [true, false] {
            let state = Section {
                open: None,
                panel: true,
                agrees,
                which,
                log: Log::default(),
            };
            let (view, cx) = open(cx, state, |state, _, cx| {
                let view = cx.entity();
                let close = move |cx: &mut App| {
                    view.update(cx, |view, cx| {
                        view.state.log.push("close".into());
                        view.state.panel &= !view.state.agrees;
                        cx.notify();
                    });
                };
                let (panel, which, log) = (state.panel, state.which, state.log.clone());
                let content = move |_: &mut Window, _: &mut App| match which {
                    0 => {
                        let items = ["2026-01-16", "2026-02-20"].map(Expiration::new);
                        let today = CalendarDate::parse("2026-01-12").unwrap();
                        date_picker("p", "Expiration", None, items, today, move |item, _, _| {
                            log.push(item.key.to_string());
                        })
                        .open(panel)
                        .on_open_change(move |_, _, cx| close(cx))
                        .into_any_element()
                    }
                    1 => chip_flyout("p", "Tags", Default::default(), [], |_, _, _| {})
                        .open(panel)
                        .on_open_change(move |_, _, cx| close(cx))
                        .into_any_element(),
                    _ => editable_list_flyout("p", "Lists", "Lists", panel, [], move |_, cx| {
                        close(cx);
                    })
                    .into_any_element(),
                };
                collapsible("s", "Filters", content)
                    .force_open(state.open)
                    .into_any_element()
            });
            let set = |open, cx: &mut VisualTestContext| {
                view.update(cx, |view, cx| {
                    view.state.open = Some(open);
                    cx.notify();
                });
                cx.run_until_parked();
            };
            let log = view.read_with(cx, |view, _| view.state.log.clone());
            assert!(cx.debug_bounds(part).is_some(), "{part}");
            set(false, cx);
            assert!(cx.debug_bounds(part).is_none(), "{part}");
            cx.update(|window, cx| window.blur(cx));
            press(cx, "down");
            press(cx, "enter");
            assert_eq!(log.take(), ["close"], "{part}, agrees {agrees}");
            set(true, cx);
            assert_eq!(cx.debug_bounds(part).is_some(), !agrees, "{part}");
        }
    }
}

struct Owned {
    open: bool,
    disabled: bool,
    away: bool,
    way: Away,
    log: Log<String>,
}

/// A date picker whose owner keeps it open, whatever it asks.
fn owned(
    cx: &mut TestAppContext,
    way: Away,
    away: bool,
) -> (Entity<Harness<Owned>>, &mut VisualTestContext) {
    let state = Owned {
        open: true,
        disabled: false,
        away,
        way,
        log: Log::default(),
    };
    open(cx, state, |state, window, cx| {
        let (picks, changes) = (state.log.clone(), state.log.clone());
        let items = ["2026-01-16", "2026-02-20"].map(Expiration::new);
        let today = CalendarDate::parse("2026-01-12").unwrap();
        let picker = date_picker("p", "Expiration", None, items, today, move |item, _, _| {
            picks.push(item.key.to_string());
        })
        .disabled(state.disabled)
        .open(state.open)
        .on_open_change(move |open, _, _| changes.push(format!("open {open}")));
        (state.way).place(state.away, |_, _| picker.into_any_element(), window, cx)
    })
}

fn set_owned(
    view: &Entity<Harness<Owned>>,
    cx: &mut VisualTestContext,
    change: impl FnOnce(&mut Owned),
) -> Vec<String> {
    view.update(cx, |view, cx| {
        change(&mut view.state);
        cx.notify();
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| view.state.log.take())
}

#[gpui::test]
fn a_picker_out_of_view_takes_no_keys(cx: &mut TestAppContext) {
    for way in Away::ALL {
        for starts_away in [true, false] {
            let (view, cx) = owned(cx, way, starts_away);
            set_owned(&view, cx, |state| state.away = true);
            cx.update(|window, cx| window.blur(cx));
            press(cx, "down");
            press(cx, "enter");
            let log = set_owned(&view, cx, |_| {});
            assert!(
                log.is_empty(),
                "{way:?}, starts away {starts_away}: {log:?}"
            );
        }
    }
}

#[gpui::test]
fn an_owner_hears_once_that_a_hidden_list_must_close(cx: &mut TestAppContext) {
    type Change = fn(&mut Owned);
    let cases: [(Change, &[&str]); 3] = [
        (|state| state.away = true, &["open false"]),
        (
            |state| (state.away, state.disabled) = (true, true),
            &["open false"],
        ),
        // It closes the list itself, so there is nothing to ask.
        (|state| (state.away, state.open) = (true, false), &[]),
    ];
    for way in Away::ALL {
        for (index, (change, expected)) in cases.into_iter().enumerate() {
            let (view, cx) = owned(cx, way, false);
            let mut log = set_owned(&view, cx, change);
            log.extend(set_owned(&view, cx, |_| {}));
            assert_eq!(log, expected, "{way:?}, case {index}");
        }
    }
}

#[gpui::test]
fn an_owner_that_closes_a_hidden_chip_panel_is_not_asked_to(cx: &mut TestAppContext) {
    for way in Away::ALL {
        let state = (way, false, Log::<String>::default());
        let (view, cx) = open(cx, state, |(way, away, log), window, cx| {
            let log = log.clone();
            let panel = chip_flyout("t", "Tags", Default::default(), [], |_, _, _| {})
                .open(!away)
                .on_open_change(move |open, _, _| log.push(format!("open {open}")));
            way.place(*away, |_, _| panel.into_any_element(), window, cx)
        });
        assert!(cx.debug_bounds("chip-panel").is_some());
        view.update(cx, |view, cx| {
            view.state.1 = true;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("chip-panel").is_none());
        let log = view.read_with(cx, |view, _| view.state.2.take());
        assert!(log.is_empty(), "{way:?}: {log:?}");
    }
}

/// Focus stays on a clipped trigger, and leaves one whose section closes.
#[gpui::test]
fn a_focused_picker_out_of_view_takes_no_keys_and_asks_once(cx: &mut TestAppContext) {
    for way in Away::ALL {
        let (view, cx) = owned(cx, way, false);
        set_owned(&view, cx, |state| state.open = false);
        cx.update(|window, cx| window.blur(cx));
        // The header of the section comes first.
        let stops = if let Away::Closing = way { 2 } else { 1 };
        for _ in 0..stops {
            focus_next(cx);
        }
        press(cx, "down");
        let opened = set_owned(&view, cx, |state| state.open = true);
        assert_eq!(opened, ["open true"], "{way:?}: the trigger has focus");
        let mut log = set_owned(&view, cx, |state| state.away = true);
        press(cx, "down");
        press(cx, "enter");
        log.extend(set_owned(&view, cx, |_| {}));
        log.retain(|entry| entry != "open true");
        assert_eq!(log, ["open false"], "{way:?}");
    }
}

#[gpui::test]
fn a_clipped_picker_that_loses_focus_later_does_not_ask_again(cx: &mut TestAppContext) {
    let (view, cx) = owned(cx, Away::Clipped, false);
    focus_next(cx);
    let log = set_owned(&view, cx, |state| state.away = true);
    assert_eq!(log, ["open false"]);
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();
    assert!(set_owned(&view, cx, |_| {}).is_empty());
}

/// Each owner keeps its panel open, but it leaves as soon as the section starts to close.
#[gpui::test]
fn panels_take_no_clicks_while_the_section_around_them_closes(cx: &mut TestAppContext) {
    type Panel = fn(Log<String>) -> AnyElement;
    let panels: [(&'static str, Panel); 3] = [
        ("option-2026-01-16", |log| {
            let items = ["2026-01-16"].map(Expiration::new);
            let today = CalendarDate::parse("2026-01-12").unwrap();
            date_picker("p", "Expiration", None, items, today, move |item, _, _| {
                log.push(item.key.to_string());
            })
            .open(true)
            .into_any_element()
        }),
        ("chip-a", |log| {
            let options = [ChipOption::new("a", "A")];
            chip_flyout("t", "Tags", Default::default(), options, move |_, _, _| {
                log.push("chip".into());
            })
            .open(true)
            .into_any_element()
        }),
        ("number-inc", |log| {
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
    for (part, panel) in panels {
        for closes in [false, true] {
            let state = (panel, false, Log::<String>::default());
            let (view, cx) = open(cx, state, |(panel, away, log), window, cx| {
                let panel = panel(log.clone());
                let content = div().pt(px(80.)).child(panel);
                Away::Closing.place(*away, |_, _| content.into_any_element(), window, cx)
            });
            let at = center(cx, part);
            view.update(cx, |view, cx| {
                view.state.1 = closes;
                cx.notify();
            });
            cx.run_until_parked();
            frame(cx, Duration::from_millis(20));
            assert_eq!(cx.debug_bounds(part).is_none(), closes, "{part}");
            cx.simulate_click(at, Modifiers::none());
            cx.run_until_parked();
            let log = view.read_with(cx, |view, _| view.state.2.take());
            assert_eq!(log.is_empty(), closes, "{part}: {log:?}");
        }
    }
}

#[gpui::test]
fn styled_select_measures_the_trigger_and_each_option(cx: &mut TestAppContext) {
    use gpui::StyleRefinement;
    let (_, cx) = open(cx, (), |_, _, _| {
        let options = [
            SelectOption::new("short", "Short"),
            SelectOption::new("long", "Long"),
        ];
        div()
            .debug_selector(|| "trigger".into())
            .child(
                select_flyout("size", "Size", Some("short".into()), options, |_, _, _| {})
                    .selected_highlight(StyleRefinement::default().h(px(48.)))
                    .with_style(SelectStyle {
                        trigger: StyleRefinement::default().h(px(34.)),
                        row: StyleRefinement::default().h(px(40.)),
                        selected: StyleRefinement::default().h(px(44.)),
                        ..Default::default()
                    }),
            )
            .into_any_element()
    });
    assert_eq!(cx.debug_bounds("trigger").unwrap().size.height, px(34.));
    focus_next(cx);
    press(cx, "down");
    assert_eq!(
        cx.debug_bounds("option-short").unwrap().size.height,
        px(48.)
    );
    press(cx, "down");
    assert_eq!(
        cx.debug_bounds("option-short").unwrap().size.height,
        px(44.)
    );
    assert_eq!(cx.debug_bounds("option-long").unwrap().size.height, px(40.));
}

#[gpui::test]
fn custom_face_keeps_select_interactions(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, (), |_, _, _| {
        div()
            .debug_selector(|| "face-size".into())
            .child(
                select_flyout(
                    "size",
                    "Size",
                    Some("s".into()),
                    [SelectOption::new("s", "Small")],
                    |_, _, _| {},
                )
                .with_style(SelectStyle {
                    trigger: gpui::StyleRefinement::default().h(px(34.)),
                    ..Default::default()
                })
                .trigger(|label, open| {
                    div()
                        .debug_selector(move || format!("{label}-{open}"))
                        .child("Choose")
                }),
            )
            .into_any_element()
    });
    assert_eq!(cx.debug_bounds("face-size").unwrap().size.height, px(34.));
    click(cx, "Small-false");
    assert!(is_open(cx, "option-s"));
    assert!(cx.debug_bounds("Small-true").is_some());
    press(cx, "escape");
    assert!(cx.debug_bounds("Small-false").is_some());
}

#[gpui::test]
fn select_tracks_anchor_resize_and_consumes_only_the_dismissal(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, (220., Log::<&str>::default()), |(width, log), _, _| {
        let outside = log.clone();
        let events = log.clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_start()
            .on_mouse_down(MouseButton::Left, move |_, _, _| outside.push("page"))
            .child(
                select_flyout(
                    "select",
                    "Choose",
                    None,
                    [SelectOption::new("one", "One")],
                    |_, _, _| {},
                )
                .trigger({
                    let width = *width;
                    move |_, _| {
                        div()
                            .w(px(width))
                            .h(px(28.))
                            .debug_selector(|| "open".into())
                    }
                })
                .match_trigger_width()
                .truncate_labels()
                .consume_outside_press()
                .on_open_change(move |open, _, _| events.push(if open { "open" } else { "close" })),
            )
            .into_any_element()
    });
    let log = view.read_with(cx, |view, _| view.state.1.clone());
    click(cx, "open");
    assert_eq!(log.take(), ["page", "open"]);
    let width = |cx: &mut VisualTestContext| cx.debug_bounds("option-one").unwrap().size.width;
    let initial = width(cx);
    assert!(initial >= px(218.));
    view.update(cx, |view, cx| {
        view.state.0 = 280.;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(width(cx) - initial, px(60.));
    let outside = point(px(400.), px(300.));
    cx.simulate_click(outside, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(log.take(), ["close"]);
    cx.simulate_click(outside, Modifiers::none());
    assert_eq!(log.take(), ["page"]);
}

#[gpui::test]
fn select_backdrop_keeps_hover_and_keyboard_choices_separate(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, Log::<String>::default(), |log, _, _| {
        let log = log.clone();
        select_flyout(
            "tools",
            "Tools",
            Some("pen".into()),
            [
                SelectOption::new("pen", "Pen"),
                SelectOption::new("line", "Line"),
            ],
            move |v, _, _| log.push(v.to_string()),
        )
        .trigger(|_, _| {
            div()
                .w(px(240.))
                .h(px(32.))
                .debug_selector(|| "trigger".into())
        })
        .anchor_insets(gpui::Edges {
            left: px(3.),
            right: px(5.),
            bottom: px(2.),
            top: px(1.),
        })
        .match_trigger_width()
        .occlude_backdrop()
        .cycle_tab()
        .with_style(SelectStyle {
            row_hover: Some(gpui::StyleRefinement::default().bg(gpui::rgb(0x353535))),
            ..Default::default()
        })
        .into_any_element()
    });
    let log = view.read_with(cx, |v, _| v.state.clone());
    click(cx, "trigger");
    let anchor = cx.debug_bounds("trigger").unwrap();
    let row = cx.debug_bounds("option-pen").unwrap();
    // The surface has a one-pixel border, four pixels of list padding and a four-pixel gap.
    assert_eq!(row.left(), anchor.left() + px(3. + 1.));
    assert_eq!(row.top(), anchor.bottom() + px(4. - 2. + 1. + 4.));
    assert_eq!(row.size.width, anchor.size.width - px(3. + 5. + 2.));
    press(cx, "shift-tab");
    cx.simulate_mouse_move(row.center(), None, Modifiers::none());
    press(cx, "enter");
    assert_eq!(log.take(), ["line"]);
    click(cx, "trigger");
    press(cx, "tab");
    press(cx, "tab");
    let line = center(cx, "option-line");
    cx.simulate_mouse_move(line, None, Modifiers::none());
    press(cx, "enter");
    assert_eq!(log.take(), ["pen"]);
    click(cx, "trigger");
    click(cx, "option-line");
    assert_eq!(log.take(), ["line"]);
    click(cx, "trigger");
    click(cx, "trigger");
    assert!(!is_open(cx, "option-line"));
}

#[gpui::test]
fn rounded_select_scrolls_with_panel_padding(cx: &mut TestAppContext) {
    check_panel_scroll(cx, false);
}

#[gpui::test]
fn select_scrollbar_tracks_highlight_and_reserves_space(cx: &mut TestAppContext) {
    check_panel_scroll(cx, true);
}

fn check_panel_scroll(cx: &mut TestAppContext, scrollbar: bool) {
    let (_, cx) = open(cx, scrollbar, |&scrollbar, _, _| {
        select_flyout(
            "settings",
            "Settings",
            None,
            (0..12).map(|i| SelectOption::new(i.to_string(), format!("Item {i}"))),
            |_, _, _| {},
        )
        .match_trigger_width()
        .trigger(|_, _| {
            div()
                .w(px(200.))
                .h(px(32.))
                .debug_selector(|| "settings".into())
        })
        .anchor_insets(gpui::Edges {
            bottom: px(0.5),
            ..Default::default()
        })
        .round_offset()
        .map(|select| {
            if scrollbar {
                select.panel_scrollbar(gpui::white())
            } else {
                select.scroll_panel()
            }
        })
        .with_style(SelectStyle {
            panel: gpui::StyleRefinement::default().max_h(px(100.)).p_0(),
            list: gpui::StyleRefinement::default().py(px(8.)),
            row: gpui::StyleRefinement::default().h(px(30.)).py_0(),
            ..Default::default()
        })
        .into_any_element()
    });
    click(cx, "settings");
    let top = cx.debug_bounds("settings").unwrap().bottom() + px(4.);
    assert_eq!(cx.debug_bounds("option-0").unwrap().top(), top + px(9.));
    let row = cx.debug_bounds("option-0").unwrap();
    let trigger = cx.debug_bounds("settings").unwrap();
    assert_eq!(row.right() < trigger.right() - px(1.), scrollbar);
    if scrollbar {
        let gutter = (row.right() + trigger.right()) / 2.;
        cx.simulate_click(point(gutter, top + px(80.)), Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("option-0").unwrap().top() < row.top());
    }
    press(cx, "end");
    assert_eq!(
        cx.debug_bounds("option-11").unwrap().bottom(),
        top + px(100.)
    );
    press(cx, "enter");
    assert!(!is_open(cx, "option-11"));
}

#[gpui::test]
fn custom_trigger_reports_visible_focus_only_while_closed_when_requested(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, (), |_, _, _| {
        select_flyout(
            "size",
            "Size",
            None,
            [SelectOption::new("s", "Small")],
            |_, _, _| {},
        )
        .with_style(SelectStyle {
            hide_focus_when_open: true,
            ..Default::default()
        })
        .trigger_with_focus(|_, open, visible| {
            div()
                .debug_selector(move || format!("face-{open}-{visible}"))
                .child("Size")
        })
        .into_any_element()
    });
    assert!(cx.debug_bounds("face-false-false").is_some());
    focus_next(cx);
    press(cx, "right");
    assert!(cx.debug_bounds("face-false-true").is_some());
    press(cx, "space");
    assert!(cx.debug_bounds("face-true-false").is_some());
    press(cx, "escape");
    assert!(cx.debug_bounds("face-false-true").is_some());
    click(cx, "face-false-true");
    click(cx, "option-s");
    assert!(cx.debug_bounds("face-false-false").is_some());
}

#[gpui::test]
fn menu_keys_controlled_select_uses_the_committed_value(cx: &mut TestAppContext) {
    let picked = Log::default();
    let log = picked.clone();
    let (view, cx) = open(cx, (false, log), |(shown, log), _, cx| {
        let owner = cx.weak_entity();
        let page = log.clone();
        let log = log.clone();
        div()
            .on_key_down(move |event, _, _| page.push(event.keystroke.key.clone()))
            .child(
                select_flyout(
                    "objects",
                    "Objects",
                    Some(if *shown { "two" } else { "one" }.into()),
                    [
                        SelectOption::new("one", "One"),
                        SelectOption::new("two", "Two"),
                        SelectOption::new("off", "Off").disabled(true),
                    ],
                    move |value, _, _| log.push(value.to_string()),
                )
                .controlled_open(*shown)
                .stop_at_ends()
                .without_typeahead()
                .consume_unhandled_keys()
                .on_open_change(move |open, _, cx| {
                    owner
                        .update(cx, |view, cx| {
                            view.state.0 = open;
                            cx.notify();
                        })
                        .unwrap()
                }),
            )
            .child(seg_button("after", "After"))
            .into_any_element()
    });
    focus_next(cx);
    press(cx, "enter");
    for key in ["shift-enter", "shift-space"] {
        let keystroke = Keystroke::parse(key).unwrap();
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: true,
            prefer_character_input: false,
        });
        cx.simulate_event(KeyUpEvent { keystroke });
        cx.run_until_parked();
        assert!(is_open(cx, "option-two"), "{key}");
    }
    click(cx, "option-off");
    for key in [
        "down",
        "tab",
        "o",
        "delete",
        "backspace",
        "ctrl-z",
        "ctrl-enter",
    ] {
        press(cx, key);
        assert!(is_open(cx, "option-two"), "{key}");
    }
    press(cx, "enter");
    assert_eq!(picked.take(), ["two"]);
    press(cx, "enter");
    press(cx, "escape");
    assert!(!is_open(cx, "option-two"));
    press(cx, "enter");
    assert!(is_open(cx, "option-two"));
    view.update(cx, |view, cx| {
        view.state.0 = false;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(!is_open(cx, "option-two"));
}
