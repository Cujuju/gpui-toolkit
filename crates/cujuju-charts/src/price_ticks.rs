// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten in Rust. See ../UPSTREAM.md.
//! Picks round price steps for the price axis.

use crate::math::{greater_or_equal, is_base_decimal, nearly_equal};

const EPSILON: f64 = 1e-14;
/// Orders in which a power of ten is divided to reach a round step.
const DIVIDER_ORDERS: [[f64; 3]; 3] = [[2.0, 2.5, 2.0], [2.0, 2.0, 2.5], [2.5, 2.0, 2.0]];
const DECIMAL_FRACTION_DIVIDERS: [f64; 3] = [2.0, 2.5, 2.0];

/// The smallest round step that keeps marks at least `max_step` apart.
///
/// `base` is the number of price steps per unit, such as 100 for cents.
pub(crate) fn tick_span(base: f64, high: f64, low: f64, max_step: f64) -> f64 {
    DIVIDER_ORDERS
        .iter()
        .map(|dividers| span_with(base, dividers, high, low, max_step))
        .fold(f64::INFINITY, f64::min)
}

fn span_with(base: f64, dividers: &[f64; 3], high: f64, low: f64, max_step: f64) -> f64 {
    let min_move = if base == 0.0 { 0.0 } else { 1.0 / base };
    let above_min_move = |span: f64| span > min_move + EPSILON;
    let mut span = 10f64.powf((high - low).log10().ceil().max(0.0));

    let mut cycle = dividers.iter().cycle();
    let mut divider = dividers[0];
    cycle.next();
    while above_min_move(span)
        && greater_or_equal(span, max_step * divider, EPSILON)
        && greater_or_equal(span, 1.0, EPSILON)
    {
        span /= divider;
        divider = *cycle.next().unwrap_or(&divider);
    }
    if span <= min_move + EPSILON {
        span = min_move;
    }
    span = span.max(1.0);

    let fractions = fraction_dividers(base);
    if !fractions.is_empty() && nearly_equal(span, 1.0, EPSILON) {
        let mut cycle = fractions.iter().cycle();
        let mut divider = fractions[0];
        cycle.next();
        while greater_or_equal(span, max_step * divider, EPSILON) && above_min_move(span) {
            span /= divider;
            divider = *cycle.next().unwrap_or(&divider);
        }
    }
    span
}

/// Dividers that reach the smallest price step. Bases of 2s and 5s, such as 32nds, work.
fn fraction_dividers(base: f64) -> Vec<f64> {
    if is_base_decimal(base) {
        return DECIMAL_FRACTION_DIVIDERS.to_vec();
    }
    let mut dividers = Vec::new();
    let mut rest = base;
    while rest != 1.0 {
        if rest % 2.0 == 0.0 {
            dividers.push(2.0);
            rest /= 2.0;
        } else if rest % 5.0 == 0.0 {
            dividers.extend([2.0, 2.5]);
            rest /= 5.0;
        } else {
            // Upstream throws here; steps of the decimal kind still give usable marks.
            return DECIMAL_FRACTION_DIVIDERS.to_vec();
        }
    }
    dividers
}
