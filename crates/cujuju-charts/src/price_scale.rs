// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten in Rust. See ../UPSTREAM.md.
//! Vertical axis: the visible price range, and where each price is.

use crate::format::PriceFormat;
use crate::price_range::{
    LogFormula, PriceRange, PriceScaleMode, from_indexed, from_percent, to_indexed, to_percent,
};
use crate::price_ticks::tick_span;

/// Dragging the axis pivots around a point this share of the height past the end.
const SCALE_PIVOT_SHARE: f64 = 0.2;
const MIN_SCALE_FACTOR: f64 = 0.1;
/// A single constant price is shown with this many price steps on each side.
const CONSTANT_PRICE_STEPS: f64 = 5.0;
/// At large magnitudes, the least relative room that floating point still resolves.
const CONSTANT_PRICE_ROOM: f64 = 1e-14;
const CONSTANT_PRICE_ROOM_LOG: f64 = 1e-8;
/// Shown until there is any data.
const EMPTY_RANGE: PriceRange = PriceRange {
    min: -0.5,
    max: 0.5,
};

/// Text of a percentage scale, whatever its series use.
const PERCENT: PriceFormat = PriceFormat::Percent {
    precision: 2,
    min_move: 0.01,
};

#[derive(Clone, Debug, PartialEq)]
pub struct PriceScaleOptions {
    pub auto_scale: bool,
    pub mode: PriceScaleMode,
    pub inverted: bool,
    /// Shares of the height left free above and below the data.
    pub margin_top: f64,
    pub margin_bottom: f64,
    /// Hide labels that would be cut off at the edges.
    pub entire_text_only: bool,
    /// Label distance as a multiple of the font size.
    pub tick_mark_density: f64,
}

impl Default for PriceScaleOptions {
    fn default() -> Self {
        Self {
            auto_scale: true,
            mode: PriceScaleMode::Normal,
            inverted: false,
            margin_top: 0.2,
            margin_bottom: 0.1,
            entire_text_only: false,
            tick_mark_density: 2.5,
        }
    }
}

/// What the scale needs to know about each series on it.
#[derive(Clone, Copy, Debug)]
pub struct ScaleSource {
    /// First visible close, the base for percentages.
    pub first_value: f64,
    /// Lowest and highest visible price.
    pub range: Option<PriceRange>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PriceMark {
    pub coordinate: f64,
    pub label: String,
}

#[derive(Clone, Debug)]
pub struct PriceScale {
    options: PriceScaleOptions,
    font_size: f64,
    height: f64,
    range: Option<PriceRange>,
    snapshot: Option<PriceRange>,
    log: LogFormula,
    format: Option<PriceFormat>,
    scale_start: Option<f64>,
    scroll_start: Option<f64>,
}

impl PriceScale {
    pub fn new(options: PriceScaleOptions, font_size: f64) -> Self {
        Self {
            options,
            font_size,
            height: 0.0,
            range: None,
            snapshot: None,
            log: LogFormula::default(),
            format: None,
            scale_start: None,
            scroll_start: None,
        }
    }

    pub fn options(&self) -> &PriceScaleOptions {
        &self.options
    }

    pub fn height(&self) -> f64 {
        self.height
    }

    pub fn set_height(&mut self, height: f64) {
        self.height = height;
    }

    /// Format of the lowest series on the scale, which also sets the smallest price step.
    pub fn set_format(&mut self, format: Option<PriceFormat>) {
        self.format = format;
    }

    /// The range in scale units: logarithms or percentages in those modes.
    pub fn range(&self) -> Option<PriceRange> {
        self.range
    }

    pub fn set_range(&mut self, range: Option<PriceRange>) {
        self.range = range;
    }

    /// The visible range in prices, undoing logarithms.
    pub fn visible_values(&self) -> Option<PriceRange> {
        self.range.map(|range| {
            if self.is_log() {
                range.map(|logical| self.log.to_price(logical))
            } else {
                range
            }
        })
    }

    pub fn is_empty(&self) -> bool {
        self.height == 0.0 || self.range.is_none_or(PriceRange::is_empty)
    }

    pub fn is_log(&self) -> bool {
        self.options.mode == PriceScaleMode::Logarithmic
    }

    fn is_relative(&self) -> bool {
        matches!(
            self.options.mode,
            PriceScaleMode::Percentage | PriceScaleMode::IndexedTo100
        )
    }

    pub fn set_auto_scale(&mut self, auto_scale: bool) {
        self.options.auto_scale = auto_scale;
    }

    pub fn set_mode(&mut self, mode: PriceScaleMode) {
        let old = std::mem::replace(&mut self.options.mode, mode);
        if self.is_relative() {
            self.options.auto_scale = true;
        }
        if old == mode {
            return;
        }
        let log = self.log;
        if old == PriceScaleMode::Logarithmic {
            let prices = self
                .range
                .map(|range| range.map(|logical| log.to_price(logical)));
            match prices.filter(|range| range.min.is_finite() && range.max.is_finite()) {
                Some(range) => self.range = Some(range),
                None => self.options.auto_scale = true,
            }
        }
        if mode == PriceScaleMode::Logarithmic {
            self.range = self.range.map(|range| range.map(|price| log.to_log(price)));
        }
    }

    /// Fits the range to the visible part of every series on the scale.
    pub fn fit(&mut self, sources: &[ScaleSource]) {
        let merged = sources
            .iter()
            .filter_map(|source| Some(self.to_scale_units(source.range?, source.first_value)))
            .reduce(PriceRange::merge);
        match merged {
            Some(range) => {
                let range = if range.min == range.max {
                    self.with_room(range)
                } else {
                    range
                };
                self.range = Some(if self.is_log() {
                    self.with_log_precision(range)
                } else {
                    range
                });
            }
            None if self.range.is_none() => {
                self.range = Some(EMPTY_RANGE);
                self.log = LogFormula::default();
            }
            None => {}
        }
    }

    fn to_scale_units(&self, range: PriceRange, base: f64) -> PriceRange {
        range.map(|price| self.price_to_logical(price, base))
    }

    fn with_room(&self, range: PriceRange) -> PriceRange {
        let log = self.log;
        let (price, relative) = if self.is_log() {
            (log.to_price(range.min), CONSTANT_PRICE_ROOM_LOG)
        } else {
            (range.min, CONSTANT_PRICE_ROOM)
        };
        let room = (CONSTANT_PRICE_STEPS * self.min_move()).max(price.abs() * relative);
        let widened = PriceRange::new(price - room, price + room);
        if self.is_log() {
            widened.map(|price| log.to_log(price))
        } else {
            widened
        }
    }

    fn with_log_precision(&mut self, range: PriceRange) -> PriceRange {
        let old = self.log;
        let prices = range.map(|logical| old.to_price(logical));
        let new = LogFormula::for_range(Some(prices));
        if new == old {
            return range;
        }
        self.log = new;
        let convert = |logical| new.to_log(old.to_price(logical));
        self.snapshot = self.snapshot.map(|range| range.map(convert));
        prices.map(|price| new.to_log(price))
    }

    fn min_move(&self) -> f64 {
        match self.format {
            Some(format) if !self.is_relative() => 1.0 / format.base(),
            _ => 1.0,
        }
    }

    fn margin_above(&self) -> f64 {
        let share = if self.options.inverted {
            self.options.margin_bottom
        } else {
            self.options.margin_top
        };
        share * self.height
    }

    fn margin_below(&self) -> f64 {
        let share = if self.options.inverted {
            self.options.margin_top
        } else {
            self.options.margin_bottom
        };
        share * self.height
    }

    fn inner_height(&self) -> f64 {
        self.height - self.margin_above() - self.margin_below()
    }

    fn flipped(&self, coordinate: f64) -> f64 {
        if self.options.inverted {
            coordinate
        } else {
            self.height - 1.0 - coordinate
        }
    }

    fn price_to_logical(&self, price: f64, base: f64) -> f64 {
        match self.options.mode {
            PriceScaleMode::Normal => price,
            PriceScaleMode::Logarithmic => self.log.to_log(price),
            PriceScaleMode::Percentage => to_percent(price, base),
            PriceScaleMode::IndexedTo100 => to_indexed(price, base),
        }
    }

    /// Pixels from the top. `base` is the first visible value, used by the relative modes.
    pub fn price_to_coordinate(&self, price: f64, base: f64) -> f64 {
        self.logical_to_coordinate(self.price_to_logical(price, base))
    }

    fn logical_to_coordinate(&self, logical: f64) -> f64 {
        let Some(range) = self.range.filter(|_| !self.is_empty()) else {
            return 0.0;
        };
        self.flipped(
            self.margin_below()
                + (self.inner_height() - 1.0) * (logical - range.min) / range.length(),
        )
    }

    /// Converts many prices at once, with upstream's order of operations for drawn bars.
    pub fn bar_projection(&self, base: f64) -> impl Fn(f64) -> f64 + '_ {
        let range = self.range.unwrap_or(EMPTY_RANGE);
        let pixels_per_unit = (self.inner_height() - 1.0) / range.length();
        let below = self.margin_below();
        move |price| {
            let logical = self.price_to_logical(price, base);
            self.flipped(below + pixels_per_unit * (logical - range.min))
        }
    }

    /// The value shown on the axis at a coordinate: a price, a percentage or an index.
    fn coordinate_to_value(&self, coordinate: f64) -> f64 {
        let Some(range) = self.range.filter(|_| !self.is_empty()) else {
            return 0.0;
        };
        let above_bottom = self.flipped(coordinate) - self.margin_below();
        let logical = range.min + range.length() * (above_bottom / (self.inner_height() - 1.0));
        if self.is_log() {
            self.log.to_price(logical)
        } else {
            logical
        }
    }

    pub fn coordinate_to_price(&self, coordinate: f64, base: f64) -> f64 {
        let value = self.coordinate_to_value(coordinate);
        match self.options.mode {
            PriceScaleMode::Normal | PriceScaleMode::Logarithmic => value,
            PriceScaleMode::Percentage => from_percent(value, base),
            PriceScaleMode::IndexedTo100 => from_indexed(value, base),
        }
    }

    pub fn format_price(&self, price: f64, base: f64) -> String {
        self.format_value(match self.options.mode {
            PriceScaleMode::Normal | PriceScaleMode::Logarithmic => price,
            PriceScaleMode::Percentage => to_percent(price, base),
            PriceScaleMode::IndexedTo100 => to_indexed(price, base),
        })
    }

    fn format_value(&self, value: f64) -> String {
        match self.options.mode {
            PriceScaleMode::Percentage => PERCENT.format(value),
            PriceScaleMode::IndexedTo100 => PriceFormat::default().format(value),
            _ => self.format.unwrap_or_default().format(value),
        }
    }

    pub fn start_scale(&mut self, y: f64) {
        if !self.is_relative() && self.snapshot.is_none() && !self.is_empty() {
            self.scale_start = Some(self.height - y);
            self.snapshot = self.range;
        }
    }

    pub fn scale_to(&mut self, y: f64) {
        let (Some(start), Some(snapshot)) = (self.scale_start, self.snapshot) else {
            return;
        };
        if self.is_relative() {
            return;
        }
        self.options.auto_scale = false;
        let pivot = (self.height - 1.0) * SCALE_PIVOT_SHARE;
        let current = (self.height - y).max(0.0);
        let factor = ((start + pivot) / (current + pivot)).max(MIN_SCALE_FACTOR);
        self.range = Some(snapshot.scaled_around_center(factor));
    }

    pub fn end_scale(&mut self) {
        if !self.is_relative() {
            self.scale_start = None;
            self.snapshot = None;
        }
    }

    pub fn start_scroll(&mut self, y: f64) {
        if !self.options.auto_scale && self.snapshot.is_none() && !self.is_empty() {
            self.scroll_start = Some(y);
            self.snapshot = self.range;
        }
    }

    pub fn scroll_to(&mut self, y: f64) {
        let (Some(start), Some(snapshot), Some(range)) =
            (self.scroll_start, self.snapshot, self.range)
        else {
            return;
        };
        if self.options.auto_scale {
            return;
        }
        let units_per_pixel = range.length() / (self.inner_height() - 1.0);
        let pixels = if self.options.inverted {
            start - y
        } else {
            y - start
        };
        self.range = Some(snapshot.shifted(pixels * units_per_pixel));
    }

    pub fn end_scroll(&mut self) {
        if !self.options.auto_scale && self.scroll_start.take().is_some() {
            self.snapshot = None;
        }
    }

    /// Labels for the axis, from high prices to low.
    pub fn marks(&self) -> Vec<PriceMark> {
        let first = self.coordinate_to_value(self.height - 1.0);
        let second = self.coordinate_to_value(0.0);
        let (high, low) = (first.max(second), first.min(second));
        if high == low || self.is_empty() {
            return Vec::new();
        }
        let margin = if self.options.entire_text_only {
            self.font_size / 2.0
        } else {
            0.0
        };
        let visible = margin..=self.height - 1.0 - margin;
        let gap = (self.font_size * self.options.tick_mark_density).ceil();
        let mut step = self.step(high, low, gap);
        let remainder = high % step;
        let mut value = high
            - if remainder < 0.0 {
                remainder + step
            } else {
                remainder
            };
        let mut previous: Option<f64> = None;
        let mut marks = Vec::new();
        while value > low {
            // Upstream steps from the shown value even when it skips a mark.
            let coordinate = self.logical_to_coordinate(self.value_to_logical(value));
            let crowded = previous.is_some_and(|previous| (coordinate - previous).abs() < gap);
            if !crowded && visible.contains(&coordinate) {
                marks.push(PriceMark {
                    coordinate,
                    label: self.format_value(value),
                });
                previous = Some(coordinate);
                if self.is_log() {
                    step = self.step(value, low, gap);
                }
            }
            value -= step;
        }
        marks
    }

    fn value_to_logical(&self, value: f64) -> f64 {
        if self.is_log() {
            self.log.to_log(value)
        } else {
            value
        }
    }

    fn step(&self, high: f64, low: f64, gap: f64) -> f64 {
        let base = match self.format {
            Some(format) if !self.is_relative() => crate::math::js_round(format.base()),
            _ => 100.0,
        };
        tick_span(base, high, low, (high - low) * gap / self.height)
    }
}
