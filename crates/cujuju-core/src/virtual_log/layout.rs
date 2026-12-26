use std::{collections::HashMap, ops::Range};

const MIN_ROW: f64 = 1.;
const MIN_SCALE: f64 = 0.5;
const MAX_SCALE: f64 = 4.;
const SCALE_DEADBAND: f64 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Auto,
    Center,
    /// Restore the value returned by bottom_of, including a partially visible row.
    Bottom(f64),
}

#[derive(Default)]
struct Row {
    key: String,
    estimate: f64,
    measured: Option<f64>,
    fresh: bool,
    start: f64,
}

impl Row {
    fn size(&self, scale: f64) -> f64 {
        self.measured.unwrap_or(self.estimate * scale)
    }
}

/// Coordinates exclude the movable bottom runway, so consuming it never reindexes the rows.
#[derive(Default)]
pub struct Layout {
    rows: Vec<Row>,
    indices: HashMap<String, usize>,
    scale: f64,
    pub(super) height: f64,
}

impl Layout {
    pub(super) fn replace(&mut self, rows: impl IntoIterator<Item = (String, f64)>) {
        let mut indices = HashMap::new();
        let mut next = Vec::new();
        for (key, estimate) in rows {
            assert!(
                indices.insert(key.clone(), next.len()).is_none(),
                "duplicate log key {key}"
            );
            let old = self.row(&key);
            next.push(Row {
                key,
                estimate: if estimate.is_finite() {
                    estimate.max(MIN_ROW)
                } else {
                    MIN_ROW
                },
                measured: old.and_then(|r| r.measured),
                fresh: old.is_some_and(|r| r.fresh),
                start: 0.,
            });
        }
        self.rows = next;
        self.indices = indices;
        if self.scale == 0. {
            self.scale = 1.;
        }
        self.rebuild();
    }

    fn rebuild(&mut self) {
        self.height = 0.;
        for row in self.rows.iter_mut().rev() {
            row.start = self.height;
            self.height += row.size(self.scale);
        }
    }

    pub fn keys(&self) -> impl ExactSizeIterator<Item = &str> {
        self.rows.iter().map(|r| r.key.as_str())
    }

    pub fn index(&self, key: &str) -> Option<usize> {
        self.indices.get(key).copied()
    }
    pub fn key(&self, index: usize) -> Option<&str> {
        self.rows.get(index).map(|r| r.key.as_str())
    }
    fn row(&self, key: &str) -> Option<&Row> {
        Some(&self.rows[self.index(key)?])
    }
    pub fn size(&self, key: &str) -> Option<f64> {
        Some(self.row(key)?.size(self.scale))
    }
    pub fn measured(&self, key: &str) -> bool {
        self.row(key).is_some_and(|r| r.fresh)
    }
    pub(super) fn start(&self, key: &str) -> Option<f64> {
        Some(self.row(key)?.start)
    }

    pub(super) fn invalidate(&mut self) {
        for row in &mut self.rows {
            row.fresh = false;
        }
    }

    pub(super) fn measure<'a>(
        &mut self,
        heights: impl IntoIterator<Item = (&'a str, f64)>,
    ) -> bool {
        let mut changed = false;
        for (key, height) in heights {
            if let Some(i) = self.index(key)
                && height.is_finite()
                && height > 0.
            {
                let row = &mut self.rows[i];
                changed |= row.size(self.scale) != height;
                row.measured = Some(height);
                row.fresh = true;
            }
        }
        if changed {
            self.rebuild();
        }
        changed
    }

    pub(super) fn calibrate(&mut self) {
        let (mut got, mut guessed) = (0., 0.);
        for row in self.rows.iter().filter(|r| r.fresh) {
            got += row.size(self.scale);
            guessed += row.estimate;
        }
        if guessed > 0. {
            let scale = (got / guessed).clamp(MIN_SCALE, MAX_SCALE);
            if (self.scale - scale).abs() > SCALE_DEADBAND {
                self.scale = scale;
                self.rebuild();
            }
        }
    }

    pub(super) fn at(&self, y: f64) -> Option<usize> {
        let last = self.rows.len().checked_sub(1)?;
        Some(self.rows.partition_point(|r| r.start > y).min(last))
    }

    pub(super) fn range(&self, lo: f64, hi: f64, extra: usize) -> Range<usize> {
        let Some(first) = self.at(hi) else {
            return 0..0;
        };
        first.saturating_sub(extra)
            ..(self.at(lo).unwrap() + 1)
                .saturating_add(extra)
                .min(self.rows.len())
    }

    pub(super) fn capture(&self, edge: f64, offset: f64) -> Vec<(String, f64)> {
        let Some(i) = self.at(edge) else {
            return vec![];
        };
        [Some(i), Some(i + 1), i.checked_sub(1)]
            .into_iter()
            .flatten()
            .filter_map(|i| self.rows.get(i))
            .map(|r| (r.key.clone(), r.start - offset))
            .collect()
    }

    pub(super) fn align(
        &self,
        key: &str,
        align: Align,
        offset: f64,
        height: f64,
        padding: f64,
    ) -> Option<f64> {
        let row = self.row(key)?;
        let bottom = row.start + padding;
        let top = bottom + row.size(self.scale);
        Some(match align {
            Align::Center => (top + bottom - height) / 2.,
            Align::Bottom(px) => bottom - px,
            Align::Auto if top - row.start > height || top > offset + height => top - height,
            Align::Auto => offset.min(row.start),
        })
    }
}
