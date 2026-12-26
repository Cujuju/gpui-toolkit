//! Accordion dock model: which panels are open, where they paint and how they size.
//! Rendering, timers and native windows live in `cujuju-ui`.

mod auto_hide;
mod chain;
mod crumbs;
mod layout;
mod menu;
mod order;
mod rail;
mod settings;
mod sizing;
mod spec;
mod split;
mod state;
mod windows;

pub use auto_hide::{AutoHide, HOVER_LEAVE_GRACE, HOVER_OPEN_DELAY, HoverTimer, OpenCause};
pub use crumbs::{CRUMB_ELISION_THRESHOLD, CrumbRun, elide_crumbs};
pub use layout::{DOCK_LAYOUT_VERSION, DockLayout};
pub use menu::{PanelCommand, PanelMenuBlock, PanelMenuItem, panel_menu};
pub use order::RailPartition;
pub use rail::{
    FocusMove, MIN_VISIBLE_RAIL_ITEMS, RAIL_PAN_THRESHOLD_PX, rail_tab_stop, visible_rail_count,
};
pub use settings::DockSettings;
pub use sizing::{
    CONTENT_MAX_GROUP_FRACTION, CONTENT_SLACK_DIGITS, FlexBasis, FlyoutWidth, MemberFlex,
    content_size,
};
pub use spec::{
    DefaultSize, DockMode, DockOptions, LeafSpec, OpenPlacement, OpenPolicy, Orientation,
    PanelSpec, RailOverflow, RailSide,
};
pub use split::{
    COLLAPSE_OVERDRAG_PX, DEFAULT_MIN_SIZE_PX, FILL_COLUMN_MIN_PX, SPLIT_COARSE_STEP_PX,
    SPLIT_STEP_PX, SplitBounds, SplitNudge,
};
pub use state::{DockEvent, DockState, DuplicatePanel};
pub use windows::{
    DEFAULT_WINDOW_HEIGHT_PX, DEFAULT_WINDOW_WIDTH_PX, MIN_WINDOW_PX, WINDOW_GEOMETRY_VERSION,
    WindowGeometry,
};
