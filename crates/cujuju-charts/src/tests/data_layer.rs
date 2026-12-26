// Ported from TradingView Lightweight Charts unit tests (Apache-2.0); changed: rewritten in Rust.
//! From `data-layer.spec.ts`. Business days, date strings and custom values are not ported.

use crate::calendar::TickWeight::{self, Day, Hour1, Minute5, Minute30, Month, Year};
use crate::data_layer::{DataError, DataLayer, DataUpdate, Item, SeriesId, TimePoints};
use crate::plot_list::{Plot, RowShape};

#[derive(Default)]
struct Fixture {
    layer: DataLayer,
    points: TimePoints,
}

impl Fixture {
    fn series(&mut self) -> SeriesId {
        self.layer.add_series(RowShape::Single)
    }

    /// A new series with a zero at each time.
    fn with(&mut self, times: &[i32]) -> SeriesId {
        let id = self.series();
        self.set(id, times);
        id
    }

    fn set(&mut self, id: SeriesId, times: &[i32]) -> DataUpdate {
        let items: Vec<Item> = times.iter().map(|&time| bar(time)).collect();
        self.set_items(id, &items)
    }

    fn set_items(&mut self, id: SeriesId, items: &[Item]) -> DataUpdate {
        self.layer
            .set(&mut self.points, id, items)
            .expect("valid data")
    }

    fn try_update(&mut self, id: SeriesId, item: Item) -> Result<DataUpdate, DataError> {
        self.layer.update(&mut self.points, id, item, false)
    }

    fn update(&mut self, id: SeriesId, item: Item) -> DataUpdate {
        self.try_update(id, item).expect("valid update")
    }

    fn update_history(&mut self, id: SeriesId, item: Item) -> DataUpdate {
        self.layer
            .update(&mut self.points, id, item, true)
            .expect("valid update")
    }

    /// Popped times, and the change.
    fn pop(&mut self, id: SeriesId, count: usize) -> (Vec<f64>, DataUpdate) {
        let (rows, update) = self.layer.pop(&mut self.points, id, count);
        (rows.into_iter().map(|(time, _)| time).collect(), update)
    }

    fn assert_points(&self, expected: &[(i32, TickWeight)]) {
        let times: Vec<f64> = expected.iter().map(|&(time, _)| f64::from(time)).collect();
        let weights: Vec<TickWeight> = expected.iter().map(|&(_, weight)| weight).collect();
        assert_eq!(self.points.times, times);
        assert_eq!(self.points.weights, weights);
    }

    /// Checks each bar's index and time.
    fn assert_bars(&self, id: SeriesId, expected: &[(i32, i32)]) {
        let bars: Vec<(i32, i32)> = self
            .layer
            .bars(id)
            .indices()
            .iter()
            .map(|&index| (index, self.points.times[index as usize] as i32))
            .collect();
        assert_eq!(bars, expected);
    }
}

fn bar(time: i32) -> Item {
    Item::value(f64::from(time), 0.0)
}

fn blank(time: i32) -> Item {
    Item::whitespace(f64::from(time))
}

fn assert_change(update: DataUpdate, base_index: Option<i32>, changed_from: Option<usize>) {
    assert_eq!(
        (update.base_index, update.changed_from),
        (base_index, changed_from)
    );
}

#[test]
fn appends_a_series_that_changes_the_time_scale() {
    let mut data = Fixture::default();
    let (first, second) = (data.series(), data.series());
    assert_change(data.set(first, &[1000, 3000]), Some(1), Some(0));
    data.assert_points(&[(1000, Year), (3000, Minute30)]);
    data.assert_bars(first, &[(0, 1000), (1, 3000)]);

    assert_change(data.set(second, &[2000, 4000]), Some(3), Some(1));
    data.assert_points(&[
        (1000, Year),
        (2000, Minute30),
        (3000, Minute5),
        (4000, Hour1),
    ]);
    data.assert_bars(first, &[(0, 1000), (2, 3000)]);
    data.assert_bars(second, &[(1, 2000), (3, 4000)]);
}

#[test]
fn appends_a_series_that_leaves_the_time_scale_alone() {
    let mut data = Fixture::default();
    data.with(&[1000, 3000]);
    let second = data.series();
    assert_change(data.set(second, &[1000, 3000]), Some(1), None);
    data.assert_bars(second, &[(0, 1000), (1, 3000)]);
}

#[test]
fn removes_a_series_and_its_points() {
    let mut data = Fixture::default();
    let first = data.with(&[2000, 5000]);
    let second = data.with(&[3000, 7000]);
    let third = data.with(&[4000, 6000]);
    assert_change(data.set(third, &[]), Some(3), Some(2));
    data.assert_points(&[
        (2000, Year),
        (3000, Minute5),
        (5000, Hour1),
        (7000, Minute30),
    ]);
    data.assert_bars(first, &[(0, 2000), (2, 5000)]);
    data.assert_bars(second, &[(1, 3000), (3, 7000)]);
    data.assert_bars(third, &[]);
}

#[test]
fn removes_a_series_whose_points_others_share() {
    let mut data = Fixture::default();
    data.with(&[2000, 5000]);
    data.with(&[3000, 7000]);
    let third = data.with(&[2000, 7000]);
    assert_change(data.set(third, &[]), Some(3), None);
    data.assert_bars(third, &[]);
}

#[test]
fn adds_points_at_the_end() {
    let mut data = Fixture::default();
    let first = data.with(&[1000, 3000]);
    let second = data.with(&[2000, 4000]);
    assert_change(data.update(first, bar(5000)), Some(4), Some(4));
    assert_change(data.update(second, bar(6000)), Some(5), Some(5));
    data.assert_points(&[
        (1000, Year),
        (2000, Minute30),
        (3000, Minute5),
        (4000, Hour1),
        (5000, Minute5),
        (6000, Minute30),
    ]);
}

#[test]
fn changes_the_last_point() {
    let mut data = Fixture::default();
    let first = data.with(&[1000, 4000]);
    let second = data.with(&[2000, 4000]);
    assert_change(data.update(first, bar(4000)), Some(2), None);
    assert_change(data.update(second, bar(4000)), Some(2), None);
    data.assert_bars(first, &[(0, 1000), (2, 4000)]);
    data.assert_bars(second, &[(1, 2000), (2, 4000)]);
}

#[test]
fn changes_historical_points() {
    let mut data = Fixture::default();
    let first = data.with(&[1000, 3000, 4000, 6000, 8000]);
    data.with(&[2000, 5000, 7000]);
    let mut changed = [0.0; 5];
    for (position, time) in [(1, 3000.0), (3, 6000.0), (2, 4000.0), (4, 8000.0)] {
        assert_change(
            data.update_history(first, Item::value(time, 1.0)),
            Some(7),
            None,
        );
        changed[position] = 1.0;
        let bars = data.layer.bars(first);
        let closes: Vec<f64> = (0..5).map(|at| bars.value(at, Plot::Close)).collect();
        assert_eq!(closes, changed);
        data.assert_bars(
            first,
            &[(0, 1000), (2, 3000), (3, 4000), (5, 6000), (7, 8000)],
        );
    }
}

#[test]
fn adds_a_point_in_the_middle() {
    let mut data = Fixture::default();
    let first = data.with(&[5000, 6000]);
    let second = data.with(&[2000, 3000]);
    assert_change(data.update(second, bar(4000)), Some(4), Some(2));
    data.assert_points(&[
        (2000, Minute30),
        (3000, Minute5),
        (4000, Hour1),
        (5000, Minute5),
        (6000, Minute30),
    ]);
    data.assert_bars(first, &[(3, 5000), (4, 6000)]);
    data.assert_bars(second, &[(0, 2000), (1, 3000), (2, 4000)]);
}

#[test]
fn weighs_days() {
    const OCTOBER_FIRST_2019: i32 = 1_569_888_000;
    let mut data = Fixture::default();
    data.with(&[OCTOBER_FIRST_2019, OCTOBER_FIRST_2019 + 86_400]);
    data.assert_points(&[
        (OCTOBER_FIRST_2019, Month),
        (OCTOBER_FIRST_2019 + 86_400, Day),
    ]);
}

#[test]
fn clears_and_restores_series() {
    let times: Vec<i32> = (0..10).map(|day| 1_514_764_800 + day * 86_400).collect();
    let mut data = Fixture::default();
    let first = data.with(&times);
    let second = data.with(&times);
    assert_change(data.set(first, &[]), Some(9), None);
    assert_change(data.set(second, &[]), None, Some(0));
    assert!(data.points.is_empty());
    assert_change(data.set(first, &times), Some(9), Some(0));
    assert_change(data.set(second, &times), Some(9), None);
}

#[test]
fn setting_the_same_times_changes_nothing() {
    let mut data = Fixture::default();
    let first = data.with(&[1000, 3000]);
    assert_change(data.set(first, &[1000, 3000]), Some(1), None);
    data.with(&[1000, 3000]);
    assert_change(data.set(first, &[1000, 3000]), Some(1), None);
    data.assert_bars(first, &[(0, 1000), (1, 3000)]);
}

#[test]
fn removing_either_overlapping_series_reindexes_the_other() {
    let sparse: Vec<i32> = (0..10).map(|step| 1 + 3 * step).collect();
    let dense: Vec<i32> = (4..14).collect();
    for removed in [0, 1] {
        let mut data = Fixture::default();
        let ids = [data.with(&sparse), data.with(&dense)];
        let update = data.set(ids[removed], &[]);
        assert_eq!(update.base_index, Some(9));
        assert!(update.changed_from.is_some());
        assert_eq!(data.layer.bars(ids[removed]).len(), 0);
        assert_eq!(
            data.layer.bars(ids[1 - removed]).indices(),
            (0..10).collect::<Vec<_>>()
        );
    }
}

#[test]
fn whitespace_takes_a_slot_without_a_bar() {
    let mut data = Fixture::default();
    let id = data.series();
    let update = data.set_items(id, &[bar(1000), blank(2000), blank(3000), bar(4000)]);
    assert_change(update, Some(3), Some(0));
    data.assert_points(&[
        (1000, Minute5),
        (2000, Minute30),
        (3000, Minute5),
        (4000, Hour1),
    ]);
    data.assert_bars(id, &[(0, 1000), (3, 4000)]);
}

#[test]
fn whitespace_can_be_appended() {
    let mut data = Fixture::default();
    let id = data.with(&[1000, 4000]);
    assert_change(data.update(id, blank(5000)), Some(1), Some(2));
    data.assert_points(&[(1000, Year), (4000, Hour1), (5000, Minute5)]);
    data.assert_bars(id, &[(0, 1000), (1, 4000)]);
}

#[test]
fn bars_and_whitespace_replace_each_other() {
    let mut data = Fixture::default();
    let id = data.series();
    data.set_items(id, &[bar(1000), bar(4000), blank(5000)]);
    assert_change(data.update(id, bar(5000)), Some(2), None);
    data.assert_bars(id, &[(0, 1000), (1, 4000), (2, 5000)]);
    assert_change(data.update(id, blank(5000)), Some(1), None);
    data.assert_bars(id, &[(0, 1000), (1, 4000)]);
}

#[test]
fn historical_updates_can_fill_whitespace() {
    let mut data = Fixture::default();
    let id = data.series();
    data.set_items(id, &[bar(1000), blank(2000), bar(3000)]);
    assert_change(data.update_history(id, blank(2000)), Some(2), None);
    data.assert_bars(id, &[(0, 1000), (2, 3000)]);
    assert_change(data.update_history(id, bar(2000)), Some(2), None);
    data.assert_bars(id, &[(0, 1000), (1, 2000), (2, 3000)]);
}

#[test]
fn historical_updates_can_use_a_point_of_another_series() {
    let mut data = Fixture::default();
    data.with(&[1000, 2000, 3000]);
    let second = data.with(&[1000, 3000]);
    assert_change(data.update_history(second, bar(2000)), Some(2), None);
    data.assert_bars(second, &[(0, 1000), (1, 2000), (2, 3000)]);
}

#[test]
fn appends_in_order_after_a_historical_update_adds_the_last_bar() {
    let mut data = Fixture::default();
    let first = data.with(&[1000, 2000]);
    data.with(&[1000, 3000]);
    data.update_history(first, bar(3000));
    data.update(first, bar(4000));
    data.assert_bars(first, &[(0, 1000), (1, 2000), (2, 3000), (3, 4000)]);
}

#[test]
fn historical_updates_never_move_the_last_time_back() {
    let mut data = Fixture::default();
    let id = data.series();
    data.set_items(id, &[bar(1000), blank(2000), blank(3000)]);
    data.update_history(id, bar(2000));
    for time in [2500, 2000] {
        let result = data.try_update(id, bar(time));
        assert!(matches!(result, Err(DataError::OlderThanLast { .. })));
    }
}

#[test]
fn historical_whitespace_moves_the_last_time_forward() {
    let mut data = Fixture::default();
    let first = data.with(&[1000]);
    data.with(&[1000, 3000]);
    data.update_history(first, blank(3000));
    let result = data.try_update(first, bar(2000));
    assert!(matches!(result, Err(DataError::OlderThanLast { .. })));
}

#[test]
fn whitespace_inserted_in_the_middle_moves_other_series() {
    let mut data = Fixture::default();
    let first = data.with(&[1000, 5000]);
    let second = data.with(&[2000, 3000]);
    assert_change(data.update(second, blank(4000)), Some(4), Some(3));
    data.assert_points(&[
        (1000, Year),
        (2000, Minute30),
        (3000, Minute5),
        (4000, Hour1),
        (5000, Minute5),
    ]);
    data.assert_bars(first, &[(0, 1000), (4, 5000)]);
    data.assert_bars(second, &[(1, 2000), (2, 3000)]);
}

#[test]
fn setting_new_data_removes_old_whitespace() {
    let mut data = Fixture::default();
    let first = data.with(&[1000, 5000]);
    let second = data.series();
    data.set_items(second, &[bar(2000), bar(3000), blank(4000)]);
    let update = data.set_items(second, &[bar(2000), bar(3000), blank(6000)]);
    assert_change(update, Some(3), Some(3));
    data.assert_points(&[
        (1000, Year),
        (2000, Minute30),
        (3000, Minute5),
        (5000, Hour1),
        (6000, Minute30),
    ]);
    data.assert_bars(first, &[(0, 1000), (3, 5000)]);
    data.assert_bars(second, &[(1, 2000), (2, 3000)]);
}

#[test]
fn pops_the_newest_bars() {
    let mut data = Fixture::default();
    let id = data.with(&[1000, 2000, 3000, 4000, 5000, 6000]);
    let (popped, update) = data.pop(id, 1);
    assert_eq!((popped, update.base_index), (vec![6000.0], Some(4)));
    let (popped, update) = data.pop(id, 2);
    assert_eq!((popped, update.base_index), (vec![5000.0, 4000.0], Some(2)));
    let (popped, update) = data.pop(id, 10);
    assert_eq!(
        (popped, update.base_index),
        (vec![3000.0, 2000.0, 1000.0], Some(0))
    );
    for count in [1, 0] {
        let (popped, update) = data.pop(id, count);
        assert_eq!((popped, update.base_index), (vec![], Some(0)));
    }
}

#[test]
fn popping_keeps_points_that_other_series_use() {
    let mut data = Fixture::default();
    let first = data.with(&[1000, 2000]);
    let second = data.with(&[2000, 3000]);
    let (popped, update) = data.pop(first, 1);
    assert_eq!((popped, update.base_index), (vec![2000.0], Some(2)));
    assert_eq!(data.points.times, [1000.0, 2000.0, 3000.0]);
    let (popped, update) = data.pop(first, 1);
    assert_eq!((popped, update.base_index), (vec![1000.0], Some(1)));
    assert_eq!(data.points.times, [2000.0, 3000.0]);
    let (popped, update) = data.pop(second, 2);
    assert_eq!((popped.len(), update.base_index), (2, Some(0)));
}

#[test]
fn rejects_items_out_of_order_or_at_unknown_times() {
    let mut data = Fixture::default();
    let id = data.series();
    let result = data
        .layer
        .set(&mut data.points, id, &[bar(2000), bar(1000)]);
    assert_eq!(result, Err(DataError::NotAscending { position: 1 }));
    let result = data.layer.update(&mut data.points, id, bar(1000), true);
    assert_eq!(result, Err(DataError::NoSuchPoint { time: 1000.0 }));
}
