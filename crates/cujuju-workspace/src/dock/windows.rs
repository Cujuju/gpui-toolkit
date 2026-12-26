//! Where a detached panel's window opens.

use serde::Serialize;
use serde_json::Value;

/// A comfortable reading column. A detached panel is being given room.
pub const DEFAULT_WINDOW_WIDTH_PX: f64 = 520.0;
pub const DEFAULT_WINDOW_HEIGHT_PX: f64 = 680.0;
/// Smaller saved windows are a closing window's leftovers, not a choice.
pub const MIN_WINDOW_PX: f64 = 160.0;
/// How much of a restored window must be on a display, so its title bar can be grabbed.
const REACHABLE_WIDTH_PX: f64 = 80.0;
const REACHABLE_HEIGHT_PX: f64 = 32.0;
pub const WINDOW_GEOMETRY_VERSION: u64 = 1;

/// A window's place on the desktop. Serializes as the saved form.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct WindowGeometry {
    version: u64,
    pub width: f64,
    pub height: f64,
    /// Negative left of or above the main display.
    pub left: f64,
    pub top: f64,
}

impl WindowGeometry {
    /// `None` for a size no usable window has.
    pub fn new(left: f64, top: f64, width: f64, height: f64) -> Option<Self> {
        let finite = [left, top, width, height].into_iter().all(f64::is_finite);
        (finite && width >= MIN_WINDOW_PX && height >= MIN_WINDOW_PX).then_some(Self {
            version: WINDOW_GEOMETRY_VERSION,
            width,
            height,
            left,
            top,
        })
    }

    pub fn from_saved(saved: &Value) -> Option<Self> {
        let number = |key: &str| saved.get(key).and_then(Value::as_f64);
        if number("version")? != WINDOW_GEOMETRY_VERSION as f64 {
            return None;
        }
        Self::new(
            number("left")?,
            number("top")?,
            number("width")?,
            number("height")?,
        )
    }

    /// The default size, centered on the window the panel leaves.
    pub fn centered_on(owner: &Self) -> Self {
        Self {
            version: WINDOW_GEOMETRY_VERSION,
            width: DEFAULT_WINDOW_WIDTH_PX,
            height: DEFAULT_WINDOW_HEIGHT_PX,
            left: (owner.left + (owner.width - DEFAULT_WINDOW_WIDTH_PX) / 2.0).round(),
            top: (owner.top + (owner.height - DEFAULT_WINDOW_HEIGHT_PX) / 2.0).round(),
        }
    }

    /// Moved inside the display `[left, top, width, height]`, title bar first when it is too big.
    pub fn within(&self, [left, top, width, height]: [f64; 4]) -> Self {
        Self {
            left: self.left.min(left + width - self.width).max(left),
            top: self.top.min(top + height - self.height).max(top),
            ..*self
        }
    }

    /// The title bar can be reached on the display `[left, top, width, height]`.
    fn is_reachable(&self, [left, top, width, height]: [f64; 4]) -> bool {
        let across = (self.left + self.width).min(left + width) - self.left.max(left);
        let title_bar_visible = self.top >= top && self.top + REACHABLE_HEIGHT_PX <= top + height;
        across >= REACHABLE_WIDTH_PX && title_bar_visible
    }

    /// Finds the display that shows this window, and where it opens there. `None` when no display
    /// reaches its title bar. Displays with the same coordinates resolve to `preferred`.
    ///
    /// Windows places a window only on the display that holds its center, so a center off every
    /// display moves onto the one with the title bar.
    pub fn resolve(
        &self,
        displays: &[[f64; 4]],
        preferred: Option<usize>,
    ) -> Option<(usize, Self)> {
        let order = || {
            let others = (0..displays.len()).filter(move |index| Some(*index) != preferred);
            preferred.into_iter().chain(others)
        };
        let reachable = |index: usize| displays.get(index).is_some_and(|d| self.is_reachable(*d));
        let shown = order().find(|index| reachable(*index))?;
        let center = [self.left + self.width / 2.0, self.top + self.height / 2.0];
        let centered = order().find(|index| {
            displays
                .get(*index)
                .is_some_and(|[left, top, width, height]| {
                    (*left..left + width).contains(&center[0])
                        && (*top..top + height).contains(&center[1])
                })
        });
        if let Some(index) = centered {
            return Some((index, *self));
        }
        let [left, top, width, height] = displays[shown];
        // One pixel in from the far edges, which belong to the next display.
        let x = center[0].clamp(left, left + width - 1.0);
        let y = center[1].clamp(top, top + height - 1.0);
        let moved = Self {
            left: self.left + x - center[0],
            top: self.top + y - center[1],
            ..*self
        };
        // Raising a window taller than the display can hide its title bar.
        moved
            .is_reachable(displays[shown])
            .then_some((shown, moved))
    }
}
