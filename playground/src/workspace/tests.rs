use super::*;
use gpui::{Modifiers, TestAppContext, VisualTestContext};

fn open(section: &'static str, cx: &mut TestAppContext) -> (Entity<Workspace>, VisualTestContext) {
    cx.update(cujuju_ui::input::bind_input_keys);
    let (page, mut visual) = cx.add_window_view(Workspace::new);
    let cx = &mut visual;
    cx.simulate_resize(gpui::size(gpui::px(1400.), gpui::px(1000.)));
    click(section, cx);
    (page, visual)
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    cx.run_until_parked_with_frame();
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("no {selector}"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked_with_frame();
}

#[gpui::test]
fn tiles_fold_close_and_reset(cx: &mut TestAppContext) {
    let (page, ref mut cx) = open("section-tiles", cx);
    let ids = |cx: &mut VisualTestContext| {
        page.read_with(cx, |page, cx| {
            let layout = page.tiles.read(cx).layout(cx);
            layout.map(|layout| layout.tile_ids()).unwrap_or_default()
        })
    };
    assert_eq!(ids(cx), ["tile-1", "tile-2", "tile-4", "tile-3"]);
    let open_height = cx.debug_bounds("remove-tile-1").unwrap();
    click("fold-tile-3", cx);
    click("fold-tile-3", cx);
    assert_eq!(cx.debug_bounds("remove-tile-1").unwrap(), open_height);
    click("remove-tile-3", cx);
    assert_eq!(ids(cx), ["tile-1", "tile-2", "tile-4"]);
    click("reset-tiles", cx);
    assert_eq!(ids(cx).len(), 4);
}

#[gpui::test]
fn panel_state_survives_floating_and_pinning(cx: &mut TestAppContext) {
    let (_, ref mut cx) = open("section-dock", cx);
    click("activator-search", cx);
    click("count-Search results", cx);
    click("pin-search", cx);
    click("section-files", cx);
    click("section-dock", cx);
    click("count-Search results", cx);
    assert!(cx.debug_bounds("clicks-2").is_some());
}

#[gpui::test]
fn path_columns_open_and_close_with_the_choice(cx: &mut TestAppContext) {
    let (_, ref mut cx) = open("section-files", cx);
    for pick in ["pick-components", "pick-shell.rs", "pick-Shell"] {
        click(pick, cx);
    }
    assert!(cx.debug_bounds("crumb-symbol").is_some());
    click("pick-panel.rs", cx);
    assert!(cx.debug_bounds("panel-symbol").is_none());
    assert!(cx.debug_bounds("panel-detail").is_some());
    click("crumb-src", cx);
    assert!(cx.debug_bounds("panel-files").is_none());
    assert!(cx.debug_bounds("panel-detail").is_none());
}

#[gpui::test]
fn open_panels_are_named_for_assistive_technology(cx: &mut TestAppContext) {
    let (_, ref mut cx) = open("section-dock", cx);
    click("activator-search", cx);
    let nodes = crate::check_accessible("dock", cx);
    let note = |aria: &serde_json::Value| aria["role"] == "TextInput" && aria["label"] == "Note";
    assert!(nodes.iter().any(note), "{nodes:?}");
    click("section-files", cx);
    crate::check_accessible("path columns", cx);
}

#[gpui::test]
fn dock_counter_exposes_button_role_name_and_focus_without_duplicates(cx: &mut TestAppContext) {
    let (_, ref mut cx) = open("section-dock", cx);
    cx.update(|window, _| window.activate_window());
    click("activator-properties", cx);
    click("pin-properties", cx);
    click("activator-explorer", cx);
    click("pin-explorer", cx);

    let nodes = crate::check_accessible("dock counters", cx);
    let initial_counters: Vec<_> = nodes
        .iter()
        .filter(|aria| aria["role"] == "Button" && aria["label"] == "Clicked 0 times")
        .collect();
    assert_eq!(initial_counters.len(), 2, "{nodes:?}");

    // Clicking increments the panel's counter and updates its accessible name.
    click("count-Properties", cx);
    let nodes = crate::check_accessible("dock counter clicked", cx);
    let updated: Vec<_> = nodes
        .iter()
        .filter(|aria| aria["role"] == "Button" && aria["label"] == "Clicked 1 times")
        .collect();
    assert_eq!(updated.len(), 1, "{nodes:?}");

    // Focus stays on the counter button node rather than falling back to the window root.
    cx.update(|window, _| {
        let update = window.last_a11y_tree_update().expect("a11y tree captured");
        let (_, focused) = update
            .nodes
            .iter()
            .find(|(id, _)| *id == update.focus)
            .expect("focused node present in tree");
        assert_eq!(focused.role(), gpui::Role::Button);
        assert_eq!(focused.label(), Some("Clicked 1 times"));
    });
}
