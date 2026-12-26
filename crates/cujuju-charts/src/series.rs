// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten in Rust. See ../UPSTREAM.md.
//! One set of bars drawn in a pane.

use crate::data_layer::{DataLayer, SeriesId};
use crate::format::PriceFormat;
use crate::plot_list::{Mismatch, Plot, RowShape, TimeIndex};
use crate::price_range::PriceRange;
use crate::price_scale::ScaleSource;
use crate::time_scale::VisibleRange;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SeriesKind {
    Candles,
    Line,
    /// Columns that start at `base`.
    Histogram {
        base: f64,
    },
}

impl SeriesKind {
    pub(crate) fn row_shape(self) -> RowShape {
        match self {
            Self::Candles => RowShape::Ohlc,
            Self::Line | Self::Histogram { .. } => RowShape::Single,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Series {
    pub(crate) id: SeriesId,
    pub(crate) pane: usize,
    pub kind: SeriesKind,
    pub format: PriceFormat,
    pub(crate) visible: bool,
    /// Extra prices that autoscale keeps in view, for overlays drawn with the series.
    pub(crate) extra_range: Option<PriceRange>,
}

impl Series {
    pub fn id(&self) -> SeriesId {
        self.id
    }

    pub fn pane(&self) -> usize {
        self.pane
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    /// Close of the first bar at or after the left edge of the view.
    pub(crate) fn first_value(
        &self,
        data: &DataLayer,
        visible: VisibleRange<TimeIndex>,
    ) -> Option<f64> {
        let bars = data.bars(self.id);
        let position = bars.search(visible.from, Mismatch::NearestRight)?;
        Some(bars.value(position, Plot::Close))
    }

    pub(crate) fn scale_source(
        &self,
        data: &DataLayer,
        visible: VisibleRange<TimeIndex>,
    ) -> Option<ScaleSource> {
        let first_value = self.first_value(data, visible)?;
        let plots: &[Plot] = match self.kind {
            SeriesKind::Candles => &[Plot::Low, Plot::High],
            SeriesKind::Line | SeriesKind::Histogram { .. } => &[Plot::Close],
        };
        let bars = data.bars(self.id).min_max(visible.from, visible.to, plots);
        let base = match self.kind {
            SeriesKind::Histogram { base } => Some(PriceRange::new(base, base)),
            _ => None,
        };
        let range = [bars.map(PriceRange::from), base, self.extra_range]
            .into_iter()
            .flatten()
            .reduce(PriceRange::merge);
        Some(ScaleSource { first_value, range })
    }
}
