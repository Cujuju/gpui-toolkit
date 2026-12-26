use crate::*;
use cujuju_ui::{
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
) -> &mut VisualTestContext {
    let (_, _, cx) = host(
        cx,
        |_, _| (),
        move |_, _, _| place(100., 100., 100., 30.).child(configure(quote("quote"))),
    );
    cx
}

#[gpui::test]
fn appears_beside_the_pointer_and_leaves_with_it(cx: &mut TestAppContext) {
    let cx = single(cx, |tip| tip);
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
    let cx = single(cx, |tip| tip.show_delay(Duration::from_millis(300)));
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
    let cx = single(cx, |tip| tip.interactive());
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
    let (inner, _, cx) = host(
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
    let (state, _, cx) = host(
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
    cx.run_until_parked();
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
    let cx = single(cx, |tip| tip.hide_on_pointer_down());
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
    let (value, view, cx) = host(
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
    cx.run_until_parked();
    assert_eq!(cx.bounds(PANEL).size.width, width);
    cx.move_to(400., 400.);
    cx.move_to(120., 110.);
    assert!(cx.bounds(PANEL).size.width > width);
}

#[gpui::test]
fn only_one_tooltip_shows_at_a_time(cx: &mut TestAppContext) {
    let (_, _, cx) = host(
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
    let (_, _, cx) = host(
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
    let (state, _, cx) = host(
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
    cx.run_until_parked();
    cx.move_to(120., 110.);
    assert!(!cx.shows(PANEL));
    cx.update(|window, cx| state.update(cx, |state, cx| state.close(window, cx)));
    cx.move_to(400., 400.);
    cx.move_to(120., 110.);
    assert!(cx.shows(PANEL));
}

#[gpui::test]
fn empty_content_shows_nothing(cx: &mut TestAppContext) {
    let (_, _, cx) = host(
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
    let (_, _, cx) = host(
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
    let (_, _, cx) = host(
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
    let cx = single(cx, |tip| tip.focusable());
    let tree = cx.accessible();
    assert!(tree.contains("Bid: 101.2. Ask: 101.4"), "{tree}");
}
