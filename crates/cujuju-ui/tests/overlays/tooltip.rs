use crate::*;
use cujuju_ui::{
    context_menu::{ContextMenu, ContextMenuOptions, MenuItem},
    popover::{PopoverState, anchored_popover, popover_anchor},
    tooltip::{KvTooltip, TooltipPlacement, kv_tooltip, kv_tooltip_panel},
};

const PANEL: &str = "kv-tooltip-panel";
const ROWS: [(&str, &str); 2] = [("Bid", "101.2"), ("Ask", "101.4")];

fn target() -> gpui::Div {
    div().w(px(100.)).h(px(30.))
}

fn quote(id: &'static str) -> KvTooltip {
    kv_tooltip(id, ROWS, target())
}

/// One tooltip whose trigger covers (100, 100) to (200, 130).
fn single(
    cx: &mut TestAppContext,
    configure: impl Fn(KvTooltip) -> KvTooltip + 'static,
) -> VisualTestContext {
    let (_, _, visual) = host(
        cx,
        |_, _| (),
        move |_, _, _| place(100., 100., 100., 30.).child(configure(quote("quote"))),
    );

    visual
}

#[gpui::test]
fn appears_beside_the_pointer_and_leaves_with_it(cx: &mut TestAppContext) {
    let mut cx = single(cx, |tip| tip);
    assert!(!cx.shows(PANEL));
    cx.move_to(120., 110.);
    assert_eq!(cx.bounds(PANEL).origin, at(132., 126.));
    cx.move_to(150., 115.);
    assert_eq!(cx.bounds(PANEL).origin, at(162., 131.));
    cx.move_to(400., 400.);
    assert!(!cx.shows(PANEL));
}

#[gpui::test]
fn show_delay_restarts_after_leaving(cx: &mut TestAppContext) {
    let mut cx = single(cx, |tip| tip.show_delay(Duration::from_millis(300)));
    cx.move_to(120., 110.);
    cx.wait(299);
    assert!(!cx.shows(PANEL));
    cx.move_to(400., 400.);
    cx.wait(300);
    assert!(!cx.shows(PANEL));
    cx.move_to(120., 110.);
    cx.wait(300);
    assert!(cx.shows(PANEL));
}

#[gpui::test]
fn interactive_panel_can_be_reached_and_holds_still(cx: &mut TestAppContext) {
    let mut cx = single(cx, |tip| tip.interactive());
    cx.move_to(120., 110.);
    let panel = cx.bounds(PANEL);
    cx.move_to(125., 112.);
    assert_eq!(cx.bounds(PANEL), panel);

    cx.move_to(400., 400.);
    cx.wait(60);
    let inside = panel.center();
    cx.move_to(inside.x.into(), inside.y.into());
    cx.wait(500);
    assert!(cx.shows(PANEL));

    cx.move_to(600., 400.);
    cx.wait(99);
    assert!(cx.shows(PANEL));
    cx.wait(1);
    assert!(!cx.shows(PANEL));
}

#[gpui::test]
fn keyboard_focus_shows_and_hides_without_pointer_input(cx: &mut TestAppContext) {
    let (inner, _, ref mut cx) = host(
        cx,
        |_, cx| (cx.focus_handle(), cx.focus_handle()),
        |(inside, outside), _, _| {
            div()
                .child(place(100., 100., 100., 30.).child(kv_tooltip(
                    "quote",
                    ROWS,
                    target().track_focus(inside),
                )))
                .child(place(400., 100., 100., 30.).track_focus(outside))
        },
    );
    cx.move_focus(&inner.0);
    // Without a pointer the panel sits below its trigger.
    assert_eq!(cx.bounds(PANEL).origin, at(100., 134.));
    cx.move_focus(&inner.1);
    assert!(!cx.shows(PANEL));
}

#[gpui::test]
fn escape_hides_only_the_tooltip(cx: &mut TestAppContext) {
    let (state, _, ref mut cx) = host(
        cx,
        |window, cx| cx.new(|cx| PopoverState::new(window, cx)),
        |state, _, _| {
            let content = div().w(px(200.)).h(px(100.)).child(quote("inside"));
            div()
                .child(place(100., 100., 100., 30.).child(popover_anchor(state, target())))
                .child(anchored_popover(state, content))
        },
    );
    cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
    cx.run_until_parked_with_frame();
    cx.move_to(110., 140.);
    assert!(cx.shows(PANEL));
    cx.simulate_keystrokes("escape");
    assert!(!cx.shows(PANEL));
    assert!(state.read_with(cx, |state, _| state.is_open()));
    cx.simulate_keystrokes("escape");
    assert!(!state.read_with(cx, |state, _| state.is_open()));
}

#[gpui::test]
fn press_hides_until_the_pointer_returns(cx: &mut TestAppContext) {
    let mut cx = single(cx, |tip| tip.hide_on_pointer_down());
    cx.move_to(120., 110.);
    cx.click_at(120., 110.);
    assert!(!cx.shows(PANEL));
    cx.move_to(130., 110.);
    assert!(!cx.shows(PANEL));
    cx.move_to(400., 400.);
    cx.move_to(130., 110.);
    assert!(cx.shows(PANEL));
}

#[gpui::test]
fn frozen_rows_ignore_updates_while_shown(cx: &mut TestAppContext) {
    let (value, view, ref mut cx) = host(
        cx,
        |_, _| Rc::new(RefCell::new("short")),
        |value, _, _| {
            let rows = [("Last", *value.borrow())];
            place(100., 100., 100., 30.).child(kv_tooltip("quote", rows, target()).freeze_on_show())
        },
    );
    cx.move_to(120., 110.);
    let width = cx.bounds(PANEL).size.width;
    *value.borrow_mut() = "a much longer value than before";
    view.update(cx, |_, cx| cx.notify());
    cx.run_until_parked_with_frame();
    assert_eq!(cx.bounds(PANEL).size.width, width);
    cx.move_to(400., 400.);
    cx.move_to(120., 110.);
    assert!(cx.bounds(PANEL).size.width > width);
}

#[gpui::test]
fn only_one_tooltip_shows_at_a_time(cx: &mut TestAppContext) {
    let (_, _, ref mut cx) = host(
        cx,
        |_, _| (),
        |_, _, _| {
            div()
                .child(
                    place(100., 100., 100., 30.).child(quote("first").interactive().extra(
                        |_, _| {
                            div()
                                .debug_selector(|| "first".into())
                                .child("first")
                                .into_any_element()
                        },
                    )),
                )
                .child(place(100., 400., 100., 30.).child(quote("second")))
        },
    );
    cx.move_to(120., 110.);
    assert!(cx.shows("first"));
    cx.move_to(120., 410.);
    assert!(cx.shows(PANEL));
    assert!(!cx.shows("first"));
}

#[gpui::test]
fn scrolling_the_trigger_away_hides_the_panel(cx: &mut TestAppContext) {
    let (_, _, ref mut cx) = host(
        cx,
        |_, _| (),
        |_, _, _| {
            place(100., 100., 200., 100.)
                .id("list")
                .overflow_y_scroll()
                .child(div().h(px(30.)).child(quote("quote").hide_on_scroll()))
                .child(div().h(px(500.)))
        },
    );
    cx.move_to(120., 110.);
    assert!(cx.shows(PANEL));
    cx.wheel(at(120., 110.), -10.);
    assert!(!cx.shows(PANEL));
}

#[gpui::test]
fn waits_for_open_surfaces_when_asked(cx: &mut TestAppContext) {
    let (state, _, ref mut cx) = host(
        cx,
        |window, cx| cx.new(|cx| PopoverState::new(window, cx)),
        |state, _, _| {
            div()
                .child(place(500., 100., 50., 30.).child(popover_anchor(state, target())))
                .child(anchored_popover(state, div().size(px(50.))))
                .child(
                    place(100., 100., 100., 30.)
                        .child(quote("quote").suppress_while_overlay_open()),
                )
        },
    );
    cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
    cx.run_until_parked_with_frame();
    cx.move_to(120., 110.);
    assert!(!cx.shows(PANEL));
    cx.update(|window, cx| state.update(cx, |state, cx| state.close(window, cx)));
    cx.move_to(400., 400.);
    cx.move_to(120., 110.);
    assert!(cx.shows(PANEL));
}

#[gpui::test]
fn empty_content_shows_nothing(cx: &mut TestAppContext) {
    let (_, _, ref mut cx) = host(
        cx,
        |_, _| (),
        |_, _, _| {
            let tip = |id| kv_tooltip(id, [("Note", "")], target());
            div()
                .child(place(100., 100., 100., 30.).child(tip("hidden")))
                .child(place(100., 300., 100., 30.).child(tip("shown").show_empty()))
        },
    );
    cx.move_to(120., 110.);
    assert!(!cx.shows(PANEL));
    cx.move_to(120., 310.);
    assert!(cx.shows(PANEL));
}

#[gpui::test]
fn long_values_wrap_inside_the_maximum_width(cx: &mut TestAppContext) {
    let long = "words that keep going ".repeat(12);
    let (_, _, ref mut cx) = host(
        cx,
        |_, _| (),
        move |_, _, _| kv_tooltip_panel("fixed", [("Note", long.clone())], at(100., 100.)),
    );
    let (left, top, right, bottom) = corners(cx.bounds(PANEL));
    assert_eq!((left, top), (112., 116.));
    assert!(right - left <= 300., "{} wide", right - left);
    assert!(bottom - top > 60., "{} high", bottom - top);
}

#[gpui::test]
fn anchored_panel_flips_above_near_the_bottom(cx: &mut TestAppContext) {
    let anchor = Bounds::new(at(100., 560.), size(px(80.), px(20.)));
    let (_, _, ref mut cx) = host(
        cx,
        |_, _| (),
        move |_, _, _| {
            kv_tooltip_panel("fixed", ROWS, at(0., 0.))
                .anchor(anchor)
                .placement(TooltipPlacement::BelowStart)
        },
    );
    let (left, _, _, bottom) = corners(cx.bounds(PANEL));
    assert_eq!((left, bottom), (100., 556.));
}

#[gpui::test]
fn rows_are_described_to_screen_readers(cx: &mut TestAppContext) {
    let mut cx = single(cx, |tip| tip.focusable());
    let tree = cx.accessible();
    assert!(tree.contains("Bid: 101.2. Ask: 101.4"), "{tree}");
}

fn a11y_nodes(cx: &mut VisualTestContext) -> Vec<serde_json::Value> {
    let tree: serde_json::Value = serde_json::from_str(&cx.accessible()).unwrap();
    tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .cloned()
        .collect()
}

fn has_aria(
    nodes: &[serde_json::Value],
    role: &str,
    label: Option<&str>,
    description: Option<&str>,
) -> bool {
    nodes.iter().any(|node| {
        let aria = &node["aria"];
        aria["role"].as_str() == Some(role)
            && aria["label"].as_str() == label
            && aria["description"].as_str() == description
    })
}

#[gpui::test]
fn plain_trigger_exposes_accessible_name_and_description(cx: &mut TestAppContext) {
    let (_, _, ref mut cx) = host(
        cx,
        |_, _| (),
        |_, _, _| {
            div()
                .child(
                    place(100., 100., 100., 30.)
                        .child(quote("named").aria_label("Quote summary").focusable()),
                )
                .child(
                    place(100., 160., 100., 30.)
                        .child(quote("blank").aria_label("   ").focusable()),
                )
                .child(
                    place(100., 220., 100., 30.).child(
                        kv_tooltip("empty", [("Note", "")], target())
                            .aria_label("Empty quote")
                            .focusable(),
                    ),
                )
        },
    );
    let nodes = a11y_nodes(cx);
    assert!(
        has_aria(
            &nodes,
            "Section",
            Some("Quote summary"),
            Some("Bid: 101.2. Ask: 101.4"),
        ),
        "{nodes:?}"
    );
    assert!(
        has_aria(&nodes, "Section", None, Some("Bid: 101.2. Ask: 101.4")),
        "{nodes:?}"
    );
    assert!(
        has_aria(&nodes, "Section", Some("Empty quote"), None),
        "{nodes:?}"
    );
}

#[gpui::test]
fn tooltip_exposes_single_description_across_hover_and_focus_without_hiding_interactive_descendants(
    cx: &mut TestAppContext,
) {
    const DESC: &str = "Bid: 101.2. Ask: 101.4";
    let count_text = |nodes: &[serde_json::Value], text: &str| {
        nodes
            .iter()
            .filter(|node| {
                let aria = &node["aria"];
                aria["label"].as_str() == Some(text) || aria["description"].as_str() == Some(text)
            })
            .count()
    };
    let count_tooltips = |nodes: &[serde_json::Value]| {
        nodes
            .iter()
            .filter(|node| node["aria"]["role"].as_str() == Some("Tooltip"))
            .count()
    };

    let ((before, copy_focus, after), _, ref mut cx) = host(
        cx,
        |_, cx| {
            (
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
            )
        },
        |(before, copy_focus, after), _, _| {
            let copy_focus = copy_focus.clone();
            let tip = quote("quote")
                .aria_label("Quote summary")
                .focusable()
                .interactive()
                .extra(move |_, _| {
                    div()
                        .id("copy-quote")
                        .role(gpui::Role::Button)
                        .aria_label("Copy quote")
                        .track_focus(&copy_focus)
                        .w(px(60.))
                        .h(px(20.))
                        .child("Copy")
                        .into_any_element()
                });
            div()
                .child(place(100., 40., 100., 30.).track_focus(before))
                .child(place(100., 100., 100., 30.).child(tip))
                .child(place(100., 300., 100., 30.).track_focus(after))
        },
    );

    // Before hover/focus: single description on Section trigger, no Tooltip node.
    let nodes = a11y_nodes(cx);
    assert_eq!(count_text(&nodes, DESC), 1, "{nodes:?}");
    assert_eq!(count_tooltips(&nodes), 0, "{nodes:?}");
    assert!(has_aria(
        &nodes,
        "Section",
        Some("Quote summary"),
        Some(DESC)
    ));

    // During hover: panel is visible, still a single description, interactive child is exposed.
    cx.move_to(120., 110.);
    assert!(cx.shows(PANEL));
    let nodes = a11y_nodes(cx);
    assert_eq!(count_text(&nodes, DESC), 1, "{nodes:?}");
    assert_eq!(count_tooltips(&nodes), 0, "{nodes:?}");
    assert!(
        has_aria(&nodes, "Button", Some("Copy quote"), None),
        "{nodes:?}"
    );

    // After hover leaves: panel hides, single description remains.
    cx.move_to(500., 500.);
    cx.wait(200);
    assert!(!cx.shows(PANEL));
    let nodes = a11y_nodes(cx);
    assert_eq!(count_text(&nodes, DESC), 1, "{nodes:?}");
    assert_eq!(count_tooltips(&nodes), 0, "{nodes:?}");

    // During keyboard focus: panel opens, single description, interactive child is exposed.
    cx.move_focus(&before);
    cx.update(|window, cx| window.focus_next(cx));
    cx.settle();
    assert!(cx.shows(PANEL));
    let nodes = a11y_nodes(cx);
    assert_eq!(count_text(&nodes, DESC), 1, "{nodes:?}");
    assert_eq!(count_tooltips(&nodes), 0, "{nodes:?}");
    assert!(has_aria(
        &nodes,
        "Section",
        Some("Quote summary"),
        Some(DESC)
    ));
    assert!(
        has_aria(&nodes, "Button", Some("Copy quote"), None),
        "{nodes:?}"
    );

    // Interactive descendant inside `extra` remains focusable and keeps the panel open.
    cx.move_focus(&copy_focus);
    assert!(cx.has_focus(&copy_focus));
    assert!(cx.shows(PANEL));
    let nodes = a11y_nodes(cx);
    assert_eq!(count_text(&nodes, DESC), 1, "{nodes:?}");
    assert_eq!(count_tooltips(&nodes), 0, "{nodes:?}");
    assert!(
        has_aria(&nodes, "Button", Some("Copy quote"), None),
        "{nodes:?}"
    );

    // Escape closes panel; single description remains on trigger.
    cx.press("escape");
    assert!(!cx.shows(PANEL));
    let nodes = a11y_nodes(cx);
    assert_eq!(count_text(&nodes, DESC), 1, "{nodes:?}");
    assert_eq!(count_tooltips(&nodes), 0, "{nodes:?}");

    // Moving focus past the trigger keeps single description.
    cx.move_focus(&after);
    cx.settle();
    let nodes = a11y_nodes(cx);
    assert_eq!(count_text(&nodes, DESC), 1, "{nodes:?}");
    assert_eq!(count_tooltips(&nodes), 0, "{nodes:?}");
}

#[gpui::test]
fn nested_interactive_trigger_keeps_one_tab_stop_and_caller_description(cx: &mut TestAppContext) {
    let ((before, button, after), _, ref mut cx) = host(
        cx,
        |_, cx| {
            (
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
            )
        },
        |(before, button, after), _, _| {
            let control = div()
                .id("read-quote")
                .role(gpui::Role::Button)
                .aria_label("Read quote")
                .aria_description("Own description")
                .track_focus(button)
                .w(px(100.))
                .h(px(30.))
                .child("Read quote");
            div()
                .child(place(100., 40., 100., 30.).track_focus(before))
                .child(place(100., 100., 100., 30.).child(kv_tooltip("quote", ROWS, control)))
                .child(place(100., 160., 100., 30.).track_focus(after))
        },
    );

    cx.move_focus(&before);
    cx.update(|window, cx| window.focus_next(cx));
    cx.settle();
    assert!(cx.has_focus(&button));
    assert!(cx.shows(PANEL));

    let nodes = a11y_nodes(cx);
    assert!(
        has_aria(
            &nodes,
            "Button",
            Some("Read quote"),
            Some("Own description"),
        ),
        "{nodes:?}"
    );
    assert!(
        has_aria(&nodes, "Section", None, Some("Bid: 101.2. Ask: 101.4")),
        "{nodes:?}"
    );

    cx.press("escape");
    assert!(!cx.shows(PANEL));
    assert!(cx.has_focus(&button));

    cx.update(|window, cx| window.focus_next(cx));
    cx.run_until_parked_with_frame();
    assert!(cx.has_focus(&after));
}

#[gpui::test]
fn trigger_swap_preserves_single_tab_stop_and_descriptions_in_both_directions(
    cx: &mut TestAppContext,
) {
    let interactive = Rc::new(std::cell::Cell::new(false));
    let mode = interactive.clone();
    let ((before, button, after), _, ref mut cx) = host(
        cx,
        |_, cx| {
            (
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
            )
        },
        move |(before, button, after), _, _| {
            let tip = if mode.get() {
                let control = div()
                    .id("read-quote")
                    .role(gpui::Role::Button)
                    .aria_label("Read quote")
                    .aria_description("Own description")
                    .track_focus(button)
                    .w(px(100.))
                    .h(px(30.))
                    .child("Read quote");
                kv_tooltip("quote", ROWS, control)
            } else {
                kv_tooltip("quote", ROWS, target().child("Plain quote"))
                    .aria_label("Plain quote")
                    .focusable()
            };
            div()
                .child(place(100., 40., 100., 30.).track_focus(before))
                .child(place(100., 100., 100., 30.).child(tip))
                .child(place(100., 160., 100., 30.).track_focus(after))
        },
    );

    let check_plain = |cx: &mut VisualTestContext| {
        cx.move_focus(&before);
        cx.update(|window, cx| window.focus_next(cx));
        cx.settle();
        assert!(!cx.has_focus(&before) && !cx.has_focus(&after));
        assert!(cx.shows(PANEL));
        let nodes = a11y_nodes(cx);
        assert!(
            has_aria(
                &nodes,
                "Section",
                Some("Plain quote"),
                Some("Bid: 101.2. Ask: 101.4"),
            ),
            "{nodes:?}"
        );
        cx.update(|window, cx| window.focus_next(cx));
        cx.settle();
        assert!(cx.has_focus(&after));
        assert!(!cx.shows(PANEL));
    };

    let check_interactive = |cx: &mut VisualTestContext| {
        cx.move_focus(&before);
        cx.update(|window, cx| window.focus_next(cx));
        cx.settle();
        assert!(cx.has_focus(&button));
        assert!(cx.shows(PANEL));
        let nodes = a11y_nodes(cx);
        assert!(
            has_aria(
                &nodes,
                "Button",
                Some("Read quote"),
                Some("Own description"),
            ),
            "{nodes:?}"
        );
        assert!(
            has_aria(&nodes, "Section", None, Some("Bid: 101.2. Ask: 101.4")),
            "{nodes:?}"
        );
        assert!(
            !has_aria(
                &nodes,
                "Section",
                Some("Plain quote"),
                Some("Bid: 101.2. Ask: 101.4"),
            ),
            "{nodes:?}"
        );
        cx.update(|window, cx| window.focus_next(cx));
        cx.settle();
        assert!(cx.has_focus(&after));
        assert!(!cx.shows(PANEL));
    };

    // Start plain, swap to nested interactive, then swap back to plain.
    check_plain(cx);
    interactive.set(true);
    cx.redraw();
    check_interactive(cx);
    interactive.set(false);
    cx.redraw();
    check_plain(cx);
}

/// A quote inside an open popover. The rows and the disabled flag can change while it shows.
#[allow(clippy::type_complexity)]
fn changing(
    cx: &mut TestAppContext,
    configure: impl Fn(KvTooltip) -> KvTooltip + 'static,
) -> (
    (Entity<PopoverState>, Rc<RefCell<(&'static str, bool)>>),
    VisualTestContext,
) {
    let (state, _, mut visual) = host(
        cx,
        |window, cx| {
            let state = cx.new(|cx| PopoverState::new(window, cx));
            (state, Rc::new(RefCell::new(("1.00", false))))
        },
        move |(state, source), _, _| {
            let (bid, disabled) = *source.borrow();
            let tip = kv_tooltip("quote", [("Bid", bid)], target()).disabled(disabled);
            div()
                .child(place(100., 60., 100., 30.).child(popover_anchor(state, target())))
                .child(anchored_popover(state, configure(tip)))
        },
    );
    let cx = &mut visual;
    cx.update(|window, cx| state.0.update(cx, |state, cx| state.open(window, cx)));
    cx.run_until_parked_with_frame();
    cx.move_to(120., 110.);
    assert!(cx.shows(PANEL));
    (state, visual)
}

fn change(
    source: &RefCell<(&'static str, bool)>,
    to: (&'static str, bool),
    cx: &mut VisualTestContext,
) {
    *source.borrow_mut() = to;
    cx.redraw();
}

#[gpui::test]
fn a_withdrawn_panel_leaves_escape_to_the_surface_beneath(cx: &mut TestAppContext) {
    for withdrawn in [("", false), ("1.00", true)] {
        let mut cx = cx.new_app();
        let ((popover, source), ref mut cx) = changing(&mut cx, |tip| tip);
        change(&source, withdrawn, cx);
        assert!(!cx.shows(PANEL));
        cx.simulate_keystrokes("escape");
        assert!(!popover.read_with(cx, |popover, _| popover.is_open()));
    }
}

#[gpui::test]
fn rows_that_come_back_show_again_and_take_escape(cx: &mut TestAppContext) {
    let ((popover, source), ref mut cx) = changing(cx, |tip| tip);
    change(&source, ("", false), cx);
    change(&source, ("2.00", false), cx);
    assert!(cx.shows(PANEL));
    cx.simulate_keystrokes("escape");
    assert!(!cx.shows(PANEL) && popover.read_with(cx, |popover, _| popover.is_open()));
}

#[gpui::test]
fn a_frozen_panel_outlives_its_source_and_still_takes_escape(cx: &mut TestAppContext) {
    let ((popover, source), ref mut cx) = changing(cx, |tip| tip.freeze_on_show());
    change(&source, ("", false), cx);
    assert!(cx.shows(PANEL));
    cx.simulate_keystrokes("escape");
    assert!(!cx.shows(PANEL) && popover.read_with(cx, |popover, _| popover.is_open()));
    cx.simulate_keystrokes("escape");
    assert!(!popover.read_with(cx, |popover, _| popover.is_open()));
}

#[gpui::test]
fn a_host_controlled_panel_leaves_escape_alone(cx: &mut TestAppContext) {
    let (state, _, ref mut cx) = host(
        cx,
        |window, cx| cx.new(|cx| PopoverState::new(window, cx)),
        |state, _, _| {
            // The panel appears inside the popover, so it is the last to open.
            let content = target().child(kv_tooltip_panel("bar", ROWS, at(400., 300.)));
            div()
                .child(place(100., 100., 100., 30.).child(popover_anchor(state, target())))
                .child(anchored_popover(state, content))
        },
    );
    cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
    cx.run_until_parked_with_frame();
    assert!(cx.shows(PANEL));
    cx.simulate_keystrokes("escape");
    assert!(!state.read_with(cx, |state, _| state.is_open()));
}

#[gpui::test]
fn a_keyboard_tooltip_hides_while_its_trigger_is_clipped(cx: &mut TestAppContext) {
    let top = Rc::new(std::cell::Cell::new(0.));
    let drawn = top.clone();
    let ((target, state), _, ref mut cx) = host(
        cx,
        |window, cx| {
            let state = cx.new(|cx| PopoverState::new(window, cx));
            (cx.focus_handle(), state)
        },
        move |(target, state), _, _| {
            let trigger = div().size(px(20.)).track_focus(target);
            let tooltip = kv_tooltip("tip", [("Key", "Value")], trigger);
            let clip = place(80., 100., 100., 40.).overflow_hidden();
            div()
                .size_full()
                .child(popover_anchor(state, div().size(px(20.))))
                .child(anchored_popover(state, div().size(px(20.))))
                .child(clip.child(place(0., drawn.get(), 50., 20.).child(tooltip)))
        },
    );
    cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
    cx.run_until_parked_with_frame();
    cx.move_focus(&target);
    assert!(cx.shows(PANEL));
    top.set(100.);
    cx.redraw();
    assert!(!cx.shows(PANEL));
    top.set(0.);
    cx.redraw();
    assert!(cx.shows(PANEL));
    top.set(100.);
    cx.redraw();
    // Escape goes to the popover, since the tooltip is out of view.
    cx.press("escape");
    assert!(!state.read_with(cx, |state, _| state.is_open()));
}

#[gpui::test]
fn extra_content_without_anything_to_show_opens_no_panel(cx: &mut TestAppContext) {
    for (rows, content) in [(false, false), (false, true), (true, false)] {
        let mut cx = cx.new_app();
        let (_, _, ref mut cx) = host(
            &mut cx,
            |_, _| (),
            move |_, _, _| {
                let entries = ROWS.into_iter().filter(move |_| rows);
                let tip = kv_tooltip("quote", entries, target());
                let extra = move |_: &mut Window, _: &mut App| {
                    content.then(|| div().size(px(20.)).into_any_element())
                };
                place(100., 100., 100., 30.).child(tip.extra(extra))
            },
        );
        cx.move_to(120., 110.);
        assert_eq!(cx.shows(PANEL), rows || content, "{rows}, {content}");
        let line = "kv-tooltip-separator";
        assert!(!cx.shows(line), "{rows}, {content}");
    }
}

#[gpui::test]
fn a_popover_opened_later_hides_the_tooltip(cx: &mut TestAppContext) {
    let (state, _, ref mut cx) = host(
        cx,
        |window, cx| cx.new(|cx| PopoverState::new(window, cx)),
        |state, _, _| {
            div()
                .child(place(500., 100., 50., 30.).child(popover_anchor(state, target())))
                .child(anchored_popover(state, div().size(px(50.))))
                .child(place(100., 100., 100., 30.).child(quote("quote")))
        },
    );
    cx.move_to(120., 110.);
    assert!(cx.shows(PANEL));
    cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
    cx.settle();
    assert!(!cx.shows(PANEL));

    // A tooltip that appears while the popover stays open is the newer one.
    cx.move_to(300., 300.);
    cx.move_to(120., 110.);
    assert!(cx.shows(PANEL));
}

#[gpui::test]
fn a_popover_opened_from_a_tooltip_leaves_it_visible(cx: &mut TestAppContext) {
    for mounted_while_closed in [true, false] {
        let mut cx = cx.new_app();
        let (state, _, ref mut cx) = host(
            &mut cx,
            |window, cx| cx.new(|cx| PopoverState::new(window, cx)),
            move |state, _, _| {
                let state = state.clone();
                let quote = quote("quote").interactive().extra(move |_, cx| {
                    let mounted = mounted_while_closed || state.read(cx).is_open();
                    let inner = div().debug_selector(|| "inner".into()).size(px(50.));
                    let popover = mounted.then(|| anchored_popover(&state, inner));
                    let anchor = popover_anchor(&state, target());
                    Some(div().child(anchor).children(popover).into_any_element())
                });
                div().child(place(100., 100., 100., 30.).child(quote))
            },
        );
        cx.move_to(120., 110.);
        cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
        cx.run_until_parked_with_frame();
        cx.redraw();
        assert!(cx.shows("inner"), "{mounted_while_closed}");
        assert!(cx.shows(PANEL), "{mounted_while_closed}");
    }
}

/// Unlike a popover, a menu stays open when its view moves to another window.
#[gpui::test]
fn a_menu_from_another_window_hides_the_tooltip(cx: &mut TestAppContext) {
    for menu_first in [true, false] {
        let mut cx = cx.new_app();
        let mut other = cx.clone();
        let moved = Rc::new(std::cell::Cell::new(false));
        let stays = moved.clone();
        let (menu, _, ref mut first) = host(
            &mut cx,
            |window, cx| cx.new(|cx| ContextMenu::new(window, cx)),
            move |menu, _, _| div().children((!stays.get()).then(|| menu.clone())),
        );
        let options = ContextMenuOptions::new([MenuItem::new("Copy", |_, _| {}).into()]);
        first.update(|window, cx| {
            menu.update(cx, |menu, cx| {
                menu.open(at(300., 300.), options, window, cx)
            })
        });
        first.run_until_parked_with_frame();
        assert!(first.shows("menu-Copy"), "{menu_first}");
        let (_, _, ref mut second) = host(&mut other, |_, _| (), {
            let moved = moved.clone();
            move |_, _, _| {
                let menu = || moved.get().then(|| menu.clone());
                div()
                    .children(menu().filter(|_| menu_first))
                    .child(place(100., 100., 100., 30.).child(quote("quote")))
                    .children(menu().filter(|_| !menu_first))
            }
        });
        second.move_to(120., 110.);
        assert!(second.shows(PANEL), "{menu_first}");
        moved.set(true);
        second.redraw();
        second.run_until_parked_with_frame();
        assert!(second.shows("menu-Copy"), "{menu_first}");
        assert!(!second.shows(PANEL), "{menu_first}");
    }
}

#[gpui::test]
fn a_popover_hides_the_tooltip_only_once_it_appears(cx: &mut TestAppContext) {
    let ((state, clipped), _, ref mut cx) = host(
        cx,
        |window, cx| {
            let state = cx.new(|cx| PopoverState::new(window, cx));
            (state, Rc::new(std::cell::Cell::new(true)))
        },
        |(state, clipped), _, _| {
            let top = if clipped.get() { 100. } else { 0. };
            let anchor = place(0., top, 50., 30.).child(popover_anchor(state, target()));
            div()
                .child(place(500., 100., 50., 30.).overflow_hidden().child(anchor))
                .child(anchored_popover(state, div().size(px(50.))))
                .child(place(100., 100., 100., 30.).child(quote("quote")))
        },
    );
    cx.move_to(120., 110.);
    cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
    cx.run_until_parked_with_frame();
    cx.redraw();
    assert!(state.read_with(cx, |state, _| state.is_open()));
    assert!(cx.shows(PANEL));

    clipped.set(false);
    cx.redraw();
    cx.run_until_parked_with_frame();
    assert!(!cx.shows(PANEL));
}

#[gpui::test]
fn focus_scrolled_hide_on_scroll_tooltip_stays_open_until_scrolled(cx: &mut TestAppContext) {
    use cujuju_ui::hooks::FocusScrollExt;
    gpui::actions!(tooltip_scroll_test, [TabNext]);

    cx.update(|cx| cx.bind_keys([gpui::KeyBinding::new("tab", TabNext, None)]));
    let (_, _, ref mut cx) = host(
        cx,
        |window, cx| {
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            (focus, gpui::ScrollHandle::new())
        },
        |(focus, scroll), _, _| {
            div()
                .track_focus(focus)
                .on_action(|_: &TabNext, window, cx| window.focus_next(cx))
                .child(
                    place(80., 80., 180., 60.)
                        .id("list")
                        .debug_selector(|| "list".into())
                        .overflow_y_scroll()
                        .track_scroll(scroll)
                        .children((1..=6usize).map(|index| {
                            kv_tooltip(
                                ("row", index),
                                [("Row", index.to_string())],
                                div()
                                    .debug_selector(move || format!("row-{index}"))
                                    .h(px(30.))
                                    .child(format!("Row {index}")),
                            )
                            .focusable()
                            .hide_on_scroll()
                        }))
                        .follow_focus(scroll),
                )
        },
    );

    let list = cx.bounds("list");
    let before = cx.bounds("row-6");
    assert!(before.bottom() > list.bottom());
    assert!(!cx.shows(PANEL));

    for _ in 0..6 {
        cx.simulate_keystrokes("tab");
        cx.run_until_parked_with_frame();
    }
    let after = cx.bounds("row-6");
    assert!(after.top() >= list.top() && after.bottom() <= list.bottom());
    assert!(cx.shows(PANEL));

    // A subsequent user scroll still hides the tooltip.
    cx.wheel(after.center(), 10.);
    assert!(!cx.shows(PANEL));
}

#[gpui::test]
fn focus_scrolled_interactive_tooltip_anchors_at_scrolled_position(cx: &mut TestAppContext) {
    use cujuju_ui::hooks::FocusScrollExt;
    gpui::actions!(tooltip_interactive_scroll_test, [TabNext]);

    cx.update(|cx| cx.bind_keys([gpui::KeyBinding::new("tab", TabNext, None)]));
    let (_, _, ref mut cx) = host(
        cx,
        |window, cx| {
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            (focus, gpui::ScrollHandle::new())
        },
        |(focus, scroll), _, _| {
            div()
                .track_focus(focus)
                .on_action(|_: &TabNext, window, cx| window.focus_next(cx))
                .child(
                    place(80., 80., 220., 80.)
                        .id("list")
                        .debug_selector(|| "list".into())
                        .overflow_y_scroll()
                        .track_scroll(scroll)
                        .child(div().h(px(240.)))
                        .child(
                            kv_tooltip(
                                "tip",
                                ROWS,
                                div()
                                    .debug_selector(|| "trigger".into())
                                    .h(px(30.))
                                    .child("Trigger"),
                            )
                            .placement(TooltipPlacement::BelowStart)
                            .focusable()
                            .interactive(),
                        )
                        .follow_focus(scroll),
                )
        },
    );

    let list = cx.bounds("list");
    assert!(cx.bounds("trigger").bottom() > list.bottom());

    cx.simulate_keystrokes("tab");
    cx.run_until_parked_with_frame();

    let trigger = cx.bounds("trigger");
    assert!(trigger.top() >= list.top() && trigger.bottom() <= list.bottom());
    let panel = cx.bounds(PANEL);
    // Panel must sit right below the post-scroll trigger (with 4px anchor gap), not at y > 300.
    assert_eq!(panel.top(), trigger.bottom() + px(4.));
}

#[gpui::test]
fn styled_tooltips_clamp_using_their_rendered_width(cx: &mut TestAppContext) {
    use cujuju_ui::tooltip::TooltipStyle;
    let mut cx = single(cx, |tip| {
        tip.with_style(TooltipStyle {
            panel: gpui::StyleRefinement::default().w(px(225.)),
            ..Default::default()
        })
    });
    cx.simulate_resize(size(px(300.), px(300.)));
    cx.move_to(180., 110.);
    let panel = cx.bounds(PANEL);
    assert_eq!(panel.size.width, px(225.));
    assert!(panel.right() <= px(300.));
}
