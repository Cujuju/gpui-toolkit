//! What a host configures and hears from a [`TilingWorkspace`](super::TilingWorkspace).
use cujuju_workspace::tiling::{
    AlignLayout, DEFAULT_COLLAPSED_PX, DEFAULT_GAP_PX, DropZone, PlacementMode, TileSize,
};
use gpui::{AnyElement, App, Pixels, Point, Rgba, ScrollHandle, SharedString, Window};
use std::rc::Rc;

/// A header plus one readable line of content.
pub const DEFAULT_MIN_TILE_PX: f64 = 120.0;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum VerticalResize {
    /// Column dividers trade height between their two sides.
    #[default]
    Share,
    /// Column dividers move everything below them and change the workspace height.
    Push,
}

/// How thick a folded slot stays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CollapseStrips {
    /// Height in a column.
    pub bar_px: f64,
    /// Width in a row.
    pub strip_px: f64,
}

impl Default for CollapseStrips {
    fn default() -> Self {
        Self {
            bar_px: DEFAULT_COLLAPSED_PX,
            strip_px: DEFAULT_COLLAPSED_PX,
        }
    }
}

/// The tiles a center drop involves.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CenterDrop {
    pub moved_id: String,
    pub target_id: String,
}

/// A host's own center action.
pub trait CenterDropHandler {
    /// Why this drop cannot run; `None` enables it.
    fn disabled_reason(&self, _drop: &CenterDrop, _cx: &App) -> Option<SharedString> {
        None
    }
    fn run(&self, drop: &CenterDrop, window: &mut Window, cx: &mut App);
}

#[derive(Clone)]
pub enum CenterActionKind {
    Swap,
    Tab,
    Custom(Rc<dyn CenterDropHandler>),
}

/// One choice offered by a center drop. A lone action runs at once; several open a menu.
#[derive(Clone)]
pub struct CenterAction {
    pub label: SharedString,
    pub icon: Option<SharedString>,
    pub kind: CenterActionKind,
}

impl CenterAction {
    pub fn swap() -> Self {
        Self::new("Swap", CenterActionKind::Swap)
    }
    pub fn tab() -> Self {
        Self::new("Tab", CenterActionKind::Tab)
    }
    pub fn new(label: impl Into<SharedString>, kind: CenterActionKind) -> Self {
        Self {
            label: label.into(),
            icon: None,
            kind,
        }
    }
}

/// The drop a release would apply.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TileDrop {
    pub target_id: String,
    pub zone: DropZone,
    /// The pointer is on the target's tab header, so the tile joins as a tab.
    pub tab: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TileRelease {
    pub id: String,
    pub drop: Option<TileDrop>,
    /// Window coordinates; outside the viewport when the pointer left the window.
    pub position: Point<Pixels>,
    pub outside: bool,
}

/// Runs before a release applies. Returning `true` means the host handled the drop.
pub type ReleaseHook = Rc<dyn Fn(&TileRelease, &mut Window, &mut App) -> bool>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DragPhase {
    Start,
    /// The pointer left the window.
    Outside,
    /// The pointer came back.
    Inside,
    /// Released or cancelled. Emitted before the release hook runs.
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TilingEvent {
    /// The user or a tile control changed the tree, or push mode's height.
    LayoutChanged,
    DragPhase(DragPhase),
    DragMoved {
        id: String,
        position: Point<Pixels>,
    },
    /// Released outside the window with [`TilingOptions::drop_outside`] on.
    DroppedOutside {
        id: String,
        position: Point<Pixels>,
    },
    /// Workspace UI over the tiles opened or closed, so hosts can hide native child views.
    OverlayChanged(bool),
    Placed {
        id: String,
    },
    PlacingCancelled {
        id: String,
    },
}

/// Colors a tile by id.
pub type TileColor = Rc<dyn Fn(&str) -> Rgba>;
/// Names a tile or tab by id.
pub type TileLabel = Rc<dyn Fn(&str) -> SharedString>;
type TileElement = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

#[derive(Clone)]
pub struct TilingOptions {
    /// Space between tiles. The divider's grab area may overhang a narrower gap.
    pub gap_px: f64,
    pub min_size: Rc<dyn Fn(&str) -> TileSize>,
    /// Grow taller than the given height when minimums need it; the owner scrolls.
    pub grow_height: bool,
    pub vertical_resize: VerticalResize,
    /// Push mode: the workspace never ends an edit shorter than this.
    pub min_height_px: f64,
    /// The scroll container around the workspace, for drag auto-scroll.
    pub scroller: Option<ScrollHandle>,
    pub tabs: bool,
    /// `None` offers Swap, and Tab when tabs are on.
    pub center_actions: Option<Vec<CenterAction>>,
    /// `None` turns folding off.
    pub collapse: Option<CollapseStrips>,
    /// Show the split's shares and lengths while a divider is dragged.
    pub readout: bool,
    pub tile_color: Option<TileColor>,
    /// Other layouts whose dividers a drag snaps to.
    pub align_with: Vec<AlignLayout>,
    pub placement: PlacementMode,
    pub keyboard_placement: bool,
    /// Names a tile for assistive technology and the placement layer.
    pub tile_label: TileLabel,
    /// Tiles may leave the window, so a lone tile can be dragged too.
    pub drop_outside: bool,
    pub on_release: Option<ReleaseHook>,
    /// Shown while the layout has no tiles.
    pub empty: Option<TileElement>,
}

impl Default for TilingOptions {
    fn default() -> Self {
        Self {
            gap_px: DEFAULT_GAP_PX,
            min_size: Rc::new(|_| TileSize {
                width: DEFAULT_MIN_TILE_PX,
                height: DEFAULT_MIN_TILE_PX,
            }),
            grow_height: false,
            vertical_resize: VerticalResize::default(),
            min_height_px: 0.0,
            scroller: None,
            tabs: false,
            center_actions: None,
            collapse: None,
            readout: false,
            tile_color: None,
            align_with: Vec::new(),
            placement: PlacementMode::default(),
            keyboard_placement: false,
            tile_label: Rc::new(|id| id.to_owned().into()),
            drop_outside: false,
            on_release: None,
            empty: None,
        }
    }
}

impl TilingOptions {
    pub(super) fn pushes(&self) -> bool {
        self.vertical_resize == VerticalResize::Push
    }

    pub(super) fn center_actions(&self) -> Vec<CenterAction> {
        self.center_actions.clone().unwrap_or_else(|| {
            let mut actions = vec![CenterAction::swap()];
            if self.tabs {
                actions.push(CenterAction::tab());
            }
            actions
        })
    }
}
