//! Shared accessibility helpers for GPUI 0.3.0 nodes.

use gpui::{
    A11ySubtreeBuilder, App, Entity, Render, StatefulInteractiveElement, Task, Window,
    WindowHandle, WindowKind, WindowOptions,
};

fn prepare_macos_window_options(options: &mut WindowOptions) -> bool {
    let defer = cfg!(target_os = "macos")
        && options.focus
        && options.show
        && !matches!(options.kind, WindowKind::Dialog);
    if defer {
        options.focus = false;
        options.show = false;
    }
    defer
}

/// Opens a window so macOS AccessKit receives the initial key-window focus transition.
///
/// GPUI 0.3.0 runs `makeKeyAndOrderFront:` before `a11y_init`, so `SubclassingAdapter`
/// starts unfocused and misses `windowDidBecomeKey:`. Deferring `focus` and `show`
/// until `window.activate_window()` runs activation after the adapter is installed.
pub fn open_window<V: 'static + Render>(
    cx: &mut App,
    mut options: WindowOptions,
    build_root_view: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> Task<gpui::Result<WindowHandle<V>>> {
    let defer_activate = prepare_macos_window_options(&mut options);
    cx.open_window(options, move |window, cx| {
        if defer_activate {
            window.activate_window();
        }
        build_root_view(window, cx)
    })
}

fn apply_disabled(builder: &mut A11ySubtreeBuilder, disabled: bool) {
    let node = builder.parent_node();
    if disabled {
        node.set_disabled();
    }
    #[cfg(test)]
    test_probe::record(test_probe::ObservedNode {
        role: node.role(),
        label: node.label().map(str::to_owned),
        disabled: node.is_disabled(),
        children: node.children().len(),
        toggled: node.toggled(),
        value: node.value().map(str::to_owned),
    });
}

/// Exposes the disabled state on an element's AccessKit node without adding synthetic children.
///
/// Uses [`StatefulInteractiveElement::a11y_synthetic_children`] to mutate the element's own
/// parent node; do not combine with another `a11y_synthetic_children` callback on the same element.
pub(crate) trait A11yDisabledExt: StatefulInteractiveElement + Sized {
    fn aria_disabled(self, disabled: bool) -> Self {
        if disabled || cfg!(test) {
            self.a11y_synthetic_children(move |builder| apply_disabled(builder, disabled))
        } else {
            self
        }
    }
}

impl<T: StatefulInteractiveElement + Sized> A11yDisabledExt for T {}

#[cfg(test)]
pub(crate) mod test_probe {
    use gpui::{Role, Toggled, VisualTestContext};
    use std::cell::RefCell;

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub(crate) struct ObservedNode {
        pub role: Role,
        pub label: Option<String>,
        pub disabled: bool,
        pub children: usize,
        pub toggled: Option<Toggled>,
        pub value: Option<String>,
    }

    thread_local! {
        static NODES: RefCell<Vec<ObservedNode>> = const { RefCell::new(Vec::new()) };
    }

    pub(crate) fn record(node: ObservedNode) {
        NODES.with(|nodes| nodes.borrow_mut().push(node));
    }

    fn clear() {
        NODES.with(|nodes| nodes.borrow_mut().clear());
    }

    fn take() -> Vec<ObservedNode> {
        NODES.with(|nodes| std::mem::take(&mut *nodes.borrow_mut()))
    }

    /// Captures the debug tree JSON and all observed nodes from a single active a11y frame.
    pub(crate) fn capture(cx: &mut VisualTestContext) -> (String, Vec<ObservedNode>) {
        cx.simulate_accessibility_activation();
        cx.run_until_parked();
        clear();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .expect("accessibility is active");
        (tree, take())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        open_window, prepare_macos_window_options,
        test_probe::{ObservedNode, capture},
    };
    use crate::{
        context_menu::{ContextMenu, ContextMenuOptions, MenuButton, MenuEntry, MenuItem, Submenu},
        popup_menu::{PopupItem, PopupMenu, PopupPlace},
    };
    use gpui::{
        Anchor, Context, EmptyView, Entity, FocusHandle, Render, Role, TestAppContext, Window,
        WindowKind, WindowOptions, div, point, prelude::*, px,
    };

    fn find_node<'a>(nodes: &'a [ObservedNode], role: Role, label: &str) -> &'a ObservedNode {
        nodes
            .iter()
            .find(|node| node.role == role && node.label.as_deref() == Some(label))
            .unwrap_or_else(|| panic!("missing {role:?} {label:?} in {nodes:#?}"))
    }

    struct Host<V: Render + 'static>(Entity<V>);

    impl<V: Render + 'static> Render for Host<V> {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.0.clone())
        }
    }

    #[gpui::test]
    fn menus_expose_disabled_state_without_synthetic_nodes(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let menu = cx.new(|cx| ContextMenu::new(window, cx));
            Host(menu)
        });
        cx.update(|window, cx| {
            window.activate_window();
            let menu = view.read(cx).0.clone();
            menu.update(cx, |menu, cx| {
                menu.open(
                    point(px(20.), px(20.)),
                    ContextMenuOptions::new([
                        MenuEntry::Item(MenuItem::new("Open", |_, _| {})),
                        MenuEntry::Item(MenuItem::new("Delete", |_, _| {}).disabled(true)),
                        MenuEntry::Submenu(Submenu::new("More", []).disabled(true)),
                        MenuEntry::Buttons(vec![
                            MenuButton::new("Copy", |_, _| {}),
                            MenuButton::new("Paste", |_, _| {}).disabled(true),
                        ]),
                    ]),
                    window,
                    cx,
                );
            });
        });
        let (tree, nodes) = capture(cx);
        assert!(!tree.contains("\"synthetic\": true"), "{tree}");
        assert!(!find_node(&nodes, Role::MenuItem, "Open").disabled);
        assert!(find_node(&nodes, Role::MenuItem, "Delete").disabled);
        assert!(find_node(&nodes, Role::MenuItem, "More").disabled);
        assert!(!find_node(&nodes, Role::MenuItem, "Copy").disabled);
        assert!(find_node(&nodes, Role::MenuItem, "Paste").disabled);

        let (_popup_view, popup_cx) = cx.add_window_view(|window, cx| {
            let mut blocked = PopupItem::new("Blocked", |_, _| {});
            blocked.disabled = Some("Unavailable".into());
            let popup = cx.new(|cx| {
                PopupMenu::new(
                    "Actions",
                    vec![PopupItem::new("Allow", |_, _| {}), blocked],
                    PopupPlace {
                        position: point(px(10.), px(10.)),
                        corner: Anchor::TopLeft,
                    },
                    None,
                    window,
                    cx,
                )
            });
            Host(popup)
        });
        popup_cx.update(|window, _| window.activate_window());
        let (tree, nodes) = capture(popup_cx);
        assert!(!tree.contains("\"synthetic\": true"), "{tree}");
        assert!(!find_node(&nodes, Role::MenuItem, "Allow").disabled);
        assert!(find_node(&nodes, Role::MenuItem, "Blocked, Unavailable").disabled);
    }

    #[test]
    fn defer_macos_activation_predicate_matches_focused_shown_non_dialog_windows() {
        let mut default = WindowOptions::default();
        assert_eq!(
            prepare_macos_window_options(&mut default),
            cfg!(target_os = "macos")
        );
        assert_eq!(default.focus, !cfg!(target_os = "macos"));
        assert_eq!(default.show, !cfg!(target_os = "macos"));

        let mut unfocused = WindowOptions {
            focus: false,
            ..Default::default()
        };
        assert!(!prepare_macos_window_options(&mut unfocused));
        assert!(!unfocused.focus);
        assert!(unfocused.show);

        let mut hidden = WindowOptions {
            show: false,
            ..Default::default()
        };
        assert!(!prepare_macos_window_options(&mut hidden));
        assert!(hidden.focus);
        assert!(!hidden.show);

        let mut dialog = WindowOptions {
            kind: WindowKind::Dialog,
            ..Default::default()
        };
        assert!(!prepare_macos_window_options(&mut dialog));
        assert!(dialog.focus);
        assert!(dialog.show);
    }

    struct SecondaryControls {
        root: FocusHandle,
        first: FocusHandle,
        second: FocusHandle,
    }

    impl SecondaryControls {
        fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
            let root = cx.focus_handle();
            let first = cx.focus_handle().tab_index(0).tab_stop(true);
            let second = cx.focus_handle().tab_index(1).tab_stop(true);
            window.focus(&root, cx);
            Self {
                root,
                first,
                second,
            }
        }
    }

    impl Render for SecondaryControls {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("secondary-root")
                .track_focus(&self.root)
                .child(
                    div()
                        .id("first")
                        .track_focus(&self.first)
                        .role(Role::Button)
                        .aria_label("First"),
                )
                .child(
                    div()
                        .id("second")
                        .track_focus(&self.second)
                        .role(Role::Button)
                        .aria_label("Second"),
                )
        }
    }

    #[gpui::test]
    async fn open_window_activates_secondary_window_and_tracks_focus(cx: &mut TestAppContext) {
        let primary = cx.add_window(|_, _| EmptyView);
        let opening = cx.update(|cx| {
            open_window(cx, WindowOptions::default(), |window, cx| {
                cx.new(|cx| SecondaryControls::new(window, cx))
            })
        });
        cx.run_until_parked();
        let handle = opening.await.expect("secondary window opens");
        cx.run_until_parked();

        if cfg!(target_os = "macos") {
            assert_eq!(
                cx.update(|cx| cx.active_window()),
                Some(handle.into()),
                "deferred macOS activation should activate the secondary window"
            );
        }

        handle
            .update(cx, |view, window, cx| {
                assert!(view.root.is_focused(window));
                window.focus_next(cx);
                assert!(view.first.is_focused(window));
                window.focus_next(cx);
                assert!(view.second.is_focused(window));
                window.focus_prev(cx);
                assert!(view.first.is_focused(window));
                window.remove_window();
            })
            .expect("secondary window updates");
        cx.run_until_parked();
        assert_eq!(cx.windows(), vec![primary.into()]);
    }

    #[gpui::test]
    async fn open_window_respects_unfocused_options(cx: &mut TestAppContext) {
        let primary = cx.add_window(|_, _| EmptyView);
        primary
            .update(cx, |_, window, _| window.activate_window())
            .expect("primary activates");
        cx.run_until_parked();

        let opening = cx.update(|cx| {
            open_window(
                cx,
                WindowOptions {
                    focus: false,
                    ..Default::default()
                },
                |_, cx| cx.new(|_| EmptyView),
            )
        });
        cx.run_until_parked();
        let secondary = opening.await.expect("unfocused window opens");
        cx.run_until_parked();

        assert_eq!(cx.update(|cx| cx.active_window()), Some(primary.into()));
        secondary
            .update(cx, |_, window, _| window.remove_window())
            .expect("secondary closes");
        cx.run_until_parked();
        assert_eq!(cx.windows(), vec![primary.into()]);
    }
}
