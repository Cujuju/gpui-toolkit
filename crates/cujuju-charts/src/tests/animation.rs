// Ported from TradingView Lightweight Charts unit tests (Apache-2.0); changed: rewritten in Rust.
//! From `kinetic-animation.spec.ts` and `time-scale-animation-append.spec.ts`.

use super::{assert_close, model, points};
use crate::animation::KineticAnimation;
use crate::model::ChartModel;
use crate::time_scale::TimeScaleOptions;

const START: f64 = 25.0;

fn started() -> KineticAnimation {
    let mut animation = KineticAnimation::new(0.01, 10.0, 0.997, 0.5);
    animation.add_position(0.0, 0.0);
    animation.add_position(5.0, 10.0);
    animation.add_position(10.0, 20.0);
    animation.start(10.0, START);
    animation
}

fn whole_duration(animation: &KineticAnimation) -> f64 {
    (0..)
        .map(f64::from)
        .find(|&elapsed| animation.finished(START + elapsed))
        .expect("ends")
}

#[test]
fn is_finished_when_not_started() {
    assert!(KineticAnimation::new(0.01, 10.0, 0.997, 0.5).finished(0.0));
}

#[test]
fn finishes_only_after_its_duration() {
    let animation = started();
    assert!(!animation.finished(START));
    let duration = whole_duration(&animation);
    assert!(duration > 1.0);
    assert!(animation.finished(START + duration + 1000.0));
}

#[test]
fn does_not_move_past_its_end() {
    let animation = started();
    let duration = whole_duration(&animation);
    let end = animation.position(START + duration);
    assert_eq!(animation.position(START + duration + 1.0), end);
    assert_eq!(animation.position(START + duration + 100_000.0), end);
}

#[test]
fn stays_at_its_start_for_earlier_frames() {
    let animation = started();
    assert!(!animation.finished(START - 1.0));
    assert_eq!(animation.position(START - 1.0), 10.0);
    assert_eq!(animation.position(START - 100.0), 10.0);
}

#[test]
fn is_finished_right_away_when_too_slow() {
    let mut animation = KineticAnimation::new(0.0001, 10.0, 0.997, 0.0);
    animation.add_position(0.0, 0.0);
    animation.add_position(0.01, 10.0);
    animation.start(0.01, 10.0);
    assert!(animation.finished(10.0));
    assert!(animation.finished(9.0));
}

#[test]
fn moves_in_the_direction_of_the_gesture() {
    let animation = started();
    assert_eq!(animation.position(START), 10.0);
    assert!(animation.position(START + 100.0) > 10.0);
}

const NOW: f64 = 1000.0;
const DURATION: f64 = 400.0;

fn model_with_bars() -> ChartModel {
    let mut model = model(TimeScaleOptions {
        bar_spacing: 1.0,
        ..TimeScaleOptions::default()
    });
    model.set_width(500.0);
    model.replace_points(Some(499), points(0, 500), 0, NOW);
    model
}

fn animated_offset(model: &ChartModel, now: f64) -> f64 {
    model.animation().expect("animation").position(now)
}

#[test]
fn preserves_an_animated_historical_view_when_a_time_anchor_is_cleared() {
    let mut model = model_with_bars();
    model.replace_points(Some(499), points(0, 550), 500, NOW);
    model.set_base_time(Some(540.0), NOW);
    model.set_right_offset(-200.0);
    model.scroll_to_offset(0.0, NOW, DURATION);
    let now = NOW + 100.0;
    model.advance_animation(now);
    let right = model.right_edge();
    model.set_base_time(None, now);
    let base = f64::from(model.time_scale().base_index());
    assert_close(base + animated_offset(&model, now), right, 0.01);
    assert_eq!(animated_offset(&model, NOW + DURATION), 0.0);
}

#[test]
fn keeps_the_view_in_place_when_bars_are_appended_mid_animation() {
    let mut model = model_with_bars();
    model.set_right_offset(-200.0);
    model.scroll_to_offset(0.0, NOW, DURATION);
    let now = NOW + 192.0;
    model.advance_animation(now);
    let before = model.right_edge();
    model.replace_points(Some(549), points(0, 550), 500, now);
    model.advance_animation(now);
    assert_close(model.right_edge(), before, 0.01);
    assert_eq!(animated_offset(&model, NOW + DURATION), 0.0);
}
