//! Sizes and boxes in workspace pixels, with access by split axis.

use super::tree::SplitDir;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TileSize {
    pub width: f64,
    pub height: f64,
}

impl TileSize {
    pub fn along(self, dir: SplitDir) -> f64 {
        match dir {
            SplitDir::Row => self.width,
            SplitDir::Column => self.height,
        }
    }

    pub(super) fn across(self, dir: SplitDir) -> f64 {
        match dir {
            SplitDir::Row => self.height,
            SplitDir::Column => self.width,
        }
    }

    pub(super) fn from_axes(dir: SplitDir, along: f64, across: f64) -> Self {
        match dir {
            SplitDir::Row => Self {
                width: along,
                height: across,
            },
            SplitDir::Column => Self {
                width: across,
                height: along,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LayoutRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl LayoutRect {
    pub fn from_size(size: TileSize) -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: size.width,
            height: size.height,
        }
    }

    pub fn size(self) -> TileSize {
        TileSize {
            width: self.width,
            height: self.height,
        }
    }

    pub fn start(self, dir: SplitDir) -> f64 {
        match dir {
            SplitDir::Row => self.x,
            SplitDir::Column => self.y,
        }
    }

    pub fn length(self, dir: SplitDir) -> f64 {
        self.size().along(dir)
    }

    /// The same box with a new position and length along one axis.
    pub(super) fn with_span(self, dir: SplitDir, start: f64, length: f64) -> Self {
        match dir {
            SplitDir::Row => Self {
                x: start,
                width: length,
                ..self
            },
            SplitDir::Column => Self {
                y: start,
                height: length,
                ..self
            },
        }
    }

    pub fn contains(self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.width && y >= self.y && y <= self.y + self.height
    }
}
