//! The edits a workspace offers its host, planned at the size each result will render at.

use super::collapse::{CollapsePermission, can_collapse, set_slot_collapsed};
use super::edits::remove_tile;
use super::geometry::TileSize;
use super::layout::{TileLayoutOptions, minimum_size};
use super::plan::{PlanSpace, plan_move, plan_tab_merge};
use super::push::{PushedLayout, can_push_collapse, push_edit_start, pushed_collapse};
use super::tree::{CollapseEdge, DropZone, TileNode};

/// A new tree and, in push mode, the height it needs. `None` leaves the host's height alone.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeEdit {
    pub root: Option<TileNode>,
    pub height_px: Option<f64>,
}

/// Everything about the workspace box that decides how an edit is planned.
#[derive(Clone, Debug)]
pub struct WorkspaceGeometry {
    /// The size tiles are laid out at now.
    pub size: TileSize,
    /// Column dividers change the workspace height instead of trading space.
    pub push: bool,
    /// Push mode's stored height; `None` while the height is automatic.
    pub height_px: Option<f64>,
    /// Push mode never adopts a height below this.
    pub min_height_px: f64,
    /// The height the host gives the workspace before minimums stretch it.
    pub owner_height_px: f64,
    /// The host lets the workspace grow taller to fit tile minimums.
    pub grow_height: bool,
    pub options: TileLayoutOptions,
}

/// The tree an edit starts from, and the content height when reopening folds changed it.
#[derive(Clone, Debug, PartialEq)]
struct EditStart {
    root: TileNode,
    height_px: Option<f64>,
}

impl WorkspaceGeometry {
    /// How tall the tree makes the workspace. A fixed box never stretches for it.
    fn minimum_height(&self, root: Option<&TileNode>) -> f64 {
        if !self.push && !self.grow_height {
            return 0.0;
        }
        root.map_or(0.0, |root| minimum_size(root, &self.options).height)
    }

    /// The stored height, else the measured one, never under the tree's minimums.
    pub fn content_height(&self, root: Option<&TileNode>) -> f64 {
        self.height_px
            .filter(|_| self.push)
            .unwrap_or(self.size.height)
            .max(self.minimum_height(root))
    }

    /// The height an edited tree renders at. An automatic height stays automatic unless it grows.
    fn edited_height(
        &self,
        current: Option<&TileNode>,
        next: Option<&TileNode>,
        start_px: Option<f64>,
    ) -> Option<f64> {
        if !self.push {
            return None;
        }
        let now = self.content_height(current);
        let needed = start_px.unwrap_or(now).max(self.minimum_height(next));
        (self.height_px.is_some() || needed > now).then(|| needed.max(self.min_height_px))
    }

    fn start(&self, root: &TileNode, moved: Option<&str>, target: Option<&str>) -> EditStart {
        if !self.push {
            return EditStart {
                root: root.clone(),
                height_px: None,
            };
        }
        let content = self.content_height(Some(root));
        let size = TileSize {
            width: self.size.width,
            height: content,
        };
        let start = push_edit_start(root, size, &self.options, moved, target);
        EditStart {
            root: start.root,
            height_px: (start.height_px != content).then_some(start.height_px),
        }
    }

    /// The rendered size of an edit that begins at `start`.
    fn start_size(&self, current: &TileNode, start: &EditStart) -> TileSize {
        let settled = || {
            let minimum = self.minimum_height(Some(&start.root));
            if minimum >= self.content_height(Some(current)) {
                minimum
            } else {
                self.height_px
                    .filter(|_| self.push)
                    .unwrap_or(self.owner_height_px)
                    .max(minimum)
            }
        };
        TileSize {
            width: self.size.width,
            height: self
                .edited_height(Some(current), Some(&start.root), start.height_px)
                .unwrap_or_else(settled),
        }
    }

    fn space(&self, size: TileSize) -> PlanSpace {
        PlanSpace {
            size,
            grow_height: self.grow_height,
        }
    }

    /// The tree and size a new tile beside `target` is planned on.
    pub fn placement_start(&self, root: &TileNode, target: &str) -> (TileNode, PlanSpace) {
        let start = self.start(root, None, Some(target));
        let size = self.start_size(root, &start);
        (start.root, self.space(size))
    }

    /// Reports a finished edit with the height it needs, measured against `current`.
    pub fn finish(
        &self,
        current: Option<&TileNode>,
        next: Option<TileNode>,
        target: Option<&str>,
    ) -> TreeEdit {
        let start_px = current.and_then(|root| self.start(root, None, target).height_px);
        TreeEdit {
            height_px: self.edited_height(current, next.as_ref(), start_px),
            root: next,
        }
    }

    /// A dock or center swap, or `None` when it is not possible.
    pub fn plan_drop(
        &self,
        root: &TileNode,
        moved: &str,
        target: &str,
        zone: DropZone,
    ) -> Option<TreeEdit> {
        // A center drop swaps ids and keeps the slots' folds, so nothing opens.
        let start = match zone {
            DropZone::Center => EditStart {
                root: root.clone(),
                height_px: None,
            },
            DropZone::Side(_) => self.start(root, Some(moved), Some(target)),
        };
        let space = self.space(self.start_size(root, &start));
        let plan = plan_move(&start.root, moved, target, zone, space, &self.options)?;
        Some(self.edit(root, plan.next, &start))
    }

    /// Joining `target`'s slot as a tab, or `None` when it is not possible.
    pub fn plan_merge(&self, root: &TileNode, moved: &str, target: &str) -> Option<TreeEdit> {
        let start = self.start(root, Some(moved), Some(target));
        let space = self.space(self.start_size(root, &start));
        let next = plan_tab_merge(&start.root, moved, target, space, &self.options)?;
        Some(self.edit(root, next, &start))
    }

    fn edit(&self, current: &TileNode, next: TileNode, start: &EditStart) -> TreeEdit {
        TreeEdit {
            height_px: self.edited_height(Some(current), Some(&next), start.height_px),
            root: Some(next),
        }
    }

    pub fn remove(&self, root: &TileNode, id: &str) -> TreeEdit {
        let start = self.start(root, Some(id), None);
        let next = remove_tile(&start.root, id);
        TreeEdit {
            height_px: self.edited_height(Some(root), next.as_ref(), start.height_px),
            root: next,
        }
    }

    pub fn can_collapse(
        &self,
        root: &TileNode,
        id: &str,
        edge: CollapseEdge,
    ) -> CollapsePermission {
        if self.push {
            can_push_collapse(root, id, edge)
        } else {
            can_collapse(root, id, edge)
        }
    }

    /// Folds toward `edge`, or reopens with `None`.
    pub fn set_collapsed(&self, root: &TileNode, id: &str, edge: Option<CollapseEdge>) -> TreeEdit {
        if !self.push {
            return TreeEdit {
                root: Some(set_slot_collapsed(root, id, edge)),
                height_px: None,
            };
        }
        let content = self.content_height(Some(root));
        let size = TileSize {
            width: self.size.width,
            height: content,
        };
        let PushedLayout { root, height_px } = pushed_collapse(root, size, id, edge, &self.options);
        TreeEdit {
            root: Some(root),
            height_px: (height_px != content).then_some(height_px),
        }
    }
}
