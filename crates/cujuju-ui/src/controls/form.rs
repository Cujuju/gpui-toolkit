//! Form layout and host-styled switches.
use super::{Button, button_from};
use gpui::{Div, IntoElement, Pixels, SharedString, Stateful, div, prelude::*, transparent_black};

/// Stack a label, control and optional hint. Append the control and hint as children.
pub fn form_field(label: impl IntoElement, gap: Pixels) -> Div {
    div().flex().flex_col().min_w_0().gap(gap).child(label)
}

/// Join a field to trailing actions. The wrapper owns the border and focus ring.
pub fn input_group(input: Stateful<Div>) -> Div {
    div()
        .flex()
        .items_stretch()
        .min_w_0()
        .overflow_hidden()
        .child(
            input
                .border_0()
                .rounded_none()
                .bg(transparent_black())
                .shadow(Vec::new()),
        )
}

/// A controlled switch with a host-supplied track and thumb. Attach activation with Button::on_click.
pub fn switch_from(
    track: Stateful<Div>,
    label: impl Into<SharedString>,
    checked: bool,
    thumb: impl IntoElement,
) -> Button {
    let track = track
        .flex()
        .items_center()
        .flex_none()
        .rounded_full()
        .when(checked, |d| d.justify_end())
        .when(!checked, |d| d.justify_start())
        .child(thumb);
    button_from(track, label).with_switch_state(checked)
}
