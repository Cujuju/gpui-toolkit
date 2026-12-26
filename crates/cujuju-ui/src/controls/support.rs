//! Drawing and motion shared by the controls.

use crate::{layer::overlay_probe, popover::AnchoredPopover};
use gpui::{
    App, BoxShadow, Div, ElementId, FocusHandle, Global, MouseButton, MouseDownEvent, MouseUpEvent,
    Pixels, PlatformInput, Point, Rgba, ScrollHandle, SharedString, Svg, WeakFocusHandle, Window,
    div, ease_in_out, prelude::*, px, svg, white,
};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

/// A callback without a value.
pub(crate) type Action = Rc<dyn Fn(&mut Window, &mut App)>;
/// A callback that receives a value.
pub(crate) type On<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;
/// A callback that borrows a value.
pub(crate) type OnRef<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;

pub(crate) const HOVER_OPACITY: f32 = 0.06;
pub(crate) const PRESSED_OPACITY: f32 = 0.12;
pub(crate) const DISABLED_OPACITY: f32 = 0.5;
const FOCUS_RING_WIDTH: f32 = 1.;
const FOCUS_RING_BASE: f32 = 0.45;

pub(crate) const CHEVRON_DOWN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m6 9 6 6 6-6"/></svg>"##;
pub(crate) const DISCLOSURE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M5 3l16 9-16 9z"/></svg>"##;
pub(crate) const EYE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0"/><circle cx="12" cy="12" r="3"/></svg>"##;
pub(crate) const EYE_OFF: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.747 10.747 0 0 1-1.444 2.49"/><path d="M14.084 14.158a3 3 0 0 1-4.242-4.242"/><path d="M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143"/><path d="m2 2 20 20"/></svg>"##;
pub(crate) const SPINNER: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="4" stroke-linecap="round"><path d="M5 5a10 10 0 0 1 14 0"/></svg>"##;
pub(crate) const PENCIL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/><path d="m15 5 4 4"/></svg>"##;
pub(crate) const TRASH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/><path d="M10 11v6"/><path d="M14 11v6"/></svg>"##;
pub(crate) const GRIP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="9" cy="5" r="1"/><circle cx="9" cy="12" r="1"/><circle cx="9" cy="19" r="1"/><circle cx="15" cy="5" r="1"/><circle cx="15" cy="12" r="1"/><circle cx="15" cy="19" r="1"/></svg>"##;
pub(crate) const CHECK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="4" stroke-linecap="round" stroke-linejoin="round"><path d="M20 6 9 17l-5-5"/></svg>"##;

/// Between a pop-out and its picker, unless the owner sets it.
pub(crate) const POPOUT_GAP: Pixels = px(4.);
/// Pop-outs are small, so they may come closer to the window's edge than other panels.
const POPOUT_MARGIN: Pixels = px(4.);

/// Places the pop-out of a picker. It keeps `gap` by opening on the side that has room.
pub(crate) fn pop_out(panel: AnchoredPopover, gap: Pixels) -> AnchoredPopover {
    panel.flips().offset(gap).viewport_margin(POPOUT_MARGIN)
}

/// An icon to color with `text_color`.
pub(crate) fn icon(data: &[u8], size: f32) -> Svg {
    svg().data(data).size(px(size)).flex_none()
}

/// An icon in the text color around it, which GPUI images do not follow by themselves.
#[derive(IntoElement)]
pub(crate) struct TextIcon(pub &'static [u8], pub f32);

impl RenderOnce for TextIcon {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        icon(self.0, self.1).text_color(window.text_style().color)
    }
}

/// Set while a control repeats a touch it had claimed as a click.
struct RepeatedTap;
impl Global for RepeatedTap {}

/// Clicks the left button at `position` for a touch.
pub(crate) fn repeat_tap(position: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let button = MouseButton::Left;
    let (down, up) = (
        MouseDownEvent {
            button,
            position,
            click_count: 1,
            ..Default::default()
        },
        MouseUpEvent {
            button,
            position,
            click_count: 1,
            ..Default::default()
        },
    );
    cx.set_global(RepeatedTap);
    window.dispatch_event(PlatformInput::MouseDown(down), cx);
    window.dispatch_event(PlatformInput::MouseUp(up), cx);
    cx.remove_global::<RepeatedTap>();
}

/// Tells the mouse events GPUI makes of a tap from those of a mouse, which may be held meanwhile.
#[derive(Clone, Default)]
pub(crate) struct TapWatch(Rc<Cell<bool>>);

impl TapWatch {
    /// Call it while painting, before adding listeners that ask `is_tap`.
    pub fn watch(&self, window: &mut Window) {
        let tap = self.0.clone();
        window.on_mouse_event(move |_: &MouseDownEvent, phase, window, cx| {
            // Only the press tells. Its release follows within the same update.
            let from_touch = window.last_input_was_touch() || cx.has_global::<RepeatedTap>();
            if phase.capture() && from_touch {
                tap.set(true);
                let tap = tap.clone();
                window.defer(cx, move |_, _| tap.set(false));
            }
        });
    }

    pub fn is_tap(&self) -> bool {
        self.0.get()
    }
}

/// The reading direction for mirrored controls. Set it once for the application, like the theme.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TextDirection {
    #[default]
    LeftToRight,
    RightToLeft,
}

impl Global for TextDirection {}

impl TextDirection {
    pub fn apply(self, cx: &mut App) {
        cx.set_global(self);
        cx.refresh_windows();
    }

    pub(crate) fn is_rtl(cx: &App) -> bool {
        cx.try_global::<Self>() == Some(&Self::RightToLeft)
    }
}

/// The BCP 47 language tag for locale-sensitive control behavior, such as chip label ordering.
/// Set it once for the application, like [`TextDirection`].
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Language(Option<SharedString>);

impl Global for Language {}

impl Language {
    /// Creates a language from a BCP 47 tag such as `"sv"` or `"en-US"`.
    /// Empty or unrecognized tags fall back to the root Unicode order.
    #[must_use]
    pub fn new(tag: impl Into<SharedString>) -> Self {
        let tag = tag.into();
        let trimmed = tag.trim();
        if trimmed.is_empty() {
            Self(None)
        } else if trimmed.len() == tag.len() {
            Self(Some(tag))
        } else {
            Self(Some(SharedString::from(trimmed.to_owned())))
        }
    }

    /// Clears any language override, returning to the root Unicode order.
    #[must_use]
    pub const fn root() -> Self {
        Self(None)
    }

    /// Returns the configured BCP 47 language tag, if any.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        self.0.as_deref()
    }

    pub fn apply(self, cx: &mut App) {
        cx.set_global(self);
        cx.refresh_windows();
    }

    pub(crate) fn current(cx: &App) -> Option<&str> {
        cx.try_global::<Self>().and_then(Self::as_str)
    }
}

/// GPUI leaves focus on a part that is no longer rendered, where keys do nothing.
pub(crate) fn has_focus(window: &Window, cx: &App) -> bool {
    window
        .focused(cx)
        .is_some_and(|focus| focus.is_rendered(window))
}

/// A horizontal flex container that follows the reading direction.
pub(crate) fn row(rtl: bool) -> Div {
    div()
        .flex()
        .map(|row| if rtl { row.flex_row_reverse() } else { row })
}

/// A thin ring inside the control, in its own color lifted toward white.
pub(crate) fn focus_ring(base: Rgba) -> Vec<BoxShadow> {
    let color = Rgba::from(white()).blend(base.alpha(FOCUS_RING_BASE));
    vec![inset_ring(color, FOCUS_RING_WIDTH)]
}

pub(crate) fn inset_ring(color: Rgba, width: f32) -> BoxShadow {
    BoxShadow::new(px(0.), px(0.), color.into())
        .spread_radius(px(width))
        .inset()
}

/// Notices when the keyboard moves the focus, so that a panel can scroll to it.
#[derive(Default)]
pub(crate) struct FocusWatch(Option<WeakFocusHandle>);

impl FocusWatch {
    /// Call it on every render. True once after each move, whatever caused it.
    pub fn changed(&mut self, window: &Window, cx: &App) -> bool {
        let focused = window.focused(cx).map(|focus| focus.downgrade());
        let changed = focused != self.0;
        self.0 = focused;
        changed
    }

    /// Like `changed`, but only for the keyboard. Scrolling under a pressed pointer would move the
    /// target away from it.
    pub fn moved(&mut self, window: &Window, cx: &App) -> bool {
        self.changed(window, cx) && window.last_input_was_keyboard()
    }
}

/// An invisible child that scrolls its parent into view. `areas` lists the scrolling areas around
/// it, innermost first.
pub(crate) fn reveal(areas: Vec<ScrollHandle>) -> impl IntoElement {
    let shift = |start: Pixels, end: Pixels, view_start: Pixels, view_end: Pixels| {
        if start < view_start {
            view_start - start
        } else if end > view_end {
            (view_end - end).max(view_start - start)
        } else {
            px(0.)
        }
    };
    overlay_probe(move |mut bounds, window, cx| {
        for area in areas {
            let view = area.bounds();
            let by = gpui::point(
                shift(bounds.left(), bounds.right(), view.left(), view.right()),
                shift(bounds.top(), bounds.bottom(), view.top(), view.bottom()),
            );
            if by != gpui::Point::default() {
                area.set_offset(area.offset() + by);
                bounds.origin += by;
                window.defer(cx, |window, _| window.refresh());
            }
        }
    })
}

/// Wraps content that can hold focus. A press on its empty parts focuses `outer`, as it would
/// without the wrapper.
pub(crate) fn focus_group(focus: &FocusHandle, outer: &FocusHandle) -> Div {
    let outer = outer.clone();
    div()
        .track_focus(focus)
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            if !window.default_prevented() {
                window.focus(&outer, cx);
                window.prevent_default();
            }
        })
}

/// How a changed value moves to its new position.
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    pub duration: Duration,
    pub easing: fn(f32) -> f32,
}

impl Motion {
    pub const fn new(duration: Duration, easing: fn(f32) -> f32) -> Self {
        Self { duration, easing }
    }

    pub(crate) const fn ease(millis: u64) -> Self {
        Self::new(Duration::from_millis(millis), ease_in_out)
    }
}

struct Transition {
    from: f32,
    to: f32,
    started_at: Option<Instant>,
}

/// Follows `target` over time and requests frames until it arrives. The first value never moves.
pub(crate) fn transition(
    key: impl Into<ElementId>,
    target: f32,
    motion: Motion,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    let now = cx.background_executor().now();
    let animate = !cx.reduce_motion() && !motion.duration.is_zero();
    let state = window.use_keyed_state(key, cx, |_, _| Transition {
        from: target,
        to: target,
        started_at: None,
    });
    let (value, moving) = state.update(cx, |state, _| {
        let value = |state: &Transition| match state.started_at {
            Some(started_at) if animate => {
                let elapsed = now.saturating_duration_since(started_at);
                let progress = elapsed.div_duration_f32(motion.duration);
                (progress < 1.)
                    .then(|| state.from + (state.to - state.from) * (motion.easing)(progress))
            }
            _ => None,
        };
        if state.to != target {
            state.from = value(state).unwrap_or(state.to);
            state.to = target;
            state.started_at = Some(now);
        }
        let current = value(state);
        if current.is_none() {
            state.started_at = None;
        }
        (current.unwrap_or(target), current.is_some())
    });
    if moving {
        window.request_animation_frame();
    }
    value
}

/// A CSS-style cubic Bézier curve from (0, 0) to (1, 1).
pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, progress: f32) -> f32 {
    const ITERATIONS: usize = 20;
    let axis = |a: f32, b: f32, t: f32| {
        let rest = 1. - t;
        3. * rest * rest * t * a + 3. * rest * t * t * b + t * t * t
    };
    let (mut low, mut high) = (0., 1.);
    for _ in 0..ITERATIONS {
        let middle = (low + high) / 2.;
        if axis(x1, x2, middle) < progress {
            low = middle;
        } else {
            high = middle;
        }
    }
    axis(y1, y2, (low + high) / 2.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bezier_matches_its_endpoints_and_overshoots() {
        let bounce = |t| cubic_bezier(0.68, -0.55, 0.265, 1.55, t);
        assert!(bounce(0.).abs() < 1e-3);
        assert!((bounce(1.) - 1.).abs() < 1e-3);
        assert!(bounce(0.15) < 0.);
        assert!(bounce(0.85) > 1.);
        assert!((cubic_bezier(0.25, 0.25, 0.75, 0.75, 0.3) - 0.3).abs() < 1e-3);
    }
}
