//! Chronological rows, bottom-relative pixels. The host retains the row contents.
mod layout;
mod motion;
mod paging;

pub use layout::{Align, Layout};
use paging::Paging;
pub use paging::{Direction, PageRequest};
use std::ops::Range;

const END_SLOP: f64 = 2.;
const HALF_PIXEL: f64 = 0.5;
const OVERSCAN_ROWS: usize = 4;
const PAGE_THRESHOLD: usize = 10;
const OLDER_RUNWAY: f64 = 3.;
const NEWER_RUNWAY: f64 = 6.;

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub overscan_px: Option<f64>,
    pub overscan: usize,
    pub end_padding: f64,
    pub runway_px: Option<f64>,
    pub threshold: usize,
    pub following: bool,
    pub has_older: bool,
    pub has_newer: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            overscan_px: None,
            overscan: OVERSCAN_ROWS,
            end_padding: 0.,
            runway_px: None,
            threshold: PAGE_THRESHOLD,
            following: false,
            has_older: false,
            has_newer: false,
        }
    }
}

struct Target {
    key: String,
    align: Align,
    held: bool,
}

#[derive(Default)]
pub struct Log {
    rows: Layout,
    options: Options,
    width: f64,
    height: f64,
    extent: f64,
    offset: f64,
    shift: f64,
    top_space: f64,
    bottom_space: f64,
    last_delta: f64,
    target: Option<Target>,
    motion: motion::Motion,
    paging: Paging,
}

impl Log {
    pub fn rows(&self) -> &Layout {
        &self.rows
    }
    pub fn set_following(&mut self, value: bool) {
        self.options.following = value;
    }
    pub fn options(&self) -> Options {
        self.options
    }
    pub fn viewport_height(&self) -> f64 {
        self.height
    }
    pub fn extent(&self) -> f64 {
        self.extent
    }
    pub fn offset(&self) -> f64 {
        self.offset
    }
    pub fn shift(&self) -> f64 {
        self.shift
    }
    pub fn last_scroll_delta(&self) -> f64 {
        self.last_delta
    }
    pub fn at_end(&self) -> bool {
        self.distance_from_bottom() <= END_SLOP
    }
    pub fn distance_from_bottom(&self) -> f64 {
        self.offset + self.shift - self.bottom_space
    }
    pub fn distance_from_top(&self) -> f64 {
        let d = self.extent - self.height - self.offset;
        if self.top_space > 0. || self.options.has_older {
            d.max(1.)
        } else {
            d.max(0.)
        }
    }

    fn base(&self) -> f64 {
        self.distance_from_bottom() - self.options.end_padding
    }
    pub fn start_of(&self, key: &str) -> Option<f64> {
        Some(self.rows.start(key)? + self.options.end_padding + self.bottom_space)
    }
    pub fn bottom_of(&self, key: &str) -> Option<f64> {
        Some(self.rows.start(key)? - self.base())
    }
    pub fn drawn(&self) -> Range<usize> {
        if self.height <= 0. {
            return 0..0;
        }
        let extra = self.options.overscan_px.unwrap_or(self.height).max(0.);
        self.rows.range(
            self.base() - extra,
            self.base() + self.height + extra,
            self.options.overscan,
        )
    }
    pub fn in_view_key(&self) -> Option<&str> {
        let i = self.rows.at(self.base())?;
        let key = self.rows.key(i)?;
        if self.bottom_of(key)? < -HALF_PIXEL
            && i > 0
            && self.bottom_of(self.rows.key(i - 1)?)? < self.height
        {
            self.rows.key(i - 1)
        } else {
            Some(key)
        }
    }
    pub fn holding(&self) -> Option<&str> {
        self.target
            .as_ref()
            .filter(|t| t.held)
            .map(|t| t.key.as_str())
    }
    pub fn release(&mut self) {
        self.target = None;
    }
    pub fn invalidate(&mut self) {
        self.rows.invalidate();
    }

    /// Zero-sized, hidden viewports retain the last anchors and positive measurements.
    pub fn resize(&mut self, width: f64, height: f64) {
        if !(width > 0. && height > 0.) || (width, height) == (self.width, self.height) {
            return;
        }
        if width != self.width {
            self.invalidate();
        }
        self.width = width;
        self.height = height;
        self.relayout(|_| true);
        self.paging.retry();
    }

    pub fn configure(&mut self, mut options: Options) {
        options.end_padding = options.end_padding.max(0.);
        self.relayout(|s| {
            s.options = options;
            true
        });
        self.paging.retry();
    }
    pub fn replace(&mut self, rows: impl IntoIterator<Item = (String, f64)>) {
        self.relayout(|s| {
            s.rows.replace(rows);
            true
        });
    }
    pub fn measure<'a>(&mut self, heights: impl IntoIterator<Item = (&'a str, f64)>) {
        self.relayout(|s| s.rows.measure(heights));
    }

    fn align(&self, t: &Target) -> Option<f64> {
        self.rows.align(
            &t.key,
            t.align,
            self.distance_from_bottom(),
            self.height,
            self.options.end_padding,
        )
    }
    fn navigate(&mut self, key: &str, align: Align, held: bool) -> bool {
        let target = Target {
            key: key.to_owned(),
            align,
            held,
        };
        let Some(y) = self.align(&target) else {
            return false;
        };
        self.target = (held || !self.rows.measured(key) || self.height == 0.).then_some(target);
        self.commit(y);
        self.paging.retry();
        true
    }
    pub fn scroll_to_key(&mut self, key: &str, align: Align) -> bool {
        self.navigate(key, align, false)
    }
    pub fn hold_row(&mut self, key: &str, align: Align) -> bool {
        self.release();
        self.navigate(key, align, true)
    }
    pub fn scroll_to_bottom(&mut self) {
        self.release();
        self.commit(0.);
        self.paging.retry();
    }

    fn relayout(&mut self, change: impl FnOnce(&mut Self) -> bool) {
        let old = self.distance_from_bottom();
        let following = self.options.following;
        let edge = self.base() + if following { 0. } else { self.height };
        let pins = self.rows.capture(edge, self.base());
        let changed = change(self);
        let mut navigation = None;
        if let Some(t) = &self.target {
            navigation = self.align(t);
            if navigation.is_none() || (!t.held && self.rows.measured(&t.key) && self.height > 0.) {
                self.release();
            }
        }
        if !changed && navigation.is_none() {
            return;
        }
        let reading = !self.options.following && navigation.is_none();
        let desired = navigation.unwrap_or_else(|| {
            if self.options.following {
                if self.is_scrolling() {
                    return old;
                }
                if old <= END_SLOP {
                    return 0.;
                }
            }
            pins.iter()
                .find_map(|(key, rel)| Some(self.rows.start(key)? - rel + self.options.end_padding))
                .unwrap_or(0.)
        });
        if self.is_scrolling() {
            let delta = desired - old;
            if reading && (self.bottom_space > 0. || (delta < 0. && self.options.has_newer)) {
                self.bottom_space = (self.bottom_space - delta).max(0.);
            }
            self.shift = desired + self.bottom_space - self.offset;
        } else {
            self.commit(desired);
        }
    }

    fn commit(&mut self, desired: f64) {
        let runway = |present, viewports| {
            if present {
                self.options
                    .runway_px
                    .unwrap_or(self.height * viewports)
                    .max(0.)
            } else {
                0.
            }
        };
        self.top_space = runway(self.options.has_older, OLDER_RUNWAY);
        self.bottom_space = runway(self.options.has_newer, NEWER_RUNWAY);
        self.extent =
            self.top_space + self.rows.height + self.options.end_padding + self.bottom_space;
        self.offset = (desired + self.bottom_space).clamp(0., self.max_offset());
        self.last_delta = 0.;
        self.shift = 0.;
    }
    pub fn max_offset(&self) -> f64 {
        (self.extent - self.height).max(0.)
    }
}
