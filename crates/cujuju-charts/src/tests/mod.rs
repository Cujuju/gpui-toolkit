// Ported from TradingView Lightweight Charts unit tests (Apache-2.0); changed: rewritten in Rust.
//! Upstream unit tests, ported by hand. Each file names its source.

mod animation;
mod base_time;
mod data_layer;
mod format;
mod plot_list;
mod price_scale;
mod scroll;
mod time_scale;

use crate::calendar::{TickWeight, Time};
use crate::data_layer::{DataUpdate, TimePoints};
use crate::model::{ChartModel, ChartOptions};
use crate::plot_list::TimeIndex;
use crate::time_scale::TimeScaleOptions;

fn assert_close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} is not close to {expected}"
    );
}

fn points(from: i32, count: i32) -> TimePoints {
    let times: Vec<Time> = (from..from + count).map(f64::from).collect();
    TimePoints {
        weights: vec![TickWeight::Minute1; times.len()],
        times,
    }
}

fn model(options: TimeScaleOptions) -> ChartModel {
    ChartModel::new(ChartOptions {
        time_scale: options,
        ..ChartOptions::default()
    })
}

impl ChartModel {
    /// Upstream `updateTimeScale` with a new point list.
    fn replace_points(
        &mut self,
        base: Option<TimeIndex>,
        points: TimePoints,
        from: usize,
        now: f64,
    ) {
        let old_first_time = self.time_scale().index_to_time(0);
        self.time_scale_mut().points = points;
        let changed_from = Some(from);
        self.update_time_scale(
            DataUpdate {
                changed_from,
                base_index: base,
                old_first_time,
            },
            now,
        );
    }

    /// Upstream `updateTimeScale` with only a new base index.
    fn move_base(&mut self, base: Option<TimeIndex>) {
        let old_first_time = self.time_scale().index_to_time(0);
        self.update_time_scale(
            DataUpdate {
                changed_from: None,
                base_index: base,
                old_first_time,
            },
            0.0,
        );
    }

    fn right_edge(&self) -> f64 {
        f64::from(self.time_scale().base_index()) + self.time_scale().right_offset()
    }
}
