use super::Log;

const OLDER_LOOKAHEAD: f64 = 2.;
const NEWER_LOOKAHEAD: f64 = 4.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Older,
    Newer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageRequest {
    pub direction: Direction,
    generation: u64,
    before: usize,
}

#[derive(Default)]
pub(super) struct Paging {
    pending: [Option<PageRequest>; 2],
    stalled: [bool; 2],
    generation: u64,
}

impl Paging {
    pub(super) fn retry(&mut self) {
        self.stalled.fill(false);
    }
}

impl Log {
    /// Check both ends after layout and after completing a request.
    pub fn check_page(&mut self, direction: Direction) -> Option<PageRequest> {
        let slot = direction as usize;
        if self.paging.pending[slot].is_some() || self.paging.stalled[slot] || self.height <= 0. {
            return None;
        }
        let top = self.base() + self.height;
        let count = self.rows.keys().len();
        if count == 0 {
            return None;
        }
        let near = match direction {
            Direction::Older => {
                self.options.has_older
                    && (self.rows.at(top)? <= self.options.threshold
                        || self.rows.height - top < OLDER_LOOKAHEAD * self.height)
            }
            Direction::Newer => {
                self.options.has_newer
                    && (count - 1 - self.rows.at(self.base())? <= self.options.threshold
                        || self.distance_from_bottom() < NEWER_LOOKAHEAD * self.height)
            }
        };
        if !near {
            return None;
        }
        self.paging.generation += 1;
        let page = PageRequest {
            direction,
            generation: self.paging.generation,
            before: count,
        };
        self.paging.pending[slot] = Some(page);
        Some(page)
    }

    pub fn pending(&self, page: PageRequest) -> bool {
        self.paging.pending[page.direction as usize] == Some(page)
    }

    /// Apply rows first. Empty and failed loads wait for input instead of spinning.
    pub fn finish_page(&mut self, page: PageRequest) {
        if !self.pending(page) {
            return;
        }
        let slot = page.direction as usize;
        self.paging.pending[slot] = None;
        if self.rows.keys().len() == page.before {
            self.paging.stalled[slot] = true;
        } else {
            self.paging.retry();
        }
    }

    pub fn cancel_pages(&mut self) {
        self.paging.pending.fill(None);
        self.paging.retry();
    }
}
