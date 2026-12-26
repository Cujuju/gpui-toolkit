//! Tiling layout model. Pure data and geometry; rendering lives in `cujuju-ui`.

mod collapse;
mod edits;
mod geometry;
mod gesture;
mod layout;
mod minimap;
mod plan;
mod push;
mod repair;
mod resize;
mod saved;
mod tree;
mod workspace;

pub use collapse::{
    CollapseBlock, CollapsePermission, can_collapse, can_collapse_alone, can_expand_alone,
    collapse_slot_alone, collapsed_indices, expand_slot_alone, expand_slots, set_slot_collapsed,
    share_holders, view_shares,
};
pub use edits::{
    add_to_tabs, append_tile, dock, insert_tile, move_tab, remove_tile, resize_split,
    set_active_tab, swap_tiles,
};
pub use geometry::{LayoutRect, TileSize};
pub use gesture::{
    AUTO_SCROLL_MAX_FRAME, DOCK_THRESHOLD_PX, TAB_REORDER_THRESHOLD_PX, TabSpan,
    edge_overlap_target, midpoint_target, scroll_speed,
};
pub use layout::{
    DEFAULT_COLLAPSED_PX, DEFAULT_GAP_PX, DraftShares, LayoutHandle, LayoutSlot, Peek, SplitSpace,
    TileLayout, TileLayoutOptions, compute_tile_layout, minimum_size,
};
pub use minimap::minimap_slot_rects;
pub use plan::{
    InsertionPlan, MovePlan, PlacementBlock, PlacementMode, PlacementTarget, PlanSpace,
    RECT_TOLERANCE_PX, TileHit, plan_move, plan_placement, plan_placement_at, plan_tab_merge,
    tile_hit_at,
};
pub use push::{
    PUSH_KEY_STEP_PX, PUSH_MIN_TILE_PX, PushTarget, PushedLayout, can_push_collapse,
    equalized_push, push_edit_start, pushed_collapse, pushed_layout,
};
pub use repair::{SavedNode, SavedSlotState, normalize};
pub use resize::{
    AlignLayout, GUIDE_SNAP_PX, RESIZE_KEY_STEPS, RESIZE_STEP_RATIO, ResizeGuide, ResizeSnap,
    equalized_shares, nearest_guide, percent_tenths, readout_tenths, resize_guides, resized_shares,
};
pub use saved::{load_tree, save_tree};
pub use tree::{
    CollapseEdge, DOCK_EDGE_SHARE, DockSide, DropZone, InsertionShares, MIN_SHARE_RATIO,
    SlotLocation, SplitDir, TileCollapse, TileNode, TileSlot, TileSplit, canonicalize,
    drop_zone_at,
};
pub use workspace::{TreeEdit, WorkspaceGeometry};
