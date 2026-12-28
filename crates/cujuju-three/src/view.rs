use crate::{
    Frame, ThreeView,
    device::{Device, Target},
};
use gpui::{App, Bounds, DevicePixels, Pixels, Result, Size, Window, size};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};
use three_rs::{DirectRenderPipeline, RenderCamera, Renderer, Scene};

#[derive(Default)]
struct Views(Vec<Weak<RefCell<Option<State>>>>);
impl gpui::Global for Views {}

impl Views {
    // DX12 cannot reopen an adapter while any view still holds the removed device.
    fn acquire(&mut self, current: &ThreeView, luid: i64) -> Result<(Rc<Device>, bool)> {
        let mut existing = None;
        let mut retired = false;
        self.0.retain(|entry| {
            let Some(view) = entry.upgrade() else {
                return false;
            };
            let mut slot = view.borrow_mut();
            if let Some(state) = slot.as_ref().filter(|s| s.device.luid == luid) {
                if state.device.is_lost() {
                    *slot = None;
                    retired = true;
                } else {
                    existing = Some(state.device.clone());
                }
            }
            !Rc::ptr_eq(&view, &current.state) && slot.is_some()
        });
        self.0.push(Rc::downgrade(&current.state));
        let device = match existing {
            Some(device) => device,
            None => Rc::new(Device::new(luid)?),
        };
        Ok((device, retired))
    }
}

// Release renderer resources before the last reference to the DX12 device.
pub(super) struct State {
    renderer: Renderer,
    pipeline: DirectRenderPipeline,
    target: Target,
    device: Rc<Device>,
}

impl Drop for State {
    fn drop(&mut self) {
        self.renderer.set_canvas_texture(None);
    }
}

// GPUI snaps the two edges separately, rounding half pixels toward zero.
fn extent(bounds: Bounds<Pixels>, scale: f32) -> Size<DevicePixels> {
    let edge = |p: Pixels| {
        let v = f32::from(p) * scale;
        (v.signum() * (v.abs() - 0.5).ceil()) as i32
    };
    size(
        DevicePixels(edge(bounds.right()) - edge(bounds.left())),
        DevicePixels(edge(bounds.bottom()) - edge(bounds.top())),
    )
}

impl ThreeView {
    pub(super) fn prepare_windows(
        &mut self,
        bounds: Bounds<Pixels>,
        dirty: bool,
        scene: &mut Scene,
        camera: &mut dyn RenderCamera,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Option<Frame>> {
        let pixels = extent(bounds, window.scale_factor());
        if pixels.width.0 <= 0 || pixels.height.0 <= 0 {
            return Ok(None);
        }
        let replace = self.state.borrow().as_ref().is_none_or(|s| {
            s.target.shared.size() != pixels || s.target.shared.is_lost() || s.device.is_lost()
        });
        if replace {
            let shared = window.create_shared_texture(pixels)?;
            let gpui::SharedTextureHandles::Dxgi { adapter_luid, .. } = shared.handles() else {
                return Err(std::io::Error::other("Expected DXGI shared texture").into());
            };
            let (device, retired) = cx.default_global::<Views>().acquire(self, adapter_luid)?;
            if retired {
                cx.refresh_windows();
            }
            let mut slot = self.state.borrow_mut();
            let target = match device.import(shared) {
                Ok(target) => target,
                Err(error) => {
                    if device.is_lost() {
                        *slot = None;
                        window.request_animation_frame();
                    }
                    return Err(error);
                }
            };
            if let Some(state) = slot.as_mut().filter(|s| Rc::ptr_eq(&device, &s.device)) {
                state.renderer.set_canvas_texture(None);
                state.target = target;
            } else {
                *slot = Some(State {
                    renderer: device.renderer(),
                    pipeline: DirectRenderPipeline::new(),
                    target,
                    device,
                });
            }
            let state = slot.as_mut().unwrap();
            state
                .renderer
                .set_size(f64::from(pixels.width.0), f64::from(pixels.height.0));
            state
                .renderer
                .set_canvas_texture(Some(state.target.texture.clone()));
        }
        let mut slot = self.state.borrow_mut();
        let state = slot.as_mut().expect("a nonempty view has a target");
        let redrawn = dirty || replace;
        if redrawn
            && let Err(error) = state.device.write(&state.target, || {
                state.pipeline.render(&mut state.renderer, scene, camera);
            })
        {
            if state.device.is_lost() || state.target.shared.is_lost() {
                *slot = None;
                window.request_animation_frame();
            }
            return Err(error);
        }
        Ok(Some(Frame {
            texture: state.target.shared.clone(),
            bounds,
            redrawn,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px};

    #[test]
    fn snaps_fractional_edges_like_gpui() {
        let bounds = Bounds::new(point(px(-1.), px(1.)), size(px(3.), px(2.)));
        assert_eq!(extent(bounds, 1.5), size(DevicePixels(4), DevicePixels(3)));
        assert_eq!(extent(bounds, 1.25), size(DevicePixels(3), DevicePixels(3)));
    }
}
