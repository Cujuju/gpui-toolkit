// Ported from TradingView Lightweight Charts unit tests (Apache-2.0); changed: rewritten in Rust.
//! From `price-scale.spec.ts` and `price-scale-degenerate-range.spec.ts`.

use super::assert_close;
use crate::format::PriceFormat;
use crate::price_range::{PriceRange, PriceScaleMode};
use crate::price_scale::{PriceScale, PriceScaleOptions, ScaleSource};

fn scale() -> PriceScale {
    let mut scale = PriceScale::new(PriceScaleOptions::default(), 12.0);
    scale.set_format(Some(PriceFormat::default()));
    scale
}

#[test]
fn visible_range_with_normal_and_logarithmic_mode() {
    let mut scale = scale();
    scale.set_height(500.0);
    scale.set_range(Some(PriceRange::new(0.0, 100_000.0)));
    assert_eq!(
        scale.visible_values(),
        Some(PriceRange::new(0.0, 100_000.0))
    );
    scale.set_mode(PriceScaleMode::Logarithmic);
    // Upstream rounds to whole units here because the scale has no series.
    let range = scale.visible_values().expect("range");
    assert_eq!((range.min.round(), range.max.round()), (0.0, 100_000.0));
}

fn constant_source(value: f64) -> [ScaleSource; 1] {
    [ScaleSource {
        first_value: value,
        range: Some(PriceRange::new(value, value)),
    }]
}

#[test]
fn converts_a_constant_huge_price_to_a_finite_coordinate() {
    let mut scale = scale();
    scale.set_height(100.0);
    scale.fit(&constant_source(1e16));
    let range = scale.range().expect("range");
    assert!(range.min < range.max);
    assert!(scale.price_to_coordinate(1e16, 1e16).is_finite());
}

#[test]
fn keeps_logarithmic_coordinates_stable_for_constant_prices() {
    for value in [1e8, 1e12, 1e16, -1e16, 1e30] {
        let mut scale = scale();
        scale.fit(&constant_source(value));
        scale.set_mode(PriceScaleMode::Logarithmic);
        scale.set_height(2000.0);
        scale.fit(&constant_source(value));
        let range = scale.range().expect("range");
        assert!(range.min < range.max);
        assert!(scale.price_to_coordinate(value, value).is_finite());
        for y in (200..1600).step_by(23).map(f64::from) {
            let price = scale.coordinate_to_price(y, value);
            assert_close(scale.price_to_coordinate(price, value), y, 0.001);
        }
    }
}

#[test]
fn keeps_ten_price_steps_around_an_ordinary_constant_price() {
    let mut scale = scale();
    scale.fit(&constant_source(42.0));
    let range = scale.range().expect("range");
    assert_close(range.min, 41.95, 1e-9);
    assert_close(range.max, 42.05, 1e-9);
}
