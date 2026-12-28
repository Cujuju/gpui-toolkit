use super::*;
use crate::input::bind_input_keys;
use gpui::{
    Entity, EntityInputHandler, Modifiers, TestAppContext, VisualTestContext, point, px, size,
};

struct Host {
    height: Pixels,
    enter_keys: usize,
    input: Entity<TextInput>,
    other: FocusHandle,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .on_key_down(cx.listener(|host, event: &gpui::KeyDownEvent, window, cx| {
                if event.keystroke.key == "enter" && !window.default_prevented() {
                    host.enter_keys += 1;
                    cx.stop_propagation();
                }
            }))
            .p(px(10.))
            .child(
                div()
                    .debug_selector(|| "cell".into())
                    .w(px(60.))
                    .h(self.height)
                    .text_size(px(10.))
                    .text_center()
                    .child(self.input.clone()),
            )
            .child(div().id("other").track_focus(&self.other).child("Other"))
    }
}

fn host(
    cx: &mut TestAppContext,
    build: fn(TextInput) -> TextInput,
) -> (Entity<TextInput>, FocusHandle, VisualTestContext) {
    cx.update(bind_input_keys);
    let (host, mut visual) = cx.add_window_view(|_, cx| Host {
        enter_keys: 0,
        height: px(18.),
        input: cx.new(|cx| build(TextInput::new("12", cx))),
        other: cx.focus_handle().tab_stop(true),
    });
    let cx = &mut visual;
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked_with_frame();
    let (input, other) = host.read_with(cx, |host, _| (host.input.clone(), host.other.clone()));
    (input, other, visual)
}

fn text(input: &Entity<TextInput>, cx: &VisualTestContext) -> String {
    input.read_with(cx, |input, _| input.text().to_owned())
}

#[gpui::test]
fn a_plain_input_fills_a_compact_cell_and_centers_its_text(cx: &mut TestAppContext) {
    let (input, _, ref mut cx) = host(cx, TextInput::plain);
    let cell = cx.debug_bounds("cell").unwrap();
    assert_eq!(cell.size, size(px(60.), px(18.)));
    let (field, scroll, width) = input.read_with(cx, |input, _| {
        let line = &input.lines[0].shaped;
        (input.bounds.unwrap(), input.scroll, line.width())
    });
    assert_eq!(field, cell, "no padding or border");
    let lead = -scroll;
    let trail = field.size.width - width - lead;
    assert!(lead > px(0.) && (lead - trail).abs() < px(2.));
    // The pointer still finds the right character in centered text.
    let start = point(field.left() + lead + px(0.5), field.center().y);
    cx.simulate_click(start, Modifiers::none());
    cx.simulate_input("3");
    assert_eq!(text(&input, cx), "312");
    // Text wider than the cell scrolls to the caret instead.
    cx.simulate_keystrokes("end");
    cx.simulate_input("00000000000000000000");
    input.read_with(cx, |input, _| assert!(input.scroll > px(0.)));
}

#[gpui::test]
fn the_default_input_keeps_its_own_frame(cx: &mut TestAppContext) {
    let (input, _, ref mut cx) = host(cx, |input| input);
    let cell = cx.debug_bounds("cell").unwrap();
    let field = input.read_with(cx, |input, _| input.bounds.unwrap());
    assert_eq!(field.size.height, px(22.));
    assert!(field.left() > cell.left() + px(8.));
}

#[gpui::test]
fn the_name_and_placeholder_reach_assistive_technology(cx: &mut TestAppContext) {
    let (input, _, ref mut cx) = host(cx, |input| {
        input
            .plain()
            .placeholder("Search…")
            .aria_label("Find chips")
    });
    cx.simulate_accessibility_activation();
    cx.update(|window, cx| {
        input.update(cx, |input, cx| input.set_text("", window, cx));
    });
    cx.run_until_parked_with_frame();
    let tree = cx.update(|window, _| window.debug_a11y_tree_json());
    let tree = format!("{tree:?}");
    assert!(tree.contains("Find chips"), "{tree}");
    assert!(tree.contains("Search…"), "{tree}");
    assert_eq!(text(&input, cx), "", "the placeholder is not a value");
}

#[gpui::test]
fn a_disabled_input_blocks_edits_until_it_is_enabled(cx: &mut TestAppContext) {
    let (input, other, ref mut cx) = host(cx, TextInput::plain);
    let focus = input.read_with(cx, |input, cx| input.focus_handle(cx));
    let set_disabled = |disabled, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            input.update(cx, |input, cx| input.set_disabled(disabled, window, cx));
        });
        cx.run_until_parked_with_frame();
    };
    cx.update(|window, cx| window.focus(&focus, cx));
    cx.simulate_input("3");
    cx.update(|_, cx| {
        cx.write_clipboard(
            gpui::ClipboardKind::Standard,
            ClipboardItem::new_string("9".into()),
        )
    });
    let before = text(&input, cx);
    set_disabled(true, cx);
    assert!(cx.update(|window, _| focus.is_focused(window)));
    cx.simulate_input("4");
    let select_all = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    for key in ["backspace", "delete"] {
        cx.simulate_keystrokes(key);
    }
    for key in ["a", "x", "v", "z", "shift-z"] {
        cx.simulate_keystrokes(&format!("{select_all}-{key}"));
    }
    cx.update(|window, cx| {
        input.update(cx, |input, cx| {
            input.replace_text_in_range(None, "5", window, cx);
            input.replace_and_mark_text_in_range(None, "に", None, window, cx);
            assert!(!input.is_composing());
        });
    });
    assert_eq!(text(&input, cx), before);
    // Neither Tab nor the pointer reaches it.
    cx.update(|window, cx| window.focus(&other, cx));
    cx.update(|window, cx| window.focus_next(cx));
    assert!(cx.update(|window, _| other.is_focused(window)));
    let cell = cx.debug_bounds("cell").unwrap();
    cx.simulate_click(cell.center(), Modifiers::none());
    assert!(!cx.update(|window, _| focus.is_focused(window)));

    set_disabled(false, cx);
    assert_eq!(text(&input, cx), before);
    cx.update(|window, cx| window.focus_next(cx));
    assert!(cx.update(|window, _| focus.is_focused(window)));
    cx.simulate_input("6");
    assert_ne!(text(&input, cx), before);
}

#[gpui::test]
fn several_lines_take_a_placeholder_and_can_be_disabled(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let (host, ref mut cx) = cx.add_window_view(|_, cx| Host {
        enter_keys: 0,
        height: px(18.),
        input: cx.new(|cx| {
            TextInput::multiline("", 3, cx)
                .plain()
                .placeholder("Notes…")
                .aria_label("Notes")
        }),
        other: cx.focus_handle().tab_stop(true),
    });
    cx.update(|window, _| window.activate_window());
    cx.simulate_accessibility_activation();
    cx.run_until_parked_with_frame();
    let input = host.read_with(cx, |host, _| host.input.clone());
    let tree = cx.update(|window, _| window.debug_a11y_tree_json());
    assert!(format!("{tree:?}").contains("Notes…"));
    let focus = input.read_with(cx, |input, cx| input.focus_handle(cx));
    cx.update(|window, cx| window.focus(&focus, cx));
    cx.simulate_input("ab");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("cd");
    cx.simulate_keystrokes("cmd-enter ctrl-enter");
    host.read_with(cx, |host, _| assert_eq!(host.enter_keys, 2));
    assert_eq!(text(&input, cx), "ab\ncd");
    // The host has room for one line, so that is the line with the caret.
    let field = input.read_with(cx, |input, _| {
        let field = input.bounds.unwrap();
        let caret = input.rectangles(input.selection_utf16(), field)[0];
        assert!(field.contains(&caret.center()), "{field:?} {caret:?}");
        field
    });
    cx.simulate_click(field.origin + point(px(1.), px(3.)), Modifiers::none());
    cx.simulate_input("x");
    let edited = text(&input, cx);
    assert_eq!(edited, "ab\nxcd");
    cx.update(|window, cx| {
        input.update(cx, |input, cx| input.set_disabled(true, window, cx));
    });
    cx.run_until_parked_with_frame();
    cx.simulate_keystrokes("enter backspace");
    assert_eq!(text(&input, cx), edited);
}

#[gpui::test]
fn plain_rows_fit_and_hit_the_same_two_lines(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let (host, ref mut cx) = cx.add_window_view(|_, cx| Host {
        enter_keys: 0,
        height: px(36.),
        input: cx.new(|cx| {
            TextInput::multiline("ab\ncd", 3, cx)
                .plain()
                .with_style(TextInputStyle {
                    row_height: px(18.),
                    ..Default::default()
                })
        }),
        other: cx.focus_handle(),
    });
    cx.run_until_parked_with_frame();
    let input = host.read_with(cx, |host, _| host.input.clone());
    let field = input.read_with(cx, |input, _| {
        let field = input.bounds.unwrap();
        let lines = input.rectangles(0..5, field);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1].bottom(), field.bottom());
        field
    });
    cx.simulate_click(field.origin + point(px(1.), px(19.)), Modifiers::none());
    input.read_with(cx, |input, _| assert_eq!(input.selection_utf16(), 3..3));
    cx.simulate_keystrokes("up");
    input.read_with(cx, |input, _| assert_eq!(input.selection_utf16(), 0..0));
}

#[gpui::test]
fn padded_multiline_host_can_submit_and_restyle_without_losing_selection(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let (host, ref mut cx) = cx.add_window_view(|_, cx| Host {
        enter_keys: 0,
        height: px(66.),
        input: cx.new(|cx| {
            TextInput::multiline("one\ntwo", 3, cx)
                .plain()
                .submit_on_enter()
        }),
        other: cx.focus_handle(),
    });
    cx.simulate_accessibility_activation();
    cx.run_until_parked_with_frame();
    let input = host.read_with(cx, |host, _| host.input.clone());
    cx.update(|window, cx| {
        input.update(cx, |s, cx| {
            let event = MouseDownEvent {
                position: s.bounds.unwrap().origin + point(px(-4.), px(26.)),
                click_count: 1,
                ..Default::default()
            };
            s.press_padding(&event, window, cx);
            let inside = MouseDownEvent {
                position: s.bounds.unwrap().origin,
                ..event
            };
            s.press_padding(&inside, window, cx);
            s.set_style(
                TextInputStyle {
                    caret_width: px(2.),
                    ..Default::default()
                },
                cx,
            );
            s.set_aria_label("Path".into(), cx);
            s.set_placeholder("Destination".into(), cx);
            assert_eq!(s.selection_utf16(), 4..4);
        });
    });
    cx.run_until_parked_with_frame();
    input.read_with(cx, |s, _| assert_eq!(s.style.caret_width, px(2.)));
    let tree = cx.update(|window, _| format!("{:?}", window.debug_a11y_tree_json()));
    assert!(
        tree.contains("Path") && tree.contains("Destination"),
        "{tree}"
    );
    cx.simulate_keystrokes("enter shift-enter");
    assert_eq!(text(&input, cx), "one\n\ntwo");
    host.read_with(cx, |host, _| assert_eq!(host.enter_keys, 1));
}
