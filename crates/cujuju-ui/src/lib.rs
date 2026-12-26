//! Cujuju controls rendered directly with GPUI.

pub mod alert_dialog;
pub mod context_menu;
pub mod dock;
mod gestures;
pub mod glass;
pub mod hooks;
pub mod input;
mod layer;
pub mod notices;
pub mod patterns;
pub mod popover;
mod popup_menu;
pub mod slider;
pub mod theme;
pub mod tiling;
pub mod tooltip;
pub mod virtual_log;
pub use cujuju_core::{TriState, TriStateSelection};
use gpui::{App, Div, ElementId, Role, SharedString, Stateful, Window, div, prelude::*, rgb};

const INCLUDED: u32 = 0x10b981;
const EXCLUDED: u32 = 0xf43f5e;
const NEUTRAL: u32 = 0xe6e9ef;
const TINT: f32 = 0.15;
const HOVER_TINT: f32 = 0.25;

/// A controlled filter button. The owner applies the proposed state and requests a render.
pub fn tri_state_chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    state: TriState,
    on_cycle: impl Fn(&TriState, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    let (color, mark, accessible_label) = match state {
        TriState::Unselected => (rgb(NEUTRAL), "", label.clone()),
        TriState::Included => (rgb(INCLUDED), "✓", format!("{label}, included").into()),
        TriState::Excluded => (rgb(EXCLUDED), "✗", format!("{label}, excluded").into()),
    };
    let selected = state != TriState::Unselected;

    div()
        .id(id)
        .focusable()
        .tab_stop(true)
        .role(Role::Button)
        .aria_label(accessible_label)
        .aria_toggled(selected.into())
        .flex()
        .items_center()
        .gap_1()
        .px_3()
        .py_1()
        .rounded_full()
        .border_1()
        .border_color(color)
        .text_color(color)
        .text_sm()
        .when(selected, |chip| chip.bg(color.opacity(TINT)))
        .hover(move |style| style.bg(color.opacity(HOVER_TINT)))
        .focus_visible(|style| style.border_color(gpui::white()).underline())
        .cursor_pointer()
        .child(div().w_4().child(mark))
        .child(label)
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            on_cycle(&state.cycle(), window, cx);
        })
}
