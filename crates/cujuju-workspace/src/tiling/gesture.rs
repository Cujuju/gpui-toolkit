//! Pointer math shared by divider, dock and tab drags.

use std::time::Duration;

/// Travel before a press on a tile grip or tab becomes a drag.
pub const DOCK_THRESHOLD_PX: f64 = 6.0;
/// Horizontal travel before an edge-overlap tab reorder starts.
pub const TAB_REORDER_THRESHOLD_PX: f64 = 5.0;
/// A longer frame gap scrolls as if it were this long, so the page never leaps.
pub const AUTO_SCROLL_MAX_FRAME: Duration = Duration::from_millis(50);

/// Auto-scroll starts this close to the scroller's top or bottom edge.
const AUTO_SCROLL_EDGE_PX: f64 = 48.0;
/// Top speed, reached at the edge and beyond it.
const AUTO_SCROLL_MAX_PX_PER_S: f64 = 600.0;
/// Extra travel a press inside the band needs, so a click never scrolls.
const AUTO_SCROLL_DEAD_PX: f64 = 8.0;

/// Neighbor overlap that displaces it, as a share of the narrower tab.
const FORWARD_OVERLAP: f64 = 0.4;
/// Overlap below which a displaced neighbor returns; higher than forward to prevent flicker.
const RETURN_OVERLAP: f64 = 0.7;
/// Part of the dragged tab's width a displaced neighbor has already moved.
const DISPLACED_SHIFT: f64 = 0.5;

/// Pixels per second for a pointer at `y` pressed at `origin`: negative near the top.
/// Speed ramps with the square of the depth into the edge band.
pub fn scroll_speed(y: f64, origin: f64, top: f64, bottom: f64) -> f64 {
    let ramp =
        |depth: f64| (depth / AUTO_SCROLL_EDGE_PX).min(1.0).powi(2) * AUTO_SCROLL_MAX_PX_PER_S;
    let down = (bottom - AUTO_SCROLL_EDGE_PX).max(origin + AUTO_SCROLL_DEAD_PX);
    let up = (top + AUTO_SCROLL_EDGE_PX).min(origin - AUTO_SCROLL_DEAD_PX);
    if y > down {
        ramp(y - down)
    } else if y < up {
        -ramp(up - y)
    } else {
        0.0
    }
}

/// One tab's horizontal extent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabSpan {
    pub left: f64,
    pub width: f64,
}

impl TabSpan {
    fn right(self) -> f64 {
        self.left + self.width
    }
}

/// Index for a dragged tab: after every other tab whose center is left of the pointer.
pub fn midpoint_target(others: &[TabSpan], pointer_x: f64) -> usize {
    others
        .iter()
        .filter(|tab| tab.left + tab.width / 2.0 < pointer_x)
        .count()
}

/// Index for a tab dragged `delta` from its press, decided by overlap with its neighbors.
/// `spans` are the positions at the press; `previous` is the index shown now.
pub fn edge_overlap_target(spans: &[TabSpan], source: usize, delta: f64, previous: usize) -> usize {
    let dragged = spans[source];
    let passed = |index: usize, neighbor: TabSpan| {
        let after = index > source;
        let displaced = if after {
            index <= previous
        } else {
            index >= previous
        };
        let shift = if displaced {
            dragged.width * DISPLACED_SHIFT
        } else {
            0.0
        };
        let overlap = if after {
            dragged.right() + delta - neighbor.left + shift
        } else {
            neighbor.right() - (dragged.left + delta) + shift
        };
        let share = if displaced {
            RETURN_OVERLAP
        } else {
            FORWARD_OVERLAP
        };
        overlap > dragged.width.min(neighbor.width) * share
    };
    let count = |range: std::ops::Range<usize>| range.filter(|&i| passed(i, spans[i])).count();
    source + count(source + 1..spans.len()) - count(0..source)
}
