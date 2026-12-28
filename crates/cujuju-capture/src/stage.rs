use crate::{Error, Result, renderer};
use gpui::{
    AnyWindowHandle, App, AppContext, BgraImage, Entity, Pixels, Render, Size, TestAppContext,
    Window, WindowHandle, size,
};
use image::RgbaImage;
use std::time::Duration;

/// One image pixel per logical pixel on every machine.
const SCALE: f32 = 1.;
/// The first frame reacts to the change. The second draws what that reaction requested.
const SETTLE_FRAMES: usize = 2;
const WAIT_TIMEOUT: Duration = Duration::from_secs(60);
const POLL_INTERVAL: Duration = Duration::from_millis(250);

/// An app with one offscreen window, a simulated clock and no network.
/// Work must use GPUI's executors, which only advance through these methods.
pub struct Stage {
    cx: TestAppContext,
    window: Option<AnyWindowHandle>,
    viewport: Size<Pixels>,
}

impl Stage {
    pub fn new(viewport: Size<Pixels>) -> Self {
        let text = renderer::text_system();
        Self {
            cx: TestAppContext::builder()
                .with_text_system(text)
                .with_renderer_factory(renderer::renderer)
                .build(),
            window: None,
            viewport,
        }
    }

    /// Opens the window to capture. A later call replaces it as the captured one.
    pub fn open<V: Render + 'static>(
        &mut self,
        build: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
    ) -> Result<WindowHandle<V>> {
        let window = self.cx.open_headless_window(self.viewport, build)?;
        self.window = Some(window.into());
        self.resize(self.viewport.height)?;
        Ok(window)
    }

    fn window(&self) -> Result<AnyWindowHandle> {
        self.window
            .ok_or_else(|| Error::from("the demo opened no window"))
    }

    /// Changes app state outside any window, such as globals and key bindings.
    pub fn app<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> R {
        self.cx.update(f)
    }

    /// Changes the captured window or a view in it.
    pub fn update<R>(&mut self, f: impl FnOnce(&mut Window, &mut App) -> R) -> Result<R> {
        let window = self.window()?;
        Ok(self
            .cx
            .update_window(window, |_, window, cx| f(window, cx))?)
    }

    /// Runs queued work, then moves the simulated clock and runs what became due.
    pub fn advance(&mut self, duration: Duration) {
        self.cx.run_until_parked();
        self.cx.advance_clock(duration);
        self.cx.run_until_parked();
    }

    /// Polls on the simulated clock until `probe` returns a value. A probe error, such as the
    /// app's own failure, stops the wait at once.
    pub fn until<T>(
        &mut self,
        what: &str,
        mut probe: impl FnMut(&mut Self) -> Result<Option<T>>,
    ) -> Result<T> {
        let mut waited = Duration::ZERO;
        loop {
            self.cx.run_until_parked();
            match probe(self) {
                Ok(Some(value)) => return Ok(value),
                Ok(None) if waited < WAIT_TIMEOUT => {}
                Ok(None) => return Err(format!("timed out waiting for {what}").into()),
                Err(error) => return Err(format!("{error} while waiting for {what}").into()),
            }
            self.advance(POLL_INTERVAL);
            waited += POLL_INTERVAL;
        }
    }

    pub(crate) fn resize(&mut self, height: Pixels) -> Result<()> {
        let size = size(self.viewport.width, height);
        self.update(|window, _| window.resize(size))?;
        // The test platform reports a new size to the window along with its scale.
        let window = self.window()?;
        self.cx
            .platform()
            .window(window)
            .ok_or("capture window closed")?
            .simulate_scale_factor_change(SCALE);
        Ok(())
    }

    /// Runs queued work and draws until requested frames are on screen.
    pub(crate) fn settle(&mut self) -> Result<()> {
        for _ in 0..SETTLE_FRAMES {
            self.update(|window, _| window.refresh())?;
            self.cx.run_until_parked_with_frame();
        }
        self.cx.run_until_parked();
        Ok(())
    }

    /// Draws the window at `height`, whatever size the last frame had.
    pub(crate) fn screenshot(&mut self, height: Pixels) -> Result<RgbaImage> {
        let window = self.window()?;
        let image = rgba(self.cx.capture_screenshot(window)?)?;
        let expected = (
            f32::from(self.viewport.width).ceil() as u32,
            f32::from(height).ceil() as u32,
        );
        if image.dimensions() != expected {
            let (got, want) = (image.dimensions(), expected);
            return Err(format!("the image is {got:?}, not the window's {want:?}").into());
        }
        Ok(image)
    }
}

/// PNG files store red first. GPUI captures store blue first.
fn rgba(image: BgraImage) -> Result<RgbaImage> {
    let size = image.size();
    let (width, height) = (size.width.0.try_into()?, size.height.0.try_into()?);
    let mut pixels = image.into_bytes();
    for [blue, _, red, _] in pixels.as_chunks_mut().0 {
        std::mem::swap(blue, red);
    }
    RgbaImage::from_raw(width, height, pixels).ok_or_else(|| "the image has no valid size".into())
}
