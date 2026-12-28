//! Hints, spoken names and placement that the owner can set or change.

use super::*;
use crate::{controls::*, input::bind_input_keys, popover::Placement};
use cujuju_core::{chips::ChipOption, date::CalendarDate, number::NumberSpec};
use gpui::{Bounds, Entity, Pixels, SharedString, Task, point};

/// GPUI's delay for native hints, and a little more.
const HINT_TIME: Duration = Duration::from_millis(600);
const GAP: Pixels = px(15.);

fn spec() -> NumberSpec {
    NumberSpec {
        max: 10.,
        ..NumberSpec::default()
    }
}

fn update<S>(view: &Entity<Harness<S>>, cx: &mut VisualTestContext, change: impl FnOnce(&mut S)) {
    view.update(cx, |view, cx| {
        change(&mut view.state);
        cx.notify();
    });
    cx.run_until_parked_with_frame();
}

fn bounds(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is rendered"))
}

fn hover(cx: &mut VisualTestContext, selector: &'static str) {
    let position = center(cx, selector);
    cx.simulate_mouse_move(position, None, Modifiers::none());
    cx.advance_clock(HINT_TIME);
    cx.run_until_parked_with_frame();
}

#[gpui::test]
fn row_buttons_have_their_own_hints(cx: &mut TestAppContext) {
    let (_, ref mut cx) = open(cx, (), |_, _, _| {
        let row = editable_list_row("r", "a")
            .info("Details")
            .on_rename(|_, _, _| Task::ready(true))
            .on_delete(|_, _| Task::ready(()));
        div().w(px(300.)).child(row).into_any_element()
    });
    let hints = [
        ("row-label", "hint-Details"),
        ("row-rename", "hint-Rename"),
        ("row-delete", "hint-Delete"),
        ("row-label", "hint-Details"),
    ];
    for (part, hint) in hints {
        hover(cx, part);
        for (_, other) in hints {
            let shown = cx.debug_bounds(other).is_some();
            assert_eq!(shown, other == hint, "{other} over {part}");
        }
    }
}

#[gpui::test]
fn the_open_number_says_that_it_confirms(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let (_, ref mut cx) = open(cx, (), |_, _, _| {
        number_picker("n", "Size", 5., spec(), |_, _, _| {})
            .collapsible()
            .into_any_element()
    });
    hover(cx, "number-value");
    assert!(cx.debug_bounds("hint").is_none());
    click(cx, "number-value");
    hover(cx, "number-anchor");
    assert!(cx.debug_bounds("hint-Confirm").is_some());
}

#[gpui::test]
fn menu_keys_open_the_menu_of_a_row(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for right_to_left in [false, true] {
        if right_to_left {
            cx.update(rtl);
        }
        let log = Log::<Point<Pixels>>::default();
        let (view, ref mut cx) = open(cx, (false, log.clone()), |(busy, log), _, _| {
            let log = log.clone();
            let row = editable_list_row("r", "a")
                .busy(*busy)
                .on_rename(|_, _, _| Task::ready(true))
                .on_context_menu(move |at, _, _| log.push(at));
            let row = div().debug_selector(|| "row".into()).w(px(300.)).child(row);
            row.into_any_element()
        });
        let row = bounds(cx, "row");
        let corner = if right_to_left {
            row.bottom_right()
        } else {
            row.bottom_left()
        };
        // From the name, then from the pencil.
        for _ in 0..2 {
            focus_next(cx);
            for key in ["menu", "shift-f10"] {
                press(cx, key);
                assert_eq!(log.take(), [corner], "{key}");
            }
            for key in ["f10", "ctrl-shift-f10", "alt-menu"] {
                press(cx, key);
                assert_eq!(log.take(), [], "{key}");
            }
        }
        let at = row.center();
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        assert_eq!(log.take(), [at]);
        update(&view, cx, |state| state.0 = true);
        press(cx, "menu");
        assert_eq!(log.take(), [], "a busy row is inert");
    }
}

fn dates(entry: Expiration) -> DatePicker {
    let today = CalendarDate::parse("2026-01-12").unwrap();
    date_picker("p", "Expiration", None, [entry], today, |_, _, _| {}).open(true)
}

#[gpui::test]
fn days_can_be_unknown_for_a_valid_date(cx: &mut TestAppContext) {
    for (entry, days) in [
        (Expiration::new("2026-01-16"), Some(4)),
        (Expiration::new("2026-01-16").dte(5), Some(5)),
        (Expiration::new("2026-01-16").dte(None), None),
    ] {
        let log = Log::<Option<i64>>::default();
        let (_, ref mut cx) = open(cx, (entry, log.clone()), |(entry, log), _, _| {
            let log = log.clone();
            dates(entry.clone())
                .render_row(move |row, _, _| {
                    log.push(row.dte);
                    div().into_any_element()
                })
                .into_any_element()
        });
        let shown = log.take();
        assert!(!shown.is_empty());
        assert!(shown.iter().all(|shown| *shown == days), "{shown:?}");
        let tree = a11y_tree(cx);
        assert_eq!(tree.contains("Jan 16, —"), days.is_none(), "{tree}");
    }
}

#[gpui::test]
fn a_custom_date_row_can_be_named(cx: &mut TestAppContext) {
    let (_, ref mut cx) = open(cx, (), |_, _, _| {
        dates(Expiration::new("2026-01-16"))
            .render_row(|_, _, _| div().child("Weekly").into_any_element())
            .row_label(|item, days| format!("Weekly {} in {}", item.date, days.unwrap()).into())
            .into_any_element()
    });
    let tree = a11y_tree(cx);
    assert!(tree.contains("Weekly 2026-01-16 in 4"), "{tree}");
    assert!(!tree.contains("Jan 16"), "{tree}");
}

/// Fields that stay open while the owner renames what they belong to.
#[gpui::test]
fn open_fields_follow_a_changed_name(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    type Fields = fn(&SharedString) -> AnyElement;
    let cases: [(Fields, Option<&'static str>, &str); 4] = [
        (
            |name| {
                let options = [ChipOption::new("a", "A")];
                chip_flyout("c", name.clone(), Default::default(), options, |_, _, _| {})
                    .search("", |_, _, _| {})
                    .open(true)
                    .into_any_element()
            },
            None,
            "Search ",
        ),
        (
            |name| number_picker("n", name.clone(), 5., spec(), |_, _, _| {}).into_any_element(),
            Some("number-value"),
            "",
        ),
        (
            |name| {
                editable_list_row("r", "a")
                    .rename_label(name.clone())
                    .on_rename(|_, _, _| Task::ready(true))
                    .into_any_element()
            },
            Some("row-rename"),
            "",
        ),
        (
            |name| {
                editable_list_flyout("l", "Lists", div(), true, [], |_, _| {})
                    .create_placeholder(name.clone())
                    .on_create(|_, _, _| Task::ready(true))
                    .into_any_element()
            },
            Some("list-create"),
            "",
        ),
    ];
    for (index, (fields, opens, prefix)) in cases.into_iter().enumerate() {
        let state = (fields, SharedString::from("Before"));
        let (view, ref mut cx) = open(cx, state, |(fields, name), _, _| fields(name));
        if let Some(button) = opens {
            click(cx, button);
        }
        for name in ["Before", "After"] {
            update(&view, cx, |state| state.1 = name.into());
            let tree = a11y_tree(cx);
            let fields: Vec<_> = tree
                .split('{')
                .filter(|node| node.contains("TextInput"))
                .collect();
            let label = format!("\"{prefix}{name}\"");
            let named = fields.iter().any(|node| node.contains(&label));
            assert!(named, "case {index}, {label} in {tree}");
        }
    }
}

#[gpui::test]
fn the_owner_sets_the_gap_of_a_pop_out(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let (view, ref mut cx) = open(cx, None::<Pixels>, |gap, _, _| {
        let number = number_picker("n", "Size", 5., spec(), |_, _, _| {})
            .collapsible()
            .open(true);
        let marker = |_: ExpirationRow, _: &mut Window, _: &mut App| {
            div()
                .debug_selector(|| "date-row".into())
                .size(px(10.))
                .into_any_element()
        };
        let date = dates(Expiration::new("2026-01-16")).render_row(marker);
        let (number, date) = match *gap {
            Some(gap) => (number.popout_gap(gap), date.popout_gap(gap)),
            None => (number, date),
        };
        div()
            .pt(px(150.))
            .flex()
            .gap(px(200.))
            .child(number)
            .child(date)
            .into_any_element()
    });
    let places =
        |cx: &mut VisualTestContext| [bounds(cx, "number-inc").top(), bounds(cx, "date-row").top()];
    let [number, date] = places(cx);
    update(&view, cx, |gap| *gap = Some(GAP));
    let [moved_number, moved_date] = places(cx);
    // Four pixels by default. The number opens above, the dates below.
    let change = GAP - px(4.);
    assert_eq!(number - moved_number, change);
    assert_eq!(moved_date - date, change);
}

struct Placed {
    placement: Placement,
    keeps: bool,
    log: Log<String>,
}

fn placed(cx: &mut TestAppContext) -> (Entity<Harness<Placed>>, VisualTestContext) {
    let state = Placed {
        placement: Placement::BelowStart,
        keeps: false,
        log: Log::default(),
    };
    open(cx, state, |state, _, _| {
        let trigger = div()
            .debug_selector(|| "trigger".into())
            .w(px(300.))
            .h(px(30.));
        let (dismissed, pressed) = (state.log.clone(), state.log.clone());
        let keeps = state.keeps;
        let items = [EditableItem::new("a", "a")];
        let list = editable_list_flyout("l", "Lists", trigger, true, items, move |_, _| {
            dismissed.push("dismiss".into());
        })
        .placement(state.placement)
        .keep_open_on_press(move |at, _, _| {
            pressed.push(format!("{:?}", at.x));
            keeps
        });
        div()
            .pt(px(200.))
            .pl(px(300.))
            .child(list)
            .into_any_element()
    })
}

#[gpui::test]
fn a_list_opens_on_the_side_its_owner_prefers(cx: &mut TestAppContext) {
    use Placement::*;
    for right_to_left in [false, true] {
        if right_to_left {
            cx.update(rtl);
        }
        let (view, ref mut cx) = placed(cx);
        for placement in Placement::ALL {
            update(&view, cx, |state| state.placement = placement);
            let (trigger, panel) = (bounds(cx, "trigger"), bounds(cx, "list-panel"));
            let near = |a: Pixels, b: Pixels| (a - b).abs() < px(2.);
            let starts_left = near(panel.left(), trigger.left());
            let ends_right = near(panel.right(), trigger.right());
            let placed = match placement {
                BelowStart | BelowEnd => panel.top() > trigger.bottom(),
                AboveStart | AboveEnd => panel.bottom() < trigger.top(),
                RightStart | RightEnd => panel.left() > trigger.right(),
                LeftStart | LeftEnd => panel.right() < trigger.left(),
            };
            let aligned = match placement {
                BelowStart | AboveStart => starts_left != right_to_left,
                BelowEnd | AboveEnd => ends_right != right_to_left,
                _ => true,
            };
            assert!(
                placed && aligned,
                "{placement:?}, right to left {right_to_left}: {panel:?} by {trigger:?}"
            );
        }
    }
}

#[gpui::test]
fn the_owner_can_keep_a_list_open_on_a_press(cx: &mut TestAppContext) {
    let (view, ref mut cx) = placed(cx);
    let outside = point(px(20.), px(500.));
    for keeps in [false, true] {
        update(&view, cx, |state| state.keeps = keeps);
        cx.simulate_click(outside, Modifiers::none());
        cx.run_until_parked_with_frame();
        let log = view.read_with(cx, |view, _| view.state.log.take());
        let expected: &[&str] = if keeps {
            &["20px"]
        } else {
            &["20px", "dismiss"]
        };
        assert_eq!(log, expected);
        press(cx, "escape");
        let log = view.read_with(cx, |view, _| view.state.log.take());
        assert_eq!(log, ["dismiss"], "Escape always asks");
    }
}

#[gpui::test]
fn pop_outs_keep_their_gap_near_the_edges(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let state = (px(0.), false);
    let (view, ref mut cx) = open(cx, state, |(top, above), _, _| {
        let number = number_picker("n", "Size", 5., spec(), |_, _, _| {})
            .collapsible()
            .open(true);
        let marker = |_: ExpirationRow, _: &mut Window, _: &mut App| {
            let row = div().debug_selector(|| "date-row".into());
            row.w(px(10.)).h(px(60.)).into_any_element()
        };
        let date = dates(Expiration::new("2026-01-16")).render_row(marker);
        let date = if *above { date.above() } else { date };
        div()
            .pt(*top)
            .flex()
            .items_start()
            .gap(px(200.))
            .child(number.popout_gap(GAP))
            .child(
                div()
                    .debug_selector(|| "date".into())
                    .child(date.popout_gap(GAP)),
            )
            .into_any_element()
    });
    let height = cx.update(|window, _| window.viewport_size().height);
    // Neither fits above an anchor at the top, nor below one at the bottom.
    for (top, above) in [(px(0.), true), (height - px(110.), false)] {
        update(&view, cx, |state| *state = (top, above));
        for (anchor, part) in [("number-anchor", "number-inc"), ("date", "date-row")] {
            let (anchor, part) = (bounds(cx, anchor), bounds(cx, part));
            let gap = if above {
                part.top() - anchor.bottom()
            } else {
                anchor.top() - part.bottom()
            };
            assert!(gap >= GAP, "{gap:?} at {top:?}");
        }
    }
}

#[gpui::test]
fn the_owner_does_not_hear_its_own_search_text(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    // The field has one line, so it shows line breaks as spaces.
    let texts = ["a b", "a\nb", "a\rb", "a\r\nb"];
    for (text, shown) in texts.into_iter().flat_map(|it| [(it, true), (it, false)]) {
        let log = Log::<String>::default();
        let state = (("Tags", "seed"), shown, log.clone());
        let (view, ref mut cx) = open(cx, state, |state, _, _| {
            let ((title, text), shown, log) = state.clone();
            chip_flyout("c", title, Default::default(), [], |_, _, _| {})
                .open(shown)
                .search(text, move |text, _, _| log.push(text.to_owned()))
                .into_any_element()
        });
        // The label changes together with the text.
        update(&view, cx, |state| state.0 = ("Symbols", text));
        assert_eq!(log.take(), [""; 0], "{text:?}");
        update(&view, cx, |state| state.1 = true);
        assert!(a11y_tree(cx).contains("a b"), "{text:?}");
        click(cx, "chip-search");
        cx.simulate_input("x");
        let typed = log.take();
        assert!(typed.len() == 1 && typed[0].contains('x'), "{typed:?}");
    }
}

#[gpui::test]
fn placeholders_follow_the_owner(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let (view, ref mut cx) = open(cx, false, |changed, _, _| {
        let placeholder = if *changed {
            "New folder"
        } else {
            "New project"
        };
        let chips = chip_flyout("c", "Tags", Default::default(), [], |_, _, _| {})
            .open(true)
            .search("", |_, _, _| {});
        let chips = if *changed {
            chips.show_active([])
        } else {
            chips
        };
        let list = editable_list_flyout("l", "Lists", div(), true, [], |_, _| {})
            .create_placeholder(placeholder)
            .on_create(|_, _, _| Task::ready(true));
        div().child(chips).child(list).into_any_element()
    });
    click(cx, "list-create");
    cx.simulate_input("abc");
    let tree = a11y_tree(cx);
    assert!(
        tree.contains("New project") && tree.contains("Search…"),
        "{tree}"
    );
    update(&view, cx, |changed| *changed = true);
    let tree = a11y_tree(cx);
    assert!(
        tree.contains("New folder") && tree.contains("Search catalog…"),
        "{tree}"
    );
    assert!(
        !tree.contains("New project") && !tree.contains("Search…"),
        "{tree}"
    );
    assert!(tree.contains("abc"), "{tree}");
}
