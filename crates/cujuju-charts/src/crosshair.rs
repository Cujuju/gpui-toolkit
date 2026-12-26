// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten in Rust. See ../UPSTREAM.md.
//! The crosshair: which bar and price the pointer is on.

use crate::plot_list::{Plot, TimeIndex};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CrosshairMode {
    /// Follows the pointer vertically.
    Normal,
    /// Snaps to the close of the bar.
    #[default]
    Magnet,
    /// Snaps to the nearest of open, high, low and close.
    MagnetOhlc,
}

impl CrosshairMode {
    pub(crate) fn snap_plots(self) -> &'static [Plot] {
        match self {
            Self::Normal => &[],
            Self::Magnet => &[Plot::Close],
            Self::MagnetOhlc => &[Plot::Open, Plot::High, Plot::Low, Plot::Close],
        }
    }
}

/// Where the crosshair is drawn, and what it points at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crosshair {
    pub pane: usize,
    pub index: TimeIndex,
    pub x: f64,
    /// Price and its coordinate, when the pane has any data.
    pub price: Option<CrosshairPrice>,
    /// Pointer position, kept to follow the pointer when the view moves.
    pub(crate) origin: (f64, f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrosshairPrice {
    pub price: f64,
    pub y: f64,
}
