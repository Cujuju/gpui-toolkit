//! Cujuju controls rendered directly with GPUI.

pub(crate) mod a11y;
pub mod alert_dialog;
pub mod context_menu;
pub mod controls;
pub mod dock;
mod gestures;
pub mod glass;
pub mod hooks;
pub mod input;
mod layer;
pub mod modal;
pub mod notices;
pub mod patterns;
pub mod popover;
mod popup_menu;
pub mod reorder;
pub mod slider;
pub mod theme;
pub mod tiling;
pub mod title_bar;
pub mod tooltip;
pub mod virtual_log;
pub use a11y::open_window;
pub use controls::tri_state_chip;
pub use cujuju_core::{TriState, TriStateSelection};

/// Apply just the host's overrides after the control's defaults.
trait HostStyle: gpui::Styled + Sized {
    fn host_style(mut self, overrides: Option<&gpui::StyleRefinement>) -> Self {
        use gpui::prelude::*;
        if let Some(style) = overrides {
            self.style().refine(style);
        }
        self
    }
}
impl<E: gpui::Styled> HostStyle for E {}
