//! Proves a placement or move on the real layout before anything is written.

use std::fmt;

use super::edits::{add_to_tabs, dock, insert_tile, swap_tiles};
use super::geometry::{LayoutRect, TileSize};
use super::layout::{TileLayout, TileLayoutOptions, compute_tile_layout, minimum_size};
use super::tree::{
    DockSide, DropZone, EVEN_SPLIT_PARTS, InsertionShares, TileNode, TileSlot, UNIT_SHARE,
    drop_zone_at,
};

/// Permits float roundoff, never a visible neighbor resize.
pub const RECT_TOLERANCE_PX: f64 = 0.000_001;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlacementBlock {
    TooSmall,
    WouldResize,
    Unavailable,
    TargetCollapsed,
}

impl fmt::Display for PlacementBlock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooSmall => "Not enough room to split here; choose a larger tile",
            Self::WouldResize => "This split would resize other tiles; choose another spot",
            Self::Unavailable => "This spot is unavailable",
            Self::TargetCollapsed => "Expand this panel before placing here",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InsertionPlan {
    Blocked {
        reason: PlacementBlock,
        rect: LayoutRect,
    },
    Valid {
        rect: LayoutRect,
        target_rect: LayoutRect,
        /// Unset for a reflow placement, which splits the target's share evenly.
        shares: Option<InsertionShares>,
    },
}

impl InsertionPlan {
    pub fn is_valid(&self) -> bool {
        matches!(self, Self::Valid { .. })
    }

    pub fn rect(&self) -> LayoutRect {
        match self {
            Self::Blocked { rect, .. } | Self::Valid { rect, .. } => *rect,
        }
    }

    pub fn reason(&self) -> Option<PlacementBlock> {
        match self {
            Self::Blocked { reason, .. } => Some(*reason),
            Self::Valid { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PlacementMode {
    /// The new tile only splits its target; every other tile keeps its box.
    #[default]
    Preserve,
    /// The new tile takes half the target's share; others may move, all above their minimums.
    Reflow,
}

/// The size a plan runs at and whether the workspace may grow taller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanSpace {
    pub size: TileSize,
    pub grow_height: bool,
}

impl PlanSpace {
    pub fn fixed(size: TileSize) -> Self {
        Self {
            size,
            grow_height: false,
        }
    }

    /// The size `root` renders at, or `None` when a minimum does not fit.
    fn fit(self, root: &TileNode, options: &TileLayoutOptions) -> Option<TileSize> {
        let minimum = minimum_size(root, options);
        let fits = minimum.width <= self.size.width + RECT_TOLERANCE_PX
            && (self.grow_height || minimum.height <= self.size.height + RECT_TOLERANCE_PX);
        fits.then(|| TileSize {
            width: self.size.width,
            height: self.size.height.max(minimum.height),
        })
    }
}

fn matches(a: LayoutRect, b: LayoutRect) -> bool {
    [
        (a.x, b.x),
        (a.y, b.y),
        (a.width, b.width),
        (a.height, b.height),
    ]
    .iter()
    .all(|(a, b)| (a - b).abs() <= RECT_TOLERANCE_PX)
}

fn fits(rect: LayoutRect, minimum: TileSize) -> bool {
    rect.width + RECT_TOLERANCE_PX >= minimum.width
        && rect.height + RECT_TOLERANCE_PX >= minimum.height
}

/// Every tile outside the target's slot keeps its box. Inactive tabs resize with their slot.
fn others_keep_rects(target: &TileSlot, before: &TileLayout, after: &TileLayout) -> bool {
    before.tiles.iter().all(|(id, rect)| {
        target.contains(id)
            || after
                .tiles
                .get(id)
                .is_some_and(|moved| matches(*rect, *moved))
    })
}

/// Everything a plan reads. `before` is the layout of `root` at `space`.
struct Planner<'a> {
    root: &'a TileNode,
    inserted_id: &'a str,
    target_id: &'a str,
    space: PlanSpace,
    options: &'a TileLayoutOptions,
    before: &'a TileLayout,
}

impl Planner<'_> {
    fn finish(
        &self,
        planned: Result<(LayoutRect, LayoutRect, Option<InsertionShares>), PlacementBlock>,
    ) -> InsertionPlan {
        match planned {
            Ok((rect, target_rect, shares)) => InsertionPlan::Valid {
                rect,
                target_rect,
                shares,
            },
            Err(reason) => InsertionPlan::Blocked {
                reason,
                rect: self
                    .before
                    .tiles
                    .get(self.target_id)
                    .copied()
                    .unwrap_or_else(|| LayoutRect::from_size(self.space.size)),
            },
        }
    }

    fn target(&self) -> Result<(&TileSlot, LayoutRect), PlacementBlock> {
        let location = self.root.find_slot(self.target_id);
        let rect = self.before.tiles.get(self.target_id);
        match (location, rect) {
            (Some(location), Some(rect)) if self.root.find_slot(self.inserted_id).is_none() => {
                Ok((location.slot, *rect))
            }
            _ => Err(PlacementBlock::Unavailable),
        }
    }

    fn preserve(&self, side: DockSide) -> InsertionPlan {
        let plan = || {
            let (slot, target) = self.target()?;
            let dir = side.axis();
            let cross = side.cross_axis();
            let new_minimum = self.options.minimum_of(self.inserted_id);
            let target_minimum = minimum_size(&TileNode::Slot(slot.clone()), self.options);
            let available = target.length(dir) - self.options.gap_px;
            let too_small = available < target_minimum.along(dir) + new_minimum.along(dir)
                || target.length(cross) < target_minimum.along(cross).max(new_minimum.along(cross));
            if too_small {
                return Err(PlacementBlock::TooSmall);
            }
            // In a same-direction parent the new gap comes out of the target alone.
            let px_per_share = self
                .root
                .find_slot(self.target_id)
                .filter(|location| location.parent.is_some_and(|parent| parent.dir == dir))
                .and_then(|location| self.before.split_spaces.get(location.parent_path()))
                .map_or(available / (UNIT_SHARE * EVEN_SPLIT_PARTS), |space| {
                    space.share_space_px / space.total_share
                });
            if px_per_share.is_nan() || px_per_share <= 0.0 {
                return Err(PlacementBlock::TooSmall);
            }
            // Start even, then satisfy both minimums within the target's own pixels.
            let target_px = (available / EVEN_SPLIT_PARTS)
                .min(available - new_minimum.along(dir))
                .max(target_minimum.along(dir));
            let shares = InsertionShares {
                target: target_px / px_per_share,
                inserted: (available - target_px) / px_per_share,
            };
            let next = insert_tile(
                self.root,
                self.inserted_id,
                self.target_id,
                DropZone::Side(side),
                Some(shares),
            );
            let after = compute_tile_layout(Some(&next), self.space.size, self.options);
            let (placed, remaining) = self.placed(&after)?;
            if !fits(placed, new_minimum) || !fits(remaining, target_minimum) {
                return Err(PlacementBlock::TooSmall);
            }
            if !others_keep_rects(slot, self.before, &after) {
                return Err(PlacementBlock::WouldResize);
            }
            Ok((placed, remaining, Some(shares)))
        };
        self.finish(plan())
    }

    fn placed(&self, after: &TileLayout) -> Result<(LayoutRect, LayoutRect), PlacementBlock> {
        match (
            after.tiles.get(self.inserted_id),
            after.tiles.get(self.target_id),
        ) {
            (Some(placed), Some(remaining)) => Ok((*placed, *remaining)),
            _ => Err(PlacementBlock::Unavailable),
        }
    }

    fn reflow(&self, side: DockSide) -> InsertionPlan {
        let plan = || {
            self.target()?;
            let zone = DropZone::Side(side);
            let next = insert_tile(self.root, self.inserted_id, self.target_id, zone, None);
            let size = self
                .space
                .fit(&next, self.options)
                .ok_or(PlacementBlock::TooSmall)?;
            let (placed, remaining) =
                self.placed(&compute_tile_layout(Some(&next), size, self.options))?;
            Ok((placed, remaining, None))
        };
        self.finish(plan())
    }

    fn tab(&self, mode: PlacementMode) -> InsertionPlan {
        let plan = || {
            let (slot, _) = self.target()?;
            let next = insert_tile(
                self.root,
                self.inserted_id,
                self.target_id,
                DropZone::Center,
                None,
            );
            let size = self
                .space
                .fit(&next, self.options)
                .ok_or(PlacementBlock::TooSmall)?;
            let after = compute_tile_layout(Some(&next), size, self.options);
            let (placed, _) = self.placed(&after)?;
            if !fits(placed, self.options.minimum_of(self.inserted_id)) {
                return Err(PlacementBlock::TooSmall);
            }
            if mode == PlacementMode::Preserve && !others_keep_rects(slot, self.before, &after) {
                return Err(PlacementBlock::WouldResize);
            }
            Ok((placed, placed, None))
        };
        self.finish(plan())
    }

    fn zone(&self, zone: DropZone, mode: PlacementMode) -> InsertionPlan {
        let folded = self
            .before
            .slot_of(self.target_id)
            .filter(|slot| slot.collapsed);
        if let Some(slot) = folded {
            return InsertionPlan::Blocked {
                reason: PlacementBlock::TargetCollapsed,
                rect: slot.rect,
            };
        }
        match (zone, mode) {
            (DropZone::Center, _) => self.tab(mode),
            (DropZone::Side(side), PlacementMode::Preserve) => self.preserve(side),
            (DropZone::Side(side), PlacementMode::Reflow) => self.reflow(side),
        }
    }
}

/// Plans adding a tile at `zone` of `target_id`, on the tree and size the placement will edit.
pub fn plan_placement(
    root: &TileNode,
    inserted_id: &str,
    target_id: &str,
    zone: DropZone,
    mode: PlacementMode,
    space: PlanSpace,
    options: &TileLayoutOptions,
) -> InsertionPlan {
    let before = compute_tile_layout(Some(root), space.size, options);
    Planner {
        root,
        inserted_id,
        target_id,
        space,
        options,
        before: &before,
    }
    .zone(zone, mode)
}

/// The tree with `moved_id` merged into the target's slot, when that changes it and fits.
pub fn plan_tab_merge(
    root: &TileNode,
    moved_id: &str,
    target_id: &str,
    space: PlanSpace,
    options: &TileLayoutOptions,
) -> Option<TileNode> {
    let next = add_to_tabs(root, moved_id, target_id);
    (next != *root && space.fit(&next, options).is_some()).then_some(next)
}

#[derive(Clone, Debug, PartialEq)]
pub struct MovePlan {
    pub rect: LayoutRect,
    pub target_rect: LayoutRect,
    pub next: TileNode,
}

/// The rendered result of a dock or swap. `None` when it has no effect or does not fit.
pub fn plan_move(
    root: &TileNode,
    moved_id: &str,
    target_id: &str,
    zone: DropZone,
    space: PlanSpace,
    options: &TileLayoutOptions,
) -> Option<MovePlan> {
    let source = root.find_slot(moved_id)?;
    let target = root.find_slot(target_id)?;
    let same_slot = source.path == target.path;
    let next = match zone {
        DropZone::Center if same_slot => return None,
        // The center swaps with what the target shows: its active tab.
        DropZone::Center => swap_tiles(root, moved_id, target.slot.key()),
        DropZone::Side(_) if same_slot && !source.slot.is_group() => return None,
        DropZone::Side(side) => dock(root, moved_id, target_id, side, None),
    };
    let size = space.fit(&next, options)?;
    let after = compute_tile_layout(Some(&next), size, options);
    Some(MovePlan {
        rect: *after.tiles.get(moved_id)?,
        target_rect: *after.tiles.get(target_id)?,
        next,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct TileHit {
    /// The hit slot's active tab.
    pub target_id: String,
    pub zone: DropZone,
    pub rect: LayoutRect,
}

/// The slot and zone under a workspace point. `exclude` is never a target.
pub fn tile_hit_at(
    layout: &TileLayout,
    x: f64,
    y: f64,
    zones: &[DropZone],
    exclude: Option<&str>,
) -> Option<TileHit> {
    let entry = layout.slots.iter().find(|entry| {
        let rect = entry.rect;
        exclude != Some(entry.slot.key())
            && rect.width > 0.0
            && rect.height > 0.0
            && rect.contains(x, y)
    })?;
    let rect = entry.rect;
    let zone = drop_zone_at(zones, (x - rect.x) / rect.width, (y - rect.y) / rect.height)?;
    Some(TileHit {
        target_id: entry.slot.key().to_owned(),
        zone,
        rect,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacementTarget {
    pub hit: TileHit,
    pub plan: InsertionPlan,
    /// Zones of the hit slot that would accept the tile, in input order.
    pub available: Vec<DropZone>,
}

/// Hit-tests shown slots, then plans every zone on the tree and size `prepare` returns.
#[expect(
    clippy::too_many_arguments,
    reason = "each input is an independent planning fact"
)]
pub fn plan_placement_at(
    root: &TileNode,
    inserted_id: &str,
    space: PlanSpace,
    options: &TileLayoutOptions,
    point: (f64, f64),
    zones: &[DropZone],
    mode: PlacementMode,
    prepare: impl FnOnce(&str) -> (TileNode, TileSize),
) -> Option<PlacementTarget> {
    let shown = compute_tile_layout(Some(root), space.size, options);
    let hit = tile_hit_at(&shown, point.0, point.1, zones, None)?;
    let (edit_root, size) = prepare(&hit.target_id);
    let before = compute_tile_layout(Some(&edit_root), size, options);
    let planner = Planner {
        root: &edit_root,
        inserted_id,
        target_id: &hit.target_id,
        space: PlanSpace { size, ..space },
        options,
        before: &before,
    };
    let plan = planner.zone(hit.zone, mode);
    let available = zones
        .iter()
        .copied()
        .filter(|&zone| {
            if zone == hit.zone {
                plan.is_valid()
            } else {
                planner.zone(zone, mode).is_valid()
            }
        })
        .collect();
    Some(PlacementTarget {
        plan,
        available,
        hit,
    })
}
