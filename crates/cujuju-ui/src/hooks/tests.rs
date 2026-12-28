use super::*;
use gpui::{
    ClickEvent, Context, FocusHandle, TestAppContext, WindowVisibility, div, prelude::*, size,
};
use std::{cell::Cell, rc::Rc, time::Duration};

const DELAY: Duration = Duration::from_millis(100);

#[gpui::test]
fn timers_flush_cancel_dispose_and_supersede(cx: &mut TestAppContext) {
    let calls = Rc::new(Cell::new(0));
    let mut d = Debounce::default();
    let record = |n| {
        let calls = calls.clone();
        move |_: &mut App| calls.set(n)
    };
    cx.update(|cx| {
        assert!(!d.is_pending());
        d.call(DELAY, cx, record(1));
        assert!(d.is_pending());
        d.cancel();
        assert!(!d.is_pending());
        d.call(DELAY, cx, record(2));
        d.flush(cx);
        assert!(!d.is_pending());
        Debounce::default().call(DELAY, cx, record(3));
        d.call(DELAY, cx, record(4));
    });
    cx.advance_clock(DELAY / 2);
    cx.update(|cx| d.call(DELAY, cx, record(5)));
    cx.advance_clock(DELAY / 2);
    assert_eq!(calls.get(), 2);
    cx.advance_clock(DELAY);
    cx.run_until_parked_with_frame();
    assert_eq!(calls.get(), 5);
    assert!(!d.is_pending());

    let value = cx.new(|_| Debounced::new(0));
    for i in 1..=2 {
        value.update(cx, |s, cx| s.set(i, DELAY, cx));
    }
    value.read_with(cx, |s, _| assert_eq!(s.value, 0));
    cx.advance_clock(DELAY);
    cx.run_until_parked_with_frame();
    value.read_with(cx, |s, _| assert_eq!(s.value, 2));
}

#[gpui::test]
fn latest_result_wins_auto_reset_keeps_value_manual_reset_invalidates(cx: &mut TestAppContext) {
    let action = cx.new(|_| AsyncStatus::<usize, ()>::default());
    let check = |status, value, error| {
        action.read_with(cx, |a, _| {
            assert_eq!((a.status, a.result, a.error), (status, value, error));
        })
    };
    check(Status::Idle, None, None);
    let slow = cx.executor().timer(DELAY);
    action.update(cx, |a, cx| {
        a.reset_delay = DELAY * 2;
        a.run(
            async move {
                slow.await;
                Ok(1)
            },
            cx,
        )
        .detach();
        a.run(async { Ok(2) }, cx).detach();
        assert_eq!(a.status, Status::Loading);
    });
    cx.run_until_parked_with_frame();
    cx.advance_clock(DELAY);
    cx.run_until_parked_with_frame();
    action.read_with(cx, |a, _| {
        assert_eq!((a.status, a.result), (Status::Done, Some(2)))
    });
    cx.advance_clock(DELAY);
    cx.run_until_parked_with_frame();
    action.read_with(cx, |a, _| {
        assert_eq!((a.status, a.result), (Status::Idle, Some(2)))
    });
    for reset in [true, false] {
        action.update(cx, |a, cx| {
            a.reset_on_error = reset;
            a.run(async { Err(()) }, cx).detach();
        });
        cx.run_until_parked_with_frame();
        action.read_with(cx, |a, _| {
            assert_eq!((a.status, a.error), (Status::Error, Some(())))
        });
        cx.advance_clock(DELAY * 2);
        cx.run_until_parked_with_frame();
        action.read_with(cx, |a, _| {
            assert_eq!(a.status, if reset { Status::Idle } else { Status::Error })
        });
    }
    action.update(cx, |a, cx| {
        a.run(async { Ok(3) }, cx).detach();
        a.reset(cx);
    });
    cx.run_until_parked_with_frame();
    action.read_with(cx, |a, _| {
        assert_eq!((a.status, a.result, a.error), (Status::Idle, None, None))
    });
}

#[test]
fn insets_and_clips() {
    let viewport = size(px(120.), px(80.));
    let bounds = FloatingInsets(Edges {
        top: px(30.),
        bottom: px(20.),
        left: px(15.),
        right: px(25.),
    })
    .bounds(viewport);
    assert_eq!(
        bounds,
        Bounds::new(point(px(15.), px(30.)), size(px(80.), px(30.)))
    );
    let clipped = FloatingInsets(Edges {
        top: px(f32::NAN),
        bottom: px(-1.),
        left: px(130.),
        right: px(25.),
    })
    .bounds(viewport);
    assert_eq!(clipped.size, size(px(0.), px(80.)));
    let visible = Bounds::new(bounds.origin, size(px(40.), px(30.)));
    let m = Measurement { bounds, visible };
    assert!(m.intersects(0.5));
    assert!(!m.intersects(0.6));
}

#[test]
fn every_drag_finishes_once_and_only_engaged_pointer_clicks_are_swallowed() {
    let mut d = PointerDrag::default();
    let mouse = ClickEvent::Mouse(Default::default());
    for reason in [
        DragReason::Release,
        DragReason::Blur,
        DragReason::Dispose,
        DragReason::Escape,
        DragReason::ContextMenu,
        DragReason::LostRelease,
        DragReason::PointerCancel,
        DragReason::LostCapture,
    ] {
        d.press(false);
        assert!(d.finish(DragReason::ContextMenu).is_none());
        d.engage();
        let end = d.finish(reason).unwrap();
        assert!(end.engaged);
        assert_eq!(end.reason, reason);
        assert!(d.finish(reason).is_none());
        assert!(!d.suppress_click(&ClickEvent::default()));
        assert!(d.suppress_click(&mouse));
        assert!(!d.suppress_click(&mouse));
    }
    d.press(true);
    d.finish(DragReason::Escape);
    d.press(false);
    assert!(!d.finish(DragReason::Escape).unwrap().engaged);
    assert!(!d.suppress_click(&mouse));
}

struct Layers {
    lower: EscapeOwner,
    top: EscapeOwner,
    editor: FocusHandle,
    claim: bool,
    refuse: bool,
    attempts: usize,
    visible: bool,
}
impl Layers {
    fn new(w: &mut Window, cx: &mut Context<Self>) -> Self {
        let lower = EscapeOwner::new(w, cx);
        let top = EscapeOwner::new(w, cx);
        lower.open(None, false);
        top.open(Some(&lower), true);
        let editor = cx.focus_handle();
        w.focus(&editor, cx);
        observe_window(w, cx);
        Self {
            lower,
            top,
            editor,
            claim: true,
            refuse: true,
            attempts: 0,
            visible: w.is_visible(),
        }
    }
}
impl Render for Layers {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.visible = w.is_visible();
        let editor = div()
            .track_focus(&self.editor)
            .on_key_down(cx.listener(|s, _, w, _| {
                if s.claim {
                    w.prevent_default()
                }
            }));
        let v = cx.weak_entity();
        let root = self.top.route(
            div().child(editor),
            vec![self.editor.clone()],
            move |w, cx| {
                v.update(cx, |s, cx| {
                    assert!(s.lower.is_dismissing());
                    s.attempts += 1;
                    if !s.refuse {
                        s.top.close();
                        w.focus(&s.editor, cx);
                    }
                })
                .unwrap();
            },
        );
        let owner = self.lower.clone();
        self.lower
            .route(div().child(root), vec![self.editor.clone()], move |_, _| {
                owner.close()
            })
    }
}

#[gpui::test]
fn nested_ownership_editor_veto_and_transparent_hints(cx: &mut TestAppContext) {
    let (v, ref mut cx) = cx.add_window_view(Layers::new);
    cx.run_until_parked_with_frame();
    cx.simulate_keystrokes("escape");
    v.update(cx, |s, _| {
        assert_eq!(s.attempts, 0);
        assert!(s.lower.is_top() && s.top.is_top());
        s.lower.open(None, false);
        s.claim = false;
    });
    cx.simulate_keystrokes("escape");
    v.update(cx, |s, _| {
        assert_eq!(s.attempts, 1);
        assert!(!s.top.is_dismissing());
        assert!(s.top.is_open());
        s.refuse = false;
    });
    cx.simulate_keystrokes("escape");
    v.read_with(cx, |s, _| assert!(!s.top.is_open() && s.lower.is_open()));
    cx.update(|w, cx| {
        v.update(cx, |s, cx| {
            let child = EscapeOwner::new(w, cx);
            let b = Bounds::new(gpui::Point::default(), size(px(10.), px(10.)));
            child.set_bounds(vec![b]);
            child.open(None, false);
            assert!(!s.lower.owns_above(b.center()));
            assert!(!s.lower.is_top());
            child.close();
            s.top.open(Some(&s.lower), false);
            child.open(Some(&s.top), false);
            child.set_bounds(vec![b]);
            assert!(s.lower.owns_above(b.center()));
            drop(child);
            assert!(s.top.is_top());
            s.top.close();
        })
    });
    cx.simulate_keystrokes("escape");
    v.read_with(cx, |s, _| assert!(!s.lower.is_open()));
}

#[gpui::test]
fn frame_supersession_disposal_and_visibility(cx: &mut TestAppContext) {
    let (v, ref mut cx) = cx.add_window_view(Layers::new);
    cx.run_until_parked_with_frame();
    let calls = Rc::new(Cell::new(0));
    let set = calls.clone();
    cx.update(|w, cx| {
        let mut frame = AfterFrame::default();
        frame.schedule(w, |_, _| panic!("superseded"));
        frame.schedule(w, move |_, _| set.set(1));
        AfterFrame::default().schedule(w, |_, _| panic!("disposed"));
        assert_eq!(calls.get(), 0);
        w.run_next_frame_callbacks(cx);
        assert_eq!(calls.get(), 1);
    });
    cx.simulate_visibility_change(WindowVisibility::Hidden);
    cx.run_until_parked_with_frame();
    cx.update(|w, _| assert!(!w.is_visible()));
    cx.simulate_visibility_change(WindowVisibility::Visible);
    cx.run_until_parked_with_frame();
    v.read_with(cx, |s, _| assert!(s.visible));
}

#[gpui::test]
fn follow_focus_scrolls_nested_areas_for_keyboard_only(cx: &mut TestAppContext) {
    gpui::actions!(focus_scroll_test, [TabNext, TabPrev]);

    struct Nested {
        focus: FocusHandle,
        outer: gpui::ScrollHandle,
        inner: gpui::ScrollHandle,
    }

    impl Render for Nested {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let rows = (0..6usize).map(|index| {
                div()
                    .id(("row", index))
                    .debug_selector(move || format!("row-{index}"))
                    .focusable()
                    .tab_stop(true)
                    .h(px(30.))
                    .child(format!("Row {index}"))
                    .reveal_on_focus()
            });
            div()
                .id("outer")
                .debug_selector(|| "outer".into())
                .track_focus(&self.focus)
                .on_action(cx.listener(|_, _: &TabNext, w, cx| w.focus_next(cx)))
                .on_action(cx.listener(|_, _: &TabPrev, w, cx| w.focus_prev(cx)))
                .w(px(240.))
                .h(px(120.))
                .overflow_y_scroll()
                .track_scroll(&self.outer)
                .child(
                    div()
                        .id("top")
                        .debug_selector(|| "top".into())
                        .focusable()
                        .tab_stop(true)
                        .h(px(30.))
                        .child("Top")
                        .reveal_on_focus(),
                )
                .child(div().h(px(70.)))
                .child(
                    div()
                        .id("clipped-click")
                        .debug_selector(|| "clipped-click".into())
                        .focusable()
                        .tab_stop(true)
                        .h(px(40.))
                        .child("Partial")
                        .reveal_on_focus(),
                )
                .child(div().h(px(50.)))
                .child(
                    div()
                        .id("inner")
                        .debug_selector(|| "inner".into())
                        .h(px(75.))
                        .overflow_y_scroll()
                        .track_scroll(&self.inner)
                        .children(rows)
                        .follow_focus(&self.inner),
                )
                .follow_focus(&self.outer)
        }
    }

    cx.update(|cx| {
        cx.bind_keys([
            gpui::KeyBinding::new("tab", TabNext, None),
            gpui::KeyBinding::new("shift-tab", TabPrev, None),
        ]);
    });
    let (view, ref mut cx) = cx.add_window_view(|w, cx| {
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        Nested {
            focus,
            outer: gpui::ScrollHandle::new(),
            inner: gpui::ScrollHandle::new(),
        }
    });
    cx.run_until_parked_with_frame();

    // Pointer clicks on a partially clipped control must not trigger focus scrolling.
    let outer_bounds = cx.debug_bounds("outer").unwrap();
    let partial = cx.debug_bounds("clipped-click").unwrap();
    assert!(partial.top() < outer_bounds.bottom() && partial.bottom() > outer_bounds.bottom());
    let click_at = gpui::point(partial.center().x, partial.top() + px(5.));
    cx.simulate_click(click_at, gpui::Modifiers::none());
    cx.run_until_parked_with_frame();
    view.read_with(cx, |s, _| {
        assert_eq!(s.outer.offset().y, px(0.));
        assert_eq!(s.inner.offset().y, px(0.));
    });

    // Row 5 starts below both the inner and outer viewports.
    let before = cx.debug_bounds("row-5").unwrap();
    assert!(before.bottom() > outer_bounds.bottom());

    // Tab to row 5: both inner and outer scroll areas shift so row 5 is inside both.
    for _ in 0..6 {
        cx.simulate_keystrokes("tab");
        cx.run_until_parked_with_frame();
    }
    let inner_bounds = cx.debug_bounds("inner").unwrap();
    let after = cx.debug_bounds("row-5").unwrap();
    assert!(after.top() >= inner_bounds.top() && after.bottom() <= inner_bounds.bottom());
    assert!(after.top() >= outer_bounds.top() && after.bottom() <= outer_bounds.bottom());

    // Manual scrolling afterward must not snap back while focus stays unchanged.
    view.read_with(cx, |s, _| {
        s.outer.set_offset(gpui::point(px(0.), px(0.)));
    });
    cx.update(|w, _| w.refresh());
    cx.run_until_parked_with_frame();
    view.read_with(cx, |s, _| assert_eq!(s.outer.offset().y, px(0.)));

    // Shift+Tab back to top restores top inside the outer viewport.
    for _ in 0..7 {
        cx.simulate_keystrokes("shift-tab");
        cx.run_until_parked_with_frame();
    }
    let top_after = cx.debug_bounds("top").unwrap();
    assert!(top_after.top() >= outer_bounds.top() && top_after.bottom() <= outer_bounds.bottom());
}
