// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten in Rust. See ../UPSTREAM.md.
//! A financial chart engine with no rendering dependency.
//!
//! [`ChartModel`] keeps bars, the time scale and price scales consistent. A painter reads
//! coordinates from it and draws the shapes from [`geometry`].

pub mod animation;
pub mod calendar;
pub mod crosshair;
pub mod data_layer;
pub mod format;
pub mod geometry;
pub mod layout;
pub mod math;
pub mod model;
pub mod plot_list;
pub mod price_range;
pub mod price_scale;
mod price_ticks;
pub mod series;
mod tick_marks;
pub mod time_scale;

#[cfg(test)]
mod tests;

pub use crosshair::{Crosshair, CrosshairMode};
pub use data_layer::{DataError, Item, SeriesId};
pub use format::PriceFormat;
pub use model::{ChartModel, ChartOptions};
pub use plot_list::{Color, Plot, TimeIndex};
pub use price_range::{PriceRange, PriceScaleMode};
pub use price_scale::PriceScaleOptions;
pub use series::SeriesKind;
pub use time_scale::{TimeScaleOptions, VisibleRange};
