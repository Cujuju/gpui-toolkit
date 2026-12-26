// Ported from TradingView Lightweight Charts unit tests (Apache-2.0); changed: rewritten in Rust.
//! From `time-scale.spec.ts`, "TimeScale".

use super::{assert_close, points};
use crate::animation::OffsetAnimation;
use crate::time_scale::{TimeScale, TimeScaleOptions, VisibleRange};

fn scale(options: TimeScaleOptions, width: f64, last_index: i32) -> TimeScale {
    let mut scale = TimeScale::new(options);
    scale.set_width(width);
    scale.points = points(0, last_index + 1);
    scale.points_changed(0);
    scale.set_base_index(Some(last_index), 0);
    scale
}

fn one_pixel_bars() -> TimeScale {
    scale(
        TimeScaleOptions {
            bar_spacing: 1.0,
            ..TimeScaleOptions::default()
        },
        500.0,
        499,
    )
}

fn two_huge_bars() -> TimeScale {
    let options = TimeScaleOptions {
        min_bar_spacing: 0.0,
        max_bar_spacing: Some(100_000.0),
        ..TimeScaleOptions::default()
    };
    scale(options, 400.0, 1)
}

#[test]
fn index_to_coordinate_and_coordinate_to_index_are_inverse() {
    let scale = one_pixel_bars();
    assert_eq!(
        scale.index_to_coordinate(scale.coordinate_to_index(499.5)),
        499.5
    );
}

#[test]
fn coordinate_functions_agree() {
    let scale = one_pixel_bars();
    assert_eq!(scale.index_to_coordinate(1), 0.5);
    assert_eq!(scale.logical_to_coordinate(1.0), 0.5);
}

#[test]
fn set_logical_range_applies_ranges_shorter_than_the_minimal_bar_count() {
    let mut scale = two_huge_bars();
    scale.set_logical_range(VisibleRange {
        from: 0.49,
        to: 0.51,
    });
    let range = scale.visible_logical_range().expect("range");
    assert_close(range.from, 0.49, 1e-6);
    assert_close(range.to, 0.51, 1e-6);
}

#[test]
fn fit_content_works_with_a_large_maximum_spacing_and_a_few_bars() {
    let mut scale = two_huge_bars();
    scale.fit_content();
    assert_eq!(
        scale.visible_logical_range(),
        Some(VisibleRange { from: 0.0, to: 1.0 })
    );
}

#[test]
fn time_to_index() {
    let mut scale = TimeScale::new(TimeScaleOptions::default());
    assert_eq!(scale.time_to_index(123.0, false), None);
    scale.points = points(0, 3);
    scale.points_changed(0);
    for index in 0..3 {
        assert_eq!(scale.time_to_index(f64::from(index), false), Some(index));
    }
    assert_eq!(scale.time_to_index(-1.0, false), None);
    assert_eq!(scale.time_to_index(3.0, false), None);
    assert_eq!(scale.time_to_index(0.5, false), None);
    assert_eq!(scale.time_to_index(3.0, true), Some(2));
    assert_eq!(scale.time_to_index(-1.0, true), Some(0));
    assert_eq!(scale.time_to_index(0.5, true), Some(1));
}

const START: f64 = 1000.0;

fn animation() -> OffsetAnimation {
    TimeScale::new(TimeScaleOptions::default()).animate_to_offset(-200.0, START, 400.0)
}

#[test]
fn offset_animation_finishes_once_the_duration_has_passed() {
    assert!(!animation().finished(START));
    assert!(!animation().finished(START + 399.0));
    assert!(animation().finished(START + 1000.0));
}

#[test]
fn offset_animation_ends_at_the_exact_target() {
    assert_eq!(animation().position(START + 400.0), -200.0);
    assert_eq!(animation().position(START + 100_000.0), -200.0);
}

#[test]
fn offset_animation_stays_at_the_source_before_the_start() {
    assert!(!animation().finished(START - 1.0));
    assert_eq!(animation().position(START - 1.0), 0.0);
    assert_eq!(animation().position(START - 100.0), 0.0);
}
