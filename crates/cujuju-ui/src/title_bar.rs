//! Platform drag behavior for a host-drawn title bar.

use gpui::{Div, InteractiveElement, MouseButton, WindowControlArea, div};

/// Put the drag area beside caption buttons so the buttons keep their pointer input.
/// Windows handles movement and snapping through the native hit-test area.
pub fn drag_area() -> Div {
    let area = div().window_control_area(WindowControlArea::Drag);
    if cfg!(windows) {
        area
    } else {
        area.on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
    }
}
