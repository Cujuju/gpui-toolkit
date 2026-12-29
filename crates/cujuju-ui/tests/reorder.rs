use cujuju_ui::reorder::{Item, Layout, Reorder, ReorderView};
use gpui::{
    Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, TouchEvent, TouchId, TouchPhase,
    VisualTestContext, div, point, prelude::*, px, size,
};
use std::time::Duration;

fn open(layout: Layout, cx: &mut TestAppContext) -> (Entity<ReorderView>, VisualTestContext) {
    let items = ["A", "B", "C", "D"]
        .into_iter()
        .enumerate()
        .map(|(i, name)| {
            Item::new(name, move |_, _| {
                div()
                    .debug_selector(move || name.into())
                    .when(layout == Layout::Horizontal, |row| {
                        row.w(px(if i == 1 { 80. } else { 40. }))
                    })
                    .h(px(if layout == Layout::Vertical && i == 1 {
                        80.
                    } else {
                        40.
                    }))
                    .child(name)
            })
        });
    let (view, mut cx) = cx.add_window_view(|w, cx| ReorderView::new(layout, items, w, cx));
    cx.simulate_resize(size(px(400.), px(300.)));
    cx.update(|w, _| w.activate_window());
    cx.run_until_parked_with_frame();
    (view, cx)
}
fn at(cx: &mut VisualTestContext, name: &'static str) -> Point<Pixels> {
    cx.debug_bounds(name).unwrap().center()
}
fn touch(cx: &mut VisualTestContext, phase: TouchPhase, position: Point<Pixels>) {
    cx.simulate_event(TouchEvent {
        id: TouchId(1),
        phase,
        position,
        ..Default::default()
    });
    cx.run_until_parked_with_frame();
}

fn press(cx: &mut VisualTestContext, p: Point<Pixels>) {
    cx.simulate_mouse_move(p, None, Modifiers::none());
    cx.simulate_mouse_down(p, MouseButton::Left, Modifiers::none());
}
fn drag(cx: &mut VisualTestContext, p: Point<Pixels>) {
    cx.simulate_mouse_move(p, Some(MouseButton::Left), Modifiers::none());
    cx.run_until_parked_with_frame();
}
fn release(cx: &mut VisualTestContext, p: Point<Pixels>) {
    cx.simulate_mouse_up(p, MouseButton::Left, Modifiers::none());
    cx.run_until_parked_with_frame();
}

#[gpui::test]
fn variable_rows_wait_for_activation_then_shift_and_commit(cx: &mut TestAppContext) {
    let (view, mut cx) = open(Layout::Vertical, cx);
    let a = at(&mut cx, "A");
    let b = at(&mut cx, "B");
    let c = at(&mut cx, "C");
    press(&mut cx, a);
    drag(&mut cx, a + point(px(40.), px(4.)));
    assert_eq!(view.read_with(&cx, |v, _| v.preview()), None);
    drag(&mut cx, a + point(px(0.), px(5.)));
    assert_eq!(
        view.read_with(&cx, |v, _| v.preview()),
        Some(Reorder { from: 0, to: 0 })
    );
    drag(&mut cx, c);
    assert_eq!(
        view.read_with(&cx, |v, _| v.preview()),
        Some(Reorder { from: 0, to: 2 })
    );
    cx.advance_clock(Duration::from_millis(220));
    cx.run_until_parked_with_frame();
    assert_eq!(at(&mut cx, "B").y, b.y - px(40.));
    assert_eq!(at(&mut cx, "A").y, c.y - px(5.));
    release(&mut cx, c);
    assert_eq!(at(&mut cx, "A"), c);
    assert_eq!(view.read_with(&cx, |v, _| v.preview()), None);
}

#[gpui::test]
fn grid_cancel_then_commit_and_move_focused_item(cx: &mut TestAppContext) {
    let (view, mut cx) = open(Layout::Grid(2.try_into().unwrap()), cx);
    let a = at(&mut cx, "A");
    let d = at(&mut cx, "D");
    let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = events.clone();
    let _subscription = cx.update(|_, cx| {
        cx.subscribe(&view, move |_, change: &Reorder, _| {
            log.borrow_mut().push(*change)
        })
    });
    for cancel in [true, false] {
        press(&mut cx, a);
        drag(&mut cx, a + point(px(3.), px(4.)));
        drag(&mut cx, d);
        assert_eq!(
            view.read_with(&cx, |v, _| v.preview()),
            Some(Reorder { from: 0, to: 3 })
        );
        if cancel {
            cx.simulate_keystrokes("escape");
        }
        release(&mut cx, d);
        assert_eq!(events.borrow().len(), usize::from(!cancel));
        assert_eq!(at(&mut cx, "A"), if cancel { a } else { d });
    }
    assert_eq!(events.take(), [Reorder { from: 0, to: 3 }]);
    cx.simulate_keystrokes("alt-up alt-left");
    assert_eq!(
        events.take(),
        [Reorder { from: 3, to: 1 }, Reorder { from: 1, to: 0 }]
    );
    cx.run_until_parked_with_frame();
    assert_eq!(at(&mut cx, "A"), a);
}

#[gpui::test]
fn right_click_and_lost_release_cancel(cx: &mut TestAppContext) {
    let (view, mut cx) = open(Layout::Vertical, cx);
    let a = at(&mut cx, "A");
    let d = at(&mut cx, "D");
    for right in [true, false] {
        press(&mut cx, a);
        drag(&mut cx, a + point(px(0.), px(8.)));
        drag(&mut cx, d);
        assert!(view.read_with(&cx, |v, _| v.preview()).is_some());
        if right {
            cx.simulate_mouse_down(d, MouseButton::Right, Modifiers::none());
        } else {
            cx.simulate_mouse_move(d, None, Modifiers::none());
        }
        release(&mut cx, d);
        assert_eq!(at(&mut cx, "A"), a);
    }
}

#[gpui::test]
fn touch_requires_hold_and_cancel_restores_order(cx: &mut TestAppContext) {
    let (view, mut cx) = open(Layout::Vertical, cx);
    let a = at(&mut cx, "A");
    let d = at(&mut cx, "D");
    for held in [false, true] {
        touch(&mut cx, TouchPhase::Started, a);
        if held {
            cx.advance_clock(Duration::from_millis(210));
        }
        touch(&mut cx, TouchPhase::Moved, a + point(px(0.), px(12.)));
        touch(&mut cx, TouchPhase::Moved, d);
        cx.simulate_mouse_move(a, None, Modifiers::none());
        assert_eq!(view.read_with(&cx, |v, _| v.preview()).is_some(), held);
        touch(&mut cx, TouchPhase::Cancelled, d);
        assert_eq!(at(&mut cx, "A"), a);
    }
}

#[gpui::test]
fn horizontal_ignores_vertical_motion_and_moves_backwards(cx: &mut TestAppContext) {
    let (view, mut cx) = open(Layout::Horizontal, cx);
    let d = at(&mut cx, "D");
    let a = at(&mut cx, "A");
    press(&mut cx, d);
    drag(&mut cx, d + point(px(0.), px(80.)));
    assert_eq!(view.read_with(&cx, |v, _| v.preview()), None);
    drag(&mut cx, d - point(px(5.), px(0.)));
    drag(&mut cx, a);
    assert_eq!(
        view.read_with(&cx, |v, _| v.preview()),
        Some(Reorder { from: 3, to: 0 })
    );
    release(&mut cx, a);
    assert_eq!(at(&mut cx, "D"), a);
    assert_eq!(at(&mut cx, "A").x, a.x + px(40.));
}

#[gpui::test]
fn dragging_a_clickable_item_clears_its_pending_click(cx: &mut TestAppContext) {
    let clicks = std::rc::Rc::new(std::cell::Cell::new(0));
    let counter = clicks.clone();
    let item = Item::new("A", move |_, _| {
        let counter = counter.clone();
        div()
            .id("clickable")
            .debug_selector(|| "A".into())
            .h(px(40.))
            .on_click(move |_, _, _| counter.set(counter.get() + 1))
    });
    let (_view, mut cx) =
        cx.add_window_view(|w, cx| ReorderView::new(Layout::Vertical, [item], w, cx));
    cx.simulate_resize(size(px(400.), px(300.)));
    cx.run_until_parked_with_frame();
    let a = at(&mut cx, "A");
    let outside = a + point(px(0.), px(100.));
    press(&mut cx, a);
    drag(&mut cx, outside);
    release(&mut cx, outside);
    press(&mut cx, outside);
    release(&mut cx, a);
    assert_eq!(clicks.get(), 0);
    cx.simulate_click(a, Modifiers::none());
    assert_eq!(clicks.get(), 1);

    touch(&mut cx, TouchPhase::Started, a);
    cx.advance_clock(Duration::from_millis(210));
    touch(&mut cx, TouchPhase::Moved, a + point(px(0.), px(12.)));
    press(&mut cx, a);
    touch(&mut cx, TouchPhase::Ended, a);
    release(&mut cx, a);
    assert_eq!(clicks.get(), 2);
}
