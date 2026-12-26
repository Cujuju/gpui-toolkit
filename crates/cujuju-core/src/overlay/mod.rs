//! Placement and pointer timing for floating surfaces, in window pixels.

mod hover;
mod keys;
mod placement;
mod submenu;

pub use hover::{HoverIntent, HoverRules};
pub use keys::{HeldKeys, KeyPress};
pub use placement::{
    CursorPlacement, Placement, PopoverPlacement, Rect, TooltipPlacement, place_at_point,
    place_beside_anchor, place_submenu, submenu_max_height,
};
pub use submenu::{PointerSample, SubmenuHover};
