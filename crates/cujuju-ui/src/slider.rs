//! A labelled range control.

use crate::{
    a11y::A11yDisabledExt,
    hooks::{DragReason, FocusScrollExt, PointerDrag},
    theme::{Theme, theme},
};
use cujuju_core::snap_to_step;
use gpui::{
    AccessibleAction, App, Bounds, Context, DispatchPhase, ElementId, Entity, FocusHandle,
    HitboxBehavior, HitboxId, Hsla, KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent,
    Orientation, Pixels, Role, SharedString, Window, canvas, div, prelude::*, px,
};
use std::{ops::RangeInclusive, rc::Rc};

const HEIGHT: f32 = 16.;
const TRACK: f32 = 4.;
const THUMB: f32 = 12.;
const TICK_WIDTH: f32 = 2.;
const TICK_HEIGHT: f32 = 10.;
const TRACK_OPACITY: f32 = 0.35;

type OnChange = Rc<dyn Fn(f32, &mut Window, &mut App)>;

mod pointer;
use pointer::{OnDrag, SliderState};

/// Pointer editing is transactional when a drag listener is present.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SliderDrag {
    Preview(f32),
    Commit(f32),
    Cancel,
}

#[derive(Clone, Copy, Debug)]
pub struct SliderStyle {
    pub height: Pixels,
    pub track_height: Pixels,
    pub thumb_size: Pixels,
    pub track: Option<Hsla>,
    pub fill: Option<Hsla>,
    pub thumb: Option<Hsla>,
    /// Align the rail ends with the thumb center at the range limits.
    pub inset_track: bool,
    /// Replace the knob stroke with a keyboard focus background.
    pub focus_visible: Option<Hsla>,
}

impl Default for SliderStyle {
    fn default() -> Self {
        Self {
            height: px(HEIGHT),
            track_height: px(TRACK),
            thumb_size: px(THUMB),
            track: None,
            fill: None,
            thumb: None,
            inset_track: false,
            focus_visible: None,
        }
    }
}

impl SliderStyle {
    pub(crate) fn pointer_fraction(&self, x: Pixels, bounds: Bounds<Pixels>) -> f32 {
        let thumb = self.thumb_width(bounds);
        let travel = f32::from(bounds.size.width) - thumb;
        ((f32::from(x - bounds.left()) - thumb / 2.) / travel.max(1.)).clamp(0., 1.)
    }
    fn thumb_width(&self, bounds: Bounds<Pixels>) -> f32 {
        f32::from(self.thumb_size.clamp(px(0.), bounds.size.width.max(px(0.))))
    }
}

/// A controlled slider. The owner stores the proposed value and requests a render.
#[derive(IntoElement)]
pub struct Slider {
    style: SliderStyle,
    disabled: bool,
    can_start_drag: bool,
    mixed: bool,
    exact_max: bool,
    on_drag: Option<OnDrag>,
    value_text: Option<SharedString>,
    id: ElementId,
    label: SharedString,
    value: f32,
    range: RangeInclusive<f32>,
    step: f32,
    ticks: Vec<(f32, Hsla)>,
    vertical_keys: bool,
    focus: Option<FocusHandle>,
    on_change: OnChange,
}

pub fn slider(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: f32,
    range: RangeInclusive<f32>,
    on_change: impl Fn(f32, &mut Window, &mut App) + 'static,
) -> Slider {
    Slider {
        id: id.into(),
        style: SliderStyle::default(),
        disabled: false,
        can_start_drag: true,
        mixed: false,
        exact_max: false,
        on_drag: None,
        value_text: None,
        label: label.into(),
        value,
        range,
        step: 1.,
        ticks: Vec::new(),
        vertical_keys: true,
        focus: None,
        on_change: Rc::new(on_change),
    }
}

impl Slider {
    /// Hide the thumb, fill and numeric value until the selection agrees.
    pub fn mixed(mut self, mixed: bool) -> Self {
        self.mixed = mixed;
        self
    }
    /// Replace pointer changes with previews and one commit or cancellation.
    /// Keys and accessibility actions still call the original change listener.
    pub fn on_drag(
        mut self,
        listener: impl Fn(SliderDrag, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_drag = Some(Rc::new(listener));
        self
    }

    pub fn with_style(mut self, style: SliderStyle) -> Self {
        self.style = style;
        self
    }
    /// Allow new pointer edits. Changing this during a drag leaves that edit intact.
    /// Focus, keyboard editing, accessibility actions and styling are unchanged.
    #[must_use]
    pub fn can_start_drag(mut self, allowed: bool) -> Self {
        self.can_start_drag = allowed;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    /// Spoken value including units. Numeric range and step remain available.
    pub fn value_text(mut self, text: impl Into<SharedString>) -> Self {
        self.value_text = Some(text.into());
        self
    }

    /// Make the upper limit reachable even when it falls between steps.
    pub fn exact_max(mut self) -> Self {
        self.exact_max = true;
        self
    }

    pub fn step(mut self, step: f32) -> Self {
        self.step = step;
        self
    }

    /// Colored marks along the track.
    pub fn ticks(mut self, ticks: Vec<(f32, Hsla)>) -> Self {
        self.ticks = ticks;
        self
    }

    /// Leaves Up and Down to the surrounding control, for example a menu.
    pub fn without_vertical_keys(mut self) -> Self {
        self.vertical_keys = false;
        self
    }

    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }
}

#[derive(Clone)]
struct Change {
    style: SliderStyle,
    value: f32,
    range: RangeInclusive<f32>,
    step: f32,
    listener: OnChange,
    mixed: bool,
    exact_max: bool,
}

impl Change {
    fn snap(&self, value: f32) -> f32 {
        let (min, max) = (*self.range.start(), *self.range.end());
        if self.exact_max && value >= max {
            max.max(min)
        } else {
            snap_to_step(value, min, max, self.step)
        }
    }

    fn to(&self, value: f32, window: &mut Window, cx: &mut App) {
        let value = self.snap(value);
        if self.mixed || value != self.value {
            (self.listener)(value, window, cx);
        }
    }

    fn pointer_value(&self, x: Pixels, bounds: Bounds<Pixels>) -> f32 {
        let fraction = self.style.pointer_fraction(x, bounds);
        let (min, max) = (*self.range.start(), *self.range.end());
        self.snap(if fraction >= 1. {
            max
        } else {
            min + fraction.max(0.) * (max - min)
        })
    }
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, SliderState::new);
        let focus = self.focus.unwrap_or_else(|| state.read(cx).focus.clone());
        let palette = theme(window, cx);
        let (min, max) = (*self.range.start(), *self.range.end());
        let place = move |value: f32| ((value - min) / (max - min).max(f32::EPSILON)).clamp(0., 1.);
        let fraction = place(self.value);
        if self.disabled && state.read(cx).drag.active() {
            let listener = state.update(cx, |s, _| s.finish(DragReason::Dispose, window));
            if let Some(listener) = listener {
                window.defer(cx, move |w, cx| listener(SliderDrag::Cancel, w, cx));
            }
        }
        let change = Change {
            style: self.style,
            value: self.value,
            range: self.range,
            step: self.step,
            listener: self.on_change,
            mixed: self.mixed,
            exact_max: self.exact_max,
        };
        let (value, step, vertical) = (self.value, self.step, self.vertical_keys);
        let nudge = |direction: f32| {
            let change = change.clone();
            move |_: Option<&_>, window: &mut Window, cx: &mut App| {
                change.to(value + direction * step, window, cx);
            }
        };

        div()
            .id(self.id)
            .report_disabled(self.disabled)
            .when_some(self.value_text, |element, text| element.aria_value(text))
            .role(Role::Slider)
            .debug_selector(|| self.label.to_string())
            .aria_label(self.label)
            .aria_orientation(Orientation::Horizontal)
            .when(!self.mixed, |el| el.aria_numeric_value(value.into()))
            .aria_numeric_value_step(step.into())
            .aria_min_numeric_value(min.into())
            .aria_max_numeric_value(max.into())
            .relative()
            .w_full()
            .h(self.style.height)
            .when(self.disabled, |element| {
                element
                    .opacity(crate::controls::DISABLED_OPACITY)
                    .cursor_not_allowed()
            })
            .when(!self.disabled, |element| {
                element
                    .track_focus(&focus.clone().tab_stop(true))
                    .when_some(self.style.focus_visible, |el, color| {
                        el.focus_visible(move |s| s.bg(color))
                    })
                    .on_a11y_action(AccessibleAction::Increment, nudge(1.))
                    .on_a11y_action(AccessibleAction::Decrement, nudge(-1.))
                    .cursor_pointer()
                    .on_key_down({
                        let change = change.clone();
                        let state = state.clone();
                        move |event: &KeyDownEvent, window, cx| {
                            if state.read(cx).listener.is_some() {
                                return;
                            }
                            if event.keystroke.modifiers.modified() {
                                return;
                            }
                            let next = match event.keystroke.key.as_str() {
                                "right" => value + step,
                                "left" => value - step,
                                "up" if vertical => value + step,
                                "down" if vertical => value - step,
                                "home" => min,
                                "end" => max,
                                _ => return,
                            };
                            cx.stop_propagation();
                            change.to(next, window, cx);
                        }
                    })
                    .on_mouse_down(MouseButton::Left, {
                        let (state, change, focus) = (state.clone(), change.clone(), focus.clone());
                        move |event, window, cx| {
                            window.focus(&focus, cx);
                            window.prevent_default();
                            cx.stop_propagation();
                            if !self.can_start_drag {
                                return;
                            }
                            SliderState::start(
                                &state,
                                self.on_drag.clone(),
                                &change,
                                event.position.x,
                                window,
                                cx,
                            );
                        }
                    })
            })
            .child(paint_slider(
                state,
                change,
                focus,
                fraction,
                self.ticks
                    .into_iter()
                    .map(|(value, color)| (place(value), color))
                    .collect(),
                palette,
            ))
            .reveal_on_focus()
    }
}

mod paint;
use paint::paint_slider;

mod scrubber;
pub use scrubber::{ScrubHandle, Scrubber, scrubber};
