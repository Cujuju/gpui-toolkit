// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten for GPUI. See ../../cujuju-charts/UPSTREAM.md.
//! Where panes and axes go, and which labels they show.

use cujuju_charts::layout::{AxisMetrics, SEPARATOR_HEIGHT, pane_heights};
use cujuju_charts::model::TimeMark;
use cujuju_charts::price_scale::PriceMark;
use gpui::{Bounds, Pixels, Window, point, size};

use crate::chart::Chart;
use crate::text::{ChartText, pixels, width};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Region {
    Pane(usize),
    PriceAxis(usize),
    TimeAxis,
}

pub(crate) struct PaneFrame {
    pub plot: Bounds<Pixels>,
    pub axis: Bounds<Pixels>,
    pub marks: Vec<PriceMark>,
}

/// One laid-out picture of the chart.
pub(crate) struct Frame {
    pub bounds: Bounds<Pixels>,
    pub ratio: f64,
    pub metrics: AxisMetrics,
    pub text: ChartText,
    pub panes: Vec<PaneFrame>,
    pub time_axis: Bounds<Pixels>,
    pub time_marks: Vec<TimeMark>,
}

impl Chart {
    /// Sizes the model to `bounds` and collects everything the painter needs.
    pub(crate) fn lay_out(&mut self, bounds: Bounds<Pixels>, window: &Window) -> Frame {
        let ratio = f64::from(window.scale_factor());
        let snap = |value: Pixels| pixels((f64::from(f32::from(value)) * ratio).round() / ratio);
        let bounds = Bounds::new(
            point(snap(bounds.origin.x), snap(bounds.origin.y)),
            size(snap(bounds.size.width), snap(bounds.size.height)),
        );
        let font_size = self.model.options().font_size;
        let metrics = AxisMetrics { font_size };
        let text = ChartText::new(self.theme.font.clone(), pixels(font_size));
        let total_width = f64::from(f32::from(bounds.size.width));
        let panes_height =
            (f64::from(f32::from(bounds.size.height)) - metrics.time_axis_height()).max(0.0);

        let stretches: Vec<f64> = self.model.panes().iter().map(|pane| pane.stretch).collect();
        let heights = pane_heights(panes_height, &stretches, ratio);
        for (pane, &height) in heights.iter().enumerate() {
            self.model.set_pane_height(pane, height);
        }
        self.model
            .set_width((total_width - self.axis_width).max(0.0));
        let mut marks = self.price_marks();
        // The labels decide the axis width, which changes the visible bars and so the labels.
        let wanted = metrics.price_axis_width(self.widest_label(&marks, &text, window));
        if wanted > self.axis_width {
            self.axis_width = wanted;
            self.model.set_width((total_width - wanted).max(0.0));
            marks = self.price_marks();
        }

        let plot_width = (total_width - self.axis_width).max(0.0);
        let area = |x: f64, y: f64, width: f64, height: f64| {
            let origin = bounds.origin + point(pixels(x), pixels(y));
            Bounds::new(origin, size(pixels(width), pixels(height)))
        };
        let mut top = 0.0;
        let panes = heights
            .iter()
            .zip(marks)
            .map(|(&height, marks)| {
                let y = top;
                top += height + SEPARATOR_HEIGHT;
                PaneFrame {
                    plot: area(0.0, y, plot_width, height),
                    axis: area(plot_width, y, self.axis_width, height),
                    marks,
                }
            })
            .collect();
        Frame {
            bounds,
            ratio,
            metrics,
            text,
            panes,
            time_axis: area(0.0, panes_height, plot_width, metrics.time_axis_height()),
            time_marks: self.model.time_marks(),
        }
    }

    fn price_marks(&self) -> Vec<Vec<PriceMark>> {
        self.model
            .panes()
            .iter()
            .map(|pane| pane.scale.marks())
            .collect()
    }

    /// Width of the longest label that any pane shows now or under the crosshair.
    fn widest_label(&self, marks: &[Vec<PriceMark>], text: &ChartText, window: &Window) -> f64 {
        /// Fills all decimals, so that the crosshair's label fits too.
        const LONGEST_FRACTION: f64 = 0.11111111111111;
        let mut labels: Vec<String> = Vec::new();
        for (pane, marks) in marks.iter().enumerate() {
            labels.extend(marks.first().map(|mark| mark.label.clone()));
            labels.extend(marks.last().map(|mark| mark.label.clone()));
            let scale = &self.model.panes()[pane].scale;
            if let Some(base) = self
                .model
                .pane_first_value(pane)
                .filter(|_| !scale.is_empty())
            {
                let top = scale.coordinate_to_price(1.0, base);
                let bottom = scale.coordinate_to_price(scale.height() - 2.0, base);
                let lowest = top.min(bottom).floor() + LONGEST_FRACTION;
                let highest = top.max(bottom).ceil() - LONGEST_FRACTION;
                labels.extend([lowest, highest].map(|price| scale.format_price(price, base)));
            }
        }
        labels
            .into_iter()
            .map(|label| width(&text.shape(label, self.theme.text, window)).ceil())
            .fold(0.0, f64::max)
    }
}
