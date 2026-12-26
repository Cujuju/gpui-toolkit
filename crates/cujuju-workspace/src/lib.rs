//! Workspace layout decisions independent of window and rendering state.

pub mod dock;
mod tab_strip;
pub mod tiling;

pub use tab_strip::{TabFold, TabWidths, plan_tab_fold};
