//! Open, pin, order and restore rules of the accordion dock.

use cujuju_workspace::dock::*;
use serde_json::json;

fn dock(options: DockOptions, ids: &[&str]) -> DockState {
    let mut state = DockState::new(options);
    for id in ids {
        state.register(PanelSpec::new(*id)).unwrap();
    }
    state
}

fn multi() -> DockOptions {
    DockOptions {
        policy: OpenPolicy::Multi,
        ..Default::default()
    }
}

/// Columns beside a rail, with pinned ones before it.
fn divided() -> DockOptions {
    DockOptions {
        orientation: Orientation::Horizontal,
        rail_divider: Some(true),
        ..multi()
    }
}

fn leaf(id: &str, parent: Option<&str>, open: bool) -> PanelSpec {
    let parent = parent.map(str::to_owned);
    PanelSpec::leaf(id, LeafSpec { parent, open })
}

fn open_all(state: &mut DockState, ids: &[&str]) {
    for id in ids {
        state.set_open(id, true);
    }
    state.take_events();
}

fn open(state: &DockState) -> Vec<&str> {
    state.open_ids().collect()
}

fn order(state: &DockState) -> Vec<&str> {
    state.order().collect()
}

fn pinned(state: &DockState) -> Vec<&str> {
    state.pinned_ids().collect()
}

fn painted(state: &DockState) -> Vec<String> {
    state.partition().sequence().map(str::to_owned).collect()
}

fn opened(id: &str, open: bool) -> DockEvent {
    DockEvent::OpenChanged {
        id: id.into(),
        open,
    }
}

fn close_requests(events: &[DockEvent]) -> Vec<&str> {
    let ids = events.iter().filter_map(|event| match event {
        DockEvent::LeafCloseRequested { id } => Some(id.as_str()),
        _ => None,
    });
    ids.collect()
}

#[test]
fn single_policy_keeps_pinned_panels_and_leaves() {
    let mut state = dock(DockOptions::default(), &["a", "b", "c"]);
    state.register(leaf("detail", None, true)).unwrap();
    state.set_open("a", true);
    state.toggle_pin("a");
    state.set_open("b", true);
    state.take_events();
    state.set_open("c", true);
    assert_eq!(open(&state), ["detail", "a", "c"]);
    assert_eq!(state.take_events(), [opened("c", true), opened("b", false)]);
}

#[test]
fn the_first_default_open_wins_under_single() {
    let mut state = DockState::new(DockOptions::default());
    for id in ["a", "b"] {
        let spec = PanelSpec {
            default_open: true,
            ..PanelSpec::new(id)
        };
        state.register(spec).unwrap();
    }
    assert_eq!(open(&state), ["a"]);
}

#[test]
fn a_duplicate_id_is_refused_and_the_first_panel_stays() {
    let mut state = dock(multi(), &["a"]);
    let duplicate = PanelSpec {
        pinnable: false,
        ..PanelSpec::new("a")
    };
    assert_eq!(state.register(duplicate), Err(DuplicatePanel("a".into())));
    assert!(state.spec("a").unwrap().pinnable);
}

#[test]
fn the_limit_closes_the_oldest_unpinned_panel() {
    let options = DockOptions {
        max_open: Some(2),
        ..multi()
    };
    let mut state = dock(options, &["a", "b", "c", "d"]);
    open_all(&mut state, &["a", "b"]);
    state.toggle_pin("a");
    state.take_events();
    state.set_open("c", true);
    assert_eq!(open(&state), ["a", "c"]);
    assert_eq!(state.take_events(), [opened("c", true), opened("b", false)]);

    state.expand_all();
    assert_eq!(open(&state).len(), 2);

    // With every other panel pinned, the new one stays and the limit gives way.
    state.collapse_all();
    state.set_open("b", true);
    state.toggle_pin("b");
    state.set_open("d", true);
    assert_eq!(open(&state), ["a", "b", "d"]);
}

#[test]
fn bulk_actions_respect_policy_pins_and_leaves() {
    let mut single = dock(DockOptions::default(), &["a", "b"]);
    single.expand_all();
    assert!(open(&single).is_empty());

    let mut state = dock(multi(), &["a", "b", "c"]);
    state.register(leaf("detail", None, true)).unwrap();
    state.expand_all();
    state.toggle_pin("b");
    state.collapse_all();
    assert_eq!(open(&state), ["detail", "b"]);
}

#[test]
fn append_placement_moves_an_opened_panel_last() {
    let options = DockOptions {
        open_placement: OpenPlacement::Append,
        ..multi()
    };
    let mut state = dock(options, &["a", "b", "c"]);
    state.set_open("a", true);
    assert_eq!(order(&state), ["b", "c", "a"]);
}

#[test]
fn collapsing_a_column_keeps_its_pin_and_closing_drops_it() {
    let mut state = dock(divided(), &["a"]);
    open_all(&mut state, &["a"]);
    state.toggle_pin("a");
    state.set_open("a", false);
    assert!(state.is_pinned("a"));
    state.set_open("a", true);
    state.take_events();
    state.close_and_unpin("a");
    let unpinned = DockEvent::PinChanged {
        id: "a".into(),
        pinned: false,
    };
    assert_eq!(state.take_events(), [unpinned, opened("a", false)]);
}

#[test]
fn unregistered_panels_are_remembered_but_not_painted() {
    let mut state = dock(multi(), &["a", "b", "c"]);
    open_all(&mut state, &["a", "b"]);
    state.move_to("a", 2);
    state.unregister("a");
    assert!(state.is_open("a"));
    assert_eq!(painted(&state), ["b"]);
    state.register(PanelSpec::new("a")).unwrap();
    assert_eq!(order(&state), ["b", "c", "a"]);
    assert_eq!(painted(&state), ["b", "a"]);
}

#[test]
fn only_the_host_closes_a_leaf() {
    let mut state = dock(multi(), &["files"]);
    open_all(&mut state, &["files"]);
    state.register(leaf("detail", None, true)).unwrap();
    state.take_events();
    state.set_open("detail", false);
    assert!(state.is_open("detail"));
    assert_eq!(close_requests(&state.take_events()), ["detail"]);
    state.set_leaf("detail", false);
    assert!(!state.is_open("detail"));
    state.set_open("detail", true);
    assert!(!state.is_open("detail"));

    state.set_leaf("detail", true);
    state.unregister("detail");
    assert_eq!(open(&state), ["files"]);
}

#[test]
fn closing_a_parent_closes_its_chain_and_asks_each_leaf_once() {
    let mut state = dock(multi(), &["files"]);
    open_all(&mut state, &["files"]);
    // Registered child first, to prove the chain settles in any order.
    state.register(leaf("symbol", Some("file"), true)).unwrap();
    state.register(leaf("file", Some("files"), true)).unwrap();
    assert_eq!(painted(&state), ["files", "file", "symbol"]);
    assert_eq!(state.chain_depth("symbol"), 2);
    state.take_events();

    state.set_open("files", false);
    assert!(open(&state).is_empty());
    let mut asked = state.take_events();
    asked.retain(|event| matches!(event, DockEvent::LeafCloseRequested { .. }));
    assert_eq!(close_requests(&asked), ["file", "symbol"]);
}

#[test]
fn a_leaf_with_a_missing_parent_stays_closed() {
    let mut state = dock(multi(), &["a"]);
    state.register(leaf("x", Some("ghost"), true)).unwrap();
    assert!(!state.is_open("x"));
    state.register(leaf("y", Some("y"), true)).unwrap();
    assert!(!state.is_open("y"));
}

#[test]
fn flyouts_are_open_unpinned_registered_panels() {
    for orientation in [Orientation::Vertical, Orientation::Horizontal] {
        let options = DockOptions {
            orientation,
            auto_hide: true,
            ..multi()
        };
        let mut state = dock(options, &["a", "b"]);
        state.register(leaf("detail", None, true)).unwrap();
        assert!(!state.is_flyout("a"));
        open_all(&mut state, &["a", "b"]);
        assert_eq!(state.flyouts(), ["a", "b"]);
        assert_eq!(painted(&state), ["detail"]);
        state.toggle_pin("a");
        assert!(!state.is_flyout("a"));
        state.toggle_pin("a");
        state.unregister("a");
        assert_eq!(state.flyouts(), ["b"]);
    }
}

#[test]
fn pinned_columns_sit_before_the_rail_in_pin_order() {
    let mut state = dock(divided(), &["a", "b", "c", "d"]);
    open_all(&mut state, &["a", "b", "c", "d"]);
    state.toggle_pin("c");
    state.toggle_pin("a");
    let partition = state.partition();
    assert_eq!(partition.before, ["c", "a"]);
    assert_eq!(partition.after, ["b", "d"]);
    assert!(partition.is_edge("c") && partition.is_edge("b"));
    assert!(!partition.is_edge("a") && !partition.is_edge("d"));
    assert!(partition.is_rail_boundary("a") && !partition.is_rail_boundary("d"));
    assert!(!state.has_splitter("a") && state.has_splitter("c") && state.has_splitter("b"));
    assert_eq!(state.rail_ids(), ["b", "d"]);
    state.set_open("a", false);
    assert_eq!(state.rail_ids(), ["a", "b", "d"]);
}

#[test]
fn moving_a_pinned_panel_moves_its_column() {
    let mut state = dock(divided(), &["a", "b", "c"]);
    open_all(&mut state, &["a", "b", "c"]);
    for id in ["a", "b", "c"] {
        state.toggle_pin(id);
    }
    state.move_by("c", -1);
    assert_eq!(order(&state), ["a", "c", "b"]);
    assert_eq!(pinned(&state), ["a", "c", "b"]);
    state.move_by("a", -5);
    assert_eq!(order(&state), ["a", "c", "b"]);
}

#[test]
fn moving_a_column_leaves_closed_panels_in_place() {
    let mut state = dock(divided(), &["a", "x", "b", "c"]);
    open_all(&mut state, &["a", "b", "c"]);
    state.toggle_pin("x");
    state.toggle_pin("a");
    state.toggle_pin("b");
    assert_eq!(painted(&state), ["a", "b", "c"]);
    state.move_column(1, 0);
    assert_eq!(order(&state), ["b", "x", "a", "c"]);
    assert_eq!(pinned(&state), ["b", "a", "x"]);
    assert_eq!(painted(&state), ["b", "a", "c"]);
}

#[test]
fn a_crumb_closes_everything_after_it() {
    let mut state = dock(multi(), &["a", "b", "c"]);
    open_all(&mut state, &["a", "b", "c"]);
    state.register(leaf("detail", Some("c"), true)).unwrap();
    state.toggle_pin("b");
    state.take_events();
    state.truncate_path("a");
    assert_eq!(open(&state), ["a"]);
    let events = state.take_events();
    let truncated = DockEvent::PathTruncated {
        crumb: "a".into(),
        closing: vec!["b".into(), "c".into(), "detail".into()],
    };
    assert_eq!(events[0], truncated);
    assert_eq!(close_requests(&events), ["detail"]);
    state.truncate_path("a");
    assert!(state.take_events().is_empty());
}

#[test]
fn long_paths_hide_their_middle() {
    assert_eq!(elide_crumbs(4).len(), 4);
    let runs = [
        CrumbRun::Crumb(0),
        CrumbRun::Hidden(1..4),
        CrumbRun::Crumb(4),
        CrumbRun::Crumb(5),
    ];
    assert_eq!(elide_crumbs(6), runs);
    assert_eq!(elide_crumbs(5)[1], CrumbRun::Hidden(1..3));
}

#[test]
fn a_saved_layout_round_trips_and_outranks_defaults() {
    let mut state = dock(multi(), &["a", "b"]);
    open_all(&mut state, &["b"]);
    state.toggle_pin("b");
    state.move_to("b", 0);
    state.set_size("b", 240.0);
    let saved = serde_json::to_value(state.layout()).unwrap();
    assert_eq!(
        saved,
        json!({"version": 1, "open": ["b"], "pinned": ["b"], "order": ["b", "a"], "sizes": {"b": 240.0}})
    );

    let mut restored = DockState::new(multi());
    restored.restore(DockLayout::from_saved(&saved).unwrap());
    for id in ["a", "b"] {
        let spec = PanelSpec {
            default_open: true,
            ..PanelSpec::new(id)
        };
        restored.register(spec).unwrap();
    }
    assert_eq!(restored.layout(), state.layout());
}

#[test]
fn restoring_reports_changes_and_keeps_every_panel_and_leaf() {
    let mut state = dock(multi(), &["a", "b"]);
    state.register(leaf("detail", None, true)).unwrap();
    open_all(&mut state, &["a"]);
    let saved =
        json!({"version": 1, "open": ["b"], "pinned": ["b"], "order": ["b"], "sizes": {"b": 90}});
    state.restore(DockLayout::from_saved(&saved).unwrap());
    assert_eq!(order(&state), ["b", "a"]);
    assert_eq!(open(&state), ["b", "detail"]);
    let events = state.take_events();
    assert_eq!(events[0], DockEvent::OrderChanged);
    assert!(events.contains(&DockEvent::SizesChanged));
    assert!(events.contains(&opened("a", false)) && events.contains(&opened("b", true)));
    assert!(close_requests(&events).is_empty());
}

#[test]
fn damaged_layouts_load_what_they_can() {
    assert_eq!(
        DockLayout::from_saved(&json!({"version": 2, "open": ["a"]})),
        None
    );
    assert_eq!(DockLayout::from_saved(&json!("text")), None);
    let saved = json!({"version": 1, "open": ["a", 3, "a", null], "pinned": "a", "sizes": {"a": "x", "b": 5}});
    let layout = DockLayout::from_saved(&saved).unwrap();
    assert_eq!(layout.open, ["a"]);
    assert!(layout.pinned.is_empty() && layout.order.is_empty());
    assert_eq!(layout.sizes.len(), 1);
}

fn menu(state: &DockState, id: &str) -> Vec<(PanelCommand, Option<PanelMenuBlock>)> {
    let items = panel_menu(state, id).into_iter().flatten();
    items.map(|item| (item.command, item.blocked)).collect()
}

fn block(state: &DockState, id: &str, command: PanelCommand) -> Option<PanelMenuBlock> {
    let found = menu(state, id)
        .into_iter()
        .find(|(item, _)| *item == command);
    found.unwrap().1
}

#[test]
fn the_panel_menu_explains_each_disabled_row() {
    use PanelCommand::*;
    let mut state = dock(multi(), &["a", "b", "c"]);
    state.register(leaf("detail", None, true)).unwrap();
    open_all(&mut state, &["a", "b"]);
    assert_eq!(panel_menu(&state, "a").len(), 4);
    assert_eq!(block(&state, "a", Close), None);
    assert_eq!(
        block(&state, "c", Close),
        Some(PanelMenuBlock::AlreadyClosed)
    );
    assert_eq!(
        block(&state, "a", MoveUp),
        Some(PanelMenuBlock::AlreadyFirst)
    );
    assert_eq!(
        block(&state, "c", MoveDown),
        Some(PanelMenuBlock::AlreadyLast)
    );
    assert_eq!(
        block(&state, "detail", MoveUp),
        Some(PanelMenuBlock::NotInOrder)
    );
    assert_eq!(
        block(&state, "a", ResetSizes),
        Some(PanelMenuBlock::NoSizes)
    );
    // A leaf cannot be pinned, so its menu starts with the close rows.
    assert_eq!(menu(&state, "detail")[0].0, Close);

    state.toggle_pin("b");
    assert_eq!(menu(&state, "b")[0], (Unpin, None));
    assert_eq!(
        block(&state, "a", CloseOthers),
        Some(PanelMenuBlock::NothingElseToClose)
    );
    assert_eq!(block(&state, "a", CloseAll), None);
    state.toggle_pin("a");
    assert_eq!(
        block(&state, "a", CloseAll),
        Some(PanelMenuBlock::NothingToClose)
    );

    state.set_size("detail", 320.0);
    assert_eq!(block(&state, "a", ResetSizes), None);
    state.options.reorderable = false;
    assert_eq!(block(&state, "a", MoveUp), Some(PanelMenuBlock::ReorderOff));
    assert!(
        panel_menu(&state, "a")
            .iter()
            .flatten()
            .all(|item| item.shortcut.is_none())
    );
    assert_eq!(menu(&state, "ghost")[0].0, Close);
}

#[test]
fn menu_commands_act_on_their_panel() {
    let mut state = dock(multi(), &["a", "b", "c"]);
    open_all(&mut state, &["a", "b", "c"]);
    state.toggle_pin("c");
    state.run_command("b", PanelCommand::CloseOthers);
    assert_eq!(open(&state), ["b", "c"]);
    state.run_command("b", PanelCommand::MoveDown);
    assert_eq!(order(&state), ["a", "c", "b"]);
    state.run_command("c", PanelCommand::Close);
    assert_eq!(open(&state), ["b"]);
}

#[test]
fn focus_wraps_and_skips_leaves() {
    let mut state = dock(multi(), &["a", "b", "c"]);
    state.register(leaf("detail", None, true)).unwrap();
    assert_eq!(state.focus_target("c", FocusMove::Next), Some("a"));
    assert_eq!(state.focus_target("a", FocusMove::Previous), Some("c"));
    assert_eq!(state.focus_target("a", FocusMove::Next), Some("b"));
    assert_eq!(state.focus_target("b", FocusMove::Last), Some("c"));
    assert_eq!(
        DockState::default().focus_target("a", FocusMove::Next),
        None
    );
}
