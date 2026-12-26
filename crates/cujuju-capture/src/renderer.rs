//! The platform's real text system and renderer, without a visible window.
use gpui::{PlatformHeadlessRenderer, PlatformTextSystem};
use std::sync::Arc;

/// Built directly: GPUI's Mac platform needs the main thread, which tests don't run on.
#[cfg(target_os = "macos")]
pub(crate) fn text_system() -> Arc<dyn PlatformTextSystem> {
    Arc::new(gpui_platform_apple::AppleTextSystem::new())
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn text_system() -> Arc<dyn PlatformTextSystem> {
    // GPUI's headless Windows platform has no fonts. The regular one opens no window by itself.
    const HEADLESS: bool = !cfg!(windows);
    gpui_platform::current_platform(HEADLESS).text_system()
}

#[cfg(not(windows))]
pub(crate) fn renderer() -> gpui::Result<Option<Box<dyn PlatformHeadlessRenderer>>> {
    gpui_platform::current_headless_renderer()
}

#[cfg(windows)]
pub(crate) fn renderer() -> gpui::Result<Option<Box<dyn PlatformHeadlessRenderer>>> {
    Ok(Some(Box::new(direct3d::HiddenRenderer::new()?)))
}

/// GPUI ships no headless renderer for Windows. This draws with its D3D11 one into a hidden window.
#[cfg(windows)]
mod direct3d {
    use gpui::{
        DevicePixels, PlatformAtlas, PlatformHeadlessRenderer, Result, Scene, Size,
        WindowBackgroundAppearance, get_gamma_correction_ratios,
    };
    use gpui_renderer_d3d11::{D3D11Renderer, D3D11Session, FontRenderingParams};
    use image::RgbaImage;
    use std::sync::Arc;
    use windows::{
        Win32::{
            Foundation::HWND,
            UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_EX_TOOLWINDOW, WS_POPUP},
        },
        core::w,
    };

    /// Composition needs a window that is on screen.
    const DISABLE_COMPOSITION: bool = true;
    /// DirectWrite's defaults. Fixed so the user's ClearType tuning doesn't change images.
    const TEXT_GAMMA: f32 = 1.8;
    const GRAYSCALE_CONTRAST: f32 = 1.0;
    const SUBPIXEL_CONTRAST: f32 = 0.5;

    struct HiddenWindow(HWND);

    impl HiddenWindow {
        fn new() -> Result<Self> {
            // SAFETY: STATIC is a system class, and no pointer outlives the call.
            let window = unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW,
                    w!("STATIC"),
                    None,
                    WS_POPUP,
                    0,
                    0,
                    1,
                    1,
                    None,
                    None,
                    None,
                    None,
                )?
            };
            Ok(Self(window))
        }
    }

    impl Drop for HiddenWindow {
        fn drop(&mut self) {
            // SAFETY: this value owns the window and lives on the thread that made it.
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }

    pub(super) struct HiddenRenderer {
        /// Declared first: the swap chain must go before its window.
        renderer: D3D11Renderer,
        _window: HiddenWindow,
    }

    impl HiddenRenderer {
        pub(super) fn new() -> Result<Self> {
            let window = HiddenWindow::new()?;
            let renderer = D3D11Session::new(DISABLE_COMPOSITION)?.create_renderer(
                window.0,
                FontRenderingParams {
                    gamma_ratios: get_gamma_correction_ratios(TEXT_GAMMA),
                    grayscale_enhanced_contrast: GRAYSCALE_CONTRAST,
                    subpixel_enhanced_contrast: SUBPIXEL_CONTRAST,
                    is_bgr: false,
                },
            )?;
            Ok(Self {
                renderer,
                _window: window,
            })
        }
    }

    impl PlatformHeadlessRenderer for HiddenRenderer {
        fn render_scene_to_image(
            &mut self,
            scene: &Scene,
            size: Size<DevicePixels>,
        ) -> Result<RgbaImage> {
            self.renderer.resize(size);
            self.renderer
                .render_to_image(scene, WindowBackgroundAppearance::Opaque)
        }
        fn render_scene(&mut self, scene: &Scene, size: Size<DevicePixels>) -> Result<()> {
            self.render_scene_to_image(scene, size).map(drop)
        }
        fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
            self.renderer.sprite_atlas()
        }
    }
}
