//! Where open panels paint.

use super::chain;
use super::state::DockState;

/// Open panels either side of the rail.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RailPartition {
    /// Pinned columns, in the order they were pinned. Empty without a rail divider.
    pub before: Vec<String>,
    pub after: Vec<String>,
}

impl RailPartition {
    /// Every column in paint order.
    pub fn sequence(&self) -> impl Iterator<Item = &str> {
        self.before.iter().chain(&self.after).map(String::as_str)
    }

    /// The column touches the dock's edge or the rail, which already draw its separator.
    pub fn is_edge(&self, id: &str) -> bool {
        [&self.before, &self.after]
            .iter()
            .any(|side| side.first().is_some_and(|first| first == id))
    }

    /// The last pinned column. Its trailing edge is the rail, which does not resize.
    pub fn is_rail_boundary(&self, id: &str) -> bool {
        self.before.last().is_some_and(|last| last == id)
    }
}

impl DockState {
    /// Open and floating over the dock rather than taking space in it.
    pub fn is_flyout(&self, id: &str) -> bool {
        self.options.auto_hide
            && self.is_open(id)
            && !self.is_pinned(id)
            && self.spec(id).is_some_and(|spec| spec.leaf.is_none())
    }

    /// Open flyouts in the order they were opened.
    pub fn flyouts(&self) -> Vec<&str> {
        self.open_ids().filter(|id| self.is_flyout(id)).collect()
    }

    pub fn partition(&self) -> RailPartition {
        let docked: Vec<&str> = self
            .open_ids()
            .filter(|id| self.spec(id).is_some() && !self.is_flyout(id))
            .collect();
        let leaves: Vec<&str> = docked
            .iter()
            .copied()
            .filter(|id| self.is_leaf(id))
            .collect();
        let panels = self
            .order()
            .filter(|id| docked.contains(id) && !self.is_leaf(id));
        let visual = panels.chain(chain::order_leaves(&leaves, |id| self.parent_of(id)));
        let before: Vec<String> = if self.options.has_rail_divider() {
            self.pinned_ids()
                .filter(|id| docked.contains(id) && !self.is_leaf(id))
                .map(str::to_owned)
                .collect()
        } else {
            Vec::new()
        };
        let after = visual
            .filter(|id| !before.iter().any(|pinned| pinned == id))
            .map(str::to_owned)
            .collect();
        RailPartition { before, after }
    }

    /// The open panel painted after `id`.
    pub fn neighbor(&self, id: &str) -> Option<String> {
        let partition = self.partition();
        partition
            .sequence()
            .skip_while(|other| *other != id)
            .nth(1)
            .map(str::to_owned)
    }

    /// How many leaves and panels `id` hangs from.
    pub fn chain_depth(&self, id: &str) -> usize {
        let Some(spec) = self.spec(id) else { return 0 };
        chain::ancestors(&spec.id, |id| self.parent_of(id)).len()
    }

    /// A pinned open column stands in for its own rail button.
    pub fn shows_rail_button(&self, id: &str) -> bool {
        !(self.options.has_rail_divider() && self.is_open(id) && self.is_pinned(id))
    }

    /// Panels with a rail button, in order.
    pub fn rail_ids(&self) -> Vec<&str> {
        self.panel_ids()
            .filter(|id| self.shows_rail_button(id))
            .collect()
    }

    /// Open columns the user can drag, in paint order.
    pub fn draggable_columns(&self) -> Vec<String> {
        let partition = self.partition();
        partition
            .sequence()
            .filter(|id| !self.is_leaf(id))
            .map(str::to_owned)
            .collect()
    }

    /// Moves `id` within the order. Out-of-range positions clamp.
    pub fn move_to(&mut self, id: &str, to: usize) {
        let mut order: Vec<String> = self.order().map(str::to_owned).collect();
        let Some(from) = order.iter().position(|other| other == id) else {
            return;
        };
        let to = to.min(order.len() - 1);
        if to == from {
            return;
        }
        let moved = order.remove(from);
        order.insert(to, moved);
        let next_pin = order[to + 1..]
            .iter()
            .find(|id| self.is_pinned(id))
            .cloned();
        self.commit_order(order);
        // Pinned columns paint in pin order, so the move has to reach it too.
        if self.options.has_rail_divider() && self.is_pinned(id) {
            let mut pins: Vec<String> = self
                .pinned_ids()
                .filter(|pin| *pin != id)
                .map(str::to_owned)
                .collect();
            let at = next_pin.and_then(|next| pins.iter().position(|pin| *pin == next));
            pins.insert(at.unwrap_or(pins.len()), id.to_owned());
            self.commit_pinned(pins);
        }
    }

    pub fn move_by(&mut self, id: &str, delta: isize) {
        let from = self.order().position(|other| other == id);
        if let Some(from) = from {
            self.move_to(id, from.saturating_add_signed(delta));
        }
    }

    /// Moves a column among the open ones. Closed panels keep their places in the order.
    pub fn move_column(&mut self, from: usize, to: usize) {
        let mut visual = self.draggable_columns();
        if from >= visual.len() {
            return;
        }
        let open = visual.clone();
        let moved = visual.remove(from);
        visual.insert(to.min(visual.len()), moved);
        let mut next = visual.iter();
        let order = self
            .order()
            .map(|id| {
                let slot = open
                    .iter()
                    .any(|open| open == id)
                    .then(|| next.next())
                    .flatten();
                slot.map_or_else(|| id.to_owned(), Clone::clone)
            })
            .collect();
        self.commit_order(order);
        if self.options.has_rail_divider() {
            let offscreen = self
                .pinned_ids()
                .filter(|id| !visual.iter().any(|v| v == id));
            let pins = visual
                .iter()
                .map(String::as_str)
                .filter(|id| self.is_pinned(id))
                .chain(offscreen)
                .map(str::to_owned)
                .collect();
            self.commit_pinned(pins);
        }
    }
}
