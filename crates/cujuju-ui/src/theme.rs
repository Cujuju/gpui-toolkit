//! Shared playground tokens. Hosts may install their own palette with Theme::apply.
use gpui::{App, Global, Rgba, WindowAppearance, rgb};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub bg: Rgba,
    pub surface: Rgba,
    pub surface_2: Rgba,
    pub border: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    pub accent: Rgba,
    pub green: Rgba,
    pub red: Rgba,
}

impl Global for Theme {}

impl Theme {
    pub fn dark() -> Self {
        Self {
            bg: rgb(0x0f1115),
            surface: rgb(0x1a1f2e),
            surface_2: rgb(0x252d3f),
            border: rgb(0x2a2e37),
            text: rgb(0xe6e9ef),
            muted: rgb(0x8b93a1),
            accent: rgb(0x4da3ff),
            green: rgb(0x10b981),
            red: rgb(0xef4444),
        }
    }
    pub fn light() -> Self {
        Self {
            bg: rgb(0xf4f6fa),
            surface: rgb(0xffffff),
            surface_2: rgb(0xe9eef5),
            border: rgb(0xc6cfdd),
            text: rgb(0x171e2c),
            muted: rgb(0x505c70),
            accent: rgb(0x125cb7),
            green: rgb(0x037354),
            red: rgb(0xb52539),
        }
    }
    pub fn system(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::dark(),
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::light(),
        }
    }
    pub fn apply(self, cx: &mut App) {
        cx.set_global(self);
        cx.refresh_windows();
    }
}

pub fn theme(cx: &App) -> Theme {
    cx.try_global().copied().unwrap_or_else(Theme::dark)
}
