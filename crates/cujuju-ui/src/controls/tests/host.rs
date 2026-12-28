use super::*;
use crate::{
    controls::{ScrollbarStyle, VerticalScrollbar, button, button_from},
    modal::{ModalStyle, modal},
};
use gpui::{FocusHandle, ScrollHandle, StyleRefinement, point};

#[gpui::test]
fn scrollbar_measures_overflow_pages_and_drags_outside(cx: &mut TestAppContext) {
    let scroll = ScrollHandle::new();
    let (view, ref mut cx) = open(cx, (scroll.clone(), true), |(scroll, long), _, _| {
        let style = ScrollbarStyle {
            width: px(20.),
            step: px(30.),
            ..Default::default()
        };
        VerticalScrollbar::new(scroll)
            .with_style(style)
            .wrap(
                "frame",
                div().size(px(200.)),
                div()
                    .id("body")
                    .size_full()
                    .child(div().h(px(if *long { 800. } else { 50. })))
                    .debug_selector(|| "body".into()),
            )
            .into_any_element()
    });
    frame(cx, Duration::ZERO);
    let bar = cx.debug_bounds("vertical-bar").unwrap();
    assert_eq!(bar.size.width, px(20.));
    assert_eq!(cx.debug_bounds("body").unwrap().size.width, px(180.));
    let x = bar.center().x;
    cx.simulate_click(point(x, bar.bottom() - px(5.)), Modifiers::none());
    cx.run_until_parked_with_frame();
    assert_eq!(scroll.offset().y, -px(30.));
    cx.simulate_click(bar.center(), Modifiers::none());
    cx.run_until_parked_with_frame();
    assert_eq!(scroll.offset().y, -px(230.));
    let thumb = center(cx, "vertical-thumb");
    cx.simulate_mouse_down(thumb, MouseButton::Left, Modifiers::none());
    let outside = bar.bottom_right() + point(px(70.), px(70.));
    cx.simulate_mouse_move(outside, MouseButton::Left, Modifiers::none());
    cx.run_until_parked_with_frame();
    assert_eq!(scroll.offset().y, -scroll.max_offset().y);
    cx.simulate_mouse_move(thumb, None, Modifiers::none());
    cx.simulate_mouse_move(thumb, MouseButton::Left, Modifiers::none());
    assert_eq!(scroll.offset().y, -scroll.max_offset().y);
    cx.simulate_mouse_up(thumb, MouseButton::Left, Modifiers::none());
    view.update(cx, |v, cx| {
        v.state.1 = false;
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    frame(cx, Duration::ZERO);
    assert!(cx.debug_bounds("vertical-bar").is_none());
    assert_eq!(cx.debug_bounds("body").unwrap().size.width, px(200.));
}

struct Page {
    open: bool,
    trigger: FocusHandle,
    scope: FocusHandle,
    first: FocusHandle,
    last: FocusHandle,
}

#[gpui::test]
fn modal_cycles_dismisses_and_restores_the_host_trigger(cx: &mut TestAppContext) {
    let page = cx.update(|cx| Page {
        open: false,
        trigger: cx.focus_handle().tab_stop(true),
        scope: cx.focus_handle(),
        first: cx.focus_handle().tab_stop(true),
        last: cx.focus_handle().tab_stop(true),
    });
    let (view, ref mut cx) = open(cx, page, |page, _, cx| {
        let owner = cx.weak_entity();
        let trigger = button_from(div().id("trigger").child("Show"), "Show")
            .on_click(cx.listener(|v, _, _, cx| {
                v.state.open = true;
                cx.notify();
            }))
            .into_div()
            .track_focus(&page.trigger);
        div()
            .child(trigger)
            .when(page.open, |root| {
                let panel = div()
                    .id("panel")
                    .debug_selector(|| "panel".into())
                    .child(
                        button("a", "A")
                            .into_div()
                            .track_focus(&page.first)
                            .child("A"),
                    )
                    .child(
                        button("b", "B")
                            .into_div()
                            .track_focus(&page.last)
                            .child("B"),
                    );
                root.child(
                    modal(
                        "example",
                        "Devices",
                        panel,
                        &page.scope,
                        &page.last,
                        move |_, cx| {
                            owner
                                .update(cx, |v, cx| {
                                    v.state.open = false;
                                    cx.notify();
                                })
                                .unwrap();
                        },
                    )
                    .with_style(ModalStyle {
                        frame: StyleRefinement::default().size(px(200.)),
                        ..Default::default()
                    }),
                )
            })
            .into_any_element()
    });
    let focused = |cx: &mut VisualTestContext, get: fn(&Page) -> &FocusHandle| {
        cx.update(|window, cx| get(&view.read(cx).state).is_focused(window))
    };
    focus_next(cx);
    assert!(focused(cx, |p| &p.trigger));
    press(cx, "enter");
    frame(cx, Duration::ZERO);
    assert!(a11y_tree(cx).contains("Devices"));
    assert!(focused(cx, |p| &p.first));
    cx.update(|window, cx| window.focus(&view.read(cx).state.trigger.clone(), cx));
    cx.run_until_parked_with_frame();
    assert!(
        focused(cx, |p| &p.first),
        "the page cannot take focus through a modal"
    );
    press(cx, "shift-tab");
    assert!(focused(cx, |p| &p.last));
    press(cx, "tab");
    assert!(focused(cx, |p| &p.first));
    press(cx, "tab");
    assert!(focused(cx, |p| &p.last));
    click(cx, "panel");
    assert!(cx.debug_bounds("panel").is_some());
    press(cx, "escape");
    assert!(cx.debug_bounds("panel").is_none());
    assert!(focused(cx, |p| &p.trigger));
    press(cx, "enter");
    frame(cx, Duration::ZERO);
    assert!(focused(cx, |p| &p.first), "before focus switch");
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            window.focus(&view.state.last, cx);
            assert!(view.state.last.is_focused(window));
            view.state.open = false;
            cx.notify();
        });
    });
    cx.run_until_parked_with_frame();
    assert!(
        focused(cx, |p| &p.trigger),
        "owner unmount restores focus from a child"
    );
    press(cx, "enter");
    frame(cx, Duration::ZERO);
    let outside = center(cx, "Show");
    cx.simulate_click(outside, Modifiers::none());
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("panel").is_none());
    assert!(focused(cx, |p| &p.trigger));
}

#[gpui::test]
fn width_dependent_scrollbar_layout_settles(cx: &mut TestAppContext) {
    let (view, ref mut cx) = open(
        cx,
        (ScrollHandle::new(), std::cell::Cell::new(0), 190.),
        |(scroll, renders, height), _, _| {
            renders.set(renders.get() + 1);
            VerticalScrollbar::new(scroll)
                .wrap(
                    "aspect",
                    div().w(px(200.)).h(px(*height)),
                    div()
                        .id("body")
                        .size_full()
                        .debug_selector(|| "viewport".into())
                        .child(div().w_full().aspect_ratio(1.)),
                )
                .into_any_element()
        },
    );
    for _ in 0..6 {
        frame(cx, Duration::ZERO);
    }
    let rendered = view.read_with(cx, |v, _| v.state.1.get());
    for _ in 0..3 {
        frame(cx, Duration::ZERO);
    }
    assert_eq!(rendered, view.read_with(cx, |v, _| v.state.1.get()));
    assert_eq!(cx.debug_bounds("viewport").unwrap().size.width, px(185.));
    assert!(cx.debug_bounds("vertical-bar").is_none());
    view.update(cx, |v, cx| {
        v.state.2 = 220.;
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    frame(cx, Duration::ZERO);
    assert_eq!(cx.debug_bounds("viewport").unwrap().size.width, px(200.));
}

#[gpui::test]
fn modal_restores_focus_on_removal_with_a_retained_middle_control(cx: &mut TestAppContext) {
    let handles = cx.update(|cx| {
        [
            cx.focus_handle().tab_stop(true),
            cx.focus_handle(),
            cx.focus_handle().tab_stop(true),
        ]
    });
    let (view, ref mut cx) = open(
        cx,
        (handles, false),
        |([opener, scope, last], open), _, _| {
            div()
                .child(div().id("opener").track_focus(opener).child("Launch"))
                .when(*open, |page| {
                    page.child(modal(
                        "dialog",
                        "Settings",
                        div()
                            .id("frame")
                            .size(px(200.))
                            .child(button("first", "First").into_div().child("First"))
                            .child(button("middle", "Middle").into_div().child("Middle"))
                            .child(
                                button("last", "Last")
                                    .into_div()
                                    .track_focus(last)
                                    .child("Last"),
                            ),
                        scope,
                        last,
                        |_, _| {},
                    ))
                })
                .into_any_element()
        },
    );
    focus_next(cx);
    view.update(cx, |view, cx| {
        view.state.1 = true;
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    frame(cx, Duration::ZERO);
    let held = cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let previous = window.focused(cx).unwrap();
            window.focus(&view.state.0[1], cx);
            window.focus_next(cx);
            window.focus_next(cx);
            let held = window.focused(cx).unwrap();
            assert!(view.state.0[1].contains_focused(window, cx));
            assert_ne!(held, previous);
            assert_ne!(held, view.state.0[2]);
            view.state.1 = false;
            cx.notify();
            held
        })
    });
    cx.run_until_parked_with_frame();
    assert!(cx.update(|window, cx| view.read(cx).state.0[0].is_focused(window)));
    drop(held);
}
