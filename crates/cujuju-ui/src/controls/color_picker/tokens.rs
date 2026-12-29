use super::*;
use gpui::Rgba;

#[derive(Clone, Copy)]
pub struct PickerTokens {
    pub surface: Rgba,
    pub surface_2: Rgba,
    pub border: Rgba,
    pub border_hover: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    pub dim: Rgba,
    pub accent: Rgba,
    pub on_accent: Rgba,
    pub radius: f32,
    pub small_radius: f32,
    pub pad: f32,
    pub gap: f32,
    pub small_gap: f32,
    pub font_size: f32,
}
impl Default for PickerTokens {
    fn default() -> Self {
        Self {
            surface: rgb(0x1a1f2e),
            surface_2: rgb(0x252d3f),
            border: rgb(0x334155),
            border_hover: rgb(0x475569),
            text: rgb(0xe2e8f0),
            muted: rgb(0x94a3b8),
            dim: rgb(0x475569),
            accent: rgb(0x6366f1),
            on_accent: rgb(0xffffff),
            radius: 8.,
            small_radius: 4.,
            pad: 10.,
            gap: 8.,
            small_gap: 4.,
            font_size: 12.,
        }
    }
}
impl PickerTokens {
    pub fn from_theme(t: Theme) -> Self {
        if t == Theme::dark() {
            return Self::default();
        }
        Self {
            surface: t.surface,
            surface_2: t.surface_2,
            border: t.border,
            border_hover: t.muted,
            text: t.text,
            muted: t.muted,
            dim: t.muted,
            accent: t.accent,
            on_accent: crate::glass::readable(t.text, t.accent.into()).to_rgb(),
            ..Self::default()
        }
    }
}

impl CompactColorPicker {
    pub fn with_tokens(mut self, tokens: PickerTokens) -> Self {
        self.tokens = Some(tokens);
        self
    }
    pub(super) fn tokens(&self, w: &Window, cx: &App) -> PickerTokens {
        self.tokens
            .unwrap_or_else(|| PickerTokens::from_theme(theme(w, cx)))
    }
    pub fn with_palette(mut self, gray: Vec<Rgb>, main: Vec<Rgb>) -> Self {
        self.gray = gray;
        self.main = main;
        self
    }
    pub fn with_colors(mut self, enabled: bool) -> Self {
        self.colors = enabled;
        self
    }
    pub fn with_tooltip(
        mut self,
        build: impl Fn(&str, &mut Window, &mut App) -> gpui::AnyView + 'static,
    ) -> Self {
        self.tooltip = Some(std::rc::Rc::new(build));
        self
    }
    pub(super) fn tip<T: Into<String>>(
        &self,
        text: T,
    ) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView + use<T> {
        let text = text.into();
        let custom = self.tooltip.clone();
        let default = crate::tooltip::text_tooltip(text.clone(), Default::default());
        move |w, cx| match &custom {
            Some(build) => build(&text, w, cx),
            None => default(w, cx),
        }
    }
}
