use super::*;
use gpui::{EntityInputHandler, Modifiers, MouseButton, TestAppContext, point, px};

#[gpui::test]
fn keyboard_clipboard_and_history_are_scoped_to_focus(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let (field, cx) = cx.add_window_view(|w, cx| {
        let field = TextInput::new("a🪐", cx);
        w.focus(&field.focus, cx);
        field
    });
    cx.run_until_parked();
    let command = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    let read = |cx: &gpui::VisualTestContext| field.read_with(cx, |s, _| s.text().to_owned());
    cx.simulate_keystrokes(&format!("shift-left {command}-c"));
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        "🪐"
    );
    cx.simulate_keystrokes(&format!("{command}-x"));
    assert_eq!(read(cx), "a");
    cx.simulate_keystrokes(&format!("home {command}-v"));
    assert_eq!(read(cx), "🪐a");
    cx.simulate_keystrokes(&format!("{command}-z"));
    assert_eq!(read(cx), "a");
    cx.simulate_keystrokes(&format!("{command}-shift-z"));
    assert_eq!(read(cx), "🪐a");
    cx.simulate_keystrokes(&format!("{command}-a backspace"));
    assert_eq!(read(cx), "");
    cx.simulate_input("rust");
    assert_eq!(read(cx), "rust");
    let (start, end) = field.read_with(cx, |s, _| {
        let b = s.bounds.unwrap();
        (
            point(b.left(), b.center().y),
            point(b.left() + px(80.), b.center().y),
        )
    });
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    field.read_with(cx, |s, _| assert_eq!(s.editor.selection(), 0..4));
}

#[gpui::test]
fn marked_text_round_trips_utf16_selection_bounds_and_one_undo(cx: &mut TestAppContext) {
    let (field, cx) = cx.add_window_view(|w, cx| {
        let field = TextInput::new("🪐", cx);
        w.focus(&field.focus, cx);
        field
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        field.update(cx, |s, cx| {
            s.replace_and_mark_text_in_range(None, "かな", Some(1..2), w, cx);
            assert_eq!(s.selected_text_range(false, w, cx).unwrap().range, 3..4);
            assert_eq!(s.marked_text_range(w, cx), Some(2..4));
            s.replace_and_mark_text_in_range(None, "仮名", Some(2..100), w, cx);
            assert_eq!(s.text_length_utf16(w, cx), Some(4));
            assert_eq!(s.selected_text_range(false, w, cx).unwrap().range, 4..4);
            let mut actual = None;
            assert_eq!(s.text_for_range(1..99, &mut actual, w, cx).unwrap(), "仮名");
            assert_eq!(actual, Some(2..4));
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        field.update(cx, |s, cx| {
            let b = s.bounds.unwrap();
            let range = s.bounds_for_range(2..4, b, w, cx).unwrap();
            assert!(range.size.width > px(0.));
            assert_eq!(s.character_index_for_point(range.origin, w, cx), Some(2));
            s.replace_text_in_range(None, "漢字", w, cx);
            assert!(!s.is_composing());
            assert_eq!(s.text(), "🪐漢字");
            s.editor.undo();
            assert_eq!(s.text(), "🪐");
            s.editor.redo();
            assert_eq!(s.text(), "🪐漢字");
        })
    });
}

#[gpui::test]
fn opt_in_lines_keep_breaks_and_report_each_utf16_rectangle(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    #[cfg(target_os = "macos")]
    cx.update(|cx| cx.bind_keys([KeyBinding::new("cmd-y", Redo, Some(INPUT_CONTEXT))]));
    let (field, cx) = cx.add_window_view(|w, cx| {
        let input = TextInput::multiline("🪐\r\nb", 2, cx);
        w.focus(&input.focus, cx);
        input
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        field.update(cx, |s, cx| {
            assert_eq!(s.text(), "🪐\nb");
            let bounds = s.bounds.unwrap();
            let rects = s.selection_bounds_for_range(0..4, bounds, w, cx);
            assert_eq!(rects.len(), 2);
            assert_eq!(rects[0].bottom(), rects[1].top());
            assert_eq!(s.character_index_for_point(rects[1].origin, w, cx), Some(3));
        })
    });
    cx.simulate_keystrokes("up end shift-down");
    field.read_with(cx, |s, _| assert_eq!(s.selection_utf16(), 2..4));
    cx.simulate_keystrokes("cmd-enter ctrl-enter");
    field.read_with(cx, |s, _| assert_eq!(s.selection_utf16(), 2..4));
    cx.simulate_keystrokes("enter");
    cx.simulate_input("new");
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-z cmd-y"
    } else {
        "ctrl-z ctrl-y"
    });
    field.read_with(cx, |s, _| assert_eq!(s.text(), "🪐\nnew"));
}

#[gpui::test]
fn masked_input_protects_clipboard_native_queries_and_accessibility(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let (field, cx) = cx.add_window_view(|w, cx| {
        let field = TextInput::new("a🪐東京", cx)
            .aria_label("Hidden field")
            .masked(true);
        w.focus(&field.focus, cx);
        field
    });
    cx.simulate_accessibility_activation();
    cx.write_to_clipboard(ClipboardItem::new_string("unchanged".into()));
    let cmd = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    cx.simulate_keystrokes(&format!("{cmd}-a {cmd}-c {cmd}-x"));
    cx.run_until_parked();
    cx.update(|w, cx| {
        let tree = format!("{:?}", w.debug_a11y_tree_json());
        assert!(
            tree.contains("Hidden field") && !tree.contains("東京"),
            "{tree}"
        );
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().unwrap(),
            "unchanged"
        );
        field.update(cx, |s, cx| {
            assert_eq!(s.lines[0].shaped.text.as_ref(), "••••");
            assert_eq!(s.text(), "a🪐東京");
            assert_eq!(s.selection_utf16(), 0..5);
            assert!(s.text_for_range(0..5, &mut None, w, cx).is_none());
            let bounds = s.bounds.unwrap();
            for index in [0, 1, 3, 4, 5] {
                let rect = s.bounds_for_range(index..index, bounds, w, cx).unwrap();
                assert_eq!(s.character_index_for_point(rect.origin, w, cx), Some(index));
            }
            s.set_masked(false, w, cx);
            assert_eq!(s.selection_utf16(), 0..5);
            assert_eq!(
                s.text_for_range(0..5, &mut None, w, cx).as_deref(),
                Some("a🪐東京")
            );
        });
    });
    cx.simulate_keystrokes(&format!("{cmd}-c"));
    cx.update(|w, cx| {
        assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "a🪐東京");
        field.update(cx, |s, cx| s.set_masked(true, w, cx));
    });
    cx.run_until_parked();
    cx.update(|w, _| assert!(!format!("{:?}", w.debug_a11y_tree_json()).contains("東京")));
}

#[gpui::test]
fn masked_composition_keeps_utf16_offsets_across_lines(cx: &mut TestAppContext) {
    let (field, cx) = cx.add_window_view(|w, cx| {
        let field = TextInput::multiline("🪐\na", 2, cx).masked(true);
        w.focus(&field.focus, cx);
        field
    });
    cx.update(|w, cx| {
        field.update(cx, |s, cx| {
            s.replace_and_mark_text_in_range(None, "語", Some(1..1), w, cx);
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        field.update(cx, |s, cx| {
            assert_eq!(s.marked_text_range(w, cx), Some(4..5));
            assert_eq!(s.lines[1].shaped.text.as_ref(), "••");
            let rects = s.selection_bounds_for_range(0..5, s.bounds.unwrap(), w, cx);
            assert_eq!(rects.len(), 2);
            assert_eq!(s.character_index_for_point(rects[1].origin, w, cx), Some(3));
            s.replace_text_in_range(None, "字", w, cx);
            assert_eq!(s.text(), "🪐\na字");
        })
    });
}

#[gpui::test]
fn masked_double_click_selects_the_whole_value(cx: &mut TestAppContext) {
    let (field, cx) = cx.add_window_view(|_, cx| TextInput::new("one-two", cx).masked(true));
    cx.run_until_parked();
    cx.update(|w, cx| {
        field.update(cx, |s, cx| {
            let event = MouseDownEvent {
                position: s.bounds.unwrap().origin,
                click_count: 2,
                ..Default::default()
            };
            s.press(&event, w, cx);
            assert_eq!(s.editor.selection(), 0..s.text().len());
        });
    });
}
