use cujuju_ui::tiling::*;
use cujuju_workspace::tiling::{DockSide, LayoutRect, SplitDir, TileNode, TileSize, TileSlot};
use gpui::{
    AnyElement, App, Bounds, Context, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent,
    Pixels, Point, Render, Subscription, TestAppContext, VisualTestContext, Window, div, point,
    prelude::*, px, size,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const HEADER: Pixels = px(30.);
const LEFT: Option<MouseButton> = Some(MouseButton::Left);

/// A tile body with state of its own, to prove moves keep it.
struct Body {
    id: String,
    renders: usize,
}

impl Render for Body {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        let selector = format!("body-{}", self.id);
        div().debug_selector(move || selector).flex_1()
    }
}

struct Host {
    workspace: Entity<TilingWorkspace>,
    bodies: Rc<RefCell<HashMap<String, Entity<Body>>>>,
    events: Rc<RefCell<Vec<TilingEvent>>>,
    _events: Subscription,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.workspace.clone())
    }
}

fn tile(
    bodies: &Rc<RefCell<HashMap<String, Entity<Body>>>>,
    tile: &TileContext,
    cx: &mut App,
) -> AnyElement {
    let body = bodies
        .borrow_mut()
        .entry(tile.id.clone())
        .or_insert_with(|| {
            let id = tile.id.clone();
            cx.new(|_| Body { id, renders: 0 })
        })
        .clone();
    let grip = tile.clone();
    let selector = format!("grip-{}", tile.id);
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(
            div()
                .relative()
                .flex()
                .flex_none()
                .h(HEADER)
                .debug_selector(move || selector)
                .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    grip.start_move(event, window, cx);
                })
                .child(tile.tab_target())
                .child(tile.tab_strip(TabStripOptions::default())),
        )
        .child(body)
        .into_any_element()
}

fn open(
    layout: Option<TileNode>,
    options: TilingOptions,
    cx: &mut TestAppContext,
) -> (Entity<Host>, &mut VisualTestContext) {
    let (host, cx) = cx.add_window_view(|window, cx| {
        let bodies = Rc::new(RefCell::new(HashMap::new()));
        let render = bodies.clone();
        let workspace = cx.new(|cx| {
            TilingWorkspace::new(
                layout,
                options,
                move |context, _, cx| tile(&render, context, cx),
                window,
                cx,
            )
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = events.clone();
        let _events = cx.subscribe(&workspace, move |_, _, event: &TilingEvent, _| {
            log.borrow_mut().push(event.clone());
        });
        Host {
            workspace,
            bodies,
            events,
            _events,
        }
    });
    cx.simulate_resize(size(px(808.), px(608.)));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (host, cx)
}

fn pair() -> Option<TileNode> {
    Some(TileNode::row(
        [1.0, 1.0],
        [TileNode::tile("a"), TileNode::tile("b")],
    ))
}

fn small() -> TilingOptions {
    TilingOptions {
        min_size: Rc::new(|_| TileSize {
            width: 60.0,
            height: 60.0,
        }),
        ..TilingOptions::default()
    }
}

fn layout(host: &Entity<Host>, cx: &mut VisualTestContext) -> Option<TileNode> {
    host.read_with(cx, |host, cx| host.workspace.read(cx).layout().cloned())
}

fn events(host: &Entity<Host>, cx: &mut VisualTestContext) -> Vec<TilingEvent> {
    host.read_with(cx, |host, _| host.events.take())
}

fn bounds(selector: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not on screen"))
}

fn press(at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
}

fn drag_to(at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(at, LEFT, Modifiers::none());
}

fn release(at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
}

/// Presses the grip, passes the threshold, then rests on `to`.
fn drag_tile(grip: &'static str, to: Point<Pixels>, cx: &mut VisualTestContext) {
    let from = bounds(grip, cx).center();
    press(from, cx);
    drag_to(from + point(px(10.), px(0.)), cx);
    drag_to(to, cx);
}

fn first_share(node: Option<TileNode>) -> f64 {
    let node = node.expect("a layout");
    let sizes = &node.as_split().expect("a split").sizes;
    sizes[0] / sizes.iter().sum::<f64>()
}

#[gpui::test]
fn a_drag_docks_the_tile_and_keeps_its_body(cx: &mut TestAppContext) {
    let (host, cx) = open(pair(), small(), cx);
    let before = host.read_with(cx, |host, _| host.bodies.borrow()["a"].entity_id());
    let target = bounds("tile-b", cx);
    let below = point(target.center().x, target.bottom() - px(20.));
    drag_tile("grip-a", below, cx);
    assert!(cx.debug_bounds("dock-guides").is_some());
    release(below, cx);

    let expected = TileNode::column([1.0, 1.0], [TileNode::tile("b"), TileNode::tile("a")]);
    assert_eq!(layout(&host, cx), Some(expected));
    assert!(cx.debug_bounds("dock-guides").is_none());
    let after = host.read_with(cx, |host, _| host.bodies.borrow()["a"].entity_id());
    assert_eq!(before, after);
    assert_eq!(bounds("tile-a", cx).size.width, px(808.));
}

#[gpui::test]
fn escape_and_a_lost_release_cancel_without_an_edit(cx: &mut TestAppContext) {
    let (host, cx) = open(pair(), small(), cx);
    let target = bounds("tile-b", cx);
    let below = point(target.center().x, target.bottom() - px(20.));

    drag_tile("grip-a", below, cx);
    cx.simulate_keystrokes("escape");
    release(below, cx);
    assert_eq!(layout(&host, cx), pair());

    drag_tile("grip-a", below, cx);
    cx.simulate_mouse_move(below, None, Modifiers::none());
    release(below, cx);
    assert_eq!(layout(&host, cx), pair());

    drag_tile("grip-a", below, cx);
    cx.deactivate_window();
    release(below, cx);
    assert_eq!(layout(&host, cx), pair());

    let phases: Vec<_> = events(&host, cx)
        .into_iter()
        .filter(|event| matches!(event, TilingEvent::DragPhase(_)))
        .collect();
    let round = [
        TilingEvent::DragPhase(DragPhase::Start),
        TilingEvent::DragPhase(DragPhase::End),
    ];
    assert_eq!(phases, [round.clone(), round.clone(), round].concat());
}

#[gpui::test]
fn a_click_without_travel_never_drags(cx: &mut TestAppContext) {
    let (host, cx) = open(pair(), small(), cx);
    let grip = bounds("grip-a", cx).center();
    press(grip, cx);
    drag_to(grip + point(px(3.), px(3.)), cx);
    release(grip, cx);
    assert_eq!(events(&host, cx), []);
}

#[gpui::test]
fn a_center_drop_offers_swap_and_tab(cx: &mut TestAppContext) {
    let options = TilingOptions {
        tabs: true,
        ..small()
    };
    let (host, cx) = open(pair(), options, cx);
    let center = bounds("tile-b", cx).center();
    drag_tile("grip-a", center, cx);
    release(center, cx);
    assert!(cx.debug_bounds("popup-menu").is_some());
    assert_eq!(layout(&host, cx), pair());

    cx.simulate_keystrokes("escape");
    assert!(cx.debug_bounds("popup-menu").is_none());

    drag_tile("grip-a", center, cx);
    release(center, cx);
    cx.simulate_keystrokes("down enter");
    let group = TileSlot::group(1, ["b", "a"]).expect("a group");
    assert_eq!(layout(&host, cx), Some(TileNode::Slot(group)));
}

#[gpui::test]
fn a_lone_center_action_runs_at_once(cx: &mut TestAppContext) {
    let (host, cx) = open(pair(), small(), cx);
    let center = bounds("tile-b", cx).center();
    drag_tile("grip-a", center, cx);
    release(center, cx);
    let expected = TileNode::row([1.0, 1.0], [TileNode::tile("b"), TileNode::tile("a")]);
    assert_eq!(layout(&host, cx), Some(expected));
}

fn grouped() -> Option<TileNode> {
    let group = TileSlot::group(0, ["a", "b", "c"]).expect("a group");
    Some(TileNode::row(
        [1.0, 1.0],
        [TileNode::Slot(group), TileNode::tile("d")],
    ))
}

fn tabbed() -> TilingOptions {
    TilingOptions {
        tabs: true,
        ..small()
    }
}

#[gpui::test]
fn tabs_select_by_click_and_arrow_keys(cx: &mut TestAppContext) {
    let (_, cx) = open(grouped(), tabbed(), cx);
    let tab = bounds("tab-b", cx).center();
    cx.simulate_click(tab, Modifiers::none());
    assert!(cx.debug_bounds("body-b").is_some());
    assert!(cx.debug_bounds("body-a").is_none());

    // Selecting swaps the visible tile, and focus follows to the new tile's strip.
    cx.simulate_keystrokes("right");
    assert!(cx.debug_bounds("body-c").is_some());
    cx.simulate_keystrokes("right");
    assert!(cx.debug_bounds("body-a").is_some());
    cx.simulate_keystrokes("end");
    assert!(cx.debug_bounds("body-c").is_some());
}

#[gpui::test]
fn a_tab_reorders_along_its_strip_and_docks_off_it(cx: &mut TestAppContext) {
    let (host, cx) = open(grouped(), tabbed(), cx);
    let (first, last) = (bounds("tab-a", cx).center(), bounds("tab-c", cx));
    press(first, cx);
    drag_to(first + point(px(10.), px(0.)), cx);
    drag_to(point(last.right() - px(1.), first.y), cx);
    release(point(last.right() - px(1.), first.y), cx);
    let slot = |cx: &mut VisualTestContext, id: &str| {
        let root = layout(&host, cx).expect("a layout");
        root.find_slot(id).expect("a slot").slot.tabs().to_vec()
    };
    assert_eq!(slot(cx, "a"), ["b", "c", "a"]);

    let target = bounds("tile-d", cx);
    let below = point(target.center().x, target.bottom() - px(20.));
    let tab = bounds("tab-b", cx).center();
    press(tab, cx);
    drag_to(tab + point(px(0.), px(60.)), cx);
    drag_to(below, cx);
    release(below, cx);
    assert_eq!(slot(cx, "b"), ["b"]);
    assert_eq!(slot(cx, "a"), ["c", "a"]);
}

#[gpui::test]
fn a_drop_on_a_header_joins_as_a_tab(cx: &mut TestAppContext) {
    let (host, cx) = open(pair(), tabbed(), cx);
    let header = bounds("grip-b", cx).center();
    drag_tile("grip-a", header, cx);
    assert!(cx.debug_bounds("tab-drop").is_some());
    release(header, cx);
    let group = TileSlot::group(1, ["b", "a"]).expect("a group");
    assert_eq!(layout(&host, cx), Some(TileNode::Slot(group)));
}

#[gpui::test]
fn a_divider_snaps_follows_ctrl_and_reverts_on_escape(cx: &mut TestAppContext) {
    let options = TilingOptions {
        readout: true,
        ..small()
    };
    let (host, cx) = open(pair(), options, cx);
    let divider = bounds("divider-[]-0", cx).center();

    press(divider, cx);
    drag_to(divider + point(px(81.), px(0.)), cx);
    assert!(cx.debug_bounds("resize-readout").is_some());
    assert_eq!(bounds("tile-a", cx).size.width, px(480.));
    cx.simulate_modifiers_change(Modifiers::control());
    assert_eq!(bounds("tile-a", cx).size.width, px(481.));
    cx.simulate_modifiers_change(Modifiers::none());
    assert_eq!(layout(&host, cx), pair());
    cx.simulate_keystrokes("escape");
    assert_eq!(bounds("tile-a", cx).size.width, px(400.));

    press(divider, cx);
    drag_to(divider + point(px(81.), px(0.)), cx);
    release(divider + point(px(81.), px(0.)), cx);
    assert!((first_share(layout(&host, cx)) - 0.6).abs() < 1e-9);
    assert!(cx.debug_bounds("resize-readout").is_none());
}

#[gpui::test]
fn a_divider_steps_by_key_and_equalizes_on_double_click(cx: &mut TestAppContext) {
    let (host, cx) = open(pair(), small(), cx);
    let divider = bounds("divider-[]-0", cx).center();
    cx.simulate_click(divider, Modifiers::none());
    assert_eq!(layout(&host, cx), pair());
    cx.simulate_keystrokes("right right left right");
    assert!((first_share(layout(&host, cx)) - 0.52).abs() < 1e-9);

    let divider = bounds("divider-[]-0", cx).center();
    for click_count in [1, 2] {
        cx.simulate_event(MouseDownEvent {
            position: divider,
            button: MouseButton::Left,
            modifiers: Modifiers::none(),
            click_count,
            first_mouse: false,
        });
        cx.simulate_event(MouseUpEvent {
            position: divider,
            button: MouseButton::Left,
            modifiers: Modifiers::none(),
            click_count,
        });
    }
    assert!((first_share(layout(&host, cx)) - 0.5).abs() < 1e-9);
}

#[gpui::test]
fn a_pushed_divider_grows_the_workspace(cx: &mut TestAppContext) {
    let stack = TileNode::column([1.0, 1.0], [TileNode::tile("a"), TileNode::tile("b")]);
    let options = TilingOptions {
        vertical_resize: VerticalResize::Push,
        ..small()
    };
    let (host, cx) = open(Some(stack), options, cx);
    let divider = bounds("divider-[]-0", cx).center();
    press(divider, cx);
    drag_to(divider + point(px(0.), px(50.)), cx);
    release(divider + point(px(0.), px(50.)), cx);
    assert_eq!(bounds("tile-a", cx).size.height, px(350.));
    assert_eq!(bounds("tile-b", cx).size.height, px(300.));
    let height = host.read_with(cx, |host, cx| host.workspace.read(cx).height_px());
    assert_eq!(height, Some(658.0));
}

#[gpui::test]
fn placing_by_pointer_and_by_keyboard(cx: &mut TestAppContext) {
    let options = TilingOptions {
        keyboard_placement: true,
        ..tabbed()
    };
    let (host, cx) = open(pair(), options, cx);
    let start = |id: &'static str, cx: &mut VisualTestContext| {
        host.update_in(cx, |host, window, cx| {
            host.workspace.update(cx, |workspace, cx| {
                workspace.start_placing(id, "a new tile", window, cx);
            });
        });
        cx.run_until_parked();
    };
    start("c", cx);
    let target = bounds("tile-b", cx);
    let right = point(target.right() - px(20.), target.center().y);
    cx.simulate_mouse_move(right, None, Modifiers::none());
    assert!(cx.debug_bounds("placement-preview-true").is_some());
    cx.simulate_click(right, Modifiers::none());
    let ids = |cx: &mut VisualTestContext| layout(&host, cx).expect("a layout").tile_ids();
    assert_eq!(ids(cx), ["a", "b", "c"]);

    start("d", cx);
    cx.simulate_keystrokes("escape");
    assert_eq!(ids(cx), ["a", "b", "c"]);
    let last = events(&host, cx);
    assert!(last.contains(&TilingEvent::PlacingCancelled { id: "d".into() }));
    assert_eq!(
        last.last(),
        Some(&TilingEvent::PlacingCancelled { id: "d".into() })
    );

    start("e", cx);
    cx.update(|window, cx| window.focus_next(cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("up enter");
    let root = layout(&host, cx).expect("a layout");
    let placed = root.find_slot("e").expect("placed");
    assert_eq!(placed.parent.expect("a parent").dir, SplitDir::Column);
}

#[gpui::test]
fn an_empty_workspace_places_at_once(cx: &mut TestAppContext) {
    let (host, cx) = open(None, small(), cx);
    host.update_in(cx, |host, window, cx| {
        host.workspace.update(cx, |workspace, cx| {
            workspace.start_placing("a", "a tile", window, cx);
        });
    });
    cx.run_until_parked();
    assert_eq!(bounds("tile-a", cx).size, size(px(808.), px(608.)));
    assert_eq!(layout(&host, cx), Some(TileNode::tile("a")));
}

#[gpui::test]
fn a_lone_tile_leaves_the_window(cx: &mut TestAppContext) {
    let options = TilingOptions {
        drop_outside: true,
        ..small()
    };
    let (host, cx) = open(Some(TileNode::tile("a")), options, cx);
    let outside = point(px(-40.), px(100.));
    drag_tile("grip-a", outside, cx);
    release(outside, cx);
    let seen: Vec<_> = events(&host, cx)
        .into_iter()
        .filter(|event| !matches!(event, TilingEvent::DragMoved { .. }))
        .collect();
    assert_eq!(
        seen,
        [
            TilingEvent::DragPhase(DragPhase::Start),
            TilingEvent::OverlayChanged(true),
            TilingEvent::DragPhase(DragPhase::Outside),
            TilingEvent::DragPhase(DragPhase::End),
            TilingEvent::OverlayChanged(false),
            TilingEvent::DroppedOutside {
                id: "a".into(),
                position: outside
            },
        ]
    );
}

#[gpui::test]
fn the_host_may_take_a_release(cx: &mut TestAppContext) {
    let offered = Rc::new(RefCell::new(None));
    let seen = offered.clone();
    let options = TilingOptions {
        on_release: Some(Rc::new(move |release, _, _| {
            *seen.borrow_mut() = Some(release.clone());
            true
        })),
        ..small()
    };
    let (host, cx) = open(pair(), options, cx);
    let target = bounds("tile-b", cx);
    let below = point(target.center().x, target.bottom() - px(20.));
    drag_tile("grip-a", below, cx);
    release(below, cx);
    assert_eq!(layout(&host, cx), pair());
    let drop = offered.take().and_then(|release| release.drop);
    let zone = cujuju_workspace::tiling::DropZone::Side(DockSide::Bottom);
    assert_eq!(
        drop,
        Some(TileDrop {
            target_id: "b".into(),
            zone,
            tab: false
        })
    );
}

#[gpui::test]
fn folding_leaves_a_strip_and_reopens(cx: &mut TestAppContext) {
    let options = TilingOptions {
        collapse: Some(CollapseStrips {
            bar_px: 30.0,
            strip_px: 40.0,
        }),
        ..small()
    };
    let (host, cx) = open(pair(), options, cx);
    let fold = |edge, cx: &mut VisualTestContext| {
        host.update(cx, |host, cx| {
            host.workspace
                .update(cx, |workspace, cx| workspace.set_collapsed("a", edge, cx));
        });
        cx.run_until_parked();
    };
    fold(Some(DockSide::Left), cx);
    assert_eq!(bounds("tile-a", cx).size.width, px(40.));
    fold(None, cx);
    assert_eq!(bounds("tile-a", cx).size.width, px(400.));
    let rect = LayoutRect {
        x: 0.0,
        y: 0.0,
        width: 400.0,
        height: 608.0,
    };
    let shown = host.read_with(cx, |host, cx| host.workspace.read(cx).tile_bounds("a"));
    assert_eq!(
        shown.map(|b| f64::from(f32::from(b.size.width))),
        Some(rect.width)
    );
}
