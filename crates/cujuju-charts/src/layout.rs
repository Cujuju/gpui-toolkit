// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten in Rust. See ../UPSTREAM.md.
//! Sizes of panes and axes, and price labels that do not overlap.

use crate::math::{even_size, js_round};

/// Line between two panes, in pixels.
pub const SEPARATOR_HEIGHT: f64 = 1.0;
pub const BORDER_SIZE: f64 = 1.0;
pub const TICK_LENGTH: f64 = 5.0;
const MIN_LAID_OUT_PANE_HEIGHT: f64 = 2.0;
const PRICE_LABEL_OFFSET: f64 = 5.0;
/// Label width assumed before there is any label.
const EMPTY_LABEL_WIDTH: f64 = 34.0;
/// Upstream's paddings are set for this font size and scale with it.
const DESIGN_FONT_SIZE: f64 = 12.0;

/// Paddings around axis text for a font size.
#[derive(Clone, Copy, Debug)]
pub struct AxisMetrics {
    pub font_size: f64,
}

impl AxisMetrics {
    fn scaled(self, design_pixels: f64) -> f64 {
        design_pixels * self.font_size / DESIGN_FONT_SIZE
    }

    pub fn price_padding_horizontal(self) -> f64 {
        self.font_size / DESIGN_FONT_SIZE * TICK_LENGTH
    }

    pub fn price_padding_vertical(self) -> f64 {
        2.5 / DESIGN_FONT_SIZE * self.font_size
    }

    /// Extra room above and below the text of the crosshair's price label.
    pub fn crosshair_padding(self) -> f64 {
        2.0 / DESIGN_FONT_SIZE * self.font_size
    }

    pub fn price_label_height(self) -> f64 {
        self.font_size + 2.0 * self.price_padding_vertical()
    }

    pub fn time_padding_vertical(self) -> f64 {
        self.scaled(3.0)
    }

    pub fn time_padding_horizontal(self) -> f64 {
        self.scaled(9.0)
    }

    /// Centre of time-axis text below the top of the axis.
    pub fn time_text_center(self) -> f64 {
        BORDER_SIZE + TICK_LENGTH + self.time_padding_vertical() + self.font_size / 2.0
    }

    /// Height of the crosshair's time label.
    pub fn time_label_height(self) -> f64 {
        (BORDER_SIZE + TICK_LENGTH + 2.0 * self.time_padding_vertical() + self.font_size).ceil()
    }

    pub fn time_axis_height(self) -> f64 {
        let below_label = self.scaled(4.0);
        even_size(
            BORDER_SIZE
                + TICK_LENGTH
                + self.font_size
                + 2.0 * self.time_padding_vertical()
                + below_label,
        )
    }

    pub fn price_axis_width(self, widest_label: f64) -> f64 {
        let label = if widest_label == 0.0 {
            EMPTY_LABEL_WIDTH
        } else {
            widest_label
        };
        even_size(
            BORDER_SIZE
                + TICK_LENGTH
                + 2.0 * self.price_padding_horizontal()
                + PRICE_LABEL_OFFSET
                + label,
        )
    }
}

/// Splits `height` between panes, on whole device pixels. The last pane takes the rest.
pub fn pane_heights(height: f64, stretches: &[f64], pixel_ratio: f64) -> Vec<f64> {
    let separators = SEPARATOR_HEIGHT * stretches.len().saturating_sub(1) as f64;
    let available = (height - separators).max(0.0);
    let per_stretch = available / stretches.iter().sum::<f64>();
    let mut used = 0.0;
    stretches
        .iter()
        .enumerate()
        .map(|(position, stretch)| {
            let wanted = if position + 1 == stretches.len() {
                available - used
            } else {
                js_round(stretch * per_stretch * pixel_ratio) / pixel_ratio
            };
            let height = wanted.max(MIN_LAID_OUT_PANE_HEIGHT);
            used += height;
            height
        })
        .collect()
}

/// Moves label centres apart so that labels of one height do not overlap.
///
/// Labels spread away from the middle of the axis, starting with the one nearest to it.
pub fn spread_labels(coordinates: &mut [f64], label_height: f64, axis_height: f64) {
    let center = axis_height / 2.0;
    let half = (label_height / 2.0).floor();
    let original = coordinates.to_vec();
    let mut top: Vec<usize> = (0..original.len())
        .filter(|&i| original[i] <= center)
        .collect();
    let mut bottom: Vec<usize> = (0..original.len())
        .filter(|&i| original[i] > center)
        .collect();
    top.sort_by(|&a, &b| original[b].total_cmp(&original[a]));
    if !bottom.is_empty() {
        bottom.extend(top.first().copied());
    }
    bottom.sort_by(|&a, &b| original[a].total_cmp(&original[b]));

    for coordinate in coordinates.iter_mut() {
        let at = *coordinate;
        if at > -half && at < half {
            *coordinate = half;
        }
        if at > axis_height - half && at < axis_height + half {
            *coordinate = axis_height - half;
        }
    }
    spread(coordinates, &top, 1.0, label_height, axis_height);
    spread(coordinates, &bottom, -1.0, label_height, axis_height);
}

/// `direction` is 1 for labels going up from the centre, and -1 for labels going down.
fn spread(at: &mut [f64], order: &[usize], direction: f64, label: f64, axis: f64) {
    let Some(&first) = order.first() else {
        return;
    };
    let mut group_start = 0;
    let mut room = if direction > 0.0 {
        axis / 2.0 - (at[first] - label / 2.0)
    } else {
        at[first] - label / 2.0 - axis / 2.0
    }
    .max(0.0);
    for position in 1..order.len() {
        let previous = at[order[position - 1]];
        let current = at[order[position]];
        let nearest_free = previous - label * direction;
        if (nearest_free - current) * direction < 0.0 {
            at[order[position]] = nearest_free;
            let edge = nearest_free - direction * label / 2.0;
            let outside = if direction > 0.0 {
                edge < 0.0
            } else {
                edge > axis
            };
            if outside && room > 0.0 {
                let wanted = if direction > 0.0 {
                    -1.0 - edge
                } else {
                    edge - axis
                };
                let shift = wanted.min(room);
                for &index in &order[group_start..] {
                    at[index] += direction * shift;
                }
                room -= shift;
            }
        } else {
            group_start = position;
            room = (nearest_free - current) * direction;
        }
    }
}
