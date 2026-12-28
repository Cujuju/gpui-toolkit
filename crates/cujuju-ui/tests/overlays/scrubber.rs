use super::*;
use cujuju_ui::slider::{ScrubHandle, SliderStyle, scrubber};
use gpui::MouseButton::Left;
use std::cell::Cell;

#[derive(Clone, Default)]
struct Fixture {
    handle: ScrubHandle,
    values: Rc<RefCell<Vec<f64>>>,
    disabled: Rc<Cell<bool>>,
}

fn render(f: &Fixture, _: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let values = f.values.clone();
    let value = values.borrow().last().copied().unwrap_or(4525.);
    // 200 px of travel between the two thumb centers.
    place(100., 100., 215., 38.).child(
        scrubber(
            "position",
            "Go back",
            value,
            0. ..=9050.,
            &f.handle,
            move |v, w, _| {
                values.borrow_mut().push(v);
                w.refresh();
            },
        )
        .debug_selector("scrub")
        .value_text("0:04")
        .key_step(100.)
        .disabled(f.disabled.get())
        .disabled_opacity(0.45)
        .track_border(px(1.), gpui::rgb(0x858585))
        .with_style(SliderStyle {
            height: px(38.),
            track_height: px(8.),
            thumb_size: px(15.),
            ..Default::default()
        }),
    )
}

#[gpui::test]
fn grabs_and_keys_notify_even_at_rest(cx: &mut TestAppContext) {
    let (f, _, ref mut cx) = host(cx, |_, _| Fixture::default(), render);
    let tree: serde_json::Value = serde_json::from_str(&cx.accessible()).unwrap();
    let aria = tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .map(|node| &node["aria"])
        .find(|aria| aria["role"] == "Slider")
        .unwrap();
    assert_eq!(aria["label"], "Go back");
    assert_eq!(aria["value"], "0:04");
    assert_eq!(aria["numeric_value"], 4525.);
    assert_eq!(aria["numeric_value_step"], 100.);
    assert_eq!(aria["min_numeric_value"], 0.);
    assert_eq!(aria["max_numeric_value"], 9050.);
    for action in ["Increment", "Decrement"] {
        assert!(
            aria["on_action"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == action)
        );
    }
    let center = cx.bounds("scrub").center();
    cx.simulate_mouse_down(center, Left, Modifiers::default());
    assert_eq!(&*f.values.borrow(), &[4525.]);
    cx.simulate_keystrokes("left");
    cx.simulate_mouse_move(at(900., 119.), Left, Modifiers::default());
    cx.simulate_mouse_up(center, Left, Modifiers::default());
    for key in [
        "down", "right", "up", "end", "right", "left", "home", "home",
    ] {
        cx.simulate_keystrokes(key);
    }
    assert_eq!(
        &*f.values.borrow(),
        &[
            4525., 4500., 4400., 4500., 4600., 9050., 9050., 9000., 0., 0.
        ]
    );
}

#[gpui::test]
fn slow_motion_accumulates_outside_window_until_release_or_cancel(cx: &mut TestAppContext) {
    let (f, _, ref mut cx) = host(cx, |_, _| Fixture::default(), render);
    let center = cx.bounds("scrub").center();
    let press =
        |cx: &mut VisualTestContext| cx.simulate_mouse_down(center, Left, Modifiers::default());
    let drag = |x| at(x, -500.);
    press(cx);
    for x in 208..=215 {
        cx.simulate_mouse_move(drag(x as f32), Left, Modifiers::default());
    }
    // 7.5 px at 1/16 speed is 21.21 units. Rounding each move would give 22.
    assert_eq!(f.values.borrow().last(), Some(&4546.));
    cx.simulate_mouse_up(drag(215.), Left, Modifiers::default());
    cx.simulate_mouse_move(drag(250.), Left, Modifiers::default());
    assert_eq!(f.values.borrow().last(), Some(&4546.));
    press(cx);
    f.handle.cancel();
    cx.simulate_mouse_move(drag(300.), Left, Modifiers::default());
    assert_eq!(f.values.borrow().last(), Some(&4525.));
    press(cx);
    f.disabled.set(true);
    cx.redraw();
    let count = f.values.borrow().len();
    cx.simulate_mouse_move(drag(300.), Left, Modifiers::default());
    cx.simulate_mouse_up(center, Left, Modifiers::default());
    cx.simulate_keystrokes("end");
    cx.click_on("scrub");
    assert_eq!(f.values.borrow().len(), count);
}

#[test]
fn host_keys_keep_exact_endpoints_and_large_values() {
    let handle = ScrubHandle::default();
    let key = |key, at| handle.key(key, at, 1. ..=20_000_050., 100.);
    assert_eq!(key("right", 4525.), Some(4601.));
    assert_eq!(key("left", 20_000_050.), Some(20_000_001.));
    assert_eq!(key("right", 20_000_001.), Some(20_000_050.));
    assert_eq!(key("escape", 1.), None);
}
