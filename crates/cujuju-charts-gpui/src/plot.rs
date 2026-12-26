// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten for GPUI. See ../../cujuju-charts/UPSTREAM.md.
//! Grid, series and price lines inside the panes.

use cujuju_charts::geometry::{CandlePosition, DeviceRect, candle_shapes, column_shapes};
use cujuju_charts::price_scale::PriceScale;
use cujuju_charts::series::Series;
use cujuju_charts::{Plot, SeriesId, SeriesKind};
use gpui::{App, ContentMask, Hsla, LineJoin, PathBuilder, PathStyle, StrokeOptions, Window};

use crate::chart::Chart;
use crate::frame::{Frame, PaneFrame};
use crate::overlay::PaneView;
use crate::shapes::DeviceArea;
use crate::text::{ChartText, pixels};
use crate::theme::item_color;

/// Dash of the last-price line, in line widths.
const PRICE_LINE_DASH: f64 = 2.0;
/// Dash of the crosshair, in line widths.
const CROSSHAIR_DASH: f64 = 6.0;

impl Chart {
    pub(crate) fn paint_panes(&self, frame: &Frame, window: &mut Window, cx: &mut App) {
        for (index, pane) in frame.panes.iter().enumerate() {
            let area = DeviceArea {
                bounds: pane.plot,
                ratio: frame.ratio,
            };
            window.with_content_mask(Some(ContentMask { bounds: pane.plot }), |window| {
                window.paint_layer(|window| self.paint_grid(area, pane, frame, window));
                for series in self.model.series() {
                    if series.pane() == index && series.visible() {
                        window.paint_layer(|window| self.paint_series(series, area, window));
                    }
                }
                self.paint_overlays(index, pane, &frame.text, window, cx);
                window.paint_layer(|window| self.paint_price_lines(index, area, window));
                window.paint_layer(|window| self.paint_crosshair(index, area, window));
            });
        }
    }

    fn paint_grid(&self, area: DeviceArea, pane: &PaneFrame, frame: &Frame, window: &mut Window) {
        for mark in &frame.time_marks {
            area.vertical(mark.coordinate, None, self.theme.grid, window);
        }
        for mark in &pane.marks {
            area.horizontal(mark.coordinate, None, self.theme.grid, window);
        }
    }

    fn paint_series(&self, series: &Series, area: DeviceArea, window: &mut Window) {
        let id = series.id();
        let scale = &self.model.panes()[series.pane()].scale;
        let Some(base) = self.model.first_value(id).filter(|_| !scale.is_empty()) else {
            return;
        };
        match series.kind {
            SeriesKind::Candles => self.paint_candles(id, scale, base, area, window),
            SeriesKind::Line => self.paint_line(id, scale, base, area, window),
            SeriesKind::Histogram { base: from } => {
                let from = scale.price_to_coordinate(from, base);
                self.paint_columns(id, scale, base, from, area, window);
            }
        }
    }

    fn paint_candles(
        &self,
        id: SeriesId,
        scale: &PriceScale,
        base: f64,
        area: DeviceArea,
        window: &mut Window,
    ) {
        let (time, bars) = (self.model.time_scale(), self.model.bars(id));
        let Some(visible) = time.visible_range() else {
            return;
        };
        let range = bars.positions(visible.from, visible.to);
        let y = scale.bar_projection(base);
        let positions = range.clone().map(|at| CandlePosition {
            x: time.index_to_coordinate(bars.indices()[at]),
            open: y(bars.value(at, Plot::Open)),
            high: y(bars.value(at, Plot::High)),
            low: y(bars.value(at, Plot::Low)),
            close: y(bars.value(at, Plot::Close)),
        });
        let shapes = candle_shapes(positions, time.bar_spacing(), area.ratio);
        for (at, shape) in range.zip(shapes) {
            let color = self.bar_color(id, at);
            // Wick, border and body share a colour, so the frame is one filled rectangle.
            for rect in [shape.wick_above, shape.wick_below, shape.frame] {
                area.rect(rect, color, window);
            }
        }
    }

    fn paint_columns(
        &self,
        id: SeriesId,
        scale: &PriceScale,
        base: f64,
        from: f64,
        area: DeviceArea,
        window: &mut Window,
    ) {
        let (time, bars) = (self.model.time_scale(), self.model.bars(id));
        let Some(visible) = time.visible_range() else {
            return;
        };
        let range = bars.positions_with_neighbors(visible.from, visible.to);
        let y = scale.bar_projection(base);
        let items: Vec<_> = range
            .clone()
            .map(|at| {
                let index = bars.indices()[at];
                (
                    index,
                    time.index_to_coordinate(index),
                    y(bars.value(at, Plot::Close)),
                )
            })
            .collect();
        let shapes: Vec<DeviceRect> = column_shapes(&items, from, time.bar_spacing(), area.ratio);
        for (at, shape) in range.zip(shapes) {
            area.rect(shape, self.bar_color(id, at), window);
        }
    }

    fn paint_line(
        &self,
        id: SeriesId,
        scale: &PriceScale,
        base: f64,
        area: DeviceArea,
        window: &mut Window,
    ) {
        let (time, bars) = (self.model.time_scale(), self.model.bars(id));
        let Some(visible) = time.visible_range() else {
            return;
        };
        let style = self.styles[id.0];
        let mut path = PathBuilder::stroke(pixels(f64::from(style.line_width))).with_style(
            PathStyle::Stroke(StrokeOptions {
                line_width: style.line_width,
                line_join: LineJoin::Round,
                ..StrokeOptions::default()
            }),
        );
        let y = scale.bar_projection(base);
        for (position, at) in bars
            .positions_with_neighbors(visible.from, visible.to)
            .enumerate()
        {
            let x = time.index_to_coordinate(bars.indices()[at]);
            let point =
                area.bounds.origin + gpui::point(pixels(x), pixels(y(bars.value(at, Plot::Close))));
            if position == 0 {
                path.move_to(point);
            } else {
                path.line_to(point);
            }
        }
        // A path without segments cannot be built, and has nothing to show.
        if let Ok(path) = path.build() {
            window.paint_path(path, style.color);
        }
    }

    pub(crate) fn bar_color(&self, id: SeriesId, at: usize) -> Hsla {
        let (bars, style) = (self.model.bars(id), self.styles[id.0]);
        let rising = || bars.value(at, Plot::Open) <= bars.value(at, Plot::Close);
        match bars.color(at) {
            Some(color) => item_color(color),
            None if rising() => style.color,
            None => style.falling,
        }
    }

    fn paint_price_lines(&self, pane: usize, area: DeviceArea, window: &mut Window) {
        for last in self.last_values(pane) {
            area.horizontal(last.y, Some(PRICE_LINE_DASH), last.color, window);
        }
    }

    fn paint_crosshair(&self, pane: usize, area: DeviceArea, window: &mut Window) {
        let Some(crosshair) = self.model.crosshair() else {
            return;
        };
        let (color, dash) = (self.theme.crosshair, Some(CROSSHAIR_DASH));
        area.vertical(crosshair.x, dash, color, window);
        if let Some(price) = crosshair.price.filter(|_| crosshair.pane == pane) {
            area.horizontal(price.y, dash, color, window);
        }
    }

    fn paint_overlays(
        &self,
        pane: usize,
        frame: &PaneFrame,
        text: &ChartText,
        window: &mut Window,
        cx: &mut App,
    ) {
        for (series, overlay) in &self.overlays {
            if self.model.series()[series.0].pane() == pane {
                let view = PaneView {
                    model: &self.model,
                    series: *series,
                    plot: frame.plot,
                    text,
                };
                overlay.paint(&view, window, cx);
            }
        }
    }
}
