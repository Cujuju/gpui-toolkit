//! Joined buttons that act alone or as one selection.

use super::support::{Action, TextDirection, focus_ring, inset_ring, row};
use crate::HostStyle;
use crate::{a11y::A11yDisabledExt, hooks::FocusScrollExt, theme::theme, tooltip::native_tooltip};
use cujuju_core::list::{ListMove, move_in_list};
use gpui::{
    AnyElement, AnyView, App, ElementId, FocusHandle, FontWeight, Global, KeyDownEvent, Pixels,
    Rgba, Role, SharedString, Window, div, prelude::*, px,
};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    time::Duration,
};

const RADIUS: f32 = 4.;
const BORDER: f32 = 1.;
const DISABLED_OPACITY: f32 = 0.4;
const HOVER_OPACITY: f32 = 0.04;
const ACTIVE_BORDER_SHADE: f32 = 0.2;
const TOOLTIP_DELAY: Duration = Duration::from_millis(600);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SegSize {
    Xs,
    Sm,
    #[default]
    Md,
}

struct SegMetrics {
    height: f32,
    padding_x: f32,
    font_size: f32,
}

impl SegSize {
    fn metrics(self) -> SegMetrics {
        let (height, padding_x, font_size) = match self {
            Self::Xs => (20., 6., 10.),
            Self::Sm => (24., 8., 10.),
            Self::Md => (28., 12., 12.),
        };
        SegMetrics {
            height,
            padding_x,
            font_size,
        }
    }
}

type BuildTooltip = Rc<dyn Fn(SharedString, &mut Window, &mut App) -> AnyView>;

/// How segment hints appear. Set it once for the application to use its own tooltip.
#[derive(Clone)]
pub struct SegTooltips {
    pub delay: Duration,
    pub build: BuildTooltip,
}

impl Global for SegTooltips {}

impl Default for SegTooltips {
    fn default() -> Self {
        Self {
            delay: TOOLTIP_DELAY,
            build: Rc::new(|text, _, cx| {
                cx.new(|_| crate::tooltip::TextHint::new(text, Default::default()))
                    .into()
            }),
        }
    }
}

pub(crate) fn hint(text: SharedString) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    crate::tooltip::text_tooltip(text, Default::default())
}

/// One segment. On its own it is a button; inside a [`SegGroup`] it joins its neighbors.
#[derive(IntoElement)]
pub struct SegButton {
    id: ElementId,
    label: SharedString,
    content: Option<AnyElement>,
    accessible_label: Option<SharedString>,
    active: bool,
    disabled: bool,
    on_click: Option<Action>,
    size: SegSize,
    height: Option<f32>,
    padding_x: Option<f32>,
    font_size: Option<f32>,
    min_width: Option<f32>,
    reserve_bold_width: bool,
    title: Option<SharedString>,
    shortcut: Option<SharedString>,
    tooltip_delay: Option<Duration>,
    place: Place,
}

/// What the group tells a segment about its position.
struct Place {
    style: Option<Rc<SegStyle>>,
    first: bool,
    last: bool,
    after_active: bool,
    role: SegRole,
    focus: Option<FocusHandle>,
    track: Option<SegTrack>,
}

pub fn seg_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> SegButton {
    SegButton {
        id: id.into(),
        label: label.into(),
        content: None,
        accessible_label: None,
        active: false,
        disabled: false,
        on_click: None,
        size: SegSize::default(),
        height: None,
        padding_x: None,
        font_size: None,
        min_width: None,
        reserve_bold_width: true,
        title: None,
        shortcut: None,
        tooltip_delay: None,
        place: Place {
            style: None,
            first: true,
            last: true,
            after_active: false,
            role: SegRole::Buttons,
            focus: None,
            track: None,
        },
    }
}

impl SegButton {
    /// Role of a standalone segment. A containing group supplies its own role and navigation.
    #[must_use]
    pub fn role(mut self, role: SegRole) -> Self {
        self.place.role = role;
        self
    }

    /// A local style takes precedence over the group style.
    #[must_use]
    pub fn with_style(mut self, style: SegStyle) -> Self {
        self.place.style = Some(Rc::new(style));
        self
    }

    /// Report the host's keyboard binding to assistive technology.
    #[must_use]
    pub fn shortcut(mut self, keys: impl Into<SharedString>) -> Self {
        self.shortcut = Some(keys.into());
        self
    }

    #[must_use]
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub fn on_click(mut self, on_click: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(on_click));
        self
    }

    #[must_use]
    pub fn size(mut self, size: SegSize) -> Self {
        self.size = size;
        self
    }

    #[must_use]
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    #[must_use]
    pub fn padding_x(mut self, padding: f32) -> Self {
        self.padding_x = Some(padding);
        self
    }

    #[must_use]
    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = Some(size);
        self
    }

    #[must_use]
    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = Some(width);
        self
    }

    /// Keeps the width steady when the label turns bold. On by default.
    #[must_use]
    pub fn reserve_bold_width(mut self, reserve: bool) -> Self {
        self.reserve_bold_width = reserve;
        self
    }

    /// Shows this in place of the label. The label still names the button.
    #[must_use]
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    #[must_use]
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessible_label = Some(label.into());
        self
    }

    /// A hint shown on hover.
    #[must_use]
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    #[must_use]
    pub fn tooltip_delay(mut self, delay: Duration) -> Self {
        self.tooltip_delay = Some(delay);
        self
    }
}

impl RenderOnce for SegButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = theme(window, cx);
        let rtl = TextDirection::is_rtl(cx);
        let metrics = self.size.metrics();
        let place = self.place;
        let track = place.track;
        let shade: Rgba = gpui::black().opacity(ACTIVE_BORDER_SHADE).into();
        let (background, border, text) = if self.active {
            (
                palette.green,
                palette.green.blend(shade),
                gpui::white().into(),
            )
        } else {
            (palette.surface_2, palette.border, palette.muted)
        };
        let background = if track.is_some() && !self.active {
            gpui::transparent_black().into()
        } else {
            background
        };
        let inner_radius = px(track.map_or(0., |track| track.inner_radius));
        let outer = px(RADIUS);
        let (start, end) = (
            if place.first { outer } else { inner_radius },
            if place.last { outer } else { inner_radius },
        );
        let (left, right) = if rtl { (end, start) } else { (start, end) };
        let joined = !place.first && track.is_none();
        // Without stacking order, the neighbor after the active segment gives up its own edge.
        let yields_edge = joined && place.after_active;
        let overlap = px(if joined && !yields_edge { -BORDER } else { 0. });
        let radio = place.role == SegRole::Radio;
        let name = self.accessible_label.unwrap_or_else(|| self.label.clone());
        let reserve = self.reserve_bold_width.then(|| {
            div()
                .h_0()
                .overflow_hidden()
                .invisible()
                .font_weight(FontWeight::SEMIBOLD)
                .child(self.label.clone())
        });
        let tooltips = cx.try_global::<SegTooltips>().cloned().unwrap_or_default();
        let (disabled, active, on_click) = (self.disabled, self.active, self.on_click);

        div()
            .id(self.id)
            .role(if radio {
                Role::RadioButton
            } else {
                Role::Button
            })
            .debug_selector(|| self.title.as_ref().unwrap_or(&name).to_string())
            .aria_label(name)
            .when_some(self.shortcut, |button, keys| button.aria_keyshortcuts(keys))
            .aria_toggled(active.into())
            .report_disabled(disabled)
            .flex()
            .flex_none()
            .flex_col()
            .items_center()
            .justify_center()
            .h(px(self.height.unwrap_or(metrics.height)))
            .px(px(self.padding_x.unwrap_or(metrics.padding_x)))
            .text_size(px(self.font_size.unwrap_or(metrics.font_size)))
            .line_height(gpui::relative(1.))
            .whitespace_nowrap()
            .when_some(self.min_width, |button, width| {
                button.min_w(px(if yields_edge { width - BORDER } else { width }))
            })
            .bg(background)
            .text_color(text)
            .when(active, |button| button.font_weight(FontWeight::SEMIBOLD))
            .rounded_tl(left)
            .rounded_bl(left)
            .rounded_tr(right)
            .rounded_br(right)
            .when(track.is_none(), |button| {
                button.border_1().border_color(border)
            })
            .when(yields_edge, |button| {
                if rtl {
                    button.border_r_0()
                } else {
                    button.border_l_0()
                }
            })
            .map(|button| {
                if rtl {
                    button.mr(overlap)
                } else {
                    button.ml(overlap)
                }
            })
            .when_some(
                track.and_then(|track| track.active_ring).filter(|_| active),
                |button, (color, width)| button.shadow(vec![inset_ring(color, width)]),
            )
            .host_style(
                place
                    .style
                    .as_ref()
                    .map(|s| if active { &s.active } else { &s.inactive }),
            )
            .map(|button| {
                if disabled {
                    return button.opacity(DISABLED_OPACITY).cursor_not_allowed();
                }
                let button = match place.focus {
                    Some(focus) => button.track_focus(&focus),
                    None => button.focusable().tab_stop(true),
                };
                let hover = place.style.as_ref().and_then(|s| s.hover.clone());
                let focus = place.style.as_ref().and_then(|s| s.focus_visible.clone());
                button
                    .cursor_pointer()
                    .when(!active, |button| {
                        button.hover(move |style| {
                            hover.unwrap_or_else(|| {
                                style
                                    .bg(palette.text.opacity(HOVER_OPACITY))
                                    .text_color(palette.text)
                            })
                        })
                    })
                    .focus_visible(move |style| {
                        focus.unwrap_or_else(|| style.shadow(focus_ring(palette.border)))
                    })
            })
            .child(
                self.content
                    .unwrap_or_else(|| self.label.into_any_element()),
            )
            .children(reserve)
            .when_some(self.title, |button, title| {
                let button = button
                    .aria_description(title.clone())
                    .tooltip_show_delay(self.tooltip_delay.unwrap_or(tooltips.delay));
                if let Some(style) = place.style.as_ref().and_then(|s| s.tooltip.clone()) {
                    button.tooltip(crate::tooltip::text_tooltip(title, style))
                } else {
                    button.tooltip(native_tooltip(move |window, cx| {
                        (tooltips.build)(title.clone(), window, cx)
                    }))
                }
            })
            .on_click(move |_, window, cx| {
                if let Some(on_click) = on_click.as_ref().filter(|_| !disabled) {
                    on_click(window, cx);
                }
            })
            .reveal_on_focus()
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SegRole {
    /// Independent toggle buttons, each a tab stop.
    #[default]
    Buttons,
    /// One choice with one tab stop. Left and right arrows move and select.
    Radio,
}

/// Draws the group as a padded track with separate fills instead of a joined strip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SegTrack {
    pub background: Rgba,
    pub radius: f32,
    /// Space between the track's edge and the fills.
    pub inset: f32,
    pub inner_radius: f32,
    /// A ring color and width inside the active fill.
    pub active_ring: Option<(Rgba, f32)>,
}

#[derive(Clone, Default)]
pub struct SegStyle {
    pub active: gpui::StyleRefinement,
    pub inactive: gpui::StyleRefinement,
    pub hover: Option<gpui::StyleRefinement>,
    pub focus_visible: Option<gpui::StyleRefinement>,
    pub tooltip: Option<gpui::StyleRefinement>,
}

/// Segments drawn as one control.
#[derive(IntoElement)]
pub struct SegGroup {
    style: Option<Rc<SegStyle>>,
    id: ElementId,
    label: SharedString,
    role: SegRole,
    track: Option<SegTrack>,
    buttons: Vec<SegButton>,
}

pub fn seg_group(id: impl Into<ElementId>, label: impl Into<SharedString>) -> SegGroup {
    SegGroup {
        id: id.into(),
        label: label.into(),
        role: SegRole::default(),
        style: None,
        track: None,
        buttons: Vec::new(),
    }
}

impl SegGroup {
    #[must_use]
    pub fn with_style(mut self, style: SegStyle) -> Self {
        self.style = Some(Rc::new(style));
        self
    }

    #[must_use]
    pub fn role(mut self, role: SegRole) -> Self {
        self.role = role;
        self
    }

    #[must_use]
    pub fn track(mut self, track: SegTrack) -> Self {
        self.track = Some(track);
        self
    }

    /// Adds segments that carry their own state and action.
    #[must_use]
    pub fn buttons(mut self, buttons: impl IntoIterator<Item = SegButton>) -> Self {
        self.buttons.extend(buttons);
        self
    }

    /// Adds segments that share one value. Choosing the current value reports it again.
    #[must_use]
    pub fn options<T: Clone + PartialEq + 'static>(
        self,
        value: &T,
        options: impl IntoIterator<Item = (T, SegButton)>,
        on_change: impl Fn(&T, &mut Window, &mut App) + 'static,
    ) -> Self {
        let on_change = Rc::new(on_change);
        let buttons = options.into_iter().map(|(option, button)| {
            let on_change = on_change.clone();
            button
                .active(option == *value)
                .on_click(move |window, cx| on_change(&option, window, cx))
        });
        self.buttons(buttons)
    }
}

impl RenderOnce for SegGroup {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let rtl = TextDirection::is_rtl(cx);
        let radio = self.role == SegRole::Radio;
        let len = self.buttons.len();
        let enabled: Rc<[bool]> = self.buttons.iter().map(|button| !button.disabled).collect();
        let active = self.buttons.iter().position(|button| button.active);
        let tab_stop = active
            .filter(|index| enabled[*index])
            .or_else(|| enabled.iter().position(|on| *on));
        let handles = radio.then(|| {
            let key = (self.id.clone(), "focus");
            let handles =
                window.use_keyed_state(key, cx, |_, _| HashMap::<ElementId, FocusHandle>::new());
            // By identity, so focus follows a segment that moves.
            handles.update(cx, |handles, cx| {
                let ids: HashSet<_> = self.buttons.iter().map(|button| &button.id).collect();
                handles.retain(|id, _| ids.contains(id));
                let of = |button: &SegButton| {
                    let handle = handles.entry(button.id.clone());
                    handle.or_insert_with(|| cx.focus_handle()).clone()
                };
                self.buttons.iter().map(of).collect::<Rc<[FocusHandle]>>()
            })
        });
        let actions: Rc<[Option<Action>]> = self
            .buttons
            .iter()
            .map(|button| button.on_click.clone())
            .collect();
        let role = self.role;
        let track = self.track;

        let buttons = self
            .buttons
            .into_iter()
            .enumerate()
            .map(|(index, mut button)| {
                button.place = Place {
                    style: button.place.style.or_else(|| self.style.clone()),
                    first: index == 0,
                    last: index + 1 == len,
                    after_active: index > 0 && active == Some(index - 1),
                    role,
                    focus: handles
                        .as_ref()
                        .map(|handles| handles[index].clone().tab_stop(tab_stop == Some(index))),
                    track,
                };
                button
            });
        let buttons: Vec<_> = buttons.collect();

        row(rtl)
            .id(self.id)
            .role(if radio { Role::RadioGroup } else { Role::Group })
            .aria_label(self.label)
            .when_some(track, |group, track| {
                group
                    .p(px(track.inset))
                    .rounded(px(track.radius))
                    .bg(track.background)
            })
            .children(buttons)
            .when_some(handles, |group, handles| {
                group.on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let movement = match event.keystroke.key.as_str() {
                        _ if event.keystroke.modifiers.modified() => return,
                        "left" if rtl => ListMove::Next,
                        "right" if rtl => ListMove::Previous,
                        "left" => ListMove::Previous,
                        "right" => ListMove::Next,
                        _ => return,
                    };
                    let Some(from) = handles.iter().position(|handle| handle.is_focused(window))
                    else {
                        return;
                    };
                    cx.stop_propagation();
                    let next = move_in_list(len, Some(from), movement, |index| enabled[index]);
                    if let Some(next) = next {
                        window.focus(&handles[next], cx);
                        if let Some(action) = &actions[next] {
                            action(window, cx);
                        }
                    }
                })
            })
    }
}

/// The height of a segment, for lining up neighbors.
#[must_use]
pub fn seg_height(size: SegSize) -> Pixels {
    px(size.metrics().height)
}
