#[cfg(any(test, feature = "capture"))]
mod capture;
mod controls;
mod filters;
mod fixtures;
mod foundation;
mod log;
mod notices;
mod patterns;
mod reorder;
mod surfaces;
#[cfg(feature = "three")]
mod three;
mod updates;
mod virtual_log;
mod workspace;

use cujuju_core::settings::Setting;
use cujuju_ui::{
    hooks::{FocusScrollExt, Reveal},
    theme::{Theme, theme},
};
use gpui::{
    AnyView, App, Bounds, Context, Div, FocusHandle, FontWeight, Global, KeyBinding, Role,
    ScrollHandle, Stateful, Window, WindowBounds, WindowOptions, accesskit::AriaCurrent, actions,
    div, prelude::*, px, size,
};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

const DEMO_WIDTH: f32 = 1010.;
const DEMO_HEIGHT: f32 = 770.;
const NAV_WIDTH: f32 = 208.;
const MODES: [&str; 3] = ["Dark", "Light", "System"];

actions!(playground, [Next, Previous, Quit]);

struct Page {
    id: &'static str,
    label: &'static str,
    build: fn(&mut Window, &mut App) -> AnyView,
}

impl Page {
    const fn new(
        id: &'static str,
        label: &'static str,
        build: fn(&mut Window, &mut App) -> AnyView,
    ) -> Self {
        Self { id, label, build }
    }
}

const PAGES: &[Page] = &[
    Page::new("hooks", "Foundation", foundation::demo),
    Page::new("fixtures", "Clipping & gestures", fixtures::demo),
    Page::new("tri-state-chip", "Tri-state filters", filters::demo),
    Page::new("virtual-log", "Virtual log", virtual_log::demo),
    Page::new("electron-notices", "Notices", notices::demo),
    Page::new("workspace", "Workspace", workspace::demo),
    Page::new("reorder", "Reorder", reorder::demo),
    Page::new("pattern-workshop", "Pattern workshop", patterns::demo),
    Page::new("surfaces", "Surfaces", surfaces::demo),
    Page::new("electron-updates", "App updates", updates::demo),
    #[cfg(feature = "three")]
    Page::new("three", "3D scene", three::demo),
    Page::new("controls", "Controls", controls::demo),
];

struct Playground {
    focus: FocusHandle,
    nav_scroll: ScrollHandle,
    page: &'static Page,
    view: AnyView,
    mode: &'static str,
    saved_page: Option<Setting<String>>,
    saved_mode: Option<Setting<String>>,
}

/// Set by captures, so they neither show nor change the user's settings.
static IGNORE_SETTINGS: AtomicBool = AtomicBool::new(cfg!(test));

/// The current page's own scroll area, which captures grow the window to fit.
#[derive(Default)]
struct PageScroll(ScrollHandle);
impl Global for PageScroll {}

/// Call while building a page that scrolls as a whole.
fn page_scroll(cx: &mut App) -> ScrollHandle {
    cx.default_global::<PageScroll>().0.clone()
}

fn setting(name: &str, default: &str) -> Option<Setting<String>> {
    if IGNORE_SETTINGS.load(Ordering::Relaxed) {
        return None;
    }
    let configured = |key: &str| std::env::var_os(key).filter(|path| !path.is_empty());
    let base = configured("APPDATA")
        .or_else(|| configured("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|p| p.join(".config")))?;
    Some(Setting::load(
        base.join("cujuju-playground").join(name),
        default.to_owned(),
    ))
}

fn button(
    id: &'static str,
    label: &'static str,
    t: Theme,
    selected: bool,
) -> Reveal<Stateful<Div>> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .role(Role::Button)
        .aria_label(label)
        .focusable()
        .tab_stop(true)
        .cursor_pointer()
        .rounded_md()
        .py_1()
        .px_2()
        .border_1()
        .border_color(if selected { t.accent } else { t.border })
        .bg(t.surface_2)
        .text_color(if selected { t.accent } else { t.text })
        .text_xs()
        .hover(move |s| s.bg(t.border))
        .focus_visible(move |s| s.border_color(t.accent).underline())
        .child(label)
        .reveal_on_focus()
}

/// A page's title. GPUI does not name a heading from its text.
fn heading(title: &'static str) -> Stateful<Div> {
    div()
        .id("title")
        .role(Role::Heading)
        .aria_label(title)
        .text_2xl()
        .font_weight(FontWeight::SEMIBOLD)
        .child(title)
}

impl Playground {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let saved_page = setting("page.json", PAGES[0].id);
        let saved_mode = setting("appearance.json", MODES[0]);
        let page = PAGES
            .iter()
            .find(|p| saved_page.as_ref().is_some_and(|s| s.get() == p.id))
            .unwrap_or(&PAGES[0]);
        let mode = MODES
            .into_iter()
            .find(|m| saved_mode.as_ref().is_some_and(|s| s.get() == m))
            .unwrap_or(MODES[0]);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.observe_window_appearance(window, |s, w, cx| {
            if s.mode == "System" {
                s.apply(w, cx)
            }
        })
        .detach();
        let shell = Self {
            focus,
            nav_scroll: ScrollHandle::new(),
            page,
            view: (page.build)(window, cx),
            mode,
            saved_page,
            saved_mode,
        };
        shell.apply(window, cx);
        shell
    }
    fn open(&mut self, page: &'static Page, w: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        if let Some(saved) = &mut self.saved_page {
            let _ = saved.set(page.id.to_owned());
        }
        w.focus(&self.focus, cx);
        cx.set_global(PageScroll::default());
        self.view = (page.build)(w, cx);
        cx.notify();
    }
    fn apply(&self, w: &Window, cx: &mut App) {
        match self.mode {
            "Light" => Theme::light(),
            "System" => Theme::system(w.appearance()),
            _ => Theme::dark(),
        }
        .apply(cx);
    }
}

impl Render for Playground {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(window, cx);
        let nav = PAGES.iter().map(|page| {
            let current = self.page.id == page.id;
            div()
                .id(page.id)
                .debug_selector(move || page.id.into())
                .role(Role::Button)
                .aria_label(page.label)
                .when(current, |s| {
                    s.a11y_synthetic_children(|node| {
                        node.parent_node().set_aria_current(AriaCurrent::Page);
                    })
                })
                .focusable()
                .tab_stop(true)
                .py_2()
                .px_4()
                .cursor_pointer()
                .border_l_2()
                .border_color(if current { t.accent } else { t.surface })
                .when(current, |s| s.bg(t.surface_2))
                .hover(move |s| s.bg(t.surface_2))
                .focus_visible(move |s| s.underline().text_color(t.accent))
                .child(page.label)
                .child(div().text_xs().text_color(t.muted).child(page.id))
                .on_click(cx.listener(move |s, _, w, cx| s.open(page, w, cx)))
                .reveal_on_focus()
        });
        let modes = MODES.map(|mode| {
            button(mode, mode, t, self.mode == mode).on_click(cx.listener(move |s, _, w, cx| {
                s.mode = mode;
                if let Some(saved) = &mut s.saved_mode {
                    let _ = saved.set(mode.to_owned());
                }
                s.apply(w, cx);
                cx.notify();
            }))
        });
        cujuju_ui::hooks::track_held_space(div())
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .bg(t.bg)
            .text_color(t.text)
            .text_sm()
            .on_action(cx.listener(|_, _: &Next, w, cx| w.focus_next(cx)))
            .on_action(cx.listener(|_, _: &Previous, w, cx| w.focus_prev(cx)))
            .on_action(cx.listener(|_, _: &Quit, _, cx| cx.quit()))
            .child(cujuju_ui::hooks::drag_click_guard())
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .w(px(NAV_WIDTH))
                    .h_full()
                    .bg(t.surface)
                    .border_r_1()
                    .border_color(t.border)
                    .child(
                        div()
                            .px_4()
                            .py_6()
                            .text_color(t.accent)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("CUJUJU   /   GPUI"),
                    )
                    .child(
                        div()
                            .id("pages")
                            .debug_selector(|| "pages".into())
                            .flex_1()
                            .overflow_y_scroll()
                            .track_scroll(&self.nav_scroll)
                            .children(nav)
                            .follow_focus(&self.nav_scroll),
                    )
                    .child(div().p_3().flex().gap_1().flex_wrap().children(modes)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .child(self.view.clone()),
            )
    }
}
fn bind_keys(cx: &mut App) {
    cujuju_ui::hooks::track_activation_keys(cx);
    cujuju_ui::input::bind_input_keys(cx);
    cx.bind_keys([
        KeyBinding::new("tab", Next, None),
        KeyBinding::new("shift-tab", Previous, None),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-q", Quit, None),
    ]);
}

fn main() {
    #[cfg(feature = "capture")]
    if let Some(result) = capture::from_args() {
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    gpui_platform::application().run(|cx: &mut App| {
        bind_keys(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(DEMO_WIDTH), px(DEMO_HEIGHT)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |window, cx| {
                window.set_window_title("Cujuju GPUI Playground");
                cx.new(|cx| Playground::new(window, cx))
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

#[gpui::test]
fn page_switch_remounts_and_appearance_refreshes_live_views(cx: &mut gpui::TestAppContext) {
    cx.update(bind_keys);
    let (shell, ref mut cx) = cx.add_window_view(Playground::new);
    cx.run_until_parked_with_frame();
    let first = shell.read_with(cx, |s, _| s.view.entity_id());
    for (id, expected) in [
        ("Light", Theme::light()),
        ("fixtures", Theme::light()),
        ("Dark", Theme::dark()),
        ("hooks", Theme::dark()),
    ] {
        let p = cx.debug_bounds(id).unwrap().center();
        cx.simulate_click(p, gpui::Modifiers::none());
        cx.run_until_parked_with_frame();
        assert_eq!(cx.update(|window, cx| theme(window, cx)), expected);
        shell.read_with(cx, |s, _| {
            if id == "Light" {
                assert_eq!(first, s.view.entity_id());
            }
            if id == "fixtures" || id == "hooks" {
                assert_eq!(s.page.id, id);
                assert_ne!(first, s.view.entity_id());
            }
        });
    }
    cx.simulate_keystrokes("ctrl-k");
    cx.simulate_input("query");
    cx.advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("query").is_some());
}

/// Checks what is on screen: controls have names, and no button reports itself as selected, since
/// Windows offers no action for one. Returns each node's accessible properties.
#[cfg(test)]
fn check_accessible(place: &str, cx: &mut gpui::VisualTestContext) -> Vec<serde_json::Value> {
    const NAMED: [&str; 5] = ["Button", "Heading", "TextInput", "CheckBox", "Tab"];
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked_with_frame();
    let tree = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .unwrap();
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    let nodes = tree["nodes"].as_object().unwrap().values();
    nodes
        .map(|node| {
            let aria = &node["aria"];
            let role = aria["role"].as_str().unwrap();
            let named = aria["label"].as_str().is_some_and(|name| !name.is_empty());
            assert!(named || !NAMED.contains(&role), "{place}: {node}");
            assert!(
                role != "Button" || aria["selected"].is_null(),
                "{place}: {node}"
            );
            aria.clone()
        })
        .collect()
}

#[gpui::test]
fn assistive_technology_can_name_and_use_every_page(cx: &mut gpui::TestAppContext) {
    cx.update(bind_keys);
    let (shell, ref mut cx) = cx.add_window_view(Playground::new);
    for page in PAGES {
        shell.update_in(cx, |shell, window, cx| shell.open(page, window, cx));
        cx.run_until_parked_with_frame();
        let nodes = check_accessible(page.id, cx);
        let buttons = nodes.iter().filter(|aria| aria["role"] == "Button");
        assert!(
            buttons.count() >= PAGES.len(),
            "{} drew no navigation",
            page.id
        );
    }
}

#[gpui::test]
fn short_window_tab_and_shift_tab_scroll_sidebar_and_surfaces_into_view(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(bind_keys);
    let (shell, ref mut cx) = cx.add_window_view(Playground::new);
    cx.update(|window, _| window.activate_window());
    cx.simulate_resize(size(px(1008.), px(500.)));
    cx.run_until_parked_with_frame();

    let visible_in = |item: Bounds<gpui::Pixels>, view: Bounds<gpui::Pixels>| {
        item.top() >= view.top() && item.bottom() <= view.bottom()
    };

    // Sidebar rail: bottom pages start below the 500pt window's rail viewport.
    let rail = cx.debug_bounds("pages").unwrap();
    assert!(!visible_in(
        cx.debug_bounds("electron-updates").unwrap(),
        rail
    ));
    assert!(!visible_in(cx.debug_bounds("controls").unwrap(), rail));

    // Focus the shell root so Tab starts at the first sidebar item.
    let root_focus = shell.read_with(cx, |s, _| s.focus.clone());
    cx.update(|window, cx| window.focus(&root_focus, cx));
    cx.run_until_parked_with_frame();

    // Tab down through all 10 nav items so App updates and Controls scroll into view.
    for _ in 0..PAGES.len() {
        cx.simulate_keystrokes("tab");
        cx.run_until_parked_with_frame();
    }
    assert!(visible_in(
        cx.debug_bounds("electron-updates").unwrap(),
        rail
    ));
    assert!(visible_in(cx.debug_bounds("controls").unwrap(), rail));

    // Shift+Tab back to the first nav item scrolls Foundation back into view.
    for _ in 1..PAGES.len() {
        cx.simulate_keystrokes("shift-tab");
        cx.run_until_parked_with_frame();
    }
    assert!(visible_in(cx.debug_bounds("hooks").unwrap(), rail));

    // Open Surfaces in the same 500pt short window.
    let surfaces_page = PAGES.iter().find(|p| p.id == "surfaces").unwrap();
    shell.update_in(cx, |shell, window, cx| {
        shell.open(surfaces_page, window, cx)
    });
    cx.run_until_parked_with_frame();

    let page = cx.debug_bounds("surfaces").unwrap();
    let list_before = cx.debug_bounds("clipped-list").unwrap();
    assert!(!visible_in(cx.debug_bounds("delete").unwrap(), page));
    assert!(!visible_in(cx.debug_bounds("delete-fails").unwrap(), page));
    assert!(!visible_in(
        cx.debug_bounds("tip-row-10").unwrap(),
        list_before
    ));

    // Tab across sidebar + modes + Surfaces controls: verify nested row 10, Delete, and tooltips.
    let mut saw_row10_panel = false;
    let mut saw_delete_visible = false;
    let mut saw_delete_fails_visible = false;
    let mut tooltip_stops = 0;
    for _ in 0..55 {
        cx.simulate_keystrokes("tab");
        cx.run_until_parked_with_frame();
        let page = cx.debug_bounds("surfaces").unwrap();
        let list = cx.debug_bounds("clipped-list").unwrap();
        let row10 = cx.debug_bounds("tip-row-10").unwrap();
        if let Some(panel) = cx.debug_bounds("kv-tooltip-panel") {
            assert!(
                panel.bottom() <= px(500.) && panel.top() >= px(0.),
                "tooltip panel outside 500pt window: {panel:?}"
            );
            tooltip_stops += 1;
            if visible_in(row10, list) && visible_in(row10, page) {
                saw_row10_panel = true;
            }
        }
        if visible_in(cx.debug_bounds("delete").unwrap(), page) {
            saw_delete_visible = true;
        }
        if visible_in(cx.debug_bounds("delete-fails").unwrap(), page) {
            saw_delete_fails_visible = true;
        }
    }
    assert!(
        saw_row10_panel,
        "nested tip-row-10 never showed inside clipped-list and page"
    );
    assert!(saw_delete_visible, "Delete never scrolled into view");
    assert!(
        saw_delete_fails_visible,
        "Fail once never scrolled into view"
    );
    assert!(
        tooltip_stops >= 13,
        "expected 10 clipped rows + 3 sample tooltips, got {tooltip_stops}"
    );

    // Shift+Tab back up brings open-popover back into view.
    let mut saw_popover_again = false;
    for _ in 0..55 {
        cx.simulate_keystrokes("shift-tab");
        cx.run_until_parked_with_frame();
        let page = cx.debug_bounds("surfaces").unwrap();
        if visible_in(cx.debug_bounds("open-popover").unwrap(), page) {
            saw_popover_again = true;
            break;
        }
    }
    assert!(
        saw_popover_again,
        "Shift+Tab never scrolled open-popover back into view"
    );
}
