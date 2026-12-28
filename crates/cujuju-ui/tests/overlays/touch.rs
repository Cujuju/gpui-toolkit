//! Touches. GPUI sends the press of a tap only once the touch ends.

use crate::rounds::{Stage, stacks, stage};
use crate::*;
use cujuju_ui::{
    alert_dialog::{AlertDialogOptions, Confirm},
    context_menu::{ContextMenu, ContextMenuOptions, MenuButton, MenuEntry, MenuItem, Submenu},
    hooks::{DragEnd, DragTarget, PointerDrag, drag_click_guard, drag_target, observe_drag},
};
use gpui::{MouseButton, TouchEvent, TouchId, TouchPhase};
use std::cell::Cell;

const CONFIRM: &str = "alert-dialog-confirm";
const CANCEL: &str = "alert-dialog-cancel";

pub(crate) fn touch(phase: TouchPhase, position: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_event(TouchEvent {
        id: TouchId(1),
        phase,
        position,
        ..Default::default()
    });
    cx.run_until_parked_with_frame();
}

fn tap(position: Point<Pixels>, cx: &mut VisualTestContext) {
    touch(TouchPhase::Started, position, cx);
    touch(TouchPhase::Ended, position, cx);
}

fn asked(cx: &mut TestAppContext) -> (Stage, VisualTestContext) {
    let (stage, mut visual) = stage(stacks(0, 0), cx);
    let cx = &mut visual;
    stage.ask(cx);
    cx.run_until_parked_with_frame();
    (stage, visual)
}

#[gpui::test]
fn a_tap_acts_on_the_button_it_began_on(cx: &mut TestAppContext) {
    let (stage, ref mut cx) = asked(cx);
    let (confirm, cancel) = (cx.bounds(CONFIRM).center(), cx.bounds(CANCEL).center());
    touch(TouchPhase::Started, confirm, cx);
    assert!(stage.asks(cx));
    touch(TouchPhase::Ended, confirm, cx);
    assert_eq!(taken(&stage.pressed), ["confirmed"]);
    assert!(!stage.asks(cx));
    stage.ask(cx);
    cx.run_until_parked_with_frame();
    tap(cancel, cx);
    assert!(taken(&stage.pressed).is_empty() && !stage.asks(cx));
}

#[gpui::test]
fn a_touch_from_an_earlier_opening_does_not_confirm(cx: &mut TestAppContext) {
    let (stage, ref mut cx) = asked(cx);
    let at = cx.bounds(CONFIRM).center();
    touch(TouchPhase::Started, at, cx);
    let log = stage.pressed.clone();
    let again = AlertDialogOptions::new("Delete layout?").on_confirm(move |_, _| {
        note(&log, "second");
        Confirm::Done
    });
    cx.update(|window, cx| {
        stage.dialog.update(cx, |dialog, cx| {
            dialog.close(window, cx);
            dialog.open(again, window, cx);
        });
    });
    cx.run_until_parked_with_frame();
    assert_eq!(at, cx.bounds(CONFIRM).center());
    touch(TouchPhase::Ended, at, cx);
    assert!(taken(&stage.pressed).is_empty() && stage.asks(cx));
    tap(at, cx);
    assert_eq!(taken(&stage.pressed), ["second"]);
}

#[gpui::test]
fn a_touch_that_began_on_the_page_does_not_confirm(cx: &mut TestAppContext) {
    let (stage, ref mut cx) = asked(cx);
    let at = cx.bounds(CONFIRM).center();
    cx.press("escape");
    touch(TouchPhase::Started, at, cx);
    stage.ask(cx);
    cx.run_until_parked_with_frame();
    assert_eq!(at, cx.bounds(CONFIRM).center());
    touch(TouchPhase::Ended, at, cx);
    assert!(taken(&stage.pressed).is_empty() && stage.asks(cx));
}

#[gpui::test]
fn a_cancelled_touch_leaves_nothing_behind(cx: &mut TestAppContext) {
    let (stage, ref mut cx) = asked(cx);
    let button = cx.bounds(CONFIRM);
    touch(TouchPhase::Started, button.center(), cx);
    touch(TouchPhase::Cancelled, button.center(), cx);
    assert!(taken(&stage.pressed).is_empty() && stage.asks(cx));
    // The next touch begins beside the button and ends on it, within the distance of a tap.
    let edge = point(button.right(), button.center().y);
    touch(TouchPhase::Started, edge + at(2., 0.), cx);
    touch(TouchPhase::Ended, edge - at(2., 0.), cx);
    assert!(taken(&stage.pressed).is_empty() && stage.asks(cx));
    tap(button.center(), cx);
    assert_eq!(taken(&stage.pressed), ["confirmed"]);
}

#[gpui::test]
fn a_touch_while_pending_does_not_retry_after_failure(cx: &mut TestAppContext) {
    const WORK: Duration = Duration::from_millis(200);
    let (stage, ref mut cx) = stage(stacks(0, 0), cx);
    let log = stage.pressed.clone();
    let options = AlertDialogOptions::new("Delete layout?")
        .on_confirm(move |_, cx| {
            note(&log, "attempt");
            let timer = cx.background_executor().timer(WORK);
            Confirm::Pending(cx.spawn(async move |_| {
                timer.await;
                Err("Server unavailable".into())
            }))
        })
        // The message would move the button.
        .on_confirm_error(|_, _, _| {});
    cx.update(|window, cx| {
        let dialog = &stage.dialog;
        dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
    });
    cx.run_until_parked_with_frame();
    let at = cx.bounds(CONFIRM).center();
    tap(at, cx);
    touch(TouchPhase::Started, at, cx);
    cx.wait(WORK.as_millis() as u64);
    touch(TouchPhase::Ended, at, cx);
    assert_eq!(taken(&stage.pressed), ["attempt"]);
    assert!(stage.asks(cx));
}

#[gpui::test]
fn a_dialog_still_scrolls_by_touch(cx: &mut TestAppContext) {
    let (stage, ref mut cx) = stage(stacks(0, 0), cx);
    cx.simulate_resize(size(px(500.), px(200.)));
    let options = AlertDialogOptions::new("Title").description("Long text. ".repeat(200));
    cx.update(|window, cx| {
        let dialog = &stage.dialog;
        dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
    });
    cx.run_until_parked_with_frame();
    // Dragging from a button scrolls nothing and presses nothing.
    let start = cx.bounds(CONFIRM).center();
    touch(TouchPhase::Started, start, cx);
    touch(TouchPhase::Moved, start - at(0., 60.), cx);
    touch(TouchPhase::Ended, start - at(0., 60.), cx);
    assert!(stage.asks(cx));
    let scrolled = |cx: &mut VisualTestContext| f32::from(cx.bounds("alert-dialog-title").top());
    let before = scrolled(cx);
    let text = cx.bounds("alert-dialog").origin + at(100., 40.);
    touch(TouchPhase::Started, text, cx);
    touch(TouchPhase::Moved, text - at(0., 30.), cx);
    assert!(scrolled(cx) < before);
}

#[derive(Default)]
struct Target {
    drag: PointerDrag,
    ends: usize,
}

impl DragTarget for Target {
    fn drag(&mut self) -> &mut PointerDrag {
        &mut self.drag
    }
    fn started(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) {
        self.drag.engage();
    }
    fn moved(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) {}
    fn ended(&mut self, _: DragEnd, _: &mut Window, _: &mut App) {
        self.ends += 1;
    }
}

impl Render for Target {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().relative().child(drag_target(cx))
    }
}

/// The dialog keeps the end of the touch from the page.
#[gpui::test]
fn a_touch_drag_ends_when_a_dialog_opens(cx: &mut TestAppContext) {
    let ((stage, target), _, ref mut cx) = host(
        cx,
        |window, cx| {
            let target = cx.new(|cx| {
                observe_drag(window, cx);
                Target::default()
            });
            (Stage::new(&[], window, cx), target)
        },
        |(stage, target), _, _| {
            div()
                .size_full()
                .child(target.clone())
                .child(stage.dialog.clone())
                .child(drag_click_guard())
        },
    );
    let state = |cx: &mut VisualTestContext| {
        target.read_with(cx, |target, _| (target.drag.active(), target.ends))
    };
    for (ends, interrupted) in [(1, false), (2, true), (3, false)] {
        touch(TouchPhase::Started, at(85., 85.), cx);
        touch(TouchPhase::Moved, at(150., 85.), cx);
        assert!(state(cx).0);
        if interrupted {
            stage.ask(cx);
            cx.run_until_parked_with_frame();
            assert_eq!(state(cx), (false, ends));
        }
        touch(TouchPhase::Ended, at(160., 85.), cx);
        if interrupted {
            cx.press("escape");
        }
        assert_eq!(state(cx), (false, ends));
    }
}

fn menu(cx: &mut TestAppContext) -> (Entity<ContextMenu>, VisualTestContext) {
    let (menu, _, visual) = host(
        cx,
        |window, cx| cx.new(|cx| ContextMenu::new(window, cx)),
        |menu, _, _| div().size_full().child(menu.clone()),
    );

    (menu, visual)
}

fn show(menu: &Entity<ContextMenu>, log: &Log, row: &'static str, cx: &mut VisualTestContext) {
    let log = log.clone();
    let item = MenuItem::new(row, move |_, _| note(&log, row));
    let options = ContextMenuOptions::new([item.into()]);
    cx.update(|window, cx| {
        menu.update(cx, |menu, cx| {
            menu.open(at(100., 100.), options, window, cx)
        })
    });
    cx.run_until_parked_with_frame();
}

#[gpui::test]
fn a_press_does_not_run_the_entry_that_replaced_its_own(cx: &mut TestAppContext) {
    for touched in [false, true] {
        let mut cx = cx.new_app();
        let log = Log::default();
        let (menu, ref mut cx) = menu(&mut cx);
        show(&menu, &log, "Select", cx);
        let at = cx.bounds("menu-Select").center();
        match touched {
            true => touch(TouchPhase::Started, at, cx),
            false => cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default()),
        }
        show(&menu, &log, "Delete", cx);
        assert!(cx.bounds("menu-Delete").contains(&at));
        match touched {
            true => touch(TouchPhase::Ended, at, cx),
            false => cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default()),
        }
        cx.run_until_parked_with_frame();
        assert!(taken(&log).is_empty(), "touched: {touched}");
        match touched {
            true => tap(at, cx),
            false => cx.click_on("menu-Delete"),
        }
        assert_eq!(taken(&log), ["Delete"], "touched: {touched}");
    }
}

#[gpui::test]
fn releasing_another_button_does_not_run_an_entry(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, ref mut cx) = menu(cx);
    show(&menu, &log, "Cut", cx);
    let at = cx.bounds("menu-Cut").center();
    for button in [MouseButton::Left, MouseButton::Right] {
        cx.simulate_mouse_down(at, button, Modifiers::default());
    }
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    cx.run_until_parked_with_frame();
    assert!(taken(&log).is_empty() && cx.shows("menu-Cut"));
}

#[gpui::test]
fn taps_open_a_submenu_and_run_its_entry(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, ref mut cx) = menu(cx);
    let entry = log.clone();
    let row = MenuItem::new("One", move |_, _| note(&entry, "One"));
    let options = ContextMenuOptions::new([Submenu::new("Recent", [row.into()]).into()]);
    cx.update(|window, cx| {
        menu.update(cx, |menu, cx| {
            menu.open(at(100., 100.), options, window, cx)
        })
    });
    cx.run_until_parked_with_frame();
    let at = cx.bounds("menu-Recent").center();
    tap(at, cx);
    let at = cx.bounds("menu-One").center();
    tap(at, cx);
    assert_eq!(taken(&log), ["One"]);
}

#[gpui::test]
fn a_tap_that_ends_on_another_control_runs_neither(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, ref mut cx) = menu(cx);
    let action = |label: &'static str| {
        let log = log.clone();
        move |_: &mut Window, _: &mut App| note(&log, label)
    };
    let options = ContextMenuOptions::new([
        MenuItem::new("Select", action("Select")).into(),
        MenuItem::new("Delete", action("Delete")).into(),
        MenuEntry::Buttons(vec![
            MenuButton::new("Left", action("Left")),
            MenuButton::new("Right", action("Right")),
        ]),
        Submenu::new("Export", [MenuItem::new("PNG", action("PNG")).into()]).into(),
    ]);
    cx.update(|window, cx| {
        menu.update(cx, |menu, cx| {
            menu.open(at(100., 100.), options, window, cx)
        })
    });
    cx.run_until_parked_with_frame();
    // Near enough for GPUI to still see a tap.
    let edges = |from: &'static str, to: &'static str, cx: &mut VisualTestContext| {
        let (from, to) = (cx.bounds(from), cx.bounds(to));
        if from.top() == to.top() {
            let y = from.center().y;
            (
                point(from.right() - px(1.), y),
                point(to.left() + px(1.), y),
            )
        } else {
            let x = from.center().x;
            (
                point(x, from.bottom() - px(1.)),
                point(x, to.top() + px(1.)),
            )
        }
    };
    let pairs = [
        ("menu-Select", "menu-Delete"),
        ("menu-Left", "menu-Right"),
        ("menu-Right", "menu-Export"),
    ];
    for (from, to) in pairs {
        let (start, end) = edges(from, to, cx);
        touch(TouchPhase::Started, start, cx);
        touch(TouchPhase::Ended, end, cx);
        assert!(taken(&log).is_empty(), "{from} to {to}");
        assert!(!cx.shows("menu-PNG"), "{from} to {to}");
    }
    let button = cx.bounds("menu-Right").center();
    tap(button, cx);
    assert_eq!(taken(&log), ["Right"]);
}

/// The page sees the second touch begin, while the dialog is hidden.
#[gpui::test]
fn a_touch_that_began_while_the_dialog_was_hidden_does_not_confirm(cx: &mut TestAppContext) {
    let ((stage, hidden), _, ref mut cx) = host(
        cx,
        |window, cx| (Stage::new(&[], window, cx), Rc::new(Cell::new(false))),
        |(stage, hidden), _, _| {
            div().size_full().child(
                div()
                    .when(hidden.get(), |d| d.hidden())
                    .child(stage.dialog.clone()),
            )
        },
    );
    stage.ask(cx);
    cx.run_until_parked_with_frame();
    let at = cx.bounds(CONFIRM).center();
    touch(TouchPhase::Started, at, cx);
    touch(TouchPhase::Cancelled, at, cx);
    hidden.set(true);
    cx.redraw();
    assert!(!cx.shows(CONFIRM));
    touch(TouchPhase::Started, at, cx);
    hidden.set(false);
    cx.redraw();
    assert_eq!(cx.bounds(CONFIRM).center(), at);
    touch(TouchPhase::Ended, at, cx);
    assert!(
        taken(&stage.pressed).is_empty(),
        "touch from page confirmed"
    );
}

#[gpui::test]
fn a_touch_that_began_while_the_menu_was_hidden_runs_nothing(cx: &mut TestAppContext) {
    let ((menu, hidden), _, ref mut cx) = host(
        cx,
        |window, cx| {
            (
                cx.new(|cx| ContextMenu::new(window, cx)),
                Rc::new(Cell::new(false)),
            )
        },
        |(menu, hidden), _, _| {
            div()
                .size_full()
                .child(div().when(hidden.get(), |d| d.hidden()).child(menu.clone()))
        },
    );
    let log = Log::default();
    show(&menu, &log, "Delete", cx);
    let at = cx.bounds("menu-Delete").center();
    touch(TouchPhase::Started, at, cx);
    touch(TouchPhase::Cancelled, at, cx);
    hidden.set(true);
    cx.redraw();
    assert!(!cx.shows("menu-Delete"));
    touch(TouchPhase::Started, at, cx);
    hidden.set(false);
    cx.redraw();
    assert_eq!(cx.bounds("menu-Delete").center(), at);
    touch(TouchPhase::Ended, at, cx);
    assert!(taken(&log).is_empty(), "touch from page ran Delete");
}

#[gpui::test]
fn a_tap_on_a_disabled_row_does_not_run_one_that_takes_its_place(cx: &mut TestAppContext) {
    let (menu, ref mut cx) = menu(cx);
    let log = Log::default();
    let seen = log.clone();
    let shown = Rc::new(Cell::new(true));
    let visible = shown.clone();
    let item = MenuItem::new("Delete", move |_, _| note(&seen, "Delete"))
        .when(move |_| visible.get())
        .keep_open();
    let options = ContextMenuOptions::new([
        item.into(),
        MenuItem::new("Disabled", |_, _| {}).disabled(true).into(),
    ]);
    cx.update(|window, cx| menu.update(cx, |m, cx| m.open(at(100., 100.), options, window, cx)));
    cx.run_until_parked_with_frame();
    let p = cx.bounds("menu-Delete").center();
    tap(p, cx);
    assert_eq!(taken(&log), ["Delete"]);
    shown.set(false);
    cx.redraw();
    assert!(!cx.shows("menu-Delete"));
    assert!(cx.bounds("menu-Disabled").contains(&p));
    touch(TouchPhase::Started, p, cx);
    shown.set(true);
    cx.redraw();
    touch(TouchPhase::Ended, p, cx);
    assert!(taken(&log).is_empty(), "tap from disabled item ran Delete");
}
