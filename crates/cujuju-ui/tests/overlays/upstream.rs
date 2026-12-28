//! Cases from the SolidJS packages that no other overlay test covers.

use crate::touch::touch;
use crate::*;
use cujuju_ui::{
    context_menu::{ContextMenu, ContextMenuOptions, MenuItem, MenuSlider, Submenu},
    popover::{AnchoredPopover, Placement, PopoverState, anchored_popover, popover_anchor},
    tooltip::{KvTooltip, kv_tooltip},
};
use gpui::TouchPhase;

const PANEL: &str = "kv-tooltip-panel";

fn menu(cx: &mut TestAppContext) -> (Entity<ContextMenu>, VisualTestContext) {
    let (menu, _, visual) = host(
        cx,
        |window, cx| cx.new(|cx| ContextMenu::new(window, cx)),
        |menu, _, _| div().size_full().child(menu.clone()),
    );

    (menu, visual)
}

fn open(menu: &Entity<ContextMenu>, options: ContextMenuOptions, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        menu.update(cx, |menu, cx| {
            menu.open(at(100., 100.), options, window, cx)
        })
    });
    cx.run_until_parked_with_frame();
}

fn nested() -> ContextMenuOptions {
    let inner = |label| MenuItem::new(label, |_, _| {}).into();
    ContextMenuOptions::new([
        Submenu::new("First", [inner("A"), inner("B")]).into(),
        Submenu::new("Second", [inner("C"), inner("D")]).into(),
    ])
}

#[gpui::test]
fn moving_a_menu_closes_its_submenus(cx: &mut TestAppContext) {
    let (menu, ref mut cx) = menu(cx);
    open(&menu, nested(), cx);
    cx.hover("menu-First");
    cx.wait(500);
    assert!(cx.shows("menu-A"));
    cx.update(|window, cx| menu.update(cx, |menu, cx| menu.move_to(at(300., 300.), window, cx)));
    cx.run_until_parked_with_frame();
    assert!(cx.shows("menu-First") && !cx.shows("menu-A"));
}

#[gpui::test]
fn a_fractional_slider_step_stays_exact(cx: &mut TestAppContext) {
    let (menu, ref mut cx) = menu(cx);
    let value = Rc::new(RefCell::new(0.));
    let (read, write) = (value.clone(), value.clone());
    let slider = MenuSlider::new(
        "Size",
        0. ..=1.,
        move |_| *read.borrow(),
        move |next, _, _| *write.borrow_mut() = next,
    )
    .step(0.1);
    open(&menu, ContextMenuOptions::new([slider.into()]), cx);
    cx.hover("menu-Size");
    for step in 1..=10 {
        cx.simulate_keystrokes("right");
        let expected = step as f32 / 10.;
        assert_eq!(*value.borrow(), expected, "at step {step}");
    }
}

#[gpui::test]
fn a_touch_opens_each_submenu_at_once(cx: &mut TestAppContext) {
    let (menu, ref mut cx) = menu(cx);
    open(&menu, nested(), cx);
    for (row, child, other) in [
        ("menu-First", "menu-A", "menu-C"),
        ("menu-Second", "menu-C", "menu-A"),
    ] {
        let position = cx.bounds(row).center();
        touch(TouchPhase::Started, position, cx);
        touch(TouchPhase::Ended, position, cx);
        assert!(cx.shows(child) && !cx.shows(other), "{row}");
    }
}

fn popover(
    cx: &mut TestAppContext,
    configure: impl Fn(AnchoredPopover) -> AnchoredPopover + 'static,
) -> (f32, f32, f32, f32) {
    let (state, _, ref mut cx) = host(
        cx,
        |window, cx| cx.new(|cx| PopoverState::new(window, cx)),
        move |state, _, _| {
            let trigger = popover_anchor(state, div().w(px(100.)).h(px(30.)));
            let panel = div()
                .debug_selector(|| "panel".into())
                .w(px(180.))
                .h(px(120.));
            div()
                .child(place(690., 200., 100., 30.).child(trigger))
                .child(configure(anchored_popover(state, panel)))
        },
    );
    cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
    cx.run_until_parked_with_frame();
    corners(cx.bounds("panel"))
}

#[gpui::test]
fn placement_options_apply(cx: &mut TestAppContext) {
    let centered = popover(&mut cx.new_app(), |it| it.centered());
    let margin = popover(&mut cx.new_app(), |it| it.viewport_margin(px(20.)));
    let beside = Bounds::new(at(200., 50.), size(px(150.), px(300.)));
    let side = popover(&mut cx.new_app(), move |it| {
        it.placement(Placement::RightStart).side_anchor(beside)
    });
    assert_eq!(centered.0, 310.);
    assert_eq!(margin.2, 780.);
    assert_eq!((side.0, side.1), (354., 200.));
}

fn quote(
    cx: &mut TestAppContext,
    configure: impl Fn(KvTooltip) -> KvTooltip + 'static,
) -> ((FocusHandle, FocusHandle), VisualTestContext) {
    let (handles, _, visual) = host(
        cx,
        |_, cx| (cx.focus_handle(), cx.focus_handle()),
        move |(trigger, inside), _, _| {
            let target = div().w(px(100.)).h(px(30.)).track_focus(trigger);
            let inside = inside.clone();
            let tip = kv_tooltip("quote", [("Bid", "101.2")], target)
                .extra(move |_, _| div().size(px(20.)).track_focus(&inside).into_any_element());
            place(100., 100., 100., 30.).child(configure(tip))
        },
    );

    (handles, visual)
}

#[gpui::test]
fn the_hide_delay_is_the_hosts(cx: &mut TestAppContext) {
    let (_, ref mut cx) = quote(cx, |tip| {
        tip.interactive().hide_delay(Duration::from_millis(400))
    });
    cx.move_to(120., 110.);
    cx.move_to(600., 500.);
    cx.wait(399);
    assert!(cx.shows(PANEL));
    cx.wait(1);
    assert!(!cx.shows(PANEL));
}

#[gpui::test]
fn focus_under_the_pointer_keeps_the_pointers_place(cx: &mut TestAppContext) {
    let ((trigger, _), ref mut cx) = quote(cx, |tip| tip);
    cx.move_to(120., 110.);
    let before = cx.bounds(PANEL);
    cx.move_focus(&trigger);
    assert_eq!(cx.bounds(PANEL), before);
}

#[gpui::test]
fn focus_moving_into_the_panel_keeps_it(cx: &mut TestAppContext) {
    let ((trigger, inside), ref mut cx) = quote(cx, |tip| tip.interactive());
    cx.move_focus(&trigger);
    assert!(cx.shows(PANEL));
    cx.move_focus(&inside);
    cx.wait(1000);
    assert!(cx.shows(PANEL) && cx.has_focus(&inside));
}

#[gpui::test]
fn a_tooltip_stays_inside_a_window_that_shrinks(cx: &mut TestAppContext) {
    let ((trigger, _), ref mut cx) = quote(cx, |tip| tip);
    cx.move_focus(&trigger);
    assert!(corners(cx.bounds(PANEL)).2 > 200.);
    cx.simulate_resize(size(px(200.), px(150.)));
    cx.run_until_parked_with_frame();
    let after = corners(cx.bounds(PANEL));
    assert!(after.2 <= 200. && after.3 <= 150., "{after:?}");
}
