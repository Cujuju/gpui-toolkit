//! Arrowless scrollbars for scroll containers and virtual lists.
use super::scrollbar::Fit;
use gpui::{
    Along, Axis, Bounds, ContentMask, Div, ElementId, Hitbox, HitboxBehavior, Hsla, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, RenderOnce, ScrollHandle,
    Stateful, Window, canvas, fill, prelude::*, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

// Ten pixels reserve a six-pixel thumb and two pixels on each side.
const SCROLLBAR: f32 = 10.;
// The renderer's transparent border around the thumb.
const INSET: f32 = 2.;
// Keeps the thumb easy to grab in very long lists.
const MIN_THUMB: f32 = 24.;

/// Thumb start and length for a track, both measured along the scroll axis.
pub(super) fn thumb_geometry(
    track: f32,
    visible: f32,
    overflow: f32,
    offset: f32,
    minimum: f32,
) -> (f32, f32) {
    if overflow <= 0. {
        return (0., track);
    }
    let length = (track * visible / (visible + overflow)).clamp(minimum.min(track), track);
    let start = (offset / overflow).clamp(0., 1.) * (track - length);
    (start, length)
}
/// The scroll offset that puts the thumb's start at `start`.
fn offset_at(start: f32, track: f32, length: f32, overflow: f32) -> f32 {
    if track <= length {
        return 0.;
    }
    (start / (track - length)).clamp(0., 1.) * overflow
}

#[derive(Clone, Default)]
struct State {
    handle: ScrollHandle,
    reserved: Rc<Cell<bool>>,
    fit: Rc<RefCell<Fit>>,
    // Where the pointer grabbed the thumb, from the thumb's start.
    drag: Rc<Cell<Option<f32>>>,
}

/// A scroll container with a scrollbar that shows while its content overflows.
#[derive(IntoElement)]
pub struct ScrollArea {
    container: Stateful<Div>,
    axis: Axis,
    handle: Option<ScrollHandle>,
    // The container scrolls itself, rather than holding a virtual list.
    scrolls: bool,
    gutter: bool,
    color: Hsla,
}
impl ScrollArea {
    pub fn new(container: Stateful<Div>, axis: Axis, color: Hsla) -> Self {
        Self {
            container,
            axis,
            handle: None,
            scrolls: true,
            gutter: true,
            color,
        }
    }
    /// Scroll with an existing handle.
    #[must_use]
    pub fn handle(mut self, handle: &ScrollHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }
    /// Show the scrollbar of a virtual list inside `container`.
    pub fn list(container: Stateful<Div>, handle: &ScrollHandle, color: Hsla) -> Self {
        let mut scroll = Self::new(container, Axis::Vertical, color).handle(handle);
        scroll.scrolls = false;
        scroll
    }
    /// Draw over the container's own padding instead of narrowing its content.
    #[must_use]
    pub fn overlay(mut self) -> Self {
        self.gutter = false;
        self
    }
}

struct Track {
    bounds: Bounds<Pixels>,
    thumb: Bounds<Pixels>,
    overflow: f32,
    hitbox: Hitbox,
}

fn measure(
    handle: &ScrollHandle,
    axis: Axis,
    list_gutter: bool,
    window: &mut Window,
) -> Option<Track> {
    let overflow = f32::from(handle.max_offset().along(axis));
    let mut scrolled = handle.bounds();
    // A virtual list reports only its content width. Its parent owns the gutter.
    if list_gutter {
        scrolled.size.width += px(SCROLLBAR);
    }
    // Clip to what is on screen, so a list wider than its viewport keeps its bar visible.
    let visible = scrolled.intersect(&window.content_mask().bounds);
    if overflow < 1. || visible.is_empty() {
        return None;
    }
    let vertical = axis == Axis::Vertical;
    let bounds = if vertical {
        Bounds::from_corners(
            gpui::point(visible.right() - px(SCROLLBAR), visible.top()),
            visible.bottom_right(),
        )
    } else {
        Bounds::from_corners(
            gpui::point(visible.left(), visible.bottom() - px(SCROLLBAR)),
            visible.bottom_right(),
        )
    };
    let extent = move |b: Bounds<Pixels>| f32::from(b.size.along(axis));
    let (start, length) = thumb_geometry(
        extent(bounds),
        extent(scrolled),
        overflow,
        -f32::from(handle.offset().along(axis)),
        MIN_THUMB,
    );
    let mut thumb = bounds;
    if vertical {
        thumb.origin.y += px(start);
        thumb.size.height = px(length);
    } else {
        thumb.origin.x += px(start);
        thumb.size.width = px(length);
    }
    Some(Track {
        bounds,
        thumb,
        overflow,
        hitbox: window.insert_hitbox(bounds, HitboxBehavior::BlockMouseExceptScroll),
    })
}

fn listen(track: Track, state: State, axis: Axis, window: &mut Window) {
    let extent = move |b: Bounds<Pixels>| f32::from(b.size.along(axis));
    let (length, room, overflow) = (extent(track.thumb), extent(track.bounds), track.overflow);
    let start = f32::from(track.bounds.origin.along(axis));
    let scroll = {
        let handle = state.handle.clone();
        move |offset: f32, window: &mut Window| {
            let mut next = handle.offset();
            let value = px(-offset.clamp(0., overflow));
            if axis == Axis::Vertical {
                next.y = value;
            } else {
                next.x = value;
            }
            handle.set_offset(next);
            window.refresh();
        }
    };
    let page = scroll.clone();
    let (drag, handle) = (state.drag.clone(), state.handle.clone());
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if !phase.bubble() || e.button != MouseButton::Left || !track.hitbox.is_hovered(window) {
            return;
        }
        let at = f32::from(e.position.along(axis)) - f32::from(track.thumb.origin.along(axis));
        if (0. ..=length).contains(&at) {
            drag.set(Some(at));
        } else {
            let step = extent(handle.bounds());
            let now = -f32::from(handle.offset().along(axis));
            page(if at < 0. { now - step } else { now + step }, window);
        }
        cx.stop_propagation();
    });
    let drag = state.drag.clone();
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        let Some(grab) = drag.get().filter(|_| phase.capture()) else {
            return;
        };
        if e.pressed_button != Some(MouseButton::Left) {
            drag.set(None);
            return;
        }
        let at = f32::from(e.position.along(axis)) - start - grab;
        scroll(offset_at(at, room, length, overflow), window);
        cx.stop_propagation();
    });
    let drag = state.drag;
    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
        if phase.capture() && drag.take().is_some() {
            cx.stop_propagation();
        }
    });
}

impl RenderOnce for ScrollArea {
    fn render(mut self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let axis = self.axis;
        let id = self.container.interactivity().element_id.clone();
        let key = ElementId::from((
            id.unwrap_or_else(|| "scroll".into()),
            if axis == Axis::Vertical {
                "bar-y"
            } else {
                "bar-x"
            },
        ));
        let mut state = window
            .use_keyed_state(key, cx, |_, _| State::default())
            .read(cx)
            .clone();
        if let Some(handle) = self.handle {
            state.handle = handle;
        }
        let gutter = self.gutter && state.reserved.get();
        let color = self.color;
        let handle = state.handle.clone();
        let measured = state.clone();
        let bar = canvas(
            move |_, window, _| {
                let track = measure(&measured.handle, axis, gutter && !self.scrolls, window);
                // The gutter depends on this frame's layout, so a change needs another frame.
                if self.gutter {
                    // The container includes our trailing canvas. A list owns its own children.
                    let content_count = measured
                        .handle
                        .children_count()
                        .saturating_sub(usize::from(self.scrolls));
                    let keep = measured.fit.borrow_mut().measure(
                        &measured.handle,
                        axis,
                        gutter,
                        track.is_some(),
                        content_count,
                    );
                    let reserve = track.is_some() || keep;
                    if measured.reserved.replace(reserve) != reserve {
                        window.request_animation_frame();
                    }
                }
                track
            },
            move |_, track, window, _| {
                let Some(track) = track else {
                    state.drag.set(None);
                    return;
                };
                let shape = track.thumb.dilate(px(-INSET));
                let mask = ContentMask {
                    bounds: track.bounds,
                };
                window.with_content_mask(Some(mask), |window| {
                    window.paint_quad(fill(shape, color).corner_radii(px(SCROLLBAR / 2. - INSET)));
                });
                listen(track, state, axis, window);
            },
        )
        // Without insets it stays inside the padding, which GPUI would otherwise count as overflow.
        .absolute()
        .size_0();
        let container = match (self.scrolls, axis) {
            (true, Axis::Vertical) => self.container.overflow_y_scroll().track_scroll(&handle),
            (true, Axis::Horizontal) => self.container.overflow_x_scroll().track_scroll(&handle),
            (false, _) => self.container,
        };
        container
            .when(gutter && self.scrolls, |d| d.scrollbar_width(px(SCROLLBAR)))
            .when(gutter && !self.scrolls, |d| d.pr(px(SCROLLBAR)))
            .child(bar)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn thumb(track: f32, visible: f32, overflow: f32, offset: f32) -> (f32, f32) {
        thumb_geometry(track, visible, overflow, offset, MIN_THUMB)
    }
    #[test]
    fn thumb_covers_the_visible_share_and_reaches_both_ends() {
        assert_eq!(thumb(200., 200., 200., 0.), (0., 100.));
        assert_eq!(thumb(200., 200., 200., 200.), (100., 100.));
        assert_eq!(thumb(200., 200., 100_000., 0.).1, MIN_THUMB);
        assert_eq!(thumb(10., 10., 90., 90.), (0., 10.));
    }
    #[test]
    fn dragging_inverts_the_thumb_position() {
        for offset in [0., 37., 150., 300.] {
            let (start, length) = thumb(200., 200., 300., offset);
            assert!((offset_at(start, 200., length, 300.) - offset).abs() < 0.01);
        }
        assert_eq!(offset_at(500., 200., 80., 300.), 300.);
        assert_eq!(offset_at(5., 10., 10., 300.), 0.);
    }
}
