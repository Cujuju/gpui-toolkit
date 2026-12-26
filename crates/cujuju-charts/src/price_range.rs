// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten in Rust. See ../UPSTREAM.md.
//! Price ranges, and conversions between prices and scale units.

use crate::plot_list::MinMax;

/// Prices this close to zero have no logarithm on the scale.
const LOG_ZERO: f64 = 1e-15;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PriceRange {
    pub min: f64,
    pub max: f64,
}

impl From<MinMax> for PriceRange {
    fn from(found: MinMax) -> Self {
        Self {
            min: found.min,
            max: found.max,
        }
    }
}

impl PriceRange {
    pub fn new(min: f64, max: f64) -> Self {
        Self { min, max }
    }

    pub fn length(self) -> f64 {
        self.max - self.min
    }

    pub fn is_empty(self) -> bool {
        self.max == self.min || self.max.is_nan() || self.min.is_nan()
    }

    /// Covers both ranges. An infinite bound yields to a finite one.
    pub fn merge(self, other: Self) -> Self {
        Self {
            min: finite_or(f64::min, self.min, other.min, f64::NEG_INFINITY),
            max: finite_or(f64::max, self.max, other.max, f64::INFINITY),
        }
    }

    pub(crate) fn scaled_around_center(self, factor: f64) -> Self {
        if self.length() == 0.0 || factor.is_nan() {
            return self;
        }
        let center = (self.max + self.min) * 0.5;
        Self {
            min: center + (self.min - center) * factor,
            max: center + (self.max - center) * factor,
        }
    }

    pub(crate) fn shifted(self, delta: f64) -> Self {
        if delta.is_nan() {
            return self;
        }
        Self {
            min: self.min + delta,
            max: self.max + delta,
        }
    }

    pub(crate) fn map(self, convert: impl Fn(f64) -> f64) -> Self {
        Self {
            min: convert(self.min),
            max: convert(self.max),
        }
    }
}

fn finite_or(pick: fn(f64, f64) -> f64, a: f64, b: f64, neither: f64) -> f64 {
    match (a.is_finite(), b.is_finite()) {
        (true, true) => pick(a, b),
        (true, false) => a,
        (false, true) => b,
        (false, false) => neither,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PriceScaleMode {
    #[default]
    Normal,
    Logarithmic,
    /// Change from the first visible value.
    Percentage,
    /// The first visible value counts as 100.
    IndexedTo100,
}

pub(crate) fn to_percent(value: f64, base: f64) -> f64 {
    let result = 100.0 * (value - base) / base;
    if base < 0.0 { -result } else { result }
}

pub(crate) fn from_percent(value: f64, base: f64) -> f64 {
    let value = if base < 0.0 { -value } else { value };
    value / 100.0 * base + base
}

pub(crate) fn to_indexed(value: f64, base: f64) -> f64 {
    let result = 100.0 * (value - base) / base + 100.0;
    if base < 0.0 { -result } else { result }
}

pub(crate) fn from_indexed(value: f64, base: f64) -> f64 {
    from_percent(value - 100.0, base)
}

/// Offsets that keep small and negative prices usable on a logarithmic scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LogFormula {
    logical_offset: f64,
    coord_offset: f64,
}

impl Default for LogFormula {
    fn default() -> Self {
        Self {
            logical_offset: 4.0,
            coord_offset: 0.0001,
        }
    }
}

impl LogFormula {
    /// Ranges narrower than one unit get more precision.
    pub fn for_range(range: Option<PriceRange>) -> Self {
        let default = Self::default();
        let Some(range) = range else {
            return default;
        };
        let length = range.length().abs();
        if !(LOG_ZERO..1.0).contains(&length) {
            return default;
        }
        let digits = length.log10().abs().ceil();
        let logical_offset = default.logical_offset + digits;
        Self {
            logical_offset,
            coord_offset: 1.0 / 10f64.powf(logical_offset),
        }
    }

    pub fn to_log(self, price: f64) -> f64 {
        let size = price.abs();
        if size < LOG_ZERO {
            return 0.0;
        }
        let result = (size + self.coord_offset).log10() + self.logical_offset;
        if price < 0.0 { -result } else { result }
    }

    pub fn to_price(self, logical: f64) -> f64 {
        let size = logical.abs();
        if size < LOG_ZERO {
            return 0.0;
        }
        let result = 10f64.powf(size - self.logical_offset) - self.coord_offset;
        if logical < 0.0 { -result } else { result }
    }
}
