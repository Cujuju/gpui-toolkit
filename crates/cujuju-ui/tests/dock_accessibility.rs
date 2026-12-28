//! What assistive technology is told about a dock and its path. The debug tree omits the
//! current-page mark, which docs/parity-audit.md checks through Windows UI Automation.
use cujuju_ui::dock::{Dock, DockBreadcrumbs, DockLook, DockPanel};
use cujuju_workspace::dock::{DockOptions, OpenPolicy, Orientation, PanelSpec};
use gpui::{
    AppContext, Context, Entity, IntoElement, Modifiers, ParentElement, Render, Styled,
    TestAppContext, VisualTestContext, Window, div,
};
use serde_json::Value;

struct Blank;

impl Render for Blank {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

struct Host {
    dock: Entity<Dock>,
    crumbs: Entity<DockBreadcrumbs>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.crumbs.clone())
            .child(div().flex_1().min_h_0().child(self.dock.clone()))
    }
}

fn open(ids: &[&str], cx: &mut TestAppContext) -> (Entity<Host>, VisualTestContext) {
    let options = DockOptions {
        orientation: Orientation::Horizontal,
        policy: OpenPolicy::Multi,
        ..DockOptions::default()
    };
    let (host, mut visual) = cx.add_window_view(|window, cx| {
        let dock = cx.new(|cx| Dock::new(options, DockLook::default(), window, cx));
        for id in ids {
            let spec = PanelSpec::new(*id);
            let panel = DockPanel::new(spec, format!("Panel {id}"), cx.new(|_| Blank));
            dock.update(cx, |dock, cx| dock.add_panel(panel, cx))
                .unwrap();
        }
        dock.update(cx, |dock, cx| dock.edit(|state| state.expand_all(), cx));
        Host {
            crumbs: cx.new(|cx| DockBreadcrumbs::new(dock.clone(), cx)),
            dock,
        }
    });
    let cx = &mut visual;
    cx.simulate_accessibility_activation();
    cx.run_until_parked_with_frame();
    (host, visual)
}

/// Every node in the tree as (role, name or value, expanded), in reading order.
fn nodes(cx: &mut VisualTestContext) -> Vec<(String, String, Option<bool>)> {
    fn walk(value: &Value, found: &mut Vec<(String, String, Option<bool>)>) {
        match value {
            Value::Object(map) => {
                if let Some(role) = map.get("role").and_then(Value::as_str) {
                    let text = map.get("label").or(map.get("value"));
                    found.push((
                        role.to_owned(),
                        text.and_then(Value::as_str).unwrap_or_default().to_owned(),
                        map.get("expanded").and_then(Value::as_bool),
                    ));
                }
                map.values().for_each(|value| walk(value, found));
            }
            Value::Array(items) => items.iter().for_each(|value| walk(value, found)),
            _ => {}
        }
    }
    let json = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let mut found = Vec::new();
    walk(&serde_json::from_str(&json).unwrap(), &mut found);
    found
}

fn has(cx: &mut VisualTestContext, role: &str, text: &str, expanded: Option<bool>) -> bool {
    nodes(cx).contains(&(role.into(), text.into(), expanded))
}

#[gpui::test]
fn the_path_is_a_landmark_that_ends_in_plain_text(cx: &mut TestAppContext) {
    let (_, ref mut cx) = open(&["a", "b", "c", "d", "e"], cx);
    assert!(has(cx, "Navigation", "Breadcrumb", None));
    assert!(has(cx, "Button", "Panel d", None));
    let labels = |cx: &mut VisualTestContext| -> Vec<String> {
        let nodes = nodes(cx).into_iter();
        nodes.filter(|n| n.0 == "Label").map(|n| n.1).collect()
    };
    assert_eq!(labels(cx), ["Panel e"]);
    let hidden = "Show 2 hidden: Panel b › Panel c";
    assert!(has(cx, "Button", hidden, Some(false)));

    let crumb = cx.debug_bounds("crumb-d").unwrap().center();
    cx.simulate_click(crumb, Modifiers::none());
    cx.run_until_parked_with_frame();
    assert_eq!(labels(cx), ["Panel d"]);
}

#[gpui::test]
fn the_host_names_the_path(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(&["a"], cx);
    host.update(cx, |host, cx| {
        let dock = host.dock.clone();
        host.crumbs = cx.new(|cx| DockBreadcrumbs::new(dock, cx).aria_label("Open folders"));
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    assert!(has(cx, "Navigation", "Open folders", None));
}

#[gpui::test]
fn every_button_has_a_name(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(&["a", "b"], cx);
    let unnamed = |cx: &mut VisualTestContext| {
        let nodes = nodes(cx).into_iter();
        nodes.filter(|n| n.0 == "Button" && n.1.is_empty()).count()
    };
    assert_eq!(unnamed(cx), 0);
    let dock = host.read_with(cx, |host, _| host.dock.clone());
    cx.update(|window, cx| dock.update(cx, |dock, cx| dock.detach("b", window, cx)));
    cx.run_until_parked_with_frame();
    assert_eq!(unnamed(cx), 0);
}

#[gpui::test]
fn no_panel_id_shares_a_node_with_the_ellipsis(cx: &mut TestAppContext) {
    let (_, ref mut cx) = open(&["a", "b", "c", "d", "hidden"], cx);
    assert!(has(cx, "Label", "Panel hidden", None));
    let hidden = "Show 2 hidden: Panel b › Panel c";
    assert!(has(cx, "Button", hidden, Some(false)));
}
