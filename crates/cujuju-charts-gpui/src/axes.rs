// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten for GPUI. See ../../cujuju-charts/UPSTREAM.md.
//! Price and time axes with their labels.

use cujuju_charts::layout::{BORDER_SIZE, TICK_LENGTH, spread_labels};
use cujuju_charts::{Plot, geometry::DeviceRect};
use gpui::{App, Bounds, ContentMask, Corners, Hsla, Pixels, Window, fill, point, px, size};

use crate::chart::Chart;
use crate::frame::{Frame, PaneFrame};
use crate::overlay::{AxisTag, PaneView};
use crate::shapes::DeviceArea;
use crate::text::{pixels, text_on, width};

const LABEL_RADIUS: Pixels = px(2.0);

impl Chart {
    /// Newest visible value of each labelled series on a pane.
    pub(crate) fn last_values(&self, pane: usize) -> Vec<AxisTag> {
        let scale = &self.model.panes()[pane].scale;
        let on_pane = self.model.series().iter().filter(|series| {
            series.pane() == pane && series.visible() && self.styles[series.id().0].last_value
        });
        on_pane
            .filter_map(|series| {
                let id = series.id();
                let base = self.model.first_value(id).filter(|_| !scale.is_empty())?;
                let bars = self.model.bars(id);
                let last = self.model.last_visible_bar(id)?;
                let close = bars.value(last, Plot::Close);
                Some(AxisTag {
                    y: scale.price_to_coordinate(close, base),
                    text: scale.format_price(close, base),
                    color: self.bar_color(id, last),
                })
            })
            .collect()
    }

    pub(crate) fn paint_price_axis(
        &self,
        index: usize,
        frame: &Frame,
        window: &mut Window,
        cx: &mut App,
    ) {
        let pane = &frame.panes[index];
        let area = DeviceArea {
            bounds: pane.axis,
            ratio: frame.ratio,
        };
        let border = DeviceRect {
            x: 0.0,
            y: 0.0,
            width: area.line(),
            height: area.height(),
        };
        window.with_content_mask(Some(ContentMask { bounds: pane.axis }), |window| {
            area.rect(border, self.theme.axis_border, window);
            let left = TICK_LENGTH + frame.metrics.price_padding_horizontal();
            for mark in &pane.marks {
                let line = frame
                    .text
                    .shape(mark.label.clone(), self.theme.text, window);
                let at = pane.axis.origin + point(pixels(left), pixels(mark.coordinate));
                frame.text.paint(&line, at, window, cx);
            }
            let height = frame.metrics.price_label_height();
            for tag in self.axis_tags(index, pane, frame, height) {
                self.paint_price_label(&tag, height, pane, frame, window, cx);
            }
            if let Some(tag) = self.crosshair_tag(index) {
                let height = height + 2.0 * frame.metrics.crosshair_padding();
                window.paint_layer(|window| {
                    self.paint_price_label(&tag, height, pane, frame, window, cx);
                });
            }
        });
    }

    /// Last values and overlay tags, moved apart where they would overlap.
    fn axis_tags(
        &self,
        index: usize,
        pane: &PaneFrame,
        frame: &Frame,
        height: f64,
    ) -> Vec<AxisTag> {
        let mut tags = self.last_values(index);
        for (series, overlay) in &self.overlays {
            if self.model.series()[series.0].pane() == index {
                let view = PaneView {
                    model: &self.model,
                    series: *series,
                    plot: pane.plot,
                    text: &frame.text,
                };
                tags.extend(overlay.axis_tags(&view));
            }
        }
        let mut coordinates: Vec<f64> = tags.iter().map(|tag| tag.y).collect();
        spread_labels(
            &mut coordinates,
            height,
            self.model.panes()[index].scale.height(),
        );
        for (tag, y) in tags.iter_mut().zip(coordinates) {
            tag.y = y;
        }
        tags
    }

    fn crosshair_tag(&self, pane: usize) -> Option<AxisTag> {
        let crosshair = self
            .model
            .crosshair()
            .filter(|crosshair| crosshair.pane == pane)?;
        let price = crosshair.price?;
        let base = self.model.pane_first_value(pane)?;
        Some(AxisTag {
            y: price.y,
            text: self.model.panes()[pane]
                .scale
                .format_price(price.price, base),
            color: self.theme.crosshair_label,
        })
    }

    fn paint_price_label(
        &self,
        tag: &AxisTag,
        height: f64,
        pane: &PaneFrame,
        frame: &Frame,
        window: &mut Window,
        cx: &mut App,
    ) {
        let padding = frame.metrics.price_padding_horizontal();
        let line = frame
            .text
            .shape(tag.text.clone(), text_on(tag.color), window);
        let left = TICK_LENGTH + padding;
        let area = DeviceArea {
            bounds: pane.axis,
            ratio: frame.ratio,
        };
        // The height has the parity of a line, so that the label is centred on its price line.
        let mut device_height = area.round(height);
        if device_height % 2.0 != area.line() % 2.0 {
            device_height += 1.0;
        }
        let middle = area.round(tag.y);
        let top =
            middle - (area.line() / 2.0).floor() - ((device_height - area.line()) / 2.0).floor();
        let bounds = Bounds::new(
            pane.axis.origin + point(px(0.0), pixels(top / frame.ratio)),
            size(
                pixels(BORDER_SIZE + left + width(&line).ceil() + padding),
                pixels(device_height / frame.ratio),
            ),
        );
        let corners = Corners {
            top_right: LABEL_RADIUS,
            bottom_right: LABEL_RADIUS,
            ..Corners::default()
        };
        // Opaque even for translucent series, or tick labels would show through.
        window.paint_quad(fill(bounds, tag.color.alpha(1.0)).corner_radii(corners));
        let at = point(pane.axis.origin.x + pixels(left), bounds.center().y);
        frame.text.paint(&line, at, window, cx);
    }

    pub(crate) fn paint_time_axis(&self, frame: &Frame, window: &mut Window, cx: &mut App) {
        let axis = frame.time_axis;
        let whole = Bounds::new(axis.origin, size(frame.bounds.size.width, axis.size.height));
        let area = DeviceArea {
            bounds: whole,
            ratio: frame.ratio,
        };
        let border = DeviceRect {
            x: 0.0,
            y: 0.0,
            width: area.width(),
            height: area.line(),
        };
        area.rect(border, self.theme.axis_border, window);
        let middle = pixels(frame.metrics.time_text_center());
        window.with_content_mask(Some(ContentMask { bounds: axis }), |window| {
            for mark in &frame.time_marks {
                let line = if mark.major {
                    frame.text.shape_bold(&mark.label, self.theme.text, window)
                } else {
                    frame
                        .text
                        .shape(mark.label.clone(), self.theme.text, window)
                };
                let left = pixels(mark.coordinate - width(&line) / 2.0);
                frame
                    .text
                    .paint_time(&line, axis.origin + point(left, middle), window, cx);
            }
            if let (Some(crosshair), Some(label)) =
                (self.model.crosshair(), self.model.crosshair_time_label())
            {
                let color = self.theme.crosshair_label;
                window.paint_layer(|window| {
                    paint_time_label(&label, crosshair.x, color, frame, window, cx);
                });
            }
        });
    }
}

/// The crosshair's label, kept inside the axis.
fn paint_time_label(
    label: &str,
    x: f64,
    color: Hsla,
    frame: &Frame,
    window: &mut Window,
    cx: &mut App,
) {
    let axis = frame.time_axis;
    let line = frame.text.shape(label.to_owned(), text_on(color), window);
    let padding = frame.metrics.time_padding_horizontal();
    let label_width = width(&line).round() + 2.0 * padding;
    let room = f64::from(f32::from(axis.size.width)) - label_width;
    let left = (x - label_width / 2.0).min(room).max(0.0).floor() + 0.5;
    let bounds = Bounds::new(
        axis.origin + point(pixels(left), px(0.0)),
        size(
            pixels(label_width),
            pixels(frame.metrics.time_label_height()),
        ),
    );
    let corners = Corners {
        bottom_left: LABEL_RADIUS,
        bottom_right: LABEL_RADIUS,
        ..Corners::default()
    };
    window.paint_quad(fill(bounds, color).corner_radii(corners));
    let at = point(
        pixels(left + padding),
        pixels(frame.metrics.time_text_center()),
    );
    frame.text.paint_time(&line, axis.origin + at, window, cx);
}
