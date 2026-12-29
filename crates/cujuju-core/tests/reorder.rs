use cujuju_core::reorder::*;

fn p(x: f32, y: f32) -> Point {
    Point { x, y }
}
fn grid() -> Layout {
    Layout::Grid(3.try_into().unwrap())
}
fn cells() -> Vec<Rect> {
    (0..5)
        .map(|i| Rect {
            origin: p((i % 3) as f32 * 110., (i / 3) as f32 * 60.),
            size: p(100., 50.),
        })
        .collect()
}
fn list(layout: Layout, from: usize) -> Drag {
    let axis = |n| {
        if layout == Layout::Vertical {
            p(20., n)
        } else {
            p(n, 20.)
        }
    };
    let slots = [(0., 100.), (100., 20.), (120., 60.)].map(|(a, b)| Rect {
        origin: axis(a),
        size: axis(b),
    });
    Drag::activate(layout, slots.to_vec(), from, p(0., 0.)).unwrap()
}

#[test]
fn activation_projects_onto_the_axis_but_uses_diagonal_distance_for_grid() {
    let zero = p(0., 0.);
    for (layout, expected) in [
        (grid(), true),
        (Layout::Vertical, false),
        (Layout::Horizontal, false),
    ] {
        assert_eq!(
            layout.activates(zero, p(-3., 4.), ACTIVATE_DISTANCE),
            expected
        );
    }
    assert!(Layout::Horizontal.activates(zero, p(-5., 0.), ACTIVATE_DISTANCE));
}

#[test]
fn smaller_edge_strict_threshold_and_half_shift_hysteresis() {
    let mut d = list(Layout::Vertical, 1);
    for (y, to) in [
        (8., 1),
        (9., 2),
        (5., 2),
        (4., 1),
        (-8., 1),
        (-9., 0),
        (-5., 0),
        (-4., 1),
    ] {
        d.update(p(100., y));
        assert_eq!(d.preview().to, to);
        assert_eq!(d.offset(1), p(0., y));
    }
    assert_eq!(d.commit(), None);
}

#[test]
fn variable_width_jumps_reverse_and_shift_by_source_width() {
    let mut d = list(Layout::Horizontal, 0);
    d.update(p(45., 100.));
    assert_eq!(d.preview().to, 2);
    for i in [1, 2] {
        assert_eq!(d.offset(i), p(-100., 0.));
    }
    d.update(p(-100., 0.));
    assert_eq!(d.offset(1), Point::default());
    assert_eq!(d.commit(), None);
    let mut d = list(Layout::Horizontal, 2);
    d.update(p(-150., 0.));
    assert_eq!(d.offset(0), p(60., 0.));
    assert_eq!(d.commit(), Some(Reorder { from: 2, to: 0 }));
}

#[test]
fn gutters_are_split_and_return_margin_is_directional() {
    let mut d = Drag::activate(grid(), cells(), 0, p(50., 25.)).unwrap();
    for (x, to) in [
        (105., 0),
        (106., 1),
        (55., 1),
        (54., 0),
        (160., 1),
        (216., 2),
    ] {
        d.update(p(x, 25.));
        assert_eq!(d.preview().to, to);
    }
}

#[test]
fn diagonal_retention_wrap_and_reverse() {
    let mut d = Drag::activate(grid(), cells(), 0, p(50., 25.)).unwrap();
    d.update(p(160., 85.));
    assert_eq!(d.offset(3), p(220., -60.));
    d.update(p(80., 50.));
    assert_eq!(d.preview().to, 4);
    d.update(p(80., 40.));
    assert_eq!(d.preview().to, 0);
    let mut d = Drag::activate(grid(), cells(), 4, p(160., 85.)).unwrap();
    d.update(p(50., 25.));
    assert_eq!(d.offset(2), p(-220., 60.));
    assert_eq!(d.offset(4), p(-110., -60.));
}

#[test]
fn partial_row_uses_nearest_center_then_resets_outside() {
    let mut d = Drag::activate(grid(), cells(), 1, p(160., 25.)).unwrap();
    for (point, to) in [
        (p(220., 108.), 4),
        (p(270., 85.), 2),
        (p(370., 25.), 2),
        (p(371., 25.), 1),
        (p(-51., 85.), 1),
    ] {
        d.update(point);
        assert_eq!(d.preview().to, to);
    }
}

#[test]
fn invalid_snapshot_and_noop_never_reorder() {
    let zero = Point::default();
    assert!(Drag::activate(grid(), vec![], 0, zero).is_none());
    assert!(Drag::activate(grid(), cells(), 5, zero).is_none());
    let mut slots = cells();
    slots[0].size.x = f32::NAN;
    assert!(Drag::activate(grid(), slots, 0, zero).is_none());
    assert_eq!(
        Drag::activate(grid(), cells(), 1, zero).unwrap().commit(),
        None
    );
}

#[test]
fn apply_preserves_other_items_and_rejects_stale_indices() {
    let mut items = [1, 2, 3, 4];
    for (from, to, expected) in [(0, 3, [2, 3, 4, 1]), (2, 0, [4, 2, 3, 1])] {
        assert!(Reorder { from, to }.apply(&mut items));
        assert_eq!(items, expected);
    }
    assert!(!Reorder { from: 4, to: 1 }.apply(&mut items));
    assert_eq!(items, [4, 2, 3, 1]);
}
