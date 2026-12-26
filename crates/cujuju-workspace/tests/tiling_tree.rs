mod support;

use std::collections::{BTreeMap, HashSet};

use cujuju_workspace::tiling::DockSide::{Bottom, Left, Right, Top};
use cujuju_workspace::tiling::*;
use support::*;

const STRIP: f64 = 30.0;
const SIZE: TileSize = TileSize {
    width: 320.0,
    height: 100.0,
};

fn known(ids: &[&str]) -> HashSet<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

fn saved_tile(id: &str) -> SavedNode {
    SavedNode::from(&t(id))
}

fn strip_options() -> TileLayoutOptions {
    TileLayoutOptions {
        bar_px: STRIP,
        strip_px: STRIP,
        ..mins(&[])
    }
}

fn three() -> TileNode {
    row([1., 1., 1.], [t("a"), t("b"), t("c")])
}

#[test]
fn docks_beside_a_target_dividing_only_its_share() {
    let root = row([1., 1.], [t("a"), t("b")]);
    assert_eq!(
        dock(&root, "c", "b", Right, None),
        row([1., 0.5, 0.5], [t("a"), t("b"), t("c")])
    );
    assert_eq!(
        dock(&root, "c", "a", Top, None),
        row([1., 1.], [col([1., 1.], [t("c"), t("a")]), t("b")])
    );
}

#[test]
fn moves_an_existing_tile_instead_of_duplicating_it() {
    let next = dock(&three(), "a", "c", Bottom, None);
    assert_eq!(next.tile_ids(), ["b", "c", "a"]);
    let parent = next.find_slot("a").unwrap().parent.unwrap();
    assert_eq!(parent.dir, SplitDir::Column);
}

#[test]
fn removal_unwraps_a_one_child_split() {
    let root = row([1., 1.], [col([1., 1.], [t("a"), t("b")]), t("c")]);
    assert_eq!(
        remove_tile(&root, "a"),
        Some(row([1., 1.], [t("b"), t("c")]))
    );
    assert_eq!(remove_tile(&t("a"), "a"), None);
}

#[test]
fn canonicalize_flattens_same_direction_nesting_in_proportion() {
    let nested = row([2., 1.], [row([1., 3.], [t("a"), t("b")]), t("c")]);
    assert_eq!(
        canonicalize(nested),
        row([0.5, 1.5, 1.], [t("a"), t("b"), t("c")])
    );
}

#[test]
fn insert_uses_explicit_shares_and_refuses_an_existing_id() {
    let root = row([1., 1.], [t("a"), t("b")]);
    let shares = InsertionShares {
        target: 0.6,
        inserted: 0.4,
    };
    let left = DropZone::Side(Left);
    assert_eq!(
        insert_tile(&root, "c", "a", left, Some(shares)),
        row([0.4, 0.6, 1.], [t("c"), t("a"), t("b")])
    );
    assert_eq!(insert_tile(&root, "b", "a", left, None), root);
}

#[test]
fn swaps_places_and_resizes_a_split_by_path() {
    let root = row([1., 1.], [t("a"), col([1., 1.], [t("b"), t("c")])]);
    assert_eq!(swap_tiles(&root, "a", "c").tile_ids(), ["c", "b", "a"]);
    assert_eq!(
        *child(&resize_split(&root, &[1], &[3., 1.]), 1),
        col([3., 1.], [t("b"), t("c")])
    );
    assert_eq!(resize_split(&root, &[1], &[0., 1.]), root);
}

#[test]
fn appends_to_the_right_edge_with_an_average_share() {
    assert_eq!(append_tile(None, "a"), t("a"));
    assert_eq!(
        append_tile(Some(&row([1., 3.], [t("a"), t("b")])), "c"),
        row([1., 3., 2.], [t("a"), t("b"), t("c")])
    );
}

#[test]
fn normalize_drops_invalid_duplicate_and_unknown_tiles() {
    let saved = SavedNode::Split {
        dir: SplitDir::Row,
        sizes: vec![Some(2.), None, Some(4.)],
        children: vec![
            saved_tile("a"),
            saved_tile("a"),
            saved_tile("gone"),
            SavedNode::Invalid,
        ],
    };
    assert_eq!(normalize(&saved, Some(&known(&["a"]))), Some(t("a")));
    let pair = SavedNode::from(&row([2., 4.], [t("a"), t("b")]));
    assert_eq!(
        normalize(&pair, Some(&known(&["a", "b"]))),
        Some(row([0.5, 1.], [t("a"), t("b")]))
    );
    assert_eq!(normalize(&SavedNode::Invalid, None), None);
}

#[test]
fn drop_zones_prefer_edges_and_fall_back_to_the_center() {
    let all = &DropZone::ALL;
    assert_eq!(drop_zone_at(all, 0.05, 0.5), Some(DropZone::Side(Left)));
    assert_eq!(drop_zone_at(all, 0.5, 0.95), Some(DropZone::Side(Bottom)));
    assert_eq!(drop_zone_at(all, 0.5, 0.5), Some(DropZone::Center));
    let sides = &DropZone::SIDES;
    assert_eq!(drop_zone_at(sides, 0.5, 0.45), Some(DropZone::Side(Top)));
    assert_eq!(drop_zone_at(sides, f64::NAN, 0.5), None);
}

#[test]
fn expanding_selected_slots_keeps_shares_and_reaches_inactive_tabs() {
    let group = TileSlot::group(1, ["inactive", "active"]).unwrap();
    let root = row(
        [1., 3., 2.],
        [
            TileNode::Slot(group.clone().with_collapse(TileCollapse::toward(Left))),
            col([1., 3.], [fold("nested", Top), t("fixed")]),
            fold("other", Right),
        ],
    );
    assert_eq!(
        expand_slots(&root, &known(&["inactive", "nested"])),
        row(
            [1., 3., 2.],
            [
                TileNode::Slot(group.with_last_collapse_edge(Left)),
                col([1., 3.], [opened("nested", Top), t("fixed")]),
                fold("other", Right),
            ],
        )
    );
    assert_eq!(expand_slots(&root, &known(&["fixed", "missing"])), root);
}

#[test]
fn a_fold_gives_its_space_to_one_neighbor_and_reopens_exactly() {
    let options = strip_options();
    let before = layout(&three(), SIZE, &options);
    let folded = set_slot_collapsed(&three(), "a", Some(Left));
    let after = layout(&folded, SIZE, &options);
    assert_eq!(after.tiles["a"].width, STRIP);
    assert_eq!(after.tiles["c"], before.tiles["c"]);
    assert_close(
        after.tiles["b"].width,
        before.tiles["a"].width + before.tiles["b"].width - STRIP,
    );
    let peek = after.slot_of("a").unwrap().peek.unwrap();
    assert_eq!(peek.edge, Left);
    assert_close(peek.extent_px, SIZE.width - STRIP);

    let reopened = set_slot_collapsed(&folded, "a", None);
    assert_eq!(layout(&reopened, SIZE, &options).tiles, before.tiles);
    let slot = reopened.find_slot("a").unwrap().slot;
    assert_eq!(slot.last_collapse_edge(), Some(Left));
}

#[test]
fn refuses_a_collapse_with_no_open_neighbor() {
    assert_eq!(
        can_collapse(&t("a"), "a", Left),
        Err(CollapseBlock::LoneTile)
    );
    assert_eq!(
        can_collapse(&three(), "a", Top),
        Err(CollapseBlock::OffAxis)
    );
    assert_eq!(
        can_collapse(&three(), "c", Left),
        Err(CollapseBlock::NoOpenNeighbor)
    );
    assert_eq!(can_collapse(&three(), "c", Right), Ok(()));
    assert_eq!(set_slot_collapsed(&three(), "c", Some(Left)), three());
}

#[test]
fn a_removed_strip_leaves_its_share_with_its_holder() {
    let folded = set_slot_collapsed(&three(), "a", Some(Left));
    assert_eq!(
        remove_tile(&folded, "a"),
        Some(row([2., 1.], [t("b"), t("c")]))
    );
}

#[test]
fn docking_onto_a_collapsed_slot_opens_it() {
    let folded = set_slot_collapsed(&three(), "a", Some(Left));
    assert_eq!(edge(&dock(&folded, "c", "a", Bottom, None), "a"), None);
}

#[test]
fn resizing_across_a_strip_keeps_its_thickness() {
    let folded = set_slot_collapsed(&three(), "b", Some(Left));
    let options = strip_options();
    let before = layout(&folded, SIZE, &options);
    let draft = DraftShares {
        path: vec![],
        sizes: resized_shares(&handle(&before, 0, 2), 20., ResizeSnap::Free),
    };
    let options = TileLayoutOptions {
        draft: Some(draft),
        ..options
    };
    let after = layout(&folded, SIZE, &options);
    assert_eq!(after.tiles["b"].width, STRIP);
    assert_close(after.tiles["a"].width, before.tiles["a"].width + 20.);
}

#[test]
fn expands_and_collapses_one_slot_alone() {
    let alone = expand_slot_alone(&three(), "b");
    assert_eq!(edge(&alone, "a"), Some(Left));
    assert_eq!(edge(&alone, "b"), None);
    assert_eq!(edge(&alone, "c"), Some(Right));
    let holders = share_holders(alone.as_split().unwrap());
    assert_eq!(holders, BTreeMap::from([(0, 1), (2, 1)]));
    assert_eq!(
        can_expand_alone(&alone, "b"),
        Err(CollapseBlock::NeighborsAlreadyCollapsed)
    );

    let back = collapse_slot_alone(&alone, "b");
    assert_eq!(edge(&back, "a"), None);
    assert_eq!(edge(&back, "c"), None);
    assert!(edge(&back, "b").is_some());
    assert_eq!(
        can_collapse_alone(&t("a"), "a"),
        Err(CollapseBlock::LoneTile)
    );
}

#[test]
fn normalize_keeps_folds_that_hold_and_clears_the_rest() {
    let valid = row([1., 1.], [fold("a", Left), t("b")]);
    assert_eq!(normalize(&SavedNode::from(&valid), None), Some(valid));
    let off_axis = col([1., 1.], [fold("a", Left), t("b")]);
    assert_eq!(
        normalize(&SavedNode::from(&off_axis), None),
        Some(col([1., 1.], [opened("a", Left), t("b")]))
    );
    let all = row([1., 1.], [fold("a", Left), fold("b", Right)]);
    assert_eq!(
        normalize(&SavedNode::from(&all), None),
        Some(row([1., 1.], [opened("a", Left), opened("b", Right)]))
    );
}

#[test]
fn a_tile_joins_a_slot_as_its_active_tab_and_leaves_again() {
    let pair = row([1., 1.], [t("a"), t("b")]);
    let grouped = add_to_tabs(&pair, "b", "a");
    assert_eq!(grouped, tabs(1, &["a", "b"]));
    assert_eq!(remove_tile(&grouped, "b"), Some(t("a")));
    assert_eq!(
        insert_tile(&pair, "c", "b", DropZone::Center, None),
        row([1., 1.], [t("a"), tabs(1, &["b", "c"])])
    );
}

#[test]
fn a_tab_docks_beside_its_own_group() {
    assert_eq!(
        dock(&tabs(0, &["a", "b"]), "a", "a", Right, None),
        row([1., 1.], [t("b"), t("a")])
    );
}

#[test]
fn tab_moves_and_removals_keep_the_active_tab_valid() {
    let group = tabs(0, &["a", "b", "c"]);
    assert_eq!(move_tab(&group, "a", 2), tabs(2, &["b", "c", "a"]));
    assert_eq!(set_active_tab(&group, "c", 1), tabs(1, &["a", "b", "c"]));
    assert_eq!(set_active_tab(&group, "a", 5), group);
    assert_eq!(
        remove_tile(&tabs(2, &["a", "b", "c"]), "c"),
        Some(tabs(1, &["a", "b"]))
    );
    let root = row([1., 1.], [tabs(0, &["a", "b"]), t("c")]);
    assert_eq!(
        swap_tiles(&root, "c", "a"),
        row([1., 1.], [tabs(0, &["c", "b"]), t("a")])
    );
}

#[test]
fn normalize_filters_tabs_and_keeps_the_active_one() {
    let group = SavedNode::from(&tabs(2, &["a", "x", "b"]));
    assert_eq!(
        normalize(&group, Some(&known(&["a", "b"]))),
        Some(tabs(1, &["a", "b"]))
    );
    let repeated = SavedNode::Slot {
        active: Some(0),
        tabs: vec![Some("a".into()), Some("a".into())],
        state: SavedSlotState::default(),
    };
    assert_eq!(normalize(&repeated, None), Some(t("a")));
}

/// Deterministic generator; the seed makes failures repeat.
struct Lcg(u64);

impl Lcg {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % limit
    }
}

fn assert_canonical(node: &TileNode, parent: Option<SplitDir>) {
    let Some(split) = node.as_split() else {
        return;
    };
    assert_ne!(Some(split.dir), parent, "same-direction nesting");
    assert!(split.children.len() > 1, "split without a pair");
    assert_eq!(split.sizes.len(), split.children.len());
    assert!(split.sizes.iter().all(|s| s.is_finite() && *s > 0.));
    let folded = split.children.iter().filter_map(TileNode::as_slot);
    for collapse in folded.filter_map(TileSlot::collapsed) {
        assert_eq!(collapse.edge.axis(), split.dir, "off-axis fold");
    }
    assert!(
        collapsed_indices(split).len() < split.children.len(),
        "split with no open child"
    );
    for child in &split.children {
        assert_canonical(child, Some(split.dir));
    }
}

#[test]
fn random_edits_keep_every_tile_and_a_canonical_tree() {
    const TILES: [&str; 6] = ["a", "b", "c", "d", "e", "f"];
    const EDITS: usize = 4000;
    let mut random = Lcg(7);
    let mut root = TILES
        .iter()
        .fold(None, |root, id| Some(append_tile(root.as_ref(), id)))
        .unwrap();
    for step in 0..EDITS {
        let id = TILES[random.below(TILES.len())];
        let other = TILES[random.below(TILES.len())];
        let side = DockSide::ALL[random.below(4)];
        root = match random.below(9) {
            0 | 1 => dock(&root, id, other, side, None),
            2 => add_to_tabs(&root, id, other),
            3 => swap_tiles(&root, id, other),
            4 => set_slot_collapsed(&root, id, Some(side)),
            5 => set_slot_collapsed(&root, id, None),
            6 => expand_slot_alone(&root, id),
            7 => collapse_slot_alone(&root, id),
            _ => match remove_tile(&root, id) {
                Some(rest) => append_tile(Some(&rest), id),
                None => root,
            },
        };
        let mut ids = root.tile_ids();
        ids.sort();
        assert_eq!(ids, TILES, "tiles changed at step {step}");
        assert_canonical(&root, None);
        let shown = layout(&root, size(900., 700.), &mins(&[]));
        for rect in shown.tiles.values() {
            assert!(rect.width >= 0. && rect.height >= 0.);
            assert!(rect.x + rect.width <= 900. + 1e-6);
            assert!(rect.y + rect.height <= 700. + 1e-6);
        }
        assert_eq!(
            normalize(&SavedNode::from(&root), None).unwrap().tile_ids(),
            root.tile_ids()
        );
    }
}
