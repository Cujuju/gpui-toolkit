//! Sizes, splitters, rail overflow, hover timing and window placement of the accordion dock.

use std::collections::BTreeMap;
use std::time::Duration;

use cujuju_workspace::dock::*;
use serde_json::json;

fn columns(ids: &[&str]) -> DockState {
    let mut state = DockState::new(DockOptions {
        orientation: Orientation::Horizontal,
        policy: OpenPolicy::Multi,
        mode: DockMode::Fill,
        ..Default::default()
    });
    for id in ids {
        state.register(PanelSpec::new(*id)).unwrap();
        state.set_open(id, true);
    }
    state.take_events();
    state
}

fn measured(sizes: &[(&str, f64)]) -> BTreeMap<String, f64> {
    sizes
        .iter()
        .map(|(id, px)| ((*id).to_owned(), *px))
        .collect()
}

fn sizes(state: &DockState, ids: &[&str]) -> Vec<Option<f64>> {
    ids.iter().map(|id| state.size_of(id)).collect()
}

const THREE: [&str; 3] = ["a", "b", "c"];

fn three() -> (DockState, BTreeMap<String, f64>) {
    let boxes = measured(&[("a", 200.0), ("b", 300.0), ("c", 100.0)]);
    let mut state = columns(&THREE);
    state.options.mode = DockMode::Natural;
    (state, boxes)
}

#[test]
fn a_split_drag_previews_then_commits_once() {
    let (mut state, boxes) = three();
    assert!(state.begin_split("a", &boxes));
    assert!(!state.begin_split("b", &boxes));
    state.drag_split(50.0);
    state.drag_split(80.0);
    assert_eq!(
        sizes(&state, &THREE),
        [Some(280.0), Some(220.0), Some(100.0)]
    );
    assert!(state.take_events().is_empty());
    assert!(state.layout().sizes.is_empty());
    state.end_split(true);
    assert_eq!(state.take_events(), [DockEvent::SizesChanged]);
    assert_eq!(state.layout().sizes["a"], 280.0);
}

#[test]
fn a_canceled_split_restores_automatic_sizes() {
    let (mut state, boxes) = three();
    state.begin_split("a", &boxes);
    state.drag_split(80.0);
    state.end_split(false);
    assert_eq!(sizes(&state, &THREE), [None; 3]);
    assert!(state.take_events().is_empty() && !state.is_splitting());
}

#[test]
fn a_split_stops_at_both_minimums_and_mirrors_for_a_right_rail() {
    let (mut state, boxes) = three();
    state.update_spec("b", |spec| spec.min_size = Some(120.0));
    state.begin_split("a", &boxes);
    state.drag_split(-150.0);
    assert_eq!(state.size_of("a"), Some(DEFAULT_MIN_SIZE_PX));
    state.drag_split(185.0);
    assert_eq!(sizes(&state, &["a", "b"]), [Some(380.0), Some(120.0)]);
    state.end_split(false);

    state.options.rail_side = RailSide::Right;
    state.begin_split("a", &boxes);
    state.drag_split(-50.0);
    assert_eq!(state.size_of("a"), Some(250.0));
}

#[test]
fn overdragging_closes_a_panel_on_release_and_forgets_its_size() {
    let (mut state, boxes) = three();
    state.begin_split("a", &boxes);
    state.drag_split(-(200.0 - DEFAULT_MIN_SIZE_PX + COLLAPSE_OVERDRAG_PX));
    assert_eq!(state.collapse_candidate(), None);
    state.drag_split(-181.0);
    assert_eq!(state.collapse_candidate(), Some("a"));
    assert!(state.is_open("a"));
    state.end_split(true);
    assert!(!state.is_open("a"));
    assert_eq!(state.size_of("a"), None);
    assert_eq!(state.size_of("b"), Some(440.0));

    // A drag that comes back does not close anything.
    let (mut state, boxes) = three();
    state.begin_split("a", &boxes);
    state.drag_split(500.0);
    assert_eq!(state.collapse_candidate(), Some("b"));
    state.drag_split(0.0);
    state.end_split(true);
    assert_eq!(state.open_ids().count(), 3);
}

#[test]
fn a_leaf_clamps_instead_of_closing() {
    let mut state = columns(&["a"]);
    let leaf = LeafSpec {
        parent: None,
        open: true,
    };
    state.register(PanelSpec::leaf("detail", leaf)).unwrap();
    let boxes = measured(&[("a", 200.0), ("detail", 200.0)]);
    state.begin_split("a", &boxes);
    state.drag_split(400.0);
    assert_eq!(state.collapse_candidate(), None);
    state.end_split(true);
    assert_eq!(state.size_of("detail"), Some(FILL_COLUMN_MIN_PX));
}

#[test]
fn a_split_whose_neighbor_left_commits_nothing() {
    let (mut state, boxes) = three();
    state.begin_split("a", &boxes);
    state.drag_split(20.0);
    state.unregister("b");
    state.end_split(true);
    assert!(state.layout().sizes.is_empty());
}

#[test]
fn keyboard_moves_step_clamp_and_report_bounds() {
    let (mut state, boxes) = three();
    let bounds = state.split_bounds("a", &boxes).unwrap();
    assert_eq!((bounds.value, bounds.min, bounds.max), (200.0, 60.0, 440.0));
    assert_eq!(state.split_bounds("c", &boxes), None);

    state.nudge_split("a", &boxes, SplitNudge::Fine(1));
    assert_eq!(state.size_of("a"), Some(200.0 + SPLIT_STEP_PX));
    state.nudge_split("a", &boxes, SplitNudge::Coarse(-1));
    assert_eq!(state.size_of("a"), Some(200.0 - SPLIT_COARSE_STEP_PX));
    state.nudge_split("a", &boxes, SplitNudge::Largest);
    assert_eq!(sizes(&state, &["a", "b"]), [Some(440.0), Some(60.0)]);
    state.take_events();

    let at_end = measured(&[("a", 440.0), ("b", 60.0), ("c", 100.0)]);
    state.nudge_split("a", &at_end, SplitNudge::Coarse(5));
    assert!(state.take_events().is_empty());
    assert!(state.is_open("b"));
}

#[test]
fn members_share_a_filled_dock() {
    let mut state = columns(&["a", "b"]);
    assert!(state.member_flex("a").grow && state.member_flex("b").grow);

    // Sized panels hold still, except the last, which fills the rest.
    state.set_size("a", 200.0);
    state.set_size("b", 100.0);
    let fixed = state.member_flex("a");
    assert!(!fixed.grow && !fixed.shrink && fixed.basis == FlexBasis::Px(200.0));
    assert!(state.member_flex("b").grow);

    // A declared grower takes over from the last panel.
    state.update_spec("a", |spec| spec.grow = true);
    assert!(state.member_flex("a").grow && !state.member_flex("b").grow);
    state.reset_sizes();
    assert_eq!(state.member_flex("b").basis, FlexBasis::Content);

    // A closed grower does not leave the rest of the dock empty.
    state.set_open("a", false);
    assert!(state.member_flex("b").grow);
}

#[test]
fn natural_members_keep_their_own_size() {
    let mut state = columns(&["a"]);
    state.options.mode = DockMode::Natural;
    assert_eq!(state.member_flex("a").basis, FlexBasis::DefaultColumn);
    state.set_size("a", 90.0);
    let flex = state.member_flex("a");
    assert!(!flex.grow && flex.basis == FlexBasis::Px(90.0));
    state.update_spec("a", |spec| spec.shrink_to_content = true);
    let flex = state.member_flex("a");
    assert!(flex.shrink && flex.basis == FlexBasis::Content && flex.max_px == Some(90.0));
}

#[test]
fn content_sizes_are_limited_and_keep_room_for_a_digit() {
    assert_eq!(content_size(180.4, 2.0, 7.0, 150.0, 1000.0), Some(189.0));
    assert_eq!(content_size(900.0, 0.0, 7.0, 150.0, 1000.0), Some(400.0));
    assert_eq!(content_size(20.0, 0.0, 0.0, 150.0, 100.0), Some(150.0));
    assert_eq!(content_size(0.0, 2.0, 7.0, 150.0, 1000.0), None);
    assert_eq!(content_size(900.0, 0.0, 0.0, 150.0, 0.0), Some(900.0));
}

#[test]
fn flyout_width_follows_the_column_only_when_the_size_is_a_width() {
    let mut state = columns(&["a"]);
    assert_eq!(state.flyout_width("a"), FlyoutWidth::Column(None));
    state.set_size("a", 310.0);
    assert_eq!(state.flyout_width("a"), FlyoutWidth::Column(Some(310.0)));
    state.options.orientation = Orientation::Vertical;
    assert_eq!(state.flyout_width("a"), FlyoutWidth::ContentAtLeastDock);
}

#[test]
fn the_rail_shows_what_fits_in_order() {
    let forty = [40.0; 4];
    assert_eq!(visible_rail_count(&forty, 160.0, None), 4);
    assert_eq!(visible_rail_count(&forty, 159.0, None), 2);
    assert_eq!(visible_rail_count(&forty, 159.0, Some(20.0)), 3);
    assert_eq!(
        visible_rail_count(&forty, 10.0, None),
        MIN_VISIBLE_RAIL_ITEMS
    );
    // A short button never jumps ahead of a tall one that did not fit.
    assert_eq!(
        visible_rail_count(&[40.0, 90.0, 10.0], 100.0, Some(20.0)),
        1
    );
    assert_eq!(visible_rail_count(&[40.2, 40.2], 81.0, Some(20.0)), 1);
    assert_eq!(visible_rail_count(&forty, 0.0, None), 4);
}

#[test]
fn the_rail_has_one_tab_stop() {
    let mut state = columns(&["a", "b", "c"]);
    state.set_open("a", false);
    assert_eq!(rail_tab_stop(&["a", "b"], None, &state), Some("b"));
    assert_eq!(rail_tab_stop(&["a", "b"], Some("a"), &state), Some("a"));
    assert_eq!(rail_tab_stop(&["a", "b"], Some("c"), &state), Some("b"));
    assert_eq!(rail_tab_stop(&["a"], None, &state), Some("a"));
    assert_eq!(rail_tab_stop(&[], None, &state), None);
}

fn hovering() -> (DockState, AutoHide) {
    let mut state = columns(&["a", "b"]);
    state.collapse_all();
    state.options.auto_hide = true;
    state.options.hover_to_open = true;
    (state, AutoHide::default())
}

#[test]
fn hover_opens_after_a_wait_and_leaving_closes() {
    let (mut state, mut hover) = hovering();
    let timer = hover.activator_entered("a", false, &state).unwrap();
    assert_eq!(timer.delay, HOVER_OPEN_DELAY);
    assert!(!state.is_open("a"));
    assert_eq!(hover.fire(&timer, &mut state), None);
    assert!(state.is_flyout("a"));

    // Crossing from the button into the flyout keeps it open.
    let leave = hover.activator_left("a").unwrap();
    assert_eq!(leave.delay, HOVER_LEAVE_GRACE);
    hover.surface_entered("a");
    assert_eq!(hover.fire(&leave, &mut state), None);

    let leave = hover.surface_left("a").unwrap();
    assert_eq!(hover.fire(&leave, &mut state).as_deref(), Some("a"));
}

#[test]
fn a_press_or_click_keeps_a_flyout_open() {
    let (mut state, mut hover) = hovering();
    let timer = hover.activator_entered("a", false, &state).unwrap();
    hover.fire(&timer, &mut state);
    let leave = hover.surface_left("a").unwrap();
    hover.commit("a");
    assert_eq!(hover.fire(&leave, &mut state), None);
    assert_eq!(hover.surface_left("a"), None);

    // Reopened by click after a hover, it does not inherit the hover.
    state.set_open("a", false);
    hover.sync(&state);
    state.set_open("a", true);
    assert_eq!(hover.cause("a"), OpenCause::Click);
}

#[test]
fn stale_and_unwanted_hovers_do_nothing() {
    let (mut state, mut hover) = hovering();
    let first = hover.activator_entered("a", false, &state).unwrap();
    hover.activator_left("a");
    hover.fire(&first, &mut state);
    let second = hover.activator_entered("b", false, &state).unwrap();
    hover.fire(&first, &mut state);
    assert_eq!(state.open_ids().count(), 0);
    state.toggle_pin("b");
    hover.fire(&second, &mut state);
    assert!(!state.is_open("b"));

    assert_eq!(hover.activator_entered("a", true, &state), None);
    assert_eq!(hover.activator_entered("b", false, &state), None);
    state.options.hover_open_delay = Some(Duration::ZERO);
    assert!(
        hover
            .activator_entered("a", false, &state)
            .unwrap()
            .delay
            .is_zero()
    );
    state.options.hover_to_open = false;
    assert_eq!(hover.activator_entered("a", false, &state), None);
}

#[test]
fn window_places_survive_saving_and_reject_impossible_ones() {
    let place = WindowGeometry::new(-1400.0, 40.0, 500.0, 600.0).unwrap();
    let saved = serde_json::to_value(place).unwrap();
    assert_eq!(WindowGeometry::from_saved(&saved), Some(place));
    assert_eq!(
        WindowGeometry::new(0.0, 0.0, MIN_WINDOW_PX - 1.0, 600.0),
        None
    );
    assert_eq!(WindowGeometry::new(f64::NAN, 0.0, 500.0, 600.0), None);
    for damaged in [
        json!({"version": 2, "left": 0, "top": 0, "width": 500, "height": 600}),
        json!({"version": 1, "left": 0, "top": null, "width": 500, "height": 600}),
        json!({"version": 1, "left": 0, "top": 0, "width": 0, "height": 0}),
        json!(null),
    ] {
        assert_eq!(WindowGeometry::from_saved(&damaged), None);
    }
}

#[test]
fn a_window_must_be_reachable_on_some_display() {
    let main = [0.0, 0.0, 1920.0, 1080.0];
    let left = [-1920.0, 0.0, 1920.0, 1080.0];
    let place = WindowGeometry::new(-1400.0, 40.0, 500.0, 600.0).unwrap();
    assert_eq!(place.resolve(&[main, left], None), Some((1, place)));
    assert_eq!(place.resolve(&[main], None), None);
    let above = WindowGeometry::new(100.0, -400.0, 500.0, 600.0).unwrap();
    assert_eq!(above.resolve(&[main], None), None);

    // Displays of different scale can report the same coordinates.
    let shared = WindowGeometry::new(100.0, 40.0, 500.0, 600.0).unwrap();
    assert_eq!(shared.resolve(&[main, main], Some(1)), Some((1, shared)));
    assert_eq!(shared.resolve(&[main, left], Some(1)), Some((0, shared)));

    // A center off every display moves on, keeping the size.
    let low = WindowGeometry::new(100.0, 1000.0, 500.0, 600.0).unwrap();
    let (display, moved) = low.resolve(&[main], None).unwrap();
    assert_eq!((display, moved.left, moved.top), (0, 100.0, 779.0));
    assert_eq!((moved.width, moved.height), (low.width, low.height));

    // Moving a window this tall would push its title bar off the top.
    let tall = WindowGeometry::new(100.0, 40.0, 500.0, 2000.0).unwrap();
    assert_eq!(tall.resolve(&[[0.0, 0.0, 1600.0, 900.0]], None), None);

    let owner = WindowGeometry::new(100.0, 100.0, 1000.0, 800.0).unwrap();
    let centered = WindowGeometry::centered_on(&owner);
    assert_eq!((centered.left, centered.top), (340.0, 160.0));
    assert_eq!(centered.width, DEFAULT_WINDOW_WIDTH_PX);
    let short = WindowGeometry::new(100.0, 0.0, 1000.0, 400.0).unwrap();
    let centered = WindowGeometry::centered_on(&short);
    assert_eq!(
        centered.within(main).top,
        0.0,
        "the title bar stays on screen"
    );
}

#[test]
fn filled_columns_stop_at_their_rendered_minimum() {
    let mut state = columns(&["a", "b"]);
    let boxes = measured(&[("a", 400.0), ("b", 400.0)]);
    let bounds = state.split_bounds("a", &boxes).unwrap();
    assert_eq!(bounds.min, FILL_COLUMN_MIN_PX);
    state.nudge_split("a", &boxes, SplitNudge::Smallest);
    assert_eq!(state.size_of("a"), Some(FILL_COLUMN_MIN_PX));
}

#[test]
fn keys_do_not_save_a_split_preview() {
    let (mut state, boxes) = three();
    state.begin_split("a", &boxes);
    state.drag_split(50.0);
    let shown = measured(&[("a", 250.0), ("b", 250.0), ("c", 100.0)]);
    state.nudge_split("a", &shown, SplitNudge::Fine(1));
    state.end_split(false);
    assert_eq!(sizes(&state, &THREE), [None, None, None]);
}
