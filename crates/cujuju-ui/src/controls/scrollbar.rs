//! A vertical scrollbar that reserves space only while its viewport overflows.

use crate::{
    HostStyle,
    hooks::{DragEnd, DragTarget, PointerDrag, drag_target, observe_drag},
    theme::theme,
};
use gpui::{
    App, Context, Div, ElementId, IntoElement, MouseButton, Pixels, Point, RenderOnce,
    ScrollHandle, Stateful, StyleRefinement, Window, div, point, prelude::*, px,
};

const WIDTH: f32 = 15.;
const MIN_THUMB: f32 = 24.;
const STEP: f32 = 40.;
const INSET: f32 = 3.;
const ARROW_SIZE: f32 = 10.;

#[derive(Clone)]
pub struct ScrollbarStyle {
    /// Also the height of each arrow.
    pub width: Pixels,
    pub min_thumb: Pixels,
    pub step: Pixels,
    pub inset: Pixels,
    pub track: StyleRefinement,
    pub arrow: StyleRefinement,
    pub thumb: StyleRefinement,
    pub thumb_hover: StyleRefinement,
}

impl Default for ScrollbarStyle {
    fn default() -> Self {
        Self {
            width: px(WIDTH),
            min_thumb: px(MIN_THUMB),
            step: px(STEP),
            inset: px(INSET),
            track: Default::default(),
            arrow: Default::default(),
            thumb: Default::default(),
            thumb_hover: Default::default(),
        }
    }
}

#[derive(IntoElement)]
pub struct VerticalScrollbar {
    scroll: ScrollHandle,
    style: Box<ScrollbarStyle>,
}

impl VerticalScrollbar {
    pub fn new(scroll: &ScrollHandle) -> Self {
        Self {
            scroll: scroll.clone(),
            style: Box::default(),
        }
    }

    #[must_use]
    pub fn with_style(mut self, style: ScrollbarStyle) -> Self {
        self.style = Box::new(style);
        self
    }

    /// Width reserved by the last measured viewport.
    pub fn gutter(&self) -> Pixels {
        if self.scroll.max_offset().y > px(0.) {
            self.style.width.max(px(0.))
        } else {
            px(0.)
        }
    }

    pub fn wrap(self, id: impl Into<ElementId>, frame: Div, body: Stateful<Div>) -> Stateful<Div> {
        let width = self.gutter();
        let scroll = self.scroll.clone();
        let measured = metrics(&scroll);
        frame
            .relative()
            .pr(width)
            .child(body.track_scroll(&scroll).overflow_y_scroll())
            .on_children_prepainted(move |_, window, _| {
                if measured != metrics(&scroll) {
                    window.on_next_frame(|window, _| window.refresh());
                }
            })
            .id(id)
            .when(width > px(0.), |frame| frame.child(self))
    }
}

fn metrics(scroll: &ScrollHandle) -> (Pixels, Pixels, Pixels) {
    (
        scroll.bounds().size.height,
        scroll.max_offset().y,
        scroll.offset().y,
    )
}

struct Track {
    start: Pixels,
    height: Pixels,
    limit: Pixels,
    thumb: Pixels,
    travel: Pixels,
    top: Pixels,
}

impl Track {
    fn new(scroll: &ScrollHandle, width: Pixels, min_thumb: Pixels) -> Self {
        let (height, limit, offset) = metrics(scroll);
        let length = (height - width * 2.).max(px(0.));
        let thumb = if limit > px(0.) {
            (length * (height / (height + limit)))
                .max(min_thumb)
                .min(length)
        } else {
            length
        };
        let travel = length - thumb;
        let top = if limit > px(0.) {
            travel * (-offset / limit).clamp(0., 1.)
        } else {
            px(0.)
        };
        Self {
            start: scroll.bounds().top() + width,
            height,
            limit,
            thumb,
            travel,
            top,
        }
    }
}

struct Gesture {
    drag: PointerDrag,
    grab: Option<Pixels>,
    scroll: ScrollHandle,
    width: Pixels,
    min_thumb: Pixels,
    step: Pixels,
}

impl Gesture {
    fn track(&self) -> Track {
        Track::new(&self.scroll, self.width, self.min_thumb)
    }
    fn seek(&self, y: Pixels, window: &mut Window) {
        self.scroll.set_offset(point(
            self.scroll.offset().x,
            -y.clamp(px(0.), self.scroll.max_offset().y),
        ));
        window.refresh();
    }
}

impl DragTarget for Gesture {
    fn drag(&mut self) -> &mut PointerDrag {
        &mut self.drag
    }
    fn started(&mut self, at: Point<Pixels>, window: &mut Window, _: &mut Context<Self>) {
        let t = self.track();
        let y = at.y - t.start;
        let delta = if y < px(0.) {
            -self.step
        } else if y >= t.travel + t.thumb {
            self.step
        } else if y < t.top {
            -t.height
        } else if y > t.top + t.thumb {
            t.height
        } else {
            self.grab = Some(y - t.top);
            self.drag.engage();
            return;
        };
        self.seek(-self.scroll.offset().y + delta, window);
    }
    fn moved(&mut self, at: Point<Pixels>, window: &mut Window, _: &mut Context<Self>) {
        let t = self.track();
        if let Some(grab) = self.grab
            && t.travel > px(0.)
        {
            self.seek(t.limit * ((at.y - t.start - grab) / t.travel), window);
        }
    }
    fn ended(&mut self, _: DragEnd, _: &mut Window, _: &mut App) {
        self.grab = None;
    }
}

impl RenderOnce for VerticalScrollbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let s = *self.style;
        let gesture = window.use_state(cx, |window, cx| {
            observe_drag(window, cx);
            Gesture {
                drag: Default::default(),
                grab: None,
                scroll: self.scroll.clone(),
                width: s.width,
                min_thumb: s.min_thumb,
                step: s.step,
            }
        });
        let sensor = gesture.update(cx, |gesture, cx| {
            gesture.scroll = self.scroll.clone();
            gesture.width = s.width;
            gesture.min_thumb = s.min_thumb;
            gesture.step = s.step;
            drag_target(cx)
        });
        let palette = theme(window, cx);
        let track = Track::new(&self.scroll, s.width, s.min_thumb);
        let arrow = |glyph: &'static str| {
            div()
                .flex_none()
                .h(s.width)
                .text_size(px(ARROW_SIZE))
                .text_center()
                .host_style(Some(&s.arrow))
                .child(glyph)
        };
        div()
            .id("vertical-bar")
            .debug_selector(|| "vertical-bar".into())
            .absolute()
            .right_0()
            .top_0()
            .bottom_0()
            .w(s.width)
            .bg(palette.surface_2)
            .text_color(palette.muted)
            .flex()
            .flex_col()
            .justify_between()
            .host_style(Some(&s.track))
            .child(arrow("▲"))
            .child(arrow("▼"))
            .child(
                div()
                    .id("thumb")
                    .debug_selector(|| "vertical-thumb".into())
                    .absolute()
                    .left(s.inset)
                    .top(s.width + track.top)
                    .w((s.width - s.inset * 2.).max(px(0.)))
                    .h(track.thumb)
                    .rounded_full()
                    .bg(palette.muted)
                    .host_style(Some(&s.thumb))
                    .hover(move |s2| s2.bg(palette.text).host_style(Some(&s.thumb_hover))),
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(sensor)
    }
}
