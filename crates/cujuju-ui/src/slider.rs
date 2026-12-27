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

struct SliderState {
    focus: FocusHandle,
    drag: PointerDrag,
    bounds: Bounds<Pixels>,
    hitbox: Option<HitboxId>,
}

impl SliderState {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            drag: PointerDrag::default(),
            bounds: Bounds::default(),
            hitbox: None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SliderStyle {
    pub height: Pixels,
    pub track_height: Pixels,
    pub thumb_size: Pixels,
    pub track: Option<Hsla>,
    pub fill: Option<Hsla>,
    pub thumb: Option<Hsla>,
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
        }
    }
}

impl SliderStyle {
    fn thumb_width(&self, bounds: Bounds<Pixels>) -> f32 {
        f32::from(self.thumb_size.clamp(px(0.), bounds.size.width.max(px(0.))))
    }
}

/// A controlled slider. The owner stores the proposed value and requests a render.
#[derive(IntoElement)]
pub struct Slider {
    style: SliderStyle,
    disabled: bool,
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
    pub fn with_style(mut self, style: SliderStyle) -> Self {
        self.style = style;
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
}

impl Change {
    fn to(&self, value: f32, window: &mut Window, cx: &mut App) {
        let value = snap_to_step(value, *self.range.start(), *self.range.end(), self.step);
        if value != self.value {
            (self.listener)(value, window, cx);
        }
    }

    fn to_pointer(&self, x: Pixels, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let thumb = self.style.thumb_width(bounds);
        let travel = f32::from(bounds.size.width) - thumb;
        let fraction = (f32::from(x - bounds.left()) - thumb / 2.) / travel.max(1.);
        let (min, max) = (*self.range.start(), *self.range.end());
        self.to(min + fraction.clamp(0., 1.) * (max - min), window, cx);
    }
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, cx| SliderState::new(cx));
        let focus = self.focus.unwrap_or_else(|| state.read(cx).focus.clone());
        let palette = theme(window, cx);
        let (min, max) = (*self.range.start(), *self.range.end());
        let place = move |value: f32| ((value - min) / (max - min).max(f32::EPSILON)).clamp(0., 1.);
        let fraction = place(self.value);
        if self.disabled && state.read(cx).drag.active() {
            state.update(cx, |state, _| {
                state.drag.finish(DragReason::Dispose);
                state.drag.release_capture(window);
            });
        }
        let change = Change {
            style: self.style,
            value: self.value,
            range: self.range,
            step: self.step,
            listener: self.on_change,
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
            .aria_label(self.label)
            .aria_orientation(Orientation::Horizontal)
            .aria_numeric_value(value.into())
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
                    .on_a11y_action(AccessibleAction::Increment, nudge(1.))
                    .on_a11y_action(AccessibleAction::Decrement, nudge(-1.))
                    .cursor_pointer()
                    .on_key_down({
                        let change = change.clone();
                        move |event: &KeyDownEvent, window, cx| {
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
                            let bounds = state.update(cx, |state, _| {
                                state.drag.press(true);
                                if let Some(hitbox) = state.hitbox {
                                    state.drag.capture(hitbox, window);
                                }
                                state.bounds
                            });
                            change.to_pointer(event.position.x, bounds, window, cx);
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

/// Draws the track and follows a drag that leaves the control.
fn paint_slider(
    state: Entity<SliderState>,
    change: Change,
    focus: FocusHandle,
    fraction: f32,
    ticks: Vec<(f32, Hsla)>,
    palette: Theme,
) -> impl IntoElement {
    let style = change.style;
    let accent = style.fill.unwrap_or_else(|| palette.accent.into());
    let muted: Hsla = palette.muted.into();
    let measured = state.clone();
    canvas(
        move |bounds, window, cx| {
            let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
            measured.update(cx, |state, _| {
                state.bounds = bounds;
                state.hitbox = Some(hitbox.id);
            });
        },
        move |bounds, _, window, _| {
            let center = bounds.center().y;
            let thumb = style.thumb_width(bounds);
            let thickness = f32::from(style.track_height);
            let at = |fraction: f32| {
                bounds.left() + px(thumb / 2.) + (bounds.size.width - px(thumb)) * fraction
            };
            let bar = |left: Pixels, right: Pixels, height: f32| {
                Bounds::from_corners(
                    gpui::point(left, center - px(height / 2.)),
                    gpui::point(right, center + px(height / 2.)),
                )
            };
            let radius = px(thickness / 2.);
            let track = bar(bounds.left(), bounds.right(), thickness);
            window.paint_quad(
                gpui::fill(
                    track,
                    style.track.unwrap_or_else(|| muted.opacity(TRACK_OPACITY)),
                )
                .corner_radii(radius),
            );
            let filled = bar(bounds.left(), at(fraction), thickness);
            window.paint_quad(gpui::fill(filled, accent).corner_radii(radius));
            for (fraction, color) in ticks {
                let left = at(fraction) - px(TICK_WIDTH / 2.);
                window.paint_quad(gpui::fill(
                    bar(left, left + px(TICK_WIDTH), TICK_HEIGHT),
                    color,
                ));
            }
            let left = at(fraction) - px(thumb / 2.);
            let knob_bounds = bar(left, left + px(thumb), thumb);
            let mut knob =
                gpui::fill(knob_bounds, style.thumb.unwrap_or(accent)).corner_radii(px(thumb / 2.));
            if focus.is_focused(window) {
                knob = knob.border_widths(px(2.)).border_color(palette.text);
            }
            window.paint_quad(knob);

            let (moved, released) = (state.clone(), state);
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || !moved.read(cx).drag.active() {
                    return;
                }
                // A dialog that opens during the drag takes the pointer away.
                if moved.read(cx).drag.lost_capture(window) {
                    moved.update(cx, |state, _| state.drag.finish(DragReason::LostCapture));
                } else if event.pressed_button == Some(MouseButton::Left) {
                    let bounds = moved.read(cx).bounds;
                    change.to_pointer(event.position.x, bounds, window, cx);
                } else {
                    moved.update(cx, |state, _| {
                        state.drag.finish(DragReason::LostRelease);
                        state.drag.release_capture(window);
                    });
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    released.update(cx, |state, _| {
                        state.drag.release(event);
                        state.drag.release_capture(window);
                    });
                }
            });
        },
    )
    .size_full()
}
