use super::*;
use cujuju_core::scrub::{ScrubDrag, scrub_key};
use gpui::relative;
use std::cell::Cell;

/// Keep one handle per scrubber across renders.
#[derive(Clone, Default)]
pub struct ScrubHandle(Rc<Cell<Option<ScrubDrag>>>);

impl ScrubHandle {
    pub fn cancel(&self) {
        self.0.set(None);
    }

    /// For hosts routing keys from a containing surface. Unrelated keys leave a drag intact.
    pub fn key(&self, key: &str, value: f64, range: RangeInclusive<f64>, step: f64) -> Option<f64> {
        let next = scrub_key(key, value, range, step)?;
        self.cancel();
        Some(next)
    }
}

type OnSeek = Rc<dyn Fn(f64, &mut Window, &mut App)>;

#[derive(Clone)]
struct Input {
    handle: ScrubHandle,
    value: f64,
    range: RangeInclusive<f64>,
    key_step: f64,
    pointer_step: f64,
    seek: OnSeek,
}

impl Input {
    fn key(&self, key: &str, window: &mut Window, cx: &mut App) {
        if let Some(next) = self
            .handle
            .key(key, self.value, self.range.clone(), self.key_step)
        {
            cx.stop_propagation();
            (self.seek)(next, window, cx);
        }
    }

    fn track(self, state: Entity<SliderState>, style: SliderStyle) -> impl IntoElement {
        let measured = state.clone();
        canvas(
            move |bounds, window, cx| {
                let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
                measured.update(cx, |s, _| {
                    s.bounds = bounds;
                    s.hitbox = Some(hitbox.id);
                });
            },
            move |_, _, window, _| {
                SliderState::track(
                    state,
                    window,
                    move |state, event, window, cx| {
                        let Some(mut drag) = self.handle.0.get() else {
                            SliderState::cancel(state, DragReason::Dispose, window, cx);
                            return;
                        };
                        let bounds = state.read(cx).bounds;
                        let travel = bounds.size.width.as_f32() - style.thumb_width(bounds);
                        let previous = drag.value(self.pointer_step);
                        drag.advance(
                            event.position.x.as_f32().into(),
                            (event.position.y - bounds.center().y).as_f32().into(),
                            travel.into(),
                        );
                        self.handle.0.set(Some(drag));
                        let next = drag.value(self.pointer_step);
                        if next != previous {
                            (self.seek)(next, window, cx);
                        }
                    },
                    None,
                );
            },
        )
        .absolute()
        .inset_0()
    }
}

/// A controlled precision slider. Grabs, keys and accessibility actions always notify,
/// even at an unchanged value. Relative moves notify only on crossing a pointer step.
#[derive(IntoElement)]
pub struct Scrubber {
    id: ElementId,
    label: SharedString,
    selector: Option<SharedString>,
    text: Option<SharedString>,
    input: Input,
    style: SliderStyle,
    border: Option<(Pixels, Hsla)>,
    disabled: bool,
    opacity: f32,
    keys: bool,
}

pub fn scrubber(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: f64,
    range: RangeInclusive<f64>,
    handle: &ScrubHandle,
    seek: impl Fn(f64, &mut Window, &mut App) + 'static,
) -> Scrubber {
    Scrubber {
        id: id.into(),
        label: label.into(),
        selector: None,
        text: None,
        input: Input {
            handle: handle.clone(),
            value,
            range,
            key_step: 1.,
            pointer_step: 1.,
            seek: Rc::new(seek),
        },
        style: SliderStyle::default(),
        border: None,
        disabled: false,
        opacity: crate::controls::DISABLED_OPACITY,
        keys: true,
    }
}

impl Scrubber {
    pub fn key_step(mut self, step: f64) -> Self {
        if step.is_finite() && step > 0. {
            self.input.key_step = step;
        }
        self
    }

    pub fn pointer_step(mut self, step: f64) -> Self {
        if step.is_finite() && step > 0. {
            self.input.pointer_step = step;
        }
        self
    }

    pub fn without_keys(mut self) -> Self {
        self.keys = false;
        self
    }

    pub fn debug_selector(mut self, selector: impl Into<SharedString>) -> Self {
        self.selector = Some(selector.into());
        self
    }

    pub fn value_text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = Some(text.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn disabled_opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    pub fn with_style(mut self, style: SliderStyle) -> Self {
        self.style = style;
        self
    }

    pub fn track_border(mut self, width: Pixels, color: impl Into<Hsla>) -> Self {
        self.border = Some((width, color.into()));
        self
    }
}

impl RenderOnce for Scrubber {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, SliderState::new);
        let focus = state.read(cx).focus.clone();
        let input = self.input;
        if self.disabled || input.handle.0.get().is_none() {
            SliderState::cancel(&state, DragReason::Dispose, window, cx);
        }
        let style = self.style;
        let selector = self.selector.unwrap_or_else(|| self.label.clone());
        let (min, max) = (*input.range.start(), *input.range.end());
        let fraction = ((input.value - min) / (max - min).max(f64::EPSILON)).clamp(0., 1.) as f32;
        let nudge = |key: &'static str| {
            let input = input.clone();
            move |_: Option<&_>, window: &mut Window, cx: &mut App| input.key(key, window, cx)
        };
        let half = style.thumb_size / 2.;
        let palette = theme(window, cx);
        let fill = style.fill.unwrap_or_else(|| palette.accent.into());
        let muted: Hsla = palette.muted.into();
        let extension = if style.inset_track { px(0.) } else { half };
        div()
            .id(self.id)
            .debug_selector(move || selector.to_string())
            .role(Role::Slider)
            .aria_label(self.label)
            .report_disabled(self.disabled)
            .aria_orientation(Orientation::Horizontal)
            .when_some(self.text, |el, text| el.aria_value(text))
            .aria_min_numeric_value(min)
            .aria_max_numeric_value(max)
            .aria_numeric_value(input.value)
            .aria_numeric_value_step(input.key_step)
            .relative()
            .w_full()
            .h(style.height)
            .px(half)
            .flex()
            .items_center()
            .when(self.disabled, |el| el.opacity(self.opacity))
            .when(!self.disabled, |el| {
                let press = input.clone();
                let keys = input.clone();
                let down = state.clone();
                el.track_focus(&focus.clone().tab_stop(true))
                    .focus_visible(move |s| {
                        s.bg(style
                            .focus_visible
                            .unwrap_or_else(|| palette.surface_2.into()))
                    })
                    .cursor_pointer()
                    .on_a11y_action(AccessibleAction::Increment, nudge("right"))
                    .on_a11y_action(AccessibleAction::Decrement, nudge("left"))
                    .when(self.keys, |el| {
                        el.on_key_down(move |e, w, cx| {
                            if !e.keystroke.modifiers.modified() {
                                keys.key(&e.keystroke.key, w, cx);
                            }
                        })
                    })
                    .on_mouse_down(MouseButton::Left, move |event, w, cx| {
                        w.focus(&focus, cx);
                        w.prevent_default();
                        cx.stop_propagation();
                        let bounds = down.read(cx).bounds;
                        let travel = (bounds.size.width - style.thumb_size).as_f32().max(1.);
                        let x = event.position.x;
                        let fraction =
                            f64::from((x - bounds.left() - half).as_f32()) / f64::from(travel);
                        let drag =
                            ScrubDrag::grab(x.as_f32().into(), fraction, press.range.clone());
                        down.update(cx, |s, _| s.capture(w));
                        press.handle.0.set(Some(drag));
                        (press.seek)(drag.value(press.pointer_step), w, cx);
                    })
                    .child(input.clone().track(state, style))
            })
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(style.track_height)
                    .rounded_full()
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(-extension)
                            .right(-extension)
                            .rounded_full()
                            .bg(style.track.unwrap_or_else(|| muted.opacity(TRACK_OPACITY)))
                            .when_some(self.border, |el, (width, color)| {
                                el.border(width).border_color(color)
                            })
                            .child(div().h_full().w(relative(fraction)).rounded_full().bg(fill)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(relative(fraction))
                            .ml(-half)
                            .top((style.track_height - style.thumb_size) / 2.)
                            .size(style.thumb_size)
                            .rounded_full()
                            .bg(style.thumb.unwrap_or(fill)),
                    ),
            )
    }
}
