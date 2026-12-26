// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten for GPUI. See ../../cujuju-charts/UPSTREAM.md.
//! Colours and fonts. Defaults are upstream's.

use cujuju_charts::Color;
use gpui::{Font, Hsla, font, rgb, rgba};

#[derive(Clone, Debug)]
pub struct ChartTheme {
    pub font: Font,
    pub background: Hsla,
    pub text: Hsla,
    pub grid: Hsla,
    pub axis_border: Hsla,
    pub separator: Hsla,
    pub crosshair: Hsla,
    pub crosshair_label: Hsla,
}

impl Default for ChartTheme {
    fn default() -> Self {
        Self {
            font: font(".SystemUIFont"),
            background: rgb(0xffffff).into(),
            text: rgb(0x191919).into(),
            grid: rgb(0xd6dcde).into(),
            axis_border: rgb(0x2b2b43).into(),
            separator: rgb(0xe0e3eb).into(),
            crosshair: rgb(0x9598a1).into(),
            crosshair_label: rgb(0x131722).into(),
        }
    }
}

/// How one series looks. A colour on an item wins over these.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeriesStyle {
    /// Lines, columns and rising candles.
    pub color: Hsla,
    pub falling: Hsla,
    pub line_width: f32,
    /// Shows the newest value on the axis, with a dashed line across the pane.
    pub last_value: bool,
}

impl SeriesStyle {
    pub fn candles() -> Self {
        Self {
            color: rgb(0x26a69a).into(),
            falling: rgb(0xef5350).into(),
            ..Self::single(rgb(0x26a69a).into())
        }
    }

    /// One colour for a line or columns.
    pub fn single(color: Hsla) -> Self {
        Self {
            color,
            falling: color,
            line_width: 3.0,
            last_value: true,
        }
    }
}

pub(crate) fn item_color(color: Color) -> Hsla {
    rgba(color.0).into()
}
