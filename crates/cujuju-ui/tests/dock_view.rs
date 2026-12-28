use cujuju_ui::dock::*;
use cujuju_workspace::dock::*;
use gpui::{
    AnyWindowHandle, Bounds, Context, Entity, FocusHandle, Modifiers, MouseButton, Pixels, Point,
    Render, Subscription, TestAppContext, TouchEvent, TouchId, TouchPhase, VisualTestContext,
    Window, div, point, prelude::*, px, size,
};
use serde_json::json;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

const LEFT: Option<MouseButton> = Some(MouseButton::Left);

/// Panel content with state of its own, to prove every move keeps it.
struct Body {
    id: String,
    width: Pixels,
    focus: FocusHandle,
}

impl Render for Body {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let selector = format!("body-{}", self.id);
        div()
            .debug_selector(move || selector)
            .track_focus(&self.focus)
            .flex_none()
            .w(self.width)
            .h(px(40.))
    }
}

struct Host {
    dock: Entity<Dock>,
    crumbs: Entity<DockBreadcrumbs>,
    bodies: HashMap<String, Entity<Body>>,
    /// Controls beside the dock, not inside it.
    outside: FocusHandle,
    sibling: FocusHandle,
    outside_clicks: Rc<Cell<usize>>,
    events: Rc<RefCell<Vec<DockViewEvent>>>,
    _events: Subscription,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        cujuju_ui::hooks::track_held_space(div())
            .size_full()
            .flex()
            .flex_col()
            .child(self.crumbs.clone())
            .child(div().flex_1().min_h_0().child(self.dock.clone()))
            .child(
                div()
                    .id("outside")
                    .debug_selector(|| "outside".into())
                    .size(px(20.))
                    .track_focus(&self.outside)
                    .on_click({
                        let clicks = self.outside_clicks.clone();
                        move |_, _, _| clicks.set(clicks.get() + 1)
                    }),
            )
            .child(div().track_focus(&self.sibling))
    }
}

fn open(
    options: DockOptions,
    look: DockLook,
    specs: Vec<PanelSpec>,
    cx: &mut TestAppContext,
) -> (Entity<Host>, VisualTestContext) {
    let (host, mut visual) = cx.add_window_view(|window, cx| {
        let dock = cx.new(|cx| Dock::new(options, look, window, cx));
        let mut bodies = HashMap::new();
        for spec in specs {
            let id = spec.id.clone();
            let body = cx.new(|cx| Body {
                id: id.clone(),
                width: px(100.),
                focus: cx.focus_handle().tab_stop(true),
            });
            bodies.insert(id.clone(), body.clone());
            let panel = DockPanel::new(spec, format!("Panel {id}"), body)
                .look(|look| look.detachable = true);
            dock.update(cx, |dock, cx| dock.add_panel(panel, cx))
                .unwrap();
        }
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = events.clone();
        let _events = cx.subscribe(&dock, move |_, _, event: &DockViewEvent, _| {
            log.borrow_mut().push(event.clone());
        });
        Host {
            crumbs: cx.new(|cx| DockBreadcrumbs::new(dock.clone(), cx)),
            dock,
            bodies,
            outside: cx.focus_handle(),
            sibling: cx.focus_handle(),
            outside_clicks: Rc::default(),
            events,
            _events,
        }
    });
    let cx = &mut visual;
    cx.simulate_resize(size(px(900.), px(600.)));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked_with_frame();
    (host, visual)
}

fn specs(ids: &[&str]) -> Vec<PanelSpec> {
    ids.iter().map(|id| PanelSpec::new(*id)).collect()
}

fn columns() -> DockOptions {
    DockOptions {
        orientation: Orientation::Horizontal,
        policy: OpenPolicy::Multi,
        ..DockOptions::default()
    }
}

fn floating() -> DockOptions {
    DockOptions {
        auto_hide: true,
        hover_to_open: true,
        policy: OpenPolicy::Single,
        ..columns()
    }
}

fn dock(host: &Entity<Host>, cx: &mut VisualTestContext) -> Entity<Dock> {
    host.read_with(cx, |host, _| host.dock.clone())
}

fn read<R>(
    host: &Entity<Host>,
    cx: &mut VisualTestContext,
    read: impl FnOnce(&DockState) -> R,
) -> R {
    host.read_with(cx, |host, cx| read(host.dock.read(cx).state()))
}

fn is_open(host: &Entity<Host>, id: &str, cx: &mut VisualTestContext) -> bool {
    read(host, cx, |state| state.is_open(id))
}

fn order(host: &Entity<Host>, cx: &mut VisualTestContext) -> Vec<String> {
    read(host, cx, |state| state.order().map(str::to_owned).collect())
}

fn edit(host: &Entity<Host>, cx: &mut VisualTestContext, change: impl FnOnce(&mut DockState)) {
    dock(host, cx).update(cx, |dock, cx| dock.edit(change, cx));
    cx.run_until_parked_with_frame();
}

/// Everything reported since the last call, without window moves.
fn events(host: &Entity<Host>, cx: &mut VisualTestContext) -> Vec<DockViewEvent> {
    let mut events = host.read_with(cx, |host, _| host.events.take());
    events.retain(|event| !matches!(event, DockViewEvent::WindowMoved { .. }));
    events
}

fn bounds(selector: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not on screen"))
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let at = bounds(selector, cx).center();
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked_with_frame();
}

fn drag(from: gpui::Point<Pixels>, to: gpui::Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(from, None, Modifiers::none());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    let half = point((from.x + to.x) / 2., (from.y + to.y) / 2.);
    cx.simulate_mouse_move(half, LEFT, Modifiers::none());
    cx.simulate_mouse_move(to, LEFT, Modifiers::none());
    cx.run_until_parked_with_frame();
}

/// Presses and lets go, as a click from the keyboard needs both.
fn press(keys: &'static str, cx: &mut VisualTestContext) {
    for key in keys.split(' ') {
        cx.simulate_keystrokes(key);
        cx.run_until_parked_with_frame();
    }
}

fn release(at: gpui::Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked_with_frame();
}

fn wait(time: Duration, cx: &mut VisualTestContext) {
    cx.advance_clock(time);
    cx.run_until_parked_with_frame();
}

fn focus_body(host: &Entity<Host>, id: &str, cx: &mut VisualTestContext) {
    let focus = host.read_with(cx, |host, cx| host.bodies[id].read(cx).focus.clone());
    cx.update(|window, cx| window.focus(&focus, cx));
    cx.run_until_parked_with_frame();
}

#[gpui::test]
fn headers_disclose_their_panels(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(
        DockOptions::default(),
        DockLook::default(),
        specs(&["a", "b", "c"]),
        cx,
    );
    assert!(cx.debug_bounds("body-a").is_none());
    click("activator-a", cx);
    assert!(is_open(&host, "a", cx));
    let (body, next) = (bounds("body-a", cx), bounds("header-b", cx));
    assert!(body.top() >= bounds("header-a", cx).bottom());
    assert!(
        next.top() >= body.bottom(),
        "content pushes the next header down"
    );

    click("pin-a", cx);
    click("activator-b", cx);
    assert!(
        is_open(&host, "a", cx),
        "a pinned panel survives its sibling opening"
    );
    click("activator-c", cx);
    assert!(!is_open(&host, "b", cx), "an unpinned panel does not");
}

#[gpui::test]
fn filled_docks_share_all_their_space(cx: &mut TestAppContext) {
    let options = DockOptions {
        mode: DockMode::Fill,
        policy: OpenPolicy::Multi,
        ..DockOptions::default()
    };
    let (host, ref mut cx) = open(options, DockLook::default(), specs(&["a", "b"]), cx);
    edit(&host, cx, DockState::expand_all);
    let (a, b, all) = (
        bounds("panel-a", cx),
        bounds("panel-b", cx),
        bounds("dock", cx),
    );
    assert!((a.size.height - b.size.height).abs() <= px(2.));
    assert!(all.bottom() - b.bottom() <= px(2.));

    edit(&host, cx, |state| {
        state.options.orientation = Orientation::Horizontal
    });
    let (a, b) = (bounds("panel-a", cx), bounds("panel-b", cx));
    assert!((a.size.width - b.size.width).abs() <= px(2.));
    assert!(all.right() - b.right() <= px(2.));
}

#[gpui::test]
fn rail_buttons_open_columns_beside_the_rail(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(columns(), DockLook::default(), specs(&["a", "b"]), cx);
    click("activator-b", cx);
    click("activator-a", cx);
    let (rail, a, b) = (
        bounds("rail", cx),
        bounds("panel-a", cx),
        bounds("panel-b", cx),
    );
    assert_eq!(a.left(), rail.right());
    assert_eq!(
        b.left(),
        a.right(),
        "columns follow the order, not the opening sequence"
    );
    assert_eq!(a.size.width, px(230.));

    edit(&host, cx, |state| state.options.rail_side = RailSide::Right);
    let (rail, a, b) = (
        bounds("rail", cx),
        bounds("panel-a", cx),
        bounds("panel-b", cx),
    );
    assert!(rail.left() > a.left());
    assert_eq!(a.right(), rail.left());
    assert_eq!(b.right(), a.left());

    click("title-a", cx);
    assert!(!is_open(&host, "a", cx), "the column title folds it back");
}

#[gpui::test]
fn a_pinned_column_stands_before_the_rail_and_its_title_takes_the_focus(cx: &mut TestAppContext) {
    let options = DockOptions {
        rail_divider: Some(true),
        ..columns()
    };
    let (host, ref mut cx) = open(options, DockLook::default(), specs(&["a", "b"]), cx);
    click("activator-a", cx);
    cx.simulate_keystrokes("tab");
    click("pin-a", cx);
    let (rail, a) = (bounds("rail", cx), bounds("panel-a", cx));
    assert!(a.right() <= rail.left() + px(1.));
    assert!(
        cx.debug_bounds("splitter-a").is_none(),
        "the rail is not a movable boundary"
    );

    // The title collapses the column but the pin stays, so it returns to the same place.
    click("title-a", cx);
    assert!(!is_open(&host, "a", cx) && read(&host, cx, |state| state.is_pinned("a")));
    click("activator-a", cx);
    click("close-a", cx);
    assert!(
        !read(&host, cx, |state| state.is_pinned("a")),
        "close also forgets the pin"
    );

    edit(&host, cx, |state| {
        for id in ["a", "b"] {
            state.toggle_pin(id);
            state.set_open(id, true);
        }
    });
    assert_eq!(
        bounds("rail", cx).size.width,
        px(0.),
        "an empty rail takes no space"
    );
}

#[gpui::test]
fn activators_move_focus_open_and_reorder_from_the_keyboard(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(columns(), DockLook::default(), specs(&["a", "b", "c"]), cx);
    click("activator-a", cx);
    cx.simulate_keystrokes("left");
    assert!(!is_open(&host, "a", cx));
    cx.simulate_keystrokes("up right");
    assert!(is_open(&host, "c", cx), "focus wraps to the last button");
    press("home enter end left", cx);
    cx.run_until_parked_with_frame();
    assert!(is_open(&host, "a", cx) && !is_open(&host, "c", cx));
    cx.simulate_keystrokes("alt-up");
    assert_eq!(order(&host, cx), ["a", "c", "b"]);
}

#[gpui::test]
fn dragging_a_rail_button_reorders_and_a_cancelled_drag_does_not(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(columns(), DockLook::default(), specs(&["a", "b", "c"]), cx);
    let (a, c) = (
        bounds("activator-a", cx).center(),
        bounds("activator-c", cx),
    );
    let below = point(c.center().x, c.bottom() + px(4.));

    drag(a, below, cx);
    assert!(cx.debug_bounds("dock-insertion").is_some());
    cx.simulate_keystrokes("escape");
    release(below, cx);
    assert_eq!(order(&host, cx), ["a", "b", "c"], "Escape cancels");

    drag(a, below, cx);
    cx.simulate_mouse_move(below, None, Modifiers::none());
    release(below, cx);
    assert_eq!(
        order(&host, cx),
        ["a", "b", "c"],
        "so does a release the window missed"
    );

    drag(a, below, cx);
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked_with_frame();
    release(below, cx);
    assert_eq!(
        order(&host, cx),
        ["a", "b", "c"],
        "so does losing the window"
    );

    drag(a, below, cx);
    release(below, cx);
    assert_eq!(order(&host, cx), ["b", "c", "a"]);
    assert!(!is_open(&host, "a", cx), "the drop is not a click");
}

#[gpui::test]
fn columns_reorder_by_their_titles_on_either_side(cx: &mut TestAppContext) {
    for side in [RailSide::Left, RailSide::Right] {
        let options = DockOptions {
            rail_side: side,
            ..columns()
        };
        let (host, ref mut cx) = open(options, DockLook::default(), specs(&["a", "b", "c"]), cx);
        edit(&host, cx, |state| {
            state.set_open("a", true);
            state.set_open("c", true);
        });
        let from = bounds("title-a", cx).center();
        let far = bounds("panel-c", cx);
        let past = if side == RailSide::Left {
            far.right() - px(4.)
        } else {
            far.left() + px(4.)
        };
        let to = point(past, from.y);
        drag(from, to, cx);
        release(to, cx);
        assert_eq!(
            order(&host, cx),
            ["c", "b", "a"],
            "closed b keeps its place"
        );
    }
}

#[gpui::test]
fn boundaries_resize_cancel_and_collapse(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(columns(), DockLook::default(), specs(&["a", "b"]), cx);
    edit(&host, cx, DockState::expand_all);
    events(&host, cx);
    let grip = bounds("splitter-a", cx).center();

    cx.simulate_mouse_down(grip, MouseButton::Left, Modifiers::none());
    release(grip, cx);
    assert_eq!(
        read(&host, cx, |state| state.size_of("a")),
        None,
        "a click sets no size"
    );

    let right = point(grip.x + px(50.), grip.y);
    drag(grip, right, cx);
    assert_eq!(bounds("panel-a", cx).size.width, px(280.));
    cx.simulate_keystrokes("escape");
    release(right, cx);
    assert_eq!(bounds("panel-a", cx).size.width, px(230.));
    assert!(
        events(&host, cx).is_empty(),
        "a cancelled drag reports nothing"
    );

    drag(grip, right, cx);
    release(right, cx);
    assert_eq!(bounds("panel-a", cx).size.width, px(280.));
    assert_eq!(bounds("panel-b", cx).size.width, px(180.));
    assert_eq!(
        events(&host, cx),
        [DockViewEvent::Changed(DockEvent::SizesChanged)]
    );

    cx.simulate_keystrokes("left shift-right");
    cx.run_until_parked_with_frame();
    let after = 280. - SPLIT_STEP_PX + SPLIT_COARSE_STEP_PX;
    assert_eq!(read(&host, cx, |state| state.size_of("a")), Some(after));

    let grip = bounds("splitter-a", cx).center();
    let past = point(bounds("panel-a", cx).left() + px(2.), grip.y);
    drag(grip, past, cx);
    assert!(cx.debug_bounds("collapse-candidate").is_some());
    release(past, cx);
    assert!(
        !is_open(&host, "a", cx),
        "overdragging closes the squeezed panel"
    );
}

#[gpui::test]
fn a_right_rail_flips_the_boundary(cx: &mut TestAppContext) {
    let options = DockOptions {
        rail_side: RailSide::Right,
        ..columns()
    };
    let (host, ref mut cx) = open(options, DockLook::default(), specs(&["a", "b"]), cx);
    edit(&host, cx, DockState::expand_all);
    let grip = bounds("splitter-a", cx).center();
    let left = point(grip.x - px(40.), grip.y);
    drag(grip, left, cx);
    release(left, cx);
    assert_eq!(bounds("panel-a", cx).size.width, px(270.));
}

#[gpui::test]
fn a_short_rail_moves_buttons_into_a_menu(cx: &mut TestAppContext) {
    let ids = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let (host, ref mut cx) = open(columns(), DockLook::default(), specs(&ids), cx);
    cx.simulate_resize(size(px(900.), px(300.)));
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("activator-h").is_none());
    let more = bounds("more-panels", cx);
    assert!(more.bottom() <= bounds("rail", cx).bottom());

    click("more-panels", cx);
    click("menu-item-Panel h", cx);
    assert!(is_open(&host, "h", cx));
    click("more-panels", cx);
    assert!(cx.debug_bounds("popup-menu").is_some());
    click("more-panels", cx);
    assert!(
        cx.debug_bounds("popup-menu").is_none(),
        "a second click closes the menu"
    );

    edit(&host, cx, |state| {
        state.options.rail_overflow = RailOverflow::Pan
    });
    assert!(cx.debug_bounds("more-panels").is_none());
    let before = bounds("activator-a", cx).top();
    let press = bounds("activator-b", cx).center();
    let up = point(press.x, press.y - px(60.));
    cx.simulate_mouse_down(press, MouseButton::Middle, Modifiers::none());
    cx.simulate_mouse_move(up, Some(MouseButton::Middle), Modifiers::none());
    cx.simulate_mouse_up(up, MouseButton::Middle, Modifiers::none());
    cx.run_until_parked_with_frame();
    assert_eq!(bounds("activator-a", cx).top(), before - px(60.));
}

#[gpui::test]
fn hovering_opens_a_flyout_and_leaving_closes_it(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(floating(), DockLook::default(), specs(&["a", "b"]), cx);
    let button = bounds("activator-a", cx);
    cx.simulate_mouse_move(button.center(), None, Modifiers::none());
    wait(HOVER_OPEN_DELAY / 2, cx);
    assert!(!is_open(&host, "a", cx));
    wait(HOVER_OPEN_DELAY, cx);
    let flyout = bounds("flyout-a", cx);
    assert_eq!(flyout.left(), button.right());
    assert!(cx.debug_bounds("flyout-marker").is_some());

    let away = point(px(700.), px(500.));
    cx.simulate_mouse_move(away, None, Modifiers::none());
    wait(HOVER_LEAVE_GRACE / 2, cx);
    cx.simulate_mouse_move(flyout.center(), None, Modifiers::none());
    wait(HOVER_LEAVE_GRACE * 2, cx);
    assert!(
        is_open(&host, "a", cx),
        "reaching the panel in time keeps it"
    );

    cx.simulate_mouse_move(away, None, Modifiers::none());
    wait(HOVER_LEAVE_GRACE * 2, cx);
    assert!(!is_open(&host, "a", cx));

    // A press inside commits it, so leaving no longer closes it.
    cx.simulate_mouse_move(button.center(), None, Modifiers::none());
    wait(HOVER_OPEN_DELAY * 2, cx);
    let inside = bounds("flyout-a", cx);
    click("body-a", cx);
    assert!(inside.contains(&bounds("body-a", cx).center()));
    cx.simulate_mouse_move(away, None, Modifiers::none());
    wait(HOVER_LEAVE_GRACE * 2, cx);
    assert!(is_open(&host, "a", cx));
}

#[gpui::test]
fn a_menu_stops_the_hover_under_it(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(floating(), DockLook::default(), specs(&["a", "b"]), cx);
    let button = bounds("activator-a", cx).center();
    cx.simulate_mouse_move(button, None, Modifiers::none());
    cx.simulate_mouse_down(button, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(button, MouseButton::Right, Modifiers::none());
    assert!(cx.debug_bounds("popup-menu").is_some());
    wait(HOVER_OPEN_DELAY * 2, cx);
    assert!(!is_open(&host, "a", cx));
}

#[gpui::test]
fn flyouts_close_by_escape_outside_press_and_focus_leaving(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(floating(), DockLook::default(), specs(&["a", "b"]), cx);
    click("activator-a", cx);
    assert!(cx.debug_bounds("flyout-a").is_some());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked_with_frame();
    assert!(!is_open(&host, "a", cx));
    // Focus is back on the activator, so the keyboard opens it again.
    cx.simulate_keystrokes("right");
    cx.run_until_parked_with_frame();
    assert!(is_open(&host, "a", cx));

    let away = point(px(700.), px(500.));
    cx.simulate_click(away, Modifiers::none());
    cx.run_until_parked_with_frame();
    assert!(!is_open(&host, "a", cx));

    // Its own activator toggles it instead of dismissing and reopening it.
    click("activator-a", cx);
    click("activator-a", cx);
    assert!(!is_open(&host, "a", cx));

    click("activator-a", cx);
    focus_body(&host, "a", cx);
    assert!(is_open(&host, "a", cx), "focus inside does not close it");
    let other = cx.update(|_, cx| cx.focus_handle());
    cx.update(|window, cx| window.focus(&other, cx));
    cx.run_until_parked_with_frame();
    assert!(!is_open(&host, "a", cx));

    // Hovered open, it holds no focus. Escape still closes it.
    let button = bounds("activator-b", cx).center();
    cx.simulate_mouse_move(button, None, Modifiers::none());
    wait(HOVER_OPEN_DELAY * 2, cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked_with_frame();
    assert!(!is_open(&host, "b", cx));
}

#[gpui::test]
fn pinning_a_flyout_docks_the_same_content(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(floating(), DockLook::default(), specs(&["a", "b"]), cx);
    click("activator-a", cx);
    let floating = bounds("flyout-a", cx).size.width;
    focus_body(&host, "a", cx);
    click("pin-a", cx);
    assert!(cx.debug_bounds("flyout-a").is_none());
    let column = bounds("panel-a", cx);
    assert_eq!(column.size.width, floating, "docking does not resize it");
    assert!(column.contains(&bounds("body-a", cx).center()));
}

#[gpui::test]
fn vertical_flyouts_drop_below_their_header(cx: &mut TestAppContext) {
    let options = DockOptions {
        orientation: Orientation::Vertical,
        ..floating()
    };
    let (_, ref mut cx) = open(options, DockLook::default(), specs(&["a", "b"]), cx);
    let next = bounds("header-b", cx).top();
    click("activator-a", cx);
    let (header, flyout) = (bounds("header-a", cx), bounds("flyout-a", cx));
    assert_eq!(flyout.top(), header.bottom());
    assert!(flyout.size.width >= bounds("dock", cx).size.width.min(px(900. * 0.6)));
    assert_eq!(
        bounds("header-b", cx).top(),
        next,
        "nothing moves to make room"
    );
}

#[gpui::test]
fn a_panel_once_hidden_by_the_rail_anchors_to_its_header(cx: &mut TestAppContext) {
    let ids = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let (host, ref mut cx) = open(floating(), DockLook::default(), specs(&ids), cx);
    cx.simulate_resize(size(px(900.), px(300.)));
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("activator-h").is_none());
    edit(&host, cx, |state| {
        state.options.orientation = Orientation::Vertical;
        state.set_open("h", true);
    });
    cx.simulate_resize(size(px(900.), px(900.)));
    cx.run_until_parked_with_frame();
    let (header, flyout) = (bounds("header-h", cx), bounds("flyout-h", cx));
    assert_eq!(flyout.origin, header.bottom_left());
}

#[gpui::test]
fn the_panel_menu_runs_commands_and_returns_focus(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(columns(), DockLook::default(), specs(&["a", "b"]), cx);
    click("activator-a", cx);
    cx.simulate_keystrokes("shift-f10");
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("popup-menu").is_some());
    cx.simulate_keystrokes("enter");
    cx.run_until_parked_with_frame();
    assert!(read(&host, cx, |state| state.is_pinned("a")));
    cx.simulate_keystrokes("alt-down");
    assert_eq!(order(&host, cx), ["b", "a"], "focus returned to the button");

    let b = bounds("activator-b", cx).center();
    cx.simulate_mouse_down(b, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(b, MouseButton::Right, Modifiers::none());
    cx.run_until_parked_with_frame();
    click("menu-item-Move Up", cx);
    assert_eq!(order(&host, cx), ["b", "a"], "a disabled row does nothing");
    click("menu-item-Move Down", cx);
    assert_eq!(order(&host, cx), ["a", "b"]);
}

#[gpui::test]
fn leaves_ask_their_host_and_breadcrumbs_cut_the_path(cx: &mut TestAppContext) {
    let leaf = |parent: &str| LeafSpec {
        parent: Some(parent.into()),
        open: true,
    };
    let mut panels = specs(&["src", "ui", "dock", "view"]);
    panels.push(PanelSpec::leaf("file", leaf("view")));
    let (host, ref mut cx) = open(columns(), DockLook::default(), panels, cx);
    cx.simulate_resize(size(px(1400.), px(600.)));
    edit(&host, cx, DockState::expand_all);
    assert!(bounds("panel-file", cx).left() >= bounds("panel-view", cx).right());

    events(&host, cx);
    click("close-file", cx);
    let asked = DockEvent::LeafCloseRequested { id: "file".into() };
    assert_eq!(events(&host, cx), [DockViewEvent::Changed(asked)]);
    assert!(is_open(&host, "file", cx), "only the host closes a leaf");

    assert!(
        cx.debug_bounds("crumb-ui").is_none(),
        "a long path hides its middle"
    );
    click("crumbs-hidden", cx);
    assert!(cx.debug_bounds("crumb-ui").is_some());
    // Focus moved to the first revealed crumb, and stops at the ends.
    press("left left right enter", cx);
    cx.run_until_parked_with_frame();
    assert!(is_open(&host, "ui", cx) && !is_open(&host, "dock", cx));
    assert!(!is_open(&host, "file", cx), "a leaf closes with its parent");
    assert!(cx.debug_bounds("crumb-src").is_some());
}

#[gpui::test]
fn content_sized_columns_measure_once(cx: &mut TestAppContext) {
    let mut panels = specs(&["a", "b"]);
    panels[0].default_size = Some(DefaultSize::Content);
    panels[1].default_size = Some(DefaultSize::Px(300.));
    let (host, ref mut cx) = open(columns(), DockLook::default(), panels, cx);
    let body = host.read_with(cx, |host, _| host.bodies["a"].clone());
    body.update(cx, |body, _| body.width = px(200.));
    edit(&host, cx, DockState::expand_all);
    cx.run_frame();
    let measured = bounds("panel-a", cx).size.width;
    assert!(measured > px(216.) && measured < px(240.), "{measured:?}");
    assert_eq!(bounds("panel-b", cx).size.width, px(300.));

    body.update(cx, |body, cx| {
        body.width = px(120.);
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    assert_eq!(bounds("panel-a", cx).size.width, measured);
}

#[gpui::test]
fn animated_panels_grow_open(cx: &mut TestAppContext) {
    let look = DockLook {
        animated: true,
        ..DockLook::default()
    };
    let (host, ref mut cx) = open(columns(), look, specs(&["a"]), cx);
    dock(&host, cx).update(cx, |dock, cx| {
        dock.edit(|state| state.set_open("a", true), cx)
    });
    cx.advance_clock(Duration::from_millis(90));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked_with_frame();
    let growing = bounds("panel-a", cx).size.width;
    assert!(growing > px(0.) && growing < px(230.), "{growing:?}");
    wait(Duration::from_millis(200), cx);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked_with_frame();
    assert_eq!(bounds("panel-a", cx).size.width, px(230.));
}

fn other_window(cx: &mut VisualTestContext) -> Option<AnyWindowHandle> {
    let home = cx.update(|window, _| window.window_handle().window_id());
    let windows = cx.update(|_, cx| cx.windows());
    windows
        .into_iter()
        .find(|window| window.window_id() != home)
}

fn body_ids(host: &Entity<Host>, cx: &mut VisualTestContext) -> gpui::EntityId {
    host.read_with(cx, |host, _| host.bodies["a"].entity_id())
}

#[gpui::test]
fn a_detached_panel_keeps_its_view_and_redocks(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(columns(), DockLook::default(), specs(&["a", "b"]), cx);
    click("activator-a", cx);
    let body = body_ids(&host, cx);
    events(&host, cx);
    click("detach-a", cx);
    assert_eq!(
        events(&host, cx),
        [DockViewEvent::Detached { id: "a".into() }]
    );
    assert!(
        cx.debug_bounds("body-a").is_none(),
        "the view left this window"
    );
    let window = other_window(cx).expect("the panel has a window");
    let mut torn = VisualTestContext::from_window(window, cx);
    assert!(torn.debug_bounds("body-a").is_some());
    assert_eq!(torn.window_title().as_deref(), Some("Panel a"));

    // Asking again raises the same window.
    let entity = dock(&host, cx);
    cx.update(|window, cx| entity.update(cx, |dock, cx| dock.detach("a", window, cx)));
    cx.run_until_parked_with_frame();
    assert_eq!(cx.update(|_, cx| cx.windows().len()), 2);

    click("detach-a", cx);
    assert_eq!(
        events(&host, cx),
        [DockViewEvent::Redocked { id: "a".into() }]
    );
    assert!(other_window(cx).is_none());
    assert!(cx.debug_bounds("body-a").is_some());
    assert_eq!(body_ids(&host, cx), body);
}

#[gpui::test]
fn a_detached_panel_keeps_the_palette_of_its_dock(cx: &mut TestAppContext) {
    use cujuju_ui::theme::{Theme, theme};
    let (_host, ref mut cx) = open(columns(), DockLook::default(), specs(&["a", "b"]), cx);
    cx.update(|window, cx| Theme::light().apply_to(window, cx));
    click("activator-a", cx);
    click("detach-a", cx);
    let window = other_window(cx).expect("the panel has a window");
    let mut torn = VisualTestContext::from_window(window, cx);
    assert_eq!(torn.update(|window, cx| theme(window, cx)), Theme::light());
}

#[gpui::test]
fn closing_either_window_leaves_no_stray_panel(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(columns(), DockLook::default(), specs(&["a", "b"]), cx);
    click("activator-a", cx);
    click("detach-a", cx);
    let window = other_window(cx).expect("the panel has a window");
    window
        .update(cx, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked_with_frame();
    assert!(
        cx.debug_bounds("body-a").is_some(),
        "closing the window redocks the panel"
    );
    assert!(is_open(&host, "a", cx));

    click("detach-a", cx);
    assert!(other_window(cx).is_some());
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked_with_frame();
    assert!(
        cx.cx.update(|cx| cx.windows()).is_empty(),
        "the dock takes its windows along"
    );
}

#[gpui::test]
fn settings_round_trip_and_bad_windows_open_centered(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(columns(), DockLook::default(), specs(&["a", "b"]), cx);
    edit(&host, cx, |state| {
        state.set_open("b", true);
        state.toggle_pin("b");
        state.move_by("b", -1);
        state.set_size("b", 310.);
    });
    let mut saved =
        serde_json::to_value(dock(&host, cx).read_with(cx, |dock, _| dock.settings())).unwrap();
    let lost = json!({ "version": 1, "left": -9000., "top": 40., "width": 400., "height": 300. });
    let near = json!({ "version": 1, "left": 60., "top": 40., "width": 400., "height": 300. });
    saved["windows"] = json!({ "a": near, "b": lost });

    let mut app = cx.cx.clone();
    let (other, ref mut cx) = open(columns(), DockLook::default(), specs(&["a", "b"]), &mut app);
    let settings = DockSettings::from_saved(&saved).unwrap();
    dock(&other, cx).update(cx, |dock, cx| dock.restore(settings, cx));
    cx.run_until_parked_with_frame();
    assert_eq!(order(&other, cx), ["b", "a"]);
    assert!(is_open(&other, "b", cx) && read(&other, cx, |state| state.is_pinned("b")));
    assert_eq!(bounds("panel-b", cx).size.width, px(310.));

    let entity = dock(&other, cx);
    for (id, wide) in [("a", 400.), ("b", DEFAULT_WINDOW_WIDTH_PX as f32)] {
        cx.update(|window, cx| entity.update(cx, |dock, cx| dock.detach(id, window, cx)));
        cx.run_until_parked_with_frame();
        let mut widths = Vec::new();
        for window in cx.update(|_, cx| cx.windows()) {
            let mut view = VisualTestContext::from_window(window, cx);
            if view.window_title() == Some(format!("Panel {id}")) {
                widths.push(view.update(|window, _| f32::from(window.bounds().size.width)));
            }
        }
        assert_eq!(widths, [wide]);
    }
}

#[gpui::test]
fn a_panning_rail_still_reorders_its_buttons(cx: &mut TestAppContext) {
    let ids = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let options = DockOptions {
        rail_overflow: RailOverflow::Pan,
        ..columns()
    };
    let (host, ref mut cx) = open(options, DockLook::default(), specs(&ids), cx);
    cx.simulate_resize(size(px(900.), px(300.)));
    cx.run_until_parked_with_frame();
    let (from, to) = (bounds("activator-a", cx), bounds("activator-b", cx));
    let below = point(to.center().x, to.bottom() - px(2.));
    drag(from.center(), below, cx);
    release(below, cx);
    assert_eq!(order(&host, cx)[..2], ["b", "a"]);
    assert_eq!(
        bounds("activator-b", cx).top(),
        from.top(),
        "nothing panned"
    );
}

#[gpui::test]
fn a_cancelled_drag_owns_its_release(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(columns(), DockLook::default(), specs(&["a", "b"]), cx);
    let button = bounds("activator-a", cx).center();
    drag(button, button + point(px(0.), px(60.)), cx);
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_move(button, LEFT, Modifiers::none());
    release(button, cx);
    assert!(!is_open(&host, "a", cx));
    click("activator-a", cx);
    assert!(is_open(&host, "a", cx), "the next click is ordinary");
}

#[gpui::test]
fn a_drag_stops_the_hover_it_began_under(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(floating(), DockLook::default(), specs(&["a", "b"]), cx);
    let button = bounds("activator-a", cx).center();
    drag(button, button + point(px(0.), px(8.)), cx);
    wait(HOVER_OPEN_DELAY * 2, cx);
    assert!(!is_open(&host, "a", cx));
}

#[gpui::test]
fn reopening_at_once_leaves_one_window(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(columns(), DockLook::default(), specs(&["a", "b"]), cx);
    let entity = dock(&host, cx);
    cx.update(|window, cx| {
        entity.update(cx, |dock, cx| {
            dock.detach("a", window, cx);
            dock.redock("a", cx);
            dock.detach("a", window, cx);
        });
    });
    cx.run_until_parked_with_frame();
    assert_eq!(cx.update(|_, cx| cx.windows().len()), 2);
    entity.update(cx, |dock, cx| dock.redock("a", cx));
    cx.run_until_parked_with_frame();
    assert!(other_window(cx).is_none());
}

/// A rail too short for its buttons, with focus on a control outside the dock.
fn panning(cx: &mut TestAppContext) -> (Entity<Host>, VisualTestContext) {
    let ids = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let options = DockOptions {
        rail_overflow: RailOverflow::Pan,
        ..columns()
    };
    let (host, mut visual) = open(options, DockLook::default(), specs(&ids), cx);
    let cx = &mut visual;
    cx.simulate_resize(size(px(900.), px(300.)));
    focus_outside(&host, |host| &host.outside, cx);
    let button = bounds("activator-b", cx).center();
    cx.simulate_mouse_move(button, None, Modifiers::none());
    (host, visual)
}

fn focus_outside(
    host: &Entity<Host>,
    handle: impl FnOnce(&Host) -> &FocusHandle,
    cx: &mut VisualTestContext,
) {
    let focus = host.read_with(cx, |host, _| handle(host).clone());
    cx.update(|window, cx| window.focus(&focus, cx));
    cx.run_until_parked_with_frame();
}

fn space_down(cx: &mut VisualTestContext) {
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.run_until_parked_with_frame();
}

fn space_up(cx: &mut VisualTestContext) {
    let keystroke = gpui::Keystroke::parse("space").unwrap();
    cx.simulate_event(gpui::KeyUpEvent { keystroke });
    cx.run_until_parked_with_frame();
}

/// Drags up from the second button. Returns how far the rail moved, having put the order back.
fn drag_rail(host: &Entity<Host>, cx: &mut VisualTestContext) -> Pixels {
    let button = bounds("activator-b", cx);
    let to = button.center() - point(px(0.), px(40.));
    drag(button.center(), to, cx);
    release(to, cx);
    let moved = bounds("activator-b", cx).top() - button.top();
    if order(host, cx)[0] == "b" {
        edit(host, cx, |state| state.move_to("b", 1));
        return px(0.);
    }
    moved
}

#[gpui::test]
fn held_space_pans_from_a_rail_button(cx: &mut TestAppContext) {
    let (host, ref mut cx) = panning(cx);
    space_down(cx);
    assert_eq!(drag_rail(&host, cx), px(-40.));
    assert!(!is_open(&host, "b", cx), "the pan's release clicks nothing");
    let outside = host.read_with(cx, |host, _| host.outside.clone());
    assert!(cx.update(|window, _| outside.is_focused(window)));
    space_up(cx);
    let clicks = |cx: &mut VisualTestContext| host.read_with(cx, |h, _| h.outside_clicks.get());
    assert_eq!(clicks(cx), 0, "a Space spent on a pan activates nothing");
    press("space", cx);
    assert_eq!(clicks(cx), 1, "an ordinary Space still does");
}

#[gpui::test]
fn a_space_released_after_focus_moves_disarms(cx: &mut TestAppContext) {
    let (host, ref mut cx) = panning(cx);
    space_down(cx);
    focus_outside(&host, |host| &host.sibling, cx);
    assert_eq!(drag_rail(&host, cx), px(-40.), "still held");
    space_up(cx);
    assert_eq!(drag_rail(&host, cx), px(0.));
}

#[gpui::test]
fn lost_focus_and_deactivation_disarm_a_held_space(cx: &mut TestAppContext) {
    let (host, ref mut cx) = panning(cx);
    space_down(cx);
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked_with_frame();
    // This release reaches no element, so nothing else could clear it.
    space_up(cx);
    assert_eq!(drag_rail(&host, cx), px(0.));

    focus_outside(&host, |host| &host.outside, cx);
    space_down(cx);
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked_with_frame();
    assert_eq!(drag_rail(&host, cx), px(0.));
}

#[gpui::test]
fn a_focused_rail_button_keeps_space(cx: &mut TestAppContext) {
    let (host, ref mut cx) = panning(cx);
    click("activator-a", cx);
    edit(&host, cx, |state| state.set_open("a", false));
    space_down(cx);
    assert_eq!(drag_rail(&host, cx), px(0.));
    space_up(cx);
    click("activator-a", cx);
    assert!(is_open(&host, "a", cx));
    press("space", cx);
    assert!(!is_open(&host, "a", cx));
}

#[gpui::test]
fn reduced_motion_opens_panels_at_once(cx: &mut TestAppContext) {
    let look = DockLook {
        animated: true,
        ..DockLook::default()
    };
    let (host, ref mut cx) = open(columns(), look, specs(&["a"]), cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    edit(&host, cx, |state| state.set_open("a", true));
    assert_eq!(bounds("panel-a", cx).size.width, px(230.));
}

#[gpui::test]
fn tab_reaches_the_rail_once(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(columns(), DockLook::default(), specs(&["a", "b", "c"]), cx);
    let next = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.focus_next(cx);
            window.focused(cx)
        })
    };
    let first = next(cx);
    assert!(first.is_some());
    assert_eq!(next(cx), first, "the closed rail is the only stop");
    cx.run_until_parked_with_frame();
    press("down enter", cx);
    assert!(is_open(&host, "b", cx), "arrows move within the rail");
}

#[gpui::test]
fn a_key_press_does_not_end_a_hover(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(floating(), DockLook::default(), specs(&["a", "b"]), cx);
    let button = bounds("activator-a", cx).center();
    cx.simulate_mouse_move(button, None, Modifiers::none());
    wait(HOVER_OPEN_DELAY * 2, cx);
    assert!(is_open(&host, "a", cx));
    focus_outside(&host, |host| &host.outside, cx);
    press("x", cx);
    wait(Duration::from_secs(2), cx);
    assert!(is_open(&host, "a", cx), "the pointer never left");
}

#[gpui::test]
fn a_spent_space_stays_spent_through_deactivation(cx: &mut TestAppContext) {
    let (host, ref mut cx) = panning(cx);
    space_down(cx);
    assert_eq!(drag_rail(&host, cx), px(-40.));
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked_with_frame();
    space_up(cx);
    let clicks = |cx: &mut VisualTestContext| host.read_with(cx, |h, _| h.outside_clicks.get());
    assert_eq!(clicks(cx), 0);
    press("space", cx);
    assert_eq!(clicks(cx), 1);
}

#[gpui::test]
fn a_rail_that_is_gone_takes_no_press(cx: &mut TestAppContext) {
    let (host, ref mut cx) = panning(cx);
    edit(&host, cx, |state| {
        state.options.orientation = Orientation::Vertical;
    });
    space_down(cx);
    let (from, to) = (bounds("activator-a", cx), bounds("activator-b", cx));
    let start = point(px(10.), from.center().y);
    let below = point(px(10.), to.bottom() - px(2.));
    drag(start, below, cx);
    release(below, cx);
    assert_eq!(order(&host, cx)[..2], ["b", "a"]);
}

/// A page that mounts its dock after the window opens.
struct Late {
    focus: FocusHandle,
    dock: Option<Entity<Dock>>,
}

impl Render for Late {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        cujuju_ui::hooks::track_held_space(div())
            .track_focus(&self.focus)
            .size_full()
            .children(self.dock.clone())
    }
}

#[gpui::test]
fn a_space_held_before_the_dock_mounts_is_still_let_go(cx: &mut TestAppContext) {
    let (page, ref mut cx) = cx.add_window_view(|window, cx| {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Late { focus, dock: None }
    });
    cx.simulate_resize(size(px(900.), px(300.)));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked_with_frame();
    space_down(cx);
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked_with_frame();
    let dock = page.update_in(cx, |page, window, cx| {
        let options = DockOptions {
            rail_overflow: RailOverflow::Pan,
            ..columns()
        };
        let dock = cx.new(|cx| Dock::new(options, DockLook::default(), window, cx));
        for spec in specs(&["a", "b", "c", "d", "e", "f", "g", "h"]) {
            let id = spec.id.clone();
            let body = cx.new(|cx| Body {
                id: id.clone(),
                width: px(100.),
                focus: cx.focus_handle(),
            });
            let panel = DockPanel::new(spec, format!("Panel {id}"), body);
            dock.update(cx, |dock, cx| dock.add_panel(panel, cx))
                .unwrap();
        }
        page.dock = Some(dock.clone());
        cx.notify();
        dock
    });
    cx.run_until_parked_with_frame();
    let button = bounds("activator-a", cx).center();
    let to = bounds("activator-b", cx);
    let below = point(to.center().x, to.bottom() - px(2.));
    drag(button, below, cx);
    release(below, cx);
    let first = dock.read_with(cx, |dock, _| dock.state().order().next().map(str::to_owned));
    assert_eq!(first.as_deref(), Some("b"), "an ordinary drag reorders");
}

#[gpui::test]
fn a_repeat_that_looks_like_a_press_keeps_space_spent(cx: &mut TestAppContext) {
    let (host, ref mut cx) = panning(cx);
    space_down(cx);
    assert_eq!(drag_rail(&host, cx), px(-40.));
    // X11 reports key repeats as new presses.
    space_down(cx);
    space_up(cx);
    let clicks = host.read_with(cx, |host, _| host.outside_clicks.get());
    assert_eq!(clicks, 0);
}

#[gpui::test]
fn an_x11_repeat_after_reactivation_rearms_space_and_clicks_on_release(cx: &mut TestAppContext) {
    let (host, ref mut cx) = panning(cx);
    let clicks = |cx: &mut VisualTestContext| host.read_with(cx, |h, _| h.outside_clicks.get());

    // After deactivation disarms the hold, an X11 repeat (is_held = false) looks like a fresh press.
    space_down(cx);
    assert_eq!(drag_rail(&host, cx), px(-40.));
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked_with_frame();
    space_down(cx);
    space_up(cx);
    assert_eq!(clicks(cx), 1);

    // That repeat also re-arms Space panning without a new physical press.
    space_down(cx);
    assert_eq!(drag_rail(&host, cx), px(-40.));
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked_with_frame();
    space_down(cx);
    assert_eq!(drag_rail(&host, cx), px(-40.));
    space_up(cx);
    assert_eq!(clicks(cx), 1);
}

fn send_touch(id: u64, phase: TouchPhase, position: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_event(TouchEvent {
        id: TouchId(id),
        phase,
        position,
        ..Default::default()
    });
    cx.run_until_parked_with_frame();
}

#[gpui::test]
fn touch_dispatch_on_rails_and_splitters_leaves_mouse_drags_intact(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(columns(), DockLook::default(), specs(&["a", "b", "c"]), cx);

    // Rail button: touch start, move, second contact, release and cancel do not reorder or open.
    let from = bounds("activator-a", cx).center();
    let to = bounds("activator-b", cx);
    let below = point(to.center().x, to.bottom() - px(2.));
    send_touch(1, TouchPhase::Started, from, cx);
    send_touch(2, TouchPhase::Started, below, cx);
    send_touch(1, TouchPhase::Moved, below, cx);
    send_touch(2, TouchPhase::Ended, below, cx);
    send_touch(1, TouchPhase::Ended, below, cx);
    send_touch(3, TouchPhase::Started, from, cx);
    send_touch(3, TouchPhase::Moved, below, cx);
    send_touch(3, TouchPhase::Cancelled, below, cx);
    assert_eq!(order(&host, cx), ["a", "b", "c"]);
    assert!(!is_open(&host, "a", cx));

    // Mouse rail drag back onto A suppresses its trailing click; the next plain click opens A.
    drag(from, below, cx);
    cx.simulate_mouse_move(from, LEFT, Modifiers::none());
    release(from, cx);
    assert!(!is_open(&host, "a", cx));
    click("activator-a", cx);
    assert!(is_open(&host, "a", cx));
    edit(&host, cx, |state| state.set_open("a", false));

    // Mouse rail reorder still works after touch dispatch.
    drag(from, below, cx);
    release(below, cx);
    assert_eq!(order(&host, cx), ["b", "a", "c"]);

    // Splitter: touch start, move, second contact, release and cancel do not resize.
    edit(&host, cx, DockState::expand_all);
    let before = bounds("panel-a", cx).size.width;
    let grip = bounds("splitter-a", cx).center();
    let wider = grip + point(px(60.), px(0.));
    send_touch(4, TouchPhase::Started, grip, cx);
    send_touch(5, TouchPhase::Started, wider, cx);
    send_touch(4, TouchPhase::Moved, wider, cx);
    send_touch(5, TouchPhase::Ended, wider, cx);
    send_touch(4, TouchPhase::Ended, wider, cx);
    send_touch(6, TouchPhase::Started, grip, cx);
    send_touch(6, TouchPhase::Moved, wider, cx);
    send_touch(6, TouchPhase::Cancelled, wider, cx);
    assert_eq!(bounds("panel-a", cx).size.width, before);

    drag(grip, wider, cx);
    cx.simulate_keystrokes("escape");
    release(wider, cx);
    assert_eq!(bounds("panel-a", cx).size.width, before);

    drag(grip, wider, cx);
    release(wider, cx);
    assert!(bounds("panel-a", cx).size.width > before);
}

fn a11y_tree(cx: &mut VisualTestContext) -> serde_json::Value {
    cx.update(|w, _| w.refresh());
    cx.run_until_parked_with_frame();
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("accessibility tree is active");
    serde_json::from_str(&json).expect("valid a11y tree json")
}

fn a11y_nodes<'a>(tree: &'a serde_json::Value, element_id: &str) -> Vec<&'a serde_json::Value> {
    let target = format!("Name(\"{element_id}\")");
    tree["nodes"]
        .as_object()
        .expect("a11y nodes map")
        .values()
        .filter(|node| node["element_id"].as_str() == Some(target.as_str()))
        .collect()
}

fn a11y_node<'a>(tree: &'a serde_json::Value, element_id: &str) -> &'a serde_json::Value {
    let matches = a11y_nodes(tree, element_id);
    assert_eq!(
        matches.len(),
        1,
        "expected exactly one a11y node for {element_id}, got {}",
        matches.len()
    );
    matches[0]
}

fn accesskit_id(node: &serde_json::Value) -> String {
    node["accesskit_id"]
        .as_str()
        .expect("node has accesskit_id")
        .to_owned()
}

#[gpui::test]
fn rail_tabs_and_panels_expose_stable_accessibility_semantics(cx: &mut TestAppContext) {
    let options = DockOptions {
        policy: OpenPolicy::Single,
        ..columns()
    };
    let (host, ref mut cx) = open(options, DockLook::default(), specs(&["a", "b"]), cx);
    cx.simulate_accessibility_activation();

    let closed = a11y_tree(cx);
    let strip = a11y_node(&closed, "rail-strip");
    assert_eq!(strip["aria"]["role"], "TabList");
    assert_eq!(strip["aria"]["orientation"], "Vertical");
    assert_eq!(strip["aria"]["label"], "Panels");

    let tab_a = a11y_node(&closed, "activator-a");
    let tab_b = a11y_node(&closed, "activator-b");
    let tab_a_id = accesskit_id(tab_a);
    let tab_b_id = accesskit_id(tab_b);
    assert_eq!(tab_a["aria"]["role"], "Tab");
    assert_eq!(tab_a["aria"]["label"], "Panel a");
    assert_eq!(tab_a["aria"]["selected"], false);
    assert!(tab_a["aria"].get("expanded").is_none());
    assert_eq!(tab_b["aria"]["selected"], false);
    assert!(a11y_nodes(&closed, "content-a").is_empty());
    assert!(a11y_nodes(&closed, "content-b").is_empty());

    click("activator-a", cx);
    let open_a = a11y_tree(cx);
    let tab_a = a11y_node(&open_a, "activator-a");
    assert_eq!(accesskit_id(tab_a), tab_a_id);
    assert_eq!(tab_a["aria"]["selected"], true);
    assert!(tab_a["aria"].get("expanded").is_none());
    let panel_a = a11y_node(&open_a, "content-a");
    let panel_a_id = accesskit_id(panel_a);
    assert_eq!(panel_a["aria"]["role"], "TabPanel");
    assert_eq!(panel_a["aria"]["label"], "Panel a");
    let title_a = a11y_node(&open_a, "title-a");
    assert_eq!(title_a["aria"]["role"], "Button");
    assert_eq!(title_a["aria"]["label"], "Panel a");
    assert_eq!(title_a["aria"]["expanded"], true);
    assert!(a11y_nodes(&open_a, "content-b").is_empty());

    click("activator-b", cx);
    let open_b = a11y_tree(cx);
    assert_eq!(a11y_node(&open_b, "activator-a")["aria"]["selected"], false);
    assert!(a11y_nodes(&open_b, "content-a").is_empty());
    let tab_b = a11y_node(&open_b, "activator-b");
    assert_eq!(accesskit_id(tab_b), tab_b_id);
    assert_eq!(tab_b["aria"]["selected"], true);
    assert_eq!(a11y_node(&open_b, "content-b")["aria"]["role"], "TabPanel");

    // Reopening a panel keeps the same AccessKit node ID.
    click("activator-a", cx);
    let reopened_a = a11y_tree(cx);
    assert_eq!(
        accesskit_id(a11y_node(&reopened_a, "content-a")),
        panel_a_id
    );

    // Single policy without a rail divider still keeps a pinned tab selected beside another open tab.
    edit(&host, cx, |state| state.toggle_pin("a"));
    click("activator-b", cx);
    let single_with_pin = a11y_tree(cx);
    assert_eq!(
        a11y_node(&single_with_pin, "activator-a")["aria"]["selected"],
        true
    );
    assert_eq!(
        a11y_node(&single_with_pin, "activator-b")["aria"]["selected"],
        true
    );
    assert_eq!(
        accesskit_id(a11y_node(&single_with_pin, "content-a")),
        panel_a_id
    );
    assert_eq!(
        a11y_node(&single_with_pin, "content-b")["aria"]["role"],
        "TabPanel"
    );
    edit(&host, cx, |state| {
        state.toggle_pin("a");
        state.set_open("b", false);
    });

    // Unpinning with a rail divider returns A to the rail while keeping both A and B open.
    edit(&host, cx, |state| {
        state.options.rail_divider = Some(true);
        state.toggle_pin("a");
    });
    click("activator-b", cx);
    edit(&host, cx, |state| state.toggle_pin("a"));
    let unpinned_with_divider = a11y_tree(cx);
    assert_eq!(
        a11y_node(&unpinned_with_divider, "activator-a")["aria"]["selected"],
        true
    );
    assert_eq!(
        a11y_node(&unpinned_with_divider, "activator-b")["aria"]["selected"],
        true
    );
    edit(&host, cx, |state| {
        state.options.rail_divider = None;
        state.set_open("b", false);
    });

    // Multi policy allows both tabs selected and both panels present.
    edit(&host, cx, |state| {
        state.options.policy = OpenPolicy::Multi;
        state.set_open("b", true);
    });
    let multi = a11y_tree(cx);
    assert_eq!(a11y_node(&multi, "activator-a")["aria"]["selected"], true);
    assert_eq!(a11y_node(&multi, "activator-b")["aria"]["selected"], true);
    assert_eq!(a11y_node(&multi, "content-a")["aria"]["role"], "TabPanel");
    assert_eq!(a11y_node(&multi, "content-b")["aria"]["role"], "TabPanel");

    // Updating panel metadata updates both tab and panel labels with stable IDs.
    dock(&host, cx).update(cx, |dock, cx| {
        dock.update_panel(
            "a",
            |look| {
                look.title = "Explorer".into();
                look.count = Some("3".into());
                look.badge = Some(Badge::Danger);
            },
            cx,
        );
    });
    let updated = a11y_tree(cx);
    let tab_a = a11y_node(&updated, "activator-a");
    let panel_a = a11y_node(&updated, "content-a");
    assert_eq!(accesskit_id(tab_a), tab_a_id);
    assert_eq!(accesskit_id(panel_a), panel_a_id);
    assert_eq!(tab_a["aria"]["label"], "Explorer, 3, danger");
    assert_eq!(panel_a["aria"]["label"], "Explorer");

    // Pinning without auto-hide keeps the rail tab with its pinned label; enabling auto-hide
    // moves the activator to the column title while keeping the panel node and its ID.
    edit(&host, cx, |state| state.toggle_pin("a"));
    let pinned_rail = a11y_tree(cx);
    let pinned_tab_a = a11y_node(&pinned_rail, "activator-a");
    assert_eq!(accesskit_id(pinned_tab_a), tab_a_id);
    assert_eq!(pinned_tab_a["aria"]["label"], "Explorer, 3, danger, pinned");
    assert_eq!(
        accesskit_id(a11y_node(&pinned_rail, "content-a")),
        panel_a_id
    );
    edit(&host, cx, |state| state.options.auto_hide = true);
    let pinned = a11y_tree(cx);
    assert!(a11y_nodes(&pinned, "activator-a").is_empty());
    let title_a = a11y_node(&pinned, "title-a");
    assert_eq!(title_a["aria"]["role"], "Button");
    assert_eq!(title_a["aria"]["expanded"], true);
    assert_eq!(title_a["aria"]["label"], "Explorer, 3, danger, pinned");
    let pinned_panel_a = a11y_node(&pinned, "content-a");
    assert_eq!(pinned_panel_a["aria"]["role"], "TabPanel");
    assert_eq!(accesskit_id(pinned_panel_a), panel_a_id);

    // Vertical orientation uses disclosure buttons with expanded state and Region panels.
    edit(&host, cx, |state| {
        state.options.orientation = Orientation::Vertical;
    });
    let vertical = a11y_tree(cx);
    let header_a = a11y_node(&vertical, "activator-a");
    assert_eq!(header_a["aria"]["role"], "Button");
    assert_eq!(header_a["aria"]["expanded"], true);
    assert!(header_a["aria"].get("selected").is_none());
    assert_eq!(a11y_node(&vertical, "content-a")["aria"]["role"], "Region");

    edit(&host, cx, |state| state.set_open("a", false));
    let vertical_closed = a11y_tree(cx);
    assert_eq!(
        a11y_node(&vertical_closed, "activator-a")["aria"]["expanded"],
        false
    );
    assert!(a11y_nodes(&vertical_closed, "content-a").is_empty());
}

#[gpui::test]
fn hidden_removed_floated_and_detached_panels_keep_valid_a11y_trees(cx: &mut TestAppContext) {
    // Overflowed rail tabs disappear behind more-panels while open panels stay valid, and
    // returning from overflow restores the same AccessKit node ID.
    let (host, ref mut cx) = open(
        columns(),
        DockLook::default(),
        specs(&["a", "b", "c", "d", "e", "f", "g", "h"]),
        cx,
    );
    cx.simulate_resize(size(px(900.), px(900.)));
    cx.simulate_accessibility_activation();
    let full_rail = a11y_tree(cx);
    let tab_h_id = accesskit_id(a11y_node(&full_rail, "activator-h"));

    cx.simulate_resize(size(px(900.), px(160.)));
    edit(&host, cx, |state| state.set_open("h", true));
    let overflowed = a11y_tree(cx);
    assert!(a11y_nodes(&overflowed, "activator-h").is_empty());
    let more = a11y_node(&overflowed, "more-panels");
    assert_eq!(more["aria"]["role"], "Button");
    assert_eq!(more["aria"]["expanded"], false);
    let panel_h = a11y_node(&overflowed, "content-h");
    let panel_h_id = accesskit_id(panel_h);
    assert_eq!(panel_h["aria"]["role"], "TabPanel");
    assert_eq!(panel_h["aria"]["label"], "Panel h");

    cx.simulate_resize(size(px(900.), px(900.)));
    let restored_rail = a11y_tree(cx);
    assert_eq!(
        accesskit_id(a11y_node(&restored_rail, "activator-h")),
        tab_h_id
    );
    assert_eq!(
        accesskit_id(a11y_node(&restored_rail, "content-h")),
        panel_h_id
    );

    // Removing a panel removes both its rail tab and its panel node.
    dock(&host, cx).update(cx, |dock, cx| {
        dock.remove_panel("h", cx);
        dock.remove_panel("a", cx);
    });
    let removed = a11y_tree(cx);
    assert!(a11y_nodes(&removed, "content-h").is_empty());
    assert!(a11y_nodes(&removed, "activator-a").is_empty());

    // Floated (flyout) panel exposes Dialog + TabPanel with stable IDs across reopen and clears on Escape.
    edit(&host, cx, |state| {
        state.options = floating();
    });
    click("activator-b", cx);
    let floated = a11y_tree(cx);
    let tab_b = a11y_node(&floated, "activator-b");
    assert_eq!(tab_b["aria"]["role"], "Tab");
    assert_eq!(tab_b["aria"]["selected"], true);
    assert!(tab_b["aria"].get("expanded").is_none());
    let dialog_b = a11y_node(&floated, "flyout-b");
    let dialog_b_id = accesskit_id(dialog_b);
    assert_eq!(dialog_b["aria"]["role"], "Dialog");
    assert_eq!(dialog_b["aria"]["label"], "Panel b");
    let panel_b = a11y_node(&floated, "content-b");
    let flyout_panel_b_id = accesskit_id(panel_b);
    assert_eq!(panel_b["aria"]["role"], "TabPanel");
    assert_eq!(panel_b["aria"]["label"], "Panel b");

    press("escape", cx);
    let dismissed = a11y_tree(cx);
    assert_eq!(
        a11y_node(&dismissed, "activator-b")["aria"]["selected"],
        false
    );
    assert!(a11y_nodes(&dismissed, "flyout-b").is_empty());
    assert!(a11y_nodes(&dismissed, "content-b").is_empty());

    click("activator-b", cx);
    let refloated = a11y_tree(cx);
    assert_eq!(accesskit_id(a11y_node(&refloated, "flyout-b")), dialog_b_id);
    assert_eq!(
        accesskit_id(a11y_node(&refloated, "content-b")),
        flyout_panel_b_id
    );
    press("escape", cx);

    // Detached panel leaves no duplicate TabPanel in the main window and exposes a Region in its own window.
    edit(&host, cx, |state| {
        state.options = columns();
        state.set_open("b", true);
    });
    let docked = a11y_tree(cx);
    let docked_b_id = accesskit_id(a11y_node(&docked, "content-b"));

    click("detach-b", cx);
    let main_detached = a11y_tree(cx);
    assert_eq!(
        a11y_node(&main_detached, "activator-b")["aria"]["selected"],
        true
    );
    assert!(a11y_nodes(&main_detached, "content-b").is_empty());
    let attach = a11y_node(&main_detached, "attach-b");
    assert_eq!(attach["aria"]["role"], "Button");
    assert_eq!(attach["aria"]["label"], "Dock this panel");

    let windows = cx.windows();
    assert_eq!(windows.len(), 2);
    let detached_window = windows
        .into_iter()
        .find(|window| *window != cx.window_handle())
        .expect("detached window");
    let mut detached_cx = VisualTestContext::from_window(detached_window, cx);
    detached_cx.simulate_accessibility_activation();
    let detached_tree = a11y_tree(&mut detached_cx);
    let detached_content = a11y_node(&detached_tree, "detached-content");
    assert_eq!(detached_content["aria"]["role"], "Region");
    assert_eq!(detached_content["aria"]["label"], "Panel b");

    // Redocking restores content-b in the main window with the same stable AccessKit node ID.
    click("detach-b", cx);
    let redocked = a11y_tree(cx);
    let panel_b = a11y_node(&redocked, "content-b");
    assert_eq!(panel_b["aria"]["role"], "TabPanel");
    assert_eq!(panel_b["aria"]["label"], "Panel b");
    assert_eq!(accesskit_id(panel_b), docked_b_id);
}
