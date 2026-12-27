//! Visual content for a colour choice. The containing segment or button owns interaction.

use crate::{HostStyle, theme::theme};
use gpui::{
    AnyElement, App, Hsla, IntoElement, RenderOnce, StyleRefinement, Window, div, prelude::*, px,
};

const CHIP: f32 = 21.;
const RING: f32 = 29.;

#[derive(Default, Clone)]
pub struct SwatchStyle {
    pub chip: StyleRefinement,
    pub ring: StyleRefinement,
    pub selected: StyleRefinement,
}

#[derive(IntoElement)]
pub struct ColorSwatch {
    color: Option<Hsla>,
    selected: bool,
    style: Option<Box<SwatchStyle>>,
    empty: Option<AnyElement>,
}

/// Use `None` for a no-fill choice. Supply a name and selection semantics on the parent.
pub fn color_swatch(color: Option<Hsla>, selected: bool) -> ColorSwatch {
    ColorSwatch {
        color,
        selected,
        style: None,
        empty: None,
    }
}
impl ColorSwatch {
    #[must_use]
    pub fn with_style(mut self, style: SwatchStyle) -> Self {
        self.style = Some(Box::new(style));
        self
    }

    #[must_use]
    pub fn empty_mark(mut self, mark: impl IntoElement) -> Self {
        self.empty = Some(mark.into_any_element());
        self
    }
}
impl RenderOnce for ColorSwatch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = theme(window, cx);
        let style = self.style.as_deref();
        let chip = div()
            .flex_none()
            .size(px(CHIP))
            .rounded_full()
            .border_1()
            .border_color(t.border)
            .when_some(self.color, |chip, color| chip.bg(color))
            .when(self.color.is_none(), |chip| {
                chip.flex().items_center().justify_center().child(
                    self.empty
                        .unwrap_or_else(|| div().text_color(t.muted).child("∕").into_any_element()),
                )
            })
            .host_style(style.map(|s| &s.chip));
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(RING))
            .rounded_full()
            .host_style(style.map(|s| &s.ring))
            .when(self.selected, |ring| {
                ring.border_2()
                    .border_color(t.text)
                    .host_style(style.map(|s| &s.selected))
            })
            .child(chip)
    }
}
