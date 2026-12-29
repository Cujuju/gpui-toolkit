use super::*;
use crate::controls::{ColorPicker, ColorPickerEvent, FullColorPicker};
use gpui::Entity;

fn picker(cx: &mut TestAppContext) -> (Entity<ColorPicker>, VisualTestContext) {
    cx.update(crate::input::bind_input_keys);
    let (picker, mut visual) =
        cx.add_window_view(|w, cx| ColorPicker::new("rgba(1, 2, 3, .5)", w, cx));
    visual.update(|w, _| w.activate_window());
    settle(&mut visual);
    click(&mut visual, "Choose color");
    (picker, visual)
}

fn replace(cx: &mut VisualTestContext, field: &'static str, text: &str) {
    click(cx, field);
    press(
        cx,
        if cfg!(target_os = "macos") {
            "cmd-a"
        } else {
            "ctrl-a"
        },
    );
    cx.simulate_input(text);
    settle(cx);
}

#[gpui::test]
fn escape_unwinds_one_checkpoint_at_a_time(cx: &mut TestAppContext) {
    let (picker, ref mut cx) = picker(cx);
    let value = |cx: &mut VisualTestContext| picker.read_with(cx, |p, cx| p.value(cx).to_owned());
    assert_eq!(center(cx, "#ea3323").y, center(cx, "#ad1457").y);
    assert_eq!(center(cx, "#ea3323").x, center(cx, "#7f0000").x);
    click(cx, "#ea3323");
    assert_eq!(value(cx), "#ea332380");
    click(cx, "Add custom color");
    click(cx, "Hue");
    assert_ne!(value(cx), "#ea332380");
    press(cx, "escape");
    assert_eq!(value(cx), "#ea332380");
    assert!(cx.debug_bounds("Ok").is_some());
    press(cx, "escape");
    assert_eq!(value(cx), "rgba(1, 2, 3, .5)");
    assert!(cx.debug_bounds("Ok").is_none());
}

#[gpui::test]
fn drafts_saved_menu_and_reopen(cx: &mut TestAppContext) {
    let (picker, ref mut cx) = picker(cx);
    let value = |cx: &mut VisualTestContext| picker.read_with(cx, |p, cx| p.value(cx).to_owned());
    replace(cx, "Opacity percent", "25");
    assert_eq!(value(cx), "#01020340");
    click(cx, "Add custom color");
    replace(cx, "Hex", "abc");
    assert_eq!(value(cx), "#01020340");
    press(cx, "enter");
    assert_eq!(value(cx), "#aabbcc40");
    replace(cx, "RGB", "500, 0, 0");
    press(cx, "enter");
    assert_eq!(value(cx), "#aabbcc40");
    replace(cx, "RGB", "2, 3, 4");
    click(cx, "Add");
    assert_eq!(value(cx), "#02030440");
    click(cx, "Ok");
    click(cx, "Choose color");
    let p = center(cx, "#020304");
    cx.simulate_mouse_down(p, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(p, MouseButton::Right, Modifiers::none());
    settle(cx);
    click(cx, "menu-Delete");
    assert!(cx.debug_bounds("#020304").is_none());
    click(cx, "#ffffff");
    click(cx, "Cancel");
    assert_eq!(value(cx), "#02030440");
}

#[gpui::test]
fn full_editor_drags_clamp_outside_bounds(cx: &mut TestAppContext) {
    let events = Rc::new(RefCell::new(Vec::new()));
    let (full, ref mut cx) = cx.add_window_view(|w, cx| FullColorPicker::new("#ff0000", w, cx));
    cx.update(|w, cx| {
        w.activate_window();
        let log = events.clone();
        cx.subscribe(&full, move |_, e: &ColorPickerEvent, _| {
            log.borrow_mut().push(e.clone())
        })
        .detach();
    });
    settle(cx);
    let b = cx.debug_bounds("Saturation and brightness").unwrap();
    assert_eq!(b.size.width, b.size.height);
    let end = b.bottom_right() + gpui::point(px(5.), px(5.));
    cx.simulate_mouse_down(b.center(), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    settle(cx);
    assert_eq!(
        events.borrow().last(),
        Some(&ColorPickerEvent::Change("#000000".into()))
    );
    click(cx, "Shade");
    click(cx, "Add");
    assert_eq!(
        events.borrow().last(),
        Some(&ColorPickerEvent::Commit("#800000".into()))
    );
}

#[gpui::test]
fn outside_press_keeps_live_opacity_and_closes(cx: &mut TestAppContext) {
    let (picker, ref mut cx) = picker(cx);
    click(cx, "Opacity");
    press(cx, "end");
    picker.read_with(cx, |p, cx| assert_eq!(p.value(cx), "#010203"));
    cx.simulate_click(gpui::point(px(500.), px(450.)), Modifiers::none());
    settle(cx);
    assert!(cx.debug_bounds("Ok").is_none());
    click(cx, "Choose color");
    click(cx, "#ffffff");
    click(cx, "Cancel");
    picker.read_with(cx, |p, cx| assert_eq!(p.value(cx), "#010203"));
}

#[gpui::test]
fn inline_sections_and_optional_opacity(cx: &mut TestAppContext) {
    let (_, ref mut cx) = cx.add_window_view(|w, cx| {
        crate::controls::CompactColorPicker::new("#123", w, cx)
            .with_alpha(false)
            .section(|_, _| div().debug_selector(|| "extra".into()).child("Extra"))
    });
    settle(cx);
    assert!(cx.debug_bounds("Opacity").is_none());
    assert!(cx.debug_bounds("extra").is_some());
    click(cx, "Add custom color");
    assert!(cx.debug_bounds("extra").is_none());
    click(cx, "Cancel");
    assert!(cx.debug_bounds("extra").is_some());
}

#[gpui::test]
fn outside_press_commits_pending_draft_before_next_checkpoint(cx: &mut TestAppContext) {
    let (picker, ref mut cx) = picker(cx);
    click(cx, "Add custom color");
    replace(cx, "Hex", "abc");
    cx.simulate_click(gpui::point(px(500.), px(450.)), Modifiers::none());
    settle(cx);
    picker.read_with(cx, |p, cx| assert_eq!(p.value(cx), "#aabbcc80"));
    click(cx, "Choose color");
    click(cx, "Cancel");
    picker.read_with(cx, |p, cx| assert_eq!(p.value(cx), "#aabbcc80"));
}
