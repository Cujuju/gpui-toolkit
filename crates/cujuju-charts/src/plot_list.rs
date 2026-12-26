// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten in Rust. See ../UPSTREAM.md.
//! Compact column storage for one series, with cached minimum and maximum per chunk.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;

/// Position of a bar on the shared time scale.
pub type TimeIndex = i32;

/// Bars per cached minimum/maximum chunk.
const CHUNK_SIZE: TimeIndex = 30;

/// Packed `0xRRGGBBAA` colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub u32);

/// One price column of a bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Plot {
    Open,
    High,
    Low,
    Close,
}

/// How many numbers each bar of a series stores.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowShape {
    /// One value, read back as every plot.
    Single,
    Ohlc,
}

impl RowShape {
    fn stride(self) -> usize {
        match self {
            Self::Single => 1,
            Self::Ohlc => 4,
        }
    }
}

/// What to return when the requested index has no bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mismatch {
    NearestLeft,
    None,
    NearestRight,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinMax {
    pub min: f64,
    pub max: f64,
}

/// One bar as upstream sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub index: TimeIndex,
    pub value: [f64; 4],
    pub color: Option<Color>,
}

/// Bars of one series: 12 bytes for a single value, 36 for OHLC, plus 8 when coloured.
#[derive(Clone, Debug)]
pub struct PlotList {
    shape: RowShape,
    indices: Vec<TimeIndex>,
    values: Vec<f64>,
    /// Empty until a bar has its own colour.
    colors: Vec<Option<Color>>,
    chunks: RefCell<HashMap<(Plot, TimeIndex), Option<MinMax>>>,
}

impl PlotList {
    pub fn new(shape: RowShape) -> Self {
        Self {
            shape,
            indices: Vec::new(),
            values: Vec::new(),
            colors: Vec::new(),
            chunks: RefCell::default(),
        }
    }

    pub fn len(&self) -> usize {
        self.indices.len()
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    pub fn indices(&self) -> &[TimeIndex] {
        &self.indices
    }

    pub fn first_index(&self) -> Option<TimeIndex> {
        self.indices.first().copied()
    }

    pub fn last_index(&self) -> Option<TimeIndex> {
        self.indices.last().copied()
    }

    pub fn value(&self, position: usize, plot: Plot) -> f64 {
        match self.shape {
            RowShape::Single => self.values[position],
            RowShape::Ohlc => self.values[position * self.shape.stride() + plot as usize],
        }
    }

    pub fn color(&self, position: usize) -> Option<Color> {
        self.colors.get(position).copied().flatten()
    }

    pub fn row(&self, position: usize) -> Row {
        let plot = |plot| self.value(position, plot);
        Row {
            index: self.indices[position],
            value: [
                plot(Plot::Open),
                plot(Plot::High),
                plot(Plot::Low),
                plot(Plot::Close),
            ],
            color: self.color(position),
        }
    }

    /// Position of the bar at `index`, or of the nearest one that `mismatch` allows.
    pub fn search(&self, index: TimeIndex, mismatch: Mismatch) -> Option<usize> {
        let start = self.lower_bound(index);
        if self.indices.get(start) == Some(&index) {
            return Some(start);
        }
        match mismatch {
            Mismatch::None => None,
            Mismatch::NearestLeft => start.checked_sub(1),
            Mismatch::NearestRight => (start < self.len()).then_some(start),
        }
    }

    /// First position at or after `index`.
    pub fn lower_bound(&self, index: TimeIndex) -> usize {
        self.indices.partition_point(|&i| i < index)
    }

    /// First position after `index`.
    pub fn upper_bound(&self, index: TimeIndex) -> usize {
        self.indices.partition_point(|&i| i <= index)
    }

    /// Positions of the bars between two indices, both included.
    pub fn positions(&self, from: TimeIndex, to: TimeIndex) -> Range<usize> {
        self.lower_bound(from)..self.upper_bound(to)
    }

    /// The same with one more bar on each side, for lines that leave the view.
    pub fn positions_with_neighbors(&self, from: TimeIndex, to: TimeIndex) -> Range<usize> {
        let Range { start, end } = self.positions(from, to);
        let start = if start < self.len() {
            start.saturating_sub(1)
        } else {
            start
        };
        let end = if end > 0 {
            (end + 1).min(self.len())
        } else {
            end
        };
        start..end
    }

    /// Lowest and highest value of `plots` between two time-scale indices, both included.
    pub fn min_max(&self, start: TimeIndex, end: TimeIndex, plots: &[Plot]) -> Option<MinMax> {
        plots.iter().fold(None, |found, &plot| {
            merge(found, self.plot_min_max(start, end, plot))
        })
    }

    fn plot_min_max(&self, start: TimeIndex, end: TimeIndex, plot: Plot) -> Option<MinMax> {
        let start = start.max(self.first_index()?);
        let end = end.min(self.last_index()?);
        let cached_low = start.div_euclid(CHUNK_SIZE) * CHUNK_SIZE
            + if start.rem_euclid(CHUNK_SIZE) == 0 {
                0
            } else {
                CHUNK_SIZE
            };
        let cached_high = cached_low.max(end.div_euclid(CHUNK_SIZE) * CHUNK_SIZE);

        let head = self.scan(
            self.lower_bound(start),
            self.upper_bound(end.min(cached_low)),
            plot,
        );
        let mut found = head;
        let mut chunk = cached_low;
        while chunk < cached_high {
            found = merge(
                found,
                self.chunk_min_max(chunk.div_euclid(CHUNK_SIZE), plot),
            );
            chunk += CHUNK_SIZE;
        }
        merge(
            found,
            self.scan(self.lower_bound(cached_high), self.upper_bound(end), plot),
        )
    }

    fn chunk_min_max(&self, chunk: TimeIndex, plot: Plot) -> Option<MinMax> {
        *self
            .chunks
            .borrow_mut()
            .entry((plot, chunk))
            .or_insert_with(|| {
                let first = chunk * CHUNK_SIZE;
                self.scan(
                    self.lower_bound(first),
                    self.lower_bound(first + CHUNK_SIZE),
                    plot,
                )
            })
    }

    fn scan(&self, from: usize, to: usize, plot: Plot) -> Option<MinMax> {
        (from..to)
            .map(|position| self.value(position, plot))
            .filter(|value| !value.is_nan())
            .fold(None, |found, value| {
                merge(
                    found,
                    Some(MinMax {
                        min: value,
                        max: value,
                    }),
                )
            })
    }

    pub fn clear(&mut self) {
        self.truncate(0);
    }

    pub fn push(&mut self, row: Row) {
        self.insert(self.len(), row);
    }

    pub fn insert(&mut self, position: usize, row: Row) {
        self.forget_chunks_from(row.index);
        self.indices.insert(position, row.index);
        let at = position * self.shape.stride();
        let (stored, stride) = self.stored(&row);
        self.values.splice(at..at, stored[..stride].iter().copied());
        if !self.colors.is_empty() || row.color.is_some() {
            self.colors.resize(self.indices.len() - 1, None);
            self.colors.insert(position, row.color);
        }
    }

    pub fn replace(&mut self, position: usize, row: Row) {
        self.forget_chunks_from(row.index);
        self.indices[position] = row.index;
        let at = position * self.shape.stride();
        let (stored, stride) = self.stored(&row);
        self.values[at..at + stride].copy_from_slice(&stored[..stride]);
        if !self.colors.is_empty() || row.color.is_some() {
            self.colors.resize(self.indices.len(), None);
            self.colors[position] = row.color;
        }
    }

    pub fn remove(&mut self, position: usize) {
        self.forget_chunks_from(self.indices[position]);
        self.indices.remove(position);
        let stride = self.shape.stride();
        self.values
            .drain(position * stride..(position + 1) * stride);
        if !self.colors.is_empty() {
            self.colors.remove(position);
        }
    }

    pub fn truncate(&mut self, len: usize) {
        if let Some(&index) = self.indices.get(len) {
            self.forget_chunks_from(index);
        }
        self.indices.truncate(len);
        self.values.truncate(len * self.shape.stride());
        self.colors.truncate(len);
    }

    /// Moves every bar at or after `from` by `shift` places on the time scale.
    pub(crate) fn shift_indices(&mut self, from: TimeIndex, shift: TimeIndex) {
        let start = self.lower_bound(from);
        self.forget_chunks_from(from.min(from + shift));
        for index in &mut self.indices[start..] {
            *index += shift;
        }
    }

    /// Rewrites every index after the time scale was rebuilt; the order is unchanged.
    pub(crate) fn remap_indices(&mut self, remap: impl Fn(TimeIndex) -> TimeIndex) {
        self.chunks.get_mut().clear();
        for index in &mut self.indices {
            *index = remap(*index);
        }
    }

    /// Releases spare capacity after a bulk load.
    pub(crate) fn shrink_to_fit(&mut self) {
        self.indices.shrink_to_fit();
        self.values.shrink_to_fit();
        self.colors.shrink_to_fit();
    }

    /// Bytes held by the bar columns.
    pub fn heap_bytes(&self) -> usize {
        self.indices.capacity() * size_of::<TimeIndex>()
            + self.values.capacity() * size_of::<f64>()
            + self.colors.capacity() * size_of::<Option<Color>>()
    }

    /// The numbers to store and how many of them are used.
    fn stored(&self, row: &Row) -> ([f64; 4], usize) {
        let stored = match self.shape {
            RowShape::Single => [row.value[Plot::Close as usize]; 4],
            RowShape::Ohlc => row.value,
        };
        (stored, self.shape.stride())
    }

    fn forget_chunks_from(&mut self, index: TimeIndex) {
        let first = index.div_euclid(CHUNK_SIZE);
        self.chunks.get_mut().retain(|&(_, chunk), _| chunk < first);
    }
}

fn merge(first: Option<MinMax>, second: Option<MinMax>) -> Option<MinMax> {
    match (first, second) {
        (Some(a), Some(b)) => Some(MinMax {
            min: a.min.min(b.min),
            max: a.max.max(b.max),
        }),
        (found, None) | (None, found) => found,
    }
}
