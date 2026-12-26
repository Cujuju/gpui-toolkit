//! StockApp's expected-move cone: how far options say the price may move by an expiry.

use cujuju_charts_gpui::{AxisTag, Overlay, PaneView, text_on};
use gpui::{App, Bounds, Hsla, PathBuilder, Pixels, Window, fill, point, px, size};

const EDGE_WIDTH: Pixels = px(1.0);
const EDGE_DASH: [Pixels; 2] = [px(4.0), px(4.0)];
const SIGMA_DASH: [Pixels; 2] = [px(1.0), px(3.0)];
/// Finer segments are invisible on a square-root curve.
const SAMPLE_SPACING: f64 = 2.0;
/// Light enough that candles behind the cone stay readable.
const FILL_ALPHA: f32 = 0.08;
const TAG_GAP: f64 = 4.0;
const TAG_PADDING: f64 = 3.0;
const TAG_HEIGHT_PER_FONT_SIZE: f64 = 1.5;
/// A slot's left edge from its centre.
const HALF_SLOT: f64 = 0.5;

pub struct Cone {
    /// Live price that the cone starts from.
    pub anchor: f64,
    /// Expected move at the expiry, in price.
    pub expected_move: f64,
    /// Slot of the newest bar.
    pub last_slot: f64,
    /// Start and end, in slots after the left edge of the newest bar.
    pub start: f64,
    pub end: f64,
    pub expiry: &'static str,
    pub up: Hsla,
    pub down: Hsla,
}

/// One edge: the direction of the move and its size relative to the expected move.
#[derive(Clone, Copy)]
struct Edge {
    sign: f64,
    scale: f64,
}

/// A straddle prices about σ·√(2/π) of the move.
fn sigma_per_straddle() -> f64 {
    (std::f64::consts::PI / 2.0).sqrt()
}

impl Cone {
    fn color(&self, edge: Edge) -> Hsla {
        if edge.sign > 0.0 { self.up } else { self.down }
    }

    fn price(&self, edge: Edge, offset: f64) -> f64 {
        let passed = ((offset - self.start) / (self.end - self.start)).clamp(0.0, 1.0);
        self.anchor + edge.sign * edge.scale * self.expected_move * passed.sqrt()
    }

    fn slot(&self, offset: f64) -> f64 {
        self.last_slot - HALF_SLOT + offset
    }

    /// Visible offsets, always with both ends. Empty when the cone is out of view.
    fn samples(&self, view: &PaneView) -> Vec<f64> {
        let Some(slots) = view.slots() else {
            return Vec::new();
        };
        let from = self.start.max(slots.from - self.slot(0.0));
        let to = self.end.min(slots.to - self.slot(0.0));
        if to <= from {
            return Vec::new();
        }
        let step = SAMPLE_SPACING / view.model().time_scale().bar_spacing();
        let count = ((to - from) / step).ceil() as usize;
        (0..count)
            .map(|sample| from + sample as f64 * step)
            .chain([to])
            .collect()
    }

    fn paint_edge(&self, edge: Edge, dash: &[Pixels], view: &PaneView, window: &mut Window) {
        let points: Vec<_> = self
            .samples(view)
            .into_iter()
            .filter_map(|offset| {
                Some(view.at(view.x(self.slot(offset)), view.y(self.price(edge, offset))?))
            })
            .collect();
        let (Some(first), Some(last), Some(anchor)) =
            (points.first(), points.last(), view.y(self.anchor))
        else {
            return;
        };
        let anchor = view.at(0.0, anchor).y;
        if edge.scale == 1.0 {
            let mut area = PathBuilder::fill();
            area.move_to(point(first.x, anchor));
            points.iter().for_each(|&at| area.line_to(at));
            area.line_to(point(last.x, anchor));
            area.close();
            if let Ok(area) = area.build() {
                window.paint_path(area, self.color(edge).opacity(FILL_ALPHA));
            }
        }
        let mut line = PathBuilder::stroke(EDGE_WIDTH).dash_array(dash);
        line.move_to(*first);
        points.iter().skip(1).for_each(|&at| line.line_to(at));
        if let Ok(line) = line.build() {
            window.paint_path(line, self.color(edge));
        }
    }

    /// Names the expiry at the end of an edge, on whichever side has room.
    fn paint_end_tag(
        &self,
        edge: Edge,
        owner: &str,
        view: &PaneView,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(y) = view.y(self.price(edge, self.end)) else {
            return;
        };
        let sign = if edge.sign > 0.0 { '+' } else { '\u{2212}' };
        let text = format!("{owner} {sign}{:.2}", edge.scale * self.expected_move);
        let color = self.color(edge);
        let line = view.text().shape(text, text_on(color), window);
        let width = f64::from(f32::from(line.width())) + 2.0 * TAG_PADDING;
        let height = view.font_size() * TAG_HEIGHT_PER_FONT_SIZE;
        let x = view.x(self.slot(self.end));
        let fits = x + TAG_GAP + width <= view.width();
        let left = if fits {
            x + TAG_GAP
        } else {
            x - TAG_GAP - width
        };
        let tag = Bounds::new(
            view.at(left, y - height / 2.0),
            size(px(width as f32), px(height as f32)),
        );
        window.paint_quad(fill(tag, color));
        view.text()
            .paint(&line, view.at(left + TAG_PADDING, y), window, cx);
    }
}

const EXPECTED: [Edge; 2] = [
    Edge {
        sign: 1.0,
        scale: 1.0,
    },
    Edge {
        sign: -1.0,
        scale: 1.0,
    },
];

impl Overlay for Cone {
    fn paint(&self, view: &PaneView, window: &mut Window, cx: &mut App) {
        let sigma = EXPECTED.map(|edge| Edge {
            scale: sigma_per_straddle(),
            ..edge
        });
        window.paint_layer(|window| {
            for edge in EXPECTED {
                self.paint_edge(edge, &EDGE_DASH, view, window);
            }
            for edge in sigma {
                self.paint_edge(edge, &SIGMA_DASH, view, window);
            }
        });
        if view
            .slots()
            .is_some_and(|slots| self.slot(self.end) <= slots.to)
        {
            let height = view.font_size() * TAG_HEIGHT_PER_FONT_SIZE;
            for (edge, wider) in EXPECTED.into_iter().zip(sigma) {
                self.paint_end_tag(edge, self.expiry, view, window, cx);
                let y = |edge| view.y(self.price(edge, self.end)).unwrap_or_default();
                if (y(edge) - y(wider)).abs() >= height {
                    self.paint_end_tag(wider, "1σ", view, window, cx);
                }
            }
        }
    }

    /// The price where each edge leaves the view, held inside the pane.
    fn axis_tags(&self, view: &PaneView) -> Vec<AxisTag> {
        let Some(slots) = view.slots() else {
            return Vec::new();
        };
        let offset = self.end.min(slots.to - self.slot(0.0));
        if offset < self.start {
            return Vec::new();
        }
        let half = view.font_size() * TAG_HEIGHT_PER_FONT_SIZE / 2.0;
        let tag = |edge: Edge| {
            let price = self.price(edge, offset);
            Some(AxisTag {
                y: view.y(price)?.min(view.height() - half).max(half),
                text: format!("{price:.2}"),
                color: self.color(edge),
            })
        };
        EXPECTED.into_iter().filter_map(tag).collect()
    }
}
