// Ported from TradingView Lightweight Charts unit tests (Apache-2.0); changed: rewritten in Rust.
//! From `time-scale.spec.ts`, "Time scale base time" (PR #2266).

use super::{model, points};
use crate::model::ChartModel;
use crate::time_scale::TimeScaleOptions;

const LAST_PRICE: i32 = 99;
const PEER: i32 = 105;
const LAST_SLOT: i32 = 110;

fn create(follow: bool) -> ChartModel {
    let mut model = model(TimeScaleOptions {
        shift_visible_range_on_new_bar: follow,
        ..TimeScaleOptions::default()
    });
    model.set_width(300.0);
    model.replace_points(Some(LAST_PRICE), points(0, LAST_SLOT + 1), 0, 0.0);
    model
}

#[test]
fn leaves_trailing_blanks_alone_by_default_and_requires_an_exact_match() {
    let mut model = create(true);
    assert_eq!(model.time_scale().base_index(), LAST_PRICE);
    model.set_base_time(Some(f64::from(PEER) + 0.5), 0.0);
    assert_eq!(model.time_scale().base_index(), LAST_PRICE);
    model.set_base_time(Some(f64::from(PEER)), 0.0);
    assert_eq!(model.time_scale().base_index(), PEER);
    assert_eq!(model.time_scale().right_offset(), 0.0);
    model.move_base(Some(LAST_PRICE));
    assert_eq!(model.time_scale().base_index(), PEER);
    model.move_base(Some(LAST_SLOT));
    assert_eq!(model.time_scale().base_index(), LAST_SLOT);
    model.move_base(Some(LAST_PRICE));
    assert_eq!(model.time_scale().base_index(), PEER);
    model.set_base_time(None, 0.0);
    assert_eq!(model.time_scale().base_index(), LAST_PRICE);
}

#[test]
fn resolves_the_requested_time_again_after_an_empty_axis_and_a_prepend() {
    let mut model = create(true);
    model.replace_points(None, points(0, 0), 0, 0.0);
    model.set_base_time(Some(f64::from(PEER)), 0.0);
    assert!(model.time_scale().is_empty());
    model.replace_points(Some(LAST_PRICE), points(0, LAST_PRICE + 1), 0, 0.0);
    assert_eq!(model.time_scale().base_index(), LAST_PRICE);
    model.replace_points(Some(LAST_PRICE), points(0, LAST_SLOT + 1), 0, 0.0);
    assert_eq!(model.time_scale().base_index(), PEER);
    model.replace_points(Some(LAST_PRICE + 1), points(-1, LAST_SLOT + 2), 0, 0.0);
    assert_eq!(model.time_scale().base_index(), PEER + 1);
}

#[test]
fn keeps_history_stationary_on_attach_move_and_detach_including_at_the_left_limit() {
    let mut model = create(true);
    for offset in [-1, -30, -LAST_SLOT] {
        model.set_right_offset(f64::from(offset));
        let right = model.right_edge();
        for anchor in [Some(PEER), Some(LAST_SLOT), Some(PEER), None] {
            model.set_base_time(anchor.map(f64::from), 0.0);
            assert_eq!(model.right_edge(), right);
        }
    }
}

#[test]
fn honors_disabled_follow_and_the_default_whitespace_replacement_policy() {
    let mut model = create(false);
    model.set_base_time(Some(f64::from(PEER)), 0.0);
    assert_eq!(
        model.time_scale().right_offset(),
        f64::from(LAST_PRICE - PEER)
    );
    let mut ordinary = create(true);
    ordinary.move_base(Some(PEER));
    assert_eq!(
        ordinary.time_scale().right_offset(),
        f64::from(LAST_PRICE - PEER)
    );
}
