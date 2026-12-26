//! StockApp's trendline drawing: a plain line between two points on the chart.

use cujuju_charts_gpui::{Overlay, PaneView};
use gpui::{App, Hsla, PathBuilder, Pixels, Window};

/// A place on the chart that stays put when bars are added.
#[derive(Clone, Copy)]
pub struct Anchor {
    pub time: f64,
    pub price: f64,
}

pub struct Trendline {
    pub from: Anchor,
    pub to: Anchor,
    pub color: Hsla,
    pub width: Pixels,
}

impl Overlay for Trendline {
    fn paint(&self, view: &PaneView, window: &mut Window, _: &mut App) {
        let at = |anchor: Anchor| {
            let slot = view.model().time_scale().time_to_index(anchor.time, true)?;
            Some(view.at(view.x(f64::from(slot)), view.y(anchor.price)?))
        };
        let (Some(from), Some(to)) = (at(self.from), at(self.to)) else {
            return;
        };
        let mut line = PathBuilder::stroke(self.width);
        line.move_to(from);
        line.line_to(to);
        // Both ends on one point leave nothing to draw.
        if let Ok(line) = line.build() {
            window.paint_path(line, self.color);
        }
    }
}
