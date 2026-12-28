use super::*;
use cujuju_ui::patterns::engine::{TEMPLATES, prepare_text, preset, workshop_regex};
use gpui::{Modifiers, TestAppContext, VisualTestContext};

fn click(cx: &mut VisualTestContext, label: &'static str) {
    let bounds = cx
        .debug_bounds(label)
        .unwrap_or_else(|| panic!("missing {label}"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked_with_frame();
}
fn replace(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a backspace"
    } else {
        "ctrl-a backspace"
    });
    cx.simulate_input(text);
    cx.run_until_parked_with_frame();
}
fn value(demo: &Entity<Demo>, cx: &VisualTestContext) -> TextMatch {
    demo.read_with(cx, |d, cx| d.builder.read(cx).value().clone())
}
#[gpui::test]
fn selection_alternative_saved_and_cancelled(cx: &mut TestAppContext) {
    cx.update(crate::bind_keys);
    let (demo, ref mut cx) = cx.add_window_view(Demo::new);
    cx.run_until_parked_with_frame();
    click(cx, "Example message");
    replace(cx, "please tell me more");
    cx.simulate_keystrokes("home right right right right right right right right right right right right shift-right shift-right");
    click(cx, "Make block");
    cx.simulate_input("us");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("passed-2").is_some());
    click(cx, "Use pattern");
    let saved = value(&demo, cx);
    assert_eq!(saved.pattern, r"/please\s+tell\s+(?:me|us)\s+more/iu");
    for (word, status) in [("me", "Matches"), ("us", "Matches"), ("them", "No match")] {
        replace(cx, &format!("please tell {word} more"));
        demo.read_with(cx, |d, cx| assert_eq!(d.status(cx), status));
    }
    click(cx, "Edit blocks");
    assert!(cx.debug_bounds("pattern-dialog").is_some());
    click(cx, "us  ×");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("pattern-dialog").is_none());
    assert_eq!(saved, value(&demo, cx));
}
#[gpui::test]
fn presets_apply_and_check_every_example(cx: &mut TestAppContext) {
    cx.update(crate::bind_keys);
    let (demo, ref mut cx) = cx.add_window_view(Demo::new);
    cx.run_until_parked_with_frame();
    for (i, label) in TEMPLATES.iter().enumerate() {
        if i > 0 {
            click(cx, "open-inline")
        }
        click(cx, label);
        assert!(cx.debug_bounds("passed-3").is_some(), "{label}");
        click(cx, "Use pattern");
        let expected = preset(i);
        assert_eq!(
            value(&demo, cx).pattern,
            workshop_regex(&expected.pattern).unwrap().to_string()
        );
        for (text, yes) in expected.examples {
            replace(cx, &text);
            let actual = demo.read_with(cx, |d, cx| d.status(cx));
            assert_eq!(
                yes,
                actual == "Matches"
                    || actual.contains('·')
                    || actual.contains("is back")
                    || actual.contains("scheduled"),
                "{text}: {actual}"
            );
        }
    }
}

#[gpui::test]
fn controlled_keyword_echo_lists_and_tester(cx: &mut TestAppContext) {
    cx.update(crate::bind_keys);
    let (demo, ref mut cx) = cx.add_window_view(Demo::new);
    cx.run_until_parked_with_frame();
    click(cx, "Cancel");
    click(cx, "keywords-input");
    cx.simulate_input("/r/");
    cx.simulate_input("mk");
    assert_eq!(value(&demo, cx).pattern, "/r/mk");
    click(cx, "Word lists");
    assert_eq!(value(&demo, cx).spec.unwrap().any_of, ["/r/mk"]);
    click(cx, "Keywords");
    click(cx, "keywords-input");
    replace(cx, "news, paper");
    click(cx, "Word lists");
    click(cx, "Contains any of");
    cx.simulate_keystrokes("backspace");
    cx.simulate_input("news,");
    cx.simulate_input("paper");
    cx.simulate_keystrokes("enter");
    click(cx, "…and none of");
    cx.simulate_input("old,");
    let current = value(&demo, cx);
    let spec = current.spec.as_ref().unwrap();
    assert_eq!(spec.any_of, ["news", "paper"]);
    assert_eq!(spec.none_of, ["old"]);
    click(cx, "Test it");
    cx.simulate_input("old news");
    assert!(
        prepare_text(&current)
            .unwrap()
            .check("old news")
            .reason
            .is_some()
    );
    click(cx, "Keywords");
    assert_eq!(value(&demo, cx).pattern, "news, paper");
}

#[gpui::test]
fn manual_validation_undo_and_narrow_footer(cx: &mut TestAppContext) {
    cx.update(crate::bind_keys);
    let (demo, ref mut cx) = cx.add_window_view(Demo::new);
    cx.run_until_parked_with_frame();
    let apply = cx.debug_bounds("Use pattern").unwrap();
    click(cx, "narrow");
    assert_eq!(apply.top(), cx.debug_bounds("Use pattern").unwrap().top());
    click(cx, "Edit regex");
    click(cx, "Regular expression");
    replace(cx, "(");
    click(cx, "Use pattern");
    assert_eq!(value(&demo, cx), TextMatch::default());
    click(cx, "Regular expression");
    replace(cx, "(?<word>Hi)");
    click(cx, "i · Ignore case");
    click(cx, "Undo");
    click(cx, "Use pattern");
    assert_eq!(value(&demo, cx).pattern, "/(?<word>Hi)/iu");
}

#[gpui::test]
fn filters_preview_blocking_and_editor_events(cx: &mut TestAppContext) {
    cx.update(crate::bind_keys);
    let (demo, ref mut cx) = cx.add_window_view(Demo::new);
    let editor = demo.read_with(cx, |d, _| d.editor.clone().unwrap());
    editor.update(cx, |s, cx| {
        s.host.meaning_blocked = Some("No provider".into());
        s.host.preview = Some(std::rc::Rc::new(|_, p, _, _| {
            let intent = p.intent.clone().unwrap_or_default();
            div().debug_selector(move || intent).into_any_element()
        }));
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    click(cx, "Filters");
    click(cx, "Similar meaning");
    assert!(cx.debug_bounds("Restock news").is_some());
    click(cx, "Use pattern");
    assert_eq!(value(&demo, cx), TextMatch::default());
    click(cx, "Meaning");
    replace(cx, "Launch");
    assert!(cx.debug_bounds("Launch").is_some());
    click(cx, "No additional filter");
    click(cx, "Use pattern");
    assert!(value(&demo, cx).workshop.is_some());
}

#[gpui::test]
fn guided_reordering_grouping_and_preset_reset(cx: &mut TestAppContext) {
    cx.update(crate::bind_keys);
    let (demo, ref mut cx) = cx.add_window_view(Demo::new);
    cx.run_until_parked_with_frame();
    click(cx, "Merge right");
    click(cx, "Ungroup");
    click(cx, "Move left");
    let editor = demo.read_with(cx, |d, _| d.editor.clone().unwrap());
    editor.read_with(cx, |s, _| {
        assert_eq!(s.draft().message, "me please tell more")
    });
    click(cx, "Connections");
    click(cx, "Up to N words");
    click(cx, "Max words");
    replace(cx, "5");
    click(cx, "Copy regex");
    let copied = cx.update(|_, cx| {
        cx.read_clipboard(gpui::ClipboardKind::Standard)
            .unwrap()
            .text()
            .unwrap()
    });
    assert!(copied.contains("{0,5}"), "{copied}");
    click(cx, "Reset");
    click(cx, "Use pattern");
    assert_eq!(value(&demo, cx).workshop.unwrap(), preset(0).pattern);
}

#[gpui::test]
fn dialog_keeps_keyboard_focus_and_returns_to_opener(cx: &mut TestAppContext) {
    cx.update(crate::bind_keys);
    let (_, ref mut cx) = cx.add_window_view(Demo::new);
    cx.run_until_parked_with_frame();
    click(cx, "Cancel");
    click(cx, "Edit regex");
    cx.simulate_keystrokes("shift-tab");
    for _ in 0..45 {
        cx.simulate_keystrokes("tab");
    }
    cx.simulate_keystrokes("escape");
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("pattern-dialog").is_none());
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("pattern-dialog").is_some());
}

#[gpui::test]
fn narrow_footer_stays_put_while_editing_live_examples(cx: &mut TestAppContext) {
    use gpui::{ScrollDelta, ScrollEvent, point};
    cx.update(crate::bind_keys);
    let (_, ref mut cx) = cx.add_window_view(Demo::new);
    cx.run_until_parked_with_frame();
    click(cx, "narrow");
    let footer = cx.debug_bounds("Use pattern").unwrap();
    let position = cx.debug_bounds("Example message").unwrap().center();
    let content_end = cx.debug_bounds("Add example").unwrap().bottom();
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), -content_end)),
        ..Default::default()
    });
    cx.run_until_parked_with_frame();
    assert_eq!(footer, cx.debug_bounds("Use pattern").unwrap());
    assert!(cx.debug_bounds("Add example").unwrap().bottom() < footer.top());
    click(cx, "Add example");
    cx.simulate_input("please tell us more");
    cx.simulate_keystrokes("enter");
    assert!(cx.debug_bounds("passed-4").is_some());
    click(cx, "expected-3");
    assert!(cx.debug_bounds("passed-3").is_some());
    click(cx, "remove-example-3");
    assert!(cx.debug_bounds("example-3").is_none());
}

#[gpui::test]
fn cleared_filter_survives_save_and_reopen(cx: &mut TestAppContext) {
    cx.update(crate::bind_keys);
    let (demo, ref mut cx) = cx.add_window_view(Demo::new);
    cx.run_until_parked_with_frame();
    click(cx, "Filters");
    for (label, field) in [("Number below", "Threshold"), ("Date within", "Days")] {
        click(cx, label);
        click(cx, field);
        replace(cx, "");
        click(cx, "Use pattern");
        assert!(cx.debug_bounds("Cancel").is_some());
    }
    click(cx, "No additional filter");
    click(cx, "Use pattern");
    let saved = value(&demo, cx);
    let json = serde_json::to_string(&saved).unwrap();
    let mut loaded = serde_json::from_str::<TextMatch>(&json).unwrap();
    assert_eq!(loaded, saved);
    use cujuju_ui::patterns::engine::Filter;
    let number = "Enter a number to compare.";
    for (filter, error) in [
        (Filter::Below, number),
        (Filter::Above, number),
        (Filter::Date, "Enter a day range up to 100 years."),
    ] {
        loaded.workshop.as_mut().unwrap().filter = filter;
        assert_eq!(prepare_text(&loaded).unwrap_err(), error);
    }
}

#[gpui::test]
fn split_at_utf16_cursor_preserves_multiline_gap(cx: &mut TestAppContext) {
    cx.update(crate::bind_keys);
    let (demo, ref mut cx) = cx.add_window_view(Demo::new);
    cx.run_until_parked_with_frame();
    click(cx, "Example message");
    replace(cx, "a🚀 \n b");
    click(cx, "Split");
    cx.simulate_keystrokes("backspace up home right right");
    click(cx, "Split here");
    click(cx, "Use pattern");
    let parts = value(&demo, cx).workshop.unwrap().parts;
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].text, "a🚀");
    assert_eq!(parts[1].gap, " \n ");
    assert_eq!(parts[1].text, "b");
}

#[gpui::test]
fn select_through_final_newline_makes_block(cx: &mut TestAppContext) {
    cx.update(crate::bind_keys);
    let (_, ref mut cx) = cx.add_window_view(Demo::new);
    cx.run_until_parked_with_frame();
    click(cx, "Example message");
    replace(cx, "hello world\n");
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    click(cx, "Make block");
    assert!(cx.debug_bounds("Add word or phrase").is_some());
}

#[gpui::test]
fn pointing_at_a_block_does_not_report_it_as_pressed(cx: &mut TestAppContext) {
    cx.update(crate::bind_keys);
    let (_, ref mut cx) = cx.add_window_view(Demo::new);
    cx.run_until_parked_with_frame();
    click(cx, "piece-0");
    let pressed = |cx: &mut VisualTestContext| {
        let nodes = crate::check_accessible("blocks", cx).into_iter();
        let pressed = nodes.filter(|aria| aria["toggled"] == "True");
        pressed
            .map(|aria| aria["label"].clone())
            .collect::<Vec<_>>()
    };
    let before = pressed(cx);
    assert!(!before.is_empty());
    let other = cx.debug_bounds("piece-1").unwrap().center();
    cx.simulate_mouse_move(other, None, Modifiers::none());
    cx.run_until_parked_with_frame();
    assert_eq!(pressed(cx), before);
}
