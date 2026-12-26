// Ported from TradingView Lightweight Charts unit tests (Apache-2.0); changed: rewritten in Rust.
//! From `chart-model-scroll.spec.ts`.

use super::{assert_close, model, points};
use crate::animation::{KineticAnimation, TimeScaleAnimation};
use crate::model::ChartModel;
use crate::time_scale::TimeScaleOptions;

fn create(options: TimeScaleOptions, bars: i32) -> ChartModel {
    let mut model = model(TimeScaleOptions {
        bar_spacing: 1.0,
        ..options
    });
    model.set_width(500.0);
    model.replace_points(Some(bars - 1), points(0, bars), 0, 0.0);
    model
}

fn default_chart() -> ChartModel {
    create(TimeScaleOptions::default(), 500)
}

/// Shows `total` bars starting at time `from`, changed from index `changed`.
fn load(model: &mut ChartModel, from: i32, total: i32, changed: usize) {
    model.replace_points(Some(total - 1), points(from, total), changed, 0.0);
}

fn offset(model: &ChartModel) -> f64 {
    model.time_scale().right_offset()
}

fn kinetic_position(model: &ChartModel) -> f64 {
    model.time_scale().kinetic_scroll_position()
}

#[derive(Clone, Copy)]
struct Fling {
    pixels_per_move: f64,
    update: Option<fn(&mut ChartModel)>,
    update_at_move: usize,
    release_delay: f64,
    bar_spacing: f64,
    right_offset: f64,
}

impl Fling {
    fn new(pixels_per_move: f64) -> Self {
        Self {
            pixels_per_move,
            update: None,
            update_at_move: 5,
            release_delay: 0.0,
            bar_spacing: 6.0,
            right_offset: -100.0,
        }
    }

    fn with(self, update: fn(&mut ChartModel)) -> Self {
        Self {
            update: Some(update),
            ..self
        }
    }

    fn released_after(self, release_delay: f64) -> Self {
        Self {
            release_delay,
            ..self
        }
    }

    /// Drags six moves over 1000 bars, then returns how far the fling would travel.
    fn distance(self) -> f64 {
        let spacing = self.bar_spacing;
        let mut model = model(TimeScaleOptions {
            bar_spacing: spacing,
            ..TimeScaleOptions::default()
        });
        model.set_width(600.0);
        load(&mut model, 0, 1000, 0);
        model.set_right_offset(self.right_offset);
        let mut animation =
            KineticAnimation::new(0.2 / spacing, 7.0 / spacing, 0.997, 15.0 / spacing);
        let (mut x, mut now) = (300.0, 0.0);
        model.start_scroll_time(x);
        animation.add_position(kinetic_position(&model), now);
        for step in 0..6 {
            now += 16.0;
            x += self.pixels_per_move;
            model.scroll_time_to(x);
            if let Some(update) = self.update.filter(|_| step == self.update_at_move) {
                update(&mut model);
            }
            animation.add_position(kinetic_position(&model), now);
        }
        model.end_scroll_time();
        let release = now + self.release_delay;
        animation.start(offset(&model), release);
        if animation.finished(release) {
            return 0.0;
        }
        animation.position(release + 5000.0) - offset(&model)
    }
}

fn append_50(model: &mut ChartModel) {
    load(model, 0, 1050, 1000);
}

fn prepend_50(model: &mut ChartModel) {
    load(model, -50, 1050, 0);
}

fn truncate_100(model: &mut ChartModel) {
    load(model, 0, 900, 900);
}

fn new_bar(model: &mut ChartModel) {
    load(model, 0, 1001, 1000);
}

#[test]
fn appended_bars_do_not_change_the_fling() {
    let plain = Fling::new(10.0).distance();
    let appended = Fling {
        update_at_move: 3,
        ..Fling::new(10.0).with(append_50)
    }
    .distance();
    assert!(plain < 0.0);
    assert_close(appended, plain, 1e-9);
}

#[test]
fn prepended_or_removed_bars_do_not_start_a_fling_during_a_slow_drag() {
    assert_eq!(Fling::new(1.0).released_after(10.0).distance(), 0.0);
    for update in [prepend_50, truncate_100] {
        for delay in [10.0, 49.0] {
            assert_eq!(
                Fling::new(1.0)
                    .with(update)
                    .released_after(delay)
                    .distance(),
                0.0
            );
        }
    }
}

#[test]
fn a_new_bar_that_shifts_the_view_does_not_start_a_fling() {
    let last_bar_visible = Fling {
        bar_spacing: 30.0,
        right_offset: 5.0,
        ..Fling::new(1.0)
    };
    assert_eq!(last_bar_visible.released_after(10.0).distance(), 0.0);
    assert_eq!(
        last_bar_visible
            .with(new_bar)
            .released_after(10.0)
            .distance(),
        0.0
    );
    assert_eq!(
        last_bar_visible
            .with(new_bar)
            .released_after(49.0)
            .distance(),
        0.0
    );
}

#[test]
fn prepended_bars_do_not_change_the_fling_of_a_fast_drag() {
    let plain = Fling::new(10.0).distance();
    assert!(plain < 0.0);
    assert_close(Fling::new(10.0).with(prepend_50).distance(), plain, 1e-9);
}

#[test]
fn the_kinetic_position_moves_only_when_the_view_is_scrolled() {
    let mut model = default_chart();
    model.start_scroll_time(100.0);
    model.scroll_time_to(300.0);
    let position = kinetic_position(&model);
    load(&mut model, 0, 550, 500);
    assert_eq!(offset(&model), -250.0);
    assert_eq!(kinetic_position(&model), position);
    load(&mut model, -50, 600, 0);
    assert_eq!(offset(&model), -250.0);
    assert_eq!(kinetic_position(&model), position);
    model.scroll_time_to(310.0);
    assert_eq!(kinetic_position(&model), position - 10.0);
}

#[test]
fn a_drag_clamped_at_the_oldest_bar_stays_put_when_bars_are_appended() {
    let mut model = default_chart();
    model.start_scroll_time(0.0);
    model.scroll_time_to(1000.0);
    assert_eq!(offset(&model), -498.0);
    let position = kinetic_position(&model);
    load(&mut model, 0, 550, 500);
    assert_eq!(offset(&model), -548.0);
    assert_eq!(kinetic_position(&model), position);
    model.scroll_time_to(1000.0);
    assert_eq!(offset(&model), -548.0);
    assert_eq!(kinetic_position(&model), position);
}

#[test]
fn keeps_the_position_when_several_batches_arrive_during_a_scroll() {
    let mut model = default_chart();
    model.start_scroll_time(100.0);
    model.scroll_time_to(300.0);
    assert_eq!(offset(&model), -200.0);
    load(&mut model, 0, 550, 500);
    assert_eq!(offset(&model), -250.0);
    model.scroll_time_to(310.0);
    assert_eq!(offset(&model), -260.0);
    load(&mut model, 0, 600, 550);
    assert_eq!(offset(&model), -310.0);
    model.scroll_time_to(320.0);
    assert_eq!(offset(&model), -320.0);
}

#[test]
fn keeps_following_new_bars_during_a_scroll_when_the_last_bar_is_visible() {
    let mut model = default_chart();
    model.start_scroll_time(100.0);
    model.scroll_time_to(90.0);
    assert_eq!(offset(&model), 10.0);
    load(&mut model, 0, 550, 500);
    assert_eq!(offset(&model), 10.0);
    model.scroll_time_to(80.0);
    assert_eq!(offset(&model), 20.0);
}

#[test]
fn a_fixed_left_edge_stays_put_when_bars_are_appended() {
    let options = TimeScaleOptions {
        fix_left_edge: true,
        ..TimeScaleOptions::default()
    };
    let mut model = create(options, 1000);
    model.start_scroll_time(0.0);
    model.scroll_time_to(2000.0);
    assert_eq!(offset(&model), -500.0);
    load(&mut model, 0, 1050, 1000);
    assert_eq!(offset(&model), -550.0);
    model.scroll_time_to(2000.0);
    assert_eq!(offset(&model), -550.0);
}

fn fling_into_the_past() -> KineticAnimation {
    let mut animation = KineticAnimation::new(0.2, 7.0, 0.997, 15.0);
    animation.add_position(-180.0, 0.0);
    animation.add_position(-200.0, 16.0);
    animation.start(-200.0, 20.0);
    assert!(!animation.finished(20.0));
    animation
}

#[test]
fn shifts_a_running_fling_when_bars_are_appended() {
    let mut model = default_chart();
    model.set_right_offset(-200.0);
    let animation = fling_into_the_past();
    let before = animation.position(100.0);
    model.set_animation(Some(TimeScaleAnimation::Kinetic(animation)));
    load(&mut model, 0, 550, 500);
    assert_eq!(offset(&model), -250.0);
    assert_eq!(
        model.animation().expect("animation").position(100.0),
        before - 50.0
    );
}

#[test]
fn a_stopped_animation_stays_stopped_when_bars_are_appended() {
    let mut model = default_chart();
    model.set_right_offset(-200.0);
    model.set_animation(Some(TimeScaleAnimation::Kinetic(fling_into_the_past())));
    model.set_animation(None);
    load(&mut model, 0, 550, 500);
    assert!(model.animation().is_none());
    assert_eq!(offset(&model), -250.0);
}
