// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten for GPUI. See ../../cujuju-charts/UPSTREAM.md.
//! Rectangles and lines on whole device pixels.

use cujuju_charts::geometry::DeviceRect;
use gpui::{Bounds, Hsla, Pixels, Window, fill, point, size};

use crate::text::pixels;

/// Paints in device pixels relative to one area of the window.
#[derive(Clone, Copy)]
pub(crate) struct DeviceArea {
    pub bounds: Bounds<Pixels>,
    pub ratio: f64,
}

impl DeviceArea {
    /// Device pixels of a one-pixel line, as upstream draws it.
    pub fn line(self) -> f64 {
        self.ratio.floor().max(1.0)
    }

    pub fn round(self, logical: f64) -> f64 {
        (logical * self.ratio + 0.5).floor()
    }

    pub fn width(self) -> f64 {
        self.round(f64::from(f32::from(self.bounds.size.width)))
    }

    pub fn height(self) -> f64 {
        self.round(f64::from(f32::from(self.bounds.size.height)))
    }

    pub fn rect(self, rect: DeviceRect, color: Hsla, window: &mut Window) {
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        // Zoomed prices can put edges millions of pixels away, beyond what the GPU can place.
        let top = rect.y.max(-1.0);
        let bottom = (rect.y + rect.height).min(self.height() + 1.0);
        if bottom <= top {
            return;
        }
        let logical = |device: f64| pixels(device / self.ratio);
        let origin = self.bounds.origin + point(logical(rect.x), logical(top));
        let bounds = Bounds::new(origin, size(logical(rect.width), logical(bottom - top)));
        window.paint_quad(fill(bounds, color));
    }

    /// A line across the whole area at a logical y.
    pub fn horizontal(self, y: f64, dash: Option<f64>, color: Hsla, window: &mut Window) {
        let line = self.line();
        let top = self.round(y) - (line / 2.0).floor();
        dashes(
            self.width(),
            dash.map(|dash| dash * line),
            |start, length| {
                let rect = DeviceRect {
                    x: start,
                    y: top,
                    width: length,
                    height: line,
                };
                self.rect(rect, color, window);
            },
        );
    }

    /// A line down the whole area at a logical x.
    pub fn vertical(self, x: f64, dash: Option<f64>, color: Hsla, window: &mut Window) {
        let line = self.line();
        let left = self.round(x) - (line / 2.0).floor();
        dashes(
            self.height(),
            dash.map(|dash| dash * line),
            |start, length| {
                let rect = DeviceRect {
                    x: left,
                    y: start,
                    width: line,
                    height: length,
                };
                self.rect(rect, color, window);
            },
        );
    }
}

/// Splits a length into dashes with gaps of the same size.
fn dashes(length: f64, dash: Option<f64>, mut paint: impl FnMut(f64, f64)) {
    let Some(dash) = dash else {
        paint(0.0, length);
        return;
    };
    let mut start = 0.0;
    while start < length {
        paint(start, dash.min(length - start));
        start += 2.0 * dash;
    }
}
