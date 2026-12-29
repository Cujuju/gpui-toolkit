//! Frozen layout geometry for a single reorder gesture. Positions are logical pixels.
use std::num::NonZeroU16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Vertical,
    Horizontal,
    Grid(NonZeroU16),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl std::ops::Sub for Point {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self {
            x: self.x - rhs.x,
            y: self.y - rhs.y,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub origin: Point,
    pub size: Point,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reorder {
    pub from: usize,
    pub to: usize,
}

impl Reorder {
    /// Move an item without changing the relative order of its neighbors.
    pub fn apply<T>(self, items: &mut [T]) -> bool {
        if self.from.max(self.to) >= items.len() || self.from == self.to {
            return false;
        }
        if self.from < self.to {
            items[self.from..=self.to].rotate_left(1);
        } else {
            items[self.to..=self.from].rotate_right(1);
        }
        true
    }

    fn displaced(self, i: usize) -> bool {
        (self.from < i && i <= self.to) || (self.to <= i && i < self.from)
    }
}

pub const ACTIVATE_DISTANCE: f32 = 5.;
pub const TOUCH_HOLD: std::time::Duration = std::time::Duration::from_millis(200);
pub const TOUCH_TOLERANCE: f32 = 10.;
const ENTER: f32 = 0.40;
const RETAIN: f32 = 0.70;
const EFFECTIVE_SHIFT: f32 = 0.5;
const RETURN_MARGIN: f32 = 0.5;
const OUTSIDE_MARGIN: f32 = 0.5;

impl Layout {
    fn axis(self, p: Point) -> f32 {
        if self == Self::Horizontal { p.x } else { p.y }
    }

    fn project(self, mut p: Point) -> Point {
        match self {
            Self::Horizontal => p.y = 0.,
            Self::Vertical => p.x = 0.,
            Self::Grid(_) => {}
        }
        p
    }

    pub fn activates(self, press: Point, pointer: Point, threshold: f32) -> bool {
        let d = self.project(pointer - press);
        d.x.hypot(d.y) >= threshold
    }
}

/// Construct on threshold crossing. Drop to cancel, or consume with `commit` on release.
pub struct Drag {
    layout: Layout,
    slots: Vec<Rect>,
    start: Point,
    delta: Point,
    movement: Reorder,
}

impl Drag {
    pub fn activate(layout: Layout, slots: Vec<Rect>, from: usize, start: Point) -> Option<Self> {
        if from >= slots.len()
            || slots.iter().any(|r| {
                ![r.origin.x, r.origin.y, r.size.x, r.size.y]
                    .into_iter()
                    .all(f32::is_finite)
                    || r.size.x <= 0.
                    || r.size.y <= 0.
            })
        {
            return None;
        }
        Some(Self {
            layout,
            slots,
            start,
            delta: Point::default(),
            movement: Reorder { from, to: from },
        })
    }

    pub fn preview(&self) -> Reorder {
        self.movement
    }

    pub fn commit(self) -> Option<Reorder> {
        (self.movement.from != self.movement.to).then_some(self.movement)
    }

    /// Pointer in the activation frame, adjusted for any subsequent scrolling.
    pub fn update(&mut self, pointer: Point) {
        self.delta = self.layout.project(pointer - self.start);
        self.movement.to = match self.layout {
            Layout::Grid(cols) => self.grid_target(pointer, usize::from(cols.get())),
            _ => self.list_target(),
        };
    }

    pub fn offset(&self, i: usize) -> Point {
        let m = self.movement;
        if i == m.from {
            return self.delta;
        }
        if !m.displaced(i) {
            return Point::default();
        }
        let forward = i > m.from;
        if matches!(self.layout, Layout::Grid(_)) {
            let dest = if forward { i - 1 } else { i + 1 };
            return self.slots[dest].origin - self.slots[i].origin;
        }
        let size = self.layout.project(self.slots[m.from].size);
        if forward {
            Point::default() - size
        } else {
            size
        }
    }

    fn list_target(&self) -> usize {
        let m = self.movement;
        let axis = |p| self.layout.axis(p);
        let source = self.slots[m.from];
        let start = axis(source.origin) + axis(self.delta);
        let size = axis(source.size);
        let mut target = m.from;
        for (i, r) in self.slots.iter().enumerate() {
            if i == m.from {
                continue;
            }
            let fraction = if m.displaced(i) { RETAIN } else { ENTER };
            let threshold = size.min(axis(r.size)) * fraction;
            let edge = axis(r.origin) + EFFECTIVE_SHIFT * axis(self.offset(i));
            if i > m.from && start + size - edge > threshold {
                target += 1;
            }
            if i < m.from && edge + axis(r.size) - start > threshold {
                target -= 1;
            }
        }
        target
    }

    fn grid_target(&self, p: Point, cols: usize) -> usize {
        let slots = &self.slots;
        let first = slots[0];
        let size = first.size;
        let gap_x = if cols > 1 && slots.len() > 1 {
            (slots[1].origin.x - first.origin.x - size.x).max(0.)
        } else {
            0.
        };
        let gap_y = slots
            .get(cols)
            .map_or(0., |r| (r.origin.y - first.origin.y - size.y).max(0.));
        let contains = |r: Rect, extend: Point| {
            let d = p - r.origin;
            d.x >= -gap_x / 2. - extend.x.max(0.)
                && d.x <= r.size.x + gap_x / 2. - extend.x.min(0.)
                && d.y >= -gap_y / 2. - extend.y.max(0.)
                && d.y <= r.size.y + gap_y / 2. - extend.y.min(0.)
        };
        let m = self.movement;
        let current = slots[m.to];
        let direction = current.origin - slots[m.from].origin;
        let length = direction.x.hypot(direction.y);
        if length > 0.
            && contains(
                current,
                Point {
                    x: direction.x / length * size.x * RETURN_MARGIN,
                    y: direction.y / length * size.y * RETURN_MARGIN,
                },
            )
        {
            return m.to;
        }
        if let Some(hit) = slots.iter().position(|&r| contains(r, Point::default())) {
            return hit;
        }

        let outside = |d: f32, cell: f32, gap: f32, count: usize| {
            let margin = OUTSIDE_MARGIN * cell;
            d < -margin || d > count as f32 * (cell + gap) - gap + margin
        };
        let d = p - first.origin;
        if outside(d.x, size.x, gap_x, cols.min(slots.len()))
            || outside(d.y, size.y, gap_y, slots.len().div_ceil(cols))
        {
            return m.from;
        }
        // A vacant slot in the last row resolves to the nearest occupied center.
        let distance = |r: &Rect| {
            let d = p - r.origin;
            (d.x - r.size.x / 2.).hypot(d.y - r.size.y / 2.)
        };
        (0..slots.len())
            .min_by(|&a, &b| distance(&slots[a]).total_cmp(&distance(&slots[b])))
            .unwrap()
    }
}
