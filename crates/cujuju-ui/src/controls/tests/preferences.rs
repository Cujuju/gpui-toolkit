use super::*;
use crate::controls::*;
use gpui::{FocusHandle, StyleRefinement, rgb};

gpui::actions!(preferences, [BoundKey]);

struct Shortcuts {
    row: FocusHandle,
    recording: bool,
    events: Log<String>,
}

#[gpui::test]
fn recorder_keeps_clear_in_scope_and_leaves_tab_to_the_host(cx: &mut TestAppContext) {
    cx.update(|cx| cx.bind_keys([gpui::KeyBinding::new("ctrl-k", BoundKey, None)]));
    let events = Log::default();
    let state = Shortcuts {
        row: cx.update(|cx| cx.focus_handle()),
        recording: false,
        events: events.clone(),
    };
    let (view, ref mut cx) = open(cx, state, |state, _, cx| {
        let owner = cx.weak_entity();
        let button_target = button_from(
            div()
                .id("rec")
                .child(keycap("K").with_style(StyleRefinement::default().min_w(px(40.)))),
            "Record",
        );
        let recorder = shortcut_recorder(button_target, state.recording, move |event, _, cx| {
            owner
                .update(cx, |v, cx| {
                    let state = &mut v.state;
                    match event {
                        ShortcutEvent::Start => {
                            state.recording = true;
                            state.events.push("start".into());
                        }
                        ShortcutEvent::Cancel => {
                            state.recording = false;
                            state.events.push("cancel".into());
                        }
                        ShortcutEvent::Key(key) => {
                            state.recording = !key.modifiers().control;
                            state.events.push(key.key().to_owned());
                        }
                    }
                    cx.notify();
                })
                .unwrap();
        })
        .focus_scope(&state.row);
        let page = state.events.clone();
        div()
            .on_action(|_: &BoundKey, _, _| panic!("the page binding ran while recording"))
            .on_key_down(move |key, window, cx| {
                if key.keystroke.key == "tab" {
                    if key.keystroke.modifiers.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                } else {
                    page.push("escaped".into());
                }
            })
            .child(
                div()
                    .id("row")
                    .track_focus(&state.row)
                    .child(button("clear", "Clear").into_div().child("Clear"))
                    .child(recorder),
            )
            .child(button("after", "After").into_div().child("After"))
            .into_any_element()
    });
    let recording = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.state.recording);
    assert!(cx.debug_bounds("Record").unwrap().size.width >= px(40.));
    click(cx, "Record");
    let focus = cx.update(|window, cx| window.focused(cx).unwrap());
    press(cx, "a");
    assert!(recording(cx));
    press(cx, "shift-tab");
    assert!(recording(cx));
    assert!(!cx.update(|w, _| focus.is_focused(w)));
    press(cx, "tab");
    assert!(cx.update(|w, _| focus.is_focused(w)));
    press(cx, "ctrl-k");
    assert!(!recording(cx));
    assert_eq!(events.take(), ["start", "a", "k"]);
    click(cx, "Record");
    press(cx, "shift-tab");
    press(cx, "escape");
    assert_eq!(events.take(), ["start", "cancel"]);
    click(cx, "Record");
    press(cx, "tab");
    assert_eq!(events.take(), ["start", "cancel"]);
    assert!(!recording(cx));
}

#[gpui::test]
fn checkbox_marks_and_disabled_state_follow_the_host(cx: &mut TestAppContext) {
    let (view, ref mut cx) = open(cx, false, |checked, window, cx| {
        let owner = cx.weak_entity();
        let check = checkbox("keep", "Keep objects", *checked, move |checked, _, cx| {
            owner
                .update(cx, |v, cx| {
                    v.state = checked;
                    cx.notify();
                })
                .unwrap();
        })
        .mark(div().size(px(10.)).debug_selector(|| "check-glyph".into()))
        .with_style(CheckboxStyle {
            indicator: StyleRefinement::default()
                .size(px(18.))
                .ml(px(4.))
                .mr(px(3.)),
            checked: StyleRefinement::default().bg(rgb(0x99c8ff)),
            ..Default::default()
        })
        .into_div(window, cx)
        .child("Keep objects");
        div()
            .id("parent")
            .on_click(|_, _, _| panic!("checkbox activated its parent"))
            .child(checkbox("off", "Off", false, |_, _, _| unreachable!()).disabled(true))
            .child(check)
            .into_any_element()
    });
    assert!(cx.debug_bounds("check-glyph").is_none());
    assert!(cx.debug_bounds("Keep objects").unwrap().size.height >= px(18.));
    click(cx, "Keep objects");
    assert!(view.read_with(cx, |v, _| v.state));
    press(cx, "space");
    assert!(!view.read_with(cx, |v, _| v.state));
    focus_next(cx);
    press(cx, "space");
    assert!(view.read_with(cx, |v, _| v.state));
    assert!(cx.debug_bounds("check-glyph").is_some());
    let tree = a11y_tree(cx);
    assert!(
        tree.contains("Keep objects") && tree.to_lowercase().contains("checkbox"),
        "{tree}"
    );
    click(cx, "Keep objects");
    assert!(!view.read_with(cx, |v, _| v.state));
    click(cx, "Off");
}

#[gpui::test]
fn swatches_leave_choice_and_activation_to_the_segment(cx: &mut TestAppContext) {
    let (view, ref mut cx) = open(cx, false, |empty, _, cx| {
        let owner = cx.weak_entity();
        let swatch = color_swatch(
            if *empty {
                None
            } else {
                Some(rgb(0x123456).into())
            },
            *empty,
        )
        .empty_mark(div().size(px(12.)).debug_selector(|| "slash".into()))
        .with_style(SwatchStyle {
            ring: StyleRefinement::default().size(px(32.)),
            ..Default::default()
        });
        seg_button("ink", "No fill")
            .role(SegRole::Radio)
            .height(36.)
            .active(*empty)
            .content(swatch)
            .on_click(move |_, cx| {
                owner
                    .update(cx, |v, cx| {
                        v.state = !v.state;
                        cx.notify();
                    })
                    .unwrap();
            })
            .into_any_element()
    });
    assert!(cx.debug_bounds("slash").is_none());
    click(cx, "No fill");
    assert!(view.read_with(cx, |v, _| v.state));
    assert!(cx.debug_bounds("slash").is_some());
    press(cx, "enter");
    assert!(!view.read_with(cx, |v, _| v.state));
}

#[gpui::test]
fn standalone_recorder_respects_disabled_buttons_and_outside_presses(cx: &mut TestAppContext) {
    let events = Log::default();
    let log = events.clone();
    let (_, ref mut cx) = open(cx, (false, log), |(active, log), _, cx| {
        let owner = cx.weak_entity();
        let log = log.clone();
        div()
            .child(shortcut_recorder(
                button_from(div().id("disabled").child("Disabled"), "Disabled").disabled(true),
                false,
                |_, _, _| panic!("disabled recorder activated"),
            ))
            .child(shortcut_recorder(
                button_from(div().id("enabled").child("Enabled"), "Enabled"),
                *active,
                move |event, _, cx| {
                    owner
                        .update(cx, |v, cx| {
                            v.state.0 = matches!(event, ShortcutEvent::Start);
                            log.push(v.state.0);
                            cx.notify();
                        })
                        .unwrap();
                },
            ))
            .child(
                div()
                    .id("outside")
                    .debug_selector(|| "Outside".to_owned())
                    .child("Outside"),
            )
            .into_any_element()
    });
    click(cx, "Disabled");
    focus_next(cx);
    press(cx, "enter");
    assert_eq!(events.take(), [true]);
    click(cx, "Outside");
    press(cx, "x");
    assert_eq!(events.take(), [false]);
}
