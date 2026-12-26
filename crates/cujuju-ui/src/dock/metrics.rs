//! Sizes shared by every part of a dock.
use crate::theme::Theme;
use gpui::{Pixels, Rgba, px};
use std::time::Duration;

/// How long a panel takes to open when the dock is animated.
pub(super) const OPEN_DURATION: Duration = Duration::from_millis(180);
/// The accent bar on an open rail button.
pub(super) const RAIL_MARKER: Pixels = px(2.);
/// One dash of the marker while the panel floats.
pub(super) const FLYOUT_MARKER_DASH: Pixels = px(4.);
pub(super) const COLUMN_WIDTH: Pixels = px(230.);
pub(super) const COLUMN_MIN_WIDTH: Pixels = px(cujuju_workspace::dock::FILL_COLUMN_MIN_PX as f32);
pub(super) const RADIUS: Pixels = px(4.);
pub(super) const BUTTON_RADIUS: Pixels = px(3.);
pub(super) const BADGE_DOT: Pixels = px(7.);
pub(super) const CRUMB_MAX_WIDTH: Pixels = px(180.);
/// A floating panel sized by its content stops here.
pub(super) const FLYOUT_MAX_WIDTH_FRACTION: f32 = 0.6;
/// The height limit until the dock has been laid out.
pub(super) const FLYOUT_FALLBACK_HEIGHT_FRACTION: f32 = 0.6;

const HOVER_TINT: f32 = 0.05;
const OPEN_TINT: f32 = 0.1;
const LEAF_SHADE: f32 = 0.18;
const BADGE_TINT: f32 = 0.07;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Density {
    #[default]
    Comfortable,
    Compact,
}

#[derive(Clone, Copy)]
pub(super) struct Metrics {
    pub header: Pixels,
    pub header_pad: Pixels,
    pub content_pad: Pixels,
    pub card_gap: Pixels,
    pub title: Pixels,
    pub rail: Pixels,
    pub splitter: Pixels,
    pub indent: Pixels,
    pub gap: Pixels,
    pub small_gap: Pixels,
    pub tiny_gap: Pixels,
    pub icon: Pixels,
    pub pin: Pixels,
    pub rail_pin: Pixels,
    pub button: Pixels,
    pub badge_text: Pixels,
    pub badge_pad: Pixels,
    pub badge_line: Pixels,
    pub rail_button_pad: Pixels,
    pub rail_label_max: Pixels,
}

const COMFORTABLE: Metrics = Metrics {
    header: px(26.),
    header_pad: px(8.),
    content_pad: px(8.),
    card_gap: px(8.),
    title: px(12.),
    rail: px(40.),
    splitter: px(7.),
    indent: px(14.),
    gap: px(5.),
    small_gap: px(4.),
    tiny_gap: px(2.),
    icon: px(12.),
    pin: px(13.),
    rail_pin: px(11.),
    button: px(20.),
    badge_text: px(10.),
    badge_pad: px(5.),
    badge_line: px(15.),
    rail_button_pad: px(9.),
    rail_label_max: px(190.),
};

const COMPACT: Metrics = Metrics {
    header: px(20.),
    header_pad: px(6.),
    content_pad: px(6.),
    card_gap: px(6.),
    title: px(11.),
    rail: px(32.),
    splitter: px(6.),
    indent: px(10.),
    gap: px(4.),
    small_gap: px(3.),
    tiny_gap: px(1.),
    icon: px(11.),
    pin: px(12.),
    rail_pin: px(10.),
    button: px(16.),
    badge_text: px(9.),
    badge_pad: px(4.),
    badge_line: px(13.),
    rail_button_pad: px(6.),
    rail_label_max: px(150.),
};

impl Density {
    pub(super) fn metrics(self) -> Metrics {
        match self {
            Self::Comfortable => COMFORTABLE,
            Self::Compact => COMPACT,
        }
    }
}

/// Header surfaces, mixed from the theme so a host palette carries over.
#[derive(Clone, Copy)]
pub(super) struct Surfaces {
    pub header: Rgba,
    pub hover: Rgba,
    pub open: Rgba,
    pub leaf: Rgba,
    pub count: Rgba,
}

impl Surfaces {
    pub fn of(theme: Theme) -> Self {
        Self {
            header: theme.surface_2,
            hover: theme.surface_2.blend(theme.text.opacity(HOVER_TINT)),
            open: theme.surface_2.blend(theme.accent.opacity(OPEN_TINT)),
            leaf: theme.surface.blend(theme.bg.opacity(LEAF_SHADE)),
            count: theme.text.opacity(BADGE_TINT),
        }
    }
}
