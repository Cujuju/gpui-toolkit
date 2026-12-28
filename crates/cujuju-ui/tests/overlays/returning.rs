//! Order, focus and geometry of surfaces that are hidden, shown again or moved.

use crate::*;
use cujuju_ui::{
    alert_dialog::{AlertDialog, AlertDialogOptions, Confirm},
    context_menu::{ContextMenu, ContextMenuOptions, MenuItem},
    popover::{PopoverState, anchored_popover, popover_anchor},
    tooltip::kv_tooltip,
};
use gpui::StyleRefinement;
use std::cell::Cell;

pub type Flag = Rc<Cell<bool>>;

/// Two dialogs, a popover and a menu, each in a part that can be hidden on its own.
#[derive(Clone)]
pub struct Parts {
    pub page: FocusHandle,
    pub first: Entity<AlertDialog>,
    pub second: Entity<AlertDialog>,
    pub popover: Entity<PopoverState>,
    pub field: FocusHandle,
    pub menu: Entity<ContextMenu>,
    pub first_hidden: Flag,
    pub popover_hidden: Flag,
    /// Leaves the field out of the popover's content.
    pub field_removed: Flag,
    pub menu_hidden: Flag,
    pub log: Log,
}

pub fn parts(cx: &mut TestAppContext) -> (Parts, VisualTestContext) {
    let (parts, _, mut visual) = host(
        cx,
        |window, cx| Parts {
            page: cx.focus_handle(),
            first: cx.new(|cx| AlertDialog::new(window, cx)),
            second: cx.new(|cx| AlertDialog::new(window, cx)),
            popover: cx.new(|cx| PopoverState::new(window, cx)),
            field: cx.focus_handle(),
            menu: cx.new(|cx| ContextMenu::new(window, cx)),
            first_hidden: Flag::default(),
            popover_hidden: Flag::default(),
            field_removed: Flag::default(),
            menu_hidden: Flag::default(),
            log: Log::default(),
        },
        |parts, _, _| {
            let keys = parts.log.clone();
            let part = |hidden: &Flag| div().when(hidden.get(), |part| part.hidden());
            let field = div()
                .debug_selector(|| "field".into())
                .size(px(50.))
                .track_focus(&parts.field);
            let field = div()
                .size(px(50.))
                .when(!parts.field_removed.get(), |content| content.child(field));
            let trigger = div().w(px(100.)).h(px(30.));
            div()
                .size_full()
                .track_focus(&parts.page)
                .on_key_down(move |event, _, _| note(&keys, event.keystroke.key.clone()))
                .child(part(&parts.first_hidden).child(parts.first.clone()))
                .child(parts.second.clone())
                .child(
                    part(&parts.popover_hidden)
                        .child(
                            place(20., 20., 100., 30.)
                                .child(popover_anchor(&parts.popover, trigger)),
                        )
                        .child(anchored_popover(&parts.popover, field)),
                )
                .child(part(&parts.menu_hidden).child(parts.menu.clone()))
        },
    );
    let cx = &mut visual;
    cx.move_focus(&parts.page);
    (parts, visual)
}

pub fn set(flag: &Flag, value: bool, cx: &mut VisualTestContext) {
    flag.set(value);
    cx.redraw();
}

pub fn ask(dialog: &Entity<AlertDialog>, log: &Log, cx: &mut VisualTestContext) {
    let log = log.clone();
    let options = AlertDialogOptions::new("Delete layout?").on_confirm(move |_, _| {
        note(&log, "confirmed");
        Confirm::Done
    });
    cx.update(|window, cx| dialog.update(cx, |dialog, cx| dialog.open(options, window, cx)));
    cx.run_until_parked_with_frame();
}

pub fn show(state: &Entity<PopoverState>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
    cx.run_until_parked_with_frame();
}

pub fn dismiss(dialog: &Entity<AlertDialog>, cx: &mut VisualTestContext) {
    cx.press("escape");
    assert!(!is_open(dialog, cx));
}

pub fn is_open(dialog: &Entity<AlertDialog>, cx: &mut VisualTestContext) -> bool {
    dialog.read_with(cx, |dialog, _| dialog.is_open())
}

fn popover_is_open(state: &Entity<PopoverState>, cx: &mut VisualTestContext) -> bool {
    state.read_with(cx, |state, _| state.is_open())
}

/// GPUI does not render the view at all, so only the frames that pass show that it is hidden.
#[gpui::test]
fn a_dialog_that_was_never_drawn_does_not_confirm(cx: &mut TestAppContext) {
    let ((page, dialog, _view), _, ref mut cx) = host(
        cx,
        |window, cx| {
            let dialog = cx.new(|cx| AlertDialog::new(window, cx));
            let drawn = dialog.clone();
            let content: Content = Box::new(move |_, _| drawn.clone().into_any_element());
            (cx.focus_handle(), dialog, cx.new(|_| Host { content }))
        },
        |(page, _, view), _, _| {
            let size = StyleRefinement::default().w(px(200.)).h(px(50.));
            let view = gpui::AnyView::from(view.clone()).cached(size);
            div()
                .size_full()
                .track_focus(page)
                .child(div().hidden().child(view))
        },
    );
    cx.move_focus(&page);
    let log = Log::default();
    ask(&dialog, &log, cx);
    for _ in 0..3 {
        cx.press("tab enter");
        assert!(taken(&log).is_empty() && is_open(&dialog, cx));
        cx.update(|window, cx| window.run_next_frame_callbacks(cx));
        cx.redraw();
    }
    assert!(cx.has_focus(&page));
}

#[gpui::test]
fn many_popovers_with_nested_ones_stay_beneath_a_dialog(cx: &mut TestAppContext) {
    const CHAINS: usize = 24;
    let log = Log::default();
    let presses = log.clone();
    let ((chains, dialog), _, ref mut cx) = host(
        cx,
        |window, cx| {
            let mut chain = || -> [Entity<PopoverState>; 3] {
                std::array::from_fn(|_| cx.new(|cx| PopoverState::new(window, cx)))
            };
            let chains: Rc<Vec<_>> = Rc::new((0..CHAINS).map(|_| chain()).collect());
            (chains, cx.new(|cx| AlertDialog::new(window, cx)))
        },
        move |(chains, dialog), _, _| {
            let presses = &presses;
            div()
                .children(chains.iter().map(|chain| {
                    let content = div().size(px(40.));
                    let nested = chain.iter().rev().fold(content, |content, state| {
                        let presses = presses.clone();
                        let trigger = div().w(px(40.)).h(px(10.));
                        div()
                            .size(px(40.))
                            .on_mouse_down(gpui::MouseButton::Left, move |_, _, _| {
                                note(&presses, "pressed")
                            })
                            .child(popover_anchor(state, trigger))
                            .child(anchored_popover(state, content).veto_dismiss(|_, _, _| true))
                    });
                    place(20., 20., 40., 40.).child(nested)
                }))
                .child(dialog.clone())
        },
    );
    for chain in chains.iter() {
        for state in chain {
            show(state, cx);
        }
    }
    cx.click_at(30., 35.);
    assert!(!taken(&log).is_empty());
    ask(&dialog, &log, cx);
    assert!(cx.shows("alert-dialog-confirm"));
    cx.click_at(30., 35.);
    assert!(taken(&log).is_empty() && is_open(&dialog, cx));
}

#[gpui::test]
fn a_returning_dialog_leaves_unrelated_surfaces_in_place(cx: &mut TestAppContext) {
    let (parts, ref mut cx) = parts(cx);
    ask(&parts.first, &parts.log, cx);
    set(&parts.first_hidden, true, cx);
    set(&parts.popover_hidden, true, cx);
    show(&parts.popover, cx);
    ask(&parts.second, &parts.log, cx);
    set(&parts.first_hidden, false, cx);
    dismiss(&parts.first, cx);
    set(&parts.popover_hidden, false, cx);
    dismiss(&parts.second, cx);
    assert!(popover_is_open(&parts.popover, cx));
    cx.press("escape");
    assert!(!popover_is_open(&parts.popover, cx));
}

#[gpui::test]
fn focus_does_not_return_to_a_dialog_that_was_hidden(cx: &mut TestAppContext) {
    let (parts, ref mut cx) = parts(cx);
    for show_again in [false, true] {
        ask(&parts.first, &parts.log, cx);
        cx.press("tab");
        ask(&parts.second, &parts.log, cx);
        set(&parts.first_hidden, true, cx);
        if show_again {
            set(&parts.first_hidden, false, cx);
            dismiss(&parts.first, cx);
            assert!(!cx.has_focus(&parts.page));
        }
        dismiss(&parts.second, cx);
        assert!(cx.has_focus(&parts.page), "shown again: {show_again}");
        cx.press("enter");
        assert_eq!(taken(&parts.log), ["enter"]);
        cx.update(|window, cx| {
            parts
                .first
                .update(cx, |dialog, cx| dialog.close(window, cx))
        });
        set(&parts.first_hidden, false, cx);
    }
}

/// Also shows the menu again if it is open and hidden.
pub fn open_menu(parts: &Parts, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        parts.menu.update(cx, |menu, cx| {
            let options = ContextMenuOptions::new([MenuItem::new("Copy", |_, _| {}).into()]);
            menu.open(at(200., 200.), options, window, cx);
        });
    });
    cx.run_until_parked_with_frame();
    set(&parts.menu_hidden, false, cx);
}

pub fn close_menu(parts: &Parts, cx: &mut VisualTestContext) {
    cx.update(|window, cx| parts.menu.update(cx, |menu, cx| menu.close(window, cx)));
    cx.run_until_parked_with_frame();
}

#[gpui::test]
fn focus_does_not_return_to_a_field_first_drawn_beneath_a_dialog(cx: &mut TestAppContext) {
    for hidden in [false, true] {
        let mut cx = cx.new_app();
        let (parts, ref mut cx) = parts(&mut cx);
        cx.update(|window, cx| {
            parts.popover.update(cx, |state, cx| state.open(window, cx));
            window.focus(&parts.field, cx);
            let options = AlertDialogOptions::new("Delete layout?");
            parts
                .first
                .update(cx, |dialog, cx| dialog.open(options, window, cx));
        });
        cx.run_until_parked_with_frame();
        assert!(cx.shows("field") && is_open(&parts.first, cx));
        set(&parts.popover_hidden, hidden, cx);
        dismiss(&parts.first, cx);
        assert_eq!(cx.has_focus(&parts.page), hidden);
        assert_eq!(cx.has_focus(&parts.field), !hidden);
    }
}

#[gpui::test]
fn a_menu_returns_focus_into_a_popover_that_was_hidden_meanwhile(cx: &mut TestAppContext) {
    for hides in [false, true] {
        let mut cx = cx.new_app();
        let (parts, ref mut cx) = parts(&mut cx);
        open_menu(&parts, cx);
        set(&parts.menu_hidden, true, cx);
        show(&parts.popover, cx);
        cx.move_focus(&parts.field);
        open_menu(&parts, cx);
        assert!(!cx.has_focus(&parts.field));
        if hides {
            set(&parts.popover_hidden, true, cx);
            set(&parts.popover_hidden, false, cx);
        }
        close_menu(&parts, cx);
        assert!(cx.has_focus(&parts.field), "popover hides: {hides}");
    }
}

#[gpui::test]
fn a_menu_and_a_popover_do_not_return_focus_to_each_other(cx: &mut TestAppContext) {
    for menu_first in [false, true] {
        let mut cx = cx.new_app();
        let (parts, ref mut cx) = parts(&mut cx);
        open_menu(&parts, cx);
        show(&parts.popover, cx);
        cx.move_focus(&parts.field);
        set(&parts.menu_hidden, true, cx);
        assert!(cx.has_focus(&parts.field));
        open_menu(&parts, cx);
        assert!(!cx.has_focus(&parts.field));
        if menu_first {
            close_menu(&parts, cx);
            assert!(cx.has_focus(&parts.field));
        }
        cx.update(|window, cx| {
            parts
                .popover
                .update(cx, |state, cx| state.close(window, cx))
        });
        cx.run_until_parked_with_frame();
        close_menu(&parts, cx);
        assert!(cx.has_focus(&parts.page), "menu first: {menu_first}");
    }
}

#[gpui::test]
fn focus_returns_to_a_popover_that_was_shown_again(cx: &mut TestAppContext) {
    let (parts, ref mut cx) = parts(cx);
    show(&parts.popover, cx);
    cx.move_focus(&parts.field);
    ask(&parts.second, &parts.log, cx);
    set(&parts.popover_hidden, true, cx);
    set(&parts.popover_hidden, false, cx);
    dismiss(&parts.second, cx);
    assert!(cx.has_focus(&parts.field));

    ask(&parts.second, &parts.log, cx);
    set(&parts.popover_hidden, true, cx);
    dismiss(&parts.second, cx);
    assert!(cx.has_focus(&parts.page));
}

#[gpui::test]
fn reopening_a_hidden_menu_leaves_focus_until_it_is_shown(cx: &mut TestAppContext) {
    let (parts, ref mut cx) = parts(cx);
    let open = |name: &'static str, cx: &mut VisualTestContext| {
        let log = parts.log.clone();
        let item = MenuItem::new(name, move |_, _| note(&log, name));
        cx.update(|window, cx| {
            parts.menu.update(cx, |menu, cx| {
                menu.open(
                    at(200., 200.),
                    ContextMenuOptions::new([item.into()]),
                    window,
                    cx,
                );
            })
        });
        cx.run_until_parked_with_frame();
    };
    open("Copy", cx);
    set(&parts.menu_hidden, true, cx);
    open("Paste", cx);
    assert!(cx.has_focus(&parts.page));
    cx.press("a");
    assert_eq!(taken(&parts.log), ["a"]);
    set(&parts.menu_hidden, false, cx);
    assert!(cx.shows("menu-Paste") && !cx.has_focus(&parts.page));
    cx.press("down enter");
    assert!(taken(&parts.log).contains(&"Paste".into()));
    assert!(cx.has_focus(&parts.page));
}

/// The panel is declared outside the part that holds its anchor.
fn split(cached: bool, cx: &mut TestAppContext) -> (Entity<PopoverState>, Flag, VisualTestContext) {
    let ((state, hidden, _), _, visual) = host(
        cx,
        |window, cx| {
            let state = cx.new(|cx| PopoverState::new(window, cx));
            let anchored = state.clone();
            let content: Content = Box::new(move |_, _| {
                let trigger = div().w(px(100.)).h(px(30.));
                popover_anchor(&anchored, trigger).into_any_element()
            });
            (state, Flag::default(), cx.new(|_| Host { content }))
        },
        move |(state, hidden, view), _, _| {
            let panel = div().debug_selector(|| "panel".into()).size(px(50.));
            let view = gpui::AnyView::from(view.clone());
            let size = StyleRefinement::default().w(px(100.)).h(px(30.));
            let view = match cached {
                true => view.cached(size).into_any_element(),
                false => view.into_any_element(),
            };
            div()
                .child(
                    div()
                        .when(hidden.get(), |part| part.hidden())
                        .child(place(200., 200., 100., 30.).child(view)),
                )
                .child(anchored_popover(state, panel))
        },
    );

    (state, hidden, visual)
}

#[gpui::test]
fn a_popover_hides_with_the_part_that_holds_its_anchor(cx: &mut TestAppContext) {
    for cached in [false, true] {
        let mut cx = cx.new_app();
        let (state, hidden, ref mut cx) = split(cached, &mut cx);
        show(&state, cx);
        assert!(cx.shows("panel"));
        // Redrawing only the page reuses a cached anchor, which is still there.
        cx.update(|_, cx| cx.notify(state.entity_id()));
        cx.run_until_parked_with_frame();
        assert!(cx.shows("panel"), "cached: {cached}");
        set(&hidden, true, cx);
        assert!(!cx.shows("panel"), "cached: {cached}");
        set(&hidden, false, cx);
        assert!(cx.shows("panel") && popover_is_open(&state, cx));
    }
}

#[gpui::test]
fn a_press_where_a_clipped_anchor_would_be_is_outside(cx: &mut TestAppContext) {
    // The clipping box ends at 300. Half of the first anchor can be seen, and none of the second.
    for (top, press, closes) in [(85., 295., false), (85., 305., true), (120., 330., true)] {
        let mut cx = cx.new_app();
        let (state, _, ref mut cx) = host(
            &mut cx,
            |window, cx| cx.new(|cx| PopoverState::new(window, cx)),
            move |state, _, _| {
                let trigger = div().w(px(100.)).h(px(30.));
                let clip = place(200., 200., 200., 100.).overflow_hidden();
                let panel = div().size(px(20.));
                div()
                    .child(
                        clip.child(place(0., top, 100., 30.).child(popover_anchor(state, trigger))),
                    )
                    .child(anchored_popover(state, panel).offset(px(50.)))
            },
        );
        show(&state, cx);
        cx.click_at(250., press);
        assert_eq!(!popover_is_open(&state, cx), closes, "press at {press}");
    }
}

#[gpui::test]
fn a_dialog_keeps_focus_in_the_window_it_moved_to(cx: &mut TestAppContext) {
    let (dialog, _, ref mut cx) = host(
        cx,
        |window, cx| cx.new(|cx| AlertDialog::new(window, cx)),
        |_, _, _| div(),
    );
    let moved = dialog.clone();
    let shown = Flag::default();
    let drawn = shown.clone();
    let (page, _, ref mut cx) = host(
        cx,
        |_, cx| cx.focus_handle(),
        move |page, _, _| {
            div()
                .size_full()
                .child(place(0., 0., 50., 50.).track_focus(page))
                .when(drawn.get(), |page| page.child(moved.clone()))
        },
    );
    cx.move_focus(&page);
    set(&shown, true, cx);
    let log = Log::default();
    ask(&dialog, &log, cx);
    cx.move_focus(&page);
    assert!(!cx.has_focus(&page));
    cx.press("tab enter");
    assert_eq!(taken(&log), ["confirmed"]);
    assert!(cx.has_focus(&page));

    // It may also change windows while open.
    set(&shown, false, cx);
    let owner = dialog.clone();
    cx.update(|window, cx| dialog.update(cx, |dialog, cx| dialog.close(window, cx)));
    let third = Flag::default();
    let drawn = third.clone();
    ask(&dialog, &log, cx);
    let (page, _, ref mut cx) = host(
        cx,
        |_, cx| cx.focus_handle(),
        move |page, _, _| {
            div()
                .size_full()
                .child(place(0., 0., 50., 50.).track_focus(page))
                .when(drawn.get(), |page| page.child(owner.clone()))
        },
    );
    cx.move_focus(&page);
    set(&third, true, cx);
    assert!(!cx.has_focus(&page));
    cx.move_focus(&page);
    assert!(!cx.has_focus(&page));
    cx.press("escape");
    assert!(!is_open(&dialog, cx) && cx.has_focus(&page));
}

#[gpui::test]
fn focus_does_not_return_to_a_tooltip_panel_that_closed(cx: &mut TestAppContext) {
    let ((page, copy, dialog), _, ref mut cx) = host(
        cx,
        |window, cx| {
            let dialog = cx.new(|cx| AlertDialog::new(window, cx));
            (cx.focus_handle(), cx.focus_handle(), dialog)
        },
        |(page, copy, dialog), _, _| {
            let button = copy.clone();
            let trigger = div().debug_selector(|| "trigger".into()).size(px(30.));
            let tip = kv_tooltip("tip", [("Bid", "101.2")], trigger)
                .interactive()
                .extra(move |_, _| div().size(px(20.)).track_focus(&button).into_any_element());
            div()
                .size_full()
                .track_focus(page)
                .child(place(100., 100., 30., 30.).child(tip))
                .child(dialog.clone())
        },
    );
    cx.move_focus(&page);
    cx.hover("trigger");
    cx.wait(HINT_DELAY);
    cx.move_focus(&copy);
    ask(&dialog, &Log::default(), cx);
    cx.wait(HINT_DELAY);
    assert!(!cx.shows("kv-tooltip-panel"));
    dismiss(&dialog, cx);
    assert!(cx.has_focus(&page));
}

#[gpui::test]
fn focus_leaves_a_tooltip_panel_that_closes(cx: &mut TestAppContext) {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum End {
        Escape,
        Hidden,
        Removed,
    }
    for end in [End::Escape, End::Hidden, End::Removed] {
        let mut cx = cx.new_app();
        let ended = Flag::default();
        let gone = ended.clone();
        let ((page, copy), _, ref mut cx) = host(
            &mut cx,
            |_, cx| (cx.focus_handle(), cx.focus_handle()),
            move |(page, copy), _, _| {
                let button = copy.clone();
                let trigger = div().debug_selector(|| "trigger".into()).size(px(30.));
                let tip = kv_tooltip("tip", [("Bid", "101.2")], trigger)
                    .interactive()
                    .extra(move |_, _| div().size(px(20.)).track_focus(&button).into_any_element());
                let part = place(100., 100., 30., 30.)
                    .when(gone.get() && end == End::Hidden, |part| part.hidden())
                    .when(!gone.get() || end != End::Removed, |part| part.child(tip));
                div().size_full().track_focus(page).child(part)
            },
        );
        cx.move_focus(&page);
        cx.hover("trigger");
        cx.wait(HINT_DELAY);
        assert!(cx.shows("kv-tooltip-panel"));
        cx.move_focus(&copy);
        assert!(cx.has_focus(&copy) && cx.shows("kv-tooltip-panel"));
        if end == End::Escape {
            cx.press("escape");
        } else {
            set(&ended, true, cx);
        }
        assert!(!cx.shows("kv-tooltip-panel"), "{end:?}");
        assert!(cx.has_focus(&page), "{end:?}");
    }
}

#[gpui::test]
fn closing_a_tooltip_leaves_focus_elsewhere_alone(cx: &mut TestAppContext) {
    let ((page, other), _, ref mut cx) = host(
        cx,
        |_, cx| (cx.focus_handle(), cx.focus_handle()),
        |(page, other), _, _| {
            let trigger = div().debug_selector(|| "trigger".into()).size(px(30.));
            let tip = kv_tooltip("tip", [("Bid", "101.2")], trigger).interactive();
            div()
                .size_full()
                .track_focus(page)
                .child(place(100., 100., 30., 30.).child(tip))
                .child(place(300., 300., 30., 30.).track_focus(other))
        },
    );
    cx.move_focus(&page);
    cx.hover("trigger");
    cx.wait(HINT_DELAY);
    cx.move_focus(&other);
    cx.press("escape");
    assert!(!cx.shows("kv-tooltip-panel") && cx.has_focus(&other));
}

#[gpui::test]
fn popovers_stay_open_in_a_hidden_part(cx: &mut TestAppContext) {
    for cached in [false, true] {
        let mut cx = cx.new_app();
        let ((outer, inner, hidden, _), _, ref mut cx) = host(
            &mut cx,
            |window, cx| {
                let outer = cx.new(|cx| PopoverState::new(window, cx));
                let inner = cx.new(|cx| PopoverState::new(window, cx));
                let drawn = (outer.clone(), inner.clone());
                let content: Content = Box::new(move |_, _| {
                    let trigger = || div().w(px(100.)).h(px(30.));
                    let field = div().debug_selector(|| "inner".into()).size(px(50.));
                    let nested = div()
                        .child(popover_anchor(&drawn.1, trigger()))
                        .child(anchored_popover(&drawn.1, field));
                    div()
                        .child(popover_anchor(&drawn.0, trigger()))
                        .child(anchored_popover(&drawn.0, nested))
                        .into_any_element()
                });
                (outer, inner, Flag::default(), cx.new(|_| Host { content }))
            },
            move |(_, _, hidden, view), _, _| {
                let view = gpui::AnyView::from(view.clone());
                let size = StyleRefinement::default().w(px(100.)).h(px(30.));
                let view = match cached {
                    true => view.cached(size).into_any_element(),
                    false => view.into_any_element(),
                };
                div().child(
                    div()
                        .when(hidden.get(), |part| part.hidden())
                        .child(place(200., 200., 100., 30.).child(view)),
                )
            },
        );
        show(&outer, cx);
        show(&inner, cx);
        assert!(cx.shows("inner"));
        set(&hidden, true, cx);
        assert!(!cx.shows("inner"));
        assert!(popover_is_open(&outer, cx) && popover_is_open(&inner, cx));
        set(&hidden, false, cx);
        assert!(cx.shows("inner"), "cached: {cached}");
        cx.press("escape");
        assert!(popover_is_open(&outer, cx) && !popover_is_open(&inner, cx));
    }
}

/// The panel is drawn by a cached view of its own, which does not see the anchor move.
#[gpui::test]
fn a_cached_panel_follows_its_anchor(cx: &mut TestAppContext) {
    let ((state, top, _), page, ref mut cx) =
        host(
            cx,
            |window, cx| {
                let state = cx.new(|cx| PopoverState::new(window, cx));
                let drawn = state.clone();
                let content: Content = Box::new(move |_, _| {
                    let panel = div().debug_selector(|| "panel".into()).size(px(50.));
                    anchored_popover(&drawn, panel).into_any_element()
                });
                let top = Rc::new(Cell::new(10.));
                (state, top, cx.new(|_| Host { content }))
            },
            |(state, top, view), _, _| {
                let trigger = div().w(px(100.)).h(px(30.));
                let clip = place(200., 200., 200., 100.).overflow_hidden();
                let size = StyleRefinement::default().w(px(10.)).h(px(10.));
                div()
                    .child(clip.child(
                        place(0., top.get(), 100., 30.).child(popover_anchor(state, trigger)),
                    ))
                    .child(gpui::AnyView::from(view.clone()).cached(size))
            },
        );
    show(&state, cx);
    let start = cx.bounds("panel").origin;
    let move_to = |to: f32, cx: &mut VisualTestContext| {
        top.set(to);
        page.update(cx, |_, cx| cx.notify());
        cx.settle();
    };
    move_to(30., cx);
    assert_eq!(cx.bounds("panel").origin, start + at(0., 20.));
    move_to(120., cx);
    assert!(!cx.shows("panel") && !state.read_with(cx, |state, _| state.is_shown()));
    move_to(10., cx);
    assert_eq!(cx.bounds("panel").origin, start);
}

/// A window that draws `dialog` while the flag is set, with a page that can hold focus.
fn window_for(
    dialog: &Entity<AlertDialog>,
    shown: bool,
    cx: &mut TestAppContext,
) -> (FocusHandle, Flag, VisualTestContext) {
    let dialog = dialog.clone();
    let flag = Flag::default();
    let drawn = flag.clone();
    let (page, _, mut visual) = host(
        cx,
        |_, cx| cx.focus_handle(),
        move |page, _, _| {
            div()
                .size_full()
                .track_focus(page)
                .when(drawn.get(), |page| page.child(dialog.clone()))
        },
    );
    let cx = &mut visual;
    cx.move_focus(&page);
    set(&flag, shown, cx);
    (page, flag, visual)
}

#[gpui::test]
fn a_pending_dialog_settles_in_the_window_it_moved_to(cx: &mut TestAppContext) {
    for close_source in [false, true] {
        for fails in [false, true] {
            let mut cx = cx.new_app();
            let dialog = cx
                .add_empty_window()
                .update(|window, cx| cx.new(|cx| AlertDialog::new(window, cx)));
            let (_, shown_in_source, ref mut source) = window_for(&dialog, true, &mut cx);
            let options = AlertDialogOptions::new("Delete layout?").on_confirm(move |_, cx| {
                let timer = cx.background_executor().timer(Duration::from_millis(500));
                Confirm::Pending(cx.spawn(async move |_| {
                    timer.await;
                    if fails { Err("Busy".into()) } else { Ok(()) }
                }))
            });
            source.update(|window, cx| {
                dialog.update(cx, |dialog, cx| dialog.open(options, window, cx))
            });
            source.run_until_parked_with_frame();
            source.press("tab enter");
            let mut source = source.clone();
            let mut other = source.clone();
            shown_in_source.set(false);
            let (page, _, ref mut cx) = window_for(&dialog, true, &mut other);
            if close_source {
                source.update(|window, _| window.remove_window());
            }
            cx.wait(500);
            assert_eq!(is_open(&dialog, cx), fails);
            assert!(!dialog.read_with(cx, |dialog, _| dialog.is_pending()));
            if fails {
                cx.press("escape");
            }
            assert!(!is_open(&dialog, cx) && cx.has_focus(&page));
        }
    }
}

#[gpui::test]
fn a_reopened_dialog_forgets_where_an_earlier_opening_returned_focus(cx: &mut TestAppContext) {
    let (parts, ref mut cx) = parts(cx);
    show(&parts.popover, cx);
    cx.move_focus(&parts.field);
    ask(&parts.second, &parts.log, cx);
    set(&parts.popover_hidden, true, cx);
    dismiss(&parts.second, cx);
    assert!(cx.has_focus(&parts.page));
    ask(&parts.second, &parts.log, cx);
    set(&parts.popover_hidden, false, cx);
    dismiss(&parts.second, cx);
    assert!(cx.has_focus(&parts.page));
}

#[gpui::test]
fn moving_a_dialog_returns_focus_in_the_window_it_left(cx: &mut TestAppContext) {
    let dialog = cx
        .add_empty_window()
        .update(|window, cx| cx.new(|cx| AlertDialog::new(window, cx)));
    let (source_page, in_source, ref mut source) = window_for(&dialog, true, cx);
    ask(&dialog, &Log::default(), source);
    assert!(!source.has_focus(&source_page));
    let mut source = source.clone();
    let mut other = source.clone();
    in_source.set(false);
    let (page, _, ref mut cx) = window_for(&dialog, true, &mut other);
    assert!(!cx.has_focus(&page) && is_open(&dialog, cx));
    assert!(source.has_focus(&source_page));
    cx.press("escape");
    assert!(cx.has_focus(&page) && source.has_focus(&source_page));
}

#[gpui::test]
fn a_collapsed_clipping_box_hides_a_popover(cx: &mut TestAppContext) {
    // An anchor without a size only marks a place, so it stays.
    for (height, anchor, shown) in [(0., 30., false), (0., 0., true), (1., 30., true)] {
        let mut cx = cx.new_app();
        let (state, _, ref mut cx) =
            host(
                &mut cx,
                |window, cx| cx.new(|cx| PopoverState::new(window, cx)),
                move |state, _, _| {
                    let trigger = div().w(px(100.)).h(px(anchor));
                    let panel = div().debug_selector(|| "panel".into()).size(px(20.));
                    let top = if anchor == 0. { 0. } else { -10. };
                    let clip = place(200., 200., 200., height).overflow_hidden();
                    div()
                        .child(clip.child(
                            place(0., top, 100., anchor).child(popover_anchor(state, trigger)),
                        ))
                        .child(anchored_popover(state, panel))
                },
            );
        show(&state, cx);
        assert_eq!(cx.shows("panel"), shown, "box {height}, anchor {anchor}");
    }
}
