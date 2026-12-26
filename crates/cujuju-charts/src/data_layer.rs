// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten in Rust. See ../UPSTREAM.md.
//! Merges the bars of every series onto one shared list of time points.
//!
//! Upstream keeps an object per time point and per bar. Here times are stored once, and a
//! series stores only the index and prices of its bars.

use std::fmt;

use crate::calendar::{TickWeight, Time, fill_weights};
use crate::plot_list::{Color, Mismatch, PlotList, Row, RowShape, TimeIndex};

/// Identifies a series within one chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SeriesId(pub usize);

/// One input item. Without a value it is whitespace: a blank slot on the time scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item {
    pub time: Time,
    /// Open, high, low and close. A single-value series uses the close.
    pub value: Option<[f64; 4]>,
    pub color: Option<Color>,
}

impl Item {
    pub fn bar(time: Time, open: f64, high: f64, low: f64, close: f64) -> Self {
        Self {
            time,
            value: Some([open, high, low, close]),
            color: None,
        }
    }

    pub fn value(time: Time, value: f64) -> Self {
        Self::bar(time, value, value, value, value)
    }

    pub fn whitespace(time: Time) -> Self {
        Self {
            time,
            value: None,
            color: None,
        }
    }

    pub fn with_color(self, color: Color) -> Self {
        Self {
            color: Some(color),
            ..self
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DataError {
    /// Items must be in strictly ascending time order, with finite times.
    NotAscending { position: usize },
    /// Live updates cannot go before the series' last time.
    OlderThanLast { last: Time, new: Time },
    /// Historical updates only replace existing time points.
    NoSuchPoint { time: Time },
}

impl fmt::Display for DataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAscending { position } => {
                write!(
                    f,
                    "Data must be in ascending time order, position={position}"
                )
            }
            Self::OlderThanLast { last, new } => {
                write!(
                    f,
                    "Cannot update oldest data, last time={last}, new time={new}"
                )
            }
            Self::NoSuchPoint { time } => {
                write!(f, "Cannot update non-existing data point, time={time}")
            }
        }
    }
}

impl std::error::Error for DataError {}

/// The shared time axis: 9 bytes per point.
#[derive(Clone, Debug, Default)]
pub struct TimePoints {
    pub times: Vec<Time>,
    pub weights: Vec<TickWeight>,
}

impl TimePoints {
    pub fn len(&self) -> usize {
        self.times.len()
    }

    pub fn is_empty(&self) -> bool {
        self.times.is_empty()
    }

    /// Bytes held by the time columns.
    pub fn heap_bytes(&self) -> usize {
        self.times.capacity() * size_of::<Time>() + self.weights.capacity()
    }
}

/// What a data change did to the time axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DataUpdate {
    /// First time point that is new or moved, if any did.
    pub changed_from: Option<usize>,
    /// Index of the newest bar of any series, or none without data.
    pub base_index: Option<TimeIndex>,
    /// First time before the change. Live inserts report the current one, as upstream does.
    pub old_first_time: Option<Time>,
}

#[derive(Debug)]
struct SeriesData {
    bars: PlotList,
    whitespace: Vec<TimeIndex>,
    last_time: Option<Time>,
    /// Whether the series was given any item, whitespace included.
    present: bool,
}

impl SeriesData {
    fn owns(&self, index: TimeIndex) -> bool {
        self.whitespace.binary_search(&index).is_ok()
            || self.bars.search(index, Mismatch::None).is_some()
    }

    fn shift(&mut self, from: TimeIndex, shift: TimeIndex) {
        self.bars.shift_indices(from, shift);
        let start = self.whitespace.partition_point(|&i| i < from);
        for index in &mut self.whitespace[start..] {
            *index += shift;
        }
    }

    fn set_whitespace(&mut self, index: TimeIndex, blank: bool) {
        match (self.whitespace.binary_search(&index), blank) {
            (Err(position), true) => self.whitespace.insert(position, index),
            (Ok(position), false) => {
                self.whitespace.remove(position);
            }
            _ => {}
        }
    }
}

#[derive(Debug, Default)]
pub struct DataLayer {
    series: Vec<SeriesData>,
}

impl DataLayer {
    pub fn add_series(&mut self, shape: RowShape) -> SeriesId {
        self.series.push(SeriesData {
            bars: PlotList::new(shape),
            whitespace: Vec::new(),
            last_time: None,
            present: false,
        });
        SeriesId(self.series.len() - 1)
    }

    pub fn bars(&self, id: SeriesId) -> &PlotList {
        &self.series[id.0].bars
    }

    /// Replaces every item of a series.
    pub fn set(
        &mut self,
        points: &mut TimePoints,
        id: SeriesId,
        items: &[Item],
    ) -> Result<DataUpdate, DataError> {
        check_ascending(items)?;
        let old_first_time = points.times.first().copied();
        let (times, moved) = self.merged_times(&points.times, id, items);
        for (position, series) in self.series.iter_mut().enumerate() {
            if position != id.0 {
                series.bars.remap_indices(|index| moved[index as usize]);
                for index in &mut series.whitespace {
                    *index = moved[*index as usize];
                }
            }
        }

        let series = &mut self.series[id.0];
        series.bars.clear();
        series.whitespace.clear();
        series.last_time = items.last().map(|item| item.time);
        series.present = !items.is_empty();
        let mut index = 0;
        for item in items {
            while times[index] < item.time {
                index += 1;
            }
            match row(item, index as TimeIndex) {
                Some(row) => series.bars.push(row),
                None => series.whitespace.push(index as TimeIndex),
            }
        }
        series.bars.shrink_to_fit();

        let changed_from = first_difference(&points.times, &times);
        if let Some(from) = changed_from {
            points.weights.truncate(from);
            points.weights.resize(times.len(), TickWeight::default());
            fill_weights(&times, &mut points.weights, from);
            points.times = times;
        }
        Ok(DataUpdate {
            changed_from,
            base_index: self.base_index(),
            old_first_time,
        })
    }

    /// Adds or replaces one item. `historical` allows changing an existing older point.
    pub fn update(
        &mut self,
        points: &mut TimePoints,
        id: SeriesId,
        item: Item,
        historical: bool,
    ) -> Result<DataUpdate, DataError> {
        check_ascending(&[item])?;
        let position = points.times.partition_point(|&time| time < item.time);
        let exists = points.times.get(position) == Some(&item.time);
        if historical && !exists {
            return Err(DataError::NoSuchPoint { time: item.time });
        }
        if let Some(last) = self.series[id.0].last_time
            && !historical
            && item.time < last
        {
            return Err(DataError::OlderThanLast {
                last,
                new: item.time,
            });
        }

        let index = position as TimeIndex;
        if !exists {
            for series in &mut self.series {
                series.shift(index, 1);
            }
            points.times.insert(position, item.time);
            points.weights.insert(position, TickWeight::default());
            fill_weights(&points.times, &mut points.weights, position);
        }

        let series = &mut self.series[id.0];
        series.present = true;
        series.last_time = Some(
            series
                .last_time
                .map_or(item.time, |last| last.max(item.time)),
        );
        series.set_whitespace(index, item.value.is_none());
        let at = series.bars.lower_bound(index);
        let has_bar = series.bars.indices().get(at) == Some(&index);
        match (row(&item, index), has_bar) {
            (Some(row), true) => series.bars.replace(at, row),
            (Some(row), false) => series.bars.insert(at, row),
            (None, true) => series.bars.remove(at),
            (None, false) => {}
        }
        Ok(DataUpdate {
            changed_from: (!exists).then_some(position),
            base_index: self.base_index(),
            old_first_time: points.times.first().copied(),
        })
    }

    /// Removes up to `count` of the newest bars, returned newest first.
    ///
    /// Upstream reports only the last point as changed, which leaves stale tick marks when a
    /// point in the middle disappears. This reports the first point that moved.
    pub fn pop(
        &mut self,
        points: &mut TimePoints,
        id: SeriesId,
        count: usize,
    ) -> (Vec<(Time, Row)>, DataUpdate) {
        let mut popped = Vec::new();
        let mut changed_from = None;
        if self.series[id.0].present && count > 0 {
            changed_from = points.len().checked_sub(1);
            for _ in 0..count.min(self.series[id.0].bars.len()) {
                let bars = &mut self.series[id.0].bars;
                let row = bars.row(bars.len() - 1);
                bars.truncate(bars.len() - 1);
                popped.push((points.times[row.index as usize], row));
                if !self.series.iter().any(|series| series.owns(row.index)) {
                    points.times.remove(row.index as usize);
                    points.weights.remove(row.index as usize);
                    for series in &mut self.series {
                        series.shift(row.index, -1);
                    }
                    changed_from = changed_from.min(Some(row.index as usize));
                }
            }
            changed_from = changed_from.filter(|_| !points.is_empty());
            let series = &mut self.series[id.0];
            series.last_time = series
                .bars
                .last_index()
                .map(|index| points.times[index as usize]);
        }
        let old_first_time = points.times.first().copied();
        (
            popped,
            DataUpdate {
                changed_from,
                base_index: self.base_index(),
                old_first_time,
            },
        )
    }

    /// Bytes held by every series' bars.
    pub fn heap_bytes(&self) -> usize {
        self.series
            .iter()
            .map(|series| series.bars.heap_bytes())
            .sum()
    }

    fn base_index(&self) -> Option<TimeIndex> {
        self.series
            .iter()
            .filter(|series| series.present)
            .map(|series| series.bars.last_index().unwrap_or(0).max(0))
            .max()
    }

    /// The new axis, and where each old point went. Points that disappear map to anything.
    fn merged_times(
        &self,
        old: &[Time],
        id: SeriesId,
        items: &[Item],
    ) -> (Vec<Time>, Vec<TimeIndex>) {
        let mut kept = vec![false; old.len()];
        for (position, series) in self.series.iter().enumerate() {
            if position != id.0 {
                for &index in series.bars.indices().iter().chain(&series.whitespace) {
                    kept[index as usize] = true;
                }
            }
        }
        let mut times = Vec::with_capacity(old.len().max(items.len()));
        let mut moved = vec![0; old.len()];
        let mut new_items = items.iter().map(|item| item.time).peekable();
        for (position, &time) in old
            .iter()
            .enumerate()
            .filter(|&(position, _)| kept[position])
        {
            while let Some(earlier) = new_items.next_if(|&new| new < time) {
                times.push(earlier);
            }
            new_items.next_if(|&new| new == time);
            moved[position] = times.len() as TimeIndex;
            times.push(time);
        }
        times.extend(new_items);
        (times, moved)
    }
}

fn row(item: &Item, index: TimeIndex) -> Option<Row> {
    item.value.map(|value| Row {
        index,
        value,
        color: item.color,
    })
}

fn check_ascending(items: &[Item]) -> Result<(), DataError> {
    let mut previous = f64::NEG_INFINITY;
    for (position, item) in items.iter().enumerate() {
        if !item.time.is_finite() || item.time <= previous {
            return Err(DataError::NotAscending { position });
        }
        previous = item.time;
    }
    Ok(())
}

fn first_difference(old: &[Time], new: &[Time]) -> Option<usize> {
    let shared = old.len().min(new.len());
    let differs = old.iter().zip(new).position(|(a, b)| a != b);
    differs.or((old.len() != new.len()).then_some(shared))
}
