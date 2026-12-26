//! Collapse folds a slot to a strip on its split's axis. `sizes[i]` is always slot i's own share;
//! a folded slot keeps its share while an open neighbor (its holder) shows that space.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt;

use super::tree::{
    CollapseEdge, DockSide, MIN_SHARE_RATIO, SplitDir, TileCollapse, TileNode, TileSplit, largest,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CollapseBlock {
    TileNotFound,
    LoneTile,
    OffAxis,
    NoOpenNeighbor,
    NeighborsAlreadyCollapsed,
    AlreadyCollapsedAlone,
    NestedPushColumn,
    PushCollapsesOne,
    Disabled,
}

impl fmt::Display for CollapseBlock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TileNotFound => "Tile not found",
            Self::LoneTile => "A lone tile has no neighbor to take its space",
            Self::OffAxis => "No neighbor on this axis",
            Self::NoOpenNeighbor => "No open neighbor on that side can take its space",
            Self::NeighborsAlreadyCollapsed => "Every neighboring tile is already collapsed",
            Self::AlreadyCollapsedAlone => "This tile is collapsed and every neighbor is open",
            Self::NestedPushColumn => {
                "Push mode collapses tiles in the top-level column or in rows"
            }
            Self::PushCollapsesOne => "Push mode collapses one tile at a time",
            Self::Disabled => "Collapsing is off",
        })
    }
}

pub type CollapsePermission = Result<(), CollapseBlock>;

fn toward_later(dir: SplitDir) -> CollapseEdge {
    match dir {
        SplitDir::Row => DockSide::Left,
        SplitDir::Column => DockSide::Top,
    }
}

fn toward_earlier(dir: SplitDir) -> CollapseEdge {
    toward_later(dir).opposite()
}

/// The nearest open sibling on the slot's open side.
fn collapse_recipient(
    split: &TileSplit,
    index: usize,
    edge: CollapseEdge,
    collapsed: &BTreeSet<usize>,
) -> Option<usize> {
    if split.dir != edge.axis() {
        return None;
    }
    let open = |i: &usize| !collapsed.contains(i);
    if edge.at_start() {
        (index + 1..split.children.len()).find(open)
    } else {
        (0..index).rev().find(open)
    }
}

/// Folds that hold: on the split's axis with one slot left open. With none open, all expand.
pub fn collapsed_indices(split: &TileSplit) -> BTreeSet<usize> {
    let collapsed: BTreeSet<usize> = split
        .children
        .iter()
        .enumerate()
        .filter(|(_, child)| {
            child
                .as_slot()
                .and_then(|slot| slot.collapsed)
                .is_some_and(|collapse| collapse.edge.axis() == split.dir)
        })
        .map(|(index, _)| index)
        .collect();
    if collapsed.len() < split.children.len() {
        collapsed
    } else {
        BTreeSet::new()
    }
}

/// Folded index to the open slot showing its space: nearest on its open side, else on the other.
pub fn share_holders(split: &TileSplit) -> BTreeMap<usize, usize> {
    let collapsed = collapsed_indices(split);
    collapsed
        .iter()
        .filter_map(|&index| {
            let edge = split.children[index].as_slot()?.collapsed?.edge;
            collapse_recipient(split, index, edge, &collapsed)
                .or_else(|| collapse_recipient(split, index, edge.opposite(), &collapsed))
                .map(|holder| (index, holder))
        })
        .collect()
}

/// Folded slots `holder` shows, nearest first.
pub(super) fn held_by(holder: usize, holders: &BTreeMap<usize, usize>) -> Vec<usize> {
    let mut held: Vec<usize> = holders
        .iter()
        .filter(|(_, h)| **h == holder)
        .map(|(&index, _)| index)
        .collect();
    held.sort_by_key(|index| (index.abs_diff(holder), *index));
    held
}

/// On-screen shares: an open slot adds the shares it holds; a folded one keeps its own.
pub fn view_shares(split: &TileSplit, holders: &BTreeMap<usize, usize>) -> Vec<f64> {
    let mut view = split.sizes.clone();
    for (&index, &holder) in holders {
        view[holder] += split.sizes[index];
    }
    view
}

/// Inverse of `view_shares` for the same folds. A holder never drops below the share floor.
pub(super) fn own_shares(view: &[f64], holders: &BTreeMap<usize, usize>) -> Vec<f64> {
    let mut own = view.to_vec();
    for (&index, &holder) in holders {
        own[holder] -= view[index];
    }
    let floor = largest(view) * MIN_SHARE_RATIO;
    own.iter().map(|share| share.max(floor)).collect()
}

/// The edge a folded slot's content opens from, toward its holder. `None` for an open slot.
pub(super) fn peek_edge_of(
    dir: SplitDir,
    index: usize,
    holders: &BTreeMap<usize, usize>,
) -> Option<CollapseEdge> {
    holders.get(&index).map(|&holder| {
        if holder > index {
            toward_later(dir)
        } else {
            toward_earlier(dir)
        }
    })
}

/// Moves on-screen share. The loser spends its own to its floor, then what it holds, nearest first.
pub(super) fn trade_shares(
    sizes: &[f64],
    holders: &BTreeMap<usize, usize>,
    gainer: usize,
    loser: usize,
    amount: f64,
    floors: &[f64],
) -> Vec<f64> {
    let mut next = sizes.to_vec();
    let mut owed = amount;
    for index in std::iter::once(loser).chain(held_by(loser, holders)) {
        let given = owed.min((next[index] - floors[index]).max(0.0));
        next[index] -= given;
        owed -= given;
    }
    next[gainer] += amount - owed;
    next
}

pub fn can_collapse(root: &TileNode, id: &str, edge: CollapseEdge) -> CollapsePermission {
    let location = root.find_slot(id).ok_or(CollapseBlock::TileNotFound)?;
    let parent = location.parent.ok_or(CollapseBlock::LoneTile)?;
    if parent.dir != edge.axis() {
        return Err(CollapseBlock::OffAxis);
    }
    let mut collapsed = collapsed_indices(parent);
    collapsed.insert(location.index());
    collapse_recipient(parent, location.index(), edge, &collapsed)
        .map(|_| ())
        .ok_or(CollapseBlock::NoOpenNeighbor)
}

/// Reopens slots holding any selected tile, inactive tabs included, without changing shares.
pub fn expand_slots(root: &TileNode, ids: &HashSet<String>) -> TileNode {
    match root {
        TileNode::Slot(slot) => {
            let mut slot = slot.clone();
            if slot.tabs.iter().any(|id| ids.contains(id)) {
                slot.expand();
            }
            TileNode::Slot(slot)
        }
        TileNode::Split(split) => TileNode::Split(TileSplit {
            children: split
                .children
                .iter()
                .map(|child| expand_slots(child, ids))
                .collect(),
            ..split.clone()
        }),
    }
}

/// Clears folds that cannot hold: off-axis, every sibling folded, or outside any split.
pub(super) fn repair_collapse(mut root: TileNode) -> TileNode {
    match &mut root {
        TileNode::Slot(slot) => slot.expand(),
        TileNode::Split(split) => repair_split(split),
    }
    root
}

fn repair_split(split: &mut TileSplit) {
    let collapsed = collapsed_indices(split);
    for (index, child) in split.children.iter_mut().enumerate() {
        match child {
            TileNode::Slot(slot) if !collapsed.contains(&index) => slot.expand(),
            TileNode::Slot(_) => {}
            TileNode::Split(nested) => repair_split(nested),
        }
    }
}

/// Folds the slot holding `id` toward `edge`, or reopens it with `None`.
pub fn set_slot_collapsed(root: &TileNode, id: &str, edge: Option<CollapseEdge>) -> TileNode {
    let mut next = root.clone();
    if edge.is_some_and(|edge| can_collapse(root, id, edge).is_err()) {
        return next;
    }
    let Some(path) = root.find_slot(id).map(|location| location.path) else {
        return next;
    };
    if let Some(TileNode::Slot(slot)) = next.node_at_mut(&path) {
        match edge {
            None => slot.expand(),
            // A new edge keeps the fold's come-back size.
            Some(edge) => {
                slot.collapsed = Some(TileCollapse {
                    edge,
                    come_back_px: slot.collapsed.and_then(|collapse| collapse.come_back_px),
                });
            }
        }
    }
    next
}

/// Opens one slot and rolls every sibling slot toward it. Nested splits stay open.
pub fn expand_slot_alone(root: &TileNode, id: &str) -> TileNode {
    let Some(location) = root.find_slot(id) else {
        return root.clone();
    };
    let Some(parent) = location.parent else {
        return root.clone();
    };
    let index = location.index();
    let edge_for = |i: usize| {
        if i < index {
            toward_later(parent.dir)
        } else {
            toward_earlier(parent.dir)
        }
    };
    let siblings: Vec<_> = parent
        .children
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != index)
        .filter_map(|(i, child)| child.as_slot().map(|slot| (i, slot)))
        .collect();
    let mut next = set_slot_collapsed(root, id, None);
    for (i, slot) in &siblings {
        if slot.collapsed.is_some_and(|fold| fold.edge != edge_for(*i)) {
            next = set_slot_collapsed(&next, slot.key(), None);
        }
    }
    for (i, slot) in &siblings {
        next = set_slot_collapsed(&next, slot.key(), Some(edge_for(*i)));
    }
    next
}

/// Opens every sibling slot and folds this one, on its remembered edge when allowed.
pub fn collapse_slot_alone(root: &TileNode, id: &str) -> TileNode {
    let Some(location) = root.find_slot(id) else {
        return root.clone();
    };
    let Some(parent) = location.parent else {
        return root.clone();
    };
    let mut opened = root.clone();
    for (index, child) in parent.children.iter().enumerate() {
        if let Some(slot) = child.as_slot()
            && index != location.index()
        {
            opened = set_slot_collapsed(&opened, slot.key(), None);
        }
    }
    let remembered = location
        .slot
        .collapsed
        .map(|collapse| collapse.edge)
        .or(location.slot.last_collapse_edge);
    [
        remembered,
        Some(toward_later(parent.dir)),
        Some(toward_earlier(parent.dir)),
    ]
    .into_iter()
    .flatten()
    .find(|edge| can_collapse(&opened, id, *edge).is_ok())
    .map_or_else(
        || root.clone(),
        |edge| set_slot_collapsed(&opened, id, Some(edge)),
    )
}

fn alone_permission(
    root: &TileNode,
    id: &str,
    next: impl FnOnce() -> TileNode,
    unchanged: CollapseBlock,
) -> CollapsePermission {
    if root
        .find_slot(id)
        .is_none_or(|location| location.parent.is_none())
    {
        return Err(CollapseBlock::LoneTile);
    }
    if next() == *root {
        Err(unchanged)
    } else {
        Ok(())
    }
}

pub fn can_expand_alone(root: &TileNode, id: &str) -> CollapsePermission {
    alone_permission(
        root,
        id,
        || expand_slot_alone(root, id),
        CollapseBlock::NeighborsAlreadyCollapsed,
    )
}

pub fn can_collapse_alone(root: &TileNode, id: &str) -> CollapsePermission {
    alone_permission(
        root,
        id,
        || collapse_slot_alone(root, id),
        CollapseBlock::AlreadyCollapsedAlone,
    )
}
