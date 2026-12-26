mod support;

use cujuju_workspace::tiling::DockSide::{Bottom, Left, Right, Top};
use cujuju_workspace::tiling::*;
use support::*;

const CENTER: DropZone = DropZone::Center;

fn side(side: DockSide) -> DropZone {
    DropZone::Side(side)
}

fn plan(
    root: &TileNode,
    target: &str,
    zone: DropZone,
    mode: PlacementMode,
    space: PlanSpace,
    options: &TileLayoutOptions,
) -> InsertionPlan {
    plan_placement(root, "n", target, zone, mode, space, options)
}

fn minimap(root: &TileNode) -> Vec<(String, LayoutRect)> {
    minimap_slot_rects(Some(root))
}

#[test]
fn minimap_uses_active_tabs_and_funds_strips_from_their_holder() {
    let right = col([1., 1.], [t("b"), tabs(1, &["c", "d"])]);
    let rects = minimap(&row([1., 3.], [t("a"), right]));
    assert_eq!(
        rects,
        [
            ("a".into(), rect(0., 0., 0.25, 1.)),
            ("b".into(), rect(0.25, 0., 0.75, 0.5)),
            ("d".into(), rect(0.25, 0.5, 0.75, 0.5)),
        ]
    );
    assert!(minimap_slot_rects(None).is_empty());

    let folded = row([2., 3., 5.], [t("a"), fold("b", Left), t("c")]);
    let rects = minimap(&folded);
    assert_rect(rects[0].1, rect(0., 0., 0.2, 1.));
    assert_rect(rects[1].1, rect(0.2, 0., 0.04, 1.));
    assert_rect(rects[2].1, rect(0.24, 0., 0.76, 1.));
}

#[test]
fn minimap_stays_finite_and_caps_strips() {
    let huge = row([1., 1., 1.], [t("a"), t("b"), t("c")]);
    let shares = [0.02, 0.05, 0.93].map(|part| part * f64::MAX);
    let folded = set_slot_collapsed(&resize_split(&huge, &[], &shares), "c", Some(Right));
    let rects = minimap(&folded);
    assert_rect(rects[0].1, rect(0., 0., 0.02, 1.));
    assert_rect(rects[1].1, rect(0.02, 0., 0.94, 1.));

    let poor = row(
        [1., 1., 197., 1.],
        [fold("a", Left), t("b"), t("c"), fold("d", Right)],
    );
    let widths: Vec<f64> = minimap(&poor).iter().map(|(_, r)| r.width).collect();
    for (width, expected) in widths.iter().zip([0.04, 0., 0.92, 0.04]) {
        assert_close(*width, expected);
    }

    let mut children: Vec<TileNode> = (0..39).map(|i| fold(&i.to_string(), Top)).collect();
    children.push(t("open"));
    let rects = minimap(&TileNode::column(vec![1.; 40], children));
    assert!(rects.iter().all(|(_, r)| r.height > 0.));
    assert!(rects[39].1.height >= 0.5 - 1e-6);
    assert_close(rects.iter().map(|(_, r)| r.height).sum(), 1.);
}

#[test]
fn divides_by_share_after_gaps() {
    let root = row([1., 3.], [t("a"), t("b")]);
    let shown = layout(&root, size(410., 100.), &mins(&[]));
    assert_eq!(shown.tiles["a"], rect(0., 0., 100., 100.));
    assert_eq!(shown.tiles["b"], rect(110., 0., 300., 100.));
    assert_eq!(shown.handles.len(), 1);
    assert_eq!(shown.handles[0].rect, rect(100., 0., GAP, 100.));
}

#[test]
fn a_minimum_holds_and_drag_shares_match_the_pixels() {
    let root = row([1., 9.], [t("a"), t("b")]);
    let shown = layout(&root, size(410., 100.), &square_mins(&[("a", 150.)]));
    assert_eq!(shown.tiles["a"].width, 150.);
    assert_eq!(shown.handles[0].sizes, [3.75, 6.25]);
}

#[test]
fn a_shrinking_column_does_not_lend_a_folded_share() {
    let root = col([100., 200.], [fold("a", Top), t("b")]);
    let options = TileLayoutOptions {
        column_collapse_shrinks: true,
        ..mins(&[])
    };
    let shown = layout(&root, size(400., 242.), &options);
    assert_eq!(shown.tiles["a"].height, DEFAULT_COLLAPSED_PX);
    assert_eq!(shown.tiles["b"].height, 200.);
    assert_eq!(shown.slots[0].peek.unwrap().edge, Top);
}

#[test]
fn a_narrow_fold_never_pushes_its_holder_below_its_minimum() {
    let options = square_mins(&[("a", 10.), ("b", 10.), ("c", 10.)]);
    let narrow = row([12., 12., 200.], [fold("a", Left), t("b"), t("c")]);
    let shown = layout(&narrow, size(224. + 2. * GAP, 100.), &options);
    assert_close(shown.tiles["a"].width, DEFAULT_COLLAPSED_PX);
    assert!(shown.tiles["b"].width >= 10. && shown.tiles["c"].width >= 10.);
    // b is already at its minimum, so the divider cannot move left.
    let blocked = handle(&shown, 1, 2);
    assert_eq!(
        resized_shares(&blocked, -10., ResizeSnap::Free),
        [12., 12., 200.]
    );
}

#[test]
fn a_blocked_divider_never_moves_against_the_push() {
    let options = TileLayoutOptions {
        gap_px: 6.,
        ..square_mins(&[("a", 10.), ("b", 10.), ("c", 10.)])
    };
    let narrow = row([12., 12., 200.], [fold("a", Left), t("b"), t("c")]);
    let blocked = handle(&layout(&narrow, size(236., 100.), &options), 1, 2);
    for (delta, snap) in [
        (-10., ResizeSnap::Nearest),
        (0., ResizeSnap::By(-RESIZE_KEY_STEPS)),
    ] {
        assert_eq!(resized_shares(&blocked, delta, snap), [12., 12., 200.]);
    }
}

#[test]
fn nested_columns_keep_share_folds_when_the_top_column_shrinks() {
    let nested = col([1., 1.], [fold("a", Top), t("b")]);
    let root = col([2., 1.], [row([1., 1.], [nested, t("c")]), t("d")]);
    let shrinks = TileLayoutOptions {
        column_collapse_shrinks: true,
        ..mins(&[])
    };
    let area = size(400., 310.);
    assert_eq!(
        layout(&root, area, &shrinks).slots,
        layout(&root, area, &mins(&[])).slots
    );
}

#[test]
fn a_divider_trades_only_between_its_sides_and_stops_at_a_minimum() {
    let root = row([1., 1., 1.], [t("a"), t("b"), t("c")]);
    let shown = layout(&root, size(320., 100.), &square_mins(&[("b", 50.)]));
    let first = &shown.handles[0];
    let grown = resized_shares(first, 1000., ResizeSnap::Free);
    assert_eq!(grown[2], 1.);
    assert_close(grown[0] + grown[1], 2.);
    assert_close(grown[1] * 100., 50.);
    assert_eq!(equalized_shares(first), [1., 1., 1.]);
}

#[test]
fn preserve_splits_only_the_target() {
    let root = row([1., 1.], [t("a"), t("b")]);
    let space = PlanSpace::fixed(size(410., 200.));
    let preserve = PlacementMode::Preserve;
    let InsertionPlan::Valid {
        rect: placed,
        target_rect,
        ..
    } = plan(&root, "b", side(Right), preserve, space, &mins(&[]))
    else {
        panic!("placement refused");
    };
    assert_rect(placed, rect(315., 0., 95., 200.));
    assert_rect(target_rect, rect(210., 0., 95., 200.));
    let wide = square_mins(&[("n", 200.)]);
    let refused = plan(&root, "b", side(Right), preserve, space, &wide);
    assert_eq!(refused.reason(), Some(PlacementBlock::TooSmall));
    // Inactive tabs resize with their slot.
    let grouped = row([1., 1.], [tabs(0, &["a", "b"]), t("c")]);
    assert!(plan(&grouped, "a", side(Bottom), preserve, space, &mins(&[])).is_valid());
}

#[test]
fn every_valid_preserve_plan_leaves_other_tiles_in_place() {
    let root = row(
        [2., 1.],
        [
            col([1., 3.], [t("a"), t("b")]),
            col([1., 1.], [t("c"), t("d")]),
        ],
    );
    let area = size(700., 500.);
    let options = square_mins(&[("a", 80.), ("b", 60.), ("c", 120.), ("d", 40.), ("n", 90.)]);
    let before = layout(&root, area, &options).tiles;
    let mut valid = 0;
    for target in ["a", "b", "c", "d"] {
        for zone in DropZone::SIDES {
            let space = PlanSpace::fixed(area);
            let planned = plan(
                &root,
                target,
                zone,
                PlacementMode::Preserve,
                space,
                &options,
            );
            let InsertionPlan::Valid { rect, shares, .. } = planned else {
                continue;
            };
            valid += 1;
            let next = insert_tile(&root, "n", target, zone, shares);
            let after = layout(&next, area, &options).tiles;
            for (id, rect) in before.iter().filter(|(id, _)| *id != target) {
                assert_rect(after[id], *rect);
            }
            assert_rect(after["n"], rect);
        }
    }
    assert!(valid > 0);
}

#[test]
fn reflow_accepts_what_preserve_refuses_and_grows_only_when_allowed() {
    let root = col([1., 1.], [t("a"), t("b")]);
    let options = square_mins(&[("a", 100.), ("b", 100.), ("n", 100.)]);
    let fixed = PlanSpace::fixed(size(300., 210.));
    let growing = PlanSpace {
        grow_height: true,
        ..fixed
    };
    let zone = side(Bottom);
    for (mode, space) in [
        (PlacementMode::Preserve, fixed),
        (PlacementMode::Reflow, fixed),
    ] {
        let refused = plan(&root, "b", zone, mode, space, &options);
        assert_eq!(refused.reason(), Some(PlacementBlock::TooSmall));
    }
    let grown = plan(&root, "b", zone, PlacementMode::Reflow, growing, &options);
    assert!(grown.is_valid());
    assert_rect(grown.rect(), rect(0., 220., 300., 100.));
}

#[test]
fn a_new_tab_is_refused_when_it_squeezes_or_moves_other_tiles() {
    let pair = row([180., 180.], [t("a"), t("b")]);
    let options = mins(&[("a", 180., 0.), ("b", 180., 0.), ("n", 120., 0.)]);
    let space = PlanSpace::fixed(size(310., 100.));
    let squeezed = plan(&pair, "b", CENTER, PlacementMode::Preserve, space, &options);
    assert_eq!(squeezed.reason(), Some(PlacementBlock::TooSmall));

    let root = row(
        [100., 100., 100., 200.],
        [fold("a", Left), t("b"), t("c"), t("d")],
    );
    let options = mins(&[
        ("a", 50., 0.),
        ("b", 50., 0.),
        ("c", 50., 0.),
        ("d", 50., 0.),
        ("n", 150., 0.),
    ]);
    let area = size(530., 150.);
    let space = PlanSpace::fixed(area);
    let moved = plan(&root, "b", CENTER, PlacementMode::Preserve, space, &options);
    assert_eq!(moved.reason(), Some(PlacementBlock::WouldResize));
    let reflow = plan(&root, "b", CENTER, PlacementMode::Reflow, space, &options);
    let next = insert_tile(&root, "n", "b", CENTER, None);
    assert!(reflow.is_valid());
    assert_rect(reflow.rect(), layout(&next, area, &options).tiles["n"]);
}

#[test]
fn moves_are_planned_on_the_real_result() {
    let root = row([1., 1.], [t("a"), t("b")]);
    let options = square_mins(&[("a", 150.), ("b", 150.)]);
    let fixed = PlanSpace::fixed(size(400., 200.));
    assert_eq!(plan_move(&root, "a", "b", side(Top), fixed, &options), None);
    let growing = PlanSpace {
        grow_height: true,
        ..fixed
    };
    let grown = plan_move(&root, "a", "b", side(Top), growing, &options).unwrap();
    assert_eq!(grown.target_rect.y, 160.);

    let area = size(410., 200.);
    let space = PlanSpace::fixed(area);
    let swapped = plan_move(&root, "a", "b", CENTER, space, &mins(&[])).unwrap();
    assert_eq!(swapped.rect.x, 210.);
    let grouped = row([1., 1.], [tabs(1, &["a", "b"]), t("c")]);
    assert_eq!(
        plan_move(&grouped, "a", "b", CENTER, space, &mins(&[])),
        None
    );
    let into_group = plan_move(&grouped, "c", "b", CENTER, space, &mins(&[])).unwrap();
    assert_eq!(into_group.next.tile_ids(), ["a", "c", "b"]);

    let shown = layout(&root, area, &mins(&[]));
    let hit = tile_hit_at(&shown, 400., 100., &DropZone::ALL, None).unwrap();
    assert_eq!((hit.target_id.as_str(), hit.zone), ("b", side(Right)));
    assert_eq!(tile_hit_at(&shown, 205., 100., &[CENTER], None), None);
    assert_eq!(tile_hit_at(&shown, 300., 100., &[CENTER], Some("b")), None);
}

fn hit_at(
    root: &TileNode,
    options: &TileLayoutOptions,
    point: (f64, f64),
    zones: &[DropZone],
) -> Option<PlacementTarget> {
    let area = size(200., 200.);
    plan_placement_at(
        root,
        "n",
        PlanSpace::fixed(area),
        options,
        point,
        zones,
        PlacementMode::Preserve,
        |_| (root.clone(), area),
    )
}

#[test]
fn placement_hits_need_a_slot_and_a_zone() {
    let root = row([1., 1.], [t("a"), t("b")]);
    let options = mins(&[]);
    assert_eq!(hit_at(&root, &options, (100., 100.), &[CENTER]), None);
    assert_eq!(hit_at(&root, &options, (-1., 100.), &[CENTER]), None);
    assert_eq!(hit_at(&root, &options, (199., 100.), &[]), None);
}

#[test]
fn placement_reports_the_selected_zone_and_its_alternatives() {
    let zones = [side(Bottom), CENTER, side(Right), side(Left)];
    let group = tabs(1, &["inactive", "active"]);
    let center = hit_at(&group, &mins(&[]), (100., 100.), &zones).unwrap();
    assert_eq!(center.hit.target_id, "active");
    assert_eq!(center.hit.zone, CENTER);
    assert_eq!(center.available, zones);
    let edge = hit_at(&group, &mins(&[]), (199., 100.), &zones).unwrap();
    assert_rect(edge.plan.rect(), rect(105., 0., 95., 200.));

    let options = square_mins(&[("a", 110.), ("n", 110.)]);
    let zones = [side(Right), CENTER];
    let blocked = hit_at(&t("a"), &options, (199., 100.), &zones).unwrap();
    assert_eq!(blocked.plan.reason(), Some(PlacementBlock::TooSmall));
    assert_eq!(blocked.available, [CENTER]);
}

#[test]
fn a_folded_target_blocks_until_prepared_open() {
    let root = col([1., 1.], [fold("a", Top), t("b")]);
    let zones = [CENTER, side(Bottom)];
    let blocked = hit_at(&root, &mins(&[]), (100., 16.), &zones).unwrap();
    assert_eq!(blocked.plan.reason(), Some(PlacementBlock::TargetCollapsed));
    assert!(blocked.available.is_empty());
    // A persisted fold the layout ignores does not block.
    let lone = hit_at(&fold("a", Top), &mins(&[]), (100., 100.), &[CENTER]).unwrap();
    assert!(lone.plan.is_valid());

    let options = TileLayoutOptions {
        column_collapse_shrinks: true,
        ..mins(&[])
    };
    let open = col([1., 1.], [t("a"), t("b")]);
    let prepared = plan_placement_at(
        &root,
        "n",
        PlanSpace::fixed(size(200., 142.)),
        &options,
        (100., 16.),
        &zones,
        PlacementMode::Preserve,
        |target| {
            assert_eq!(target, "a");
            (open, size(200., 210.))
        },
    )
    .unwrap();
    assert_eq!(prepared.hit.rect.height, DEFAULT_COLLAPSED_PX);
    assert_rect(prepared.plan.rect(), rect(0., 0., 200., 100.));
    assert_eq!(prepared.available, zones);
}

#[test]
fn percentages_always_total_one_hundred() {
    assert_eq!(percent_tenths(&[1., 1., 1.]), [334, 333, 333]);
    assert_eq!(percent_tenths(&[1., 3.]), [250, 750]);
    assert_eq!(percent_tenths(&[0., 0.]), [0, 0]);
    let folded = row([1., 1., 2.], [fold("a", Left), t("b"), t("c")]);
    let split = folded.as_split().unwrap();
    assert_eq!(
        readout_tenths(split, &split.sizes),
        [None, Some(500), Some(500)]
    );
}

#[test]
fn guides_follow_same_axis_dividers_and_snap_only_within_reach() {
    let area = size(410., 300.);
    let mine = layout(&row([1., 1.], [t("a"), t("b")]), area, &mins(&[]));
    let others = [
        AlignLayout {
            name: "Other".into(),
            layout: Some(row([1., 3.], [t("x"), t("y")])),
        },
        AlignLayout {
            name: "Column".into(),
            layout: Some(col([1., 3.], [t("x"), t("y")])),
        },
        AlignLayout {
            name: "Empty".into(),
            layout: None,
        },
    ];
    let guides = resize_guides(&others, &mine.handles[0], area, |_| mins(&[]));
    let other = ResizeGuide {
        position_px: 105.,
        name: "Other".into(),
    };
    assert_eq!(guides, std::slice::from_ref(&other));
    assert_eq!(nearest_guide(&guides, 105. + GUIDE_SNAP_PX), Some(&other));
    assert_eq!(nearest_guide(&guides, 106. + GUIDE_SNAP_PX), None);
}

#[test]
fn auto_scroll_ignores_a_still_press_and_ramps_to_a_cap() {
    let (top, bottom) = (0., 900.);
    let near = bottom - 20.;
    assert_eq!(scroll_speed(near, near, top, bottom), 0.);
    assert_eq!(scroll_speed(near + 1., near, top, bottom), 0.);
    assert!(scroll_speed(near + 20., near, top, bottom) > 0.);
    let speed = |y| scroll_speed(y, 450., top, bottom);
    assert!(speed(890.) > speed(860.));
    assert_eq!(speed(1400.), speed(900.));
    assert!(speed(5.) < 0.);
    assert_eq!(speed(450.), 0.);
}

#[test]
fn tab_drag_targets_use_midpoints_or_overlap() {
    let spans: Vec<TabSpan> = (0..3)
        .map(|i| TabSpan {
            left: f64::from(i) * 100.,
            width: 100.,
        })
        .collect();
    assert_eq!(midpoint_target(&spans[1..], 149.), 0);
    assert_eq!(midpoint_target(&spans[1..], 260.), 2);
    assert_eq!(edge_overlap_target(&spans, 0, 40., 0), 0);
    assert_eq!(edge_overlap_target(&spans, 0, 41., 0), 1);
    // A displaced neighbor returns only below the higher threshold.
    assert_eq!(edge_overlap_target(&spans, 0, 21., 1), 1);
    assert_eq!(edge_overlap_target(&spans, 0, 20., 1), 0);
    assert_eq!(edge_overlap_target(&spans, 2, -141., 2), 0);
}
