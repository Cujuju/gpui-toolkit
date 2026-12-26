// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten in Rust. See ../UPSTREAM.md.
//! The chart: data, time scale and panes kept consistent with each other.

use crate::animation::{Millis, TimeScaleAnimation};
use crate::calendar::Time;
use crate::crosshair::{Crosshair, CrosshairMode, CrosshairPrice};
use crate::data_layer::{DataError, DataLayer, DataUpdate, Item, SeriesId};
use crate::format::{PriceFormat, format_date_time, format_tick};
use crate::plot_list::{Mismatch, PlotList, TimeIndex};
use crate::price_range::{PriceRange, PriceScaleMode};
use crate::price_scale::{PriceScale, PriceScaleOptions};
use crate::series::{Series, SeriesKind};
use crate::time_scale::{TimeScale, TimeScaleOptions, VisibleRange};

/// Wheel and trackpad scrolling start from here; only the distance matters.
const SCROLL_ORIGIN: f64 = 0.0;
const FIRST_PANE_STRETCH: f64 = 2.0;
const PANE_STRETCH: f64 = 1.0;
/// Room for a time label, in characters.
const TICK_LABEL_CHARACTERS: f64 = 8.0;

#[derive(Clone, Debug, PartialEq)]
pub struct ChartOptions {
    pub time_scale: TimeScaleOptions,
    pub price_scale: PriceScaleOptions,
    pub crosshair: CrosshairMode,
    pub font_size: f64,
}

impl Default for ChartOptions {
    fn default() -> Self {
        Self {
            time_scale: TimeScaleOptions::default(),
            price_scale: PriceScaleOptions::default(),
            crosshair: CrosshairMode::default(),
            font_size: 12.0,
        }
    }
}

/// One stacked area with its own price scale.
#[derive(Clone, Debug)]
pub struct Pane {
    pub scale: PriceScale,
    /// Share of the chart height, relative to the other panes.
    pub stretch: f64,
}

/// A label on the time axis.
#[derive(Clone, Debug, PartialEq)]
pub struct TimeMark {
    pub coordinate: f64,
    pub label: String,
    /// Marks the start of a more important period, drawn in bold.
    pub major: bool,
}

#[derive(Debug)]
pub struct ChartModel {
    options: ChartOptions,
    data: DataLayer,
    time_scale: TimeScale,
    panes: Vec<Pane>,
    series: Vec<Series>,
    data_base_index: Option<TimeIndex>,
    base_time: Option<Time>,
    base_time_index: Option<TimeIndex>,
    animation: Option<TimeScaleAnimation>,
    crosshair: Option<Crosshair>,
}

impl ChartModel {
    pub fn new(options: ChartOptions) -> Self {
        Self {
            data: DataLayer::default(),
            time_scale: TimeScale::new(options.time_scale.clone()),
            panes: Vec::new(),
            series: Vec::new(),
            data_base_index: None,
            base_time: None,
            base_time_index: None,
            animation: None,
            crosshair: None,
            options,
        }
    }

    pub fn options(&self) -> &ChartOptions {
        &self.options
    }

    pub fn time_scale(&self) -> &TimeScale {
        &self.time_scale
    }

    #[cfg(test)]
    pub(crate) fn time_scale_mut(&mut self) -> &mut TimeScale {
        &mut self.time_scale
    }

    pub fn panes(&self) -> &[Pane] {
        &self.panes
    }

    pub fn series(&self) -> &[Series] {
        &self.series
    }

    pub fn bars(&self, id: SeriesId) -> &PlotList {
        self.data.bars(id)
    }

    pub fn crosshair(&self) -> Option<&Crosshair> {
        self.crosshair.as_ref()
    }

    /// Bytes held by bars and time points.
    pub fn heap_bytes(&self) -> usize {
        self.data.heap_bytes() + self.time_scale.points().heap_bytes()
    }

    /// Adds a series, creating panes up to `pane` as needed.
    pub fn add_series(&mut self, kind: SeriesKind, format: PriceFormat, pane: usize) -> SeriesId {
        while self.panes.len() <= pane {
            let stretch = if self.panes.is_empty() {
                FIRST_PANE_STRETCH
            } else {
                PANE_STRETCH
            };
            let scale = PriceScale::new(self.options.price_scale.clone(), self.options.font_size);
            self.panes.push(Pane { scale, stretch });
        }
        if !self.series.iter().any(|series| series.pane == pane) {
            self.panes[pane].scale.set_format(Some(format));
        }
        let id = self.data.add_series(kind.row_shape());
        self.series.push(Series {
            id,
            pane,
            kind,
            format,
            visible: true,
            extra_range: None,
        });
        id
    }

    pub fn set_visible(&mut self, id: SeriesId, visible: bool) {
        self.series[id.0].visible = visible;
        self.refresh();
    }

    /// Extra prices that autoscale keeps in view with a series.
    pub fn set_extra_range(&mut self, id: SeriesId, range: Option<PriceRange>) {
        self.series[id.0].extra_range = range;
        self.refresh();
    }

    /// Replaces all items of a series. `now` keeps a running animation in step.
    pub fn set_data(&mut self, id: SeriesId, items: &[Item], now: Millis) -> Result<(), DataError> {
        let update = self.data.set(&mut self.time_scale.points, id, items)?;
        self.apply(update, now);
        Ok(())
    }

    /// Adds a new item or replaces the newest one.
    pub fn update(&mut self, id: SeriesId, item: Item, now: Millis) -> Result<(), DataError> {
        let update = self
            .data
            .update(&mut self.time_scale.points, id, item, false)?;
        self.apply(update, now);
        Ok(())
    }

    /// Changes an item at a time that already exists.
    pub fn update_history(
        &mut self,
        id: SeriesId,
        item: Item,
        now: Millis,
    ) -> Result<(), DataError> {
        let update = self
            .data
            .update(&mut self.time_scale.points, id, item, true)?;
        self.apply(update, now);
        Ok(())
    }

    /// Removes up to `count` of the newest bars.
    pub fn pop(&mut self, id: SeriesId, count: usize, now: Millis) {
        let (_, update) = self.data.pop(&mut self.time_scale.points, id, count);
        self.apply(update, now);
    }

    fn apply(&mut self, update: DataUpdate, now: Millis) {
        self.update_time_scale(update, now);
        self.refresh();
    }

    /// Treats `time` as the newest bar when it is later than the data, or stops doing so.
    pub fn set_base_time(&mut self, time: Option<Time>, now: Millis) {
        self.base_time = time;
        self.base_time_index = time.and_then(|time| self.time_scale.time_to_index(time, false));
        let old_first_time = self.time_scale.index_to_time(0);
        self.update_time_scale(
            DataUpdate {
                changed_from: None,
                base_index: self.data_base_index,
                old_first_time,
            },
            now,
        );
        self.refresh();
    }

    pub(crate) fn update_time_scale(&mut self, update: DataUpdate, now: Millis) {
        if let Some(from) = update.changed_from {
            self.time_scale.points_changed(from);
            if let Some(time) = self.base_time {
                self.base_time_index = self.time_scale.time_to_index(time, false);
            }
        }
        let current = self.time_scale.base_index();
        let was_anchored = self.data_base_index.is_some_and(|data| current > data);
        self.data_base_index = update.base_index;
        let base = self.effective_base_index();

        let first_time = self.time_scale.index_to_time(0);
        let appended =
            matches!((update.old_first_time, first_time), (Some(old), Some(new)) if old <= new);
        if let (Some(visible), Some(new), true) = (self.time_scale.visible_range(), base, appended)
        {
            let delta = new - current;
            let in_view = (visible.from..=visible.to).contains(&current);
            let fills_blank = update.changed_from.is_none() && base == update.base_index;
            if self.should_keep_view(delta, in_view, was_anchored, fills_blank) {
                self.time_scale.set_base_index(base, delta);
                if let Some(animation) = &mut self.animation {
                    animation.shift(f64::from(delta), now);
                }
                return;
            }
        }
        self.time_scale.set_base_index(base, 0);
    }

    fn effective_base_index(&self) -> Option<TimeIndex> {
        self.data_base_index
            .map(|data| data.max(self.base_time_index.unwrap_or(data)))
    }

    fn should_keep_view(
        &self,
        delta: TimeIndex,
        base_in_view: bool,
        was_anchored: bool,
        fills_blank: bool,
    ) -> bool {
        if delta <= 0 {
            return delta < 0 && was_anchored && !base_in_view;
        }
        let options = self.time_scale.options();
        !base_in_view
            || !options.shift_visible_range_on_new_bar
            || (fills_blank && !options.allow_shift_on_whitespace_replacement)
    }

    pub fn set_width(&mut self, width: f64) {
        self.time_scale.set_width(width);
        self.refresh();
    }

    pub fn set_pane_height(&mut self, pane: usize, height: f64) {
        self.panes[pane].scale.set_height(height);
        self.refresh();
    }

    pub fn set_pane_stretch(&mut self, pane: usize, stretch: f64) {
        self.panes[pane].stretch = stretch;
    }

    /// Runs a time-scale change, then updates everything that depends on it.
    fn with_time_scale(&mut self, change: impl FnOnce(&mut TimeScale)) {
        change(&mut self.time_scale);
        self.refresh();
    }

    pub fn start_scroll_time(&mut self, x: f64) {
        self.time_scale.start_scroll(x);
    }

    pub fn scroll_time_to(&mut self, x: f64) {
        self.with_time_scale(|scale| scale.scroll_to(x));
    }

    pub fn end_scroll_time(&mut self) {
        self.time_scale.end_scroll();
    }

    pub fn start_scale_time(&mut self, x: f64) {
        self.time_scale.start_scale(x);
    }

    pub fn scale_time_to(&mut self, x: f64) {
        self.with_time_scale(|scale| scale.scale_to(x));
    }

    pub fn end_scale_time(&mut self) {
        self.time_scale.end_scale();
    }

    /// Scrolls by a distance in pixels.
    pub fn scroll_chart(&mut self, pixels: f64) {
        self.start_scroll_time(SCROLL_ORIGIN);
        self.scroll_time_to(SCROLL_ORIGIN + pixels);
        self.end_scroll_time();
    }

    /// Zooms around `x`. One unit of `scale` is a tenth of the bar spacing.
    pub fn zoom_time(&mut self, x: f64, scale: f64) {
        if !self.time_scale.is_empty() && scale != 0.0 {
            let x = x.min(self.time_scale.width()).max(1.0);
            self.with_time_scale(|time_scale| time_scale.zoom(x, scale));
        }
    }

    /// Moves the view at once, which ends a running animation.
    fn jump(&mut self, change: impl FnOnce(&mut TimeScale)) {
        self.animation = None;
        self.with_time_scale(change);
    }

    pub fn set_right_offset(&mut self, offset: f64) {
        self.jump(|scale| scale.set_right_offset(offset));
    }

    pub fn set_bar_spacing(&mut self, spacing: f64) {
        self.jump(|scale| scale.set_bar_spacing(spacing));
    }

    pub fn set_logical_range(&mut self, range: VisibleRange<f64>) {
        self.jump(|scale| scale.set_logical_range(range));
    }

    pub fn fit_content(&mut self) {
        self.jump(TimeScale::fit_content);
    }

    pub fn reset_time_scale(&mut self) {
        self.jump(TimeScale::restore_default);
    }

    /// Scrolls smoothly until `offset` blank bars follow the newest bar.
    pub fn scroll_to_offset(&mut self, offset: f64, now: Millis, duration: Millis) {
        let animation = self.time_scale.animate_to_offset(offset, now, duration);
        self.animation = Some(TimeScaleAnimation::Offset(animation));
    }

    pub fn set_animation(&mut self, animation: Option<TimeScaleAnimation>) {
        self.animation = animation;
    }

    pub fn animation(&self) -> Option<&TimeScaleAnimation> {
        self.animation.as_ref()
    }

    /// Moves a running animation to `now`. Returns whether it needs another frame.
    pub fn advance_animation(&mut self, now: Millis) -> bool {
        let Some(animation) = &self.animation else {
            return false;
        };
        let (offset, finished) = (animation.position(now), animation.finished(now));
        if finished {
            self.animation = None;
        }
        self.with_time_scale(|scale| scale.set_right_offset(offset));
        !finished
    }

    pub fn start_scale_price(&mut self, pane: usize, y: f64) {
        self.panes[pane].scale.start_scale(y);
    }

    pub fn scale_price_to(&mut self, pane: usize, y: f64) {
        self.panes[pane].scale.scale_to(y);
        self.update_crosshair();
    }

    pub fn end_scale_price(&mut self, pane: usize) {
        self.panes[pane].scale.end_scale();
    }

    pub fn start_scroll_price(&mut self, pane: usize, y: f64) {
        self.panes[pane].scale.start_scroll(y);
    }

    pub fn scroll_price_to(&mut self, pane: usize, y: f64) {
        self.panes[pane].scale.scroll_to(y);
        self.update_crosshair();
    }

    pub fn end_scroll_price(&mut self, pane: usize) {
        self.panes[pane].scale.end_scroll();
    }

    /// Fits a pane to its data and keeps it fitted.
    pub fn reset_price_scale(&mut self, pane: usize) {
        self.panes[pane].scale.set_auto_scale(true);
        self.fit_pane(pane);
        self.update_crosshair();
    }

    pub fn set_price_mode(&mut self, pane: usize, mode: PriceScaleMode) {
        self.panes[pane].scale.set_mode(mode);
        self.fit_pane(pane);
        self.update_crosshair();
    }

    /// Refits autoscaled panes and moves the crosshair with the view.
    fn refresh(&mut self) {
        for pane in 0..self.panes.len() {
            if self.panes[pane].scale.options().auto_scale {
                self.fit_pane(pane);
            }
        }
        self.update_crosshair();
    }

    fn fit_pane(&mut self, pane: usize) {
        let Some(visible) = self.time_scale.visible_range() else {
            return;
        };
        let mut on_pane = self
            .series
            .iter()
            .filter(|series| series.pane == pane)
            .peekable();
        if on_pane.peek().is_some() {
            let sources: Vec<_> = on_pane
                .filter(|series| series.visible)
                .filter_map(|series| series.scale_source(&self.data, visible))
                .collect();
            self.panes[pane].scale.fit(&sources);
        }
    }

    /// Base value for a series' coordinates: its first visible close.
    pub fn first_value(&self, id: SeriesId) -> Option<f64> {
        self.series[id.0].first_value(&self.data, self.time_scale.visible_range()?)
    }

    /// Base value for a pane's axis: that of the first series which has one.
    pub fn pane_first_value(&self, pane: usize) -> Option<f64> {
        let mut on_pane = self.series.iter().filter(|series| series.pane == pane);
        on_pane.find_map(|series| self.first_value(series.id))
    }

    /// Newest close in or before the view, for the last-price label.
    pub fn last_visible_bar(&self, id: SeriesId) -> Option<usize> {
        self.bars(id)
            .search(self.time_scale.visible_range()?.to, Mismatch::NearestLeft)
    }

    pub fn set_crosshair(&mut self, x: f64, y: f64, pane: usize) {
        let mut index = self.time_scale.coordinate_to_index(x);
        if let Some(visible) = self.time_scale.visible_range() {
            index = index.max(visible.from).min(visible.to);
        }
        let scale = &self.panes[pane].scale;
        let base = self.pane_first_value(pane).filter(|_| !scale.is_empty());
        let price = base.map(|base| {
            let price = self.snapped(scale.coordinate_to_price(y, base), base, index, pane);
            CrosshairPrice {
                price,
                y: scale.price_to_coordinate(price, base),
            }
        });
        let x_on_bar = self.time_scale.index_to_coordinate(index);
        self.crosshair = Some(Crosshair {
            pane,
            index,
            x: x_on_bar,
            price,
            origin: (x, y),
        });
    }

    pub fn clear_crosshair(&mut self) {
        self.crosshair = None;
    }

    fn update_crosshair(&mut self) {
        if let Some(Crosshair {
            pane,
            origin: (x, y),
            ..
        }) = self.crosshair
        {
            self.set_crosshair(x, y, pane);
        }
    }

    fn snapped(&self, price: f64, base: f64, index: TimeIndex, pane: usize) -> f64 {
        let scale = &self.panes[pane].scale;
        let y = scale.price_to_coordinate(price, base);
        self.series
            .iter()
            .filter(|series| series.pane == pane && series.visible)
            .filter_map(|series| {
                let bars = self.bars(series.id);
                let position = bars.search(index, Mismatch::None)?;
                Some((bars, position, self.first_value(series.id)?))
            })
            .flat_map(|(bars, position, base)| {
                let plots = self.options.crosshair.snap_plots().iter();
                plots.map(move |&plot| scale.price_to_coordinate(bars.value(position, plot), base))
            })
            .min_by(|a, b| (a - y).abs().total_cmp(&(b - y).abs()))
            .map_or(price, |nearest| scale.coordinate_to_price(nearest, base))
    }

    /// Labels for the time axis, left to right.
    pub fn time_marks(&mut self) -> Vec<TimeMark> {
        use crate::calendar::TickWeight;
        let font_size = self.options.font_size;
        let character_width = (font_size + 4.0) * 5.0 / TICK_LABEL_CHARACTERS;
        let indices = self
            .time_scale
            .tick_indices(character_width * TICK_LABEL_CHARACTERS);
        let scale = &self.time_scale;
        let weight = |index: TimeIndex| scale.points().weights[index as usize];
        let heaviest = indices
            .iter()
            .map(|&index| weight(index))
            .max()
            .unwrap_or_default();
        // Hours within a day all count the same.
        let major = if heaviest > TickWeight::Hour1 && heaviest < TickWeight::Day {
            TickWeight::Hour1
        } else {
            heaviest
        };
        let TimeScaleOptions {
            time_visible,
            seconds_visible,
            ..
        } = *scale.options();
        indices
            .iter()
            .map(|&index| TimeMark {
                coordinate: scale.index_to_coordinate(index),
                label: format_tick(
                    scale.points().times[index as usize],
                    weight(index),
                    time_visible,
                    seconds_visible,
                ),
                major: weight(index) >= major,
            })
            .collect()
    }

    /// Text of the crosshair's time label. Empty outside the data.
    pub fn crosshair_time_label(&self) -> Option<String> {
        let time = self.time_scale.index_to_time(self.crosshair?.index)?;
        let options = self.time_scale.options();
        Some(format_date_time(
            time,
            options.time_visible,
            options.seconds_visible,
        ))
    }
}
