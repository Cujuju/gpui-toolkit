//! GPUI's native tooltips beside dialogs. GPUI paints them above everything in the window.

use crate::*;
use cujuju_ui::{
    alert_dialog::{AlertDialog, AlertDialogOptions},
    context_menu::{ContextMenu, ContextMenuOptions, MenuItem},
    patterns::{PatternBuilder, engine::TextMatch},
    tooltip::{kv_tooltip, kv_tooltip_panel, native_tooltip},
};
use gpui::LongPressEvent;

const HINT: &str = "row-hint";
const REASON: &str = "menu-reason";
const KV_PANEL: &str = "kv-tooltip-panel";
const KV_DELAY: u64 = 300;

struct Hint;

impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size(px(20.)).debug_selector(|| HINT.into())
    }
}

#[derive(Clone)]
struct Page {
    dialog: Entity<AlertDialog>,
    menu: Entity<ContextMenu>,
}

/// A row behind the middle of the dialog, which a press on the row opens. A quote is above it.
fn page(cx: &mut TestAppContext) -> (Page, VisualTestContext) {
    let (page, _, visual) = host(
        cx,
        |window, cx| Page {
            dialog: cx.new(|cx| AlertDialog::new(window, cx)),
            menu: cx.new(|cx| ContextMenu::new(window, cx)),
        },
        |page, _, _| {
            let dialog = page.dialog.clone();
            let row = place(0., 280., 800., 40.)
                .id("row")
                .tooltip(native_tooltip(|_, cx| cx.new(|_| Hint).into()))
                .on_click(move |_, window, cx| {
                    dialog.update(cx, |dialog, cx| dialog.open(delete(), window, cx));
                });
            let quote = kv_tooltip("quote", [("Bid", "101.2")], div().w(px(100.)).h(px(30.)))
                .show_delay(Duration::from_millis(KV_DELAY));
            div()
                .size_full()
                .child(row)
                .child(place(20., 20., 100., 30.).child(quote))
                .child(page.menu.clone())
                .child(page.dialog.clone())
        },
    );

    (page, visual)
}

fn delete() -> AlertDialogOptions {
    AlertDialogOptions::new("Delete row?")
}

fn open_dialog(page: &Page, cx: &mut VisualTestContext) {
    let dialog = &page.dialog;
    cx.update(|window, cx| dialog.update(cx, |dialog, cx| dialog.open(delete(), window, cx)));
    cx.run_until_parked_with_frame();
}

fn open_menu(page: &Page, cx: &mut VisualTestContext) {
    let blocked = MenuItem::new("Blocked", |_, _| unreachable!())
        .disabled(true)
        .disabled_reason("Market is closed");
    let options = ContextMenuOptions::new([blocked.into()]);
    let menu = &page.menu;
    cx.update(|window, cx| {
        menu.update(cx, |menu, cx| {
            menu.open(at(100., 100.), options, window, cx)
        });
    });
    cx.run_until_parked_with_frame();
}

#[gpui::test]
fn a_pending_hint_stays_beneath_the_dialog_its_press_opens(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    cx.move_to(400., 300.);
    cx.wait(100);
    cx.click_at(400., 300.);
    assert!(page.dialog.read_with(cx, |dialog, _| dialog.is_open()));
    cx.wait(HINT_DELAY);
    assert!(!cx.shows(HINT));
    // The pointer is still over the row, which the dialog covers.
    cx.move_to(410., 300.);
    cx.wait(HINT_DELAY);
    assert!(!cx.shows(HINT));

    cx.press("escape");
    cx.move_to(420., 300.);
    cx.wait(HINT_DELAY);
    assert!(cx.shows(HINT), "hints must work again after the dialog");
}

#[gpui::test]
fn a_visible_hint_leaves_when_a_dialog_opens(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    cx.move_to(400., 300.);
    cx.wait(HINT_DELAY);
    assert!(cx.shows(HINT));
    open_dialog(&page, cx);
    assert!(!cx.shows(HINT));
    cx.move_to(410., 300.);
    cx.wait(HINT_DELAY);
    assert!(!cx.shows(HINT));
}

#[gpui::test]
fn a_dialog_covers_the_reason_of_a_disabled_menu_item(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    open_menu(&page, cx);
    cx.hover("menu-Blocked");
    open_dialog(&page, cx);
    cx.wait(HINT_DELAY);
    assert!(!cx.shows(REASON), "a pending reason showed over the dialog");

    cx.press("escape");
    cx.move_to(700., 500.);
    cx.hover("menu-Blocked");
    cx.wait(HINT_DELAY);
    assert!(cx.shows(REASON));
    open_dialog(&page, cx);
    assert!(!cx.shows(REASON), "a visible reason stayed over the dialog");
}

#[gpui::test]
fn hints_above_a_dialog_still_show(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    open_dialog(&page, cx);
    open_menu(&page, cx);
    cx.hover("menu-Blocked");
    cx.wait(HINT_DELAY);
    assert!(cx.shows(REASON));
}

#[gpui::test]
fn a_dialog_leaves_hints_in_other_windows_alone(cx: &mut TestAppContext) {
    let (first, ref mut cx) = page(cx);
    open_dialog(&first, cx);
    let (_, ref mut cx) = page(cx);
    cx.move_to(400., 300.);
    cx.wait(HINT_DELAY);
    assert!(cx.shows(HINT));
}

#[gpui::test]
fn a_pending_key_value_tooltip_stays_beneath_a_dialog(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    cx.move_to(40., 30.);
    open_dialog(&page, cx);
    cx.wait(KV_DELAY);
    assert!(!cx.shows(KV_PANEL));
    // It starts again on the next move, although the pointer never left the quote.
    cx.press("escape");
    cx.move_to(50., 30.);
    assert!(!cx.shows(KV_PANEL));
    cx.wait(KV_DELAY);
    assert!(cx.shows(KV_PANEL));
}

#[gpui::test]
fn a_long_press_on_a_dialog_does_not_release_a_pending_hint(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    cx.move_to(400., 300.);
    cx.wait(100);
    open_dialog(&page, cx);
    let position = at(400., 300.);
    cx.simulate_event(LongPressEvent {
        start_position: position,
        position,
        ..Default::default()
    });
    cx.wait(HINT_DELAY);
    assert!(!cx.shows(HINT));
}

/// A tooltip that follows its rows and a host's own panel, both on the page beneath a dialog.
#[gpui::test]
fn rows_that_come_back_beneath_a_dialog_stay_beneath_it(cx: &mut TestAppContext) {
    for hosted in [false, true] {
        let mut cx = cx.new_app();
        let ((dialog, bid), _, ref mut cx) = host(
            &mut cx,
            |window, cx| {
                let dialog = cx.new(|cx| AlertDialog::new(window, cx));
                (dialog, Rc::new(RefCell::new("1.00")))
            },
            move |(dialog, bid), _, _| {
                let rows = [("Bid", *bid.borrow())];
                let quote = if hosted {
                    kv_tooltip_panel("quote", rows, at(40., 30.)).into_any_element()
                } else {
                    kv_tooltip("quote", rows, div().w(px(100.)).h(px(30.))).into_any_element()
                };
                div()
                    .child(place(20., 20., 100., 30.).child(quote))
                    .child(dialog.clone())
            },
        );
        cx.move_to(40., 30.);
        assert!(cx.shows(KV_PANEL));
        cx.update(|window, cx| dialog.update(cx, |dialog, cx| dialog.open(delete(), window, cx)));
        cx.run_until_parked_with_frame();
        for next in ["", "2.00"] {
            *bid.borrow_mut() = next;
            cx.redraw();
        }
        assert!(!cx.shows(KV_PANEL));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked_with_frame();
        assert!(!dialog.read_with(cx, |dialog, _| dialog.is_open()));
        cx.redraw();
        assert!(cx.shows(KV_PANEL));
    }
}

#[gpui::test]
fn the_pattern_workshop_covers_hints_of_the_page(cx: &mut TestAppContext) {
    for native in [false, true] {
        let mut cx = cx.new_app();
        let (_, _, ref mut cx) = host(
            &mut cx,
            |window, cx| cx.new(|cx| PatternBuilder::new(TextMatch::default(), window, cx)),
            move |builder, _, _| {
                if native {
                    div()
                        .id("builder")
                        .tooltip(native_tooltip(|_, cx| cx.new(|_| Hint).into()))
                        .child(builder.clone())
                        .into_any_element()
                } else {
                    kv_tooltip("quote", [("Bid", "101.2")], builder.clone())
                        .show_delay(Duration::from_millis(KV_DELAY))
                        // Focus would show it before the workshop opens, which then covers it.
                        .pointer_only()
                        .into_any_element()
                }
            },
        );
        cx.hover("Edit regex");
        cx.click_on("Edit regex");
        cx.wait(HINT_DELAY);
        assert!(cx.shows("pattern-dialog"));
        assert!(!cx.shows(HINT) && !cx.shows(KV_PANEL), "native: {native}");
        cx.press("escape");
        assert!(!cx.shows("pattern-dialog"));
    }
}
