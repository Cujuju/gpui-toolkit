//! Push mode: a column divider changes the workspace height instead of squeezing the tiles below.

use std::collections::BTreeMap;

use super::collapse::{
    CollapseBlock, CollapsePermission, can_collapse, collapsed_indices, set_slot_collapsed,
};
use super::edits::{remove_tile, resize_split};
use super::geometry::TileSize;
use super::layout::{
    LayoutHandle, TileLayout, TileLayoutOptions, compute_tile_layout, minimum_size,
};
use super::plan::RECT_TOLERANCE_PX;
use super::tree::{CollapseEdge, EVEN_SPLIT_PARTS, SplitDir, TileCollapse, TileNode, TileSplit};

/// One arrow press moves a pushing divider this far.
pub const PUSH_KEY_STEP_PX: f64 = 10.0;
/// Heights are stored as shares, which must stay positive.
pub const PUSH_MIN_TILE_PX: f64 = 1.0;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PushTarget {
    /// The divider after child `gap` of the column split at `path`.
    Divider { path: Vec<usize>, gap: usize },
    /// The workspace's bottom edge.
    Bottom,
}

/// The rebased tree and the workspace's new height.
#[derive(Clone, Debug, PartialEq)]
pub struct PushedLayout {
    pub root: TileNode,
    pub height_px: f64,
}

/// Each column's child heights by split path: open pixels without held strips, or come-back sizes.
type Heights = BTreeMap<Vec<usize>, Vec<f64>>;

fn column_heights(layout: &TileLayout, root: &TileNode) -> Heights {
    let mut heights = Heights::new();
    for (path, space) in &layout.split_spaces {
        let Some(split) = root.node_at(path).and_then(TileNode::as_split) else {
            continue;
        };
        if split.dir != SplitDir::Column {
            continue;
        }
        // Handle shares match clamped pixels. Without a handle, stored shares are exact.
        let shares = layout
            .handles
            .iter()
            .find(|handle| handle.path == *path)
            .map_or(&split.sizes, |handle| &handle.sizes);
        let column = shares
            .iter()
            .zip(&split.children)
            .map(|(share, child)| {
                // Only a top-level fold stores pixels, so no share edit rescales it.
                child
                    .as_slot()
                    .filter(|_| path.is_empty())
                    .and_then(|slot| slot.collapsed?.come_back_px)
                    .unwrap_or(share * space.share_space_px / space.total_share)
            })
            .collect();
        heights.insert(path.clone(), column);
    }
    heights
}

fn open_at_or_before(split: &TileSplit, from: usize) -> usize {
    let collapsed = collapsed_indices(split);
    (0..=from)
        .rev()
        .find(|index| !collapsed.contains(index))
        .unwrap_or(0)
}

fn last_open(split: &TileSplit) -> usize {
    open_at_or_before(split, split.children.len().saturating_sub(1))
}

fn child_path(path: &[usize], index: usize) -> Vec<usize> {
    [path, &[index]].concat()
}

/// Gives both sides of a pushing divider the same height, each kept at its minimum.
pub fn equalized_push(root: &TileNode, layout: &TileLayout, handle: &LayoutHandle) -> TileNode {
    let Some(mut sizes) = column_heights(layout, root).remove(&handle.path) else {
        return root.clone();
    };
    let (a, b) = (handle.a, handle.b);
    let total = sizes[a] + sizes[b];
    let first = (total / EVEN_SPLIT_PARTS)
        .min(total - handle.minimums[b])
        .max(handle.minimums[a]);
    // A divider already in place is no edit, so nothing resyncs to rendered heights.
    if (first - sizes[a]).abs() <= RECT_TOLERANCE_PX {
        return root.clone();
    }
    sizes[a] = first;
    sizes[b] = total - first;
    resize_split(root, &handle.path, &sizes)
}

/// A push in progress: the edited tree and the heights it is measured from.
struct Push<'a> {
    heights: Heights,
    options: &'a TileLayoutOptions,
}

impl Push<'_> {
    /// Pixels the node's bottom edge can rise. Only tiles touching that edge give way.
    fn bottom_slack(&self, node: &TileNode, path: &[usize], height: f64) -> f64 {
        match node {
            TileNode::Slot(_) => {
                height
                    - minimum_size(node, self.options)
                        .height
                        .max(PUSH_MIN_TILE_PX)
            }
            TileNode::Split(split) if split.dir == SplitDir::Row => split
                .children
                .iter()
                .enumerate()
                .map(|(i, child)| self.bottom_slack(child, &child_path(path, i), height))
                .fold(f64::INFINITY, f64::min),
            TileNode::Split(split) => {
                let last = last_open(split);
                self.bottom_slack(
                    &split.children[last],
                    &child_path(path, last),
                    self.heights[path][last],
                )
            }
        }
    }

    /// Tiles touching the bottom edge take `delta`; the rest keep their pixels.
    fn grow_bottom(&mut self, node: &mut TileNode, path: &[usize], delta: f64) {
        let TileNode::Split(split) = node else {
            return;
        };
        if split.dir == SplitDir::Row {
            for (index, child) in split.children.iter_mut().enumerate() {
                self.grow_bottom(child, &child_path(path, index), delta);
            }
        } else {
            let last = last_open(split);
            self.push_path(node, path, &[last], delta, None);
        }
    }

    /// Applies `delta` to the node at `rest` below `path`; row neighbors follow at their bottom.
    fn push_path(
        &mut self,
        node: &mut TileNode,
        path: &[usize],
        rest: &[usize],
        delta: f64,
        replacement: Option<TileNode>,
    ) {
        let Some((&index, rest)) = rest.split_first() else {
            match replacement {
                Some(replacement) => *node = replacement,
                None => self.grow_bottom(node, path, delta),
            }
            return;
        };
        let TileNode::Split(split) = node else {
            return;
        };
        // The toggled slot keeps its come-back size on collapse and uses it on reopen.
        let toggles = replacement.is_some() && rest.is_empty();
        self.push_path(
            &mut split.children[index],
            &child_path(path, index),
            rest,
            delta,
            replacement,
        );
        if split.dir == SplitDir::Row {
            for (i, child) in split.children.iter_mut().enumerate() {
                if i != index {
                    self.grow_bottom(child, &child_path(path, i), delta);
                }
            }
            return;
        }
        if let Some(column) = self.heights.get_mut(path) {
            if !toggles {
                column[index] += delta;
            }
            split.sizes.clone_from(column);
        }
    }

    /// Slack of the tiles whose bottom edge moves with the divider: the one above it and the
    /// row neighbors on the way up. On the bottom edge a neighbor gets back what the floor returns.
    fn divider_slack(
        &self,
        root: &TileNode,
        height: f64,
        target: &[usize],
        gap: usize,
        headroom: f64,
    ) -> f64 {
        let mut slack = f64::INFINITY;
        let mut node = root;
        let mut node_height = height;
        let mut on_bottom = true;
        for (depth, &index) in target.iter().enumerate() {
            let TileNode::Split(split) = node else {
                return slack;
            };
            let path = &target[..depth];
            if split.dir == SplitDir::Row {
                for (i, child) in split.children.iter().enumerate() {
                    if i == index {
                        continue;
                    }
                    let neighbor = self.bottom_slack(child, &child_path(path, i), node_height);
                    if !on_bottom || neighbor < headroom {
                        slack = slack.min(neighbor);
                    }
                }
            } else {
                on_bottom &= index == last_open(split);
                node_height = self.heights[path][index];
            }
            node = &split.children[index];
        }
        if let TileNode::Split(split) = node {
            slack = slack.min(self.bottom_slack(
                &split.children[gap],
                &child_path(target, gap),
                self.heights[target][gap],
            ));
        }
        slack
    }
}

/// Whole pixels a push moves: rounded, and never past the slack.
fn push_delta(delta_px: f64, slack: f64) -> f64 {
    delta_px.round().max(-slack.max(0.0).floor())
}

/// Moves a divider or the bottom edge. Bottom tiles absorb any shortfall below `floor_px`.
pub fn pushed_layout(
    root: &TileNode,
    layout: &TileLayout,
    height_px: f64,
    target: &PushTarget,
    delta_px: f64,
    options: &TileLayoutOptions,
    floor_px: f64,
) -> PushedLayout {
    let mut push = Push {
        heights: column_heights(layout, root),
        options,
    };
    let mut next = root.clone();
    // How far the workspace can shrink before the floor gives the rest back.
    let headroom = (height_px - floor_px).max(0.0);
    let (path, gap) = match target {
        PushTarget::Bottom => {
            let slack = headroom.min(push.bottom_slack(root, &[], height_px));
            let delta = push_delta(delta_px, slack);
            if delta != 0.0 {
                push.grow_bottom(&mut next, &[], delta);
            }
            return PushedLayout {
                root: next,
                height_px: height_px + delta,
            };
        }
        PushTarget::Divider { path, gap } => (path, *gap),
    };
    let split = root
        .node_at(path)
        .and_then(TileNode::as_split)
        .filter(|split| split.dir == SplitDir::Column && gap < split.children.len());
    let Some(split) = split else {
        return PushedLayout {
            root: next,
            height_px,
        };
    };
    let gap = open_at_or_before(split, gap);
    let delta = push_delta(
        delta_px,
        push.divider_slack(root, height_px, path, gap, headroom),
    );
    if delta == 0.0 {
        return PushedLayout {
            root: next,
            height_px,
        };
    }
    push.push_path(&mut next, &[], &child_path(path, gap), delta, None);
    let deficit = floor_px - (height_px + delta);
    if deficit > 0.0 {
        push.grow_bottom(&mut next, &[], deficit);
    }
    PushedLayout {
        root: next,
        height_px: (height_px + delta).max(floor_px),
    }
}

pub fn can_push_collapse(root: &TileNode, id: &str, edge: CollapseEdge) -> CollapsePermission {
    let nested_column = root.find_slot(id).is_some_and(|location| {
        location
            .parent
            .is_some_and(|parent| parent.dir == SplitDir::Column)
            && !location.parent_path().is_empty()
    });
    if nested_column {
        return Err(CollapseBlock::NestedPushColumn);
    }
    can_collapse(root, id, edge)
}

/// The tree a move, merge, placement or removal starts from. A folded target reopens and grows
/// the content. A folded tile moved out of the top-level column opens without growth.
pub fn push_edit_start(
    root: &TileNode,
    size: TileSize,
    options: &TileLayoutOptions,
    moved_id: Option<&str>,
    target_id: Option<&str>,
) -> PushedLayout {
    let is_folded = |node: &TileNode, id: &str| {
        node.find_slot(id)
            .is_some_and(|location| location.slot.collapsed.is_some())
    };
    let mut start = PushedLayout {
        root: root.clone(),
        height_px: size.height,
    };
    if let Some(target) = target_id.filter(|id| is_folded(root, id)) {
        start = pushed_collapse(root, size, target, None, options);
    }
    let top = start.root.clone();
    let (Some(moved_id), Some(column)) = (moved_id, top.as_split()) else {
        return start;
    };
    if column.dir != SplitDir::Column {
        return start;
    }
    let opens_in_place = top.find_slot(moved_id).is_some_and(|location| {
        location.path.len() == 1 && !location.slot.is_group() && location.slot.collapsed.is_some()
    });
    if opens_in_place {
        start.root = set_slot_collapsed(&top, moved_id, None);
    }
    // Taking the tile out can leave a top-level fold with no open neighbor, which repair reopens.
    // Reopen those here instead, so the content grows by their come-back sizes.
    let rest = remove_tile(&start.root, moved_id);
    for slot in column.children.iter().filter_map(TileNode::as_slot) {
        if slot.collapsed.is_none() {
            continue;
        }
        let Some(id) = slot.tabs.iter().find(|tab| *tab != moved_id) else {
            continue;
        };
        if rest.as_ref().is_some_and(|rest| is_folded(rest, id)) {
            continue;
        }
        let size = TileSize {
            width: size.width,
            height: start.height_px,
        };
        start = pushed_collapse(&start.root, size, id, None, options);
    }
    start
}

/// Toggles a slot. Only a slot in the top-level column changes the content height.
pub fn pushed_collapse(
    root: &TileNode,
    size: TileSize,
    id: &str,
    edge: Option<CollapseEdge>,
    options: &TileLayoutOptions,
) -> PushedLayout {
    let unchanged = |root: TileNode| PushedLayout {
        root,
        height_px: size.height,
    };
    if edge.is_some_and(|edge| can_push_collapse(root, id, edge).is_err()) {
        return unchanged(root.clone());
    }
    let next = set_slot_collapsed(root, id, edge);
    let Some(location) = root.find_slot(id) else {
        return unchanged(next);
    };
    let in_top_column = location.path.len() == 1
        && location
            .parent
            .is_some_and(|parent| parent.dir == SplitDir::Column);
    if next == *root || !in_top_column || (edge.is_some() && location.slot.collapsed.is_some()) {
        return unchanged(next);
    }
    let options = TileLayoutOptions {
        column_collapse_shrinks: true,
        ..options.clone()
    };
    let layout = compute_tile_layout(Some(root), size, &options);
    let mut push = Push {
        heights: column_heights(&layout, root),
        options: &options,
    };
    let index = location.index();
    let (Some(mut toggled), Some(column)) = (
        next.node_at(&location.path).cloned(),
        push.heights.get_mut(location.parent_path()),
    ) else {
        return unchanged(next);
    };
    let delta = match edge {
        None => {
            // A swap can put a taller tile in a folded slot.
            column[index] = column[index].max(minimum_size(&toggled, &options).height);
            column[index] - options.bar_px
        }
        Some(edge) => {
            // Folding needs open pixels to measure the come-back size.
            let measurable = layout
                .split_spaces
                .get(location.parent_path())
                .is_some_and(|space| space.share_space_px > 0.0);
            if !measurable {
                return unchanged(root.clone());
            }
            if let TileNode::Slot(slot) = &mut toggled {
                slot.collapsed = Some(TileCollapse {
                    edge,
                    come_back_px: Some(column[index]),
                });
            }
            options.bar_px - column[index]
        }
    };
    let mut pushed = root.clone();
    push.push_path(&mut pushed, &[], &location.path, delta, Some(toggled));
    PushedLayout {
        root: pushed,
        height_px: size.height + delta,
    }
}
