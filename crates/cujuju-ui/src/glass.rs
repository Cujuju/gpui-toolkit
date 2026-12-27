//! Tinted surfaces for panels and menus.
//!
//! GPUI blurs only what lies behind a window. A surface over other content in the same window
//! uses `GlassBackdrop::Opaque`, which keeps text readable. Use `GlassBackdrop::WindowBlur`
//! where the desktop shows through, after `set_window_blur`.

use crate::HostStyle;
use crate::{hooks::FocusScrollExt, slider::slider, theme::theme};
pub use cujuju_core::glass::{MenuTintKnobs, MenuTintPreset, TintKnob};
use gpui::{
    AnyElement, App, BoxShadow, Div, ElementId, Global, Hsla, Rgba, Role, ScrollHandle,
    SharedString, Window, WindowBackgroundAppearance, black, div, prelude::*, px, rgb, white,
};
use std::rc::Rc;

const MENU_RADIUS: f32 = 8.;
const PANEL_RADIUS: f32 = 12.;
const HEADER_PADDING_X: f32 = 14.;
const HEADER_PADDING_Y: f32 = 10.;
const HEADER_GAP: f32 = 8.;
const ACTION_GAP: f32 = 6.;
const CLOSE_SIZE: f32 = 22.;
const PANEL_ALPHA: f32 = 0.35;
const PANEL_BORDER_WHITE: f32 = 0.14;
/// Above this luminance, black text contrasts more than white.
const DARK_INK_LUMINANCE: f32 = 0.179;
/// The WCAG AA minimum for normal text.
const TEXT_CONTRAST: f32 = 4.5;
const INK_STEPS: u8 = 20;
const PRESET_WARNING: u32 = 0xf59e0b;
const PREVIEW_HEIGHT: f32 = 44.;

/// What lies behind a glass surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlassBackdrop {
    /// Paints a solid tint. Use this inside a window.
    #[default]
    Opaque,
    /// Lets the blurred desktop show through a window prepared by `set_window_blur`.
    WindowBlur,
}

/// Colors used inside a glass menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassMenuPalette {
    pub text: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub border: Hsla,
    /// Hovered rows and chips.
    pub surface_raised: Hsla,
    pub input_bg: Hsla,
    /// Opaque backing for content that stays in place while a menu scrolls.
    pub chrome_bg: Hsla,
}

/// Replaces selected menu colors. Unset fields follow the host theme.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GlassMenuOverrides {
    pub text: Option<Hsla>,
    pub text_secondary: Option<Hsla>,
    pub text_muted: Option<Hsla>,
    pub border: Option<Hsla>,
    pub surface_raised: Option<Hsla>,
    pub input_bg: Option<Hsla>,
    pub chrome_bg: Option<Hsla>,
}

/// App-wide menu appearance.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GlassStyle {
    pub knobs: MenuTintKnobs,
    pub overrides: GlassMenuOverrides,
}

impl Global for GlassStyle {}

impl GlassStyle {
    pub fn current(cx: &App) -> Self {
        cx.try_global().copied().unwrap_or_default()
    }

    pub fn apply(mut self, cx: &mut App) {
        self.knobs = self.knobs.normalized();
        cx.set_global(self);
        cx.refresh_windows();
    }
}

fn luminance(color: Rgba) -> f32 {
    let linear = |channel: f32| {
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Black or white, whichever reads better on `background`.
fn ink_on(background: Rgba) -> Hsla {
    if luminance(background) > DARK_INK_LUMINANCE {
        black()
    } else {
        white()
    }
}

/// Mixes `color` with black or white only as far as text on `background` needs.
pub(crate) fn readable(color: Rgba, background: Hsla) -> Hsla {
    let background = background.to_rgb();
    let ink = ink_on(background);
    (0..=INK_STEPS)
        .map(|step| {
            let share = step as f32 / INK_STEPS as f32;
            Hsla::from(color).blend(ink.opacity(share))
        })
        .find(|mixed| contrast(mixed.to_rgb(), background) >= TEXT_CONTRAST)
        .unwrap_or(ink)
}

fn tint(knobs: MenuTintKnobs, window: &Window, cx: &App) -> Rgba {
    let surface = theme(window, cx).surface;
    let [r, g, b] = knobs.tint([surface.r, surface.g, surface.b]);
    Rgba { r, g, b, a: 1. }
}

pub fn menu_palette(window: &Window, cx: &App) -> GlassMenuPalette {
    let style = GlassStyle::current(cx);
    let custom = style.overrides;
    let tint = tint(style.knobs, window, cx);
    let ink = ink_on(tint);
    GlassMenuPalette {
        text: custom.text.unwrap_or(ink.opacity(0.95)),
        text_secondary: custom.text_secondary.unwrap_or(ink.opacity(0.78)),
        text_muted: custom.text_muted.unwrap_or(ink.opacity(0.65)),
        border: custom.border.unwrap_or(ink.opacity(0.18)),
        surface_raised: custom.surface_raised.unwrap_or(ink.opacity(0.1)),
        input_bg: custom.input_bg.unwrap_or(ink.opacity(0.08)),
        chrome_bg: custom.chrome_bg.unwrap_or(tint.into()),
    }
}

/// Menu colors for plain surfaces, taken from the host theme.
pub(crate) fn host_palette(window: &Window, cx: &App) -> GlassMenuPalette {
    let host = theme(window, cx);
    GlassMenuPalette {
        text: host.text.into(),
        text_secondary: host.muted.into(),
        text_muted: host.muted.into(),
        border: host.border.into(),
        surface_raised: host.surface_2.into(),
        input_bg: host.bg.into(),
        chrome_bg: host.surface.into(),
    }
}

/// True on platforms where GPUI can ask for desktop blur. The system may still decline: Windows
/// needs build 17763 or later, and GPUI does not report the outcome. Linux support depends on
/// the compositor, so it counts as unavailable.
pub fn can_request_window_blur() -> bool {
    cfg!(any(target_os = "windows", target_os = "macos"))
}

/// Asks for desktop blur, or turns it off, and returns the backdrop surfaces should use. Offer
/// users a way to turn it off, because a declined request leaves the window see-through.
pub fn set_window_blur(enabled: bool, window: &Window) -> GlassBackdrop {
    if enabled && can_request_window_blur() {
        window.set_background_appearance(WindowBackgroundAppearance::Blurred);
        GlassBackdrop::WindowBlur
    } else {
        window.set_background_appearance(WindowBackgroundAppearance::Opaque);
        GlassBackdrop::Opaque
    }
}

fn drop_shadows() -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.), px(16.), black().opacity(0.55)).blur_radius(px(48.)),
        BoxShadow::new(px(0.), px(2.), black().opacity(0.35)).blur_radius(px(6.)),
    ]
}

fn edge_light(offset: f32, color: Hsla) -> BoxShadow {
    BoxShadow::new(px(0.), px(offset), color).inset()
}

/// A container in the host surface color.
pub fn glass_panel(backdrop: GlassBackdrop, window: &Window, cx: &App) -> Div {
    let palette = theme(window, cx);
    let border: Hsla = palette.border.into();
    let surface: Hsla = palette.surface.into();
    let mut shadows = drop_shadows();
    shadows.push(edge_light(1., white().opacity(0.08)));
    div()
        .rounded(px(PANEL_RADIUS))
        .border_1()
        .border_color(border.blend(white().opacity(PANEL_BORDER_WHITE)))
        .bg(match backdrop {
            GlassBackdrop::Opaque => surface,
            GlassBackdrop::WindowBlur => surface.opacity(PANEL_ALPHA),
        })
        .shadow(shadows)
        .text_color(palette.text)
}

fn menu_surface(backdrop: GlassBackdrop, window: &Window, cx: &App) -> Div {
    let style = GlassStyle::current(cx);
    let palette = menu_palette(window, cx);
    let tint: Hsla = tint(style.knobs, window, cx).into();
    let mut shadows = drop_shadows();
    shadows.push(edge_light(1., white().opacity(0.22)));
    shadows.push(edge_light(-1., black().opacity(0.14)));
    div()
        .rounded(px(MENU_RADIUS))
        .border_1()
        .border_color(palette.border)
        .bg(match backdrop {
            GlassBackdrop::Opaque => tint,
            GlassBackdrop::WindowBlur => tint.opacity(style.knobs.alpha / 100.),
        })
        .shadow(shadows)
        .text_color(palette.text)
}

type OnClose = Rc<dyn Fn(&mut Window, &mut App)>;

/// A menu shell with an optional header, a scrolling body and an optional footer.
#[derive(IntoElement)]
pub struct GlassMenu {
    surface_style: Option<Box<gpui::StyleRefinement>>,
    id: ElementId,
    title: Option<AnyElement>,
    actions: Vec<AnyElement>,
    on_close: Option<OnClose>,
    header_divider: bool,
    plain: bool,
    overflow_visible: bool,
    scroll_panel: bool,
    backdrop: GlassBackdrop,
    scroll: Option<ScrollHandle>,
    pinned: Option<AnyElement>,
    footer: Option<AnyElement>,
    children: Vec<AnyElement>,
}

pub fn glass_menu(id: impl Into<ElementId>) -> GlassMenu {
    GlassMenu {
        surface_style: None,
        id: id.into(),
        title: None,
        actions: Vec::new(),
        on_close: None,
        header_divider: true,
        plain: false,
        overflow_visible: false,
        scroll_panel: false,
        backdrop: GlassBackdrop::default(),
        scroll: None,
        pinned: None,
        footer: None,
        children: Vec::new(),
    }
}

impl GlassMenu {
    pub(crate) fn scroll_panel(mut self, enabled: bool) -> Self {
        self.scroll_panel = enabled;
        self
    }

    pub(crate) fn surface_style(mut self, style: Option<Box<gpui::StyleRefinement>>) -> Self {
        self.surface_style = style;
        self
    }

    /// Long text is shortened with an ellipsis. An empty title counts as omitted.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        let title = title.into();
        self.title = (!title.is_empty()).then(|| {
            div()
                .id("title")
                .role(Role::Heading)
                .aria_label(title.clone())
                .truncate()
                .child(title)
                .into_any_element()
        });
        self
    }

    /// A custom title, which may span several lines.
    pub fn title_element(mut self, title: impl IntoElement) -> Self {
        self.title = Some(title.into_any_element());
        self
    }

    /// Adds a control at the right of the header.
    pub fn header_action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// Adds a Close button to the header.
    pub fn on_close(mut self, listener: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(listener));
        self
    }

    pub fn header_divider(mut self, divider: bool) -> Self {
        self.header_divider = divider;
        self
    }

    /// Uses the host surface instead of the menu tint.
    pub fn plain(mut self) -> Self {
        self.plain = true;
        self
    }

    /// Lets the header, pinned content and footer extend past the shell. The body still scrolls.
    pub fn overflow_visible(mut self) -> Self {
        self.overflow_visible = true;
        self
    }

    pub fn backdrop(mut self, backdrop: GlassBackdrop) -> Self {
        self.backdrop = backdrop;
        self
    }

    pub fn track_scroll(mut self, scroll: &ScrollHandle) -> Self {
        self.scroll = Some(scroll.clone());
        self
    }

    /// Stays in place above the scrolling body, for example a search field.
    pub fn pinned(mut self, pinned: impl IntoElement) -> Self {
        self.pinned = Some(pinned.into_any_element());
        self
    }

    /// Stays in place below the scrolling body.
    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }
}

impl ParentElement for GlassMenu {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

fn close_button(on_close: OnClose, palette: GlassMenuPalette) -> impl IntoElement {
    div()
        .id("close")
        .debug_selector(|| "glass-menu-close".into())
        .focusable()
        .tab_stop(true)
        .role(Role::Button)
        .aria_label("Close")
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(CLOSE_SIZE))
        .rounded_sm()
        .border_1()
        .border_color(gpui::transparent_black())
        .text_color(palette.text_secondary)
        .hover(move |style| style.bg(palette.surface_raised).text_color(palette.text))
        .focus_visible(move |style| style.border_color(palette.text))
        .cursor_pointer()
        .child("×")
        .on_click(move |_, window, cx| on_close(window, cx))
}

pub(crate) fn plain_menu_surface(window: &Window, cx: &App) -> Div {
    let host = theme(window, cx);
    div()
        .rounded(px(MENU_RADIUS))
        .border_1()
        .border_color(host.border)
        .bg(host.surface)
        .shadow(drop_shadows())
        .text_color(host.text)
}

impl RenderOnce for GlassMenu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (surface, palette) = if self.plain {
            let surface = plain_menu_surface(window, cx);
            (surface, host_palette(window, cx))
        } else {
            (
                menu_surface(self.backdrop, window, cx),
                menu_palette(window, cx),
            )
        };

        let has_header =
            self.title.is_some() || !self.actions.is_empty() || self.on_close.is_some();
        let header = has_header.then(|| {
            div()
                .debug_selector(|| "glass-menu-header".into())
                .flex_none()
                .flex()
                .items_center()
                .gap(px(HEADER_GAP))
                .px(px(HEADER_PADDING_X))
                .py(px(HEADER_PADDING_Y))
                .when(self.header_divider, |header| {
                    header.border_b_1().border_color(palette.border)
                })
                .child(div().flex_1().min_w_0().children(self.title))
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(ACTION_GAP))
                        .children(self.actions)
                        .children(self.on_close.map(|close| close_button(close, palette))),
                )
        });
        let surface = surface
            .id(self.id)
            .flex()
            .flex_col()
            .min_h_0()
            .text_sm()
            .host_style(self.surface_style.as_deref());
        // Search fields and headers stay pinned outside the row scroller.
        if self.scroll_panel && !has_header && self.pinned.is_none() && self.footer.is_none() {
            return surface
                .overflow_y_scroll()
                .when_some(self.scroll, |panel, scroll| panel.track_scroll(&scroll))
                .children(self.children);
        }
        let body = div()
            .id("body")
            .flex()
            .flex_col()
            .min_h_0()
            .overflow_y_scroll()
            .when_some(self.scroll, |body, scroll| body.track_scroll(&scroll))
            .children(self.children);
        surface
            .when(!self.overflow_visible, |menu| menu.overflow_hidden())
            .children(header)
            .children(self.pinned.map(|pinned| div().flex_none().child(pinned)))
            .child(body)
            .children(self.footer.map(|footer| div().flex_none().child(footer)))
    }
}

fn preset_color(preset: MenuTintPreset, window: &Window, cx: &App) -> Hsla {
    let palette = theme(window, cx);
    match preset {
        MenuTintPreset::SmokedNavy => palette.accent,
        MenuTintPreset::Frost => palette.green,
        MenuTintPreset::Vapor => rgb(PRESET_WARNING),
        MenuTintPreset::Ink => palette.red,
        MenuTintPreset::Stone => palette.muted,
    }
    .into()
}

type OnKnobs = Rc<dyn Fn(MenuTintKnobs, &mut Window, &mut App)>;

/// Settings controls for the menu tint. Changes apply to the whole app at once.
#[derive(IntoElement)]
pub struct MenuTintSection {
    on_change: OnKnobs,
}

/// `on_change` receives each new value so the host can save `MenuTintKnobs::to_json`.
pub fn menu_tint_section(
    on_change: impl Fn(MenuTintKnobs, &mut Window, &mut App) + 'static,
) -> MenuTintSection {
    MenuTintSection {
        on_change: Rc::new(on_change),
    }
}

/// Backdrop saturation and blur strength have no control because GPUI cannot apply them. Their
/// saved values are kept.
const EDITABLE: [(TintKnob, &str, &str); 3] = [
    (
        TintKnob::Darken,
        "Darken",
        "How much black is mixed into the surface color. Higher values make menus darker.",
    ),
    (
        TintKnob::Alpha,
        "Opacity",
        "How strongly the tint covers a blurred window. Menus inside a window stay opaque.",
    ),
    (
        TintKnob::Saturate,
        "Saturation",
        "How colorful the tint is. 0 is gray and 1 keeps the theme color.",
    ),
];

impl RenderOnce for MenuTintSection {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = theme(window, cx);
        let knobs = GlassStyle::current(cx).knobs;
        let active = knobs.preset();
        let on_change = self.on_change;
        let commit = Rc::new(
            move |knobs: MenuTintKnobs, window: &mut Window, cx: &mut App| {
                GlassStyle {
                    knobs,
                    ..GlassStyle::current(cx)
                }
                .apply(cx);
                on_change(knobs.normalized(), window, cx);
            },
        );

        let sliders = EDITABLE.map(|(knob, label, help)| {
            let ticks = MenuTintPreset::ticks(knob)
                .into_iter()
                .map(|(value, preset)| (value, preset_color(preset, window, cx)))
                .collect();
            let commit = commit.clone();
            let change = move |value: f32, window: &mut Window, cx: &mut App| {
                let mut knobs = GlassStyle::current(cx).knobs;
                knobs.set(knob, value);
                commit(knobs, window, cx);
            };
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(label)
                        .child(knob.format(knobs.get(knob))),
                )
                .child(
                    slider(label, label, knobs.get(knob), knob.range(), change)
                        .step(knob.step())
                        .ticks(ticks),
                )
                .child(div().text_xs().text_color(palette.muted).child(help))
        });

        let presets = MenuTintPreset::ALL.map(|preset| {
            let commit = commit.clone();
            let selected = active == Some(preset);
            div()
                .id(preset.name())
                .debug_selector(move || preset.name().into())
                .focusable()
                .tab_stop(true)
                .role(Role::Button)
                .aria_label(preset.name())
                .aria_toggled(selected.into())
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py_1()
                .rounded_full()
                .border_1()
                .border_color(if selected {
                    palette.accent
                } else {
                    palette.border
                })
                .hover(move |style| style.bg(palette.surface_2))
                .focus_visible(move |style| style.border_color(palette.text))
                .cursor_pointer()
                .child(
                    div()
                        .size_2()
                        .rounded_full()
                        .bg(preset_color(preset, window, cx)),
                )
                .child(preset.name())
                .on_click(move |_, window, cx| commit(preset.knobs(), window, cx))
                .reveal_on_focus()
        });

        let color: Hsla = tint(knobs, window, cx).into();
        let text = menu_palette(window, cx).text;
        let sample = |name: &'static str, backdrop: Option<Hsla>| {
            let label = backdrop.map_or(text, |backdrop| {
                ink_on(backdrop.blend(color.opacity(knobs.alpha / 100.)).to_rgb())
            });
            div()
                .flex_1()
                .h(px(PREVIEW_HEIGHT))
                .rounded_md()
                .overflow_hidden()
                .when_some(backdrop, |sample, backdrop| sample.bg(backdrop))
                .child(
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(if backdrop.is_some() {
                            color.opacity(knobs.alpha / 100.)
                        } else {
                            color
                        })
                        .text_color(label)
                        .child(name),
                )
        };

        div()
            .id("menu-tint")
            .role(Role::Group)
            .aria_label("Menu tint")
            .flex()
            .flex_col()
            .gap_4()
            .text_sm()
            .text_color(palette.text)
            .child(
                div().flex().flex_col().gap_1().child("Menu tint").child(
                    div()
                        .text_xs()
                        .text_color(palette.muted)
                        .child("Adjust the tint of menus. The base color comes from the theme."),
                ),
            )
            .children(sliders)
            .child(div().flex().flex_wrap().gap_2().children(presets))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(sample("Menu", None))
                    .child(sample("Over black", Some(black())))
                    .child(sample("Over white", Some(white()))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colored_text_keeps_its_hue_until_contrast_needs_more_ink() {
        for (color, background, unchanged) in [
            (0xef4444, 0x11141e, true),
            (0xb52539, 0xffffff, true),
            (0xb52539, 0xa6a6a6, false),
            (0xef4444, 0x808080, false),
        ] {
            let text = readable(rgb(color), rgb(background).into()).to_rgb();
            assert!(contrast(text, rgb(background)) >= TEXT_CONTRAST - 0.01);
            assert_eq!(contrast(text, rgb(color)) < 1.01, unchanged, "{color:x}");
        }
    }
}
