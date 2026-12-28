use cujuju_ui::tiling::*;
use cujuju_workspace::tiling::{
    AlignLayout, DockSide, LayoutRect, SplitDir, TileNode, TileSize, TileSlot,
};
use gpui::{
    AnyElement, App, Bounds, Context, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent,
    Pixels, Point, Render, ScrollHandle, SharedString, Subscription, TestAppContext, TouchEvent,
    TouchId, TouchPhase, VisualTestContext, Window, div, point, prelude::*, px, size,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

const HEADER: Pixels = px(30.);
/// One display frame at 60 Hz.
const FRAME: Duration = Duration::from_millis(16);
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
    scroll: Option<ScrollHandle>,
    _events: Subscription,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let page = div().id("page").size_full();
        match &self.scroll {
            Some(scroll) => page.overflow_y_scroll().track_scroll(scroll),
            None => page,
        }
        .child(self.workspace.clone())
    }
}

fn tile(
    bodies: &Rc<RefCell<HashMap<String, Entity<Body>>>>,
    tile: &TileContext,
    strip: &TabStripOptions,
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
                .child(tile.tab_strip(strip.clone())),
        )
        .child(body)
        .into_any_element()
}

fn open(
    layout: Option<TileNode>,
    options: TilingOptions,
    cx: &mut TestAppContext,
) -> (Entity<Host>, VisualTestContext) {
    open_with(layout, options, TabStripOptions::default(), cx)
}

fn open_with(
    layout: Option<TileNode>,
    options: TilingOptions,
    strip: TabStripOptions,
    cx: &mut TestAppContext,
) -> (Entity<Host>, VisualTestContext) {
    let scroll = options.scroller.clone();
    let (host, mut visual) = cx.add_window_view(|window, cx| {
        let bodies = Rc::new(RefCell::new(HashMap::new()));
        let render = bodies.clone();
        let workspace = cx.new(|cx| {
            TilingWorkspace::new(
                layout,
                options,
                move |context, _, cx| tile(&render, context, &strip, cx),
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
            scroll,
            _events,
        }
    });
    let cx = &mut visual;
    cx.simulate_resize(size(px(808.), px(608.)));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked_with_frame();
    (host, visual)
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
    cx.run_until_parked_with_frame();
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let at = bounds(selector, cx).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked_with_frame();
}

fn drag_to(at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(at, LEFT, Modifiers::none());
    cx.run_until_parked_with_frame();
}

fn release(at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked_with_frame();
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
    let (host, ref mut cx) = open(pair(), small(), cx);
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
    let (host, ref mut cx) = open(pair(), small(), cx);
    let target = bounds("tile-b", cx);
    let below = point(target.center().x, target.bottom() - px(20.));

    drag_tile("grip-a", below, cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked_with_frame();
    release(below, cx);
    assert_eq!(layout(&host, cx), pair());

    drag_tile("grip-a", below, cx);
    cx.simulate_mouse_move(below, None, Modifiers::none());
    cx.run_until_parked_with_frame();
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
    let (host, ref mut cx) = open(pair(), small(), cx);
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
    let (host, ref mut cx) = open(pair(), options, cx);
    let center = bounds("tile-b", cx).center();
    drag_tile("grip-a", center, cx);
    release(center, cx);
    assert!(cx.debug_bounds("popup-menu").is_some());
    assert_eq!(layout(&host, cx), pair());

    cx.simulate_keystrokes("escape");
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("popup-menu").is_none());

    drag_tile("grip-a", center, cx);
    release(center, cx);
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked_with_frame();
    let group = TileSlot::group(1, ["b", "a"]).expect("a group");
    assert_eq!(layout(&host, cx), Some(TileNode::Slot(group)));
}

#[gpui::test]
fn a_lone_center_action_runs_at_once(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(pair(), small(), cx);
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
    let (_, ref mut cx) = open(grouped(), tabbed(), cx);
    let tab = bounds("tab-b", cx).center();
    cx.simulate_click(tab, Modifiers::none());
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("body-b").is_some());
    assert!(cx.debug_bounds("body-a").is_none());

    // Selecting swaps the visible tile, and focus follows to the new tile's strip.
    cx.simulate_keystrokes("right");
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("body-c").is_some());
    cx.simulate_keystrokes("right");
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("body-a").is_some());
    cx.simulate_keystrokes("end");
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("body-c").is_some());
}

#[gpui::test]
fn a_tab_reorders_along_its_strip_and_docks_off_it(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(grouped(), tabbed(), cx);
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
    let (host, ref mut cx) = open(pair(), tabbed(), cx);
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
    let (host, ref mut cx) = open(pair(), options, cx);
    let divider = bounds("divider-[]-0", cx).center();

    press(divider, cx);
    drag_to(divider + point(px(81.), px(0.)), cx);
    assert!(cx.debug_bounds("resize-readout").is_some());
    assert_eq!(bounds("tile-a", cx).size.width, px(480.));
    cx.simulate_modifiers_change(Modifiers::control());
    cx.run_until_parked_with_frame();
    assert_eq!(bounds("tile-a", cx).size.width, px(481.));
    cx.simulate_modifiers_change(Modifiers::none());
    cx.run_until_parked_with_frame();
    assert_eq!(layout(&host, cx), pair());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked_with_frame();
    assert_eq!(bounds("tile-a", cx).size.width, px(400.));

    press(divider, cx);
    drag_to(divider + point(px(81.), px(0.)), cx);
    release(divider + point(px(81.), px(0.)), cx);
    assert!((first_share(layout(&host, cx)) - 0.6).abs() < 1e-9);
    assert!(cx.debug_bounds("resize-readout").is_none());
}

#[gpui::test]
fn a_divider_steps_by_key_and_equalizes_on_double_click(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(pair(), small(), cx);
    let divider = bounds("divider-[]-0", cx).center();
    cx.simulate_click(divider, Modifiers::none());
    cx.run_until_parked_with_frame();
    assert_eq!(layout(&host, cx), pair());
    cx.simulate_keystrokes("right right left right");
    cx.run_until_parked_with_frame();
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
    let (host, ref mut cx) = open(Some(stack), options, cx);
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
    let (host, ref mut cx) = open(pair(), options, cx);
    let start = |id: &'static str, cx: &mut VisualTestContext| {
        host.update_in(cx, |host, window, cx| {
            host.workspace.update(cx, |workspace, cx| {
                workspace.start_placing(id, "a new tile", window, cx);
            });
        });
        cx.run_until_parked_with_frame();
    };
    start("c", cx);
    let target = bounds("tile-b", cx);
    let right = point(target.right() - px(20.), target.center().y);
    cx.simulate_mouse_move(right, None, Modifiers::none());
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("placement-preview-true").is_some());
    cx.simulate_click(right, Modifiers::none());
    cx.run_until_parked_with_frame();
    let ids = |cx: &mut VisualTestContext| layout(&host, cx).expect("a layout").tile_ids();
    assert_eq!(ids(cx), ["a", "b", "c"]);

    start("d", cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked_with_frame();
    assert_eq!(ids(cx), ["a", "b", "c"]);
    let last = events(&host, cx);
    assert!(last.contains(&TilingEvent::PlacingCancelled { id: "d".into() }));
    assert_eq!(
        last.last(),
        Some(&TilingEvent::PlacingCancelled { id: "d".into() })
    );

    start("e", cx);
    cx.update(|window, cx| window.focus_next(cx));
    cx.run_until_parked_with_frame();
    cx.simulate_keystrokes("up enter");
    cx.run_until_parked_with_frame();
    let root = layout(&host, cx).expect("a layout");
    let placed = root.find_slot("e").expect("placed");
    assert_eq!(placed.parent.expect("a parent").dir, SplitDir::Column);
}

#[gpui::test]
fn an_empty_workspace_places_at_once(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(None, small(), cx);
    host.update_in(cx, |host, window, cx| {
        host.workspace.update(cx, |workspace, cx| {
            workspace.start_placing("a", "a tile", window, cx);
        });
    });
    cx.run_until_parked_with_frame();
    assert_eq!(bounds("tile-a", cx).size, size(px(808.), px(608.)));
    assert_eq!(layout(&host, cx), Some(TileNode::tile("a")));
}

#[gpui::test]
fn a_lone_tile_leaves_the_window(cx: &mut TestAppContext) {
    let options = TilingOptions {
        drop_outside: true,
        ..small()
    };
    let (host, ref mut cx) = open(Some(TileNode::tile("a")), options, cx);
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
    let (host, ref mut cx) = open(pair(), options, cx);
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
    let (host, ref mut cx) = open(pair(), options, cx);
    let fold = |edge, cx: &mut VisualTestContext| {
        host.update(cx, |host, cx| {
            host.workspace
                .update(cx, |workspace, cx| workspace.set_collapsed("a", edge, cx));
        });
        cx.run_until_parked_with_frame();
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

/// Runs `count` display frames, `FRAME` apart.
fn frames(count: usize, cx: &mut VisualTestContext) {
    for _ in 0..count {
        cx.advance_clock(FRAME);
        cx.update(|window, cx| window.run_next_frame_callbacks(cx));
        cx.run_until_parked_with_frame();
    }
}

#[gpui::test]
fn a_push_drag_at_the_edge_scrolls_and_a_shrink_settles(cx: &mut TestAppContext) {
    let scroll = ScrollHandle::new();
    let stack = TileNode::column([1.0, 1.0], [TileNode::tile("a"), TileNode::tile("b")]);
    let options = TilingOptions {
        vertical_resize: VerticalResize::Push,
        scroller: Some(scroll.clone()),
        ..small()
    };
    let (_, ref mut cx) = open(Some(stack), options, cx);
    let divider = bounds("divider-[]-0", cx).center();
    let low = point(divider.x, px(600.));
    press(divider, cx);
    drag_to(low, cx);
    let pushed = bounds("tile-a", cx).size.height;
    frames(20, cx);
    let scrolled = scroll.offset().y;
    assert!(scrolled < px(0.), "the page scrolled down");
    assert!(
        bounds("tile-a", cx).size.height > pushed,
        "the edge kept following the pointer"
    );
    release(low, cx);

    // Pulling the edge back up leaves space in view, which glides away after the release.
    let divider = bounds("divider-[]-0", cx).center();
    let high = point(divider.x, px(100.));
    press(divider, cx);
    drag_to(high, cx);
    release(high, cx);
    frames(60, cx);
    let end = bounds("tile-b", cx).bottom();
    assert!(scroll.offset().y == px(0.) || (end - px(608.)).abs() <= px(9.));
    let still = scroll.offset();
    frames(3, cx);
    assert_eq!(scroll.offset(), still);
}

#[gpui::test]
fn a_divider_lines_up_with_another_layout(cx: &mut TestAppContext) {
    let sibling = TileNode::row([8.0, 7.0], [TileNode::tile("x"), TileNode::tile("y")]);
    let options = TilingOptions {
        align_with: vec![AlignLayout {
            name: "Sibling".into(),
            layout: Some(sibling),
        }],
        ..small()
    };
    let (host, ref mut cx) = open(pair(), options, cx);
    let divider = bounds("divider-[]-0", cx).center();
    let near = divider + point(px(24.), px(0.));
    press(divider, cx);
    drag_to(near, cx);
    release(near, cx);
    assert!((first_share(layout(&host, cx)) - 8.0 / 15.0).abs() < 1e-3);
}

struct Compare(Rc<RefCell<Vec<CenterDrop>>>);

impl CenterDropHandler for Compare {
    fn disabled_reason(&self, drop: &CenterDrop, _: &App) -> Option<SharedString> {
        (drop.target_id == "a").then(|| "Pick another tile".into())
    }
    fn run(&self, drop: &CenterDrop, _: &mut Window, _: &mut App) {
        self.0.borrow_mut().push(drop.clone());
    }
}

#[gpui::test]
fn a_host_center_action_runs_or_explains_why_not(cx: &mut TestAppContext) {
    let ran = Rc::new(RefCell::new(Vec::new()));
    let compare = CenterActionKind::Custom(Rc::new(Compare(ran.clone())));
    let options = TilingOptions {
        center_actions: Some(vec![
            CenterAction::swap(),
            CenterAction::new("Compare", compare),
        ]),
        ..small()
    };
    let (host, ref mut cx) = open(pair(), options, cx);
    let onto_b = bounds("tile-b", cx).center();
    drag_tile("grip-a", onto_b, cx);
    release(onto_b, cx);
    click("menu-item-Compare", cx);
    let drop = CenterDrop {
        moved_id: "a".into(),
        target_id: "b".into(),
    };
    assert_eq!(ran.take(), [drop]);
    assert_eq!(layout(&host, cx), pair());

    let onto_a = bounds("tile-a", cx).center();
    drag_tile("grip-b", onto_a, cx);
    release(onto_a, cx);
    click("menu-item-Compare", cx);
    assert_eq!(ran.take(), []);
}

#[gpui::test]
fn names_fold_to_icons_and_more_lists_every_tab(cx: &mut TestAppContext) {
    let ids = [
        "alpha-report",
        "beta-report",
        "gamma-report",
        "delta-report",
    ];
    let group = TileSlot::group(0, ids).expect("a group");
    let icon: TabIcon = Rc::new(|_, _, _| div().size(px(12.)).into_any_element());
    let strip = TabStripOptions {
        icon: Some(icon),
        ..TabStripOptions::default()
    };
    let (host, ref mut cx) = open_with(Some(TileNode::Slot(group)), tabbed(), strip, cx);
    let full = bounds("tab-beta-report", cx).size.width;
    assert!(cx.debug_bounds("more-tabs").is_none());

    cx.simulate_resize(size(px(180.), px(400.)));
    cx.run_until_parked_with_frame();
    assert!(bounds("tab-beta-report", cx).size.width < full);
    events(&host, cx);
    click("more-tabs", cx);
    assert_eq!(events(&host, cx), [TilingEvent::OverlayChanged(true)]);
    let choice = bounds("menu-item-gamma-report", cx).center();
    cx.simulate_click(choice, Modifiers::none());
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("body-gamma-report").is_some());
    assert!(events(&host, cx).contains(&TilingEvent::OverlayChanged(false)));

    cx.simulate_resize(size(px(808.), px(400.)));
    cx.run_until_parked_with_frame();
    assert_eq!(bounds("tab-beta-report", cx).size.width, full);
}

#[gpui::test]
fn expanding_one_tile_rolls_up_the_rest(cx: &mut TestAppContext) {
    let strips = CollapseStrips::default();
    let options = TilingOptions {
        collapse: Some(strips),
        ..small()
    };
    let (host, ref mut cx) = open(pair(), options, cx);
    host.update(cx, |host, cx| {
        host.workspace
            .update(cx, |workspace, cx| workspace.expand_alone("a", cx));
    });
    cx.run_until_parked_with_frame();
    assert_eq!(bounds("tile-b", cx).size.width, px(strips.strip_px as f32));
    host.update(cx, |host, cx| {
        host.workspace
            .update(cx, |workspace, cx| workspace.collapse_alone("a", cx));
    });
    cx.run_until_parked_with_frame();
    assert_eq!(bounds("tile-a", cx).size.width, px(strips.strip_px as f32));
    assert!(bounds("tile-b", cx).size.width > px(strips.strip_px as f32));
}

#[gpui::test]
fn a_press_after_a_lost_release_drops_nothing(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(pair(), small(), cx);
    let target = bounds("tile-b", cx);
    let below = point(target.center().x, target.bottom() - px(20.));
    drag_tile("grip-a", below, cx);
    press(below, cx);
    release(below, cx);
    assert_eq!(layout(&host, cx), pair());
}

#[gpui::test]
fn a_cancelled_tab_drag_does_not_select(cx: &mut TestAppContext) {
    let (_, ref mut cx) = open(grouped(), tabbed(), cx);
    let tab = bounds("tab-b", cx).center();
    press(tab, cx);
    drag_to(tab + point(px(20.), px(0.)), cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked_with_frame();
    drag_to(tab, cx);
    release(tab, cx);
    assert!(cx.debug_bounds("body-a").is_some());
}

#[gpui::test]
fn a_fixed_box_below_the_minimum_takes_no_new_tile(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(pair(), small(), cx);
    cx.simulate_resize(size(px(808.), px(50.)));
    host.update_in(cx, |host, window, cx| {
        host.workspace.update(cx, |workspace, cx| {
            workspace.start_placing("c", "a new tile", window, cx);
        });
    });
    cx.run_until_parked_with_frame();
    let target = bounds("tile-b", cx);
    let right = point(target.right() - px(20.), target.center().y);
    cx.simulate_mouse_move(right, None, Modifiers::none());
    cx.run_until_parked_with_frame();
    assert!(cx.debug_bounds("placement-preview-false").is_some());
    cx.simulate_click(right, Modifiers::none());
    cx.run_until_parked_with_frame();
    assert_eq!(layout(&host, cx), pair());
}

#[gpui::test]
fn a_held_divider_reports_its_readout(cx: &mut TestAppContext) {
    let options = TilingOptions {
        readout: true,
        ..small()
    };
    let (host, ref mut cx) = open(pair(), options, cx);
    let divider = bounds("divider-[]-0", cx).center();
    press(divider, cx);
    assert!(cx.debug_bounds("resize-readout").is_some());
    assert_eq!(events(&host, cx), [TilingEvent::OverlayChanged(true)]);
    release(divider, cx);
    assert_eq!(events(&host, cx), [TilingEvent::OverlayChanged(false)]);
}

#[gpui::test]
fn t_places_a_new_tile_as_a_tab(cx: &mut TestAppContext) {
    let options = TilingOptions {
        keyboard_placement: true,
        ..tabbed()
    };
    let (host, ref mut cx) = open(pair(), options, cx);
    host.update_in(cx, |host, window, cx| {
        host.workspace.update(cx, |workspace, cx| {
            workspace.start_placing("c", "a new tile", window, cx);
        });
    });
    cx.run_until_parked_with_frame();
    cx.update(|window, cx| window.focus_next(cx));
    cx.run_until_parked_with_frame();
    cx.simulate_keystrokes("t enter");
    cx.run_until_parked_with_frame();
    let root = layout(&host, cx).expect("a layout");
    let slot = root.find_slot("c").expect("placed").slot;
    assert!(slot.contains("a") || slot.contains("b"));
}

/// Shrinks a pushed page that is scrolled down, then runs one frame after the release.
fn scroll_after_one_frame(reduced: bool, cx: &mut TestAppContext) -> (Pixels, Pixels) {
    let scroll = ScrollHandle::new();
    let stack = TileNode::column([1.0, 1.0], [TileNode::tile("a"), TileNode::tile("b")]);
    let options = TilingOptions {
        vertical_resize: VerticalResize::Push,
        scroller: Some(scroll.clone()),
        ..small()
    };
    let (_, ref mut cx) = open(Some(stack), options, cx);
    cx.update(|_, cx| cx.set_reduce_motion(reduced));
    let divider = bounds("divider-[]-0", cx).center();
    let low = point(divider.x, px(600.));
    press(divider, cx);
    drag_to(low, cx);
    frames(20, cx);
    release(low, cx);
    let divider = bounds("divider-[]-0", cx).center();
    let high = point(divider.x, px(100.));
    press(divider, cx);
    drag_to(high, cx);
    release(high, cx);
    frames(1, cx);
    let first = scroll.offset().y;
    frames(60, cx);
    (first, scroll.offset().y)
}

#[gpui::test]
fn reduced_motion_settles_the_page_in_one_frame(cx: &mut TestAppContext) {
    let (first, last) = scroll_after_one_frame(true, cx);
    assert_eq!(first, last);
}

#[gpui::test]
fn a_shrunk_page_glides_into_place(cx: &mut TestAppContext) {
    let (first, last) = scroll_after_one_frame(false, cx);
    assert!(first < last, "{first:?} {last:?}");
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
fn touch_dispatch_on_tiles_and_dividers_leaves_mouse_drags_intact(cx: &mut TestAppContext) {
    let (host, ref mut cx) = open(pair(), small(), cx);

    // Tile grip: start, move, second contact, release and cancel do not dock without a desktop touch drag path.
    let grip = bounds("grip-a", cx).center();
    let target = bounds("tile-b", cx);
    let below = point(target.center().x, target.bottom() - px(20.));
    send_touch(1, TouchPhase::Started, grip, cx);
    send_touch(2, TouchPhase::Started, below, cx);
    send_touch(1, TouchPhase::Moved, below, cx);
    send_touch(2, TouchPhase::Ended, below, cx);
    send_touch(1, TouchPhase::Ended, below, cx);
    send_touch(3, TouchPhase::Started, grip, cx);
    send_touch(3, TouchPhase::Moved, below, cx);
    send_touch(3, TouchPhase::Cancelled, below, cx);
    assert_eq!(layout(&host, cx), pair());
    assert_eq!(events(&host, cx), []);

    // Divider: touch start, move, second contact, release and cancel do not resize.
    let divider = bounds("divider-[]-0", cx).center();
    let shifted = divider + point(px(120.), px(0.));
    let initial_share = first_share(layout(&host, cx));
    send_touch(4, TouchPhase::Started, divider, cx);
    send_touch(5, TouchPhase::Started, shifted, cx);
    send_touch(4, TouchPhase::Moved, shifted, cx);
    send_touch(5, TouchPhase::Ended, shifted, cx);
    send_touch(4, TouchPhase::Ended, shifted, cx);
    send_touch(6, TouchPhase::Started, divider, cx);
    send_touch(6, TouchPhase::Moved, shifted, cx);
    send_touch(6, TouchPhase::Cancelled, shifted, cx);
    assert_eq!(first_share(layout(&host, cx)), initial_share);
    assert_eq!(events(&host, cx), []);

    // Mouse divider drag (cancel then commit) and tile dock drag still work.
    press(divider, cx);
    drag_to(shifted, cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked_with_frame();
    release(shifted, cx);
    assert_eq!(first_share(layout(&host, cx)), initial_share);

    press(divider, cx);
    drag_to(shifted, cx);
    release(shifted, cx);
    assert!(first_share(layout(&host, cx)) > initial_share);

    let target = bounds("tile-b", cx);
    let below = point(target.center().x, target.bottom() - px(20.));
    drag_tile("grip-a", below, cx);
    release(below, cx);
    let expected = TileNode::column([1.0, 1.0], [TileNode::tile("b"), TileNode::tile("a")]);
    assert_eq!(layout(&host, cx), Some(expected));
}
