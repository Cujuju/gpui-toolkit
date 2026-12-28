use super::*;
use crate::{
    controls::{button, form_field, input_group, switch_from},
    modal::{cycle_panel_focus, dialog_backdrop, dialog_frame, drawer},
};

#[gpui::test]
fn switch_tracks_host_state_and_ignores_disabled_input(cx: &mut TestAppContext) {
    let (view, ref mut cx) = open(cx, (false, false), |&(on, disabled), _, cx| {
        let toggle = switch_from(
            div().id("toggle").w(px(40.)).h(px(20.)),
            "Follow",
            on,
            div().size(px(16.)).debug_selector(|| "thumb".into()),
        )
        .disabled(disabled)
        .on_click(cx.listener(|v, _, _, cx| {
            v.state.0 = !v.state.0;
            cx.notify();
        }))
        .into_div();
        form_field(div().h(px(10.)).debug_selector(|| "caption".into()), px(6.))
            .child(input_group(div().id("input").w(px(50.))).child(toggle))
            .into_any_element()
    });
    let track = cx.debug_bounds("Follow").unwrap();
    assert_eq!(
        track.top(),
        cx.debug_bounds("caption").unwrap().bottom() + px(6.)
    );
    assert_eq!(track.left(), cx.debug_bounds("thumb").unwrap().left());
    click(cx, "Follow");
    assert_eq!(track.right(), cx.debug_bounds("thumb").unwrap().right());
    press(cx, "space");
    assert!(!view.read_with(cx, |v, _| v.state.0));
    view.update(cx, |v, cx| {
        v.state.1 = true;
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    click(cx, "Follow");
    assert!(!view.read_with(cx, |v, _| v.state.0));
}

#[gpui::test]
fn drawer_stays_in_parent_and_cycles_past_the_end_marker(cx: &mut TestAppContext) {
    let handles = cx.update(|cx| {
        [
            cx.focus_handle().tab_stop(false),
            cx.focus_handle().tab_stop(true),
            cx.focus_handle().tab_stop(true),
            cx.focus_handle().tab_stop(false),
        ]
    });
    let (view, ref mut cx) = open(
        cx,
        (handles.clone(), false),
        |([scope, first, last, end], _), _, cx| {
            let owner = cx.weak_entity();
            let backdrop = dialog_backdrop("scrim", move |_, cx| {
                owner.update(cx, |v, _| v.state.1 = true).unwrap();
            });
            let panel = dialog_frame(
                div()
                    .id("drawer")
                    .w(px(120.))
                    .track_focus(scope)
                    .debug_selector(|| "panel".into()),
                "Edit",
            );
            div()
                .relative()
                .w(px(320.))
                .h(px(200.))
                .debug_selector(|| "parent".into())
                .child(button("outside", "Outside").into_div().child("Outside"))
                .child(drawer(
                    backdrop,
                    panel,
                    div().child(
                        button("first", "First")
                            .into_div()
                            .track_focus(first)
                            .child("First"),
                    ),
                    div().flex_1(),
                    div()
                        .child(
                            button("last", "Last")
                                .into_div()
                                .track_focus(last)
                                .child("Last"),
                        )
                        .child(div().id("end").track_focus(end)),
                ))
                .into_any_element()
        },
    );
    let parent = cx.debug_bounds("parent").unwrap();
    let panel = cx.debug_bounds("panel").unwrap();
    assert_eq!(panel.right(), parent.right());
    assert_eq!(panel.size.height, parent.size.height);
    let [scope, first, last, end] = handles;
    cx.update(|w, cx| {
        w.focus(&last, cx);
        cycle_panel_focus(&scope, &end, false, w, cx);
        assert!(first.is_focused(w));
        cycle_panel_focus(&scope, &end, true, w, cx);
        assert!(last.is_focused(w));
    });
    click(cx, "First");
    assert!(!view.read_with(cx, |v, _| v.state.1));
    for (start, end) in [
        (panel.center(), parent.center()),
        (parent.center(), panel.center()),
    ] {
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
        assert!(
            !view.read_with(cx, |v, _| v.state.1),
            "drag from {start:?} to {end:?} dismissed the panel"
        );
    }
    cx.simulate_click(parent.center(), Modifiers::none());
    assert!(view.read_with(cx, |v, _| v.state.1));
}
