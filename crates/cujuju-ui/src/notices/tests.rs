use super::{surface::GAP, *};
use gpui::{
    Entity, FileDropEvent, Modifiers, MouseExitEvent, Pixels, Point, TestAppContext,
    VisualTestContext, WindowVisibility, canvas, div, point, px,
};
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
    let (center, ref mut cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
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
    cx.run_until_parked_with_frame();
    assert_eq!(receipt.delivered(), Some(true));
    let card = cx.debug_bounds("card-1").unwrap().center();
    let action = cx.debug_bounds("action-1-retry").unwrap().center();
    let pin = cx.debug_bounds("pin-1").unwrap().center();
    cx.simulate_mouse_move(card, None, Modifiers::none());
    cx.advance_clock(DEFAULT_VISIBLE);
    cx.run_until_parked_with_frame();
    center.read_with(cx, |s, _| assert!(s.queue.paused()));
    cx.simulate_click(action, Modifiers::none());
    cx.simulate_click(pin, Modifiers::none());
    cx.simulate_mouse_move(point(px(0.), px(0.)), None, Modifiers::none());
    cx.run_until_parked_with_frame();
    center.read_with(cx, |s, _| {
        assert!(!s.queue.paused());
        assert!(s.queue.items()[0].notice.pinned);
    });
    assert!(matches!(&events.borrow()[..],[Event::Action(_,a)] if a=="retry"));
    cx.simulate_click(card, Modifiers::none());
    cx.run_until_parked_with_frame();
    assert!(matches!(
        events.borrow()[..],
        [Event::Action(..), Event::Open(_), Event::Close(_)]
    ));
}

#[gpui::test]
fn custom_parts_only_in_tray_folded_notices_wait_for_paint(cx: &mut TestAppContext) {
    let (center, ref mut cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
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
    cx.run_until_parked_with_frame();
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
    cx.run_until_parked_with_frame();
    assert_eq!(a.delivered(), Some(true));
    assert!(cx.debug_bounds("head").is_none());
    cx.advance_clock(DEFAULT_VISIBLE);
    cx.run_until_parked_with_frame();
    center.read_with(cx, |s, _| assert_eq!(s.queue.items().len(), 1));
}

#[gpui::test]
fn pending_timeout_before_mount(cx: &mut TestAppContext) {
    let center = cx.new(NoticeCenter::new);
    let receipt = center.update(cx, |s, cx| s.show(input(), cx));
    cx.advance_clock(ACK_TIMEOUT);
    cx.run_until_parked_with_frame();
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
    cx.run_until_parked_with_frame();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    let a = center.update(cx, |s, cx| s.show(input(), cx));
    cx.run_until_parked_with_frame();
    assert_eq!(a.delivered(), Some(true));
    let popup = cx.read(|cx| cx.windows()[0]);
    popup.update(cx, |_, w, _| w.remove_window()).unwrap();
    cx.run_until_parked_with_frame();
    assert!(cx.read(|cx| cx.windows().is_empty()));
    let b = center.update(cx, |s, cx| s.show(input(), cx));
    cx.run_until_parked_with_frame();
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
    cx.run_until_parked_with_frame();
    assert!(cx.read(|cx| cx.windows().is_empty()));
    let c = center.update(cx, |s, cx| {
        let c = s.show(input(), cx);
        s.destroy(cx);
        c
    });
    cx.run_until_parked_with_frame();
    assert_eq!(c.delivered(), Some(false));
    assert!(cx.read(|cx| cx.windows().is_empty()));
}

#[gpui::test]
fn failed_custom_renderer_never_acknowledges(cx: &mut TestAppContext) {
    let (center, ref mut cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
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
    cx.run_until_parked_with_frame();
    assert_eq!(receipt.delivered(), None);
    cx.advance_clock(ACK_TIMEOUT);
    cx.run_until_parked_with_frame();
    assert_eq!(receipt.delivered(), Some(false));
    assert!(cx.debug_bounds("card-1").is_none());
}

/// Two cards at the bottom of the window with the pointer over one of them.
fn hover_one_of_two(
    card: &'static str,
    cx: &mut TestAppContext,
) -> (Entity<NoticeCenter>, VisualTestContext) {
    let (center, mut visual) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    let cx = &mut visual;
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
    cx.run_until_parked_with_frame();
    let card = cx.debug_bounds(card).unwrap().center();
    cx.simulate_mouse_move(card, None, Modifiers::none());
    center.read_with(cx, |s, _| assert!(s.queue.paused()));
    (center, visual)
}

#[gpui::test]
fn retiring_hovered_panel_resumes_remaining_timers(cx: &mut TestAppContext) {
    let (center, ref mut cx) = hover_one_of_two("card-1", cx);
    center.update(cx, |s, cx| s.withdraw(Withdraw::Id(1), cx));
    cx.run_until_parked_with_frame();
    center.read_with(cx, |s, _| assert!(!s.queue.paused()));
    cx.advance_clock(DEFAULT_VISIBLE);
    cx.run_until_parked_with_frame();
    center.read_with(cx, |s, _| assert!(s.queue.items().is_empty()));
}

#[gpui::test]
fn a_card_that_moves_under_the_pointer_pauses(cx: &mut TestAppContext) {
    let (center, ref mut cx) = hover_one_of_two("card-2", cx);
    let place = cx.debug_bounds("card-2").unwrap().center();
    center.update(cx, |s, cx| s.withdraw(Withdraw::Id(2), cx));
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("card-1").unwrap().contains(&place));
    center.read_with(cx, |s, _| assert!(s.queue.paused()));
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
    cx.run_until_parked_with_frame();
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
    cx.run_until_parked_with_frame();
    center.read_with(cx, |s, _| assert_eq!(s.scroll.offset().y, px(0.)));
}

#[gpui::test]
fn app_motion_preference_applies_before_configuration(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (center, ref mut cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    let r = center.update(cx, |s, cx| s.show(input(), cx));
    cx.run_until_parked_with_frame();
    assert_eq!(r.delivered(), Some(true));
    center.update(cx, |s, cx| {
        s.clear(cx);
        assert!(s.queue.items().is_empty());
    });
}

/// Shows a card, then clears it or lets it expire, and reports whether it faded out.
fn fades(center: &Entity<NoticeCenter>, expire: bool, cx: &mut VisualTestContext) -> bool {
    let receipt = center.update(cx, |s, cx| s.show(input(), cx));
    cx.run_until_parked_with_frame();
    assert_eq!(receipt.delivered(), Some(true));
    if expire {
        cx.advance_clock(DEFAULT_VISIBLE);
    } else {
        center.update(cx, |s, cx| s.clear(cx));
    }
    cx.run_until_parked_with_frame();
    let leaving = center.read_with(cx, |s, _| {
        let items = s.queue.items();
        assert!(items.iter().all(|i| i.leaving.is_some()));
        !items.is_empty()
    });
    cx.advance_clock(EXIT);
    cx.run_until_parked_with_frame();
    center.read_with(cx, |s, _| assert!(s.queue.items().is_empty()));
    leaving
}

#[gpui::test]
fn exits_follow_the_live_motion_preference(cx: &mut TestAppContext) {
    let (center, ref mut cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    for reduced in [false, true, false, true] {
        cx.update(|_, cx| cx.set_reduce_motion(reduced));
        for expire in [false, true] {
            assert_eq!(fades(&center, expire, cx), !reduced, "expire {expire}");
        }
        // Hosts edit the current config, which must not turn the preference into a request.
        center.update(cx, |s, cx| s.configure(s.queue.config(), cx));
    }
}

#[gpui::test]
fn preference_change_ends_a_fade_already_running(cx: &mut TestAppContext) {
    let (center, ref mut cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    center.update(cx, |s, cx| _ = s.show(input(), cx));
    cx.run_until_parked_with_frame();
    center.update(cx, |s, cx| {
        s.clear(cx);
        assert_eq!(s.queue.items().len(), 1);
    });
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.run_until_parked_with_frame();
    center.read_with(cx, |s, _| assert!(s.queue.items().is_empty()));
}

#[gpui::test]
fn explicit_suppression_outlives_preference_changes(cx: &mut TestAppContext) {
    let (center, ref mut cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    center.update(cx, |s, cx| {
        s.configure(
            Config {
                reduced_motion: true,
                ..Default::default()
            },
            cx,
        )
    });
    for reduced in [false, true, false] {
        cx.update(|_, cx| cx.set_reduce_motion(reduced));
        assert!(!fades(&center, false, cx));
        assert!(!fades(&center, true, cx));
    }
}

#[gpui::test]
fn key_press_keeps_the_pause_under_a_still_pointer(cx: &mut TestAppContext) {
    let (center, ref mut cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    center.update(cx, |s, cx| {
        // An entering card is still moving under the pointer.
        cx.set_reduce_motion(true);
        _ = s.show(input(), cx);
    });
    cx.run_until_parked_with_frame();
    let card = cx.debug_bounds("card-1").unwrap().center();
    cx.simulate_mouse_move(card, None, Modifiers::none());
    center.read_with(cx, |s, _| assert!(s.queue.paused()));
    cx.simulate_keystrokes("a");
    cx.run_until_parked_with_frame();
    center.read_with(cx, |s, _| assert!(s.queue.paused()));
    cx.advance_clock(DEFAULT_VISIBLE);
    cx.run_until_parked_with_frame();
    center.read_with(cx, |s, _| assert_eq!(s.queue.items().len(), 1));
    cx.simulate_mouse_move(point(px(0.), px(0.)), None, Modifiers::none());
    cx.run_until_parked_with_frame();
    center.read_with(cx, |s, _| assert!(!s.queue.paused()));
}

#[gpui::test]
fn preference_change_ends_a_morph_already_running(cx: &mut TestAppContext) {
    let (center, ref mut cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    center.update(cx, |s, cx| {
        s.configure(
            Config {
                style: Style::Top,
                ..Default::default()
            },
            cx,
        );
        _ = s.show(input(), cx);
    });
    cx.run_until_parked_with_frame();
    center.read_with(cx, |s, _| assert!(s.morph.moving()));
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.run_until_parked_with_frame();
    center.read_with(cx, |s, _| assert!(!s.morph.moving()));
}

#[gpui::test]
fn leaving_the_window_resumes_until_the_pointer_returns(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (center, ref mut cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    center.update(cx, |s, cx| _ = s.show(input(), cx));
    cx.run_until_parked_with_frame();
    let card = cx.debug_bounds("card-1").unwrap().center();
    let paused = |cx: &mut VisualTestContext| center.read_with(cx, |s, _| s.queue.paused());
    cx.simulate_mouse_move(card, None, Modifiers::none());
    assert!(paused(cx));
    cx.simulate_event(MouseExitEvent {
        position: card,
        ..Default::default()
    });
    cx.run_until_parked_with_frame();
    assert!(!paused(cx));
    // GPUI still remembers the last position inside the window when it draws again.
    cx.update(|w, _| w.refresh());
    cx.run_until_parked_with_frame();
    assert!(!paused(cx));
    cx.simulate_mouse_move(card, None, Modifiers::none());
    cx.run_until_parked_with_frame();
    assert!(paused(cx));
}

/// Shows a card that does not move, then puts the pointer on it.
fn hover_card(center: &Entity<NoticeCenter>, cx: &mut VisualTestContext) -> Point<Pixels> {
    cx.update(|_, cx| cx.set_reduce_motion(true));
    center.update(cx, |s, cx| _ = s.show(input(), cx));
    cx.run_until_parked_with_frame();
    let card = cx.debug_bounds("card-1").unwrap().center();
    // Exercise pointer tracking without a platform window-hover report.
    cx.update(|window, cx| window.dispatch_mouse_move(card, cx));
    center.read_with(cx, |s, _| assert!(s.queue.paused()));
    card
}

#[gpui::test]
fn the_pointer_is_followed_between_notices(cx: &mut TestAppContext) {
    let (center, ref mut cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    let card = hover_card(&center, cx);
    let next = |cx: &mut VisualTestContext| {
        center.update(cx, |s, cx| _ = s.show(input(), cx));
        cx.run_until_parked_with_frame();
        let paused = center.read_with(cx, |s, _| s.queue.paused());
        center.update(cx, |s, cx| s.clear(cx));
        cx.run_until_parked_with_frame();
        paused
    };
    center.update(cx, |s, cx| s.clear(cx));
    cx.run_until_parked_with_frame();
    cx.simulate_event(MouseExitEvent::default());
    assert!(!next(cx), "the pointer left while nothing was shown");
    cx.simulate_mouse_move(card, None, Modifiers::none());
    assert!(next(cx), "the pointer came back while nothing was shown");
}

/// Windows reports only the loss of hover when the pointer leaves, and test windows never do.
#[test]
fn a_pointer_reported_elsewhere_is_not_over_the_window() {
    let mut pointer = surface::Pointer::default();
    pointer.enter(true);
    assert!(!pointer.over(false));
    pointer.enter(true);
    assert!(pointer.over(true));
    // X11 reports a returning window under a still pointer without a move.
    pointer.inside = false;
    assert!(!pointer.over(false));
    assert!(pointer.over(true));
    let mut unreported = surface::Pointer::default();
    unreported.enter(false);
    assert!(unreported.over(false));
}

struct Holder(Option<Entity<NoticeCenter>>);

impl Render for Holder {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children(self.0.clone())
    }
}

#[gpui::test]
fn closing_the_hovered_window_resumes(cx: &mut TestAppContext) {
    let center = cx.new(NoticeCenter::new);
    let held = center.clone();
    let (_, ref mut cx) = cx.add_window_view(|_, _| Holder(Some(held)));
    hover_card(&center, cx);
    cx.update(|w, _| w.remove_window());
    cx.run_until_parked_with_frame();
    center.read_with(&cx.cx, |s, _| assert!(!s.queue.paused()));
}

#[gpui::test]
fn removing_the_hovered_center_resumes(cx: &mut TestAppContext) {
    let center = cx.new(NoticeCenter::new);
    let held = center.clone();
    let (holder, ref mut cx) = cx.add_window_view(|_, _| Holder(Some(held)));
    hover_card(&center, cx);
    let place = |center, cx: &mut VisualTestContext| {
        holder.update(cx, |h, cx| {
            h.0 = center;
            cx.notify();
        });
        cx.run_until_parked_with_frame();
        // Real windows update again after each frame, which releases what the frame dropped.
        cx.update(|_, _| ());
    };
    place(None, cx);
    assert!(!center.read_with(cx, |s, _| s.queue.paused()));
    // The pointer may have left while nothing tracked it.
    place(Some(center.clone()), cx);
    assert!(!center.read_with(cx, |s, _| s.queue.paused()));
}

#[gpui::test]
fn a_hovered_card_that_stops_rendering_resumes(cx: &mut TestAppContext) {
    let (center, ref mut cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    let available = Rc::new(Cell::new(true));
    let backed = available.clone();
    center.update(cx, |s, cx| {
        let body: Renderer =
            Box::new(move |_, _, _| backed.get().then(|| div().h(px(40.)).into_any_element()));
        let parts = Parts {
            body: Some(body),
            ..Default::default()
        };
        s.appearance.renderers.insert("backed".into(), parts);
        cx.set_reduce_motion(true);
        let _other = s.show(input(), cx);
        let mut notice = input();
        notice.content = Some(Content {
            kind: "backed".into(),
            data: Default::default(),
        });
        _ = s.show(notice, cx);
    });
    cx.run_until_parked_with_frame();
    let card = cx.debug_bounds("card-2").unwrap().center();
    cx.simulate_mouse_move(card, None, Modifiers::none());
    center.read_with(cx, |s, _| assert!(s.queue.paused()));
    available.set(false);
    center.update(cx, |_, cx| cx.notify());
    cx.run_until_parked_with_frame();
    cx.simulate_mouse_move(point(px(1.), px(1.)), None, Modifiers::none());
    center.read_with(cx, |s, _| assert!(!s.queue.paused()));
}

#[gpui::test]
fn a_hovered_card_resumes_when_hidden_and_pauses_when_shown(cx: &mut TestAppContext) {
    let (center, ref mut cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    let available = Rc::new(Cell::new(true));
    let backed = available.clone();
    center.update(cx, |s, cx| {
        let body: Renderer =
            Box::new(move |_, _, _| backed.get().then(|| div().h(px(40.)).into_any_element()));
        let parts = Parts {
            body: Some(body),
            ..Default::default()
        };
        s.appearance.renderers.insert("backed".into(), parts);
        cx.set_reduce_motion(true);
        let mut notice = input();
        notice.content = Some(Content {
            kind: "backed".into(),
            data: Default::default(),
        });
        _ = s.show(notice, cx);
    });
    cx.run_until_parked_with_frame();
    let card = cx.debug_bounds("card-1").unwrap().center();
    cx.simulate_mouse_move(card, None, Modifiers::none());
    center.read_with(cx, |s, _| assert!(s.queue.paused()));
    // The pointer stays still from here on.
    available.set(false);
    center.update(cx, |_, cx| cx.notify());
    cx.run_until_parked_with_frame();
    center.read_with(cx, |s, _| assert!(!s.queue.paused()));
    available.set(true);
    center.update(cx, |_, cx| cx.notify());
    cx.run_until_parked_with_frame();
    center.read_with(cx, |s, _| assert!(s.queue.paused()));
}

#[gpui::test]
fn a_hovered_lip_pauses_the_notice_it_opens(cx: &mut TestAppContext) {
    let (center, ref mut cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    center.update(cx, |s, cx| {
        cx.set_reduce_motion(true);
        let config = Config {
            style: Style::Top,
            lip: true,
            ..Default::default()
        };
        s.configure(config, cx);
    });
    cx.run_until_parked_with_frame();
    let middle = cx.update(|w, _| w.viewport_size().width / 2.);
    cx.simulate_mouse_move(point(middle, px(2.)), None, Modifiers::none());
    center.update(cx, |s, cx| _ = s.show(input(), cx));
    cx.run_until_parked_with_frame();
    center.read_with(cx, |s, _| assert!(s.queue.paused()));
}

#[gpui::test]
fn staying_inline_keeps_the_pause(cx: &mut TestAppContext) {
    let (center, ref mut cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    hover_card(&center, cx);
    center.update(cx, |s, cx| _ = s.set_native(false, None, cx));
    cx.run_until_parked_with_frame();
    center.read_with(cx, |s, _| assert!(s.queue.paused()));
}

#[gpui::test]
fn a_fade_cut_short_is_not_painted_again(cx: &mut TestAppContext) {
    let (center, ref mut cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    let paints = Rc::new(Cell::new(0));
    let count = paints.clone();
    center.update(cx, |s, cx| {
        let body: Renderer = Box::new(move |_, _, _| {
            let count = count.clone();
            let paint = move |_, _, _: &mut Window, _: &mut App| count.set(count.get() + 1);
            Some(canvas(|_, _, _| (), paint).into_any_element())
        });
        let parts = Parts {
            body: Some(body),
            ..Default::default()
        };
        s.appearance.renderers.insert("counted".into(), parts);
        let mut notice = input();
        notice.content = Some(Content {
            kind: "counted".into(),
            data: Default::default(),
        });
        _ = s.show(notice, cx);
    });
    cx.run_until_parked_with_frame();
    center.update(cx, |s, cx| s.clear(cx));
    cx.run_until_parked_with_frame();
    let before = paints.get();
    assert!(before > 0);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.run_until_parked_with_frame();
    assert_eq!(paints.get(), before);
}

struct Covered(Entity<NoticeCenter>, bool);

impl Render for Covered {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // Notices are deferred at priority 1.
        let cover =
            gpui::deferred(div().absolute().inset_0().block_mouse_except_scroll()).with_priority(2);
        div()
            .relative()
            .size_full()
            .child(self.0.clone())
            .when(self.1, |d| d.child(cover))
    }
}

#[gpui::test]
fn a_card_under_an_overlay_does_not_pause(cx: &mut TestAppContext) {
    let (host, ref mut cx) = cx.add_window_view(|_, cx| Covered(cx.new(NoticeCenter::new), false));
    let center = host.read_with(cx, |h, _| h.0.clone());
    let card = hover_card(&center, cx);
    let paused = |cx: &mut VisualTestContext| center.read_with(cx, |s, _| s.queue.paused());
    assert!(paused(cx));
    for (covered, expected) in [(true, false), (false, true)] {
        host.update(cx, |h, cx| {
            h.1 = covered;
            cx.notify();
        });
        cx.run_until_parked_with_frame();
        assert_eq!(paused(cx), expected, "after the overlay changed");
        cx.simulate_mouse_move(card, None, Modifiers::none());
        assert_eq!(paused(cx), expected, "after the pointer moved");
    }
}

#[gpui::test]
fn a_file_dragged_across_a_card_does_not_pause(cx: &mut TestAppContext) {
    let (center, ref mut cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    let card = hover_card(&center, cx);
    let paused = |cx: &mut VisualTestContext| center.read_with(cx, |s, _| s.queue.paused());
    let entered = FileDropEvent::Entered {
        position: card,
        paths: Default::default(),
    };
    for event in [entered, FileDropEvent::Exited] {
        cx.simulate_event(event);
        cx.run_until_parked_with_frame();
        assert!(!paused(cx));
    }
    cx.simulate_mouse_move(card, None, Modifiers::none());
    assert!(paused(cx));
}

#[gpui::test]
fn a_file_dropped_on_a_card_pauses_it(cx: &mut TestAppContext) {
    let (center, ref mut cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    let card = hover_card(&center, cx);
    let paused = |cx: &mut VisualTestContext| center.read_with(cx, |s, _| s.queue.paused());
    cx.simulate_event(FileDropEvent::Entered {
        position: card,
        paths: Default::default(),
    });
    cx.run_until_parked_with_frame();
    assert!(!paused(cx));
    cx.simulate_event(FileDropEvent::Submit { position: card });
    cx.run_until_parked_with_frame();
    assert!(paused(cx));
}

#[gpui::test]
fn hiding_the_hovered_window_resumes(cx: &mut TestAppContext) {
    let (center, ref mut cx) = cx.add_window_view(|_, cx| NoticeCenter::new(cx));
    let card = hover_card(&center, cx);
    let paused = |cx: &mut VisualTestContext| center.read_with(cx, |s, _| s.queue.paused());
    for visibility in [WindowVisibility::Hidden, WindowVisibility::Visible] {
        cx.simulate_visibility_change(visibility);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked_with_frame();
        assert!(!paused(cx), "the pointer may have left: {visibility:?}");
    }
    cx.simulate_mouse_move(card, None, Modifiers::none());
    assert!(paused(cx));
}

#[gpui::test]
fn a_popup_reads_the_pointer_once_it_is_shown(cx: &mut TestAppContext) {
    let center = cx.new(NoticeCenter::new);
    center.update(cx, |s, cx| {
        cx.set_reduce_motion(true);
        s.native = Some(Default::default());
        _ = s.show(input(), cx);
    });
    cx.run_until_parked_with_frame();
    let popup = cx.read(|cx| cx.windows()[0]);
    let cx = &mut VisualTestContext::from_window(popup, cx);
    let card = cx.debug_bounds("card-1").unwrap().center();
    cx.simulate_mouse_move(card, None, Modifiers::none());
    cx.simulate_visibility_change(WindowVisibility::Hidden);
    // macOS and X11 popups are first painted while hidden, so paint this one as if new.
    center.update(cx, |s, cx| {
        s.mounts.clear();
        s.hovered.clear();
        s.refresh(cx);
    });
    cx.run_until_parked_with_frame();
    let paused = |cx: &mut VisualTestContext| center.read_with(cx, |s, _| s.queue.paused());
    assert!(!paused(cx));
    cx.simulate_visibility_change(WindowVisibility::Visible);
    cx.run_until_parked_with_frame();
    assert!(paused(cx));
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
    cx.run_until_parked_with_frame();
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
    cx.run_until_parked_with_frame();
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
    cx.run_until_parked_with_frame();
    assert_eq!(d.delivered(), None);
    assert!(slot_bounds(cx, d.id).is_none());
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    cx.advance_clock(ACK_TIMEOUT);
    cx.run_until_parked_with_frame();
    assert_eq!(d.delivered(), Some(false));
    center.read_with(cx, |s, _| assert_eq!(s.queue.items().len(), 3));

    // Renderer returns content again: card comes back with its measured height and siblings reflow.
    visible.set(true);
    center.update(cx, |_, cx| cx.notify());
    cx.run_until_parked_with_frame();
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
    cx.run_until_parked_with_frame();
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
    cx.run_until_parked_with_frame();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    center.read_with(cx, |s, _| {
        let native = s.native.as_ref().unwrap();
        assert!(native.slot_bounds(surface::Panel::Stack).is_none());
        assert!(native.slot_bounds(surface::Panel::Card(b.id)).is_some());
    });

    // Withdraw sibling b so zero windows remain, then restore a with no other windows open.
    center.update(cx, |s, cx| s.withdraw(Withdraw::Id(b.id), cx));
    cx.run_until_parked_with_frame();
    assert!(cx.read(|cx| cx.windows().is_empty()));

    visible.set(true);
    center.update(cx, |_, cx| cx.notify());
    cx.run_until_parked_with_frame();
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
    cx.run_until_parked_with_frame();
    assert!(cx.read(|cx| cx.windows().is_empty()));
    assert_eq!(receipt.delivered(), None);
    // Permanent None must not trigger an immediate redundant probe.
    assert_eq!(calls.get(), 1);

    // Restoring with default motion and a width-checked renderer must run in a valid render pass.
    ready.set(true);
    center.update(cx, |_, cx| cx.notify());
    cx.run_until_parked_with_frame();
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
    cx.run_until_parked_with_frame();
    assert!(cx.read(|cx| cx.windows().is_empty()));
    assert_eq!(calls.get(), 1);

    // Notifying while still permanently None probes once at card width and stays closed.
    center.update(cx, |_, cx| cx.notify());
    cx.run_until_parked_with_frame();
    assert!(cx.read(|cx| cx.windows().is_empty()));
    assert_eq!(calls.get(), 2);

    cx.advance_clock(ACK_TIMEOUT);
    cx.run_until_parked_with_frame();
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
    cx.run_until_parked_with_frame();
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
    cx.run_until_parked_with_frame();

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

/// Shows a sticky custom notice whose heading comes from `render`.
fn show_custom(
    center: &mut NoticeCenter,
    kind: &str,
    render: impl Fn(&mut Window, &mut App) -> Option<AnyElement> + 'static,
    cx: &mut Context<NoticeCenter>,
) -> Receipt {
    let head: Renderer = Box::new(move |_, w, cx| render(w, cx));
    let parts = Parts {
        head: Some(head),
        ..Default::default()
    };
    center.appearance.renderers.insert(kind.into(), parts);
    let content = Content {
        kind: kind.into(),
        data: Default::default(),
    };
    let item = Input {
        tone: "error".into(),
        content: Some(content),
        ..Default::default()
    };
    center.show(item, cx)
}

/// The popup's closing and the host's update reach the center together.
#[gpui::test]
fn native_card_restored_while_it_closes_comes_back(cx: &mut TestAppContext) {
    for (delivered, refresh) in [(false, false), (false, true), (true, false), (true, true)] {
        let case = format!("delivered {delivered}, refresh {refresh}");
        let mut cx = cx.new_app();
        let center = cx.new(NoticeCenter::new);
        let ready = Rc::new(Cell::new(delivered));
        let shown = ready.clone();
        let receipt = center.update(&mut cx, |s, cx| {
            s.native = Some(Default::default());
            let weak = cx.weak_entity();
            let render = move |_: &mut Window, cx: &mut App| {
                if shown.get() {
                    return Some(div().h(px(45.)).into_any_element());
                }
                let (shown, weak) = (shown.clone(), weak.clone());
                cx.defer(move |cx| {
                    shown.set(true);
                    weak.update(
                        cx,
                        |s, cx| if refresh { s.refresh(cx) } else { cx.notify() },
                    )
                    .ok();
                });
                None
            };
            show_custom(s, "loading", render, cx)
        });
        cx.run_until_parked_with_frame();
        if delivered {
            assert_eq!(cx.read(|cx| cx.windows().len()), 1, "{case}");
            ready.set(false);
            center.update(&mut cx, |_, cx| cx.notify());
            cx.run_until_parked_with_frame();
        }
        assert!(ready.get(), "{case}");
        assert_eq!(cx.read(|cx| cx.windows().len()), 1, "{case}");
        let delivered: Vec<_> = center.read_with(&cx, |s, _| {
            s.queue().items().iter().map(|i| i.delivered()).collect()
        });
        assert_eq!(delivered, [true], "{case}");
        drop(receipt);
    }
}

/// More renders than any settled case needs.
const RENDER_LIMIT: usize = 64;

fn count(renders: &Cell<usize>) -> usize {
    renders.set(renders.get() + 1);
    assert!(renders.get() < RENDER_LIMIT, "the cards never settle");
    renders.get()
}

/// Shows a card that leaves `spare` in the display besides its own frame. Returns the full height.
fn show_tall(center: &Entity<NoticeCenter>, spare: f32, cx: &mut TestAppContext) -> Pixels {
    let room = center.update(cx, |s, cx| {
        s.native = Some(Default::default());
        let display = cx.primary_display().unwrap().visible_bounds();
        let room = display.size.height - px(2. * surface::INSET);
        let tall = move |w: &mut Window, cx: &mut App| {
            // The test pointer starts over every popup, and hovering has its own test.
            if w.mouse_position() == Point::default() {
                w.dispatch_mouse_move(point(px(-10.), px(-10.)), cx);
            }
            Some(div().h(room - px(spare)).into_any_element())
        };
        _ = show_custom(s, "tall", tall, cx);
        room
    });
    cx.run_until_parked_with_frame();
    room
}

#[gpui::test]
fn native_cards_that_only_render_outside_the_stack_settle(cx: &mut TestAppContext) {
    let center = cx.new(NoticeCenter::new);
    let room = show_tall(&center, 46., cx);
    let renders = Rc::new(Cell::new(0));
    center.update(cx, |s, cx| {
        for kind in ["first", "second"] {
            let renders = renders.clone();
            let short = move |w: &mut Window, _: &mut App| {
                count(&renders);
                (w.viewport_size().height < room).then(|| div().h(px(22.)).into_any_element())
            };
            _ = show_custom(s, kind, short, cx);
        }
    });
    cx.run_until_parked_with_frame();
    assert!(renders.get() > 0);
}

#[gpui::test]
fn native_card_that_alternates_settles_beside_a_hovered_one(cx: &mut TestAppContext) {
    let center = cx.new(NoticeCenter::new);
    let renders = Rc::new(Cell::new(0));
    center.update(cx, |s, cx| {
        s.native = Some(Default::default());
        let plain = Input {
            tone: "error".into(),
            ..input()
        };
        _ = s.show(plain, cx);
        for kind in ["first", "second"] {
            let renders = renders.clone();
            let own = Cell::new(false);
            let alternate = move |_: &mut Window, _: &mut App| {
                count(&renders);
                own.set(!own.get());
                own.get().then(|| div().h(px(22.)).into_any_element())
            };
            _ = show_custom(s, kind, alternate, cx);
        }
    });
    cx.run_until_parked_with_frame();
    assert!(renders.get() > 0);
}

#[gpui::test]
fn native_card_restored_while_its_stack_closes_comes_back(cx: &mut TestAppContext) {
    let center = cx.new(NoticeCenter::new);
    // Room for the short card, but not for the height assumed before it is measured.
    let room = show_tall(&center, 70., cx);
    let stacked = Rc::new(Cell::new(false));
    let seen = stacked.clone();
    center.update(cx, |s, cx| {
        let (weak, renders) = (cx.weak_entity(), Cell::new(0));
        let short = move |w: &mut Window, cx: &mut App| {
            count(&renders);
            if seen.get() {
                return Some(div().h(px(22.)).into_any_element());
            }
            assert_eq!(w.viewport_size().height, room);
            let (seen, weak) = (seen.clone(), weak.clone());
            cx.defer(move |cx| {
                seen.set(true);
                weak.update(cx, |_, cx| cx.notify()).ok();
            });
            None
        };
        _ = show_custom(s, "short", short, cx);
    });
    cx.run_until_parked_with_frame();
    assert!(stacked.get());
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
}

/// Shows a sticky card and closes it by taking its content away. The cell gives it back.
fn show_closed(center: &Entity<NoticeCenter>, cx: &mut TestAppContext) -> Rc<Cell<bool>> {
    let ready = Rc::new(Cell::new(true));
    let shown = ready.clone();
    center.update(cx, |s, cx| {
        let render = move |_: &mut Window, _: &mut App| {
            (shown.get()).then(|| div().h(px(22.)).into_any_element())
        };
        _ = show_custom(s, "closed", render, cx);
    });
    cx.run_until_parked_with_frame();
    ready.set(false);
    center.update(cx, |_, cx| cx.notify());
    cx.run_until_parked_with_frame();
    ready
}

fn has_card(center: &Entity<NoticeCenter>, id: u64, cx: &TestAppContext) -> bool {
    center.read_with(cx, |s, _| {
        let windows = s.native.as_ref().unwrap();
        windows.slot_bounds(surface::Panel::Card(id)).is_some()
    })
}

#[gpui::test]
fn native_card_uncovered_by_an_expiry_comes_back(cx: &mut TestAppContext) {
    let center = cx.new(NoticeCenter::new);
    center.update(cx, |s, cx| {
        s.native = Some(Default::default());
        let config = Config {
            tray_visible: 1,
            ..Default::default()
        };
        s.configure(config, cx);
    });
    let ready = show_closed(&center, cx);
    center.update(cx, |s, cx| _ = s.show(input(), cx));
    cx.run_until_parked_with_frame();
    ready.set(true);
    center.update(cx, |_, cx| cx.notify());
    cx.run_until_parked_with_frame();
    assert!(!has_card(&center, 1, cx));
    center.update(cx, |s, cx| s.withdraw(Withdraw::Id(2), cx));
    // The exit ends at once, and handling the pointer finds that before the next paint does.
    center.update(cx, |s, cx| {
        cx.set_reduce_motion(true);
        s.update_own(cx);
    });
    cx.run_until_parked_with_frame();
    assert!(has_card(&center, 1, cx));
}

#[gpui::test]
fn native_card_ready_while_windows_are_lost_comes_back(cx: &mut TestAppContext) {
    let center = cx.new(NoticeCenter::new);
    center.update(cx, |s, cx| {
        s.native = Some(Default::default());
        let config = Config {
            reduced_motion: true,
            ..Default::default()
        };
        s.configure(config, cx);
    });
    let ready = show_closed(&center, cx);
    center.update(cx, |s, cx| _ = s.show(input(), cx));
    cx.run_until_parked_with_frame();
    let popup = cx.read(|cx| cx.windows()[0]);
    popup.update(cx, |_, w, _| w.remove_window()).unwrap();
    cx.run_until_parked_with_frame();
    ready.set(true);
    center.update(cx, |s, cx| {
        assert!(s.native.as_ref().unwrap().lost);
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    assert!(!has_card(&center, 1, cx));
    center.update(cx, |s, cx| s.withdraw(Withdraw::Id(2), cx));
    center.update(cx, |s, cx| s.warm(cx));
    cx.run_until_parked_with_frame();
    assert!(has_card(&center, 1, cx));
}

#[gpui::test]
fn warming_after_every_closed_window_settles(cx: &mut TestAppContext) {
    let center = cx.new(NoticeCenter::new);
    center.update(cx, |s, _| s.native = Some(Default::default()));
    let _ready = show_closed(&center, cx);
    let closed = Rc::new(Cell::new(0));
    let (weak, counted) = (center.downgrade(), closed.clone());
    let _warm = cx.update(|cx| {
        cx.on_window_closed(move |cx, _| {
            count(&counted);
            weak.update(cx, |s, cx| s.warm(cx)).ok();
        })
    });
    center.update(cx, |_, cx| cx.notify());
    cx.run_until_parked_with_frame();
    assert_eq!(closed.get(), 1);
}

/// Spreads two items over a column that also holds the center.
struct Spread(Entity<NoticeCenter>);

impl Render for Spread {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let item = |name: &'static str| div().h(px(20.)).debug_selector(move || name.into());
        let column = div().flex().flex_col().justify_between().h(px(200.));
        let column = column.debug_selector(|| "column".into());
        column
            .child(item("first"))
            .child(item("last"))
            .child(self.0.clone())
    }
}

#[gpui::test]
fn an_inline_center_takes_no_place_in_the_layout(cx: &mut TestAppContext) {
    let center = cx.new(NoticeCenter::new);
    let held = center.clone();
    let (_, ref mut cx) = cx.add_window_view(|_, _| Spread(held));
    for shown in [false, true] {
        if shown {
            center.update(cx, |s, cx| _ = s.show(input(), cx));
        }
        cx.run_until_parked_with_frame();
        assert_eq!(cx.debug_bounds("card-1").is_some(), shown);
        let column = cx.debug_bounds("column").unwrap();
        let last = cx.debug_bounds("last").unwrap();
        assert_eq!(last.bottom(), column.bottom(), "shown: {shown}");
    }
}

/// Hosts the center inside a sidebar-shifted, padded container like the playground.
struct ShiftedHost(Entity<NoticeCenter>);

const SIDEBAR_SHIFT_PX: f32 = 208.;
const CONTENT_PAD_PX: f32 = 24.;

impl Render for ShiftedHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .child(div().flex_none().w(px(SIDEBAR_SHIFT_PX)).h_full())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .p(px(CONTENT_PAD_PX))
                    .child(self.0.clone()),
            )
    }
}

#[gpui::test]
fn inline_notice_a11y_bounds_stay_inside_viewport_from_shifted_host(cx: &mut TestAppContext) {
    const SETTLED_AFTER_ENTER: Duration = Duration::from_millis(300);
    let center = cx.new(NoticeCenter::new);
    let held = center.clone();
    let (_, ref mut cx) = cx.add_window_view(|_, _| ShiftedHost(held));
    cx.simulate_resize(gpui::size(px(1008.), px(738.)));
    center.update(cx, |s, cx| {
        _ = s.show(input(), cx);
    });
    cx.run_until_parked_with_frame();
    cx.advance_clock(SETTLED_AFTER_ENTER);
    cx.simulate_accessibility_activation();

    for scale in [1.0_f32, 1.5_f32] {
        cx.simulate_scale_factor_change(scale);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked_with_frame();

        cx.update(|window, _| {
            let update = window.last_a11y_tree_update().expect("a11y tree captured");
            let viewport = window.viewport_size();
            let max_x = f64::from(f32::from(viewport.width) * scale);
            let max_y = f64::from(f32::from(viewport.height) * scale);

            let mut cards = 0;
            let mut pins = 0;
            for (_, node) in &update.nodes {
                if node.role() != gpui::Role::Button {
                    continue;
                }
                match node.label() {
                    Some("Saved") => {
                        cards += 1;
                        let rect = node.bounds().expect("card has bounds");
                        assert!(
                            rect.x0 >= 0. && rect.y0 >= 0. && rect.x1 <= max_x && rect.y1 <= max_y,
                            "scale {scale}: card rect {rect:?} outside (0,0,{max_x},{max_y})"
                        );
                    }
                    Some("Pin") => {
                        pins += 1;
                        let rect = node.bounds().expect("pin has bounds");
                        assert!(
                            rect.x0 >= 0. && rect.y0 >= 0. && rect.x1 <= max_x && rect.y1 <= max_y,
                            "scale {scale}: pin rect {rect:?} outside (0,0,{max_x},{max_y})"
                        );
                    }
                    _ => {}
                }
            }
            assert_eq!(cards, 1, "scale {scale}: expected one notice card node");
            assert_eq!(pins, 1, "scale {scale}: expected one Pin button node");
        });
    }
}
