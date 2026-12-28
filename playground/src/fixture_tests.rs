use super::*;
use gpui::{
    Modifiers, MouseButton, ScrollDelta, ScrollEvent, TouchEvent, TouchId, TouchPhase, point,
};

fn click(cx: &mut gpui::VisualTestContext, name: &'static str) {
    let p = cx.debug_bounds(name).unwrap().center();
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked_with_frame();
}

#[gpui::test]
fn panel_escapes_clipping_and_dismisses_only_outside(cx: &mut gpui::TestAppContext) {
    let (v, ref mut cx) = cx.add_window_view(Fixtures::new);
    cx.run_until_parked_with_frame();
    click(cx, "Clipped");
    let anchor = cx.debug_bounds("Clipped").unwrap();
    let panel = cx.debug_bounds("floating").unwrap();
    assert!(panel.size.width > px(CLIP_WIDTH));
    assert_eq!(panel.top(), anchor.bottom().round());
    v.read_with(cx, |s, _| assert_eq!(s.anchors[0].unwrap().ratio(), 1.));
    click(cx, "floating");
    v.read_with(cx, |s, _| assert_eq!(s.active, Some(0)));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked_with_frame();
    v.read_with(cx, |s, _| assert_eq!(s.active, None));
    click(cx, "Scrolling");
    let scroll = |position| ScrollEvent {
        position,
        delta: ScrollDelta::Lines(point(0., -2.)),
        ..Default::default()
    };
    let pos = cx.debug_bounds("floating").unwrap().center();
    cx.simulate_event(scroll(pos));
    v.read_with(cx, |s, _| assert_eq!(s.active, Some(1)));
    let pos = cx.debug_bounds("Scrolling").unwrap().center();
    cx.simulate_event(scroll(pos));
    cx.run_until_parked_with_frame();
    v.read_with(cx, |s, _| assert_eq!(s.active, None));
    click(cx, "Right edge");
    click(cx, "drag");
    v.read_with(cx, |s, _| assert_eq!(s.active, None));
}

#[gpui::test]
fn drag_release_escape_and_lost_button_do_not_click(cx: &mut gpui::TestAppContext) {
    let (v, ref mut cx) = cx.add_window_view(Fixtures::new);
    cx.run_until_parked_with_frame();
    let p = cx.debug_bounds("drag").unwrap().center();
    cx.update(|w, _| w.activate_window());
    cx.run_until_parked_with_frame();
    let q = p + point(px(20.), px(0.));
    for (i, reason) in [
        "Release",
        "Escape",
        "LostRelease",
        "LostCapture",
        "ContextMenu",
        "Blur",
    ]
    .iter()
    .enumerate()
    {
        cx.simulate_mouse_down(p, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(q, MouseButton::Left, Modifiers::none());
        cx.run_until_parked_with_frame();
        v.read_with(cx, |s, _| assert!(s.drag.engaged()));
        match *reason {
            "Blur" => cx.deactivate_window(),
            "Escape" => cx.simulate_keystrokes("escape"),
            "LostRelease" => cx.simulate_mouse_move(q, None, Modifiers::none()),
            "LostCapture" => {
                cx.update(|w, _| w.release_pointer());
                cx.simulate_mouse_move(q, MouseButton::Left, Modifiers::none());
            }
            "ContextMenu" => cx.simulate_mouse_down(q, MouseButton::Right, Modifiers::none()),
            _ => {}
        }
        cx.simulate_mouse_up(q, MouseButton::Left, Modifiers::none());
        cx.run_until_parked_with_frame();
        v.read_with(cx, |s, cx| {
            assert!(!s.drag.active());
            let events = s.log.read(cx).events();
            assert_eq!(events.len(), i + 1);
            assert_eq!(events[0].0, "drag");
            assert!(events[0].1.starts_with(reason));
        });
    }
    click(cx, "drag");
    v.read_with(cx, |s, cx| {
        assert_eq!(s.log.read(cx).events()[0].0, "click")
    });
}

#[gpui::test]
fn touch_cancel_is_terminal(cx: &mut gpui::TestAppContext) {
    let (v, ref mut cx) = cx.add_window_view(Fixtures::new);
    cx.run_until_parked_with_frame();
    let p = cx.debug_bounds("drag").unwrap().center();
    for (phase, dx) in [
        (TouchPhase::Started, 0.),
        (TouchPhase::Moved, 22.),
        (TouchPhase::Cancelled, 22.),
    ] {
        cx.simulate_event(TouchEvent {
            id: TouchId(1),
            phase,
            position: p + point(px(dx), px(0.)),
            ..Default::default()
        });
    }
    cx.run_until_parked_with_frame();
    v.read_with(cx, |s, cx| {
        assert!(!s.drag.active());
        assert!(s.log.read(cx).events()[0].1.starts_with("PointerCancel"));
    });
}

#[gpui::test]
fn disposal_stops_the_parent_click_but_the_next_press_works(cx: &mut gpui::TestAppContext) {
    struct Parent {
        child: Option<Entity<Fixtures>>,
        clicks: usize,
    }
    impl Render for Parent {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .pl_8()
                .child(cujuju_ui::hooks::drag_click_guard())
                .child(
                    div()
                        .id("parent")
                        .size_full()
                        .children(self.child.clone())
                        .on_click(cx.listener(|s, _, _, _| s.clicks += 1)),
                )
        }
    }
    let (parent, ref mut cx) = cx.add_window_view(|w, cx| Parent {
        child: Some(cx.new(|cx| Fixtures::new(w, cx))),
        clicks: 0,
    });
    cx.run_until_parked_with_frame();
    let p = cx.debug_bounds("drag").unwrap().center();
    let q = p + point(px(30.), px(0.));
    let log = parent.read_with(cx, |s, cx| s.child.as_ref().unwrap().read(cx).log.clone());
    cx.simulate_mouse_down(p, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(q, MouseButton::Left, Modifiers::none());
    parent.update(cx, |s, cx| {
        s.child.take();
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    log.read_with(cx, |s, _| assert!(s.events()[0].1.starts_with("Dispose")));
    cx.simulate_mouse_up(q, MouseButton::Left, Modifiers::none());
    parent.read_with(cx, |s, _| assert_eq!(s.clicks, 0));
    cx.simulate_mouse_down(point(px(1.), q.y), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(q, MouseButton::Left, Modifiers::none());
    parent.read_with(cx, |s, _| assert_eq!(s.clicks, 0, "unrelated release"));
    cx.simulate_click(q, Modifiers::none());
    parent.read_with(cx, |s, _| assert_eq!(s.clicks, 1));
}

#[gpui::test]
fn overlay_blocks_touch_drag(cx: &mut gpui::TestAppContext) {
    struct Covered(Entity<Fixtures>);
    impl Render for Covered {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .child(self.0.clone())
                .child(div().absolute().inset_0().occlude())
        }
    }
    let (v, ref mut cx) = cx.add_window_view(|w, cx| Covered(cx.new(|cx| Fixtures::new(w, cx))));
    cx.run_until_parked_with_frame();
    let position = cx.debug_bounds("drag").unwrap().center();
    cx.simulate_event(TouchEvent {
        id: TouchId(1),
        phase: TouchPhase::Started,
        position,
        ..Default::default()
    });
    v.read_with(cx, |s, cx| assert!(!s.0.read(cx).drag.active()));
}
