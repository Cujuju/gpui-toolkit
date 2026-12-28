//! Overlays above a real dock, whose gestures follow the whole window.

use crate::*;
use cujuju_ui::{
    alert_dialog::{AlertDialog, AlertDialogOptions, Confirm},
    dock::{Dock, DockLook, DockPanel},
    hooks::{track_activation_keys, track_held_space},
    popover::{PopoverState, anchored_popover, popover_anchor},
    tooltip::kv_tooltip,
};
use cujuju_workspace::dock::{DockOptions, OpenPolicy, Orientation, PanelSpec, RailOverflow};
use gpui::{EmptyView, KeyBinding, MouseButton};

const PANELS: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "h"];
const BUTTON: &str = "activator-b";
const FLYOUT: &str = "flyout-a";
const PANEL: &str = "panel-popover";
const HINT: &str = "dock-hint";
const LEFT: Option<MouseButton> = Some(MouseButton::Left);

#[derive(Clone)]
struct Page {
    dock: Entity<Dock>,
    dialog: Entity<AlertDialog>,
    popover: Entity<PopoverState>,
    focus: FocusHandle,
}

/// A rail too short for its buttons, a focused control beside it, a popover and a dialog.
fn page(cx: &mut TestAppContext) -> (Page, VisualTestContext) {
    let options = DockOptions {
        orientation: Orientation::Horizontal,
        policy: OpenPolicy::Multi,
        rail_overflow: RailOverflow::Pan,
        ..DockOptions::default()
    };
    let (page, _, mut visual) = host(
        cx,
        |window, cx| {
            let dock = cx.new(|cx| Dock::new(options, DockLook::default(), window, cx));
            for id in PANELS {
                let panel = DockPanel::new(PanelSpec::new(id), id, cx.new(|_| EmptyView))
                    .look(|look| look.tooltip = Some("Open panel".into()));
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
    let cx = &mut visual;
    cx.move_focus(&page.focus);
    cx.hover(BUTTON);
    (page, visual)
}

fn open_dialog(page: &Page, cx: &mut VisualTestContext) {
    let options = AlertDialogOptions::new("Delete layout?").on_confirm(|_, _| Confirm::Done);
    let dialog = &page.dialog;
    cx.update(|window, cx| dialog.update(cx, |dialog, cx| dialog.open(options, window, cx)));
    cx.run_until_parked_with_frame();
}

fn dialog_is_open(page: &Page, cx: &mut VisualTestContext) -> bool {
    page.dialog.read_with(cx, |dialog, _| dialog.is_open())
}

fn key_down(key: &'static str, cx: &mut VisualTestContext) {
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: gpui::Keystroke::parse(key).unwrap(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.run_until_parked_with_frame();
}

fn space_up(cx: &mut VisualTestContext) {
    let keystroke = Keystroke::parse("space").unwrap();
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked_with_frame();
}

fn pull(from: Point<Pixels>, up: f32, cx: &mut VisualTestContext) {
    for travel in [up / 2., up] {
        cx.simulate_mouse_move(from - at(0., travel), LEFT, Modifiers::default());
    }
    cx.run_until_parked_with_frame();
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
    cx.run_until_parked_with_frame();
    if first(cx).as_deref() == Some("b") {
        return 0.;
    }
    (cx.bounds(BUTTON).top() - start.top()).into()
}

#[gpui::test]
fn a_held_space_pans_the_rail(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    key_down("space", cx);
    assert_eq!(pan(&page, cx), -40.);
}

#[gpui::test]
fn space_let_go_in_a_dialog_leaves_no_pan(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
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
        let (page, ref mut cx) = page(cx);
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
fn the_space_that_answers_a_dialog_does_not_pan_while_down(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    open_dialog(&page, cx);
    key_down("space", cx);
    assert!(!dialog_is_open(&page, cx));
    cx.hover(BUTTON);
    assert_eq!(pan(&page, cx), 0.);
}

gpui::actions!(dock_tests, [PageSpace]);

/// The dialog has closed before the page hears of the key, or of its repeats.
#[gpui::test]
fn space_belongs_to_the_dialog_it_answered_until_its_release(cx: &mut TestAppContext) {
    for (is_bound, repeat) in [
        (true, None),
        // X11 does not mark repeats.
        (false, Some(false)),
        (false, Some(true)),
    ] {
        let case = format!("bound: {is_bound}, repeat marked: {repeat:?}");
        let mut cx = cx.new_app();
        cx.update(|cx| {
            track_activation_keys(cx);
            cx.bind_keys(is_bound.then(|| KeyBinding::new("space", PageSpace, None)));
        });
        let (page, ref mut cx) = page(&mut cx);
        open_dialog(&page, cx);
        crate::keys::key_down("space", false, cx);
        assert!(!dialog_is_open(&page, cx), "{case}");
        if let Some(is_held) = repeat {
            crate::keys::key_down("space", is_held, cx);
        }
        cx.hover(BUTTON);
        assert_eq!(pan(&page, cx), 0., "{case}");
    }
}

#[gpui::test]
fn space_pans_again_after_it_answered_a_dialog(cx: &mut TestAppContext) {
    for leaves_window in [false, true] {
        let mut cx = cx.new_app();
        let (page, ref mut cx) = page(&mut cx);
        open_dialog(&page, cx);
        crate::keys::key_down("space", false, cx);
        assert!(!dialog_is_open(&page, cx));
        if leaves_window {
            // The release goes to another app.
            cx.deactivate_window();
            cx.run_until_parked_with_frame();
            cx.update(|window, _| window.activate_window());
            cx.run_until_parked_with_frame();
        } else {
            space_up(cx);
        }
        crate::keys::key_down("space", false, cx);
        cx.hover(BUTTON);
        assert_eq!(pan(&page, cx), -40., "left the window: {leaves_window}");
    }
}

#[gpui::test]
fn space_held_across_a_popover_leaves_no_pan(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    let toggle = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            page.popover
                .update(cx, |state, cx| state.toggle(window, cx))
        });
        cx.run_until_parked_with_frame();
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
    let (page, ref mut cx) = page(cx);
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
fn a_dialog_covers_the_hint_of_a_rail_button(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    // The fixture has just moved the pointer onto the button.
    open_dialog(&page, cx);
    cx.wait(HINT_DELAY);
    assert!(!cx.shows(HINT), "a pending hint showed over the dialog");

    cx.press("escape");
    cx.move_to(400., 400.);
    cx.hover(BUTTON);
    cx.wait(HINT_DELAY);
    assert!(cx.shows(HINT));
    open_dialog(&page, cx);
    assert!(!cx.shows(HINT), "a visible hint stayed over the dialog");
}

#[gpui::test]
fn a_dialog_ends_a_running_pan(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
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
    let (page, ref mut cx) = page(cx);
    let from = cx.bounds(BUTTON).center();
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    pull(from, 40., cx);
    open_dialog(&page, cx);
    let end = from - at(0., 40.);
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked_with_frame();
    let order = page
        .dock
        .read_with(cx, |dock, _| dock.state().order().eq(PANELS));
    assert!(order && dialog_is_open(&page, cx));
}

#[gpui::test]
fn a_dialog_ends_a_drag_that_never_moves_beneath_it(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    let from = cx.bounds(BUTTON).center();
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    pull(from, 40., cx);
    open_dialog(&page, cx);
    cx.press("escape");
    let end = from - at(0., 40.);
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked_with_frame();
    let order = page
        .dock
        .read_with(cx, |dock, _| dock.state().order().eq(PANELS));
    assert!(order && !dialog_is_open(&page, cx));
}

/// A dock whose panel floats above the page and holds a popover, with a dialog beside it.
fn floating(cx: &mut TestAppContext) -> (Page, Log, VisualTestContext) {
    struct Panel {
        popover: Entity<PopoverState>,
        log: Log,
    }
    impl Render for Panel {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (log, in_popover) = (self.log.clone(), self.log.clone());
            let copied = self.log.clone();
            let tooltip = kv_tooltip("quote", [("Bid", "101.2")], div().size(px(40.)))
                .interactive()
                .extra(move |_, _| {
                    let copied = copied.clone();
                    div()
                        .id("copy")
                        .debug_selector(|| "copy".into())
                        .size(px(60.))
                        .on_click(move |_, _, _| note(&copied, "copied"))
                        .into_any_element()
                });
            div()
                .size(px(120.))
                .on_mouse_down(MouseButton::Left, move |_, _, _| note(&log, "pressed"))
                .child(popover_anchor(
                    &self.popover,
                    div().debug_selector(|| "trigger".into()).size(px(20.)),
                ))
                .child(anchored_popover(
                    &self.popover,
                    div()
                        .debug_selector(|| PANEL.into())
                        .size(px(200.))
                        .on_mouse_down(MouseButton::Left, move |_, _, _| {
                            note(&in_popover, "in popover");
                        })
                        .child(place(160., 160., 40., 40.).child(tooltip)),
                ))
        }
    }
    let options = DockOptions {
        auto_hide: true,
        orientation: Orientation::Horizontal,
        ..DockOptions::default()
    };
    let log = Log::default();
    let presses = log.clone();
    let (page, _, mut visual) = host(
        cx,
        |window, cx| {
            let dock = cx.new(|cx| Dock::new(options, DockLook::default(), window, cx));
            let popover = cx.new(|cx| PopoverState::new(window, cx));
            let body = cx.new(|_| Panel {
                popover: popover.clone(),
                log: presses,
            });
            let panel =
                DockPanel::new(PanelSpec::new("a"), "a", body).look(|look| look.detachable = true);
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
    let cx = &mut visual;
    cx.click_on("activator-a");
    cx.run_until_parked_with_frame();
    assert!(cx.shows(FLYOUT));
    (page, log, visual)
}

#[gpui::test]
fn a_dialog_covers_a_floating_panel(cx: &mut TestAppContext) {
    let (page, log, ref mut cx) = floating(cx);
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

fn open_popover(page: &Page, cx: &mut VisualTestContext) {
    cx.update(|window, cx| page.popover.update(cx, |state, cx| state.open(window, cx)));
    cx.run_until_parked_with_frame();
}

#[gpui::test]
fn a_dialog_covers_a_popover_in_a_floating_panel(cx: &mut TestAppContext) {
    let (page, log, ref mut cx) = floating(cx);
    cx.update(|window, cx| window.blur(cx));
    open_popover(&page, cx);
    let spot = cx.bounds(PANEL).origin + at(20., 100.);
    cx.click_at(spot.x.into(), spot.y.into());
    assert_eq!(taken(&log), ["in popover"]);
    open_dialog(&page, cx);
    assert!(cx.shows(PANEL));
    cx.click_at(spot.x.into(), spot.y.into());
    assert!(taken(&log).is_empty() && dialog_is_open(&page, cx));
}

#[gpui::test]
fn a_tooltip_can_be_pressed_without_closing_what_holds_it(cx: &mut TestAppContext) {
    let (page, log, ref mut cx) = floating(cx);
    open_popover(&page, cx);
    let corner = cx.bounds(PANEL).bottom_right();
    cx.move_to((corner.x - px(10.)).into(), (corner.y - px(10.)).into());
    let copy = cx.bounds("copy").bottom_right() - at(5., 5.);
    assert!(!cx.bounds(PANEL).contains(&copy) && !cx.bounds(FLYOUT).contains(&copy));
    cx.move_to(copy.x.into(), copy.y.into());
    cx.click_at(copy.x.into(), copy.y.into());
    assert_eq!(taken(&log), ["copied"]);
    assert!(cx.shows(PANEL) && cx.shows(FLYOUT));
}

#[gpui::test]
fn a_closed_floating_panel_leaves_escape_to_older_surfaces(cx: &mut TestAppContext) {
    let (page, _, ref mut cx) = floating(cx);
    // The dialog stands for any older surface.
    cx.press("escape");
    open_dialog(&page, cx);
    for open in [true, false] {
        page.dock.update(cx, |dock, cx| {
            dock.edit(|state| state.set_open("a", open), cx)
        });
        cx.run_until_parked_with_frame();
        assert_eq!(cx.shows(FLYOUT), open);
    }
    cx.press("escape");
    assert!(!dialog_is_open(&page, cx));
}

#[gpui::test]
fn a_popover_closes_with_the_floating_panel_around_it(cx: &mut TestAppContext) {
    let (page, _, ref mut cx) = floating(cx);
    open_popover(&page, cx);
    page.dock.update(cx, |dock, cx| {
        dock.edit(|state| state.set_open("a", false), cx)
    });
    cx.run_until_parked_with_frame();
    assert!(!cx.shows(FLYOUT) && !page.popover.read_with(cx, |state, _| state.is_open()));
}

#[gpui::test]
fn a_popover_works_in_a_detached_panel(cx: &mut TestAppContext) {
    let (page, _, ref mut cx) = floating(cx);
    let main = cx.window_handle();
    cx.update(|window, cx| {
        page.dock
            .update(cx, |dock, cx| dock.detach("a", window, cx))
    });
    cx.run_until_parked_with_frame();
    let other = cx.update(|_, cx| cx.windows().into_iter().find(|window| *window != main));
    let mut torn = VisualTestContext::from_window(other.expect("the panel's window"), cx);
    let is_open =
        |cx: &mut VisualTestContext| page.popover.read_with(cx, |state, _| state.is_open());
    open_popover(&page, &mut torn);
    assert!(torn.shows(PANEL));
    cx.press("escape");
    assert!(is_open(cx), "Escape in the first window is not for it");
    torn.press("escape");
    assert!(!is_open(&mut torn));

    // It closes when the panel leaves that window, and works in the first one again.
    open_popover(&page, &mut torn);
    page.dock.update(&mut torn, |dock, cx| dock.redock("a", cx));
    cx.run_until_parked_with_frame();
    if !cx.shows(FLYOUT) {
        cx.click_on("activator-a");
    }
    assert!(cx.shows(FLYOUT) && !cx.shows(PANEL));
    open_popover(&page, cx);
    assert!(cx.shows(PANEL));
    cx.press("escape");
    assert!(!is_open(cx));
}

#[gpui::test]
fn a_press_in_a_popover_keeps_the_floating_panel_it_came_from(cx: &mut TestAppContext) {
    let (page, _, ref mut cx) = floating(cx);
    open_popover(&page, cx);
    let (panel, flyout) = (cx.bounds(PANEL), cx.bounds(FLYOUT));
    let inside = panel.bottom_left() + at(5., -5.);
    assert!(!flyout.contains(&inside), "outside the floating panel");
    cx.click_at(inside.x.into(), inside.y.into());
    assert!(cx.shows(PANEL) && cx.shows(FLYOUT));
    cx.press("escape");
    assert!(!cx.shows(PANEL) && cx.shows(FLYOUT), "one at a time");
    cx.press("escape");
    assert!(!cx.shows(FLYOUT));
}
