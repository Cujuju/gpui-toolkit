use crate::*;
use cujuju_ui::alert_dialog::{AlertDialog, AlertDialogOptions};
use cujuju_ui::popover::{
    AnchoredPopover, DismissReason, Placement, PopoverState, anchored_popover, popover_anchor,
};

type State = Entity<PopoverState>;

fn target() -> gpui::Div {
    div().w(px(100.)).h(px(30.))
}

fn state(window: &mut Window, cx: &mut App) -> State {
    cx.new(|cx| PopoverState::new(window, cx))
}

fn open(state: &State, cx: &mut VisualTestContext) {
    cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
    cx.run_until_parked_with_frame();
}

fn is_open(state: &State, cx: &mut VisualTestContext) -> bool {
    state.read_with(cx, |state, _| state.is_open())
}

fn is_shown(state: &State, cx: &mut VisualTestContext) -> bool {
    state.read_with(cx, |state, _| state.is_shown())
}

fn panel(name: &'static str, width: f32, height: f32) -> gpui::Div {
    div()
        .debug_selector(move || name.into())
        .w(px(width))
        .h(px(height))
}

/// A 180 by 120 panel anchored to (300, 200)-(400, 230), or to the given place.
fn single(
    cx: &mut TestAppContext,
    anchor: (f32, f32),
    configure: impl Fn(AnchoredPopover) -> AnchoredPopover + 'static,
) -> (State, VisualTestContext) {
    let (state, _, mut visual) = host(cx, state, move |state, _, _| {
        div()
            .child(place(anchor.0, anchor.1, 100., 30.).child(popover_anchor(state, target())))
            .child(configure(anchored_popover(
                state,
                panel("panel", 180., 120.),
            )))
    });
    let cx = &mut visual;
    open(&state, cx);
    (state, visual)
}

#[gpui::test]
fn every_placement_is_drawn_where_it_should_be(cx: &mut TestAppContext) {
    use Placement::*;
    let expected = [
        (BelowStart, (300., 234.)),
        (BelowEnd, (220., 234.)),
        (AboveStart, (300., 76.)),
        (AboveEnd, (220., 76.)),
        (RightStart, (404., 200.)),
        (RightEnd, (404., 110.)),
        (LeftStart, (116., 200.)),
        (LeftEnd, (116., 110.)),
    ];
    for (placement, (left, top)) in expected {
        let mut cx = cx.new_app();
        let (_, ref mut cx) = single(&mut cx, (300., 200.), move |it| it.placement(placement));
        assert_eq!(
            corners(cx.bounds("panel")),
            (left, top, left + 180., top + 120.),
            "{placement:?}"
        );
    }
}

#[gpui::test]
fn stays_inside_a_window_that_shrinks(cx: &mut TestAppContext) {
    let (_, ref mut cx) = single(cx, (690., 100.), |it| it);
    let margin = 800. - corners(cx.bounds("panel")).2;
    assert!(margin >= 4., "{margin}");
    cx.simulate_resize(size(px(760.), px(240.)));
    cx.run_until_parked_with_frame();
    let (_, _, right, bottom) = corners(cx.bounds("panel"));
    assert_eq!((right, bottom), (760. - margin, 240. - margin));
}

#[gpui::test]
fn repositions_when_its_content_grows(cx: &mut TestAppContext) {
    let ((state, height), view, ref mut cx) = host(
        cx,
        |window, cx| (state(window, cx), Rc::new(RefCell::new(100.))),
        |(state, height), _, _| {
            let content = panel("panel", 180., *height.borrow());
            div()
                .child(place(300., 400., 100., 30.).child(popover_anchor(state, target())))
                .child(anchored_popover(state, content))
        },
    );
    open(&state, cx);
    assert_eq!(cx.bounds("panel").top(), px(434.));
    *height.borrow_mut() = 300.;
    view.update(cx, |_, cx| cx.notify());
    cx.run_until_parked_with_frame();
    let (_, top, _, bottom) = corners(cx.bounds("panel"));
    assert_eq!(bottom - top, 300.);
    assert!(bottom <= 596., "{bottom}");
}

#[gpui::test]
fn only_presses_outside_the_panel_and_anchor_dismiss(cx: &mut TestAppContext) {
    let log = Log::default();
    let reasons = log.clone();
    let (state, ref mut cx) = single(cx, (300., 200.), move |it| {
        let reasons = reasons.clone();
        it.on_dismiss(move |reason, _, _| {
            note(
                &reasons,
                match reason {
                    DismissReason::Escape => "escape",
                    DismissReason::OutsidePress(_) => "press",
                },
            )
        })
    });
    cx.click_on("panel");
    assert!(is_open(&state, cx));
    cx.click_at(350., 215.);
    assert!(is_open(&state, cx));
    cx.click_at(600., 500.);
    assert!(!is_open(&state, cx) && !cx.shows("panel"));
    assert_eq!(taken(&log), ["press"]);

    cx.click_at(600., 500.);
    cx.simulate_keystrokes("escape");
    assert!(taken(&log).is_empty());
    open(&state, cx);
    cx.simulate_keystrokes("escape");
    assert_eq!(taken(&log), ["escape"]);
}

#[gpui::test]
fn a_veto_keeps_it_open(cx: &mut TestAppContext) {
    let (state, ref mut cx) = single(cx, (300., 200.), |it| {
        it.veto_dismiss(|reason, _, _| match reason {
            DismissReason::OutsidePress(position) => position.x < px(100.),
            DismissReason::Escape => false,
        })
    });
    cx.click_at(50., 50.);
    assert!(is_open(&state, cx));
    cx.click_at(600., 50.);
    assert!(!is_open(&state, cx));
}

#[gpui::test]
fn content_can_keep_escape_for_itself(cx: &mut TestAppContext) {
    let ((state, editor, claims), _, ref mut cx) = host(
        cx,
        |window, cx| {
            (
                state(window, cx),
                cx.focus_handle(),
                Rc::new(RefCell::new(true)),
            )
        },
        |(state, editor, claims), _, _| {
            let claims = claims.clone();
            let content =
                panel("panel", 180., 120.)
                    .track_focus(editor)
                    .on_key_down(move |event, _, cx| {
                        if event.keystroke.key == "escape" && claims.replace(false) {
                            cx.stop_propagation();
                        }
                    });
            div()
                .child(place(300., 200., 100., 30.).child(popover_anchor(state, target())))
                .child(anchored_popover(state, content))
        },
    );
    open(&state, cx);
    cx.move_focus(&editor);
    cx.simulate_keystrokes("escape");
    assert!(is_open(&state, cx) && !*claims.borrow());
    cx.simulate_keystrokes("escape");
    assert!(!is_open(&state, cx));
}

#[gpui::test]
fn an_anchor_field_can_keep_escape_for_itself(cx: &mut TestAppContext) {
    let ((state, field, claims), _, ref mut cx) = host(
        cx,
        |window, cx| {
            (
                state(window, cx),
                cx.focus_handle(),
                Rc::new(RefCell::new(true)),
            )
        },
        |(state, field, claims), _, _| {
            let claims = claims.clone();
            let trigger = div()
                .size_full()
                .track_focus(field)
                .on_key_down(move |_, _, cx| {
                    if claims.replace(false) {
                        cx.stop_propagation();
                    }
                });
            div()
                .child(place(300., 200., 100., 30.).child(popover_anchor(state, trigger)))
                .child(anchored_popover(state, panel("panel", 180., 120.)))
        },
    );
    cx.move_focus(&field);
    open(&state, cx);
    cx.simulate_keystrokes("escape");
    assert!(is_open(&state, cx) && !*claims.borrow());
    cx.simulate_keystrokes("escape");
    assert!(!is_open(&state, cx));
}

/// `inner` opens from inside `outer`. `sibling` is separate.
fn nested(cx: &mut TestAppContext) -> ((State, State, State), Entity<Host>, VisualTestContext) {
    host(
        cx,
        |window, cx| (state(window, cx), state(window, cx), state(window, cx)),
        |(outer, inner, sibling), _, _| {
            let content = panel("outer", 180., 120.)
                .child(popover_anchor(inner, div().size(px(30.))))
                .child(
                    anchored_popover(inner, panel("inner", 180., 120.))
                        .placement(Placement::RightStart),
                );
            div()
                .child(place(100., 100., 50., 30.).child(popover_anchor(sibling, target())))
                .child(anchored_popover(sibling, panel("sibling", 50., 50.)))
                .child(place(300., 200., 100., 30.).child(popover_anchor(outer, target())))
                .child(anchored_popover(outer, content))
        },
    )
}

#[gpui::test]
fn nested_popovers_belong_to_the_one_they_open_from(cx: &mut TestAppContext) {
    let ((outer, inner, _), _, ref mut cx) = nested(cx);
    open(&outer, cx);
    open(&inner, cx);
    // Part of the inner panel lies outside the outer one.
    let far = cx.bounds("inner").bottom_right() - at(5., 5.);
    assert!(!cx.bounds("outer").contains(&far));
    cx.click_at(far.x.into(), far.y.into());
    assert!(is_open(&outer, cx) && is_open(&inner, cx));

    cx.click_at(310., 330.);
    assert!(is_open(&outer, cx) && !is_open(&inner, cx));

    open(&inner, cx);
    cx.simulate_keystrokes("escape");
    assert!(is_open(&outer, cx) && !is_open(&inner, cx));
    cx.simulate_keystrokes("escape");
    assert!(!is_open(&outer, cx));

    open(&outer, cx);
    open(&inner, cx);
    cx.click_at(600., 500.);
    assert!(!is_open(&outer, cx) && !is_open(&inner, cx));
}

#[gpui::test]
fn a_press_in_a_sibling_dismisses(cx: &mut TestAppContext) {
    let ((outer, _, sibling), _, ref mut cx) = nested(cx);
    open(&outer, cx);
    open(&sibling, cx);
    cx.click_on("sibling");
    assert!(!is_open(&outer, cx) && is_open(&sibling, cx));
}

#[gpui::test]
fn escape_follows_opening_order_rather_than_tree_order(cx: &mut TestAppContext) {
    let ((outer, _, sibling), _, ref mut cx) = nested(cx);
    open(&outer, cx);
    open(&sibling, cx);
    cx.simulate_keystrokes("escape");
    assert!(is_open(&outer, cx) && !is_open(&sibling, cx));
}

#[gpui::test]
fn escape_follows_opening_order_within_one_update(cx: &mut TestAppContext) {
    // `sibling` is drawn first but opened last, before either has been drawn.
    let ((outer, _, sibling), _, ref mut cx) = nested(cx);
    cx.update(|window, cx| {
        outer.update(cx, |state, cx| state.open(window, cx));
        sibling.update(cx, |state, cx| state.open(window, cx));
    });
    cx.run_until_parked_with_frame();
    cx.simulate_keystrokes("escape");
    assert!(is_open(&outer, cx) && !is_open(&sibling, cx));
}

#[gpui::test]
fn closing_a_popover_closes_what_was_opened_from_it(cx: &mut TestAppContext) {
    let ((outer, inner, sibling), _, ref mut cx) = nested(cx);
    for state in [&sibling, &outer, &inner] {
        open(state, cx);
    }
    cx.update(|window, cx| outer.update(cx, |state, cx| state.close(window, cx)));
    cx.run_until_parked_with_frame();
    assert!(!is_open(&outer, cx) && !is_open(&inner, cx) && is_open(&sibling, cx));
    // The closed child holds no Escape, and the parent reopens without it.
    open(&outer, cx);
    assert!(!cx.shows("inner"));
    cx.simulate_keystrokes("escape");
    assert!(!is_open(&outer, cx) && is_open(&sibling, cx));
}

#[gpui::test]
fn reopening_at_once_starts_without_the_nested_popover(cx: &mut TestAppContext) {
    let ((outer, inner, _), _, ref mut cx) = nested(cx);
    open(&outer, cx);
    open(&inner, cx);
    cx.update(|window, cx| {
        outer.update(cx, |state, cx| {
            state.close(window, cx);
            state.open(window, cx);
        })
    });
    cx.run_until_parked_with_frame();
    assert!(is_open(&outer, cx) && !is_open(&inner, cx));
}

/// `child` is drawn beside its parent, vetoes every dismissal and reports the others.
#[allow(clippy::type_complexity)]
fn separate_child(
    cx: &mut TestAppContext,
) -> (
    (Rc<RefCell<Option<State>>>, State, FocusHandle, FocusHandle),
    Entity<Host>,
    VisualTestContext,
) {
    host(
        cx,
        |window, cx| {
            let parent = Rc::new(RefCell::new(Some(state(window, cx))));
            let handles = (cx.focus_handle(), cx.focus_handle());
            (parent, state(window, cx), handles.0, handles.1)
        },
        |(parent, child, page, field), _, _| {
            let parent = parent.borrow().clone();
            div()
                .child(place(600., 20., 50., 30.).track_focus(page))
                .children(parent.as_ref().map(|parent| {
                    place(100., 100., 100., 30.).child(popover_anchor(parent, target()))
                }))
                .children(
                    parent
                        .as_ref()
                        .map(|parent| anchored_popover(parent, panel("parent", 180., 120.))),
                )
                .child(place(400., 100., 100., 30.).child(popover_anchor(child, target())))
                .children(parent.as_ref().map(|parent| {
                    anchored_popover(child, panel("child", 100., 100.).track_focus(field))
                        .parent(parent)
                        .veto_dismiss(|_, _, _| true)
                }))
        },
    )
}

#[gpui::test]
fn a_child_drawn_elsewhere_closes_with_its_parent(cx: &mut TestAppContext) {
    let ((slot, child, page, field), _, ref mut cx) = separate_child(cx);
    let parent = slot.borrow().clone().unwrap();
    cx.move_focus(&page);
    open(&parent, cx);
    open(&child, cx);
    cx.move_focus(&field);
    cx.click_on("child");
    assert!(is_open(&parent, cx) && is_open(&child, cx));
    // The child refuses to be dismissed, but it cannot stay without its parent.
    cx.click_at(600., 500.);
    assert!(!is_open(&parent, cx) && !is_open(&child, cx));
    assert!(cx.has_focus(&page));
}

#[gpui::test]
fn removing_an_open_popover_closes_its_child(cx: &mut TestAppContext) {
    let ((slot, child, ..), _, ref mut cx) = separate_child(cx);
    let parent = slot.borrow().clone().unwrap();
    open(&parent, cx);
    open(&child, cx);
    drop(parent);
    slot.borrow_mut().take();
    cx.redraw();
    cx.redraw();
    assert!(!is_open(&child, cx) && !cx.shows("child"));
}

#[gpui::test]
fn focus_returns_unless_the_user_moved_it(cx: &mut TestAppContext) {
    let ((state, trigger, field, other), _, ref mut cx) = host(
        cx,
        |window, cx| {
            (
                state(window, cx),
                cx.focus_handle(),
                cx.focus_handle(),
                cx.focus_handle(),
            )
        },
        |(state, trigger, field, other), _, _| {
            let shown = field.clone();
            let content = panel("panel", 180., 120.).child(target().track_focus(field));
            div()
                .child(
                    place(300., 200., 100., 30.)
                        .child(popover_anchor(state, target().track_focus(trigger))),
                )
                .child(place(600., 500., 50., 50.).track_focus(other))
                .child(
                    anchored_popover(state, content)
                        .on_shown(move |window, cx| window.focus(&shown, cx)),
                )
        },
    );
    cx.move_focus(&trigger);
    open(&state, cx);
    assert!(cx.has_focus(&field));
    cx.simulate_keystrokes("escape");
    assert!(cx.has_focus(&trigger));

    open(&state, cx);
    cx.move_focus(&other);
    cx.simulate_keystrokes("escape");
    assert!(!is_open(&state, cx) && cx.has_focus(&other));
}

#[gpui::test]
fn on_shown_runs_once_for_each_opening(cx: &mut TestAppContext) {
    let log = Log::default();
    let shown = log.clone();
    let (state, ref mut cx) = single(cx, (300., 200.), move |it| {
        let shown = shown.clone();
        it.on_shown(move |_, _| note(&shown, "shown"))
    });
    cx.redraw();
    assert_eq!(taken(&log), ["shown"]);
    cx.simulate_keystrokes("escape");
    open(&state, cx);
    assert_eq!(taken(&log), ["shown"]);
    cx.update(|window, cx| {
        state.update(cx, |state, cx| {
            state.close(window, cx);
            state.open(window, cx);
            state.close(window, cx);
        })
    });
    cx.run_until_parked_with_frame();
    assert!(taken(&log).is_empty());
}

#[gpui::test]
fn hides_with_its_nested_popover_while_the_anchor_is_clipped(cx: &mut TestAppContext) {
    let ((outer, inner, dialog), _, ref mut cx) = host(
        cx,
        |window, cx| {
            let dialog = cx.new(|cx| AlertDialog::new(window, cx));
            (state(window, cx), state(window, cx), dialog)
        },
        |(outer, inner, dialog), _, _| {
            let content = panel("outer", 180., 50.)
                .child(popover_anchor(inner, div().size(px(30.))))
                .child(
                    anchored_popover(inner, panel("inner", 100., 50.))
                        .placement(Placement::RightStart),
                );
            div()
                .child(
                    place(100., 100., 200., 100.)
                        .id("list")
                        .overflow_y_scroll()
                        .child(
                            div()
                                .h(px(30.))
                                .child(popover_anchor(outer, div().w_full().h(px(30.)))),
                        )
                        .child(div().h(px(500.))),
                )
                .child(anchored_popover(outer, content))
                .child(dialog.clone())
        },
    );
    open(&outer, cx);
    open(&inner, cx);
    let start = cx.bounds("outer").origin;
    cx.wheel(at(290., 195.), -20.);
    assert_eq!(cx.bounds("outer").origin, start - at(0., 20.));
    cx.wheel(at(290., 195.), -40.);
    assert!(!cx.shows("outer") && !cx.shows("inner"));
    assert!(is_open(&outer, cx) && !is_shown(&outer, cx));
    assert!(is_open(&inner, cx) && !is_shown(&inner, cx));
    cx.wheel(at(290., 195.), 60.);
    assert_eq!(cx.bounds("outer").origin, start);
    assert!(is_shown(&outer, cx) && is_shown(&inner, cx));

    cx.wheel(at(290., 195.), -60.);
    // A dialog does not wait for panels that are out of view.
    cx.update(|window, cx| {
        dialog.update(cx, |dialog, cx| {
            dialog.open(AlertDialogOptions::new("Delete?"), window, cx);
        });
    });
    cx.run_until_parked_with_frame();
    assert!(cx.shows("alert-dialog"));
    cx.press("escape");
    assert!(is_open(&inner, cx) && !cx.shows("alert-dialog"));

    // A hidden panel must not count a press where it used to be as its own.
    let old = start + at(5., 5.);
    cx.click_at(old.x.into(), old.y.into());
    assert!(!is_open(&outer, cx));
}

#[gpui::test]
fn ignores_a_press_inside_a_dialog_above_it(cx: &mut TestAppContext) {
    let ((state, dialog), _, ref mut cx) = host(
        cx,
        |window, cx| (state(window, cx), cx.new(|cx| AlertDialog::new(window, cx))),
        |(state, dialog), _, _| {
            div()
                .child(place(300., 200., 100., 30.).child(popover_anchor(state, target())))
                .child(anchored_popover(state, panel("panel", 180., 120.)))
                .child(dialog.clone())
        },
    );
    open(&state, cx);
    cx.update(|window, cx| {
        dialog.update(cx, |dialog, cx| {
            dialog.open(AlertDialogOptions::new("Delete?"), window, cx)
        })
    });
    cx.run_until_parked_with_frame();
    cx.click_at(20., 20.);
    assert!(is_open(&state, cx));
    cx.simulate_keystrokes("escape");
    assert!(is_open(&state, cx) && !dialog.read_with(cx, |dialog, _| dialog.is_open()));
    cx.simulate_keystrokes("escape");
    assert!(!is_open(&state, cx));
}

struct Card(State);

impl Render for Card {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .child(popover_anchor(&self.0, target()))
            .child(anchored_popover(&self.0, panel("panel", 180., 120.)))
    }
}

#[gpui::test]
fn opens_and_closes_inside_a_cached_view(cx: &mut TestAppContext) {
    let ((state, _), _, ref mut cx) = host(
        cx,
        |window, cx| {
            let state = state(window, cx);
            (state.clone(), cx.new(|_| Card(state)))
        },
        |(_, card), _, _| {
            let size = gpui::StyleRefinement::default().w(px(200.)).h(px(50.));
            gpui::AnyView::from(card.clone()).cached(size)
        },
    );
    open(&state, cx);
    assert!(cx.shows("panel"));
    cx.update(|window, cx| state.update(cx, |state, cx| state.close(window, cx)));
    cx.run_until_parked_with_frame();
    assert!(!cx.shows("panel"));
}

#[gpui::test]
fn hides_when_its_anchor_is_removed(cx: &mut TestAppContext) {
    let ((state, row), _, ref mut cx) = host(
        cx,
        |window, cx| (state(window, cx), Rc::new(std::cell::Cell::new(true))),
        |(state, row), _, _| {
            div()
                .when(row.get(), |list| {
                    list.child(place(100., 100., 100., 30.).child(popover_anchor(state, target())))
                })
                .child(anchored_popover(state, panel("panel", 180., 120.)))
        },
    );
    open(&state, cx);
    assert!(cx.shows("panel"));
    row.set(false);
    cx.redraw();
    assert!(!cx.shows("panel") && !is_shown(&state, cx));
    row.set(true);
    cx.redraw();
    assert!(cx.shows("panel"));
}

/// Two nested popovers that report presses, drawn by a view of their own.
struct Nest {
    outer: State,
    inner: State,
    log: Log,
}

impl Render for Nest {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let log = self.log.clone();
        let inner = panel("inner", 100., 60.)
            .on_mouse_down(gpui::MouseButton::Left, move |_, _, _| note(&log, "inner"));
        div()
            .child(popover_anchor(&self.outer, target()))
            .child(anchored_popover(
                &self.outer,
                panel("outer", 180., 120.)
                    .child(popover_anchor(&self.inner, target()))
                    .child(anchored_popover(&self.inner, inner)),
            ))
    }
}

#[gpui::test]
fn a_dialog_covers_popovers_in_a_cached_view(cx: &mut TestAppContext) {
    let log = Log::default();
    let presses = log.clone();
    let ((outer, inner, _, dialog), _, ref mut cx) = host(
        cx,
        |window, cx| {
            let (outer, inner) = (state(window, cx), state(window, cx));
            let nest = Nest {
                outer: outer.clone(),
                inner: inner.clone(),
                log: presses,
            };
            let dialog = cx.new(|cx| AlertDialog::new(window, cx));
            (outer, inner, cx.new(|_| nest), dialog)
        },
        |(_, _, nest, dialog), _, _| {
            let size = gpui::StyleRefinement::default().w(px(200.)).h(px(50.));
            div()
                .size_full()
                .child(gpui::AnyView::from(nest.clone()).cached(size))
                .child(dialog.clone())
        },
    );
    open(&outer, cx);
    open(&inner, cx);
    cx.click_on("inner");
    assert_eq!(taken(&log), ["inner"]);
    cx.update(|window, cx| {
        let options = AlertDialogOptions::new("Delete?");
        dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
    });
    cx.run_until_parked_with_frame();
    let spot = cx.bounds("inner").center();
    for _ in 0..3 {
        cx.click_at(spot.x.into(), spot.y.into());
        assert!(taken(&log).is_empty());
        // Only the dialog redraws, so GPUI reuses the other view.
        dialog.update(cx, |_, cx| cx.notify());
        cx.run_until_parked_with_frame();
    }
}
