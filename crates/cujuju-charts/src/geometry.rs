// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten in Rust. See ../UPSTREAM.md.
//! Shapes of candles, columns and dashes in device pixels, so that edges stay sharp.

use crate::math::js_round;

/// Rectangle in device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviceRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// A bar's position in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CandlePosition {
    pub x: f64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CandleShape {
    pub wick_above: DeviceRect,
    pub wick_below: DeviceRect,
    /// The bordered outline.
    pub frame: DeviceRect,
    /// Border thickness inside `frame`; none fills the whole frame with the border colour.
    pub border: Option<f64>,
    /// Area inside the border, if any is left.
    pub body: Option<DeviceRect>,
}

/// Between these spacings a candle is always three pixels wide.
const FIXED_WIDTH_SPACING: std::ops::RangeInclusive<f64> = 2.5..=4.0;
const FIXED_CANDLE_WIDTH: f64 = 3.0;
/// Share of the bar spacing that wide candles leave free at most.
const MAX_CANDLE_GAP: f64 = 0.2;

/// Candle width in device pixels for a bar spacing.
pub fn candle_width(bar_spacing: f64, pixel_ratio: f64) -> f64 {
    if FIXED_WIDTH_SPACING.contains(&bar_spacing) {
        return (FIXED_CANDLE_WIDTH * pixel_ratio).floor();
    }
    let from = *FIXED_WIDTH_SPACING.end();
    let growth = (from.max(bar_spacing) - from).atan() / (std::f64::consts::PI * 0.5);
    let share = 1.0 - MAX_CANDLE_GAP * growth;
    let width = (bar_spacing * share * pixel_ratio).floor();
    width
        .min((bar_spacing * pixel_ratio).floor())
        .max(pixel_ratio.floor())
}

/// Shapes for bars in time order. Neighbours never overlap.
pub fn candle_shapes(
    bars: impl IntoIterator<Item = CandlePosition>,
    bar_spacing: f64,
    pixel_ratio: f64,
) -> Vec<CandleShape> {
    let line = pixel_ratio.floor();
    let mut width = candle_width(bar_spacing, pixel_ratio);
    // An even body around an odd wick, or the reverse, would look off centre.
    if width >= 2.0 && line % 2.0 != width % 2.0 {
        width -= 1.0;
    }
    // Upstream's width rules for wicks and borders always come out at one line.
    let (wick_width, border) = (line, line);
    let hollow = bar_spacing * pixel_ratio > 2.0 * border;
    let has_body = width > border * 2.0;
    let mut wick_edge = None;
    let mut body_edge = None;

    bars.into_iter()
        .map(|bar| {
            let device = |y: f64| js_round(y * pixel_ratio);
            let top = device(bar.open.min(bar.close));
            let bottom = device(bar.open.max(bar.close));
            let (high, low) = (device(bar.high), device(bar.low));
            let center = js_round(pixel_ratio * bar.x);

            let wick_left = center - (wick_width * 0.5).floor();
            let (wick_x, wick_w) = after_edge(wick_left, wick_width, &mut wick_edge);
            let left = center - (width * 0.5).floor();
            let (frame_x, frame_w) = after_edge(left, width, &mut body_edge);

            let rect = |x, y, width, height| DeviceRect {
                x,
                y,
                width,
                height,
            };
            let inner_height = bottom - top - 2.0 * border + 1.0;
            CandleShape {
                wick_above: rect(wick_x, high, wick_w, top - high),
                wick_below: rect(wick_x, bottom + 1.0, wick_w, low - bottom),
                frame: rect(frame_x, top, frame_w, bottom - top + 1.0),
                border: hollow.then_some(border),
                body: (has_body && inner_height >= 1.0).then(|| {
                    rect(
                        left + border,
                        top + border,
                        width - 2.0 * border,
                        inner_height,
                    )
                }),
            }
        })
        .collect()
}

/// Starts after the previous shape's right edge, and records this one's.
fn after_edge(left: f64, width: f64, edge: &mut Option<f64>) -> (f64, f64) {
    let right = left + width - 1.0;
    let left = edge.map_or(left, |previous| left.max(previous + 1.0).min(right));
    *edge = Some(right);
    (left, right - left + 1.0)
}

/// Columns narrower than this are all made equally wide.
const EQUAL_WIDTH_BELOW: f64 = 4.0;

#[derive(Clone, Copy, Debug)]
struct Column {
    left: f64,
    right: f64,
    /// Whether rounding moved the centre to the right.
    rounded_up: bool,
}

/// Columns for `(time index, x, y)` in time order, growing from `base_y`.
pub fn column_shapes(
    items: &[(i32, f64, f64)],
    base_y: f64,
    bar_spacing: f64,
    pixel_ratio: f64,
) -> Vec<DeviceRect> {
    let line = pixel_ratio.floor().max(1.0);
    let base_top = js_round(base_y * pixel_ratio) - (line / 2.0).floor();
    let base_bottom = base_top + line;
    column_edges(items, bar_spacing, pixel_ratio)
        .into_iter()
        .zip(items)
        .map(|(column, &(_, _, y))| {
            let y = js_round(y * pixel_ratio);
            let (top, bottom) = if y <= base_top {
                (y, base_bottom)
            } else {
                (base_top, y - (line / 2.0).floor() + line)
            };
            DeviceRect {
                x: column.left,
                y: top,
                width: column.right - column.left + 1.0,
                height: bottom - top,
            }
        })
        .collect()
}

fn column_edges(items: &[(i32, f64, f64)], bar_spacing: f64, pixel_ratio: f64) -> Vec<Column> {
    let device_spacing = bar_spacing * pixel_ratio;
    let gap = if device_spacing.ceil() <= 1.0 {
        0.0
    } else {
        pixel_ratio.floor().max(1.0)
    };
    let width = js_round(device_spacing) - gap;
    let mut columns: Vec<Column> = items
        .iter()
        .map(|&(_, x, _)| {
            let center = js_round(x * pixel_ratio);
            let (before, after) = if width % 2.0 != 0.0 {
                ((width - 1.0) / 2.0, (width - 1.0) / 2.0)
            } else {
                (width / 2.0, width / 2.0 - 1.0)
            };
            Column {
                left: center - before,
                right: center + after,
                rounded_up: center > x * pixel_ratio,
            }
        })
        .collect();

    for position in 1..columns.len() {
        let (previous, current) = (columns[position - 1], columns[position]);
        let adjacent = items[position].0 == items[position - 1].0 + 1;
        if adjacent && current.left - previous.right != gap + 1.0 {
            if previous.rounded_up {
                columns[position - 1].right = current.left - gap - 1.0;
            } else {
                columns[position].left = previous.right + gap + 1.0;
            }
        }
    }

    let mut narrowest = device_spacing.ceil();
    for column in &mut columns {
        column.right = column.right.max(column.left);
        narrowest = narrowest.min(column.right - column.left + 1.0);
    }
    if gap > 0.0 && narrowest < EQUAL_WIDTH_BELOW {
        for column in &mut columns {
            if column.right - column.left + 1.0 > narrowest {
                if column.rounded_up {
                    column.right -= 1.0;
                } else {
                    column.left += 1.0;
                }
            }
        }
    }
    columns
}
