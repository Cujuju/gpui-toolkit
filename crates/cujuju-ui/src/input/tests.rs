use super::*;
use gpui::{EntityInputHandler, Modifiers, MouseButton, TestAppContext, point, px};

#[gpui::test]
fn keyboard_clipboard_and_history_are_scoped_to_focus(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let (field, ref mut cx) = cx.add_window_view(|w, cx| {
        let field = TextInput::new("a🪐", cx);
        w.focus(&field.focus, cx);
        field
    });
    cx.run_until_parked_with_frame();
    let command = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    let read = |cx: &gpui::VisualTestContext| field.read_with(cx, |s, _| s.text().to_owned());
    cx.simulate_keystrokes(&format!("shift-left {command}-c"));
    assert_eq!(
        cx.update(|_, cx| cx
            .read_clipboard(gpui::ClipboardKind::Standard)
            .unwrap()
            .text()
            .unwrap()),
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
    let (field, ref mut cx) = cx.add_window_view(|w, cx| {
        let field = TextInput::new("🪐", cx);
        w.focus(&field.focus, cx);
        field
    });
    cx.run_until_parked_with_frame();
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
    cx.run_until_parked_with_frame();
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
    let (field, ref mut cx) = cx.add_window_view(|w, cx| {
        let input = TextInput::multiline("🪐\r\nb", 2, cx);
        w.focus(&input.focus, cx);
        input
    });
    cx.run_until_parked_with_frame();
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
    let (field, ref mut cx) = cx.add_window_view(|w, cx| {
        let field = TextInput::new("a🪐東京", cx)
            .aria_label("Hidden field")
            .masked(true);
        w.focus(&field.focus, cx);
        field
    });
    cx.simulate_accessibility_activation();
    cx.update(|_, cx| {
        cx.write_clipboard(
            gpui::ClipboardKind::Standard,
            ClipboardItem::new_string("unchanged".into()),
        )
    });
    let cmd = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    cx.simulate_keystrokes(&format!("{cmd}-a {cmd}-c {cmd}-x"));
    cx.run_until_parked_with_frame();
    cx.update(|w, cx| {
        let tree = format!("{:?}", w.debug_a11y_tree_json());
        assert!(
            tree.contains("Hidden field") && !tree.contains("東京"),
            "{tree}"
        );
        assert_eq!(
            cx.read_clipboard(gpui::ClipboardKind::Standard)
                .unwrap()
                .text()
                .unwrap(),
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
        assert_eq!(
            cx.read_clipboard(gpui::ClipboardKind::Standard)
                .unwrap()
                .text()
                .unwrap(),
            "a🪐東京"
        );
        field.update(cx, |s, cx| s.set_masked(true, w, cx));
    });
    cx.run_until_parked_with_frame();
    cx.update(|w, _| assert!(!format!("{:?}", w.debug_a11y_tree_json()).contains("東京")));
}

#[gpui::test]
fn masked_composition_keeps_utf16_offsets_across_lines(cx: &mut TestAppContext) {
    let (field, ref mut cx) = cx.add_window_view(|w, cx| {
        let field = TextInput::multiline("🪐\na", 2, cx).masked(true);
        w.focus(&field.focus, cx);
        field
    });
    cx.update(|w, cx| {
        field.update(cx, |s, cx| {
            s.replace_and_mark_text_in_range(None, "語", Some(1..1), w, cx);
        })
    });
    cx.run_until_parked_with_frame();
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
    let (field, ref mut cx) =
        cx.add_window_view(|_, cx| TextInput::new("one-two", cx).masked(true));
    cx.run_until_parked_with_frame();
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

#[gpui::test]
fn filtered_composition_remaps_utf16_and_preserves_line_feeds(cx: &mut TestAppContext) {
    let (field, ref mut cx) =
        cx.add_window_view(|_, cx| TextInput::multiline("", 3, cx).filter_controls());
    cx.update(|w, cx| {
        field.update(cx, |input, cx| {
            input.replace_and_mark_text_in_range(None, "a\t😀\r\nb", Some(4..6), w, cx);
            assert_eq!(input.text(), "a😀\nb");
            assert_eq!(input.selection_utf16(), 3..4);
            assert_eq!(input.marked_text_range(w, cx), Some(0..5));
            input.replace_text_in_range(None, "ab\tcd", w, cx);
            assert_eq!(input.text(), "abcd");
        })
    });
}

#[gpui::test]
fn visual_rows_share_caret_hit_and_navigation_offsets(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let (field, ref mut cx) = cx.add_window_view(|w, cx| {
        let field = TextInput::multiline(
            "alpha beta gamma delta epsilon zeta eta theta\n\n東京😀\n",
            12,
            cx,
        )
        .soft_wrap();
        w.focus(&field.focus, cx);
        field
    });
    cx.update(|w, cx| {
        w.resize(gpui::size(px(110.), px(360.)));
        w.bounds_changed(cx);
        w.draw(cx).clear(cx);
    });
    let second = field.read_with(cx, |s, _| {
        assert!(s.lines.len() > 4);
        assert_eq!(
            s.rectangles(s.editor.utf16(0..s.lines[1].start), s.bounds.unwrap())
                .len(),
            1
        );
        let bounds = s.bounds.unwrap();
        for (i, line) in s.lines.iter().enumerate() {
            let offset = line.start;
            let caret = s.rectangles(s.editor.utf16(offset..offset), bounds);
            assert_eq!(caret.len(), 1);
            assert_eq!(
                caret[0].top(),
                bounds.top() + s.row_height(bounds) * i as f32
            );
            assert_eq!(s.hit(caret[0].origin), Some(offset));
        }
        s.lines[1].start
    });
    let origin = field.read_with(cx, |s, _| {
        s.bounds.unwrap().origin + point(px(0.), s.row_height(s.bounds.unwrap()) * 1.5)
    });
    cx.simulate_click(origin, Modifiers::none());
    cx.simulate_keystrokes("home up end");
    field.read_with(cx, |s, _| assert_eq!(s.editor.cursor(), second - 1));
    cx.simulate_keystrokes("home down");
    field.read_with(cx, |s, _| assert_eq!(s.editor.cursor(), second));
}

#[gpui::test]
fn wrapped_rtl_text_keeps_source_ranges_in_order(cx: &mut TestAppContext) {
    let text = "שלום עולם שלום עולם שלום עולם שלום עולם";
    let (field, ref mut cx) =
        cx.add_window_view(|_, cx| TextInput::multiline(text, 20, cx).soft_wrap());
    cx.update(|w, cx| {
        w.resize(gpui::size(px(100.), px(520.)));
        w.bounds_changed(cx);
        w.draw(cx).clear(cx);
    });
    field.read_with(cx, |s, _| {
        assert!(s.lines.len() >= 3);
        assert_eq!(
            s.lines
                .iter()
                .map(|l| l.shaped.text.as_ref())
                .collect::<String>(),
            text
        );
    });
}

#[gpui::test]
fn end_before_soft_break_stays_on_grapheme_boundary(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let value = "e\u{301}".repeat(32);
    let (field, ref mut cx) = cx.add_window_view(|w, cx| {
        let input = TextInput::multiline(&value, 12, cx).soft_wrap();
        w.focus(&input.focus, cx);
        input
    });
    cx.update(|w, cx| {
        w.resize(gpui::size(px(100.), px(360.)));
        w.bounds_changed(cx);
        w.draw(cx).clear(cx);
        field.update(cx, |s, _| s.editor.move_to(0, false));
    });
    cx.simulate_keystrokes("end");
    field.read_with(cx, |s, _| {
        assert_eq!(s.editor.cursor(), s.lines[1].start - "e\u{301}".len())
    });
}

#[gpui::test]
fn ime_coordinates_invalidate_only_when_focused_caret_changes(cx: &mut TestAppContext) {
    struct ToggleHost {
        mounted: bool,
        input: gpui::Entity<TextInput>,
    }
    impl Render for ToggleHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().when(self.mounted, |d| d.child(self.input.clone()))
        }
    }

    cx.update(bind_input_keys);
    let (host, ref mut cx) = cx.add_window_view(|_, cx| ToggleHost {
        mounted: true,
        input: cx.new(|cx| TextInput::multiline("ab", 3, cx)),
    });
    let field = host.read_with(cx, |h, _| h.input.clone());
    let draw = |cx: &mut gpui::VisualTestContext| {
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            w.run_next_frame_callbacks(cx)
        })
    };

    // Unfocused input schedules no IME coordinate invalidation.
    assert_eq!(draw(cx), 0);

    // Focusing schedules one invalidation; steady-state repaint schedules zero.
    cx.update(|w, cx| {
        let focus = field.read(cx).focus.clone();
        w.focus(&focus, cx);
    });
    assert_eq!(draw(cx), 1);
    cx.update(|_, cx| field.update(cx, |_, cx| cx.notify()));
    assert_eq!(draw(cx), 0);

    // Caret moves, edits, newlines, and multiline marked text each invalidate once.
    cx.update(|w, cx| field.update(cx, |s, cx| s.insert("cd", w, cx)));
    assert_eq!(draw(cx), 1);

    cx.update(|w, cx| field.update(cx, |s, cx| s.step(false, false, w, cx)));
    assert_eq!(draw(cx), 1);

    cx.update(|w, cx| field.update(cx, |s, cx| s.insert("\n", w, cx)));
    assert_eq!(draw(cx), 1);

    // Single-line marked text shares the caret's anchor; crossing to a new line moves it.
    cx.update(|w, cx| {
        field.update(cx, |s, cx| {
            s.replace_and_mark_text_in_range(None, "あ", None, w, cx);
        });
    });
    assert_eq!(draw(cx), 0);
    cx.update(|w, cx| {
        field.update(cx, |s, cx| {
            s.replace_and_mark_text_in_range(None, "あ\nい", None, w, cx);
        });
    });
    assert_eq!(draw(cx), 1);

    // Blur clears cached bounds without invalidating; refocus invalidates again.
    cx.update(|w, cx| w.blur(cx));
    assert_eq!(draw(cx), 0);
    cx.update(|w, cx| {
        let focus = field.read(cx).focus.clone();
        w.focus(&focus, cx);
    });
    assert_eq!(draw(cx), 1);

    // Removing a focused input without painting unfocused still invalidates when remounted.
    cx.update(|_, cx| {
        host.update(cx, |h, cx| {
            h.mounted = false;
            cx.notify();
        });
    });
    assert_eq!(draw(cx), 0);
    cx.update(|w, cx| {
        host.update(cx, |h, cx| {
            h.mounted = true;
            cx.notify();
        });
        let focus = field.read(cx).focus.clone();
        w.focus(&focus, cx);
    });
    assert_eq!(draw(cx), 1);
}
