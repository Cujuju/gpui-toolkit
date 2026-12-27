//! Shared window interactions.
mod drag;
mod escape;
mod events;
mod focus_scroll;
mod space;
mod timing;
mod tracking;

pub use crate::layer::track_activation_keys;
pub use drag::*;
pub use escape::*;
pub use events::*;
pub use focus_scroll::*;
pub use space::track_held_space;
pub(crate) use space::{claim_space, space_held, use_held_space, watch_held_space};
pub use timing::*;
pub use tracking::*;

use gpui::{App, Bounds, Edges, Global, Pixels, Size, Window, point, px};

#[derive(Default, Clone, Copy)]
pub struct FloatingInsets(pub Edges<Pixels>);
impl Global for FloatingInsets {}

impl FloatingInsets {
    pub fn bounds(self, viewport: Size<Pixels>) -> Bounds<Pixels> {
        let inset = |v: Pixels| {
            if f32::from(v).is_finite() {
                v.max(px(0.))
            } else {
                px(0.)
            }
        };
        let left = inset(self.0.left);
        let top = inset(self.0.top);
        Bounds::from_corners(
            point(left, top),
            point(
                (viewport.width - inset(self.0.right)).max(left),
                (viewport.height - inset(self.0.bottom)).max(top),
            ),
        )
    }
}

pub fn floating_bounds(window: &Window, cx: &App) -> Bounds<Pixels> {
    cx.try_global::<FloatingInsets>()
        .copied()
        .unwrap_or_default()
        .bounds(window.viewport_size())
}

#[cfg(test)]
mod tests;
