//! Draws `cujuju-charts` natively in GPUI and turns mouse and trackpad input into chart moves.
//!
//! [`Chart`] is an entity that owns a [`cujuju_charts::ChartModel`]. Extra drawings implement
//! [`Overlay`].

mod axes;
mod chart;
mod frame;
mod input;
mod overlay;
mod plot;
mod shapes;
#[cfg(test)]
mod tests;
mod text;
mod theme;

pub use chart::Chart;
pub use overlay::{AxisTag, Overlay, OverlayId, PaneView};
pub use text::{ChartText, text_on};
pub use theme::{ChartTheme, SeriesStyle};
