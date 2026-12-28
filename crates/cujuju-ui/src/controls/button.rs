//! A host-styled button target. Supply the visible text, icon or other children on the returned div.

use super::support::OnRef;
use crate::{HostStyle, a11y::A11yDisabledExt};
use gpui::{
    App, ClickEvent, Div, ElementId, Role, SharedString, Stateful, StyleRefinement, Window, div,
    prelude::*,
};
use std::rc::Rc;

const DISABLED_OPACITY: f32 = 0.45;

#[derive(Default, Clone)]
pub struct ButtonStyle {
    pub base: StyleRefinement,
    pub hover: StyleRefinement,
    pub focus_visible: StyleRefinement,
    pub disabled: StyleRefinement,
}

pub struct Button {
    target: Stateful<Div>,
    label: SharedString,
    style: Option<Box<ButtonStyle>>,
    pub(super) disabled: bool,
    switch: Option<bool>,
    click: Option<OnRef<ClickEvent>>,
}

/// The accessible name also identifies this target in GPUI tests.
pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    button_from(div().id(id), label)
}

/// Keep the host target's ID, layout and content. Attach activation through the builder
/// so disabled targets cannot invoke it. Define hover and focus styles in one place,
/// either on the target or in the corresponding `ButtonStyle` fields.
pub fn button_from(target: Stateful<Div>, label: impl Into<SharedString>) -> Button {
    Button {
        target,
        label: label.into(),
        style: None,
        disabled: false,
        switch: None,
        click: None,
    }
}

impl Button {
    pub(super) fn with_switch_state(mut self, checked: bool) -> Self {
        self.switch = Some(checked);
        self
    }

    #[must_use]
    pub fn with_style(mut self, style: ButtonStyle) -> Self {
        self.style = Some(Box::new(style));
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub fn on_click(
        mut self,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.click = Some(Rc::new(click));
        self
    }

    /// Only enabled targets receive the callback. Handlers added directly to the div are host-owned.
    pub fn into_div(self) -> Stateful<Div> {
        let target = self
            .target
            .debug_selector(|| self.label.to_string())
            .map(|d| match self.switch {
                Some(checked) => d.role(Role::Switch).aria_toggled(checked.into()),
                None => d.role(Role::Button),
            })
            .aria_label(self.label)
            .report_disabled(self.disabled)
            .host_style(self.style.as_ref().map(|s| &s.base));
        if self.disabled {
            return target
                .tab_stop(false)
                .opacity(DISABLED_OPACITY)
                .host_style(self.style.as_ref().map(|s| &s.disabled));
        }
        target
            .tab_index(0)
            .cursor_pointer()
            .when_some(self.style, |target, style| {
                let ButtonStyle {
                    hover,
                    focus_visible,
                    ..
                } = *style;
                target
                    .when(hover.is_some(), |target| target.hover(move |_| hover))
                    .when(focus_visible.is_some(), |target| {
                        target.focus_visible(move |_| focus_visible)
                    })
            })
            .when_some(self.click, |target, click| {
                target.on_click(move |event, w, cx| click(event, w, cx))
            })
    }
}
