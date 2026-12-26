mod support;

use cujuju_workspace::tiling::DockSide::{Bottom, Left, Top};
use cujuju_workspace::tiling::*;
use support::*;

const WIDTH: f64 = 400.0;
const BAR: f64 = DEFAULT_COLLAPSED_PX;

fn heights(entries: &[(&str, f64)]) -> TileLayoutOptions {
    let entries: Vec<_> = entries.iter().map(|(id, px)| (*id, 0., *px)).collect();
    mins(&entries)
}

fn shrinking(entries: &[(&str, f64)]) -> TileLayoutOptions {
    TileLayoutOptions {
        column_collapse_shrinks: true,
        ..heights(entries)
    }
}

fn at(height: f64) -> TileSize {
    size(WIDTH, height)
}

fn divider(path: &[usize], gap: usize) -> PushTarget {
    PushTarget::Divider {
        path: path.to_vec(),
        gap,
    }
}

fn push(
    root: &TileNode,
    height: f64,
    target: &PushTarget,
    delta: f64,
    options: &TileLayoutOptions,
    floor: f64,
) -> (f64, TileLayout) {
    let before = layout(root, at(height), options);
    let next = pushed_layout(root, &before, height, target, delta, options, floor);
    (
        next.height_px,
        layout(&next.root, at(next.height_px), options),
    )
}

fn stack() -> TileNode {
    col([1., 2.], [t("a"), t("b")])
}

fn beside_stack() -> TileNode {
    row([1., 1.], [t("a"), col([1., 1.], [t("b"), t("c")])])
}

#[test]
fn a_divider_grows_the_tile_above_and_moves_the_rest() {
    let first = divider(&[], 0);
    let (height, shown) = push(&stack(), 310., &first, 40., &heights(&[]), 0.);
    assert_eq!(height, 350.);
    assert_column(&shown, &[("a", 0., 140.), ("b", 150., 200.)]);

    let options = heights(&[("a", 60.)]);
    let (height, shown) = push(&stack(), 310., &first, -90., &options, 0.);
    assert_eq!(height, 270.);
    assert_column(&shown, &[("a", 0., 60.), ("b", 70., 200.)]);
}

#[test]
fn row_neighbors_follow_at_their_bottom_edge() {
    let root = col([210., 100.], [beside_stack(), t("d")]);
    let nested = divider(&[0, 1], 0);
    let (height, shown) = push(&root, 320., &nested, 30., &heights(&[]), 0.);
    assert_eq!(height, 350.);
    assert_column(
        &shown,
        &[
            ("a", 0., 240.),
            ("b", 0., 130.),
            ("c", 140., 100.),
            ("d", 250., 100.),
        ],
    );
    let options = heights(&[("a", 180.)]);
    let (height, shown) = push(&root, 320., &nested, -80., &options, 0.);
    assert_eq!(height, 290.);
    assert_column(&shown, &[("a", 0., 180.), ("b", 0., 70.), ("c", 80., 100.)]);
}

#[test]
fn the_bottom_edge_resizes_only_tiles_touching_it() {
    let right = col([1., 1.], [t("c"), t("d")]);
    let root = col([100., 210.], [t("a"), row([1., 1.], [t("b"), right])]);
    let (height, shown) = push(&root, 320., &PushTarget::Bottom, 40., &heights(&[]), 0.);
    assert_eq!(height, 360.);
    assert_column(
        &shown,
        &[
            ("a", 0., 100.),
            ("b", 110., 250.),
            ("c", 110., 100.),
            ("d", 220., 140.),
        ],
    );
}

#[test]
fn the_floor_turns_a_shrink_into_a_trade() {
    let first = divider(&[], 0);
    let (height, shown) = push(&stack(), 310., &first, -40., &heights(&[]), 310.);
    assert_eq!(height, 310.);
    assert_column(&shown, &[("a", 0., 60.), ("b", 70., 240.)]);

    for options in [
        heights(&[]),
        heights(&[("a", 210.), ("b", 60.), ("c", 60.)]),
    ] {
        let nested = divider(&[1], 0);
        let (height, shown) = push(&beside_stack(), 210., &nested, -30., &options, 210.);
        assert_eq!(height, 210.);
        assert_column(&shown, &[("a", 0., 210.), ("b", 0., 70.), ("c", 80., 130.)]);
    }
    let bottom = |delta| {
        push(
            &stack(),
            310.,
            &PushTarget::Bottom,
            delta,
            &heights(&[]),
            290.,
        )
        .0
    };
    assert_eq!(bottom(-50.), 290.);
    assert_eq!(bottom(50.), 360.);
}

#[test]
fn pushes_round_to_whole_pixels() {
    let options = heights(&[]);
    let before = layout(&stack(), at(310.), &options);
    let still = pushed_layout(
        &stack(),
        &before,
        310.,
        &PushTarget::Bottom,
        0.3,
        &options,
        0.,
    );
    assert_eq!((still.root, still.height_px), (stack(), 310.));
    assert_eq!(
        push(&t("only"), 200., &PushTarget::Bottom, 25.6, &options, 0.).0,
        226.
    );

    let tight = col([100., 1.75], [t("a"), t("b")]);
    let options = shrinking(&[]);
    let height = 101.75 + GAP;
    let before = layout(&tight, at(height), &options);
    let held = pushed_layout(
        &tight,
        &before,
        height,
        &PushTarget::Bottom,
        -10.,
        &options,
        0.,
    );
    assert_eq!((held.root, held.height_px), (tight, height));
}

#[test]
fn a_collapsed_bottom_slot_keeps_its_come_back_size() {
    let root = col([100., 200., 150.], [t("a"), t("b"), fold("c", Bottom)]);
    let options = shrinking(&[]);
    let height = 300. + BAR + 2. * GAP;
    let before = layout(&root, at(height), &options);
    let next = pushed_layout(
        &root,
        &before,
        height,
        &PushTarget::Bottom,
        40.,
        &options,
        0.,
    );
    assert_eq!(next.height_px, height + 40.);
    assert_eq!(sizes(&next.root), [100., 240., 150.]);
    assert_column(
        &layout(&next.root, at(next.height_px), &options),
        &[("a", 0., 100.), ("b", 110., 240.), ("c", 360., BAR)],
    );
}

#[test]
fn equalizing_spares_folds_minimums_and_even_dividers() {
    let options = shrinking(&[]);
    let root = col([150., 200., 350.], [t("a"), fold("b", Bottom), t("c")]);
    let height = 500. + BAR + 2. * GAP;
    let before = layout(&root, at(height), &options);
    let next = equalized_push(&root, &before, &before.handles[0]);
    assert_eq!(sizes(&next), [250., 200., 250.]);

    let folded = col([100., 100., 100.], [fold("a", Top), t("b"), t("c")]);
    let before = layout(&folded, at(320.), &options);
    assert_eq!(
        equalized_push(&folded, &before, &handle(&before, 1, 2)),
        folded
    );

    let options = shrinking(&[("a", 200.)]);
    let root = col(
        [200., 150., 100., 300.],
        [t("a"), fold("strip", Bottom), t("b"), t("c")],
    );
    let height = 600. + BAR + 3. * GAP;
    let before = layout(&root, at(height), &options);
    let next = equalized_push(&root, &before, &before.handles[0]);
    assert_column(
        &layout(&next, at(height), &options),
        &[
            ("a", 0., 200.),
            ("b", 200. + BAR + 2. * GAP, 100.),
            ("c", height - 300., 300.),
        ],
    );
}

#[test]
fn a_fold_shortens_the_column_and_reopens_at_its_height() {
    let stack = col([100., 200.], [t("a"), t("b")]);
    let options = shrinking(&[]);
    let closed = pushed_collapse(&stack, at(310.), "a", Some(Top), &options);
    assert_eq!(closed.height_px, 242.);
    assert_eq!(*child(&closed.root, 0), fold_px("a", Top, 100.));
    assert_column(
        &layout(&closed.root, at(242.), &options),
        &[("a", 0., BAR), ("b", 42., 200.)],
    );
    for delta in [0., 40.] {
        let root = normalize(&SavedNode::from(&closed.root), None).unwrap();
        assert_eq!(*child(&root, 0), fold_px("a", Top, 100.));
        let before = layout(&root, at(242.), &options);
        let bottom = PushTarget::Bottom;
        let resized = pushed_layout(&root, &before, 242., &bottom, delta, &options, 0.);
        let opened = pushed_collapse(&resized.root, at(resized.height_px), "a", None, &options);
        assert_eq!(opened.height_px, 310. + delta);
        assert_column(
            &layout(&opened.root, at(opened.height_px), &options),
            &[("a", 0., 100.), ("b", 110., 200. + delta)],
        );
    }
}

#[test]
fn folds_reopen_in_any_order_at_the_floor() {
    let options = shrinking(&[]);
    let mut state = PushedLayout {
        root: col([100., 100., 100.], [t("a"), t("b"), t("c")]),
        height_px: 320.,
    };
    let steps = [
        ("a", Some(Top), 252.),
        ("c", Some(Bottom), 184.),
        ("a", None, 252.),
        ("c", None, 320.),
    ];
    for (id, edge, expected) in steps {
        state = pushed_collapse(&state.root, at(state.height_px), id, edge, &options);
        assert_close(state.height_px, expected);
    }
    assert_column(
        &layout(&state.root, at(320.), &options),
        &[("a", 0., 100.), ("b", 110., 100.), ("c", 220., 100.)],
    );
}

#[test]
fn collapse_limits_in_push_mode() {
    let options = shrinking(&[]);
    let pair = row([1., 1.], [t("a"), t("b")]);
    let folded = pushed_collapse(&pair, at(310.), "a", Some(Left), &options);
    assert_eq!(folded.root, set_slot_collapsed(&pair, "a", Some(Left)));
    assert_eq!(folded.height_px, 310.);

    let empty = col([1., 1.], [t("a"), t("b")]);
    let refused = pushed_collapse(&empty, at(GAP), "a", Some(Top), &options);
    assert_eq!((refused.root, refused.height_px), (empty, GAP));

    let inner = row([1., 1.], [col([1., 1.], [t("a"), t("b")]), t("c")]);
    let nested = col([2., 1.], [inner, t("d")]);
    assert_eq!(
        can_push_collapse(&nested, "a", Top),
        Err(CollapseBlock::NestedPushColumn)
    );
    assert_eq!(
        pushed_collapse(&nested, at(310.), "a", Some(Top), &options).root,
        nested
    );
}

#[test]
fn a_reopen_uses_stored_pixels_and_survives_an_edge_change() {
    let options = shrinking(&[]);
    let stretched = BAR + GAP + 170.;
    let root = col([7., 100.], [fold_px("a", Top, 100.), t("b")]);
    let opened = pushed_collapse(&root, at(stretched), "a", None, &options);
    assert_close(opened.height_px, stretched + 100. - BAR);
    let shown = layout(&opened.root, at(opened.height_px), &options);
    assert_close(shown.tiles["a"].height, 100.);

    let middle = col(
        [100., 100., 100.],
        [t("a"), fold_px("b", Top, 100.), t("c")],
    );
    let turned = pushed_collapse(&middle, at(stretched), "b", Some(Bottom), &options);
    assert_eq!(*child(&turned.root, 1), fold_px("b", Bottom, 100.));

    let options = shrinking(&[("a", 200.), ("b", 200.), ("c", 200.)]);
    let swapped = col([100., 200.], [fold("b", Top), tabs(0, &["a", "c"])]);
    let content = BAR + 200. + GAP;
    let opened = pushed_collapse(&swapped, at(content), "b", None, &options);
    assert_close(opened.height_px, content + 200. - BAR);
    assert_eq!(sizes(&opened.root), [200., 200.]);
}

#[test]
fn edits_start_with_the_folds_they_would_break_already_open() {
    let options = shrinking(&[]);
    let start = |root: &TileNode, height, moved, target| {
        push_edit_start(root, at(height), &options, moved, target)
    };
    let folded = col([400., 100., 100.], [fold("a", Top), t("b"), t("c")]);
    let content = BAR + 200. + 2. * GAP;
    let target = start(&folded, content, None, Some("a"));
    assert_close(target.height_px, content + 400. - BAR);
    assert_eq!(edge(&target.root, "a"), None);
    let moved = start(&folded, content, Some("a"), None);
    assert_eq!(moved.height_px, content);
    assert_eq!(sizes(&remove_tile(&moved.root, "a").unwrap()), [100., 100.]);

    let options = shrinking(&[("a", 200.), ("b", 100.)]);
    let pair = col([200., 100.], [fold("a", Top), t("b")]);
    let content = BAR + 100. + GAP;
    let orphaned = push_edit_start(&pair, at(content), &options, Some("b"), None);
    assert_close(orphaned.height_px, content + 200. - BAR);
    assert_eq!(edge(&orphaned.root, "a"), None);
}

#[test]
fn edits_leave_unaffected_folds_alone() {
    let options = shrinking(&[]);
    let group = TileSlot::group(0, ["a", "b"]).unwrap();
    let group = TileNode::Slot(group.with_collapse(TileCollapse::toward(Top)));
    let grouped = col([100., 100.], [group, t("c")]);
    let folded_row = row([100., 100., 100.], [fold("a", Left), t("b"), t("c")]);
    for (root, height) in [(grouped, BAR + 100. + GAP), (folded_row, 100.)] {
        let start = push_edit_start(&root, at(height), &options, Some("a"), None);
        assert_eq!((start.root, start.height_px), (root, height));
    }
}

#[test]
fn a_nested_holder_takes_a_bottom_push() {
    let nested = col([100., 200., 300.], [t("a"), fold("b", Top), t("c")]);
    let root = row([1., 1.], [nested, t("d")]);
    let options = heights(&[]);
    let height = 600. + 2. * GAP;
    let before = layout(&root, at(height), &options);
    let (_, after) = push(&root, height, &PushTarget::Bottom, 60., &options, 0.);
    assert_eq!(after.tiles["a"], before.tiles["a"]);
    assert_close(after.tiles["c"].height, before.tiles["c"].height + 60.);
}

fn geometry(push: bool, height_px: Option<f64>, options: TileLayoutOptions) -> WorkspaceGeometry {
    WorkspaceGeometry {
        size: at(310.),
        push,
        height_px,
        min_height_px: 0.,
        owner_height_px: 310.,
        grow_height: push,
        options,
    }
}

#[test]
fn host_edits_report_a_height_only_when_push_mode_needs_one() {
    let stack = col([100., 200.], [t("a"), t("b")]);
    let trade = geometry(false, None, heights(&[]));
    assert_eq!(trade.set_collapsed(&stack, "a", Some(Top)).height_px, None);
    let push = geometry(true, None, shrinking(&[]));
    assert_eq!(
        push.set_collapsed(&stack, "a", Some(Top)).height_px,
        Some(242.)
    );
    // An automatic height stays automatic while the content fits.
    assert_eq!(push.remove(&stack, "a").height_px, None);
    let stored = geometry(true, Some(310.), shrinking(&[]));
    assert_eq!(stored.remove(&stack, "a").height_px, Some(310.));

    let folded = push.set_collapsed(&stack, "a", Some(Top)).root.unwrap();
    let short = WorkspaceGeometry {
        size: at(242.),
        height_px: Some(242.),
        ..push
    };
    let docked = short
        .plan_drop(&folded, "b", "a", DropZone::Side(Bottom))
        .unwrap();
    assert_eq!(docked.height_px, Some(310.));
    let swapped = short
        .plan_drop(&folded, "b", "a", DropZone::Center)
        .unwrap();
    assert_eq!(edge(swapped.root.as_ref().unwrap(), "b"), Some(Top));
}
