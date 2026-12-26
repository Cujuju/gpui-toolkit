// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten in Rust. See ../UPSTREAM.md.
//! Chooses which time points get a label, most important first.

use std::collections::BTreeMap;

use crate::calendar::TickWeight;
use crate::plot_list::TimeIndex;

#[derive(Debug, Default)]
pub(crate) struct TickMarks {
    by_weight: BTreeMap<TickWeight, Vec<TimeIndex>>,
    cached: Option<(i64, Vec<TimeIndex>)>,
}

impl TickMarks {
    /// Re-reads every weight from `changed_from` on.
    pub fn set_points(&mut self, weights: &[TickWeight], changed_from: usize) {
        self.cached = None;
        self.by_weight.retain(|_, marks| {
            marks.truncate(marks.partition_point(|&index| (index as usize) < changed_from));
            !marks.is_empty()
        });
        for (index, &weight) in weights.iter().enumerate().skip(changed_from) {
            self.by_weight
                .entry(weight)
                .or_default()
                .push(index as TimeIndex);
        }
    }

    /// Marks at least `max_width` pixels apart, in time order.
    pub fn build(&mut self, spacing: f64, max_width: f64) -> &[TimeIndex] {
        let gap = (max_width / spacing).ceil() as i64;
        if self
            .cached
            .as_ref()
            .is_none_or(|(cached_gap, _)| *cached_gap != gap)
        {
            self.cached = Some((gap, self.select(gap)));
        }
        self.cached.as_ref().map_or(&[], |(_, marks)| marks)
    }

    fn select(&self, gap: i64) -> Vec<TimeIndex> {
        let mut marks: Vec<TimeIndex> = Vec::new();
        for candidates in self.by_weight.values().rev() {
            let previous = std::mem::take(&mut marks);
            let mut kept = previous.iter().copied().peekable();
            let mut left: Option<TimeIndex> = None;
            for &candidate in candidates {
                while let Some(earlier) = kept.next_if(|&index| index < candidate) {
                    marks.push(earlier);
                    left = Some(earlier);
                }
                let far_enough = |a: TimeIndex, b: TimeIndex| i64::from(b) - i64::from(a) >= gap;
                if left.is_none_or(|left| far_enough(left, candidate))
                    && kept
                        .peek()
                        .is_none_or(|&right| far_enough(candidate, right))
                {
                    marks.push(candidate);
                    left = Some(candidate);
                }
            }
            marks.extend(kept);
        }
        marks
    }
}
