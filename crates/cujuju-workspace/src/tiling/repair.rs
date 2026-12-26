//! Reads an untrusted saved tree.

use std::collections::HashSet;

use super::collapse::repair_collapse;
use super::tree::{
    CollapseEdge, SplitDir, TileCollapse, TileNode, TileSlot, TileSplit, UNIT_SHARE, canonicalize,
    is_share, repair_shares,
};

/// Collapse state as saved. A decoder leaves out edges it cannot read.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SavedSlotState {
    pub collapsed: Option<TileCollapse>,
    pub last_collapse_edge: Option<CollapseEdge>,
}

/// A tree as decoded from storage, before any check. `Invalid` keeps siblings' indices aligned.
#[derive(Clone, Debug, PartialEq)]
pub enum SavedNode {
    Slot {
        active: Option<usize>,
        /// `None` marks a tab that could not be read.
        tabs: Vec<Option<String>>,
        state: SavedSlotState,
    },
    Split {
        dir: SplitDir,
        /// `None` marks a share that could not be read.
        sizes: Vec<Option<f64>>,
        children: Vec<Self>,
    },
    Invalid,
}

impl From<&TileNode> for SavedNode {
    fn from(node: &TileNode) -> Self {
        match node {
            TileNode::Slot(slot) => Self::Slot {
                active: Some(slot.active),
                tabs: slot.tabs.iter().cloned().map(Some).collect(),
                state: SavedSlotState {
                    collapsed: slot.collapsed,
                    last_collapse_edge: slot.last_collapse_edge,
                },
            },
            TileNode::Split(split) => Self::Split {
                dir: split.dir,
                sizes: split.sizes.iter().copied().map(Some).collect(),
                children: split.children.iter().map(Self::from).collect(),
            },
        }
    }
}

/// Drops invalid nodes, duplicate ids and ids outside `known`, then repairs shares and folds.
pub fn normalize(saved: &SavedNode, known: Option<&HashSet<String>>) -> Option<TileNode> {
    let root = visit(saved, known, &mut HashSet::new())?;
    Some(repair_collapse(canonicalize(root)))
}

fn visit(
    node: &SavedNode,
    known: Option<&HashSet<String>>,
    seen: &mut HashSet<String>,
) -> Option<TileNode> {
    match node {
        SavedNode::Invalid => None,
        SavedNode::Slot {
            active,
            tabs,
            state,
        } => {
            let active_id = active.and_then(|index| tabs.get(index)).cloned().flatten();
            let kept: Vec<String> = tabs
                .iter()
                .flatten()
                .filter(|id| !id.is_empty() && known.is_none_or(|known| known.contains(*id)))
                .filter(|id| seen.insert((*id).clone()))
                .cloned()
                .collect();
            let index = kept.iter().position(|id| Some(id) == active_id.as_ref());
            let mut slot = TileSlot::group(index.unwrap_or(0), kept)?;
            slot.collapsed = state.collapsed.map(|collapse| TileCollapse {
                come_back_px: collapse.come_back_px.filter(|px| is_share(*px)),
                ..collapse
            });
            slot.last_collapse_edge = state.last_collapse_edge;
            Some(TileNode::Slot(slot))
        }
        SavedNode::Split {
            dir,
            sizes,
            children,
        } => {
            let (mut kept, shares): (Vec<TileNode>, Vec<f64>) = children
                .iter()
                .enumerate()
                .filter_map(|(index, child)| {
                    let share = sizes.get(index).copied().flatten();
                    let share = share.filter(|share| is_share(*share)).unwrap_or(UNIT_SHARE);
                    visit(child, known, seen).map(|child| (child, share))
                })
                .unzip();
            if kept.len() < 2 {
                return kept.pop();
            }
            Some(TileNode::Split(TileSplit {
                dir: *dir,
                sizes: repair_shares(&shares),
                children: kept,
            }))
        }
    }
}
