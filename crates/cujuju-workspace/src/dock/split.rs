//! Moving the boundary between two neighboring panels.

use std::collections::BTreeMap;

use super::spec::{DockMode, RailSide};
use super::state::DockState;

/// The floor for a panel that declares none. Wide enough to grab again.
pub const DEFAULT_MIN_SIZE_PX: f64 = 60.0;
/// The narrowest a column gets when columns share a full dock, unless its panel declares less.
pub const FILL_COLUMN_MIN_PX: f64 = 150.0;
/// How far past a panel's minimum the pointer goes before release closes the panel.
pub const COLLAPSE_OVERDRAG_PX: f64 = 40.0;
pub const SPLIT_STEP_PX: f64 = 8.0;
pub const SPLIT_COARSE_STEP_PX: f64 = SPLIT_STEP_PX * 10.0;

/// The panel before a boundary: its size and how far it can go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplitBounds {
    pub value: f64,
    pub min: f64,
    pub max: f64,
}

/// A keyboard move of a boundary. Positive steps go right or down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitNudge {
    Fine(i32),
    Coarse(i32),
    /// The panel before the boundary goes to its minimum.
    Smallest,
    Largest,
}

/// One side of the boundary.
#[derive(Clone, Debug, PartialEq)]
struct SplitSide {
    id: String,
    start: f64,
    min: f64,
    can_collapse: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct SplitPair {
    first: SplitSide,
    second: SplitSide,
    /// Every open panel's measured size. Left automatic, they would shift to absorb the move.
    seeded: BTreeMap<String, f64>,
}

impl SplitPair {
    /// Limits a move so neither side goes under its minimum.
    fn clamp(&self, raw: f64) -> f64 {
        raw.min(self.second.start - self.second.min)
            .max(self.first.min - self.first.start)
    }

    fn sizes(&self, delta: f64) -> BTreeMap<String, f64> {
        let mut sizes = self.seeded.clone();
        sizes.insert(self.first.id.clone(), self.first.start + delta);
        sizes.insert(self.second.id.clone(), self.second.start - delta);
        sizes
    }

    fn collapse_candidate(&self, raw: f64) -> Option<&str> {
        [(&self.first, raw), (&self.second, -raw)]
            .into_iter()
            .find(|(side, delta)| {
                side.can_collapse && side.start + delta < side.min - COLLAPSE_OVERDRAG_PX
            })
            .map(|(side, _)| side.id.as_str())
    }
}

/// A drag in progress. The saved sizes stay untouched until it commits.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SplitDraft {
    pair: SplitPair,
    /// Movement before clamping, which tells an overdrag from a drag held at the minimum.
    raw: f64,
    pub(super) sizes: BTreeMap<String, f64>,
}

impl DockState {
    /// A boundary the user can move sits after `id`.
    pub fn has_splitter(&self, id: &str) -> bool {
        self.options.resizable
            && !self.partition().is_rail_boundary(id)
            && self.neighbor(id).is_some()
    }

    fn split_pair(&self, id: &str, measured: &BTreeMap<String, f64>) -> Option<SplitPair> {
        if !self.has_splitter(id) {
            return None;
        }
        let next = self.neighbor(id)?;
        let mut seeded = self.sizes().clone();
        for open in self.partition().sequence() {
            if let Some(size) = measured.get(open) {
                seeded.insert(open.to_owned(), *size);
            }
        }
        let side = |id: &str| {
            Some(SplitSide {
                id: id.to_owned(),
                start: *seeded.get(id)?,
                min: self.min_size(id),
                can_collapse: !self.is_leaf(id),
            })
        };
        Some(SplitPair {
            first: side(id)?,
            second: side(&next)?,
            seeded: seeded.clone(),
        })
    }

    /// The smallest an open panel gets. Splitters stop here, and filled columns render no narrower.
    pub fn min_size(&self, id: &str) -> f64 {
        let fills = self.options.horizontal() && self.options.mode == DockMode::Fill;
        let default = if fills {
            FILL_COLUMN_MIN_PX
        } else {
            DEFAULT_MIN_SIZE_PX
        };
        self.spec(id)
            .and_then(|spec| spec.min_size)
            .unwrap_or(default)
    }

    /// Columns grow leftward from a rail on the right.
    fn split_direction(&self) -> f64 {
        if self.options.horizontal() && self.options.rail_side == RailSide::Right {
            -1.0
        } else {
            1.0
        }
    }

    /// Starts moving the boundary after `id`. False when there is none, or a drag is running.
    pub fn begin_split(&mut self, id: &str, measured: &BTreeMap<String, f64>) -> bool {
        if self.draft.is_some() {
            return false;
        }
        let Some(pair) = self.split_pair(id, measured) else {
            return false;
        };
        self.draft = Some(SplitDraft {
            sizes: pair.sizes(0.0),
            pair,
            raw: 0.0,
        });
        true
    }

    /// Follows the pointer. `travel_px` is measured from the press.
    pub fn drag_split(&mut self, travel_px: f64) {
        let raw = travel_px * self.split_direction();
        if let Some(draft) = &mut self.draft {
            draft.raw = raw;
            draft.sizes = draft.pair.sizes(draft.pair.clamp(raw));
        }
    }

    /// Ends the drag. Without `commit`, sizes return to what they were.
    pub fn end_split(&mut self, commit: bool) {
        let candidate = self.collapse_candidate().map(str::to_owned);
        let Some(draft) = self.draft.take() else {
            return;
        };
        let pair = &draft.pair;
        // A pair that changed under the pointer has no boundary left to commit.
        if !commit || self.neighbor(&pair.first.id).as_deref() != Some(&pair.second.id) {
            return;
        }
        let mut sizes = draft.sizes;
        if let Some(id) = candidate {
            self.set_open(&id, false);
            // It reopens at its automatic size, not the sliver it was squeezed to.
            sizes.remove(&id);
        }
        self.commit_sizes(sizes);
    }

    pub fn is_splitting(&self) -> bool {
        self.draft.is_some()
    }

    /// The panel that closes if the pointer is released now.
    pub fn collapse_candidate(&self) -> Option<&str> {
        let draft = self.draft.as_ref()?;
        draft.pair.collapse_candidate(draft.raw)
    }

    /// Moves the boundary after `id` from the keyboard. It clamps and never closes a panel.
    pub fn nudge_split(&mut self, id: &str, measured: &BTreeMap<String, f64>, nudge: SplitNudge) {
        // The measured sizes are a preview while a drag runs, and Escape must still undo it.
        if self.draft.is_some() {
            return;
        }
        let Some(pair) = self.split_pair(id, measured) else {
            return;
        };
        let direction = self.split_direction();
        let delta = pair.clamp(match nudge {
            SplitNudge::Fine(steps) => f64::from(steps) * SPLIT_STEP_PX * direction,
            SplitNudge::Coarse(steps) => f64::from(steps) * SPLIT_COARSE_STEP_PX * direction,
            SplitNudge::Smallest => f64::NEG_INFINITY,
            SplitNudge::Largest => f64::INFINITY,
        });
        if delta != 0.0 {
            self.commit_sizes(pair.sizes(delta));
        }
    }

    pub fn split_bounds(&self, id: &str, measured: &BTreeMap<String, f64>) -> Option<SplitBounds> {
        let pair = self.split_pair(id, measured)?;
        Some(SplitBounds {
            value: pair.first.start.round(),
            min: pair.first.min.round(),
            max: (pair.first.start + pair.second.start - pair.second.min).round(),
        })
    }
}
