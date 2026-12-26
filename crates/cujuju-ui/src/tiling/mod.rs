//! Split-pane tiles the user resizes, drags to re-dock, groups as tabs, folds and places.
//!
//! [`TilingWorkspace`] owns the layout. The host renders each tile from a [`TileContext`]; returning
//! the same entity for the same tile id keeps its state through every move.

mod dock_drag;
mod edits;
mod guides;
mod options;
mod placement;
mod pointer;
mod readout;
mod render;
mod resize_drag;
mod tab_strip;
mod tile;
mod trailing;
mod workspace;

pub use guides::dock_zone_guides;
pub use options::*;
pub use readout::{Readout, ReadoutSide, resize_readout};
pub use tab_strip::{TabBoundary, TabIcon, TabReorder, TabStripOptions};
pub use tile::{TabGroup, TileContext, no_drag};
pub use workspace::TilingWorkspace;

use cujuju_workspace::tiling::LayoutRect;
use gpui::{Bounds, Pixels, point, px, size};

/// Layout math runs in `f64`; GPUI lengths are `f32`.
pub(crate) fn length(value: f64) -> Pixels {
    px(value as f32)
}

pub(crate) fn number(value: Pixels) -> f64 {
    f64::from(f32::from(value))
}

/// A workspace rectangle in window coordinates.
pub(crate) fn window_rect(rect: LayoutRect, workspace: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::new(
        workspace.origin + point(length(rect.x), length(rect.y)),
        size(length(rect.width), length(rect.height)),
    )
}
