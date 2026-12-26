//! Drawings on top of a series, such as trendlines and projections.

use cujuju_charts::{ChartModel, SeriesId, VisibleRange};
use gpui::{App, Bounds, Hsla, Pixels, Point, Window, point};

use crate::text::{ChartText, pixels};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlayId(pub(crate) usize);

/// A label on the price axis.
#[derive(Clone, Debug, PartialEq)]
pub struct AxisTag {
    /// Pixels from the top of the pane.
    pub y: f64,
    pub text: String,
    pub color: Hsla,
}

pub trait Overlay {
    /// Paints inside the pane, above its series.
    fn paint(&self, view: &PaneView, window: &mut Window, cx: &mut App);

    fn axis_tags(&self, _view: &PaneView) -> Vec<AxisTag> {
        Vec::new()
    }
}

/// Converts slots and prices to window positions for one series.
pub struct PaneView<'a> {
    pub(crate) model: &'a ChartModel,
    pub(crate) series: SeriesId,
    pub(crate) plot: Bounds<Pixels>,
    pub(crate) text: &'a ChartText,
}

impl PaneView<'_> {
    pub fn model(&self) -> &ChartModel {
        self.model
    }

    pub fn text(&self) -> &ChartText {
        self.text
    }

    pub fn width(&self) -> f64 {
        f64::from(f32::from(self.plot.size.width))
    }

    pub fn height(&self) -> f64 {
        f64::from(f32::from(self.plot.size.height))
    }

    pub fn font_size(&self) -> f64 {
        self.model.options().font_size
    }

    /// Visible slots, with fractions for partly visible ones.
    pub fn slots(&self) -> Option<VisibleRange<f64>> {
        self.model.time_scale().visible_logical_range()
    }

    /// Centre of a slot; fractions fall between slots.
    pub fn x(&self, slot: f64) -> f64 {
        self.model.time_scale().logical_to_coordinate(slot)
    }

    /// Pixels from the top of the pane, unless the series has no bar in view.
    pub fn y(&self, price: f64) -> Option<f64> {
        let scale = &self.model.panes()[self.model.series()[self.series.0].pane()].scale;
        let base = self.model.first_value(self.series)?;
        (!scale.is_empty()).then(|| scale.price_to_coordinate(price, base))
    }

    pub fn at(&self, x: f64, y: f64) -> Point<Pixels> {
        self.plot.origin + point(pixels(x), pixels(y))
    }
}
