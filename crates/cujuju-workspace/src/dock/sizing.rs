//! How open panels share the dock, and how wide a flyout is.

use super::spec::{DockMode, Orientation};
use super::state::DockState;

/// Room for a number to gain a digit after its column is measured.
pub const CONTENT_SLACK_DIGITS: f64 = 1.0;
/// A measured column never takes more of the dock than this.
pub const CONTENT_MAX_GROUP_FRACTION: f64 = 0.4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FlexBasis {
    /// Sizes from the content.
    Content,
    /// The theme's default column width.
    DefaultColumn,
    Px(f64),
}

/// How one open panel sizes along the dock's axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MemberFlex {
    pub grow: bool,
    pub shrink: bool,
    pub basis: FlexBasis,
    pub max_px: Option<f64>,
}

impl MemberFlex {
    fn fixed(basis: FlexBasis) -> Self {
        Self {
            grow: false,
            shrink: false,
            basis,
            max_px: None,
        }
    }

    fn growing(px: f64) -> Self {
        Self {
            grow: true,
            shrink: true,
            ..Self::fixed(FlexBasis::Px(px))
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FlyoutWidth {
    /// The width the panel takes when docked. `None` is the theme's default column.
    Column(Option<f64>),
    /// As wide as its content, and at least as wide as the dock.
    ContentAtLeastDock,
}

impl DockState {
    pub fn member_flex(&self, id: &str) -> MemberFlex {
        let size = self.size_of(id);
        let fill = self.options.mode == DockMode::Fill;
        let spec = self.spec(id);
        if spec.is_some_and(|spec| spec.shrink_to_content) {
            return MemberFlex {
                shrink: true,
                max_px: size,
                ..MemberFlex::fixed(FlexBasis::Content)
            };
        }
        let partition = self.partition();
        let grows = |id: &str| self.spec(id).is_some_and(|spec| spec.grow);
        let declared = partition.sequence().any(grows);
        match size {
            Some(px) => {
                let trailing = partition.sequence().last() == Some(id);
                if fill && (grows(id) || (!declared && trailing)) {
                    MemberFlex::growing(px)
                } else {
                    MemberFlex::fixed(FlexBasis::Px(px))
                }
            }
            None if fill && declared && !grows(id) => MemberFlex::fixed(FlexBasis::Content),
            None if fill => MemberFlex::growing(0.0),
            None if self.options.horizontal() => MemberFlex::fixed(FlexBasis::DefaultColumn),
            None => MemberFlex::fixed(FlexBasis::Content),
        }
    }

    pub fn flyout_width(&self, id: &str) -> FlyoutWidth {
        match self.options.orientation {
            Orientation::Horizontal => FlyoutWidth::Column(self.size_of(id)),
            // A vertical size is a height, so it says nothing about width.
            Orientation::Vertical => FlyoutWidth::ContentAtLeastDock,
        }
    }
}

/// The size a [`super::DefaultSize::Content`] panel keeps, or `None` when nothing was measured.
///
/// `slack_px` is zero for heights, which do not grow when a number gains a digit.
pub fn content_size(
    natural_px: f64,
    chrome_px: f64,
    slack_px: f64,
    min_px: f64,
    dock_px: f64,
) -> Option<f64> {
    if natural_px <= 0.0 {
        return None;
    }
    let max = if dock_px > 0.0 {
        dock_px * CONTENT_MAX_GROUP_FRACTION
    } else {
        f64::INFINITY
    };
    let wanted = natural_px + chrome_px.max(0.0) + slack_px;
    // The minimum wins in a dock too small for it.
    Some(wanted.min(max).max(min_px).round())
}
