use super::{surface::GAP, *};
use gpui::{Modifiers, TestAppContext, div, point, px};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

fn input() -> Input {
    Input {
        title: "Saved".into(),
        tone: "info".into(),
        pinnable: true,
        actions: vec![Action {
            id: "retry".into(),
            label: "Retry".into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[gpui::test]
fn paint_ack_hover_tools_and_open_are_distinct(cx: &mut TestAppContext) {
    let (center, cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    let events = Rc::new(RefCell::new(Vec::new()));
    let actions = events.clone();
    let receipt = center.update(cx, |s, cx| {
        cx.subscribe_self(move |_, event: &Event, _| actions.borrow_mut().push(event.clone()))
            .detach();
        s.configure(
            Config {
                reduced_motion: true,
                ..Default::default()
            },
            cx,
        );
        let r = s.show(input(), cx);
        assert_eq!(r.delivered(), None);
        r
    });
    cx.run_until_parked();
    assert_eq!(receipt.delivered(), Some(true));
    let card = cx.debug_bounds("card-1").unwrap().center();
    let action = cx.debug_bounds("action-1-retry").unwrap().center();
    let pin = cx.debug_bounds("pin-1").unwrap().center();
    cx.simulate_mouse_move(card, None, Modifiers::none());
    cx.executor().advance_clock(DEFAULT_VISIBLE);
    cx.run_until_parked();
    center.read_with(cx, |s, _| assert!(s.queue.paused()));
    cx.simulate_click(action, Modifiers::none());
    cx.simulate_click(pin, Modifiers::none());
    cx.simulate_mouse_move(point(px(0.), px(0.)), None, Modifiers::none());
    cx.run_until_parked();
    center.read_with(cx, |s, _| {
        assert!(!s.queue.paused());
        assert!(s.queue.items()[0].notice.pinned);
    });
    assert!(matches!(&events.borrow()[..],[Event::Action(_,a)] if a=="retry"));
    cx.simulate_click(card, Modifiers::none());
    cx.run_until_parked();
    assert!(matches!(
        events.borrow()[..],
        [Event::Action(..), Event::Open(_), Event::Close(_)]
    ));
}

#[gpui::test]
fn custom_parts_only_in_tray_folded_notices_wait_for_paint(cx: &mut TestAppContext) {
    let (center, cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    let part = |name: &'static str| -> Renderer {
        Box::new(move |_, _, _| {
            Some(
                div()
                    .debug_selector(move || name.into())
                    .child(name)
                    .into_any_element(),
            )
        })
    };
    let (a, b) = center.update(cx, |s, cx| {
        s.configure(
            Config {
                tray_visible: 1,
                reduced_motion: true,
                ..Default::default()
            },
            cx,
        );
        s.appearance.renderers.insert(
            "files".into(),
            Parts {
                head: Some(part("head")),
                body: Some(part("body")),
                foot: Some(part("foot")),
            },
        );
        let a = s.show(input(), cx);
        let mut rich = input();
        rich.content = Some(Content {
            kind: "files".into(),
            data: Default::default(),
        });
        rich.tone = "error".into();
        (a, s.show(rich, cx))
    });
    cx.run_until_parked();
    assert_eq!((a.delivered(), b.delivered()), (None, Some(true)));
    for name in ["head", "body", "foot"] {
        assert!(cx.debug_bounds(name).is_some());
    }
    center.update(cx, |s, cx| {
        assert!(s.queue.items()[1].sticky());
        s.configure(
            Config {
                style: Style::Console,
                ..s.queue.config()
            },
            cx,
        );
    });
    cx.run_until_parked();
    assert_eq!(a.delivered(), Some(true));
    assert!(cx.debug_bounds("head").is_none());
    cx.executor().advance_clock(DEFAULT_VISIBLE);
    cx.run_until_parked();
    center.read_with(cx, |s, _| assert_eq!(s.queue.items().len(), 1));
}

#[gpui::test]
fn pending_timeout_before_mount(cx: &mut TestAppContext) {
    let center = cx.new(NoticeCenter::new);
    let receipt = center.update(cx, |s, cx| s.show(input(), cx));
    cx.executor().advance_clock(ACK_TIMEOUT);
    cx.run_until_parked();
    assert_eq!(receipt.delivered(), Some(false));
    center.read_with(cx, |s, _| assert!(s.queue.items().is_empty()));
}

#[gpui::test]
fn popup_warm_close_replay_delivery_off_and_destroy(cx: &mut TestAppContext) {
    let center = cx.new(NoticeCenter::new);
    center.update(cx, |s, cx| {
        s.native = Some(Default::default());
        s.configure(
            Config {
                reduced_motion: true,
                ..Default::default()
            },
            cx,
        );
        s.warm(cx);
        s.warm(cx);
    });
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    let a = center.update(cx, |s, cx| s.show(input(), cx));
    cx.run_until_parked();
    assert_eq!(a.delivered(), Some(true));
    let popup = cx.read(|cx| cx.windows()[0]);
    popup.update(cx, |_, w, _| w.remove_window()).unwrap();
    cx.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));
    let b = center.update(cx, |s, cx| s.show(input(), cx));
    cx.run_until_parked();
    assert_eq!(b.delivered(), Some(true));
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    center.update(cx, |s, cx| {
        assert!(!s.owns(popup, true));
        s.configure(
            Config {
                delivery: Delivery::System,
                ..Default::default()
            },
            cx,
        );
        s.configure(Config::default(), cx);
    });
    cx.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));
    let c = center.update(cx, |s, cx| {
        let c = s.show(input(), cx);
        s.destroy(cx);
        c
    });
    cx.run_until_parked();
    assert_eq!(c.delivered(), Some(false));
    assert!(cx.read(|cx| cx.windows().is_empty()));
}

#[gpui::test]
fn failed_custom_renderer_never_acknowledges(cx: &mut TestAppContext) {
    let (center, cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    let receipt = center.update(cx, |s, cx| {
        s.appearance.renderers.insert(
            "missing".into(),
            Parts {
                body: Some(Box::new(|_, _, _| None)),
                ..Default::default()
            },
        );
        let mut n = input();
        n.content = Some(Content {
            kind: "missing".into(),
            data: Default::default(),
        });
        s.show(n, cx)
    });
    cx.run_until_parked();
    assert_eq!(receipt.delivered(), None);
    cx.executor().advance_clock(ACK_TIMEOUT);
    cx.run_until_parked();
    assert_eq!(receipt.delivered(), Some(false));
    assert!(cx.debug_bounds("card-1").is_none());
}

#[gpui::test]
fn retiring_hovered_panel_resumes_remaining_timers(cx: &mut TestAppContext) {
    let (center, cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    center.update(cx, |s, cx| {
        s.configure(
            Config {
                reduced_motion: true,
                ..Default::default()
            },
            cx,
        );
        let _a = s.show(input(), cx);
        let _b = s.show(input(), cx);
    });
    cx.run_until_parked();
    let card = cx.debug_bounds("card-2").unwrap().center();
    cx.simulate_mouse_move(card, None, Modifiers::none());
    center.read_with(cx, |s, _| assert!(s.queue.paused()));
    center.update(cx, |s, cx| s.withdraw(Withdraw::Id(2), cx));
    center.read_with(cx, |s, _| assert!(!s.queue.paused()));
    cx.executor().advance_clock(DEFAULT_VISIBLE);
    cx.run_until_parked();
    center.read_with(cx, |s, _| assert!(s.queue.items().is_empty()));
}

#[gpui::test]
fn overflowing_native_stack_follows_placement_changes(cx: &mut TestAppContext) {
    let center = cx.new(NoticeCenter::new);
    let position = |top| {
        Some(Placement {
            top,
            side: Side::Right,
        })
    };
    center.update(cx, |s, cx| {
        s.native = Some(Default::default());
        s.configure(
            Config {
                position: position(false),
                reduced_motion: true,
                ..Default::default()
            },
            cx,
        );
        let height = cx.primary_display().unwrap().visible_bounds().size.height;
        s.appearance.renderers.insert(
            "tall".into(),
            Parts {
                body: Some(Box::new(move |_, _, _| {
                    Some(div().h(height).into_any_element())
                })),
                ..Default::default()
            },
        );
        let mut n = input();
        n.content = Some(Content {
            kind: "tall".into(),
            data: Default::default(),
        });
        let _a = s.show(n, cx);
        let _b = s.show(input(), cx);
    });
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    center.update(cx, |s, cx| {
        assert!(s.scroll.offset().y < px(0.));
        s.configure(
            Config {
                position: position(true),
                ..s.queue.config()
            },
            cx,
        );
    });
    cx.run_until_parked();
    center.read_with(cx, |s, _| assert_eq!(s.scroll.offset().y, px(0.)));
}

#[gpui::test]
fn app_motion_preference_applies_before_configuration(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (center, cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    let r = center.update(cx, |s, cx| s.show(input(), cx));
    cx.run_until_parked();
    assert_eq!(r.delivered(), Some(true));
    center.update(cx, |s, cx| {
        s.clear(cx);
        assert!(s.queue.items().is_empty());
    });
}

#[gpui::test]
fn native_empty_custom_card_releases_space_restores_and_keeps_undelivered_timeout(
    cx: &mut TestAppContext,
) {
    let visible = Rc::new(Cell::new(true));
    let show_body = visible.clone();
    let center = cx.new(NoticeCenter::new);
    let sticky_input = || Input {
        tone: "error".into(),
        ..input()
    };
    let (a, b, c) = center.update(cx, |s, cx| {
        s.native = Some(Default::default());
        s.configure(
            Config {
                position: Some(Placement {
                    top: false,
                    side: Side::Right,
                }),
                reduced_motion: true,
                ..Default::default()
            },
            cx,
        );
        s.appearance.renderers.insert(
            "live".into(),
            Parts {
                body: Some(Box::new(move |_, _, _| {
                    show_body
                        .get()
                        .then(|| div().h(px(120.)).into_any_element())
                })),
                ..Default::default()
            },
        );
        s.appearance.renderers.insert(
            "never".into(),
            Parts {
                body: Some(Box::new(|_, _, _| None)),
                ..Default::default()
            },
        );
        let a = s.show(sticky_input(), cx);
        let mut custom = sticky_input();
        custom.content = Some(Content {
            kind: "live".into(),
            data: Default::default(),
        });
        let b = s.show(custom, cx);
        let c = s.show(sticky_input(), cx);
        (a, b, c)
    });
    cx.run_until_parked();
    assert_eq!(
        (a.delivered(), b.delivered(), c.delivered()),
        (Some(true), Some(true), Some(true))
    );
    let slot_bounds = |cx: &mut TestAppContext, id: u64| {
        center.read_with(cx, |s, _| {
            s.native
                .as_ref()
                .and_then(|w| w.slot_bounds(surface::Panel::Card(id)))
        })
    };
    let a_initial = slot_bounds(cx, a.id).unwrap();
    let b_initial = slot_bounds(cx, b.id).unwrap();
    let c_initial = slot_bounds(cx, c.id).unwrap();
    assert_eq!(cx.read(|cx| cx.windows().len()), 3);
    assert_eq!(a_initial.bottom() + px(GAP), b_initial.top());
    assert_eq!(b_initial.bottom() + px(GAP), c_initial.top());

    // Renderer stops returning content: empty card must reserve no space or gap.
    visible.set(false);
    center.update(cx, |s, cx| s.refresh(cx));
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    assert!(slot_bounds(cx, b.id).is_none());
    let a_hidden = slot_bounds(cx, a.id).unwrap();
    let c_hidden = slot_bounds(cx, c.id).unwrap();
    assert_eq!(a_hidden.bottom() + px(GAP), c_hidden.top());

    // Undelivered custom notice that returns None reserves no space and still times out.
    let d = center.update(cx, |s, cx| {
        let mut missing = input();
        missing.content = Some(Content {
            kind: "never".into(),
            data: Default::default(),
        });
        s.show(missing, cx)
    });
    cx.run_until_parked();
    assert_eq!(d.delivered(), None);
    assert!(slot_bounds(cx, d.id).is_none());
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    cx.executor().advance_clock(ACK_TIMEOUT);
    cx.run_until_parked();
    assert_eq!(d.delivered(), Some(false));
    center.read_with(cx, |s, _| assert_eq!(s.queue.items().len(), 3));

    // Renderer returns content again: card comes back with its measured height and siblings reflow.
    visible.set(true);
    center.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 3);
    let a_restored = slot_bounds(cx, a.id).unwrap();
    let b_restored = slot_bounds(cx, b.id).unwrap();
    let c_restored = slot_bounds(cx, c.id).unwrap();
    assert_eq!(b_restored.size.height, b_initial.size.height);
    assert_eq!(a_restored.bottom() + px(GAP), b_restored.top());
    assert_eq!(b_restored.bottom() + px(GAP), c_restored.top());
}

#[gpui::test]
fn native_empty_custom_card_exits_overflow_and_restores_without_other_windows(
    cx: &mut TestAppContext,
) {
    let visible = Rc::new(Cell::new(true));
    let show_body = visible.clone();
    let center = cx.new(NoticeCenter::new);
    let (a, b) = center.update(cx, |s, cx| {
        s.native = Some(Default::default());
        s.configure(
            Config {
                reduced_motion: true,
                ..Default::default()
            },
            cx,
        );
        let tall = cx.primary_display().unwrap().visible_bounds().size.height;
        s.appearance.renderers.insert(
            "tall-live".into(),
            Parts {
                body: Some(Box::new(move |_, w, _| {
                    (show_body.get() && w.viewport_size().width > px(1.))
                        .then(|| div().h(tall).into_any_element())
                })),
                ..Default::default()
            },
        );
        let mut custom = Input {
            tone: "error".into(),
            ..input()
        };
        custom.content = Some(Content {
            kind: "tall-live".into(),
            data: Default::default(),
        });
        let a = s.show(custom, cx);
        let b = s.show(
            Input {
                tone: "error".into(),
                ..input()
            },
            cx,
        );
        (a, b)
    });
    cx.run_until_parked();
    assert_eq!((a.delivered(), b.delivered()), (Some(true), Some(true)));
    // Tall custom card overflows into a single Panel::Stack popup.
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    center.read_with(cx, |s, _| {
        assert!(
            s.native
                .as_ref()
                .unwrap()
                .slot_bounds(surface::Panel::Stack)
                .is_some()
        );
    });

    // When the tall card returns None, overflow clears and sibling b gets its own popup.
    visible.set(false);
    center.update(cx, |s, cx| s.refresh(cx));
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    center.read_with(cx, |s, _| {
        let native = s.native.as_ref().unwrap();
        assert!(native.slot_bounds(surface::Panel::Stack).is_none());
        assert!(native.slot_bounds(surface::Panel::Card(b.id)).is_some());
    });

    // Withdraw sibling b so zero windows remain, then restore a with no other windows open.
    center.update(cx, |s, cx| s.withdraw(Withdraw::Id(b.id), cx));
    cx.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));

    visible.set(true);
    center.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    center.read_with(cx, |s, _| {
        assert!(
            s.native
                .as_ref()
                .unwrap()
                .slot_bounds(surface::Panel::Stack)
                .is_some()
        );
    });
}

#[gpui::test]
fn native_empty_custom_card_restores_with_default_motion_and_card_viewport_width(
    cx: &mut TestAppContext,
) {
    let center = cx.new(NoticeCenter::new);
    let ready = Rc::new(Cell::new(false));
    let shown = ready.clone();
    let calls = Rc::new(Cell::new(0usize));
    let count = calls.clone();
    let receipt = center.update(cx, |s, cx| {
        s.native = Some(Default::default());
        // Keep default motion enabled so card() calls request_animation_frame() during render.
        s.appearance.renderers.insert(
            "width-aware".into(),
            Parts {
                body: Some(Box::new(move |_, w, _| {
                    count.set(count.get() + 1);
                    (shown.get() && w.viewport_size().width > px(1.))
                        .then(|| div().h(px(45.)).into_any_element())
                })),
                ..Default::default()
            },
        );
        let mut item = input();
        item.content = Some(Content {
            kind: "width-aware".into(),
            data: Default::default(),
        });
        s.show(item, cx)
    });
    cx.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));
    assert_eq!(receipt.delivered(), None);
    // Permanent None must not trigger an immediate redundant probe.
    assert_eq!(calls.get(), 1);

    // Restoring with default motion and a width-checked renderer must run in a valid render pass.
    ready.set(true);
    center.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    assert_eq!(receipt.delivered(), Some(true));
}

#[gpui::test]
fn native_permanent_none_custom_card_does_not_loop_on_narrow_viewport(cx: &mut TestAppContext) {
    let center = cx.new(NoticeCenter::new);
    let calls = Rc::new(Cell::new(0usize));
    let count = calls.clone();
    let receipt = center.update(cx, |s, cx| {
        s.native = Some(Default::default());
        s.appearance.renderers.insert(
            "narrow-only".into(),
            Parts {
                body: Some(Box::new(move |_, w, _| {
                    count.set(count.get() + 1);
                    assert!(count.get() < 10, "renderer loop");
                    (w.viewport_size().width <= px(1.)).then(|| div().h(px(45.)).into_any_element())
                })),
                ..Default::default()
            },
        );
        let mut item = input();
        item.content = Some(Content {
            kind: "narrow-only".into(),
            data: Default::default(),
        });
        s.show(item, cx)
    });
    cx.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));
    assert_eq!(calls.get(), 1);

    // Notifying while still permanently None probes once at card width and stays closed.
    center.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));
    assert_eq!(calls.get(), 2);

    cx.executor().advance_clock(ACK_TIMEOUT);
    cx.run_until_parked();
    assert_eq!(receipt.delivered(), Some(false));
    assert_eq!(calls.get(), 2);
}

#[gpui::test]
fn native_overflow_swap_does_not_strand_restored_custom_card(cx: &mut TestAppContext) {
    let show_a = Rc::new(Cell::new(false));
    let show_b = Rc::new(Cell::new(true));
    let a_flag = show_a.clone();
    let b_flag = show_b.clone();
    let center = cx.new(NoticeCenter::new);
    let (a, b) = center.update(cx, |s, cx| {
        s.native = Some(Default::default());
        s.configure(
            Config {
                reduced_motion: true,
                ..Default::default()
            },
            cx,
        );
        let tall = cx.primary_display().unwrap().visible_bounds().size.height;
        s.appearance.renderers.insert(
            "swap-a".into(),
            Parts {
                body: Some(Box::new(move |_, _, _| {
                    a_flag.get().then(|| div().h(px(90.)).into_any_element())
                })),
                ..Default::default()
            },
        );
        s.appearance.renderers.insert(
            "swap-b".into(),
            Parts {
                body: Some(Box::new(move |_, _, _| {
                    b_flag.get().then(|| div().h(tall).into_any_element())
                })),
                ..Default::default()
            },
        );
        let mut na = Input {
            tone: "error".into(),
            ..input()
        };
        na.content = Some(Content {
            kind: "swap-a".into(),
            data: Default::default(),
        });
        let mut nb = Input {
            tone: "error".into(),
            ..input()
        };
        nb.content = Some(Content {
            kind: "swap-b".into(),
            data: Default::default(),
        });
        (s.show(na, cx), s.show(nb, cx))
    });
    cx.run_until_parked();
    // B overflows into Panel::Stack while A is empty.
    assert_eq!((a.delivered(), b.delivered()), (None, Some(true)));
    center.read_with(cx, |s, _| {
        assert!(
            s.native
                .as_ref()
                .unwrap()
                .slot_bounds(surface::Panel::Stack)
                .is_some()
        );
    });

    // Swap in one notification: A starts rendering while B stops rendering.
    show_a.set(true);
    show_b.set(false);
    center.update(cx, |s, cx| s.refresh(cx));
    cx.run_until_parked();

    // A must not be stranded when B closes Panel::Stack; A opens its own popup and delivers.
    assert_eq!(a.delivered(), Some(true));
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    center.read_with(cx, |s, _| {
        let native = s.native.as_ref().unwrap();
        assert!(native.slot_bounds(surface::Panel::Card(a.id)).is_some());
        assert!(native.slot_bounds(surface::Panel::Card(b.id)).is_none());
        assert!(native.slot_bounds(surface::Panel::Stack).is_none());
    });
}
