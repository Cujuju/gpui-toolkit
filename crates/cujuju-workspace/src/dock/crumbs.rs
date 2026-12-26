//! Which crumbs of a long path stay visible.

use std::ops::Range;

/// The root is the one crumb whose meaning does not depend on the others.
const HEAD_COUNT: usize = 1;
/// The current location and where it came from.
const TAIL_COUNT: usize = 2;
/// Hiding one crumb behind an ellipsis saves no room.
const MIN_ELIDED: usize = 2;
/// The shortest path that hides its middle.
pub const CRUMB_ELISION_THRESHOLD: usize = HEAD_COUNT + TAIL_COUNT + MIN_ELIDED;

/// Positions in the full path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CrumbRun {
    Crumb(usize),
    Hidden(Range<usize>),
}

pub fn elide_crumbs(len: usize) -> Vec<CrumbRun> {
    if len < CRUMB_ELISION_THRESHOLD {
        return (0..len).map(CrumbRun::Crumb).collect();
    }
    let hidden = HEAD_COUNT..len - TAIL_COUNT;
    let tail = hidden.end..len;
    (0..HEAD_COUNT)
        .map(CrumbRun::Crumb)
        .chain([CrumbRun::Hidden(hidden)])
        .chain(tail.map(CrumbRun::Crumb))
        .collect()
}
