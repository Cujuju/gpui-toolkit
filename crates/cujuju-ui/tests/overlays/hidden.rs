//! Surfaces whose parent is hidden with `display: none` while they are open.

use crate::*;
use cujuju_ui::{
    alert_dialog::{AlertDialog, AlertDialogOptions, Confirm},
    context_menu::{ContextMenu, ContextMenuOptions, MenuItem},
    input::bind_input_keys,
    patterns::{PatternBuilder, engine::TextMatch},
    popover::{PopoverState, anchored_popover, popover_anchor},
};
use std::cell::Cell;

const CANCEL: &str = "alert-dialog-cancel";
const CONFIRM: &str = "alert-dialog-confirm";

/// A page that logs keys, with a part that can be hidden. That part holds a popover with a
/// focusable field, a dialog inside the popover, a second dialog, a menu and a pattern builder.
#[derive(Clone)]
struct Page {
    focus: FocusHandle,
    /// Outside the part that is hidden.
    toolbar: Entity<PopoverState>,
    popover: Entity<PopoverState>,
    field: FocusHandle,
    inner: Entity<AlertDialog>,
    dialog: Entity<AlertDialog>,
    menu: Entity<ContextMenu>,
    builder: Entity<PatternBuilder>,
    hidden: Rc<Cell<bool>>,
    log: Log,
}

impl Page {
    fn new(window: &mut Window, cx: &mut App) -> Self {
        Self {
            focus: cx.focus_handle(),
            toolbar: cx.new(|cx| PopoverState::new(window, cx)),
            popover: cx.new(|cx| PopoverState::new(window, cx)),
            field: cx.focus_handle(),
            inner: cx.new(|cx| AlertDialog::new(window, cx)),
            dialog: cx.new(|cx| AlertDialog::new(window, cx)),
            menu: cx.new(|cx| ContextMenu::new(window, cx)),
            builder: cx.new(|cx| PatternBuilder::new(TextMatch::default(), window, cx)),
            hidden: Rc::default(),
            log: Log::default(),
        }
    }

    fn draw(&self) -> gpui::Div {
        let keys = self.log.clone();
        let trigger = || div().w(px(100.)).h(px(30.));
        let field = div()
            .debug_selector(|| "field".into())
            .w(px(180.))
            .h(px(60.))
            .track_focus(&self.field)
            .child(self.inner.clone());
        let part = div()
            .when(self.hidden.get(), |part| part.hidden())
            .child(place(300., 300., 100., 30.).child(popover_anchor(&self.popover, trigger())))
            .child(anchored_popover(&self.popover, field))
            .child(self.dialog.clone())
            .child(self.menu.clone())
            .child(self.builder.clone());
        let tools = div().debug_selector(|| "tools".into()).child(trigger());
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(move |event, _, _| note(&keys, event.keystroke.key.clone()))
            .child(place(20., 500., 100., 30.).child(popover_anchor(&self.toolbar, trigger())))
            .child(anchored_popover(&self.toolbar, tools))
            .child(part)
    }

    fn hide(&self, hidden: bool, cx: &mut VisualTestContext) {
        self.hidden.set(hidden);
        cx.redraw();
    }

    fn confirm(&self, dialog: &Entity<AlertDialog>, cx: &mut VisualTestContext) {
        let log = self.log.clone();
        let options = AlertDialogOptions::new("Delete layout?").on_confirm(move |_, _| {
            note(&log, "confirmed");
            Confirm::Done
        });
        cx.update(|window, cx| dialog.update(cx, |dialog, cx| dialog.open(options, window, cx)));
        cx.run_until_parked_with_frame();
    }

    /// The page gets keys, and nothing on it is held.
    #[track_caller]
    fn assert_page_has_keys(&self, cx: &mut VisualTestContext) {
        taken(&self.log);
        assert!(cx.has_focus(&self.focus), "focus is not on the page");
        cx.press("a tab enter escape");
        assert_eq!(taken(&self.log), ["a", "tab", "enter", "escape"]);
    }
}

fn page(cx: &mut TestAppContext) -> (Page, VisualTestContext) {
    cx.update(bind_input_keys);
    let (page, _, mut visual) = host(cx, Page::new, |page, _, _| page.draw());
    let cx = &mut visual;
    cx.move_focus(&page.focus);
    (page, visual)
}

fn show(state: &Entity<PopoverState>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
    cx.run_until_parked_with_frame();
}

fn is_open(dialog: &Entity<AlertDialog>, cx: &mut VisualTestContext) -> bool {
    dialog.read_with(cx, |dialog, _| dialog.is_open())
}

fn popover_is_open(state: &Entity<PopoverState>, cx: &mut VisualTestContext) -> bool {
    state.read_with(cx, |state, _| state.is_open())
}

#[gpui::test]
fn a_hidden_dialog_does_not_confirm(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    page.confirm(&page.dialog, cx);
    assert!(cx.shows(CONFIRM));
    cx.simulate_keystrokes("tab");
    page.hide(true, cx);
    assert!(!cx.shows(CONFIRM) && is_open(&page.dialog, cx));
    cx.press("enter");
    assert_eq!(taken(&page.log), ["enter"]);
    page.assert_page_has_keys(cx);
}

#[gpui::test]
fn a_dialog_that_is_shown_again_starts_on_cancel(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    page.confirm(&page.dialog, cx);
    for _ in 0..2 {
        cx.simulate_keystrokes("tab");
        page.hide(true, cx);
        page.assert_page_has_keys(cx);
        page.hide(false, cx);
        assert!(cx.shows(CONFIRM) && !cx.has_focus(&page.focus));
    }
    cx.press("a tab enter");
    assert_eq!(taken(&page.log), ["confirmed"]);
    assert!(!is_open(&page.dialog, cx) && cx.has_focus(&page.focus));

    page.confirm(&page.dialog, cx);
    cx.simulate_keystrokes("tab");
    page.hide(true, cx);
    page.hide(false, cx);
    cx.press("enter");
    assert!(!is_open(&page.dialog, cx) && taken(&page.log).is_empty());
    page.assert_page_has_keys(cx);
}

#[gpui::test]
fn a_dialog_opened_inside_a_hidden_parent_waits_to_be_shown(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    page.hide(true, cx);
    page.confirm(&page.dialog, cx);
    assert!(is_open(&page.dialog, cx) && !cx.shows(CONFIRM));
    page.assert_page_has_keys(cx);
    page.hide(false, cx);
    cx.press("tab enter");
    assert_eq!(taken(&page.log), ["confirmed"]);
    page.assert_page_has_keys(cx);
}

/// A view that GPUI does not even render while its parent is hidden.
#[gpui::test]
fn a_dialog_opened_inside_a_hidden_cached_view_takes_no_keys(cx: &mut TestAppContext) {
    let ((page, view), _, ref mut cx) = host(
        cx,
        |window, cx| {
            let page = Page::new(window, cx);
            let dialog = page.dialog.clone();
            let content: Content = Box::new(move |_, _| dialog.clone().into_any_element());
            (page, cx.new(|_| Host { content }))
        },
        |(page, view), _, _| {
            let keys = page.log.clone();
            let size = gpui::StyleRefinement::default().w(px(200.)).h(px(50.));
            div()
                .size_full()
                .track_focus(&page.focus)
                .on_key_down(move |event, _, _| note(&keys, event.keystroke.key.clone()))
                .child(
                    div()
                        .when(page.hidden.get(), |part| part.hidden())
                        .child(gpui::AnyView::from(view.clone()).cached(size)),
                )
        },
    );
    cx.move_focus(&page.focus);
    page.hide(true, cx);
    page.confirm(&page.dialog, cx);
    for _ in 0..2 {
        cx.update(|window, cx| window.run_next_frame_callbacks(cx));
        cx.run_until_parked_with_frame();
    }
    page.assert_page_has_keys(cx);

    page.hide(false, cx);
    assert!(cx.shows(CONFIRM));
    // The view is reused here, which must not count as hiding the dialog.
    cx.update(|_, cx| cx.notify(view.entity_id()));
    cx.run_until_parked_with_frame();
    cx.press("a tab enter");
    assert_eq!(taken(&page.log), ["confirmed"]);
    page.confirm(&page.dialog, cx);
    page.hide(true, cx);
    page.assert_page_has_keys(cx);
}

#[gpui::test]
fn a_pending_confirmation_may_settle_while_hidden(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    let options = AlertDialogOptions::new("Delete layout?").on_confirm(|_, cx| {
        let timer = cx.background_executor().timer(Duration::from_millis(500));
        Confirm::Pending(cx.spawn(async move |_| {
            timer.await;
            Ok(())
        }))
    });
    cx.update(|window, cx| {
        page.dialog
            .update(cx, |dialog, cx| dialog.open(options, window, cx))
    });
    cx.run_until_parked_with_frame();
    cx.press("tab enter");
    page.hide(true, cx);
    page.assert_page_has_keys(cx);
    assert!(is_open(&page.dialog, cx));
    cx.wait(500);
    assert!(!is_open(&page.dialog, cx));
    page.hide(false, cx);
    assert!(!cx.shows(CONFIRM));
    page.assert_page_has_keys(cx);
}

#[gpui::test]
fn a_hidden_popover_gives_up_escape_and_focus_until_it_is_shown(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    show(&page.popover, cx);
    cx.move_focus(&page.field);
    page.hide(true, cx);
    page.assert_page_has_keys(cx);
    assert!(popover_is_open(&page.popover, cx));
    page.hide(false, cx);
    assert!(cx.shows("field") && cx.has_focus(&page.field));
    cx.press("escape");
    assert!(!popover_is_open(&page.popover, cx) && cx.has_focus(&page.focus));
}

#[gpui::test]
fn a_popover_that_is_shown_again_leaves_focus_the_user_moved(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    show(&page.popover, cx);
    cx.move_focus(&page.field);
    page.hide(true, cx);
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked_with_frame();
    page.hide(false, cx);
    assert!(cx.shows("field") && !cx.has_focus(&page.field));
}

#[gpui::test]
fn a_dialog_inside_a_popover_is_hidden_and_shown_with_it(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    show(&page.popover, cx);
    cx.move_focus(&page.field);
    page.confirm(&page.inner, cx);
    cx.simulate_keystrokes("tab");
    page.hide(true, cx);
    page.assert_page_has_keys(cx);
    page.hide(false, cx);
    cx.press("tab enter");
    assert_eq!(taken(&page.log), ["confirmed"]);
    assert!(!is_open(&page.inner, cx) && cx.has_focus(&page.field));
    cx.press("escape");
    assert!(!popover_is_open(&page.popover, cx) && cx.has_focus(&page.focus));

    // Closing the popover while both are hidden closes the dialog too.
    show(&page.popover, cx);
    page.confirm(&page.inner, cx);
    page.hide(true, cx);
    cx.update(|window, cx| page.popover.update(cx, |state, cx| state.close(window, cx)));
    cx.run_until_parked_with_frame();
    assert!(!is_open(&page.inner, cx));
    page.hide(false, cx);
    assert!(!cx.shows(CONFIRM));
    page.assert_page_has_keys(cx);
}

#[gpui::test]
fn stacked_dialogs_come_back_in_order(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    // The newer dialog comes first in the tree, inside a popover.
    show(&page.popover, cx);
    page.confirm(&page.dialog, cx);
    page.confirm(&page.inner, cx);
    page.hide(true, cx);
    page.assert_page_has_keys(cx);
    page.hide(false, cx);
    cx.press("escape");
    assert!(!is_open(&page.inner, cx) && is_open(&page.dialog, cx));
    cx.press("tab enter");
    assert_eq!(taken(&page.log), ["confirmed"]);
    assert!(!is_open(&page.dialog, cx) && popover_is_open(&page.popover, cx));
    assert!(cx.has_focus(&page.focus));
}

#[gpui::test]
fn a_dialog_comes_back_in_front_of_what_opened_meanwhile(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    page.confirm(&page.dialog, cx);
    page.hide(true, cx);
    show(&page.toolbar, cx);
    cx.press("escape");
    assert!(!popover_is_open(&page.toolbar, cx) && is_open(&page.dialog, cx));

    show(&page.toolbar, cx);
    page.hide(false, cx);
    let tools = cx.bounds("tools").center();
    // The backdrop takes this press, so the popover beneath it stays.
    cx.click_at(tools.x.into(), f32::from(tools.y));
    cx.click_at(5., 5.);
    assert!(popover_is_open(&page.toolbar, cx) && is_open(&page.dialog, cx));
    cx.click_on(CANCEL);
    assert!(popover_is_open(&page.toolbar, cx) && !is_open(&page.dialog, cx));
    cx.press("escape");
    assert!(!popover_is_open(&page.toolbar, cx));
}

#[gpui::test]
fn a_hidden_menu_takes_no_keys(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    let log = page.log.clone();
    let paste = MenuItem::new("Paste", move |_, _| note(&log, "Paste"));
    let options = ContextMenuOptions::new([paste.into()]);
    cx.update(|window, cx| {
        page.menu.update(cx, |menu, cx| {
            menu.open(at(100., 100.), options, window, cx);
        })
    });
    cx.run_until_parked_with_frame();
    cx.press("down");
    page.hide(true, cx);
    page.assert_page_has_keys(cx);
    cx.click_at(400., 100.);
    page.hide(false, cx);
    assert!(cx.shows("menu-Paste"));
    cx.press("enter");
    // The page hears Enter as well, since a menu is not modal.
    assert_eq!(taken(&page.log), ["enter", "Paste"]);
}

#[gpui::test]
fn the_pattern_workshop_keeps_its_place_while_hidden(cx: &mut TestAppContext) {
    let (page, ref mut cx) = page(cx);
    cx.click_on("Edit regex");
    assert!(cx.shows("pattern-dialog"));
    page.hide(true, cx);
    assert!(!cx.shows("pattern-dialog"));
    // A popover opens and takes Escape although the workshop has not been closed.
    show(&page.toolbar, cx);
    cx.press("escape");
    assert!(!popover_is_open(&page.toolbar, cx));
    page.hide(false, cx);
    assert!(cx.shows("pattern-dialog"));
    cx.press("escape");
    assert!(!cx.shows("pattern-dialog"));
}

const CLIP_HEIGHT: f32 = 100.;

/// A popover that holds a dialog, anchored at a changing height inside a clipping parent, with a
/// second dialog on the page.
struct Clipped {
    popover: Entity<PopoverState>,
    inner: Entity<AlertDialog>,
    dialog: Entity<AlertDialog>,
    top: Rc<Cell<f32>>,
}

fn clipped(
    cx: &mut TestAppContext,
    top: f32,
    anchor: (f32, f32),
) -> (Rc<Clipped>, VisualTestContext) {
    let (clipped, _, visual) = host(
        cx,
        |window, cx| {
            Rc::new(Clipped {
                popover: cx.new(|cx| PopoverState::new(window, cx)),
                inner: cx.new(|cx| AlertDialog::new(window, cx)),
                dialog: cx.new(|cx| AlertDialog::new(window, cx)),
                top: Rc::new(Cell::new(top)),
            })
        },
        move |clipped, _, _| {
            let trigger = div().w(px(anchor.0)).h(px(anchor.1));
            let content = div()
                .debug_selector(|| "panel".into())
                .size(px(50.))
                .child(clipped.inner.clone());
            div()
                .child(
                    place(200., 200., 200., CLIP_HEIGHT)
                        .overflow_hidden()
                        .child(
                            place(0., clipped.top.get(), anchor.0, anchor.1)
                                .child(popover_anchor(&clipped.popover, trigger)),
                        ),
                )
                .child(anchored_popover(&clipped.popover, content))
                .child(clipped.dialog.clone())
        },
    );

    (clipped, visual)
}

fn ask(dialog: &Entity<AlertDialog>, log: &Log, cx: &mut VisualTestContext) {
    let log = log.clone();
    let options = AlertDialogOptions::new("Delete layout?").on_confirm(move |_, _| {
        note(&log, "confirmed");
        Confirm::Done
    });
    cx.update(|window, cx| dialog.update(cx, |dialog, cx| dialog.open(options, window, cx)));
    cx.run_until_parked_with_frame();
}

#[gpui::test]
fn escape_skips_a_popover_opened_out_of_view_above_a_dialog(cx: &mut TestAppContext) {
    let (page, ref mut cx) = clipped(cx, 120., (100., 30.));
    ask(&page.dialog, &Log::default(), cx);
    show(&page.popover, cx);
    assert!(cx.shows(CANCEL) && !cx.shows("panel"));
    cx.press("escape");
    assert!(!is_open(&page.dialog, cx) && popover_is_open(&page.popover, cx));

    // It takes Escape once it can be seen.
    page.top.set(10.);
    cx.redraw();
    assert!(cx.shows("panel"));
    cx.press("escape");
    assert!(!popover_is_open(&page.popover, cx));
}

#[gpui::test]
fn a_dialog_in_a_popover_out_of_view_does_not_confirm(cx: &mut TestAppContext) {
    let log = Log::default();
    let (page, ref mut cx) = clipped(cx, 10., (100., 30.));
    show(&page.popover, cx);
    ask(&page.inner, &log, cx);
    assert!(cx.shows(CONFIRM));
    page.top.set(120.);
    cx.redraw();
    assert!(!cx.shows("panel") && !cx.shows(CONFIRM));
    cx.press("tab enter escape");
    assert!(taken(&log).is_empty() && is_open(&page.inner, cx));
    page.top.set(10.);
    cx.redraw();
    cx.press("tab enter");
    assert_eq!(taken(&log), ["confirmed"]);
}

#[gpui::test]
fn an_anchor_shows_its_popover_only_while_part_of_it_is_visible(cx: &mut TestAppContext) {
    let sized = (100., 30.);
    for (top, anchor, shown) in [
        (CLIP_HEIGHT - 1., sized, true),
        (CLIP_HEIGHT, sized, false),
        (CLIP_HEIGHT + 1., sized, false),
        (1. - sized.1, sized, true),
        (-sized.1, sized, false),
        // An anchor without a size marks a place, which may lie on the edge.
        (0., (0., 0.), true),
        (CLIP_HEIGHT, (0., 0.), true),
        (CLIP_HEIGHT + 1., (0., 0.), false),
        (CLIP_HEIGHT, (100., 0.), true),
    ] {
        let mut cx = cx.new_app();
        let (page, ref mut cx) = clipped(&mut cx, top, anchor);
        show(&page.popover, cx);
        assert_eq!(cx.shows("panel"), shown, "{anchor:?} at {top}");
    }
}
