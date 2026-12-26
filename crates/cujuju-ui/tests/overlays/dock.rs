//! Overlays above a real dock, whose gestures follow the whole window.

use crate::*;
use cujuju_ui::{
    alert_dialog::{AlertDialog, AlertDialogOptions, Confirm},
    dock::{Dock, DockLook, DockPanel},
    hooks::track_held_space,
    popover::{PopoverState, anchored_popover, popover_anchor},
};
use cujuju_workspace::dock::{DockOptions, OpenPolicy, Orientation, PanelSpec, RailOverflow};
use gpui::{EmptyView, MouseButton};

const PANELS: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "h"];
const BUTTON: &str = "activator-b";
const FLYOUT: &str = "flyout-a";
const PANEL: &str = "panel-popover";
const LEFT: Option<MouseButton> = Some(MouseButton::Left);

#[derive(Clone)]
struct Page {
    dock: Entity<Dock>,
    dialog: Entity<AlertDialog>,
    popover: Entity<PopoverState>,
    focus: FocusHandle,
}

/// A rail too short for its buttons, a focused control beside it, a popover and a dialog.
fn page(cx: &mut TestAppContext) -> (Page, &mut VisualTestContext) {
    let options = DockOptions {
        orientation: Orientation::Horizontal,
        policy: OpenPolicy::Multi,
        rail_overflow: RailOverflow::Pan,
        ..DockOptions::default()
    };
    let (page, _, cx) = host(
        cx,
        |window, cx| {
            let dock = cx.new(|cx| Dock::new(options, DockLook::default(), window, cx));
            for id in PANELS {
                let panel = DockPanel::new(PanelSpec::new(id), id, cx.new(|_| EmptyView));
                dock.update(cx, |dock, cx| dock.add_panel(panel, cx))
                    .unwrap();
            }
            Page {
                dock,
                dialog: cx.new(|cx| AlertDialog::new(window, cx)),
                popover: cx.new(|cx| PopoverState::new(window, cx)),
                focus: cx.focus_handle(),
            }
        },
        |page, _, _| {
            track_held_space(div())
                .size_full()
                .child(place(0., 0., 800., 120.).child(page.dock.clone()))
                .child(place(300., 300., 40., 20.).track_focus(&page.focus))
                .child(popover_anchor(&page.popover, place(300., 340., 40., 20.)))
                .child(anchored_popover(&page.popover, div().size(px(80.))))
                .child(page.dialog.clone())
        },
    );
    cx.move_focus(&page.focus);
    cx.hover(BUTTON);
    (page, cx)
}

fn open_dialog(page: &Page, cx: &mut VisualTestContext) {
    let options = AlertDialogOptions::new("Delete layout?").on_confirm(|_, _| Confirm::Done);
    let dialog = &page.dialog;
    cx.update(|window, cx| dialog.update(cx, |dialog, cx| dialog.open(options, window, cx)));
    cx.run_until_parked();
}

fn dialog_is_open(page: &Page, cx: &mut VisualTestContext) -> bool {
    page.dialog.read_with(cx, |dialog, _| dialog.is_open())
}

fn key_down(key: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(key);
    cx.run_until_parked();
}

fn space_up(cx: &mut VisualTestContext) {
    let keystroke = Keystroke::parse("space").unwrap();
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

fn pull(from: Point<Pixels>, up: f32, cx: &mut VisualTestContext) {
    for travel in [up / 2., up] {
        cx.simulate_mouse_move(from - at(0., travel), LEFT, Modifiers::default());
    }
    cx.run_until_parked();
}

/// How far a drag on the rail scrolls it. Without a pan the drag moves the button instead.
fn pan(page: &Page, cx: &mut VisualTestContext) -> f32 {
    let first = |cx: &mut VisualTestContext| {
        page.dock
            .read_with(cx, |dock, _| dock.state().order().next().map(str::to_owned))
    };
    assert_eq!(first(cx).as_deref(), Some("a"));
    let start = cx.bounds(BUTTON);
    let from = start.center();
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    pull(from, 40., cx);
    let end = from - at(0., 40.);
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    if first(cx).as_deref() == Some("b") {
        return 0.;
    }
    (cx.bounds(BUTTON).top() - start.top()).into()
}

#[gpui::test]
fn a_held_space_pans_the_rail(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    key_down("space", cx);
    assert_eq!(pan(&page, cx), -40.);
}

#[gpui::test]
fn space_let_go_in_a_dialog_leaves_no_pan(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    key_down("space", cx);
    open_dialog(&page, cx);
    space_up(cx);
    cx.press("escape");
    assert!(!dialog_is_open(&page, cx));
    cx.hover(BUTTON);
    assert_eq!(pan(&page, cx), 0.);
}

#[gpui::test]
fn the_space_that_answers_a_dialog_leaves_no_pan(cx: &mut TestAppContext) {
    for keys in ["space", "tab space"] {
        let (page, cx) = page(cx);
        open_dialog(&page, cx);
        for key in keys.split(' ') {
            key_down(key, cx);
        }
        assert!(!dialog_is_open(&page, cx), "{keys}");
        space_up(cx);
        cx.hover(BUTTON);
        assert_eq!(pan(&page, cx), 0., "{keys}");
    }
}

#[gpui::test]
fn space_held_across_a_popover_leaves_no_pan(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    let toggle = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            page.popover
                .update(cx, |state, cx| state.toggle(window, cx))
        });
        cx.run_until_parked();
    };
    key_down("space", cx);
    toggle(cx);
    toggle(cx);
    space_up(cx);
    cx.hover(BUTTON);
    assert_eq!(pan(&page, cx), 0.);
}

#[gpui::test]
fn the_rail_does_not_pan_beneath_a_dialog(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    key_down("space", cx);
    // The pointer has not moved since it entered the rail.
    open_dialog(&page, cx);
    assert_eq!(pan(&page, cx), 0.);
    let order = page
        .dock
        .read_with(cx, |dock, _| dock.state().order().eq(PANELS));
    assert!(order, "nor reorder");
}

#[gpui::test]
fn a_dialog_ends_a_running_pan(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    let start = cx.bounds(BUTTON);
    key_down("space", cx);
    cx.simulate_mouse_down(start.center(), MouseButton::Left, Modifiers::default());
    pull(start.center(), 20., cx);
    assert_eq!(start.top() - cx.bounds(BUTTON).top(), px(20.));
    open_dialog(&page, cx);
    pull(start.center(), 60., cx);
    assert_eq!(start.top() - cx.bounds(BUTTON).top(), px(20.), "stopped");
    cx.press("escape");
    pull(start.center(), 60., cx);
    assert_eq!(
        start.top() - cx.bounds(BUTTON).top(),
        px(20.),
        "stays ended"
    );
}

#[gpui::test]
fn a_release_after_a_dialog_opens_commits_no_reorder(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    let from = cx.bounds(BUTTON).center();
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    pull(from, 40., cx);
    open_dialog(&page, cx);
    let end = from - at(0., 40.);
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let order = page
        .dock
        .read_with(cx, |dock, _| dock.state().order().eq(PANELS));
    assert!(order && dialog_is_open(&page, cx));
}

/// A dock whose panel floats above the page and holds a popover, with a dialog beside it.
fn floating(cx: &mut TestAppContext) -> (Page, Log, &mut VisualTestContext) {
    struct Panel {
        dock: gpui::WeakEntity<Dock>,
        popover: Entity<PopoverState>,
        log: Log,
    }
    impl Render for Panel {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let dock = self.dock.upgrade();
            let flyout = dock.and_then(|dock| dock.read(cx).flyout_escape("a").cloned());
            let log = self.log.clone();
            div()
                .size(px(120.))
                .on_mouse_down(MouseButton::Left, move |_, _, _| note(&log, "pressed"))
                .child(popover_anchor(
                    &self.popover,
                    div().debug_selector(|| "trigger".into()).size(px(20.)),
                ))
                .child(
                    anchored_popover(
                        &self.popover,
                        div().debug_selector(|| PANEL.into()).size(px(200.)),
                    )
                    .when_some(flyout, |popover, flyout| popover.escape_parent(&flyout)),
                )
        }
    }
    let options = DockOptions {
        auto_hide: true,
        orientation: Orientation::Horizontal,
        ..DockOptions::default()
    };
    let log = Log::default();
    let presses = log.clone();
    let (page, _, cx) = host(
        cx,
        |window, cx| {
            let dock = cx.new(|cx| Dock::new(options, DockLook::default(), window, cx));
            let popover = cx.new(|cx| PopoverState::new(window, cx));
            let body = cx.new(|_| Panel {
                dock: dock.downgrade(),
                popover: popover.clone(),
                log: presses,
            });
            let panel = DockPanel::new(PanelSpec::new("a"), "a", body);
            dock.update(cx, |dock, cx| dock.add_panel(panel, cx))
                .unwrap();
            Page {
                dock,
                dialog: cx.new(|cx| AlertDialog::new(window, cx)),
                popover,
                focus: cx.focus_handle(),
            }
        },
        |page, _, _| {
            div()
                .size_full()
                .child(page.dock.clone())
                .child(page.dialog.clone())
        },
    );
    cx.click_on("activator-a");
    assert!(cx.shows(FLYOUT));
    (page, log, cx)
}

#[gpui::test]
fn a_dialog_covers_a_floating_panel(cx: &mut TestAppContext) {
    let (page, log, cx) = floating(cx);
    let body = cx.bounds("trigger").bottom_right() + at(40., 40.);
    cx.click_at(body.x.into(), body.y.into());
    assert_eq!(taken(&log), ["pressed"]);
    // Opening from code leaves focus out of the panel, so the dialog does not close it.
    cx.update(|window, cx| window.blur(cx));
    open_dialog(&page, cx);
    assert!(cx.shows(FLYOUT));
    cx.click_at(body.x.into(), body.y.into());
    assert!(taken(&log).is_empty() && dialog_is_open(&page, cx));
}

#[gpui::test]
fn a_press_in_a_popover_keeps_the_floating_panel_it_came_from(cx: &mut TestAppContext) {
    let (page, _, cx) = floating(cx);
    cx.update(|window, cx| page.popover.update(cx, |state, cx| state.open(window, cx)));
    cx.run_until_parked();
    let (panel, flyout) = (cx.bounds(PANEL), cx.bounds(FLYOUT));
    let inside = panel.bottom_right() - at(5., 5.);
    assert!(!flyout.contains(&inside), "outside the floating panel");
    cx.click_at(inside.x.into(), inside.y.into());
    assert!(cx.shows(PANEL) && cx.shows(FLYOUT));
    cx.press("escape");
    assert!(!cx.shows(PANEL) && cx.shows(FLYOUT), "one at a time");
    cx.press("escape");
    assert!(!cx.shows(FLYOUT));
}
