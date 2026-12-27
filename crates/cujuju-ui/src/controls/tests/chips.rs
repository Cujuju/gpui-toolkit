use super::*;
use crate::{controls::*, input::bind_input_keys};
use cujuju_core::{
    TriState, TriStateSelection,
    chips::{ChipMode, ChipOption},
};
use gpui::{Entity, SharedString, point};

type Setup = fn(ChipFlyout, &Chips) -> ChipFlyout;

struct Chips {
    selection: TriStateSelection,
    options: Vec<ChipOption>,
    setup: Setup,
    open: Option<bool>,
    text: String,
    tab: Option<SharedString>,
    loading: bool,
    log: Log<String>,
}

type View = Entity<Harness<Chips>>;

fn selection(included: &[&str], excluded: &[&str]) -> TriStateSelection {
    let mut selection = TriStateSelection::default();
    for value in included {
        selection.set(value, TriState::Included);
    }
    for value in excluded {
        selection.set(value, TriState::Excluded);
    }
    selection
}

fn chips<'a>(
    cx: &'a mut TestAppContext,
    included: &[&str],
    open_state: Option<bool>,
    setup: Setup,
) -> (View, &'a mut VisualTestContext) {
    cx.update(bind_input_keys);
    let options = ["a", "b", "c", "d"]
        .map(|value| ChipOption::new(value, format!("Option {value}")).group("letters"));
    let state = Chips {
        selection: selection(included, &[]),
        options: options.into(),
        setup,
        open: open_state,
        text: String::new(),
        tab: None,
        loading: false,
        log: Log::default(),
    };
    open(cx, state, |state, _, cx| {
        let view = cx.entity();
        let log = state.log.clone();
        let flyout = chip_flyout(
            "tags",
            "Tags",
            state.selection.clone(),
            state.options.clone(),
            move |selection, _, cx| {
                view.update(cx, |view, cx| {
                    let (included, excluded) = (selection.included(), selection.excluded());
                    view.state
                        .log
                        .push(format!("+{included:?} -{excluded:?}").replace('"', ""));
                    view.state.selection = selection;
                    cx.notify();
                });
            },
        )
        .on_open_change(move |open, _, _| log.push(format!("open {open}")));
        let flyout = (state.setup)(flyout, state);
        match state.open {
            Some(open) => flyout.open(open),
            None => flyout,
        }
        .into_any_element()
    })
}

fn log(view: &View, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |view, _| view.state.log.take())
}

fn shows(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn update(view: &View, cx: &mut VisualTestContext, change: impl FnOnce(&mut Chips)) {
    view.update(cx, |view, cx| {
        change(&mut view.state);
        cx.notify();
    });
    cx.run_until_parked();
}

fn left_of(cx: &mut VisualTestContext, first: &'static str, second: &'static str) -> bool {
    let (first, second) = (center(cx, first), center(cx, second));
    first.y < second.y || (first.y == second.y && first.x < second.x)
}

#[gpui::test]
fn chips_cycle_and_lead_their_group_from_the_next_open(cx: &mut TestAppContext) {
    let (view, cx) = chips(cx, &["c"], None, |flyout, _| flyout);
    click(cx, "chip-trigger");
    assert!(left_of(cx, "chip-c", "chip-a"));
    click(cx, "chip-d");
    click(cx, "chip-d");
    assert_eq!(log(&view, cx), ["open true", "+[c, d] -[]", "+[c] -[d]"]);
    assert!(left_of(cx, "chip-a", "chip-d"), "order holds while open");
    press(cx, "escape");
    assert!(!shows(cx, "chip-panel"));
    // Focus is back on the button.
    press(cx, "enter");
    assert!(left_of(cx, "chip-d", "chip-a"));
    click(cx, "chip-clear");
    assert!(!shows(cx, "chip-clear"));
    press(cx, "escape");
    assert_eq!(
        log(&view, cx),
        ["open false", "open true", "+[] -[]", "open false"]
    );
}

#[gpui::test]
fn multi_mode_only_includes_and_outside_presses_close(cx: &mut TestAppContext) {
    let (view, cx) = chips(cx, &[], None, |flyout, _| {
        flyout.mode(ChipMode::Multi).sort()
    });
    click(cx, "chip-trigger");
    click(cx, "chip-a");
    click(cx, "chip-a");
    assert_eq!(log(&view, cx), ["open true", "+[a] -[]", "+[] -[]"]);
    cx.simulate_click(point(px(900.), px(700.)), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(log(&view, cx), ["open false"]);
    click(cx, "chip-trigger");
    click(cx, "chip-close");
    click(cx, "chip-trigger");
    click(cx, "chip-trigger");
    assert!(!shows(cx, "chip-panel"), "the button toggles");
    update(&view, cx, |state| {
        state.setup = |flyout, _| flyout.disabled(true);
        state.log.take();
    });
    click(cx, "chip-trigger");
    assert!(log(&view, cx).is_empty());
}

#[gpui::test]
fn the_owner_controls_opening_and_can_refuse(cx: &mut TestAppContext) {
    let (view, cx) = chips(cx, &[], Some(true), |flyout, _| flyout);
    assert!(shows(cx, "chip-panel"));
    assert!(
        cx.update(|window, cx| window.focused(cx)).is_none(),
        "mounting open takes no focus"
    );
    click(cx, "chip-close");
    assert_eq!(log(&view, cx), ["open false"]);
    assert!(shows(cx, "chip-panel"));
    let focus = cx.update(|window, cx| window.focused(cx));
    press(cx, "escape");
    assert_eq!(
        cx.update(|window, cx| window.focused(cx)),
        focus,
        "a refusal keeps focus"
    );
    update(&view, cx, |state| state.open = Some(false));
    assert!(!shows(cx, "chip-panel"));
    log(&view, cx);
    update(&view, cx, |state| state.open = Some(true));
    press(cx, "escape");
    assert_eq!(log(&view, cx), ["open false"], "a later open takes focus");
}

fn pinned(flyout: ChipFlyout, _: &Chips) -> ChipFlyout {
    flyout.show_active([ChipOption::new("far", "Far away").group("places")])
}

#[gpui::test]
fn active_chips_lead_with_the_newest_and_follow_the_keyboard(cx: &mut TestAppContext) {
    let (view, cx) = chips(cx, &["a", "far"], None, pinned);
    click(cx, "chip-trigger");
    assert!(
        shows(cx, "active-far"),
        "a selection outside the options still shows"
    );
    assert!(left_of(cx, "chip-a", "chip-c"));
    let catalog = cx.debug_bounds("chip-b").unwrap();
    click(cx, "chip-c");
    assert!(left_of(cx, "active-c", "active-a"));
    assert_eq!(
        cx.debug_bounds("chip-b").unwrap(),
        catalog,
        "the catalog does not move"
    );
    // Changing polarity stays in place, and removing hands focus to the neighbor.
    click(cx, "active-a");
    assert!(left_of(cx, "active-a", "active-far"));
    log(&view, cx);
    click(cx, "active-a");
    assert_eq!(log(&view, cx), ["+[far, c] -[]"]);
    press(cx, "space");
    assert_eq!(log(&view, cx), ["+[c] -[far]"]);
    press(cx, "home");
    press(cx, "space");
    assert_eq!(log(&view, cx), ["+[] -[far, c]"]);
    press(cx, "right");
    press(cx, "right");
    press(cx, "space");
    assert_eq!(log(&view, cx), ["+[] -[c]"]);
    press(cx, "space");
    assert_eq!(log(&view, cx), ["+[] -[]"]);
    assert!(shows(cx, "Selected options appear here."));
    // The empty list keeps the keyboard inside the panel.
    press(cx, "escape");
    assert_eq!(log(&view, cx), ["open false"]);
}

#[gpui::test]
fn finding_active_chips_searches_groups_and_resets_on_a_new_one(cx: &mut TestAppContext) {
    let (_, cx) = chips(cx, &["a", "far"], None, pinned);
    click(cx, "chip-trigger");
    click(cx, "chip-find");
    cx.simulate_input("PLACE");
    cx.run_until_parked();
    assert!(shows(cx, "active-far") && !shows(cx, "active-a"));
    cx.simulate_input("x");
    cx.run_until_parked();
    assert!(shows(cx, "No matching active options."));
    click(cx, "chip-b");
    for chip in ["active-a", "active-b", "active-far"] {
        assert!(shows(cx, chip), "{chip}");
    }
}

#[gpui::test]
fn search_is_focused_first_and_the_owner_can_reset_it(cx: &mut TestAppContext) {
    let (view, cx) = chips(cx, &[], None, |flyout, state| {
        let log = state.log.clone();
        flyout
            .search(state.text.clone(), move |text, _, _| {
                log.push(format!("search {text}"))
            })
            .loading(state.loading)
    });
    click(cx, "chip-trigger");
    cx.simulate_input("ab");
    cx.run_until_parked();
    let last = log(&view, cx).pop();
    assert_eq!(last.as_deref(), Some("search ab"));
    update(&view, cx, |state| {
        state.text = "ab".into();
        state.options.clear();
        state.loading = true;
    });
    assert!(shows(cx, "Loading…") && !shows(cx, "No matches."));
    update(&view, cx, |state| state.loading = false);
    assert!(shows(cx, "No matches."));
    update(&view, cx, |state| state.text.clear());
    assert!(
        log(&view, cx).is_empty(),
        "the owner's change is not echoed"
    );
    cx.simulate_input("z");
    cx.run_until_parked();
    assert_eq!(log(&view, cx), ["search z"]);
}

#[gpui::test]
fn nearing_the_end_loads_until_the_panel_overflows(cx: &mut TestAppContext) {
    let (view, cx) = chips(cx, &[], None, |flyout, state| {
        let log = state.log.clone();
        flyout
            .loading(state.loading)
            .on_load_more(move |_, _| log.push("load".into()))
    });
    click(cx, "chip-trigger");
    assert_eq!(log(&view, cx), ["open true", "load"]);
    update(&view, cx, |_| {});
    assert!(log(&view, cx).is_empty(), "one request for one page");
    update(&view, cx, |state| state.loading = true);
    assert!(!shows(cx, "chip-load-more"));
    update(&view, cx, |state| {
        state.loading = false;
        state.options.push(ChipOption::new("e", "Option e"));
    });
    assert_eq!(log(&view, cx), ["load"], "a short page asks again");
    click(cx, "chip-load-more");
    assert_eq!(log(&view, cx), ["load"]);
    update(&view, cx, |state| {
        let more = (0..400).map(|n| ChipOption::new(format!("n{n}"), format!("Number {n}")));
        state.options.extend(more);
    });
    assert!(log(&view, cx).is_empty(), "the end is out of sight");
    let height = cx.debug_bounds("chip-panel").unwrap().size.height;
    let window = cx.update(|window, _| window.viewport_size().height);
    assert!(height <= window * 0.6 + px(1.));
    let at = center(cx, "chip-panel");
    cx.simulate_event(gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-100_000.))),
        ..Default::default()
    });
    cx.run_until_parked();
    assert_eq!(log(&view, cx), ["load"]);
}

#[gpui::test]
fn tabs_move_focus_with_arrows_and_change_on_enter(cx: &mut TestAppContext) {
    let (view, cx) = chips(cx, &[], None, |flyout, state| {
        let log = state.log.clone();
        let tabs = ["one", "two", "three"].map(|id| ChipTab::new(id, id));
        flyout.tabs(tabs, state.tab.clone(), move |id, _, _| {
            log.push(id.to_string())
        })
    });
    update(&view, cx, |state| state.tab = Some("gone".into()));
    click(cx, "chip-trigger");
    log(&view, cx);
    // An unknown tab falls back to the first, which has focus.
    press(cx, "left");
    assert!(log(&view, cx).is_empty(), "arrows do not change tabs");
    press(cx, "enter");
    press(cx, "home");
    press(cx, "right");
    press(cx, "space");
    click(cx, "tab-one");
    assert_eq!(log(&view, cx), ["three", "two", "one"]);
}

#[gpui::test]
fn keyboard_focus_scrolls_active_chips_and_tabs_into_view(cx: &mut TestAppContext) {
    let (view, cx) = chips(cx, &[], None, |flyout, state| {
        let tabs = (0..50).map(|tab| ChipTab::new(format!("t{tab}"), format!("Tab {tab}")));
        pinned(flyout, state).tabs(tabs, None, |_, _, _| {})
    });
    update(&view, cx, |state| {
        for chip in 0..60 {
            let value = format!("chip-{chip}");
            state.selection.set(&value, TriState::Included);
        }
    });
    click(cx, "chip-trigger");
    let inside = |cx: &mut VisualTestContext, area, selector| {
        let position = center(cx, selector);
        cx.debug_bounds(area).unwrap().contains(&position)
    };
    assert!(!inside(cx, "chip-panel", "tab-t49"));
    click(cx, "tab-t0");
    press(cx, "end");
    assert!(inside(cx, "chip-panel", "tab-t49"));
    press(cx, "home");
    assert!(inside(cx, "chip-panel", "tab-t0"));
    assert!(!inside(cx, "active-list", "active-chip-59"));
    click(cx, "active-chip-0");
    press(cx, "end");
    assert!(inside(cx, "active-list", "active-chip-59"));
    press(cx, "home");
    assert!(inside(cx, "active-list", "active-chip-0"));
}

#[gpui::test]
fn the_find_text_does_not_outlive_the_panel(cx: &mut TestAppContext) {
    let (_, cx) = chips(cx, &["a", "far"], None, pinned);
    click(cx, "chip-trigger");
    click(cx, "chip-find");
    cx.simulate_input("place");
    cx.run_until_parked();
    assert!(!shows(cx, "active-a"));
    press(cx, "escape");
    click(cx, "chip-trigger");
    assert!(shows(cx, "active-a"));
}

#[gpui::test]
fn a_removed_panel_is_silent(cx: &mut TestAppContext) {
    let (view, cx) = open(
        cx,
        (true, Log::<String>::default()),
        |(shown, log), _, _| {
            let log = log.clone();
            let options = [ChipOption::new("a", "A")];
            let flyout = chip_flyout("t", "Tags", selection(&[], &[]), options, |_, _, _| {})
                .open(true)
                .on_open_change(move |open, _, _| log.push(format!("open {open}")));
            div().children(shown.then_some(flyout)).into_any_element()
        },
    );
    assert!(shows(cx, "chip-panel"));
    for _ in 0..2 {
        view.update(cx, |view, cx| {
            view.state.0 = false;
            cx.notify();
        });
        cx.run_until_parked();
    }
    press(cx, "escape");
    press(cx, "escape");
    let log = view.read_with(cx, |view, _| view.state.1.take());
    assert!(log.is_empty(), "{log:?}");
}

#[gpui::test]
fn tab_returns_to_the_active_chip_it_left(cx: &mut TestAppContext) {
    let (view, cx) = chips(cx, &["a", "b", "c"], None, |flyout, state| {
        pinned(flyout, state).mode(ChipMode::Multi)
    });
    click(cx, "chip-trigger");
    click(cx, "active-list");
    let focus = |cx: &mut VisualTestContext, back: bool| {
        cx.update(|window, cx| {
            if back {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
        });
        cx.run_until_parked();
    };
    focus(cx, false);
    press(cx, "end");
    focus(cx, false);
    focus(cx, true);
    log(&view, cx);
    let last = ["a", "b", "c"]
        .into_iter()
        .max_by_key(|value| {
            let name: &'static str = match *value {
                "a" => "active-a",
                "b" => "active-b",
                _ => "active-c",
            };
            let at = center(cx, name);
            (f32::from(at.y) as i32, f32::from(at.x) as i32)
        })
        .unwrap();
    press(cx, "space");
    let kept: Vec<_> = ["a", "b", "c"].into_iter().filter(|v| *v != last).collect();
    let events = log(&view, cx);
    assert_eq!(events.len(), 1);
    for value in kept {
        assert!(events[0].contains(value), "{events:?} without {last}");
    }
    assert!(!events[0].contains(last), "{events:?} without {last}");
}

#[gpui::test]
fn tabbing_scrolls_catalog_chips_into_view(cx: &mut TestAppContext) {
    for show_active in [false, true] {
        let (view, cx) = chips(cx, &[], None, |flyout, state| {
            let flyout = flyout.search("", |_, _, _| {}).on_load_more(|_, _| {});
            if state.loading {
                flyout
            } else {
                pinned(flyout, state)
            }
        });
        // `loading` only selects the setup here.
        update(&view, cx, |state| {
            state.loading = !show_active;
            state.options = (0..80)
                .map(|chip| ChipOption::new(format!("n{chip}"), format!("Number {chip}")))
                .collect();
        });
        click(cx, "chip-trigger");
        let inside = |cx: &mut VisualTestContext, selector| {
            let position = center(cx, selector);
            cx.debug_bounds("chip-panel").unwrap().contains(&position)
        };
        assert!(!inside(cx, "chip-n79") && inside(cx, "chip-search"));
        // Only the keyboard scrolls. The search field has the focus.
        press(cx, "shift");
        for _ in 0..80 {
            focus_next(cx);
        }
        assert!(inside(cx, "chip-n79"));
        focus_next(cx);
        assert!(inside(cx, "chip-load-more"));
        for _ in 0..81 {
            cx.update(|window, cx| window.focus_prev(cx));
            cx.run_until_parked();
        }
        assert!(inside(cx, "chip-search") && inside(cx, "chip-n0"));
    }
}

#[gpui::test]
fn a_reopened_panel_shows_its_search_field(cx: &mut TestAppContext) {
    let (view, cx) = chips(cx, &[], None, |flyout, state| {
        let log = state.log.clone();
        flyout.search("", move |text, _, _| log.push(format!("search {text}")))
    });
    update(&view, cx, |state| {
        state.options = (0..80)
            .map(|chip| ChipOption::new(format!("n{chip}"), format!("Number {chip}")))
            .collect();
    });
    click(cx, "chip-trigger");
    press(cx, "left");
    for _ in 0..80 {
        focus_next(cx);
    }
    let inside = |cx: &mut VisualTestContext, selector| {
        let position = center(cx, selector);
        cx.debug_bounds("chip-panel").unwrap().contains(&position)
    };
    assert!(!inside(cx, "chip-search") && inside(cx, "chip-n79"));
    press(cx, "escape");
    click(cx, "chip-trigger");
    cx.simulate_input("z");
    cx.run_until_parked();
    assert_eq!(log(&view, cx).last().unwrap(), "search z");
    assert!(
        inside(cx, "chip-search"),
        "{:?} {:?}",
        cx.debug_bounds("chip-search"),
        cx.debug_bounds("chip-panel")
    );
}

fn visual_order(cx: &mut VisualTestContext, selectors: &[&'static str]) -> Vec<&'static str> {
    let mut positioned: Vec<_> = selectors
        .iter()
        .copied()
        .map(|selector| {
            let at = center(cx, selector);
            ((f32::from(at.y) as i32, f32::from(at.x) as i32), selector)
        })
        .collect();
    positioned.sort_by_key(|(pos, _)| *pos);
    positioned
        .into_iter()
        .map(|(_, selector)| selector)
        .collect()
}

#[gpui::test]
fn language_changes_reorder_an_open_panel_and_keyboard_selection_follows(cx: &mut TestAppContext) {
    let (view, cx) = chips(cx, &[], None, |flyout, _| {
        flyout.mode(ChipMode::Multi).sort()
    });
    let options = [
        ChipOption::new("oe", "ö"),
        ChipOption::new("aa", "å"),
        ChipOption::new("a", "a"),
        ChipOption::new("z", "z"),
        ChipOption::new("o", "o"),
    ];
    let selectors = ["chip-oe", "chip-aa", "chip-a", "chip-z", "chip-o"];
    update(&view, cx, |state| state.options = options.into());

    click(cx, "chip-trigger");
    assert_eq!(
        visual_order(cx, &selectors),
        ["chip-a", "chip-aa", "chip-o", "chip-oe", "chip-z"]
    );

    cx.update(|_, cx| Language::new("sv").apply(cx));
    cx.run_until_parked();
    assert_eq!(
        visual_order(cx, &selectors),
        ["chip-a", "chip-o", "chip-z", "chip-aa", "chip-oe"]
    );

    // Tab from the first visible chip ("a") to the 3rd ("z") and 5th ("ö") in Swedish order.
    click(cx, "chip-a");
    log(&view, cx);
    focus_next(cx);
    focus_next(cx);
    press(cx, "space");
    assert_eq!(log(&view, cx), ["+[a, z] -[]"]);
    focus_next(cx);
    focus_next(cx);
    press(cx, "space");
    assert_eq!(log(&view, cx), ["+[a, z, oe] -[]"]);

    // Returning to root order while open updates display and keyboard order again.
    cx.update(|_, cx| Language::root().apply(cx));
    cx.run_until_parked();
    assert_eq!(
        visual_order(cx, &selectors),
        ["chip-a", "chip-aa", "chip-o", "chip-oe", "chip-z"]
    );
    click(cx, "chip-a");
    log(&view, cx);
    focus_next(cx);
    press(cx, "space");
    assert_eq!(log(&view, cx), ["+[z, oe, aa] -[]"]);
}

#[gpui::test]
fn language_leaves_unsorted_and_active_orders_intact(cx: &mut TestAppContext) {
    let (view, cx) = chips(cx, &["oe", "a"], None, |flyout, state| {
        pinned(flyout, state).mode(ChipMode::Multi)
    });
    let options = [
        ChipOption::new("oe", "ö"),
        ChipOption::new("aa", "å"),
        ChipOption::new("a", "a"),
        ChipOption::new("z", "z"),
        ChipOption::new("o", "o"),
    ];
    let catalog = ["chip-oe", "chip-aa", "chip-a", "chip-z", "chip-o"];
    let active = ["active-oe", "active-a"];
    update(&view, cx, |state| state.options = options.into());

    click(cx, "chip-trigger");
    let before_active = visual_order(cx, &active);
    assert_eq!(visual_order(cx, &catalog), catalog);

    cx.update(|_, cx| Language::new("sv").apply(cx));
    cx.run_until_parked();
    assert_eq!(visual_order(cx, &catalog), catalog, "sort is off");
    assert_eq!(visual_order(cx, &active), before_active);

    update(&view, cx, |state| {
        state.setup = |flyout, state| pinned(flyout, state).mode(ChipMode::Multi).sort();
    });
    assert_eq!(
        visual_order(cx, &catalog),
        ["chip-a", "chip-o", "chip-z", "chip-aa", "chip-oe"]
    );
    assert_eq!(visual_order(cx, &active), before_active);
}

#[gpui::test]
fn chips_stay_under_the_pointer_as_clear_and_active_chips_appear(cx: &mut TestAppContext) {
    let (view, cx) = chips(cx, &[], None, |flyout, state| {
        flyout.show_active(state.options.clone())
    });
    click(cx, "chip-trigger");
    log(&view, cx);
    let before = cx.debug_bounds("chip-a").unwrap();
    for (selected, clear) in [("+[a] -[]", true), ("+[] -[a]", true), ("+[] -[]", false)] {
        click(cx, "chip-a");
        assert_eq!(log(&view, cx), [selected]);
        assert_eq!(shows(cx, "chip-clear"), clear, "{selected}");
        assert_eq!(cx.debug_bounds("chip-a"), Some(before), "{selected}");
    }
}
