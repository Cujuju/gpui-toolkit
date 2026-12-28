//! On-demand three-rs canvases for GPUI. Keep one ThreeView per viewport.
use gpui::{App, Bounds, Pixels, Result, SharedTexture, Window};
pub use three_rs;
use three_rs::{RenderCamera, Scene};

#[cfg(windows)]
mod device;
#[cfg(windows)]
mod view;

/// A prepared image for this GPUI paint pass. Draw overlays after painting it.
pub struct Frame {
    texture: SharedTexture,
    bounds: Bounds<Pixels>,
    pub redrawn: bool,
}

impl Frame {
    pub fn paint(self, window: &mut Window) {
        window.paint_surface(self.bounds, self.texture);
    }
}

/// Keeps the canvas, renderer and GPU resources alive between GPUI frames.
#[derive(Default)]
pub struct ThreeView {
    #[cfg(windows)]
    state: std::rc::Rc<std::cell::RefCell<Option<view::State>>>,
}

impl ThreeView {
    /// Call in GPUI prepaint after updating the camera. Set dirty for scene or camera
    /// changes. Empty bounds yield no frame. Resize and device recovery force a draw.
    pub fn prepare(
        &mut self,
        bounds: Bounds<Pixels>,
        dirty: bool,
        scene: &mut Scene,
        camera: &mut dyn RenderCamera,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Option<Frame>> {
        #[cfg(windows)]
        return self.prepare_windows(bounds, dirty, scene, camera, window, cx);
        #[cfg(not(windows))]
        {
            let _ = (bounds, dirty, scene, camera, window, cx);
            Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "Shared 3D views require GPUI on Windows with DX12",
            )
            .into())
        }
    }
}
