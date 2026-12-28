//! Dialogs and menus while windows change: left, returned to, or swapped for another.

use crate::keys::{key_down, key_up};
use crate::touch::touch;
use crate::*;
use cujuju_ui::{
    alert_dialog::{AlertDialog, AlertDialogOptions, Confirm},
    context_menu::{ContextMenu, ContextMenuOptions, MenuItem},
    dock::{Dock, DockLook, DockPanel},
    hooks::{drag_click_guard, track_activation_keys, track_held_space},
    slider::slider,
};
use cujuju_workspace::dock::{DockOptions, PanelSpec};
use gpui::{AnyView, KeyBinding, MouseButton, TouchPhase};
use std::cell::Cell;

gpui::actions!(window_tests, [PageShortcut]);

const CONFIRM: &str = "alert-dialog-confirm";
const LEFT: Option<MouseButton> = Some(MouseButton::Left);

fn ask(dialog: &Entity<AlertDialog>, log: &Log, cx: &mut VisualTestContext) {
    let log = log.clone();
    let options = AlertDialogOptions::new("Remove?").on_confirm(move |_, _| {
        note(&log, "confirmed");
        Confirm::Done
    });
    cx.update(|window, cx| {
        dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
        window.refresh();
    });
    cx.run_until_parked_with_frame();
    assert!(cx.shows(CONFIRM));
}

fn leave(cx: &mut VisualTestContext) {
    cx.deactivate_window();
    cx.run_until_parked_with_frame();
}

fn come_back(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked_with_frame();
}

/// A window that shows `view` while the returned cell is set.
fn window_for(
    view: AnyView,
    is_shown: bool,
    cx: &mut TestAppContext,
) -> (Rc<Cell<bool>>, VisualTestContext) {
    let (shown, _, visual) = host(
        cx,
        |_, _| Rc::new(Cell::new(is_shown)),
        move |shown, _, _| {
            let view = shown.get().then(|| view.clone());
            div().size_full().children(view).child(drag_click_guard())
        },
    );

    (shown, visual)
}

/// A page that creates its dialog on demand.
#[derive(Clone)]
struct Lazy {
    page: FocusHandle,
    slot: Rc<RefCell<Option<Entity<AlertDialog>>>>,
}

impl Lazy {
    fn new(is_guarded: bool, cx: &mut TestAppContext) -> (Self, VisualTestContext) {
        let (lazy, _, mut cx) = host(
            cx,
            |_, cx| Lazy {
                page: cx.focus_handle(),
                slot: Rc::default(),
            },
            move |lazy, _, _| {
                let page = div().size(px(20.)).track_focus(&lazy.page);
                let root = div().size_full().child(page);
                let root = root.children(lazy.slot.borrow().clone());
                track_held_space(root.when(is_guarded, |root| root.child(drag_click_guard())))
            },
        );
        cx.move_focus(&lazy.page);
        (lazy, cx)
    }

    fn ask(&self, log: &Log, cx: &mut VisualTestContext) {
        let dialog = cx.update(|window, cx| cx.new(|cx| AlertDialog::new(window, cx)));
        *self.slot.borrow_mut() = Some(dialog.clone());
        ask(&dialog, log, cx);
    }
}

fn track(bound: Option<&'static str>, cx: &mut TestAppContext) {
    cx.update(|cx| {
        track_activation_keys(cx);
        cx.bind_keys(bound.map(|key| KeyBinding::new(key, PageShortcut, None)));
    });
}

/// The key went down while another app had the keyboard, before the dialog existed.
#[gpui::test]
fn a_key_held_since_the_window_was_left_does_not_act_in_a_new_dialog(cx: &mut TestAppContext) {
    for key in ["enter", "space"] {
        for (is_guarded, is_bound) in [(true, true), (true, false), (false, true), (false, false)] {
            for (while_away, on_confirm) in
                [(true, true), (true, false), (false, true), (false, false)]
            {
                let case = format!("{key} {is_guarded} {is_bound} {while_away} {on_confirm}");
                let mut cx = cx.new_app();
                track(is_bound.then_some(key), &mut cx);
                let (lazy, ref mut cx) = Lazy::new(is_guarded, &mut cx);
                let log = Log::default();
                leave(cx);
                if while_away {
                    lazy.ask(&log, cx);
                    come_back(cx);
                } else {
                    come_back(cx);
                    lazy.ask(&log, cx);
                }
                if on_confirm {
                    cx.press("tab");
                }
                key_down(key, true, cx);
                key_down(key, true, cx);
                assert!(cx.shows(CONFIRM) && taken(&log).is_empty(), "{case}");
                key_up(key, cx);
                cx.press(key);
                assert!(!cx.shows(CONFIRM), "{case}");
                assert_eq!(taken(&log).len(), usize::from(on_confirm), "{case}");
            }
        }
    }
}

/// The key went down before the app started, so no release or window change tells of it.
#[gpui::test]
fn a_key_held_since_before_the_app_started_does_not_act(cx: &mut TestAppContext) {
    for key in ["enter", "space"] {
        for (on_confirm, is_guarded) in [(true, true), (true, false), (false, true), (false, false)]
        {
            for is_held in [true, false] {
                let case = format!("{key} {on_confirm} {is_guarded} {is_held}");
                let mut cx = cx.new_app();
                track(None, &mut cx);
                let (lazy, ref mut cx) = Lazy::new(is_guarded, &mut cx);
                let log = Log::default();
                lazy.ask(&log, cx);
                if on_confirm {
                    cx.press("tab");
                }
                key_down(key, is_held, cx);
                if is_held {
                    key_down(key, true, cx);
                    assert!(cx.shows(CONFIRM) && taken(&log).is_empty(), "{case}");
                    key_up(key, cx);
                    cx.press(key);
                }
                assert!(!cx.shows(CONFIRM), "{case}");
                assert_eq!(taken(&log).len(), usize::from(on_confirm), "{case}");
            }
        }
    }
}

/// The window was watched from its start, so nothing can have been missed.
#[gpui::test]
fn the_first_press_in_a_new_dialog_acts_despite_a_page_binding(cx: &mut TestAppContext) {
    for key in ["enter", "space"] {
        let mut cx = cx.new_app();
        track(Some(key), &mut cx);
        let (lazy, ref mut cx) = Lazy::new(true, &mut cx);
        let log = Log::default();
        lazy.ask(&log, cx);
        cx.press("tab");
        cx.press(key);
        assert_eq!(taken(&log), ["confirmed"], "{key}");
    }
}

#[gpui::test]
fn a_dialog_in_a_detached_panel_learns_of_keys_released_on_the_page(cx: &mut TestAppContext) {
    struct Panel(Entity<AlertDialog>);
    impl Render for Panel {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.0.clone())
        }
    }
    for key in ["enter", "space"] {
        let mut cx = cx.new_app();
        track(Some(key), &mut cx);
        let ((dock, dialog), _, ref mut cx) = host(
            &mut cx,
            |window, cx| {
                let options = DockOptions::default();
                let dock = cx.new(|cx| Dock::new(options, DockLook::default(), window, cx));
                let dialog = cx.new(|cx| AlertDialog::new(window, cx));
                let body = cx.new(|_| Panel(dialog.clone()));
                let panel = DockPanel::new(PanelSpec::new("a"), "a", body)
                    .look(|look| look.detachable = true);
                dock.update(cx, |dock, cx| dock.add_panel(panel, cx))
                    .unwrap();
                (dock, dialog)
            },
            |(dock, _), _, _| div().size_full().child(dock.clone()),
        );
        let main = cx.window_handle();
        cx.update(|window, cx| dock.update(cx, |dock, cx| dock.detach("a", window, cx)));
        cx.run_until_parked_with_frame();
        let other = cx.update(|_, cx| cx.windows().into_iter().find(|window| *window != main));
        let mut torn = VisualTestContext::from_window(other.expect("the panel's window"), cx);
        come_back(&mut torn);
        // The other window lost the keyboard, so the key counts as held until it is released.
        torn.press(key);
        let log = Log::default();
        // Confirming closes the dialog as the key goes down, so the page gets the release.
        for opening in 0..3 {
            ask(&dialog, &log, &mut torn);
            torn.press("tab");
            torn.press(key);
            assert_eq!(taken(&log), ["confirmed"], "{key} {opening}");
        }
    }
}

fn source() -> impl IntoElement {
    div()
        .id("source")
        .size(px(100.))
        .on_drag((), |_, _, _, cx| cx.new(|_| gpui::EmptyView))
}

fn press_source(cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(at(30., 30.), MouseButton::Left, Modifiers::default());
    cx.run_until_parked_with_frame();
}

fn is_dragging(cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| cx.has_active_drag())
}

/// The button came up while another app had the pointer, so the next move is a plain one.
#[gpui::test]
fn a_drag_whose_release_was_missed_does_not_start_beneath_a_dialog(cx: &mut TestAppContext) {
    let (dialog, _, ref mut cx) = host(
        cx,
        |window, cx| cx.new(|cx| AlertDialog::new(window, cx)),
        |dialog, _, _| {
            let page = div().size_full().child(source());
            page.child(dialog.clone()).child(drag_click_guard())
        },
    );
    press_source(cx);
    ask(&dialog, &Log::default(), cx);
    leave(cx);
    come_back(cx);
    cx.simulate_mouse_move(at(70., 70.), None, Modifiers::default());
    assert!(!is_dragging(cx));
}

#[gpui::test]
fn a_dialog_ends_only_drags_of_its_own_window(cx: &mut TestAppContext) {
    for is_elsewhere in [true, false] {
        let mut cx = cx.new_app();
        let page = |cx| {
            host(
                cx,
                |window, cx| cx.new(|cx| AlertDialog::new(window, cx)),
                |dialog, _, _| div().size_full().child(source()).child(dialog.clone()),
            )
        };
        let (dialog, _, ref mut behind) = page(&mut cx);
        let mut other = behind.clone();
        let (own, _, ref mut front) = page(&mut other);
        press_source(front);
        front.simulate_mouse_move(at(70., 70.), LEFT, Modifiers::default());
        assert!(is_dragging(front));
        if is_elsewhere {
            ask(&dialog, &Log::default(), behind);
        } else {
            ask(&own, &Log::default(), front);
        }
        assert_eq!(is_dragging(front), is_elsewhere);
    }
}

/// The dialog could not end the drag as it opened, since another window was in use.
#[gpui::test]
fn a_drag_does_not_outlive_a_dialog_through_a_window_switch(cx: &mut TestAppContext) {
    for is_asked in [true, false] {
        let mut cx = cx.new_app();
        let (_, _, ref mut other) = host(&mut cx, |_, _| (), |_, _, _| div().size_full());
        let mut first = other.clone();
        let ((dialog, log), _, ref mut own) = host(
            &mut first,
            |window, cx| (cx.new(|cx| AlertDialog::new(window, cx)), Log::default()),
            |(dialog, log), _, _| {
                let log = log.clone();
                let target = place(200., 200., 100., 100.);
                let target = target.on_drop(move |_: &(), _, _| note(&log, "dropped"));
                let page = div().size_full().child(source()).child(target);
                page.child(dialog.clone())
            },
        );
        press_source(own);
        own.simulate_mouse_move(at(70., 70.), LEFT, Modifiers::default());
        come_back(other);
        if is_asked {
            ask(&dialog, &Log::default(), own);
        }
        assert!(is_dragging(own), "the window in use keeps its drag");
        come_back(own);
        assert_eq!(is_dragging(own), !is_asked);
        if is_asked {
            own.press("escape");
            assert!(!own.shows(CONFIRM));
        }
        own.simulate_mouse_move(at(250., 250.), LEFT, Modifiers::default());
        own.simulate_mouse_up(at(250., 250.), MouseButton::Left, Modifiers::default());
        own.run_until_parked_with_frame();
        assert_eq!(taken(&log).len(), usize::from(!is_asked));
    }
}

/// What the docs of `AlertDialog` tell hosts to check. With a binding the dialog has closed first.
#[gpui::test]
fn a_page_listener_can_tell_that_a_dialog_took_the_key(cx: &mut TestAppContext) {
    for key in ["enter", "space"] {
        for is_bound in [false, true] {
            let mut cx = cx.new_app();
            track(is_bound.then_some(key), &mut cx);
            let ((dialog, page, log), _, ref mut cx) = host(
                &mut cx,
                |window, cx| {
                    let dialog = cx.new(|cx| AlertDialog::new(window, cx));
                    (dialog, cx.focus_handle(), Log::default())
                },
                |(dialog, page, log), _, _| {
                    let (shown, log) = (dialog.clone(), log.clone());
                    let root = div()
                        .size_full()
                        .capture_key_down(move |event, window, cx| {
                            let is_taken = window.default_prevented() || shown.read(cx).is_shown();
                            if event.keystroke.key != "tab" && !is_taken {
                                note(&log, "page");
                            }
                        });
                    let page = div().size(px(20.)).track_focus(page);
                    track_held_space(root.child(page).child(dialog.clone()))
                },
            );
            cx.move_focus(&page);
            ask(&dialog, &log, cx);
            cx.press("tab");
            key_down(key, false, cx);
            assert_eq!(taken(&log), ["confirmed"], "{key} {is_bound}");
            key_up(key, cx);
            if !is_bound {
                key_down(key, false, cx);
                assert_eq!(taken(&log), ["page"], "{key}");
            }
        }
    }
}

/// Moves a surface while a touch that began on the page of its new window goes on.
fn touch_across(
    view: AnyView,
    in_first: Rc<Cell<bool>>,
    target: &'static str,
    first: &mut VisualTestContext,
) {
    let position = first.bounds(target).center();
    let mut other = first.clone();
    let (shown, ref mut second) = window_for(view, false, &mut other);
    touch(TouchPhase::Started, position, first);
    touch(TouchPhase::Cancelled, position, first);
    touch(TouchPhase::Started, position, second);
    // The first window has not drawn a frame without it yet.
    in_first.set(false);
    shown.set(true);
    second.redraw();
    assert_eq!(second.bounds(target).center(), position);
    touch(TouchPhase::Ended, position, second);
}

#[gpui::test]
fn a_touch_does_not_follow_a_dialog_into_another_window(cx: &mut TestAppContext) {
    let view = cx
        .add_empty_window()
        .update(|window, cx| cx.new(|cx| AlertDialog::new(window, cx)));
    let (shown, ref mut first) = window_for(view.clone().into(), true, cx);
    let log = Log::default();
    ask(&view, &log, first);
    touch_across(view.into(), shown, CONFIRM, first);
    assert!(taken(&log).is_empty());
}

#[gpui::test]
fn a_touch_does_not_follow_a_menu_into_another_window(cx: &mut TestAppContext) {
    let menu = cx
        .add_empty_window()
        .update(|window, cx| cx.new(|cx| ContextMenu::new(window, cx)));
    let (shown, ref mut first) = window_for(menu.clone().into(), true, cx);
    let log = Log::default();
    let ran = log.clone();
    let item = MenuItem::new("Delete", move |_, _| note(&ran, "deleted"));
    let options = ContextMenuOptions::new([item.into()]);
    first.update(|window, cx| {
        menu.update(cx, |menu, cx| {
            menu.open(at(100., 100.), options, window, cx)
        })
    });
    first.run_until_parked_with_frame();
    touch_across(menu.into(), shown, "menu-Delete", first);
    assert!(taken(&log).is_empty());
}

#[gpui::test]
fn a_dialog_that_enters_a_window_ends_its_slider_drag(cx: &mut TestAppContext) {
    let dialog = cx
        .add_empty_window()
        .update(|window, cx| cx.new(|cx| AlertDialog::new(window, cx)));
    let (in_first, ref mut first) = window_for(dialog.clone().into(), true, cx);
    ask(&dialog, &Log::default(), first);
    let mut other = first.clone();
    let ((shown, value), _, ref mut cx) = host(
        &mut other,
        |_, _| (Rc::new(Cell::new(false)), Rc::new(Cell::new(0.))),
        move |(shown, value), _, _| {
            let store = value.clone();
            let set = move |to, window: &mut Window, _: &mut App| {
                store.set(to);
                window.refresh();
            };
            let slider = slider("zoom", "Zoom", value.get(), 0. ..=100., set);
            div()
                .size_full()
                .child(place(100., 20., 212., 16.).child(slider))
                .children(shown.get().then(|| dialog.clone()))
        },
    );
    cx.simulate_mouse_down(at(156., 28.), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at(206., 28.), LEFT, Modifiers::default());
    cx.run_until_parked_with_frame();
    let before = value.get();
    assert!(before > 0.);
    in_first.set(false);
    shown.set(true);
    cx.redraw();
    assert!(cx.shows(CONFIRM));
    cx.simulate_mouse_move(at(256., 28.), LEFT, Modifiers::default());
    cx.run_until_parked_with_frame();
    assert_eq!(value.get(), before);
}
