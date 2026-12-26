//! Collapsible panels as stacked headers or as columns opened from a rail.
//!
//! [`Dock`] owns which panels are open, pinned and sized. The host gives each panel one view, which
//! the dock keeps while the panel closes, floats, moves or opens in its own window.

mod activator;
mod breadcrumbs;
mod columns;
mod detach;
mod flyout;
mod label;
mod metrics;
mod overlay;
mod panel;
mod parts;
mod pointer;
mod rail;
mod render;
mod stack;
mod view;

pub use breadcrumbs::DockBreadcrumbs;
pub use metrics::Density;
pub use panel::{Badge, DockPanel, PanelLook, PanelSlot};
pub use view::{Appearance, Dock, DockLook, DockViewEvent};
