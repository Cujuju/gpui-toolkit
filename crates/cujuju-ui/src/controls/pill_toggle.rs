//! A two-state switch, drawn as a sliding pill or an eye.

use super::support::{
    Action, DISABLED_OPACITY, EYE, EYE_OFF, Motion, SPINNER, TextIcon, cubic_bezier, focus_ring,
    icon, transition,
};
use crate::{a11y::A11yDisabledExt, hooks::FocusScrollExt, theme::theme};
use gpui::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, Div, ElementId, Interactivity,
    KeyboardButton, Rgba, Role, SharedString, Stateful, StyleRefinement, Toggled, Transformation,
    Window, div, linear, percentage, prelude::*, px, rgb,
};
use std::{rc::Rc, time::Duration};

const DOT_INSET: f32 = 2.;
const MIXED_DOT_OPACITY: f32 = 0.55;
const READ_ONLY_OPACITY: f32 = 0.85;
const PRESSED_DOT_SCALE: f32 = 0.85;
const RIPPLE_OPACITY: f32 = 0.35;
const SPINNER_SCALE: f32 = 0.6;
const SPIN_PERIOD: Duration = Duration::from_millis(700);
const DOT_COLOR: u32 = 0xffffff;
const GROUP: &str = "pill-toggle";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ToggleSize {
    Xs,
    Sm,
    #[default]
    Md,
    Lg,
}

impl ToggleSize {
    fn pill(self) -> (f32, f32) {
        match self {
            Self::Xs => (24., 12.),
            Self::Sm => (28., 14.),
            Self::Md => (32., 18.),
            Self::Lg => (40., 22.),
        }
    }

    fn eye(self) -> f32 {
        match self {
            Self::Xs => 16.,
            Self::Sm => 20.,
            Self::Md => 24.,
            Self::Lg => 32.,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ToggleAppearance {
    #[default]
    Pill,
    /// An eye, struck through when off. It has no mixed state.
    Eye,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PressEffect {
    #[default]
    None,
    Scale,
    Ripple,
}

/// Ready-made slide timings for [`PillToggle::motion`].
impl Motion {
    pub const TOGGLE_LINEAR: Self = Self::new(Duration::from_millis(150), linear);
    pub const TOGGLE_EASE: Self = Self::new(Duration::from_millis(150), |t| {
        cubic_bezier(0.4, 0., 0.2, 1., t)
    });
    pub const TOGGLE_BOUNCE: Self = Self::new(Duration::from_millis(300), |t| {
        cubic_bezier(0.68, -0.55, 0.265, 1.55, t)
    });
    pub const NONE: Self = Self::new(Duration::ZERO, linear);
}

/// A controlled switch. Space and clicks toggle it; Enter is left alone.
#[derive(IntoElement)]
pub struct PillToggle {
    id: ElementId,
    base: Stateful<Div>,
    action: Option<(SharedString, Action)>,
    animate_track: bool,
    enabled: bool,
    appearance: ToggleAppearance,
    size: ToggleSize,
    custom_size: Option<(f32, f32)>,
    dot_size: Option<f32>,
    on_color: Option<Rgba>,
    off_color: Option<Rgba>,
    dot_color: Rgba,
    on_icon: Option<AnyElement>,
    off_icon: Option<AnyElement>,
    indeterminate: bool,
    disabled: bool,
    read_only: bool,
    loading: bool,
    motion: Motion,
    press_effect: PressEffect,
}

pub fn pill_toggle(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
) -> PillToggle {
    let mut toggle = pill_indicator(id, enabled);
    toggle.action = Some((label.into(), Rc::new(on_toggle)));
    toggle
}

/// Presentation for a row that owns its role, focus and activation.
pub fn pill_indicator(id: impl Into<ElementId>, enabled: bool) -> PillToggle {
    let id = id.into();
    PillToggle {
        base: div().id(id.clone()),
        id,
        action: None,
        animate_track: false,
        enabled,
        appearance: ToggleAppearance::default(),
        size: ToggleSize::default(),
        custom_size: None,
        dot_size: None,
        on_color: None,
        off_color: None,
        dot_color: rgb(DOT_COLOR),
        on_icon: None,
        off_icon: None,
        indeterminate: false,
        disabled: false,
        read_only: false,
        loading: false,
        motion: Motion::TOGGLE_LINEAR,
        press_effect: PressEffect::default(),
    }
}

impl PillToggle {
    #[must_use]
    pub fn appearance(mut self, appearance: ToggleAppearance) -> Self {
        self.appearance = appearance;
        self
    }

    #[must_use]
    pub fn toggle_size(mut self, size: ToggleSize) -> Self {
        self.size = size;
        self
    }

    /// Pill width and height in pixels.
    #[must_use]
    pub fn dimensions(mut self, width: f32, height: f32) -> Self {
        self.custom_size = Some((width, height));
        self
    }

    #[must_use]
    pub fn dot_size(mut self, size: f32) -> Self {
        self.dot_size = Some(size);
        self
    }

    /// Interpolate the track channels with the dot's eased position.
    #[must_use]
    pub fn animate_track(mut self) -> Self {
        self.animate_track = true;
        self
    }

    /// Track colors for on and off.
    #[must_use]
    pub fn track_colors(mut self, on: Rgba, off: Rgba) -> Self {
        (self.on_color, self.off_color) = (Some(on), Some(off));
        self
    }

    #[must_use]
    pub fn dot_color(mut self, color: Rgba) -> Self {
        self.dot_color = color;
        self
    }

    /// Icons inside the dot for on and off.
    #[must_use]
    pub fn icons(mut self, on: impl IntoElement, off: impl IntoElement) -> Self {
        self.on_icon = Some(on.into_any_element());
        self.off_icon = Some(off.into_any_element());
        self
    }

    /// Shows a mixed group: the dot is centered and announced as a mixed checkbox.
    #[must_use]
    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Focusable, but cannot be changed.
    #[must_use]
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    #[must_use]
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    #[must_use]
    pub fn motion(mut self, motion: Motion) -> Self {
        self.motion = motion;
        self
    }

    #[must_use]
    pub fn press_effect(mut self, effect: PressEffect) -> Self {
        self.press_effect = effect;
        self
    }
}

impl Styled for PillToggle {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for PillToggle {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

fn track_color(off: Rgba, on: Rgba, position: f32) -> Rgba {
    let t = position.clamp(0., 1.);
    let channel = |a: f32, b: f32| a * (1. - t) + b * t;
    Rgba {
        r: channel(off.r, on.r),
        g: channel(off.g, on.g),
        b: channel(off.b, on.b),
        a: channel(off.a, on.a),
    }
}

/// The dot's left edge, from 0 (off) to 1 (on).
fn dot_left(position: f32, width: f32, dot: f32, inset: f32) -> f32 {
    inset + position * (width - dot - 2. * inset)
}

impl RenderOnce for PillToggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = theme(window, cx);
        let eye = self.appearance == ToggleAppearance::Eye;
        let mixed = self.indeterminate && !eye;
        let inactive = self.disabled || self.read_only || self.loading;
        let target = match (mixed, self.enabled) {
            (true, _) => 0.5,
            (_, true) => 1.,
            (_, false) => 0.,
        };
        let key = |part: &'static str| ElementId::from((self.id.clone(), part));
        let position = transition(key("position"), target, self.motion, window, cx);
        let on = self.on_color.unwrap_or(palette.green);
        let off = self.off_color.unwrap_or(palette.muted.opacity(0.5));
        let (width, height) = if eye {
            (self.size.eye(), self.size.eye())
        } else {
            self.custom_size.unwrap_or_else(|| self.size.pill())
        };

        let content = if eye {
            // Both glyphs stack, so changing state fades between them.
            let layer = |glyph, opacity: f32| {
                div()
                    .absolute()
                    .inset_0()
                    .opacity(opacity)
                    .child(TextIcon(glyph, width))
            };
            let shown = position.clamp(0., 1.);
            vec![
                layer(EYE, shown).into_any_element(),
                layer(EYE_OFF, 1. - shown).into_any_element(),
            ]
        } else {
            let dot = self.dot_size.unwrap_or(height - 2. * DOT_INSET);
            let inset = (height - dot) / 2.;
            let left = dot_left(position, width, dot, inset);
            let dot_color = if mixed {
                self.dot_color.opacity(MIXED_DOT_OPACITY)
            } else {
                self.dot_color
            };
            let inner = if self.loading {
                let spinner = icon(SPINNER, dot * SPINNER_SCALE)
                    .text_color(on)
                    .with_animation(
                        key("spinner"),
                        Animation::new(SPIN_PERIOD).repeat(),
                        |spinner, turn| {
                            spinner.with_transformation(Transformation::rotate(percentage(turn)))
                        },
                    );
                Some(spinner.into_any_element())
            } else if self.enabled {
                self.on_icon
            } else {
                self.off_icon
            };
            let shrink = dot * (1. - PRESSED_DOT_SCALE) / 2.;
            let scales = self.press_effect == PressEffect::Scale && !inactive;
            let ripples = self.press_effect == PressEffect::Ripple && !inactive;
            let dot = div()
                .id("dot")
                .absolute()
                .left(px(left))
                .top(px(inset))
                .size(px(dot))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(dot_color)
                .text_color(on)
                .when(scales, |element| {
                    element.group_active(GROUP, move |style| {
                        style
                            .left(px(left + shrink))
                            .top(px(inset + shrink))
                            .size(px(dot * PRESSED_DOT_SCALE))
                    })
                })
                .children(inner);
            let ripple = ripples.then(|| {
                div()
                    .id("ripple")
                    .absolute()
                    .inset_0()
                    .rounded_full()
                    .group_active(GROUP, |style| {
                        style.bg(gpui::white().opacity(RIPPLE_OPACITY))
                    })
                    .into_any_element()
            });
            std::iter::once(dot.into_any_element())
                .chain(ripple)
                .collect()
        };

        let track = if self.animate_track {
            track_color(off, on, position)
        } else if self.enabled && !mixed {
            on
        } else {
            off
        };
        let ring = focus_ring(if eye { palette.text } else { off });
        let toggled = if mixed {
            Toggled::Mixed
        } else {
            self.enabled.into()
        };
        let base = self
            .base
            .group(GROUP)
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .map(|toggle| {
                if eye {
                    toggle.rounded_sm()
                } else {
                    toggle.rounded_full().bg(track)
                }
            })
            .children(content);
        let Some((label, on_toggle)) = self.action else {
            return base.into_any_element();
        };
        base
            // A switch is on or off; only a checkbox can be mixed.
            .role(if mixed { Role::CheckBox } else { Role::Switch })
            .aria_label(label)
            .aria_toggled(toggled)
            .report_disabled(self.disabled)
            .map(|toggle| {
                if self.disabled {
                    toggle.opacity(DISABLED_OPACITY).cursor_not_allowed()
                } else {
                    toggle
                        .focusable()
                        .tab_stop(true)
                        .focus_visible(move |style| style.shadow(ring))
                        .when(!inactive, |toggle| toggle.cursor_pointer())
                        .when(self.read_only, |toggle| toggle.opacity(READ_ONLY_OPACITY))
                }
            })
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                let enter = matches!(event, ClickEvent::Keyboard(key) if key.button == KeyboardButton::Enter);
                if !inactive && !enter {
                    on_toggle(window, cx);
                }
            })
            .reveal_on_focus().into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animated_track_uses_the_dot_fraction_without_overshoot() {
        let (off, on) = (rgb(0xff0000), rgb(0x0000ff));
        assert_eq!(track_color(off, on, -0.1), off);
        assert_eq!(track_color(off, on, 1.1), on);
        assert_eq!(
            track_color(off, on, 0.5),
            Rgba {
                r: 0.5,
                g: 0.,
                b: 0.5,
                a: 1.
            }
        );
    }

    #[test]
    fn the_dot_stays_inside_every_track() {
        for size in [
            ToggleSize::Xs,
            ToggleSize::Sm,
            ToggleSize::Md,
            ToggleSize::Lg,
        ] {
            let (width, height) = size.pill();
            let dot = height - 2. * DOT_INSET;
            assert_eq!(dot_left(0., width, dot, DOT_INSET), DOT_INSET);
            assert_eq!(dot_left(1., width, dot, DOT_INSET) + dot, width - DOT_INSET);
            assert_eq!(dot_left(0.5, width, dot, DOT_INSET) + dot / 2., width / 2.);
        }
    }
}
