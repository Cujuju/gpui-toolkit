//! Structural edits. An edit that cannot apply returns the tree unchanged.

use super::collapse::{
    collapsed_indices, repair_collapse, set_slot_collapsed, share_holders, view_shares,
};
use super::tree::{
    DockSide, DropZone, EVEN_SPLIT_PARTS, InsertionShares, TileNode, TileSlot, TileSplit,
    UNIT_SHARE, canonicalize, is_share,
};

fn finish(root: TileNode) -> TileNode {
    repair_collapse(canonicalize(root))
}

fn remove(node: &TileNode, id: &str) -> Option<TileNode> {
    match node {
        TileNode::Slot(slot) => {
            let Some(removed) = slot.tabs.iter().position(|tab| tab == id) else {
                return Some(node.clone());
            };
            // Collapse state stays with the slot when a tab leaves.
            let mut rest = slot.clone();
            rest.tabs.remove(removed);
            let last = rest.tabs.len().checked_sub(1)?;
            if removed < rest.active {
                rest.active -= 1;
            }
            rest.active = rest.active.min(last);
            Some(TileNode::Slot(rest))
        }
        TileNode::Split(split) => {
            let holders = share_holders(split);
            let mut shares = split.sizes.clone();
            let mut kept = Vec::with_capacity(split.children.len());
            for (index, child) in split.children.iter().enumerate() {
                match remove(child, id) {
                    Some(child) => kept.push((index, child)),
                    // A removed fold's share stays with the slot showing it.
                    None => {
                        if let Some(&holder) = holders.get(&index) {
                            shares[holder] += shares[index];
                        }
                    }
                }
            }
            if kept.len() == 1 {
                return kept.pop().map(|(_, child)| repair_collapse(child));
            }
            (!kept.is_empty()).then(|| {
                let (sizes, children) = kept
                    .into_iter()
                    .map(|(index, child)| (shares[index], child))
                    .unzip();
                TileNode::Split(TileSplit {
                    dir: split.dir,
                    sizes,
                    children,
                })
            })
        }
    }
}

/// Removes a tile; its siblings share the freed space in proportion. A tab leaves its group.
pub fn remove_tile(root: &TileNode, id: &str) -> Option<TileNode> {
    remove(root, id).map(finish)
}

fn pair(
    target: TileNode,
    moved: TileSlot,
    side: DockSide,
    shares: Option<InsertionShares>,
) -> TileNode {
    let shares = shares.unwrap_or(InsertionShares {
        target: UNIT_SHARE,
        inserted: UNIT_SHARE,
    });
    let moved = TileNode::Slot(moved);
    let (sizes, children) = if side.at_start() {
        (vec![shares.inserted, shares.target], vec![moved, target])
    } else {
        (vec![shares.target, shares.inserted], vec![target, moved])
    };
    TileNode::Split(TileSplit {
        dir: side.axis(),
        sizes,
        children,
    })
}

/// Moves `moved_id`, or adds it when absent, beside the slot holding `target_id`.
pub fn dock(
    root: &TileNode,
    moved_id: &str,
    target_id: &str,
    side: DockSide,
    shares: Option<InsertionShares>,
) -> TileNode {
    let source = root.find_slot(moved_id).map(|location| location.slot);
    // A tab docks beside its own group, addressed by another of its tabs.
    let target_id = if moved_id == target_id {
        source.and_then(|slot| slot.tabs.iter().find(|tab| *tab != moved_id))
    } else {
        root.find_slot(target_id)
            .and_then(|location| location.slot.tabs.iter().find(|tab| *tab == target_id))
    };
    let Some(target_id) = target_id else {
        return root.clone();
    };
    // Docking opens the target, then divides its own share.
    let opened = set_slot_collapsed(root, target_id, None);
    let mut moved = TileSlot::tile(moved_id);
    if let Some(slot) = opened.find_slot(moved_id).map(|location| location.slot)
        && !slot.is_group()
    {
        moved = slot.clone();
        moved.expand();
    }
    let Some(mut rest) = remove(&opened, moved_id) else {
        return opened;
    };
    let Some(location) = rest.find_slot(target_id) else {
        return opened;
    };
    let path = location.path.clone();
    let index = location.index();
    let joins_parent = location
        .parent
        .is_some_and(|parent| parent.dir == side.axis());
    if !joins_parent {
        if let Some(target) = rest.node_at_mut(&path) {
            *target = pair(target.clone(), moved, side, shares);
        }
        return finish(rest);
    }
    if let Some(TileNode::Split(parent)) = rest.node_at_mut(&path[..path.len() - 1]) {
        let half = parent.sizes[index] / EVEN_SPLIT_PARTS;
        let insert_at = if side.at_start() { index } else { index + 1 };
        parent.sizes[index] = shares.map_or(half, |shares| shares.target);
        parent
            .sizes
            .insert(insert_at, shares.map_or(half, |shares| shares.inserted));
        parent.children.insert(insert_at, TileNode::Slot(moved));
    }
    finish(rest)
}

fn insert_tab(mut root: TileNode, moved_id: &str, target_id: &str) -> TileNode {
    let path = root.find_slot(target_id).map(|location| location.path);
    if let Some(TileNode::Slot(slot)) = path.and_then(|path| root.node_at_mut(&path)) {
        slot.tabs.push(moved_id.to_owned());
        slot.active = slot.tabs.len() - 1;
    }
    finish(root)
}

/// Moves `moved_id` into the slot holding `target_id` as its last, active tab.
pub fn add_to_tabs(root: &TileNode, moved_id: &str, target_id: &str) -> TileNode {
    let movable = root
        .find_slot(moved_id)
        .is_some_and(|source| !source.slot.contains(target_id));
    if !movable || root.find_slot(target_id).is_none() {
        return root.clone();
    }
    remove(&set_slot_collapsed(root, target_id, None), moved_id).map_or_else(
        || root.clone(),
        |rest| insert_tab(rest, moved_id, target_id),
    )
}

/// Adds a new tile beside `target_id`, or as a tab on it. An existing id or bad share is refused.
pub fn insert_tile(
    root: &TileNode,
    id: &str,
    target_id: &str,
    zone: DropZone,
    shares: Option<InsertionShares>,
) -> TileNode {
    let bad_shares =
        shares.is_some_and(|shares| !is_share(shares.target) || !is_share(shares.inserted));
    if id.is_empty()
        || root.find_slot(target_id).is_none()
        || root.find_slot(id).is_some()
        || bad_shares
    {
        return root.clone();
    }
    match zone {
        DropZone::Center => insert_tab(set_slot_collapsed(root, target_id, None), id, target_id),
        DropZone::Side(side) => dock(root, id, target_id, side, shares),
    }
}

/// Exchanges two tiles' places. Geometry, folds and tab order stay put.
pub fn swap_tiles(root: &TileNode, a: &str, b: &str) -> TileNode {
    fn rename(node: &mut TileNode, a: &str, b: &str) {
        match node {
            TileNode::Slot(slot) => {
                for tab in &mut slot.tabs {
                    if tab == a {
                        *tab = b.to_owned();
                    } else if tab == b {
                        *tab = a.to_owned();
                    }
                }
            }
            TileNode::Split(split) => {
                for child in &mut split.children {
                    rename(child, a, b);
                }
            }
        }
    }
    let mut next = root.clone();
    if root.find_slot(a).is_some() && root.find_slot(b).is_some() {
        rename(&mut next, a, b);
    }
    next
}

fn edit_slot(root: &TileNode, id: &str, edit: impl FnOnce(&mut TileSlot)) -> TileNode {
    let mut next = root.clone();
    let path = root.find_slot(id).map(|location| location.path);
    if let Some(TileNode::Slot(slot)) = path.and_then(|path| next.node_at_mut(&path)) {
        edit(slot);
    }
    next
}

/// Moves a tab to `to_index` within its group; the same tab stays active.
pub fn move_tab(root: &TileNode, id: &str, to_index: usize) -> TileNode {
    edit_slot(root, id, |slot| {
        if to_index >= slot.tabs.len() {
            return;
        }
        let active = slot.key().to_owned();
        if let Some(from) = slot.tabs.iter().position(|tab| tab == id) {
            let tab = slot.tabs.remove(from);
            slot.tabs.insert(to_index, tab);
        }
        if let Some(index) = slot.tabs.iter().position(|tab| *tab == active) {
            slot.active = index;
        }
    })
}

/// Shows tab `active` of the group holding `id`.
pub fn set_active_tab(root: &TileNode, id: &str, active: usize) -> TileNode {
    edit_slot(root, id, |slot| {
        if active < slot.tabs.len() {
            slot.active = active;
        }
    })
}

pub fn resize_split(root: &TileNode, path: &[usize], sizes: &[f64]) -> TileNode {
    let mut next = root.clone();
    let Some(TileNode::Split(split)) = next.node_at_mut(path) else {
        return next;
    };
    let valid = sizes.len() == split.children.len() && sizes.iter().all(|size| is_share(*size));
    if !valid || split.sizes == sizes {
        return next;
    }
    split.sizes = sizes.to_vec();
    finish(next)
}

/// Adds a tile at the right edge of the workspace with an average share.
pub fn append_tile(root: Option<&TileNode>, id: &str) -> TileNode {
    let leaf = TileSlot::tile(id);
    let Some(root) = root else {
        return TileNode::Slot(leaf);
    };
    if root.find_slot(id).is_some() {
        return root.clone();
    }
    match root {
        TileNode::Split(split) if split.dir == DockSide::Right.axis() => {
            // Average the open slots' on-screen shares, so folds do not skew it.
            let collapsed = collapsed_indices(split);
            let open: f64 = view_shares(split, &share_holders(split))
                .iter()
                .enumerate()
                .filter(|(index, _)| !collapsed.contains(index))
                .map(|(_, share)| share)
                .sum();
            let mut next = split.clone();
            next.sizes
                .push(open / (split.children.len() - collapsed.len()) as f64);
            next.children.push(TileNode::Slot(leaf));
            finish(TileNode::Split(next))
        }
        _ => finish(pair(root.clone(), leaf, DockSide::Right, None)),
    }
}
