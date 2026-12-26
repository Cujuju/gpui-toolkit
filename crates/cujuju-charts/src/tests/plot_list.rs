// Ported from TradingView Lightweight Charts unit tests (Apache-2.0); changed: rewritten in Rust.
//! From `plot-list.spec.ts`.

use crate::plot_list::{MinMax, Mismatch, Plot, PlotList, Row, RowShape};

fn list(rows: &[(i32, [f64; 4])]) -> PlotList {
    let mut list = PlotList::new(RowShape::Ohlc);
    for &(index, value) in rows {
        list.push(Row {
            index,
            value,
            color: None,
        });
    }
    list
}

fn closes(rows: &[(i32, f64)]) -> PlotList {
    list(
        &rows
            .iter()
            .map(|&(index, close)| (index, [0.0, 0.0, 0.0, close]))
            .collect::<Vec<_>>(),
    )
}

fn found(min: f64, max: f64) -> Option<MinMax> {
    Some(MinMax { min, max })
}

#[test]
fn contains_only_the_values_that_were_added() {
    let rows = [
        (-3, [1.0, 2.0, 3.0, 4.0]),
        (0, [10.0, 20.0, 30.0, 40.0]),
        (3, [100.0, 200.0, 300.0, 500.0]),
    ];
    let list = list(&rows);
    assert_eq!(list.len(), 3);
    assert_eq!(list.indices(), [-3, 0, 3]);
    for (index, value) in rows {
        let position = list.search(index, Mismatch::None).expect("bar");
        assert_eq!(list.row(position).value, value);
    }
    assert_eq!(list.search(1, Mismatch::None), None);
}

#[test]
fn searches_by_index_and_strategy() {
    let list = list(&[(-5, [1.0; 4]), (0, [10.0; 4]), (5, [100.0; 4])]);
    let search = |index, mismatch| {
        list.search(index, mismatch)
            .map(|position| list.row(position).index)
    };
    assert_eq!(search(-10, Mismatch::NearestLeft), None);
    assert_eq!(search(-5, Mismatch::NearestLeft), Some(-5));
    assert_eq!(search(3, Mismatch::NearestLeft), Some(0));
    assert_eq!(search(1, Mismatch::NearestLeft), Some(0));
    assert_eq!(search(-6, Mismatch::None), None);
    assert_eq!(search(0, Mismatch::None), Some(0));
    assert_eq!(search(6, Mismatch::None), None);
    assert_eq!(search(-3, Mismatch::NearestRight), Some(0));
    assert_eq!(search(3, Mismatch::NearestRight), Some(5));
    assert_eq!(search(5, Mismatch::NearestRight), Some(5));
    assert_eq!(search(6, Mismatch::NearestRight), None);
}

#[test]
fn finds_the_lowest_and_highest_values() {
    let dense = closes(&[(0, 1.0), (1, 2.0), (2, 3.0), (3, 4.0), (4, 5.0)]);
    assert_eq!(dense.min_max(0, 4, &[Plot::Close]), found(1.0, 5.0));
    let sparse = closes(&[
        (0, 1.0),
        (2, 2.0),
        (4, 3.0),
        (6, 4.0),
        (20, 10.0),
        (100, 5.0),
    ]);
    assert_eq!(sparse.min_max(0, 100, &[Plot::Close]), found(1.0, 10.0));
}

#[test]
fn finds_values_when_data_has_gaps_and_the_search_starts_at_a_chunk() {
    let list = list(&[
        (29, [1.0; 4]),
        (31, [2.0; 4]),
        (55, [3.0; 4]),
        (65, [4.0; 4]),
    ]);
    assert_eq!(list.min_max(30, 200, &[Plot::High]), found(2.0, 4.0));
    assert_eq!(list.min_max(30, 60, &[Plot::High]), found(2.0, 3.0));
}

#[test]
fn finds_each_plot_and_repeats_from_the_cache() {
    let list = list(&[
        (0, [5.0, 7.0, 3.0, 6.0]),
        (1, [10.0, 12.0, 8.0, 11.0]),
        (2, [15.0, 17.0, 13.0, 16.0]),
        (3, [20.0, 22.0, 18.0, 21.0]),
        (4, [25.0, 27.0, 23.0, 26.0]),
    ]);
    let expected = [
        (Plot::Open, 5.0, 25.0),
        (Plot::High, 7.0, 27.0),
        (Plot::Low, 3.0, 23.0),
        (Plot::Close, 6.0, 26.0),
    ];
    for (plot, min, max) in expected.into_iter().chain(expected) {
        assert_eq!(list.min_max(0, 4, &[plot]), found(min, max));
    }
}

/// Not upstream: only the changed chunks are dropped here, so the cache can go stale.
#[test]
fn cached_chunks_follow_every_kind_of_edit() {
    let mut list = closes(
        &(0..100)
            .map(|index| (index, f64::from(index)))
            .collect::<Vec<_>>(),
    );
    let range = |list: &PlotList| list.min_max(0, 200, &[Plot::Close]);
    assert_eq!(range(&list), found(0.0, 99.0));
    list.replace(
        40,
        Row {
            index: 40,
            value: [500.0; 4],
            color: None,
        },
    );
    assert_eq!(range(&list), found(0.0, 500.0));
    list.remove(40);
    assert_eq!(range(&list), found(0.0, 99.0));
    list.shift_indices(50, 5);
    assert_eq!(list.min_max(50, 54, &[Plot::Close]), None);
    list.truncate(10);
    assert_eq!(range(&list), found(0.0, 9.0));
}
