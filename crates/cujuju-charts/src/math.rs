// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten in Rust. See ../UPSTREAM.md.
//! JavaScript-compatible number helpers shared by the engine.

/// JavaScript `Math.round`: halves round towards positive infinity.
pub fn js_round(value: f64) -> f64 {
    let floor = value.floor();
    if value - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

/// Upstream clamp order: a lower bound above the upper bound yields the upper bound.
pub(crate) fn clamp(value: f64, min: f64, max: f64) -> f64 {
    value.max(min).min(max)
}

pub(crate) fn greater_or_equal(x1: f64, x2: f64, epsilon: f64) -> bool {
    x2 - x1 <= epsilon
}

pub(crate) fn nearly_equal(x1: f64, x2: f64, epsilon: f64) -> bool {
    (x1 - x2).abs() < epsilon
}

/// Whether `value` is a power of ten; huge values are assumed to be.
pub(crate) fn is_base_decimal(value: f64) -> bool {
    const ASSUMED_DECIMAL_ABOVE: f64 = 1e18;
    if value < 0.0 {
        return false;
    }
    if value > ASSUMED_DECIMAL_ABOVE {
        return true;
    }
    let mut current = value;
    while current > 1.0 {
        if current % 10.0 != 0.0 {
            return false;
        }
        current /= 10.0;
    }
    true
}

/// Upstream `suggestPriceScaleWidth` and `suggestTimeScaleHeight`: the next even size.
pub fn even_size(value: f64) -> f64 {
    let ceiled = value.ceil();
    ceiled + ceiled % 2.0
}
