//! What a host declares about a dock and its panels.

use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Orientation {
    /// Headers stack, and each panel discloses its content below its header.
    #[default]
    Vertical,
    /// Panels are columns, opened from a rail of buttons.
    Horizontal,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RailSide {
    #[default]
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DockMode {
    /// Panels take their own size and leave the rest empty.
    #[default]
    Natural,
    /// Open panels share the whole dock.
    Fill,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenPolicy {
    /// Opening a panel closes the others, except pinned panels and leaves.
    #[default]
    Single,
    Multi,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenPlacement {
    #[default]
    InOrder,
    /// An opened panel moves to the end of the order.
    Append,
}

/// What the rail does with buttons that do not fit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RailOverflow {
    #[default]
    Menu,
    /// The rail scrolls, by dragging it or with the wheel.
    Pan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DockOptions {
    pub orientation: Orientation,
    pub rail_side: RailSide,
    pub mode: DockMode,
    pub policy: OpenPolicy,
    pub open_placement: OpenPlacement,
    pub rail_overflow: RailOverflow,
    /// Unpinned open panels float over the dock instead of taking space.
    pub auto_hide: bool,
    /// Pinned columns sit before the rail. `None` follows `auto_hide`.
    pub rail_divider: Option<bool>,
    pub hover_to_open: bool,
    /// `None` keeps [`super::HOVER_OPEN_DELAY`].
    pub hover_open_delay: Option<Duration>,
    /// Most panels open at once. Pinned panels and leaves are never evicted.
    pub max_open: Option<usize>,
    pub reorderable: bool,
    pub resizable: bool,
}

impl Default for DockOptions {
    fn default() -> Self {
        Self {
            orientation: Orientation::default(),
            rail_side: RailSide::default(),
            mode: DockMode::default(),
            policy: OpenPolicy::default(),
            open_placement: OpenPlacement::default(),
            rail_overflow: RailOverflow::default(),
            auto_hide: false,
            rail_divider: None,
            hover_to_open: false,
            hover_open_delay: None,
            max_open: None,
            reorderable: true,
            resizable: true,
        }
    }
}

impl DockOptions {
    pub fn horizontal(&self) -> bool {
        self.orientation == Orientation::Horizontal
    }

    pub fn has_rail_divider(&self) -> bool {
        self.horizontal() && self.rail_divider.unwrap_or(self.auto_hide)
    }
}

/// A panel's first size along the dock's axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DefaultSize {
    Px(f64),
    /// Measured from the content at first open, then kept.
    Content,
}

/// Set on a panel the host opens and closes itself, such as a detail pane.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LeafSpec {
    /// The leaf is open only while this panel or leaf is.
    pub parent: Option<String>,
    /// Whether the host wants the leaf open.
    pub open: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PanelSpec {
    pub id: String,
    /// `None` for a panel the user opens and closes.
    pub leaf: Option<LeafSpec>,
    pub default_open: bool,
    pub pinnable: bool,
    /// `None` shows a close button on columns and leaves only.
    pub closable: Option<bool>,
    pub min_size: Option<f64>,
    /// Takes the space other open panels leave in [`DockMode::Fill`].
    pub grow: bool,
    /// Never larger than its content. An explicit size becomes a ceiling.
    pub shrink_to_content: bool,
    pub default_size: Option<DefaultSize>,
}

impl PanelSpec {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            leaf: None,
            default_open: false,
            pinnable: true,
            closable: None,
            min_size: None,
            grow: false,
            shrink_to_content: false,
            default_size: None,
        }
    }

    pub fn leaf(id: impl Into<String>, leaf: LeafSpec) -> Self {
        Self {
            leaf: Some(leaf),
            pinnable: false,
            ..Self::new(id)
        }
    }
}
