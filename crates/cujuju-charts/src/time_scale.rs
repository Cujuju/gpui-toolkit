// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten in Rust. See ../UPSTREAM.md.
//! Horizontal axis: which bars are visible, and where each one is.

use crate::animation::{Millis, OffsetAnimation};
use crate::calendar::Time;
use crate::data_layer::TimePoints;
use crate::math::{clamp, js_round};
use crate::plot_list::TimeIndex;
use crate::tick_marks::TickMarks;

/// Scrolling keeps at least this many bars in view.
const MIN_VISIBLE_BARS: f64 = 2.0;
/// Without an explicit maximum, one bar may take half the width.
const MAX_BAR_SPACING_SHARE: f64 = 0.5;
/// One zoom step changes the bar spacing by a tenth.
const ZOOM_STEPS_PER_DOUBLING: f64 = 10.0;
/// Fractional bar positions are rounded to this many parts of a bar.
const INDEX_PRECISION: f64 = 1_000_000.0;

#[derive(Clone, Debug, PartialEq)]
pub struct TimeScaleOptions {
    /// Blank bars to the right of the newest one.
    pub right_offset: f64,
    /// Pixels per bar.
    pub bar_spacing: f64,
    pub min_bar_spacing: f64,
    pub max_bar_spacing: Option<f64>,
    pub fix_left_edge: bool,
    pub fix_right_edge: bool,
    pub lock_visible_range_on_resize: bool,
    pub right_bar_stays_on_scroll: bool,
    pub shift_visible_range_on_new_bar: bool,
    pub allow_shift_on_whitespace_replacement: bool,
    pub time_visible: bool,
    pub seconds_visible: bool,
}

impl Default for TimeScaleOptions {
    fn default() -> Self {
        Self {
            right_offset: 0.0,
            bar_spacing: 6.0,
            min_bar_spacing: 0.5,
            max_bar_spacing: None,
            fix_left_edge: false,
            fix_right_edge: false,
            lock_visible_range_on_resize: false,
            right_bar_stays_on_scroll: false,
            shift_visible_range_on_new_bar: true,
            allow_shift_on_whitespace_replacement: false,
            time_visible: false,
            seconds_visible: true,
        }
    }
}

/// Bars in view, both ends included.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisibleRange<T> {
    pub from: T,
    pub to: T,
}

#[derive(Clone, Copy, Debug)]
struct Transition {
    bar_spacing: f64,
    right_offset: f64,
}

#[derive(Debug)]
pub struct TimeScale {
    options: TimeScaleOptions,
    pub(crate) points: TimePoints,
    ticks: TickMarks,
    width: f64,
    base_index: Option<TimeIndex>,
    right_offset: f64,
    bar_spacing: f64,
    scroll_start: Option<f64>,
    scale_start: Option<f64>,
    transition: Option<Transition>,
    append_compensation: f64,
}

impl TimeScale {
    pub fn new(options: TimeScaleOptions) -> Self {
        Self {
            right_offset: options.right_offset,
            bar_spacing: options.bar_spacing,
            options,
            points: TimePoints::default(),
            ticks: TickMarks::default(),
            width: 0.0,
            base_index: None,
            scroll_start: None,
            scale_start: None,
            transition: None,
            append_compensation: 0.0,
        }
    }

    pub fn options(&self) -> &TimeScaleOptions {
        &self.options
    }

    pub fn points(&self) -> &TimePoints {
        &self.points
    }

    pub fn width(&self) -> f64 {
        self.width
    }

    pub fn bar_spacing(&self) -> f64 {
        self.bar_spacing
    }

    pub fn right_offset(&self) -> f64 {
        self.right_offset
    }

    pub fn base_index(&self) -> TimeIndex {
        self.base_index.unwrap_or(0)
    }

    /// The scroll position without the jumps that compensate for appended bars.
    pub fn kinetic_scroll_position(&self) -> f64 {
        self.right_offset + self.append_compensation
    }

    pub fn is_empty(&self) -> bool {
        self.width == 0.0 || self.points.is_empty() || self.base_index.is_none()
    }

    pub fn index_to_time(&self, index: TimeIndex) -> Option<Time> {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.points.times.get(index))
            .copied()
    }

    /// Index of `time`. With `nearest`, a time between two points gives the later one.
    pub fn time_to_index(&self, time: Time, nearest: bool) -> Option<TimeIndex> {
        let times = &self.points.times;
        let position = times.partition_point(|&t| t < time);
        match times.get(position) {
            Some(&found) if found == time || nearest => Some(position as TimeIndex),
            None if nearest && !times.is_empty() => Some(times.len() as TimeIndex - 1),
            _ => None,
        }
    }

    /// Visible bars including the parts cut off at the edges.
    pub fn visible_logical_range(&self) -> Option<VisibleRange<f64>> {
        if self.is_empty() {
            return None;
        }
        let to = self.right_offset + f64::from(self.base_index());
        Some(VisibleRange {
            from: to - self.width / self.bar_spacing + 1.0,
            to,
        })
    }

    /// Whole bar positions that touch the view. They may lie outside the data.
    pub fn visible_range(&self) -> Option<VisibleRange<TimeIndex>> {
        self.visible_logical_range().map(|range| VisibleRange {
            from: range.from.floor() as TimeIndex,
            to: range.to.ceil() as TimeIndex,
        })
    }

    pub fn index_to_coordinate(&self, index: TimeIndex) -> f64 {
        self.logical_to_coordinate(f64::from(index))
    }

    /// Centre of a bar position in pixels; fractions fall between bars.
    pub fn logical_to_coordinate(&self, logical: f64) -> f64 {
        if self.is_empty() {
            return 0.0;
        }
        let from_right = f64::from(self.base_index()) + self.right_offset - logical;
        self.width - (from_right + 0.5) * self.bar_spacing - 1.0
    }

    pub fn coordinate_to_index(&self, x: f64) -> TimeIndex {
        self.coordinate_to_logical(x).ceil() as TimeIndex
    }

    /// Fractional bar position under a pixel, where a bar's right edge is its index.
    pub fn coordinate_to_logical(&self, x: f64) -> f64 {
        let from_right = (self.width - 1.0 - x) / self.bar_spacing;
        let index = f64::from(self.base_index()) + self.right_offset - from_right;
        js_round(index * INDEX_PRECISION) / INDEX_PRECISION
    }

    pub fn set_width(&mut self, width: f64) {
        if !width.is_finite() || width <= 0.0 || width == self.width {
            return;
        }
        let previous = self.visible_logical_range();
        let old_width = std::mem::replace(&mut self.width, width);
        if self.options.lock_visible_range_on_resize && old_width != 0.0 {
            self.bar_spacing = self.bar_spacing * width / old_width;
        }
        if self.options.fix_left_edge && previous.is_some_and(|range| range.from <= 0.0) {
            self.right_offset -= js_round((old_width - width) / self.bar_spacing) + 1.0;
        }
        self.correct_bar_spacing();
        self.correct_offset();
    }

    pub fn set_right_offset(&mut self, offset: f64) {
        self.right_offset = offset;
        self.correct_offset();
    }

    pub fn set_bar_spacing(&mut self, spacing: f64) {
        self.bar_spacing = spacing;
        self.correct_bar_spacing();
        self.correct_offset();
    }

    pub fn restore_default(&mut self) {
        self.set_bar_spacing(self.options.bar_spacing);
        self.set_right_offset(self.options.right_offset);
    }

    /// Announces that `points` changed from `changed_from` on.
    pub fn points_changed(&mut self, changed_from: usize) {
        self.ticks.set_points(&self.points.weights, changed_from);
        self.correct_offset();
    }

    /// Moves the base index. A non-zero `compensation` keeps the same bars in view.
    pub fn set_base_index(&mut self, index: Option<TimeIndex>, compensation: TimeIndex) {
        self.base_index = index;
        // The new base index allows a larger offset one way only, so the order matters.
        if compensation < 0 {
            self.shift_right_offset(f64::from(compensation));
        } else {
            self.correct_offset();
        }
        self.apply_left_edge();
        if compensation > 0 {
            self.shift_right_offset(f64::from(compensation));
        }
    }

    fn shift_right_offset(&mut self, delta: f64) {
        if let Some(transition) = &mut self.transition {
            transition.right_offset -= delta;
        }
        let before = self.right_offset;
        self.set_right_offset(before - delta);
        self.append_compensation += before - self.right_offset;
    }

    /// Zooms by `scale` steps, keeping the bar under `x` in place.
    pub fn zoom(&mut self, x: f64, scale: f64) {
        let index = self.coordinate_to_logical(x);
        let spacing = self.bar_spacing;
        self.set_bar_spacing(spacing + scale * (spacing / ZOOM_STEPS_PER_DOUBLING));
        if !self.options.right_bar_stays_on_scroll {
            let moved = index - self.coordinate_to_logical(x);
            self.set_right_offset(self.right_offset + moved);
        }
    }

    pub fn start_scale(&mut self, x: f64) {
        // Upstream tests the start position for truthiness, so a scroll from zero goes on.
        if self.scroll_start.is_some_and(|start| start != 0.0) {
            self.end_scroll();
        }
        if self.scale_start.is_none() && self.transition.is_none() && !self.is_empty() {
            self.scale_start = Some(x);
            self.save_transition();
        }
    }

    pub fn scale_to(&mut self, x: f64) {
        let (Some(transition), Some(start)) = (self.transition, self.scale_start) else {
            return;
        };
        let current = clamp(self.width - x, 0.0, self.width);
        let initial = clamp(self.width - start, 0.0, self.width);
        if current != 0.0 && initial != 0.0 {
            self.set_bar_spacing(transition.bar_spacing * current / initial);
        }
    }

    pub fn end_scale(&mut self) {
        if self.scale_start.take().is_some() {
            self.transition = None;
        }
    }

    pub fn start_scroll(&mut self, x: f64) {
        if self.scroll_start.is_none() && self.transition.is_none() && !self.is_empty() {
            self.scroll_start = Some(x);
            self.save_transition();
        }
    }

    pub fn scroll_to(&mut self, x: f64) {
        if let (Some(start), Some(transition)) = (self.scroll_start, self.transition) {
            self.right_offset = transition.right_offset + (start - x) / self.bar_spacing;
            self.correct_offset();
        }
    }

    pub fn end_scroll(&mut self) {
        if self.scroll_start.take().is_some() {
            self.transition = None;
        }
    }

    pub fn animate_to_offset(&self, offset: f64, now: Millis, duration: Millis) -> OffsetAnimation {
        OffsetAnimation::new(self.right_offset, offset, now, duration)
    }

    /// Shows exactly this range, as far as the bar spacing limits allow.
    pub fn set_logical_range(&mut self, range: VisibleRange<f64>) {
        self.show_range(range, None);
    }

    /// Shows every point, plus the default right offset.
    pub fn fit_content(&mut self) {
        if !self.points.is_empty() {
            let last = self.points.len() as f64 - 1.0;
            let offset = self.options.right_offset;
            self.show_range(
                VisibleRange {
                    from: 0.0,
                    to: last + offset,
                },
                Some(offset),
            );
        }
    }

    fn show_range(&mut self, range: VisibleRange<f64>, offset: Option<f64>) {
        self.bar_spacing = self.width / (range.to - range.from + 1.0);
        self.correct_bar_spacing();
        self.right_offset = offset.unwrap_or(range.to - f64::from(self.base_index()));
        self.correct_offset();
    }

    /// Label positions that fit the view when each label takes up to `max_label_width`.
    pub fn tick_indices(&mut self, max_label_width: f64) -> Vec<TimeIndex> {
        let Some(visible) = self.visible_range() else {
            return Vec::new();
        };
        self.ticks
            .build(self.bar_spacing, max_label_width)
            .iter()
            .copied()
            .filter(|index| (visible.from..=visible.to).contains(index))
            .collect()
    }

    fn save_transition(&mut self) {
        self.transition = Some(Transition {
            bar_spacing: self.bar_spacing,
            right_offset: self.right_offset,
        });
    }

    fn correct_bar_spacing(&mut self) {
        let fill = self.options.fix_left_edge && self.options.fix_right_edge;
        let min = if fill && !self.points.is_empty() {
            self.width / self.points.len() as f64
        } else {
            self.options.min_bar_spacing
        };
        let max = self
            .options
            .max_bar_spacing
            .unwrap_or(self.width * MAX_BAR_SPACING_SHARE);
        self.bar_spacing = clamp(self.bar_spacing, min, max);
    }

    fn correct_offset(&mut self) {
        let bars_in_view = self.width / self.bar_spacing;
        let kept = MIN_VISIBLE_BARS
            .min(self.points.len() as f64)
            .min(bars_in_view);
        if let Some(base) = self.base_index.filter(|_| !self.points.is_empty()) {
            let shown = if self.options.fix_left_edge {
                bars_in_view
            } else {
                kept
            };
            self.right_offset = self.right_offset.max(-f64::from(base) - 1.0 + shown);
        }
        let max = if self.options.fix_right_edge {
            0.0
        } else {
            bars_in_view - kept
        };
        self.right_offset = self.right_offset.min(max);
    }

    fn apply_left_edge(&mut self) {
        if !self.options.fix_left_edge || self.points.is_empty() {
            return;
        }
        if let Some(visible) = self.visible_range() {
            if visible.from < 0 {
                self.set_right_offset(self.right_offset - f64::from(visible.from) - 1.0);
            }
            self.correct_bar_spacing();
        }
    }
}
