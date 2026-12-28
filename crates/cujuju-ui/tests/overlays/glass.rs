use crate::*;
use cujuju_core::glass::{MenuTintKnobs, MenuTintPreset};
use cujuju_ui::{
    glass::{
        GlassBackdrop, GlassMenu, GlassMenuOverrides, GlassStyle, glass_menu, menu_palette,
        menu_tint_section, set_window_blur,
    },
    slider::slider,
};

const HEADER: &str = "glass-menu-header";
const CLOSE: &str = "glass-menu-close";

type Case = (&'static str, fn() -> GlassMenu, bool);

#[gpui::test]
fn the_header_appears_only_when_it_has_something_to_show(cx: &mut TestAppContext) {
    let cases: [Case; 5] = [
        ("nothing", || glass_menu("menu"), false),
        ("empty title", || glass_menu("menu").title(""), false),
        ("title", || glass_menu("menu").title("Filters"), true),
        ("action", || glass_menu("menu").header_action(div()), true),
        ("close", || glass_menu("menu").on_close(|_, _| {}), true),
    ];
    for (name, menu, expected) in cases {
        let mut cx = cx.new_app();
        let (_, _, ref mut cx) = host(&mut cx, |_, _| (), move |_, _, _| menu());
        assert_eq!(cx.shows(HEADER), expected, "{name}");
    }
}

#[gpui::test]
fn a_long_title_leaves_room_for_the_controls(cx: &mut TestAppContext) {
    let log = Log::default();
    let (closed, _, ref mut cx) = host(
        cx,
        |_, _| log.clone(),
        |closed, _, _| {
            let closed = closed.clone();
            place(100., 100., 200., 150.).flex().flex_col().child(
                glass_menu("menu")
                    .title("A title far too long for a menu this narrow to hold")
                    .header_action(div().debug_selector(|| "action".into()).size(px(20.)))
                    .on_close(move |_, _| note(&closed, "closed"))
                    .children((0..20).map(|_| div().h(px(30.)).flex_none()))
                    .footer(div().debug_selector(|| "footer".into()).h(px(20.))),
            )
        },
    );
    let (action, close) = (cx.bounds("action"), cx.bounds(CLOSE));
    assert!(action.right() <= close.left() && close.right() <= px(300.));
    assert!(cx.bounds(HEADER).size.height < px(50.));
    // The body scrolls, so the footer stays in view.
    assert!(cx.bounds("footer").bottom() <= px(250.));
    cx.click_on(CLOSE);
    assert_eq!(taken(&closed), ["closed"]);
}

#[gpui::test]
fn ink_stays_readable_on_light_and_dark_tints(cx: &mut TestAppContext) {
    let (_, _, ref mut cx) = host(cx, |_, _| (), |_, _, _| div());
    cx.update(|window, cx| {
        let ink = |darken: f32, cx: &mut App| {
            let knobs = MenuTintKnobs {
                darken,
                alpha: 100.,
                ..GlassStyle::current(cx).knobs
            };
            let overrides = GlassMenuOverrides::default();
            GlassStyle { knobs, overrides }.apply(cx);
            menu_palette(window, cx).text.l
        };
        assert_eq!(ink(95., cx), 1.);
        let light = cujuju_ui::theme::Theme {
            surface: gpui::rgb(0xffffff),
            ..cujuju_ui::theme::theme(window, cx)
        };
        cx.set_global(light);
        assert_eq!(ink(0., cx), 0.);

        let custom = GlassMenuOverrides {
            text: Some(gpui::red()),
            ..Default::default()
        };
        let knobs = GlassStyle::current(cx).knobs;
        GlassStyle {
            knobs,
            overrides: custom,
        }
        .apply(cx);
        assert_eq!(menu_palette(window, cx).text, gpui::red());
    });
}

#[gpui::test]
fn blur_is_requested_only_where_gpui_can_ask_for_it(cx: &mut TestAppContext) {
    let (_, _, ref mut cx) = host(cx, |_, _| (), |_, _, _| div());
    cx.update(|window, _| {
        assert_eq!(set_window_blur(false, window), GlassBackdrop::Opaque);
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        assert_eq!(set_window_blur(true, window), GlassBackdrop::WindowBlur);
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        assert_eq!(set_window_blur(true, window), GlassBackdrop::Opaque);
    });
}

#[gpui::test]
fn presets_and_sliders_change_the_shared_tint(cx: &mut TestAppContext) {
    let changes = Rc::new(RefCell::new(Vec::<MenuTintKnobs>::new()));
    let (changes, _, ref mut cx) = host(
        cx,
        |_, _| changes.clone(),
        |changes, _, _| {
            let changes = changes.clone();
            div()
                .w(px(400.))
                .child(menu_tint_section(move |knobs, _, _| {
                    changes.borrow_mut().push(knobs)
                }))
        },
    );
    for preset in MenuTintPreset::ALL {
        cx.click_on(preset.name());
        let knobs = cx.update(|_, cx| GlassStyle::current(cx).knobs);
        assert_eq!(knobs, preset.knobs());
        assert_eq!(changes.borrow().last(), Some(&knobs));
    }
}

#[gpui::test]
fn a_slider_follows_presses_drags_and_keys(cx: &mut TestAppContext) {
    let ((value, focus), view, ref mut cx) = host(
        cx,
        |_, cx| (Rc::new(RefCell::new(0.5_f32)), cx.focus_handle()),
        |(value, focus), window, _| {
            let write = value.clone();
            let _ = window;
            place(100., 100., 214., 20.).child(
                slider(
                    "size",
                    "Size",
                    *value.borrow(),
                    0. ..=2.,
                    move |next, window, _| {
                        *write.borrow_mut() = next;
                        window.refresh();
                    },
                )
                .step(0.1)
                .track_focus(focus),
            )
        },
    );
    let _ = view;
    let left = gpui::MouseButton::Left;
    cx.simulate_mouse_down(at(207., 110.), left, Modifiers::default());
    assert_eq!(*value.borrow(), 1.);
    cx.simulate_mouse_move(at(600., 400.), left, Modifiers::default());
    assert_eq!(*value.borrow(), 2.);
    cx.simulate_mouse_up(at(600., 400.), left, Modifiers::default());
    cx.move_to(110., 110.);
    assert_eq!(*value.borrow(), 2.);
    assert!(cx.has_focus(&focus));
    for (key, expected) in [
        ("right", 2.),
        ("left", 1.9),
        ("down", 1.8),
        ("up", 1.9),
        ("home", 0.),
        ("end", 2.),
    ] {
        cx.simulate_keystrokes(key);
        assert_eq!(*value.borrow(), expected, "{key}");
    }
    let tree = cx.accessible();
    assert!(tree.contains("slider") && tree.contains("Size"), "{tree}");
}

#[gpui::test]
fn an_unclipped_menu_still_scrolls_its_body(cx: &mut TestAppContext) {
    let (_, _, ref mut cx) = host(
        cx,
        |_, _| (),
        |_, _, _| {
            place(0., 0., 200., 150.).flex().flex_col().child(
                glass_menu("menu")
                    .overflow_visible()
                    .child(
                        div()
                            .debug_selector(|| "rows".into())
                            .h(px(400.))
                            .flex_none(),
                    )
                    .footer(div().debug_selector(|| "footer".into()).h(px(20.))),
            )
        },
    );
    let top = cx.bounds("rows").top();
    assert!(cx.bounds("footer").bottom() <= px(150.));
    cx.wheel(at(50., 50.), -60.);
    assert_eq!(cx.bounds("rows").top(), top - px(60.));
}

#[gpui::test]
fn slider_uses_thumb_travel_and_stops_a_drag_when_disabled(cx: &mut TestAppContext) {
    use cujuju_ui::slider::SliderStyle;
    use std::cell::Cell;
    let ((disabled, value), _, ref mut cx) = host(
        cx,
        |_, _| (Rc::new(Cell::new(false)), Rc::new(Cell::new(0.))),
        |(disabled, value), _, _| {
            let write = value.clone();
            place(100., 100., 140., 40.).child(
                slider(
                    "zoom",
                    "Zoom",
                    value.get(),
                    0. ..=100.,
                    move |next, w, _| {
                        write.set(next);
                        w.refresh();
                    },
                )
                .with_style(SliderStyle {
                    height: px(40.),
                    thumb_size: px(40.),
                    ..Default::default()
                })
                .value_text(format!("{} percent", value.get()))
                .disabled(disabled.get()),
            )
        },
    );
    let left = gpui::MouseButton::Left;
    cx.simulate_mouse_down(at(145., 130.), left, Modifiers::none());
    assert_eq!(value.get(), 25.);
    assert!(cx.accessible().contains("25 percent"));
    disabled.set(true);
    cx.redraw();
    cx.simulate_mouse_move(at(180., 130.), left, Modifiers::none());
    cx.simulate_mouse_up(at(180., 130.), left, Modifiers::none());
    cx.click_at(190., 110.);
    cx.press("end");
    assert_eq!(value.get(), 25.);
}

#[gpui::test]
fn mixed_slider_previews_commit_once_or_cancel(cx: &mut TestAppContext) {
    use cujuju_ui::slider::{SliderDrag::*, SliderStyle};
    use std::cell::Cell;
    let ((events, disabled), _, ref mut cx) = host(
        cx,
        |_, _| (Rc::new(RefCell::new(Vec::new())), Rc::new(Cell::new(false))),
        |(events, disabled), _, _| {
            let key = events.clone();
            let drag = events.clone();
            place(100., 100., 110., 32.).child(
                slider("width", "Width", 0., 0. ..=96.25, move |value, _, _| {
                    key.borrow_mut().push(Commit(value))
                })
                .mixed(true)
                .exact_max()
                .value_text("Mixed")
                .disabled(disabled.get())
                .with_style(SliderStyle {
                    height: px(32.),
                    thumb_size: px(14.),
                    inset_track: true,
                    ..Default::default()
                })
                .on_drag(move |event, w, _| {
                    drag.borrow_mut().push(event);
                    w.refresh();
                }),
            )
        },
    );
    let tree = cx.accessible();
    assert!(tree.contains("Mixed"), "{tree}");
    let left = gpui::MouseButton::Left;
    cx.simulate_mouse_down(at(107., 110.), left, Modifiers::none());
    cx.simulate_mouse_move(at(155., 110.), left, Modifiers::none());
    cx.simulate_mouse_up(at(203., 110.), left, Modifiers::none());
    assert_eq!(events.take(), [Preview(0.), Preview(48.), Commit(96.25)]);
    cx.press("home");
    assert_eq!(events.take(), [Commit(0.)]);
    cx.press("end");
    assert_eq!(events.take(), [Commit(96.25)]);
    for reason in ["escape", "capture", "disabled"] {
        cx.simulate_mouse_down(at(155., 110.), left, Modifiers::none());
        match reason {
            "escape" => cx.press("escape"),
            "capture" => cx.update(|w, _| w.release_pointer()),
            _ => {
                disabled.set(true);
                cx.redraw();
            }
        }
        cx.simulate_mouse_up(at(203., 110.), left, Modifiers::none());
        assert_eq!(events.take(), [Preview(48.), Cancel], "{reason}");
    }
}

#[gpui::test]
fn default_slider_snaps_pointer_and_end_to_the_same_step(cx: &mut TestAppContext) {
    let (events, _, ref mut cx) = host(
        cx,
        |_, _| Rc::new(RefCell::new(Vec::new())),
        |events, _, _| {
            let events = events.clone();
            place(100., 100., 110., 32.).child(slider(
                "width",
                "Width",
                0.,
                0. ..=96.25,
                move |v, _, _| events.borrow_mut().push(v),
            ))
        },
    );
    cx.click_at(205., 108.);
    cx.press("end");
    assert_eq!(events.take(), [96., 96.]);
}

#[gpui::test]
fn slider_preview_owns_keys_across_focus_moves_and_rejects_locked_presses(cx: &mut TestAppContext) {
    use cujuju_ui::slider::SliderDrag::*;
    use std::cell::Cell;
    let ((events, locked, other, keys), _, ref mut cx) = host(
        cx,
        |_, cx| {
            (
                Rc::new(RefCell::new(Vec::new())),
                Rc::new(Cell::new(false)),
                cx.focus_handle(),
                Log::default(),
            )
        },
        |(events, locked, other, keys), _, _| {
            let drag = events.clone();
            let keys = keys.clone();
            place(100., 100., 112., 32.)
                .on_key_down(move |event, _, _| note(&keys, &event.keystroke.key))
                .child(
                    slider("width", "Width", 0., 0. ..=100., |_, _, _| unreachable!())
                        .can_start_drag(!locked.get())
                        .on_drag(move |event, _, _| drag.borrow_mut().push(event)),
                )
                .child(div().track_focus(other))
        },
    );
    let left = gpui::MouseButton::Left;
    let down = at(156., 108.);
    let end = at(205., 108.);
    cx.simulate_mouse_down(down, left, Modifiers::none());
    cx.press("right");
    cx.move_focus(&other);
    cx.press("up home end escape");
    assert!(taken(&keys).is_empty());
    cx.simulate_mouse_move(end, left, Modifiers::none());
    cx.simulate_mouse_up(end, left, Modifiers::none());
    assert_eq!(events.take(), [Preview(50.), Cancel]);
    cx.press("right");
    assert_eq!(taken(&keys), ["right"]);
    locked.set(true);
    cx.redraw();
    cx.simulate_mouse_down(down, left, Modifiers::none());
    locked.set(false);
    cx.redraw();
    cx.simulate_mouse_move(end, left, Modifiers::none());
    cx.simulate_mouse_up(end, left, Modifiers::none());
    assert!(events.take().is_empty());
}
