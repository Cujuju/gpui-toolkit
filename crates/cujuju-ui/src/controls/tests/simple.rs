use super::*;
use crate::alert_dialog::{AlertDialog, AlertDialogOptions};
use crate::controls::*;
use cujuju_core::{TriState, chips::ChipMode, collapsible::CollapsibleState};
use gpui::Entity;

type Events = Log<String>;

#[gpui::test]
fn chips_follow_their_mode_and_ignore_input_when_disabled(cx: &mut TestAppContext) {
    let (view, ref mut cx) = open(cx, Events::default(), |log, _, _| {
        let chip = |id: &'static str, state| {
            let log = log.clone();
            tri_state_chip(id, id, state, move |next, _, _| {
                log.push(format!("{id} {next:?}"))
            })
            .debug_selector(move || id.into())
        };
        let indicators = [
            ChipIndicator::Glyph,
            ChipIndicator::Strike,
            ChipIndicator::Cut,
            ChipIndicator::Hatch,
            ChipIndicator::Marks,
            ChipIndicator::Badge,
            ChipIndicator::Rail,
            ChipIndicator::Tint,
        ];
        div()
            .child(chip("disabled", TriState::Included).disabled(true))
            .child(chip("multi", TriState::Included).mode(ChipMode::Multi))
            .child(chip("reverse", TriState::Unselected).cycle_with(|_| TriState::Excluded))
            .children(
                indicators
                    .into_iter()
                    .enumerate()
                    .map(|(index, indicator)| {
                        tri_state_chip(("look", index), "Look", TriState::Excluded, |_, _, _| {})
                            .indicator(indicator)
                    }),
            )
            .into_any_element()
    });
    let log = view.read_with(cx, |view, _| view.state.clone());
    for name in ["disabled", "multi", "reverse"] {
        click(cx, name);
    }
    assert_eq!(log.take(), ["multi Unselected", "reverse Excluded"]);
    // The disabled chip is not a tab stop.
    cx.update(|window, cx| window.blur(cx));
    focus_next(cx);
    press(cx, "space");
    assert_eq!(log.take(), ["multi Unselected"]);
}

#[gpui::test]
fn a_glyph_chip_keeps_its_width_in_every_state(cx: &mut TestAppContext) {
    let (_, ref mut cx) = open(cx, (), |(), _, _| {
        let states = [TriState::Unselected, TriState::Included, TriState::Excluded];
        let chips = states.into_iter().zip(["neutral", "included", "excluded"]);
        div()
            .flex()
            .flex_col()
            .items_start()
            .children(chips.map(|(state, name)| {
                tri_state_chip(name, "Price", state, |_, _, _| {})
                    .indicator(ChipIndicator::Glyph)
                    .debug_selector(move || name.into())
            }))
            .into_any_element()
    });
    let width = |cx: &mut VisualTestContext, name| cx.debug_bounds(name).unwrap().size.width;
    let neutral = width(cx, "neutral");
    assert_eq!(width(cx, "included"), neutral);
    assert_eq!(width(cx, "excluded"), neutral);
}

#[gpui::test]
fn toggles_take_space_but_not_enter(cx: &mut TestAppContext) {
    let (view, ref mut cx) = open(cx, Events::default(), |log, _, _| {
        let toggle = |id: &'static str| {
            let log = log.clone();
            pill_toggle(id, id, false, move |_, _| log.push(id.into()))
                .debug_selector(move || id.into())
        };
        div()
            .flex()
            .gap_2()
            .child(toggle("plain"))
            .child(toggle("readonly").read_only(true))
            .child(toggle("loading").loading(true))
            .child(toggle("disabled").disabled(true))
            .child(
                toggle("mixed")
                    .indeterminate(true)
                    .press_effect(PressEffect::Scale),
            )
            .child(toggle("eye").appearance(ToggleAppearance::Eye))
            .into_any_element()
    });
    let log = view.read_with(cx, |view, _| view.state.clone());
    for name in ["plain", "readonly", "loading", "disabled", "mixed", "eye"] {
        click(cx, name);
    }
    assert_eq!(log.take(), ["plain", "mixed", "eye"]);
    // The disabled toggle is skipped by Tab; read-only and loading ones are not.
    let expected: [&[&str]; 5] = [&["plain"], &[], &[], &["mixed"], &["eye"]];
    for expected in expected {
        focus_next(cx);
        press(cx, "enter");
        assert!(log.take().is_empty());
        press(cx, "space");
        assert_eq!(log.take(), expected);
    }
}

#[gpui::test]
fn a_toggle_slides_and_reduced_motion_jumps(cx: &mut TestAppContext) {
    let (view, ref mut cx) = open(cx, false, |on, _, _| {
        let dot = div().size_full().debug_selector(|| "dot".into());
        pill_toggle("slide", "Slide", *on, |_, _| {})
            .icons(dot, div().size_full().debug_selector(|| "dot".into()))
            .into_any_element()
    });
    let flip = |cx: &mut VisualTestContext| {
        view.update(cx, |view, cx| {
            view.state = !view.state;
            cx.notify();
        });
        cx.run_until_parked_with_frame();
    };
    let left = |cx: &mut VisualTestContext| cx.debug_bounds("dot").unwrap().left();
    let off = left(cx);
    flip(cx);
    assert_eq!(left(cx), off);
    frame(cx, Duration::from_millis(75));
    assert_eq!(left(cx), off + px(7.));
    frame(cx, Duration::from_millis(75));
    assert_eq!(left(cx), off + px(14.));
    cx.update(|_, cx| cx.set_reduce_motion(true));
    flip(cx);
    assert_eq!(left(cx), off);
}

fn ranges(
    state: &(&'static str, Events),
    _: &mut Window,
    cx: &mut Context<Harness<(&'static str, Events)>>,
) -> AnyElement {
    let options = ["1D", "1W", "1M", "1Y"].map(|name| {
        let button = seg_button(name, name).disabled(name == "1W").title(name);
        (name, button)
    });
    let selected = options.map(|(name, button)| {
        (
            name,
            div().debug_selector(move || name.into()).child(name),
            button,
        )
    });
    seg_group("ranges", "Range")
        .role(SegRole::Radio)
        .options(
            &state.0,
            selected.map(|(name, content, button)| (name, button.content(content))),
            cx.listener(|view, name: &&'static str, _, cx| {
                view.state.0 = name;
                view.state.1.push((*name).to_owned());
                cx.notify();
            }),
        )
        .into_any_element()
}

#[gpui::test]
fn radio_segments_share_one_tab_stop_and_follow_arrows(cx: &mut TestAppContext) {
    let (view, ref mut cx) = open(cx, ("1M", Events::default()), ranges);
    let log = view.read_with(cx, |view, _| view.state.1.clone());
    click(cx, "1M");
    click(cx, "1W");
    assert_eq!(log.take(), ["1M"]);
    cx.update(|window, cx| window.blur(cx));
    focus_next(cx);
    for (key, expected) in [
        ("left", "1D"),
        ("left", "1Y"),
        ("right", "1D"),
        ("right", "1M"),
    ] {
        press(cx, key);
        assert_eq!(log.take(), [expected]);
    }
    let focused = cx.update(|window, cx| window.focused(cx));
    focus_next(cx);
    assert_eq!(cx.update(|window, cx| window.focused(cx)), focused);
    cx.update(|_, cx| rtl(cx));
    cx.run_until_parked_with_frame();
    press(cx, "left");
    assert_eq!(log.take(), ["1Y"]);
}

#[gpui::test]
fn joined_segments_keep_their_width_when_the_selection_moves(cx: &mut TestAppContext) {
    let (_, ref mut cx) = open(cx, ("1D", Events::default()), |state, window, cx| {
        let group = ranges(state, window, cx);
        div()
            .flex()
            .child(div().debug_selector(|| "group".into()).child(group))
            .into_any_element()
    });
    let width = |cx: &mut VisualTestContext| cx.debug_bounds("group").unwrap().size.width;
    let before = width(cx);
    for name in ["1M", "1Y"] {
        click(cx, name);
        assert_eq!(width(cx), before, "{name}");
    }
}

struct Section {
    state: Entity<CollapsibleState>,
    force: Option<bool>,
    log: Events,
}

#[gpui::test]
fn sections_open_by_hand_or_by_force(cx: &mut TestAppContext) {
    let state = cx.new(|_| CollapsibleState::new(false, None));
    let section = Section {
        state: state.clone(),
        force: None,
        log: Events::default(),
    };
    let (view, ref mut cx) = open(cx, section, |section, _, _| {
        let (changes, saves) = (section.log.clone(), section.log.clone());
        div()
            .w(px(300.))
            .child(
                collapsible("s", "Filters", |_, _| {
                    div().h(px(50.)).debug_selector(|| "content".into())
                })
                .state(section.state.clone())
                .force_open(section.force)
                .lazy_mount()
                .animated()
                .actions(div().size(px(10.)).debug_selector(|| "action".into()))
                .on_change(move |open, _, _| changes.push(format!("open {open}")))
                .on_persist(move |open, _, _| saves.push(format!("save {open}"))),
            )
            .child(div().size(px(10.)).debug_selector(|| "below".into()))
            .into_any_element()
    });
    let log = view.read_with(cx, |view, _| view.state.log.clone());
    let force = |cx: &mut VisualTestContext, force| {
        view.update(cx, |view, cx| {
            view.state.force = force;
            cx.notify();
        });
        cx.run_until_parked_with_frame();
    };
    assert!(cx.debug_bounds("content").is_none());
    let closed = center(cx, "below").y;
    click(cx, "action");
    assert!(log.take().is_empty());

    click(cx, "Filters-header");
    assert_eq!(log.take(), ["save true", "open true"]);
    frame(cx, Duration::from_millis(90));
    let halfway = center(cx, "below").y;
    frame(cx, Duration::from_millis(90));
    assert_eq!(center(cx, "below").y, closed + px(50.));
    assert!(halfway > closed && halfway < closed + px(50.));

    force(cx, Some(false));
    assert_eq!(log.take(), ["save false", "open false"]);
    focus_next(cx);
    press(cx, "enter");
    assert_eq!(log.take(), ["save true", "open true"]);
    force(cx, Some(false));
    assert!(log.take().is_empty());
    state.update(cx, |state, cx| {
        state.reset();
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    state.read_with(cx, |state, _| assert!(!state.is_open()));
}

#[gpui::test]
fn a_closing_section_is_inert_and_reduced_motion_skips_it(cx: &mut TestAppContext) {
    let (view, ref mut cx) = open(cx, Events::default(), |log, _, _| {
        let log = log.clone();
        collapsible("s", "Filters", move |_, _| {
            let log = log.clone();
            div()
                .debug_selector(|| "content".into())
                .child(seg_button("child", "Child").on_click(move |_, _| log.push("child".into())))
        })
        .lazy_mount()
        .animated()
        .into_any_element()
    });
    let log = view.read_with(cx, |view, _| view.state.clone());
    let settle = |cx: &mut VisualTestContext| frame(cx, Duration::from_millis(200));
    click(cx, "content");
    press(cx, "enter");
    assert_eq!(log.take(), ["child", "child"]);
    let child = center(cx, "content");
    click(cx, "Filters-header");
    // It is still sliding shut, but no longer takes input.
    assert!(cx.debug_bounds("content").is_some());
    cx.simulate_click(child, Modifiers::none());
    settle(cx);
    assert!(log.take().is_empty() && cx.debug_bounds("content").is_none());
    // The keyboard leaves the content for the header.
    click(cx, "Filters-header");
    settle(cx);
    click(cx, "content");
    log.take();
    let header = center(cx, "Filters-header");
    cx.simulate_mouse_down(header, LEFT, Modifiers::none());
    cx.simulate_mouse_up(header, LEFT, Modifiers::none());
    cx.run_until_parked_with_frame();
    press(cx, "space");
    assert!(log.take().is_empty() && cx.debug_bounds("content").is_some());
    settle(cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    click(cx, "Filters-header");
    assert!(cx.debug_bounds("content").is_none());
}

#[gpui::test]
fn radio_focus_follows_its_segment(cx: &mut TestAppContext) {
    let (view, ref mut cx) = open(cx, (false, Events::default()), |(flipped, log), _, _| {
        let ids = if *flipped { ["b", "a"] } else { ["a", "b"] };
        let log = log.clone();
        seg_group("group", "Group")
            .role(SegRole::Radio)
            .options(
                &"a",
                ids.map(|id| (id, seg_button(id, id))),
                move |id, _, _| log.push(id.to_string()),
            )
            .into_any_element()
    });
    focus_next(cx);
    view.update(cx, |view, cx| {
        view.state.0 = true;
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    press(cx, "space");
    assert_eq!(view.read_with(cx, |view, _| view.state.1.take()), ["a"]);
}

#[gpui::test]
fn a_held_space_toggles_once_and_states_are_announced(cx: &mut TestAppContext) {
    let (view, ref mut cx) = open(cx, Events::default(), |log, _, _| {
        let log = log.clone();
        let mixed = pill_toggle("mixed", "Mixed", false, move |_, _| {
            log.push("toggled".into());
        });
        mixed.indeterminate(true).into_any_element()
    });
    let log = view.read_with(cx, |view, _| view.state.clone());
    focus_next(cx);
    let keystroke = Keystroke::parse("space").unwrap();
    for is_held in [false, true, true] {
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held,
            prefer_character_input: false,
        });
    }
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked_with_frame();
    assert_eq!(log.take().len(), 1);
    let tree = a11y_tree(cx);
    assert!(
        tree.contains("CheckBox") && tree.contains("Mixed"),
        "{tree}"
    );
}

#[gpui::test]
fn closing_content_leaves_the_tab_order_at_once(cx: &mut TestAppContext) {
    let (view, ref mut cx) = open(cx, Events::default(), |log, _, _| {
        let (inner, after) = (log.clone(), log.clone());
        div()
            .child(
                collapsible("s", "Filters", move |_, _| {
                    seg_button("child", "Child").on_click(move |_, _| inner.push("child".into()))
                })
                .animated(),
            )
            .child(seg_button("after", "After").on_click(move |_, _| after.push("after".into())))
            .into_any_element()
    });
    let log = view.read_with(cx, |view, _| view.state.clone());
    focus_next(cx);
    press(cx, "enter");
    focus_next(cx);
    press(cx, "enter");
    assert_eq!(log.take(), ["after"]);
    // It is back in its place as soon as it opens.
    cx.update(|window, cx| window.focus_prev(cx));
    cx.run_until_parked_with_frame();
    press(cx, "enter");
    focus_next(cx);
    press(cx, "enter");
    assert_eq!(log.take(), ["child"]);
}

#[gpui::test]
fn going_backwards_skips_closing_content(cx: &mut TestAppContext) {
    let (view, ref mut cx) = open(cx, Events::default(), |log, _, _| {
        let (inner, after) = (log.clone(), log.clone());
        div()
            .child(
                collapsible("s", "Filters", move |_, _| {
                    seg_button("child", "Child").on_click(move |_, _| inner.push("child".into()))
                })
                .animated(),
            )
            .child(seg_button("after", "After").on_click(move |_, _| after.push("after".into())))
            .into_any_element()
    });
    let log = view.read_with(cx, |view, _| view.state.clone());
    focus_next(cx);
    let before = cx.update(|window, cx| window.focused(cx));
    press(cx, "enter");
    cx.update(|window, cx| window.focus_prev(cx));
    cx.run_until_parked_with_frame();
    assert_ne!(
        before,
        cx.update(|window, cx| window.focused(cx)),
        "still on header"
    );
    press(cx, "enter");
    assert_eq!(log.take(), ["after"]);
}

#[gpui::test]
fn a_section_closed_by_its_owner_returns_focus_to_its_header(cx: &mut TestAppContext) {
    for (keep, animated) in [(true, false), (false, false), (true, true)] {
        let (view, ref mut cx) = open(cx, (None, keep, animated), |state, _, _| {
            let section = collapsible("s", "Filters", |_, _| seg_button("child", "Child"))
                .force_open(state.0)
                .keep_mounted(state.1);
            div()
                .child(if state.2 { section.animated() } else { section })
                .child(seg_button("after", "After"))
                .into_any_element()
        });
        let focused = |cx: &mut VisualTestContext| cx.update(|window, cx| window.focused(cx));
        focus_next(cx);
        let header = focused(cx);
        focus_next(cx);
        assert_ne!(focused(cx), header);
        view.update(cx, |view, cx| {
            view.state.0 = Some(false);
            cx.notify();
        });
        cx.run_until_parked_with_frame();
        assert_eq!(focused(cx), header, "keep {keep}, animated {animated}");
    }
}

#[gpui::test]
fn a_dialog_covers_an_applications_own_segment_hint(cx: &mut TestAppContext) {
    struct Custom;
    impl Render for Custom {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size(px(20.)).debug_selector(|| "custom-hint".into())
        }
    }
    let delay = Duration::from_millis(100);
    cx.update(|cx| {
        cx.set_global(SegTooltips {
            delay,
            build: Rc::new(|_, _, cx| cx.new(|_| Custom).into()),
        });
    });
    let window = cx.add_window(|window, cx| Harness {
        state: cx.new(|cx| AlertDialog::new(window, cx)),
        render: |dialog, _, _| {
            div()
                .child(
                    div()
                        .debug_selector(|| "segment".into())
                        .child(seg_button("child", "Child").title("Details")),
                )
                .child(dialog.clone())
                .into_any_element()
        },
    });
    let dialog = window.read_with(cx, |view, _| view.state.clone()).unwrap();
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked_with_frame();
    let position = center(cx, "segment");
    cx.simulate_mouse_move(position, None, Modifiers::none());
    cx.advance_clock(delay * 2);
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("custom-hint").is_some());
    let options = AlertDialogOptions::new("Continue?");
    cx.update(|window, cx| dialog.update(cx, |dialog, cx| dialog.open(options, window, cx)));
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("custom-hint").is_none());
}

#[gpui::test]
fn segment_styles_follow_the_active_state(cx: &mut TestAppContext) {
    let (view, ref mut cx) = open(cx, false, |active, _, _| {
        div()
            .debug_selector(|| "styled-segment".into())
            .child(
                seg_group("tools", "Tools")
                    .with_style(SegStyle {
                        active: gpui::StyleRefinement::default().h(px(34.)),
                        inactive: gpui::StyleRefinement::default().h(px(24.)),
                        ..Default::default()
                    })
                    .buttons([seg_button("pen", "Pen").active(*active)]),
            )
            .into_any_element()
    });
    assert_eq!(
        cx.debug_bounds("styled-segment").unwrap().size.height,
        px(24.)
    );
    view.update(cx, |view, cx| {
        view.state = true;
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    assert_eq!(
        cx.debug_bounds("styled-segment").unwrap().size.height,
        px(34.)
    );
}

#[gpui::test]
fn an_indicator_leaves_activation_and_accessibility_to_the_row(cx: &mut TestAppContext) {
    let (view, ref mut cx) = open(cx, Events::default(), |log, _, _| {
        let log = log.clone();
        div()
            .id("row")
            .role(gpui::Role::Switch)
            .aria_label("Host switch")
            .aria_toggled(true.into())
            .focusable()
            .tab_stop(true)
            .child(
                pill_indicator("visual", true)
                    .animate_track()
                    .debug_selector(|| "visual".into()),
            )
            .on_click(move |_, _, _| log.push("toggle".into()))
            .into_any_element()
    });
    let log = view.read_with(cx, |view, _| view.state.clone());
    let tree = a11y_tree(cx);
    assert_eq!(
        tree.to_lowercase().matches("\"switch\"").count(),
        1,
        "{tree}"
    );
    focus_next(cx);
    press(cx, "enter");
    press(cx, "space");
    click(cx, "visual");
    assert_eq!(log.take(), ["toggle", "toggle", "toggle"]);
}

#[gpui::test]
fn standalone_segments_accept_host_styles(cx: &mut TestAppContext) {
    let (_, ref mut cx) = open(cx, (), |_, _, _| {
        div()
            .debug_selector(|| "tool-height".into())
            .child(
                seg_button("tool", "Pen")
                    .shortcut("P")
                    .with_style(SegStyle {
                        inactive: gpui::StyleRefinement::default().h(px(36.)),
                        ..Default::default()
                    }),
            )
            .into_any_element()
    });
    assert_eq!(cx.debug_bounds("tool-height").unwrap().size.height, px(36.));
}

#[gpui::test]
fn buttons_keep_host_children_and_gate_activation(cx: &mut TestAppContext) {
    let (view, ref mut cx) = open(cx, Events::default(), |log, _, _| {
        let target = |label: &'static str, disabled| {
            let log = log.clone();
            button_from(div().id(label).tab_index(0).hover(|s| s.underline()), label)
                .disabled(disabled)
                .with_style(ButtonStyle {
                    base: gpui::StyleRefinement::default().h(px(32.)),
                    ..Default::default()
                })
                .on_click(move |_, _, _| log.push(label.into()))
                .into_div()
                .child("Icon")
        };
        div()
            .child(target("Disabled", true))
            .child(target("Enabled", false))
            .into_any_element()
    });
    let log = view.read_with(cx, |v, _| v.state.clone());
    assert_eq!(cx.debug_bounds("Enabled").unwrap().size.height, px(32.));
    click(cx, "Disabled");
    focus_next(cx);
    press(cx, "enter");
    press(cx, "space");
    click(cx, "Enabled");
    assert_eq!(log.take(), ["Enabled", "Enabled", "Enabled"]);
}

#[gpui::test]
fn standalone_radio_and_slider_expose_host_selectors(cx: &mut TestAppContext) {
    let (_, ref mut cx) = open(cx, (), |_, _, _| {
        div()
            .w(px(200.))
            .child(
                seg_button("rect", "Rectangle")
                    .title("Rectangle (R)")
                    .role(SegRole::Radio)
                    .active(true),
            )
            .child(crate::slider::slider(
                "width",
                "Line width",
                1.,
                0. ..=4.,
                |_, _, _| {},
            ))
            .into_any_element()
    });
    assert!(cx.debug_bounds("Rectangle (R)").is_some());
    assert!(cx.debug_bounds("Line width").is_some());
    let tree = a11y_tree(cx);
    assert!(tree.to_lowercase().contains("radio"), "{tree}");
}
