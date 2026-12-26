/// A rectangle in window pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub fn new(left: f32, top: f32, width: f32, height: f32) -> Self {
        Self {
            left,
            top,
            width,
            height,
        }
    }

    pub fn right(self) -> f32 {
        self.left + self.width
    }

    pub fn bottom(self) -> f32 {
        self.top + self.height
    }
}

/// Fits a panel between two edges. The near edge wins when it is too large.
fn clamp_axis(value: f32, panel: f32, near: f32, far: f32, margin: f32) -> f32 {
    value.min(far - panel - margin).max(near + margin)
}

/// Side of the anchor, then the anchor edge the panel lines up with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Placement {
    #[default]
    BelowStart,
    BelowEnd,
    AboveStart,
    AboveEnd,
    RightStart,
    RightEnd,
    LeftStart,
    LeftEnd,
}

impl Placement {
    pub const ALL: [Self; 8] = [
        Self::BelowStart,
        Self::BelowEnd,
        Self::AboveStart,
        Self::AboveEnd,
        Self::RightStart,
        Self::RightEnd,
        Self::LeftStart,
        Self::LeftEnd,
    ];

    pub fn is_beside(self) -> bool {
        matches!(
            self,
            Self::RightStart | Self::RightEnd | Self::LeftStart | Self::LeftEnd
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopoverPlacement {
    pub placement: Placement,
    /// Gap between the anchor and the panel.
    pub offset: f32,
    /// Space kept clear inside the floating bounds.
    pub margin: f32,
    /// Centers in the floating bounds. Ignored by placements beside the anchor.
    pub centered: bool,
    /// Moves a panel above or below the anchor to the other side when only that side has room
    /// for it and the gap. Without room on either side it takes the larger one.
    pub flips: bool,
}

impl Default for PopoverPlacement {
    fn default() -> Self {
        Self {
            placement: Placement::default(),
            offset: 4.,
            margin: 8.,
            centered: false,
            flips: false,
        }
    }
}

impl PopoverPlacement {
    /// `side_anchor` supplies the horizontal edge for placements beside the anchor.
    pub fn place(
        self,
        anchor: Rect,
        side_anchor: Option<Rect>,
        panel: (f32, f32),
        bounds: Rect,
    ) -> (f32, f32) {
        use Placement::*;
        let (width, height) = panel;
        let side = side_anchor.unwrap_or(anchor);
        let mut left = match self.placement {
            BelowStart | AboveStart => anchor.left,
            BelowEnd | AboveEnd => anchor.right() - width,
            RightStart | RightEnd => side.right() + self.offset,
            LeftStart | LeftEnd => side.left - width - self.offset,
        };
        let above = matches!(self.placement, AboveStart | AboveEnd);
        let above = if self.flips {
            let taken = height + self.offset + self.margin;
            let room_above = anchor.top - bounds.top - taken;
            let room_below = bounds.bottom() - anchor.bottom() - taken;
            match (room_above >= 0., room_below >= 0.) {
                (true, true) => above,
                (false, false) => room_above >= room_below,
                (fits_above, _) => fits_above,
            }
        } else {
            above
        };
        let top = match self.placement {
            BelowStart | BelowEnd | AboveStart | AboveEnd if above => {
                anchor.top - height - self.offset
            }
            BelowStart | BelowEnd | AboveStart | AboveEnd => anchor.bottom() + self.offset,
            RightStart | LeftStart => anchor.top,
            RightEnd | LeftEnd => anchor.bottom() - height,
        };
        if self.centered && !self.placement.is_beside() {
            left = (bounds.left + (bounds.width - width) / 2.).round();
        }
        (
            clamp_axis(left, width, bounds.left, bounds.right(), self.margin),
            clamp_axis(top, height, bounds.top, bounds.bottom(), self.margin),
        )
    }
}

/// Opens a panel at a point and pulls it inside the bounds.
pub fn place_at_point(
    point: (f32, f32),
    panel: (f32, f32),
    bounds: Rect,
    margin: f32,
) -> (f32, f32) {
    (
        clamp_axis(point.0, panel.0, bounds.left, bounds.right(), margin),
        clamp_axis(point.1, panel.1, bounds.top, bounds.bottom(), margin),
    )
}

/// Places a submenu flush beside its parent, on the right when it fits.
pub fn place_submenu(
    trigger_top: f32,
    parent: Rect,
    flyout: (f32, f32),
    bounds: Rect,
    margin: f32,
) -> (f32, f32) {
    let (width, height) = flyout;
    let on_right = parent.right();
    let on_left = parent.left - width;
    let fits_right = on_right + width <= bounds.right() - margin;
    let fits_left = on_left >= bounds.left + margin;
    let roomier_right = bounds.right() - parent.right() >= parent.left - bounds.left;
    let left = if fits_right || (!fits_left && roomier_right) {
        on_right
    } else {
        on_left
    };
    (
        clamp_axis(left, width, bounds.left, bounds.right(), margin),
        clamp_axis(
            trigger_top - margin,
            height,
            bounds.top,
            bounds.bottom(),
            margin,
        ),
    )
}

/// A searchable submenu stays shorter than the window so its list scrolls.
const SCROLLABLE_SUBMENU_FRACTION: f32 = 0.6;

pub fn submenu_max_height(bounds: Rect, margin: f32, scrollable: bool) -> f32 {
    let full = (bounds.height - margin * 2.).max(0.);
    if scrollable {
        full.min(bounds.height * SCROLLABLE_SUBMENU_FRACTION)
    } else {
        full
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TooltipPlacement {
    /// Follows the pointer. With an anchor, behaves as `BelowStart`.
    #[default]
    Cursor,
    AboveStart,
    BelowStart,
    AboveEnd,
    BelowEnd,
}

/// Places a tooltip above or below an anchor without covering it.
pub fn place_beside_anchor(
    placement: TooltipPlacement,
    anchor: Rect,
    panel: (f32, f32),
    bounds: Rect,
    gap: f32,
    edge: f32,
) -> (f32, f32) {
    let (width, height) = panel;
    let (min_x, max_x) = (bounds.left + edge, bounds.right() - edge);
    let (min_y, max_y) = (bounds.top + edge, bounds.bottom() - edge);

    let above = anchor.top - height - gap;
    let below = anchor.bottom() + gap;
    let above_fits = above >= min_y;
    let below_fits = below + height <= max_y;
    let want_above = matches!(
        placement,
        TooltipPlacement::AboveStart | TooltipPlacement::AboveEnd
    );
    let use_above = match (above_fits, below_fits) {
        (true, true) => want_above,
        (true, false) => true,
        (false, true) => false,
        (false, false) => anchor.top - min_y > max_y - anchor.bottom(),
    };
    let top = if use_above { above } else { below };

    let start = anchor.left;
    let end = anchor.right() - width;
    let fits = |x: f32| x >= min_x && x + width <= max_x;
    let want_end = matches!(
        placement,
        TooltipPlacement::AboveEnd | TooltipPlacement::BelowEnd
    );
    let (first, second) = if want_end { (end, start) } else { (start, end) };
    let left = if fits(first) {
        first
    } else if fits(second) {
        second
    } else {
        start.min(max_x - width).max(min_x)
    };
    // An anchor inside a reserved edge pushes the panel past that edge.
    (left, top.max(min_y))
}

/// Pointer-following placement. It remembers which way it flipped, so a pointer resting at
/// the boundary does not make the panel jump.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CursorPlacement {
    pub offset_x: f32,
    pub offset_y: f32,
    /// Clearance needed before a flipped panel returns to its usual side.
    pub hysteresis: f32,
    pub edge: f32,
    flipped_left: bool,
    flipped_up: bool,
}

impl Default for CursorPlacement {
    fn default() -> Self {
        Self {
            offset_x: 12.,
            offset_y: 16.,
            hysteresis: 20.,
            edge: 8.,
            flipped_left: false,
            flipped_up: false,
        }
    }
}

impl CursorPlacement {
    pub fn reset(&mut self) {
        self.flipped_left = false;
        self.flipped_up = false;
    }

    pub fn place(&mut self, cursor: (f32, f32), panel: (f32, f32), bounds: Rect) -> (f32, f32) {
        let flip = |end: f32, limit: f32, flipped: bool| {
            if flipped {
                end >= limit - self.hysteresis
            } else {
                end > limit
            }
        };
        let right = cursor.0 + self.offset_x;
        let below = cursor.1 + self.offset_y;
        let flipped_left = flip(
            right + panel.0,
            bounds.right() - self.edge,
            self.flipped_left,
        );
        let flipped_up = flip(
            below + panel.1,
            bounds.bottom() - self.edge,
            self.flipped_up,
        );
        self.flipped_left = flipped_left;
        self.flipped_up = flipped_up;
        let left = if flipped_left {
            cursor.0 - panel.0 - self.offset_x
        } else {
            right
        };
        let top = if flipped_up {
            cursor.1 - panel.1 - self.offset_y / 2.
        } else {
            below
        };
        (
            left.max(bounds.left + self.edge),
            top.max(bounds.top + self.edge),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Rect = Rect {
        left: 0.,
        top: 0.,
        width: 800.,
        height: 600.,
    };
    const ANCHOR: Rect = Rect {
        left: 300.,
        top: 200.,
        width: 100.,
        height: 30.,
    };
    const PANEL: (f32, f32) = (180., 120.);

    fn popover(placement: Placement) -> PopoverPlacement {
        PopoverPlacement {
            placement,
            ..Default::default()
        }
    }

    #[test]
    fn popover_flips_to_the_side_with_room() {
        let top = |placement, anchor_top, height| {
            let popover = PopoverPlacement {
                flips: true,
                offset: 25.,
                margin: 4.,
                ..popover(placement)
            };
            let anchor = Rect::new(300., anchor_top, 100., 30.);
            popover.place(anchor, None, (180., height), WINDOW).1
        };
        let (above, below) = (Placement::AboveStart, Placement::BelowEnd);
        // Both sides have room.
        assert_eq!(top(above, 200., 120.), 55.);
        assert_eq!(top(below, 200., 120.), 255.);
        // The last position that fits, then one pixel less.
        assert_eq!(top(above, 149., 120.), 4.);
        assert_eq!(top(above, 148., 120.), 203.);
        assert_eq!(top(below, 421., 120.), 476.);
        assert_eq!(top(below, 422., 120.), 277.);
        // Neither side has room, so the larger one wins over the preferred one.
        assert_eq!(top(above, 200., 500.), 96.);
        assert_eq!(top(below, 400., 500.), 4.);
        // Beside the anchor there is nothing to flip.
        assert_eq!(top(Placement::RightStart, 0., 120.), 4.);
    }

    #[test]
    fn popover_uses_each_placement() {
        let expected = [
            (300., 234.),
            (220., 234.),
            (300., 76.),
            (220., 76.),
            (404., 200.),
            (404., 110.),
            (116., 200.),
            (116., 110.),
        ];
        for (placement, expected) in Placement::ALL.into_iter().zip(expected) {
            let actual = popover(placement).place(ANCHOR, None, PANEL, WINDOW);
            assert_eq!(actual, expected, "{placement:?}");
        }
    }

    #[test]
    fn popover_clamps_to_reserved_bounds_and_the_near_edge_wins() {
        let bounds = Rect::new(20., 40., 400., 200.);
        let place =
            |anchor, panel| popover(Placement::BelowStart).place(anchor, None, panel, bounds);
        assert_eq!(
            place(Rect::new(390., 220., 20., 10.), (100., 50.)),
            (312., 182.)
        );
        assert_eq!(place(Rect::new(0., 0., 20., 10.), (100., 50.)), (28., 48.));
        assert_eq!(place(ANCHOR, (900., 900.)), (28., 48.));
    }

    #[test]
    fn centering_applies_only_above_or_below() {
        let centered = |placement| PopoverPlacement {
            centered: true,
            ..popover(placement)
        };
        let below = centered(Placement::BelowEnd).place(ANCHOR, None, PANEL, WINDOW);
        assert_eq!(below, (310., 234.));
        let beside = centered(Placement::RightStart).place(ANCHOR, None, PANEL, WINDOW);
        assert_eq!(beside, (404., 200.));
    }

    #[test]
    fn side_anchor_changes_only_the_horizontal_edge_of_side_placements() {
        let side = Some(Rect::new(250., 0., 250., 500.));
        let place = |placement| popover(placement).place(ANCHOR, side, PANEL, WINDOW);
        assert_eq!(place(Placement::RightStart), (504., 200.));
        assert_eq!(place(Placement::LeftEnd), (66., 110.));
        assert_eq!(place(Placement::BelowStart), (300., 234.));
    }

    #[test]
    fn menu_opens_at_the_pointer_and_stays_inside() {
        assert_eq!(place_at_point((50., 60.), PANEL, WINDOW, 4.), (50., 60.));
        assert_eq!(
            place_at_point((790., 590.), PANEL, WINDOW, 4.),
            (616., 476.)
        );
        assert_eq!(
            place_at_point((50., 60.), (900., 900.), WINDOW, 4.),
            (4., 4.)
        );
    }

    #[test]
    fn submenu_prefers_right_then_left_then_the_roomier_side() {
        let flyout = (200., 100.);
        let place = |left, width| {
            let parent = Rect::new(left, 100., width, 200.);
            place_submenu(150., parent, flyout, WINDOW, 4.)
        };
        assert_eq!(place(100., 160.), (260., 146.));
        assert_eq!(place(600., 160.), (400., 146.));
        assert_eq!(place(160., 500.), (4., 146.));
        // Equal room on both sides goes right.
        assert_eq!(place(150., 500.), (596., 146.));
        assert_eq!(place(100., 520.), (596., 146.));
    }

    #[test]
    fn submenu_shifts_up_and_a_tall_one_starts_at_the_top() {
        let parent = Rect::new(100., 100., 160., 480.);
        assert_eq!(
            place_submenu(560., parent, (200., 100.), WINDOW, 4.).1,
            496.
        );
        assert_eq!(place_submenu(560., parent, (200., 900.), WINDOW, 4.).1, 4.);
        assert_eq!(submenu_max_height(WINDOW, 4., false), 592.);
        assert_eq!(submenu_max_height(WINDOW, 4., true), 360.);
    }

    #[test]
    fn anchored_tooltip_flips_without_covering_the_anchor() {
        use TooltipPlacement::*;
        let place = |placement, anchor, panel| {
            place_beside_anchor(placement, anchor, panel, WINDOW, 4., 8.)
        };
        assert_eq!(place(Cursor, ANCHOR, PANEL), (300., 234.));
        assert_eq!(place(AboveEnd, ANCHOR, PANEL), (220., 76.));
        let low = Rect::new(300., 560., 100., 30.);
        assert_eq!(place(BelowStart, low, PANEL).1, 436.);
        let high = Rect::new(300., 10., 100., 30.);
        assert_eq!(place(AboveStart, high, PANEL).1, 44.);
        // Neither side fits: stay flush on the roomier side, past the window edge.
        assert_eq!(place(AboveStart, ANCHOR, (180., 500.)).1, 234.);
        let right = Rect::new(700., 200., 90., 30.);
        assert_eq!(place(BelowStart, right, PANEL).0, 610.);
        let left = Rect::new(20., 200., 90., 30.);
        assert_eq!(place(BelowEnd, left, PANEL).0, 20.);
    }

    #[test]
    fn anchored_tooltip_clears_a_reserved_edge() {
        let bounds = Rect::new(0., 40., 800., 560.);
        let title_bar = Rect::new(300., 5., 100., 20.);
        let top = place_beside_anchor(
            TooltipPlacement::BelowStart,
            title_bar,
            PANEL,
            bounds,
            4.,
            8.,
        )
        .1;
        assert_eq!(top, 48.);
    }

    #[test]
    fn cursor_tooltip_flips_and_waits_for_clearance_before_returning() {
        let mut cursor = CursorPlacement::default();
        let panel = (100., 50.);
        assert_eq!(cursor.place((100., 100.), panel, WINDOW), (112., 116.));
        assert_eq!(cursor.place((681., 535.), panel, WINDOW), (569., 477.));
        // The usual side fits here, but without enough clearance to return.
        assert_eq!(cursor.place((670., 520.), panel, WINDOW), (558., 462.));
        assert_eq!(cursor.place((650., 500.), panel, WINDOW), (662., 516.));
        cursor.place((790., 590.), panel, WINDOW);
        cursor.reset();
        assert_eq!(cursor.place((670., 520.), panel, WINDOW), (682., 536.));
    }

    #[test]
    fn cursor_tooltip_never_enters_the_near_edges() {
        let mut cursor = CursorPlacement::default();
        assert_eq!(cursor.place((10., 10.), (900., 700.), WINDOW), (8., 8.));
    }
}
