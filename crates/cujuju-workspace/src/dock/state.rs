//! The dock's state and every rule that changes it.

use std::collections::BTreeMap;
use std::fmt;

use super::layout::DockLayout;
use super::spec::{DockOptions, OpenPlacement, OpenPolicy, PanelSpec};
use super::split::SplitDraft;

/// A change the host may want to react to, or save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DockEvent {
    /// Includes panels the dock closed itself, such as those over the open limit.
    OpenChanged {
        id: String,
        open: bool,
    },
    PinChanged {
        id: String,
        pinned: bool,
    },
    OrderChanged,
    SizesChanged,
    /// The user or the dock asked for a leaf to close. The host answers with `set_leaf`.
    LeafCloseRequested {
        id: String,
    },
    /// A crumb was chosen. Sent before the panels after it close.
    PathTruncated {
        crumb: String,
        closing: Vec<String>,
    },
}

/// Two panels share an id. The first keeps it, since the id keys all saved state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DuplicatePanel(pub String);

impl fmt::Display for DuplicatePanel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a dock panel named \"{}\" already exists", self.0)
    }
}

impl std::error::Error for DuplicatePanel {}

#[derive(Clone, Debug, Default)]
pub struct DockState {
    pub options: DockOptions,
    specs: Vec<PanelSpec>,
    layout: DockLayout,
    /// A restored layout outranks `default_open`.
    restored: bool,
    pub(super) draft: Option<SplitDraft>,
    events: Vec<DockEvent>,
}

impl DockState {
    pub fn new(options: DockOptions) -> Self {
        Self {
            options,
            ..Self::default()
        }
    }

    /// Changes since the last call, oldest first.
    pub fn take_events(&mut self) -> Vec<DockEvent> {
        std::mem::take(&mut self.events)
    }

    // Panels

    /// Adds a panel. Saved state under its id applies again.
    pub fn register(&mut self, spec: PanelSpec) -> Result<(), DuplicatePanel> {
        if self.spec(&spec.id).is_some() {
            return Err(DuplicatePanel(spec.id));
        }
        let id = spec.id.clone();
        let default_open = spec.default_open && spec.leaf.is_none();
        if spec.leaf.is_none() && !self.layout.order.contains(&id) {
            self.layout.order.push(id.clone());
        }
        self.specs.push(spec);
        self.sync_leaves();
        // The first default wins, so the opening view does not depend on the last panel added.
        let taken = self.options.policy == OpenPolicy::Single
            && self.layout.open.iter().any(|id| !self.is_leaf(id));
        if default_open && !self.restored && !taken {
            self.set_open(&id, true);
        }
        Ok(())
    }

    /// Removes a panel. Its order, size and open state are remembered. A leaf's open state is not.
    pub fn unregister(&mut self, id: &str) {
        let was_leaf = self.is_leaf(id);
        self.specs.retain(|spec| spec.id != id);
        if was_leaf && self.is_open(id) {
            self.commit_open(self.open_without(id), None);
        }
    }

    pub fn spec(&self, id: &str) -> Option<&PanelSpec> {
        self.specs.iter().find(|spec| spec.id == id)
    }

    /// Updates what a panel declares. The id and `default_open` keep their first values.
    pub fn update_spec(&mut self, id: &str, update: impl FnOnce(&mut PanelSpec)) {
        if let Some(spec) = self.specs.iter_mut().find(|spec| spec.id == id) {
            update(spec);
            spec.id = id.to_owned();
            self.sync_leaves();
        }
    }

    pub fn is_leaf(&self, id: &str) -> bool {
        self.spec(id).is_some_and(|spec| spec.leaf.is_some())
    }

    pub(super) fn parent_of(&self, id: &str) -> Option<&str> {
        self.spec(id)?.leaf.as_ref()?.parent.as_deref()
    }

    /// Registered panels in order, without leaves.
    pub fn panel_ids(&self) -> impl Iterator<Item = &str> {
        self.order()
            .filter(|id| self.spec(id).is_some_and(|spec| spec.leaf.is_none()))
    }

    // Reading the layout

    pub fn is_open(&self, id: &str) -> bool {
        self.layout.open.iter().any(|open| open == id)
    }

    pub fn is_pinned(&self, id: &str) -> bool {
        self.layout.pinned.iter().any(|pinned| pinned == id)
    }

    /// Open ids in the order they opened, including remembered panels that are not registered.
    pub fn open_ids(&self) -> impl Iterator<Item = &str> {
        self.layout.open.iter().map(String::as_str)
    }

    pub fn pinned_ids(&self) -> impl Iterator<Item = &str> {
        self.layout.pinned.iter().map(String::as_str)
    }

    pub fn order(&self) -> impl Iterator<Item = &str> {
        self.layout.order.iter().map(String::as_str)
    }

    pub(super) fn sizes(&self) -> &BTreeMap<String, f64> {
        &self.layout.sizes
    }

    /// The size the user or `default_size` set, following a drag in progress.
    pub fn size_of(&self, id: &str) -> Option<f64> {
        let sizes = self
            .draft
            .as_ref()
            .map_or(&self.layout.sizes, |draft| &draft.sizes);
        sizes.get(id).copied()
    }

    /// The state to save. A drag in progress is not part of it.
    pub fn layout(&self) -> &DockLayout {
        &self.layout
    }

    /// Applies a saved layout and reports every change. Later `default_open` panels stay closed.
    pub fn restore(&mut self, layout: DockLayout) {
        self.draft = None;
        self.restored = true;
        let mut order = layout.order;
        // A panel registered before the restore keeps a place, or its rail button would vanish.
        let missing = self.specs.iter().filter(|spec| spec.leaf.is_none());
        let missing: Vec<String> = missing
            .map(|spec| spec.id.clone())
            .filter(|id| !order.contains(id))
            .collect();
        order.extend(missing);
        self.commit_order(order);
        self.commit_pinned(layout.pinned);
        self.commit_sizes(layout.sizes);
        self.commit_open(layout.open, None);
    }

    // The writers. Every change to the layout goes through one of these.

    fn commit_open(&mut self, next: Vec<String>, just_opened: Option<&str>) {
        self.write_open(next, just_opened);
        self.sync_leaves();
    }

    fn write_open(&mut self, next: Vec<String>, just_opened: Option<&str>) {
        let next = self.evict_over_limit(next, just_opened);
        let previous = std::mem::replace(&mut self.layout.open, next);
        for id in self.layout.open.iter().filter(|id| !previous.contains(id)) {
            self.events.push(DockEvent::OpenChanged {
                id: id.clone(),
                open: true,
            });
        }
        for id in previous
            .into_iter()
            .filter(|id| !self.layout.open.contains(id))
        {
            self.events.push(DockEvent::OpenChanged { id, open: false });
        }
    }

    /// Closes the least recently opened panels over the limit.
    fn evict_over_limit(&self, mut next: Vec<String>, just_opened: Option<&str>) -> Vec<String> {
        let Some(limit) = self.options.max_open.filter(|limit| *limit > 0) else {
            return next;
        };
        while next.iter().filter(|id| !self.is_leaf(id)).count() > limit {
            let victim = next.iter().position(|id| {
                Some(id.as_str()) != just_opened && !self.is_leaf(id) && !self.is_pinned(id)
            });
            let Some(victim) = victim else { break };
            next.remove(victim);
        }
        next
    }

    /// Opens each leaf its host wants while its parent is open, and closes the rest.
    fn sync_leaves(&mut self) {
        // Each pass settles at least one link, so a chain needs at most one pass per leaf.
        for _ in 0..self.specs.len() {
            let stale = self.specs.iter().find_map(|spec| {
                let leaf = spec.leaf.as_ref()?;
                let parent_open = leaf.parent.as_deref().is_none_or(|id| self.is_open(id));
                let open = leaf.open && parent_open;
                (open != self.is_open(&spec.id)).then(|| (spec.id.clone(), open, leaf.open))
            });
            let Some((id, open, wanted)) = stale else {
                return;
            };
            if open {
                let mut next = self.layout.open.clone();
                next.push(id);
                self.write_open(next, None);
            } else {
                self.write_open(self.open_without(&id), None);
                if wanted {
                    self.events.push(DockEvent::LeafCloseRequested { id });
                }
            }
        }
    }

    pub(super) fn commit_pinned(&mut self, next: Vec<String>) {
        let previous = std::mem::replace(&mut self.layout.pinned, next);
        for id in self
            .layout
            .pinned
            .iter()
            .filter(|id| !previous.contains(id))
        {
            self.events.push(DockEvent::PinChanged {
                id: id.clone(),
                pinned: true,
            });
        }
        for id in previous
            .into_iter()
            .filter(|id| !self.layout.pinned.contains(id))
        {
            self.events
                .push(DockEvent::PinChanged { id, pinned: false });
        }
    }

    pub(super) fn commit_order(&mut self, next: Vec<String>) {
        if self.layout.order != next {
            self.layout.order = next;
            self.events.push(DockEvent::OrderChanged);
        }
    }

    pub(super) fn commit_sizes(&mut self, next: BTreeMap<String, f64>) {
        if self.layout.sizes != next {
            self.layout.sizes = next;
            self.events.push(DockEvent::SizesChanged);
        }
    }

    // Opening and closing

    fn open_without(&self, id: &str) -> Vec<String> {
        self.open_ids()
            .filter(|open| *open != id)
            .map(str::to_owned)
            .collect()
    }

    /// Opens or closes a panel. A leaf only asks its host to close it.
    pub fn set_open(&mut self, id: &str, open: bool) {
        if open == self.is_open(id) {
            return;
        }
        if self.is_leaf(id) {
            if !open {
                self.events
                    .push(DockEvent::LeafCloseRequested { id: id.to_owned() });
            }
            return;
        }
        if !open {
            self.commit_open(self.open_without(id), None);
            return;
        }
        let keep_all = self.options.policy == OpenPolicy::Multi;
        let kept = self
            .open_ids()
            .filter(|id| keep_all || self.survives_bulk_close(id));
        let next = kept.chain([id]).map(str::to_owned).collect();
        self.commit_open(next, Some(id));
        if self.options.open_placement == OpenPlacement::Append {
            self.move_to(id, usize::MAX);
        }
    }

    pub fn toggle(&mut self, id: &str) {
        self.set_open(id, !self.is_open(id));
    }

    /// The host's answer for a leaf: whether it wants it open.
    pub fn set_leaf(&mut self, id: &str, open: bool) {
        self.update_spec(id, |spec| {
            if let Some(leaf) = &mut spec.leaf {
                leaf.open = open;
            }
        });
    }

    /// Opens every panel under the limit. A single-panel dock has nothing to expand.
    pub fn expand_all(&mut self) {
        if self.options.policy == OpenPolicy::Single {
            return;
        }
        let closed = self.panel_ids().filter(|id| !self.is_open(id));
        let next = self.open_ids().chain(closed).map(str::to_owned).collect();
        self.commit_open(next, None);
    }

    /// Closes every panel that is neither pinned nor a leaf.
    pub fn collapse_all(&mut self) {
        let kept = self.open_ids().filter(|id| self.survives_bulk_close(id));
        self.commit_open(kept.map(str::to_owned).collect(), None);
    }

    fn survives_bulk_close(&self, id: &str) -> bool {
        self.is_pinned(id) || self.is_leaf(id)
    }

    pub(super) fn bulk_closable(&self) -> impl Iterator<Item = &str> {
        self.open_ids().filter(|id| !self.survives_bulk_close(id))
    }

    /// Closes the open panels painted after a crumb, pinned ones too.
    pub fn truncate_path(&mut self, crumb: &str) {
        let partition = self.partition();
        let after = partition.sequence().skip_while(|id| *id != crumb).skip(1);
        let closing: Vec<String> = after.map(str::to_owned).collect();
        if closing.is_empty() {
            return;
        }
        self.events.push(DockEvent::PathTruncated {
            crumb: crumb.to_owned(),
            closing: closing.clone(),
        });
        for id in closing {
            self.set_open(&id, false);
        }
    }

    // Pinning

    pub fn toggle_pin(&mut self, id: &str) {
        let mut pins = self.layout.pinned.clone();
        if self.is_pinned(id) {
            pins.retain(|pin| pin != id);
        } else {
            pins.push(id.to_owned());
        }
        self.commit_pinned(pins);
    }

    /// A column's close button: forgets the pin too, so nothing stays pinned but hidden.
    pub fn close_and_unpin(&mut self, id: &str) {
        if self.is_pinned(id) {
            self.toggle_pin(id);
        }
        self.set_open(id, false);
    }

    // Sizes

    pub fn set_size(&mut self, id: &str, px: f64) {
        let mut sizes = self.layout.sizes.clone();
        sizes.insert(id.to_owned(), px);
        self.commit_sizes(sizes);
    }

    pub fn reset_sizes(&mut self) {
        self.commit_sizes(BTreeMap::new());
    }
}
