use super::*;
use crate::controls::ScrollArea;
use gpui::{Axis, ScrollHandle, point};

#[gpui::test]
fn horizontal_scroll_area_pages_and_drags_beyond_the_track(cx: &mut TestAppContext) {
    let scroll = ScrollHandle::new();
    let (_view, ref mut cx) = open(cx, scroll.clone(), |handle, _, _| {
        ScrollArea::new(
            div()
                .id("wide")
                .size(px(200.))
                .child(div().w(px(800.)).h(px(20.))),
            Axis::Horizontal,
            gpui::black(),
        )
        .handle(handle)
        .overlay()
        .into_any_element()
    });
    frame(cx, Duration::ZERO);
    let bounds = scroll.bounds();
    let at = |x| point(bounds.left() + px(x), bounds.bottom() - px(5.));
    cx.simulate_click(at(140.), Modifiers::none());
    cx.run_until_parked_with_frame();
    assert_eq!(scroll.offset(), point(-px(200.), px(0.)));
    cx.simulate_mouse_down(at(75.), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at(240.), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at(240.), MouseButton::Left, Modifiers::none());
    cx.run_until_parked_with_frame();
    assert_eq!(scroll.offset().x, -scroll.max_offset().x);
}

#[gpui::test]
fn list_pages_in_the_reserved_gutter_only(cx: &mut TestAppContext) {
    let list = gpui::UniformListScrollHandle::new();
    let scroll = list.0.borrow().base_handle.clone();
    let (_view, ref mut cx) = open(cx, list, |handle, _, _| {
        let rows = gpui::uniform_list("rows", 40, |range, _, _| {
            range.map(|_| div().h(px(20.))).collect::<Vec<_>>()
        })
        .size_full()
        .track_scroll(handle);
        ScrollArea::list(
            div().id("frame").size(px(200.)).child(rows),
            &handle.0.borrow().base_handle,
            gpui::black(),
        )
        .into_any_element()
    });
    frame(cx, Duration::ZERO);
    let bounds = scroll.bounds();
    assert_eq!(bounds.size.width, px(190.));
    let at = |x| point(bounds.left() + px(x), bounds.center().y);
    cx.simulate_click(at(185.), Modifiers::none());
    cx.run_until_parked_with_frame();
    assert_eq!(scroll.offset().y, px(0.));
    cx.simulate_click(at(195.), Modifiers::none());
    cx.run_until_parked_with_frame();
    assert_eq!(scroll.offset().y, -bounds.size.height);
}

#[gpui::test]
fn shrinking_content_cancels_a_thumb_drag(cx: &mut TestAppContext) {
    let scroll = ScrollHandle::new();
    let (view, ref mut cx) = open(cx, (scroll.clone(), true), |(handle, long), _, _| {
        ScrollArea::new(
            div()
                .id("scroll")
                .size(px(200.))
                .child(div().h(px(if *long { 800. } else { 50. }))),
            Axis::Vertical,
            gpui::black(),
        )
        .handle(handle)
        .overlay()
        .into_any_element()
    });
    let origin = scroll.bounds().origin;
    cx.simulate_mouse_down(
        origin + point(px(195.), px(20.)),
        MouseButton::Left,
        Modifiers::none(),
    );
    let resize = |cx: &mut VisualTestContext, long| {
        view.update(cx, |v, cx| {
            v.state.1 = long;
            cx.notify();
        });
        frame(cx, Duration::ZERO);
    };
    resize(cx, false);
    cx.simulate_mouse_up(origin, MouseButton::Left, Modifiers::none());
    resize(cx, true);
    cx.simulate_mouse_down(origin, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(
        origin + point(px(50.), px(100.)),
        MouseButton::Left,
        Modifiers::none(),
    );
    assert_eq!(scroll.offset().y, px(0.));
}

#[gpui::test]
fn aspect_ratio_gutter_settles(cx: &mut TestAppContext) {
    check_gutter(cx, 1., 195., false);
}

#[gpui::test]
fn flex_gutter_releases_when_content_shrinks(cx: &mut TestAppContext) {
    check_gutter(cx, 1., 195., true);
}

#[gpui::test]
fn retina_gutter_settles_with_half_pixel_overflow(cx: &mut TestAppContext) {
    check_gutter(cx, 1.5, 126., false);
}

fn check_gutter(cx: &mut TestAppContext, aspect: f32, height: f32, flex: bool) {
    let (view, ref mut cx) = open(
        cx,
        (std::cell::Cell::new(0), aspect, height, flex),
        |(renders, aspect, height, flex), _, _| {
            renders.set(renders.get() + 1);
            ScrollArea::new(
                div()
                    .id("aspect")
                    .when(*flex, |d| d.flex().flex_col())
                    .w(px(200.))
                    .h(px(*height))
                    .child(
                        div()
                            .w_full()
                            .flex_none()
                            .aspect_ratio(*aspect)
                            .debug_selector(|| "content".into()),
                    ),
                Axis::Vertical,
                gpui::black(),
            )
            .into_any_element()
        },
    );
    cx.simulate_scale_factor_change(2.);
    for _ in 0..6 {
        frame(cx, Duration::ZERO);
    }
    let rendered = view.read_with(cx, |v, _| v.state.0.get());
    for _ in 0..3 {
        frame(cx, Duration::ZERO);
    }
    assert_eq!(rendered, view.read_with(cx, |v, _| v.state.0.get()));
    assert_eq!(cx.debug_bounds("content").unwrap().size.width, px(190.));
    view.update(cx, |v, cx| {
        v.state.1 = 2.;
        cx.notify();
    });
    for _ in 0..3 {
        frame(cx, Duration::ZERO);
    }
    assert_eq!(cx.debug_bounds("content").unwrap().size.width, px(200.));
}
