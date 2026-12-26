//! Which rail buttons fit, and where focus moves between activators.

use super::state::DockState;

/// The rail never becomes only an overflow button.
pub const MIN_VISIBLE_RAIL_ITEMS: usize = 1;
/// Travel before a press on the rail pans it.
pub const RAIL_PAN_THRESHOLD_PX: f64 = 5.0;

/// How many leading buttons fit. The rest go in the overflow menu.
///
/// `more_px` is the overflow button's extent. Until it is measured, the tallest button stands in.
pub fn visible_rail_count(extents: &[f64], rail_px: f64, more_px: Option<f64>) -> usize {
    // Rounding up keeps a fraction of a pixel from deciding a fit.
    let total: f64 = extents.iter().map(|extent| extent.ceil()).sum();
    if rail_px <= 0.0 || total <= rail_px {
        return extents.len();
    }
    let tallest = || extents.iter().copied().fold(0.0, f64::max);
    let budget = (rail_px - more_px.unwrap_or_else(tallest).ceil()).max(0.0);
    let mut used = 0.0;
    let fitting = extents
        .iter()
        .take_while(|extent| {
            used += extent.ceil();
            used <= budget
        })
        .count();
    fitting.max(MIN_VISIBLE_RAIL_ITEMS)
}

/// The one rail button Tab reaches: the last focused, else the first open, else the first.
pub fn rail_tab_stop<'a>(
    visible: &[&'a str],
    focused: Option<&str>,
    state: &DockState,
) -> Option<&'a str> {
    let find = |matches: &dyn Fn(&str) -> bool| visible.iter().copied().find(|id| matches(id));
    find(&|id| Some(id) == focused)
        .or_else(|| find(&|id| state.is_open(id)))
        .or_else(|| visible.first().copied())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusMove {
    Next,
    Previous,
    First,
    Last,
}

impl DockState {
    /// The panel whose activator takes focus. Next and previous wrap.
    pub fn focus_target(&self, from: &str, step: FocusMove) -> Option<&str> {
        let ids: Vec<&str> = self.panel_ids().collect();
        let last = ids.len().checked_sub(1)?;
        let at = ids.iter().position(|id| *id == from);
        let index = match (step, at) {
            (FocusMove::First, _) | (FocusMove::Next, None) => 0,
            (FocusMove::Last, _) | (FocusMove::Previous, None | Some(0)) => last,
            (FocusMove::Next, Some(at)) => (at + 1) % ids.len(),
            (FocusMove::Previous, Some(at)) => at - 1,
        };
        Some(ids[index])
    }
}
