//! Color tokens. Hosts install a palette with `Theme::apply`, or `Theme::apply_to` for one window.
use gpui::{App, Global, Rgba, Subscription, Window, WindowAppearance, WindowId, rgb};
use std::collections::HashMap;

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
    /// Sets the palette of every window without its own.
    pub fn apply(self, cx: &mut App) {
        cx.set_global(self);
        cx.refresh_windows();
    }

    /// Sets the palette of one window and of the windows its docks open.
    pub fn apply_to(self, window: &Window, cx: &mut App) {
        WindowThemes::set(window, Source::Own(self), cx);
    }
}

#[derive(Clone, Copy)]
enum Source {
    Own(Theme),
    Opener(WindowId),
}

/// Windows that do not use the app's palette.
#[derive(Default)]
struct WindowThemes {
    sources: HashMap<WindowId, Source>,
    closed: Option<Subscription>,
}

impl Global for WindowThemes {}

impl WindowThemes {
    fn set(window: &Window, source: Source, cx: &mut App) {
        if cx.default_global::<Self>().closed.is_none() {
            let closed = cx.on_window_closed(|cx, id| cx.global_mut::<Self>().close(id));
            cx.global_mut::<Self>().closed = Some(closed);
        }
        let id = window.window_handle().window_id();
        cx.global_mut::<Self>().sources.insert(id, source);
        cx.refresh_windows();
    }

    fn get(&self, mut id: WindowId) -> Option<Theme> {
        loop {
            match *self.sources.get(&id)? {
                Source::Own(theme) => return Some(theme),
                Source::Opener(opener) => id = opener,
            }
        }
    }

    /// A window that outlives its opener keeps the palette.
    fn close(&mut self, id: WindowId) {
        let left = self.sources.remove(&id);
        self.sources.retain(|_, source| match (*source, left) {
            (Source::Opener(opener), Some(left)) if opener == id => {
                *source = left;
                true
            }
            (Source::Opener(opener), None) => opener != id,
            _ => true,
        });
    }
}

/// Lets a window that the toolkit opens share the palette of the window it came from.
pub(crate) fn follow_theme(window: &Window, opener: WindowId, cx: &mut App) {
    WindowThemes::set(window, Source::Opener(opener), cx);
}

/// The palette of windows without their own.
pub fn app_theme(cx: &App) -> Theme {
    cx.try_global().copied().unwrap_or_else(Theme::dark)
}

pub fn theme(window: &Window, cx: &App) -> Theme {
    let id = window.window_handle().window_id();
    let own = cx.try_global::<WindowThemes>();
    own.and_then(|themes| themes.get(id))
        .unwrap_or_else(|| app_theme(cx))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Context, IntoElement, Render, TestAppContext, WindowHandle, div, prelude::*};

    /// Notes the palette it was last drawn with.
    struct Painted(Option<Theme>);

    impl Render for Painted {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.0 = Some(theme(window, cx));
            div().size_full()
        }
    }

    fn open(cx: &mut TestAppContext) -> WindowHandle<Painted> {
        cx.add_window(|_, _| Painted(None))
    }

    #[track_caller]
    fn assert_painted(window: WindowHandle<Painted>, expected: Theme, cx: &mut TestAppContext) {
        cx.run_until_parked_with_frame();
        let painted = window.read_with(cx, |view, _| view.0).unwrap();
        assert_eq!(painted, Some(expected));
    }

    fn apply_to(window: WindowHandle<Painted>, theme: Theme, cx: &mut TestAppContext) {
        let applied = window.update(cx, |_, window, cx| theme.apply_to(window, cx));
        applied.unwrap();
    }

    fn follow(
        window: WindowHandle<Painted>,
        opener: WindowHandle<Painted>,
        cx: &mut TestAppContext,
    ) {
        let opener = opener.window_id();
        let followed = window.update(cx, |_, window, cx| follow_theme(window, opener, cx));
        followed.unwrap();
    }

    fn close(window: WindowHandle<Painted>, cx: &mut TestAppContext) {
        let closed = window.update(cx, |_, window, _| window.remove_window());
        closed.unwrap();
        cx.run_until_parked_with_frame();
    }

    #[gpui::test]
    fn each_window_draws_its_own_palette(cx: &mut TestAppContext) {
        let (own, plain) = (open(cx), open(cx));
        assert_painted(own, Theme::dark(), cx);
        apply_to(own, Theme::light(), cx);
        assert_painted(own, Theme::light(), cx);
        assert_painted(plain, Theme::dark(), cx);

        let app = Theme {
            accent: rgb(0xff8800),
            ..Theme::dark()
        };
        cx.update(|cx| app.apply(cx));
        assert_painted(own, Theme::light(), cx);
        assert_painted(plain, app, cx);
    }

    #[gpui::test]
    fn an_opened_window_follows_its_opener_and_outlives_it(cx: &mut TestAppContext) {
        let (opener, child, grandchild) = (open(cx), open(cx), open(cx));
        follow(child, opener, cx);
        follow(grandchild, child, cx);
        assert_painted(grandchild, Theme::dark(), cx);
        apply_to(opener, Theme::light(), cx);
        assert_painted(child, Theme::light(), cx);
        assert_painted(grandchild, Theme::light(), cx);

        close(child, cx);
        assert_painted(grandchild, Theme::light(), cx);
        close(opener, cx);
        assert_painted(grandchild, Theme::light(), cx);
        close(grandchild, cx);
        cx.update(|cx| assert!(cx.global::<WindowThemes>().sources.is_empty()));
    }

    #[gpui::test]
    fn a_window_whose_opener_had_no_palette_uses_that_of_the_app(cx: &mut TestAppContext) {
        let (opener, child) = (open(cx), open(cx));
        follow(child, opener, cx);
        close(opener, cx);
        cx.update(|cx| Theme::light().apply(cx));
        assert_painted(child, Theme::light(), cx);
    }
}
