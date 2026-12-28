//! A controlled checkbox with a separately styled indicator and optional host content.

use super::support::{CHECK, DISABLED_OPACITY, On, TextIcon, focus_ring};
use crate::{HostStyle, a11y::A11yDisabledExt, theme::theme};
use gpui::{
    AnyElement, App, Div, ElementId, FocusHandle, IntoElement, MouseButton, RenderOnce, Role,
    SharedString, Stateful, StyleRefinement, Window, div, prelude::*, px,
};
use std::rc::Rc;

const BOX_SIZE: f32 = 13.;
const RADIUS: f32 = 3.;
const CHECK_SIZE: f32 = 10.;

#[derive(Clone, Default)]
pub struct CheckboxStyle {
    pub base: StyleRefinement,
    pub hover: StyleRefinement,
    pub focus_visible: StyleRefinement,
    pub disabled: StyleRefinement,
    /// The square around the check, before state-specific overrides.
    pub indicator: StyleRefinement,
    pub checked: StyleRefinement,
    pub unchecked: StyleRefinement,
}

#[derive(IntoElement)]
pub struct Checkbox {
    id: ElementId,
    label: SharedString,
    checked: bool,
    disabled: bool,
    mark: Option<AnyElement>,
    focus: Option<FocusHandle>,
    style: Option<Box<CheckboxStyle>>,
    toggle: On<bool>,
}

/// The accessible label is independent of the visible contents. Use `into_div` to append a caption or tooltip.
pub fn checkbox(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Checkbox {
    Checkbox {
        id: id.into(),
        label: label.into(),
        checked,
        disabled: false,
        mark: None,
        focus: None,
        style: None,
        toggle: Rc::new(on_toggle),
    }
}

impl Checkbox {
    #[must_use]
    pub fn disabled(mut self, value: bool) -> Self {
        self.disabled = value;
        self
    }

    #[must_use]
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// Replace the check glyph. It is drawn only when checked.
    #[must_use]
    pub fn mark(mut self, mark: impl IntoElement) -> Self {
        self.mark = Some(mark.into_any_element());
        self
    }

    #[must_use]
    pub fn with_style(mut self, style: CheckboxStyle) -> Self {
        self.style = Some(Box::new(style));
        self
    }

    pub fn into_div(self, window: &Window, cx: &App) -> Stateful<Div> {
        let t = theme(window, cx);
        let style = self.style.as_deref();
        let checked = self.checked;
        let indicator = div()
            .flex_none()
            .size(px(BOX_SIZE))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(RADIUS))
            .border_1()
            .border_color(if checked { t.accent } else { t.muted })
            .when(checked, |box_| {
                box_.bg(t.accent).text_color(t.bg).child(
                    self.mark
                        .unwrap_or_else(|| TextIcon(CHECK, CHECK_SIZE).into_any_element()),
                )
            })
            .host_style(style.map(|s| &s.indicator))
            .host_style(style.map(|s| if checked { &s.checked } else { &s.unchecked }));
        let target = div()
            .id(self.id)
            .debug_selector(|| self.label.to_string())
            .role(Role::CheckBox)
            .aria_label(self.label)
            .aria_toggled(checked.into())
            .report_disabled(self.disabled)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .host_style(style.map(|s| &s.base))
            .child(indicator);
        if self.disabled {
            return target
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .opacity(DISABLED_OPACITY)
                .cursor_not_allowed()
                .host_style(style.map(|s| &s.disabled));
        }
        target
            .tab_index(0)
            .when_some(self.focus, |target, focus| {
                target.track_focus(&focus.tab_stop(true))
            })
            .cursor_pointer()
            .when_some(style.filter(|s| s.hover.is_some()), |target, s| {
                target.hover(|_| s.hover.clone())
            })
            .focus_visible(|base| match style {
                Some(s) if s.focus_visible.is_some() => s.focus_visible.clone(),
                _ => base.shadow(focus_ring(t.border)),
            })
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                (self.toggle)(!checked, window, cx);
            })
    }
}
impl RenderOnce for Checkbox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.into_div(window, cx)
    }
}
