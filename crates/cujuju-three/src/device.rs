//! D3D11 → DX12 import and queue ordering. All submissions run on the GPUI thread.
use gpui::{Result, SharedTexture, SharedTextureHandles, block_on};
use std::{
    io::Error,
    os::windows::io::AsRawHandle,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use wgpu::hal::api::Dx12;
use windows::Win32::{
    Foundation::HANDLE,
    Graphics::Direct3D12::{ID3D12Fence, ID3D12Resource},
};

// Smallest wgpu block. Larger canvas allocations can be freed individually on resize.
const BLOCK_BYTES: u64 = 4 << 20;

pub(super) struct Device {
    pub luid: i64,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    lost: Arc<AtomicBool>,
}

pub(super) struct Target {
    pub shared: SharedTexture,
    pub texture: wgpu::Texture,
    fence: ID3D12Fence,
}

impl Device {
    pub fn new(luid: i64) -> Result<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = block_on(instance.enumerate_adapters(wgpu::Backends::DX12))
            .into_iter()
            .find(|adapter| {
                // SAFETY: the guard keeps the adapter alive for GetDesc1.
                unsafe {
                    adapter
                        .as_hal::<Dx12>()
                        .and_then(|h| h.as_raw().GetDesc1().ok())
                }
                .is_some_and(|desc| {
                    let id = desc.AdapterLuid;
                    (i64::from(id.HighPart) << 32 | i64::from(id.LowPart)) == luid
                })
            })
            .ok_or_else(|| {
                Error::other(format!("No DX12 adapter matches GPUI adapter {luid:#x}"))
            })?;
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            memory_hints: wgpu::MemoryHints::Manual {
                suballocated_device_memory_block_size: BLOCK_BYTES..BLOCK_BYTES,
            },
            ..Default::default()
        }))?;
        let lost = Arc::new(AtomicBool::new(false));
        let flag = lost.clone();
        device.set_device_lost_callback(move |_, _| flag.store(true, Ordering::Release));

        Ok(Self {
            luid,
            adapter,
            device,
            queue,
            lost,
        })
    }

    pub fn is_lost(&self) -> bool {
        if self.lost.load(Ordering::Acquire) {
            return true;
        }
        // SAFETY: query the guarded device. Removal can precede wgpu's callback.
        let removed = unsafe {
            self.device
                .as_hal::<Dx12>()
                .is_none_or(|hal| hal.raw_device().GetDeviceRemovedReason().is_err())
        };
        if removed {
            // Let wgpu observe removal before releasing in-flight resources.
            let _ = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Confirm DX12 device removal"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
        }
        removed
    }

    pub fn renderer(&self) -> three_rs::Renderer {
        let mut parameters = three_rs::RendererParameters::default();
        parameters.antialias = true;
        three_rs::Renderer::with_device(
            parameters,
            self.adapter.clone(),
            self.device.clone(),
            self.queue.clone(),
        )
    }

    pub fn import(&self, shared: SharedTexture) -> Result<Target> {
        let SharedTextureHandles::Dxgi { texture, fence, .. } = shared.handles() else {
            return Err(Error::new(
                std::io::ErrorKind::Unsupported,
                "Expected DXGI shared texture",
            )
            .into());
        };
        let size = shared.size();
        let desc = wgpu::TextureDescriptor {
            label: Some("GPUI shared canvas"),
            size: wgpu::Extent3d {
                width: size.width.0 as u32,
                height: size.height.0 as u32,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        };
        // SAFETY: GPUI owns both handles throughout import. The descriptor matches its
        // single-sample RGBA8 texture. Both devices use the same adapter LUID.
        unsafe {
            let hal = self
                .device
                .as_hal::<Dx12>()
                .ok_or_else(|| Error::other("DX12 device unavailable"))?;
            let raw = hal.raw_device();
            let mut resource: Option<ID3D12Resource> = None;
            raw.OpenSharedHandle(HANDLE(texture.as_raw_handle()), &mut resource)?;
            let mut sync: Option<ID3D12Fence> = None;
            raw.OpenSharedHandle(HANDLE(fence.as_raw_handle()), &mut sync)?;
            let resource = resource.ok_or_else(|| Error::other("Missing DX12 texture"))?;
            let fence = sync.ok_or_else(|| Error::other("Missing DX12 fence"))?;
            let imported = wgpu::hal::dx12::Device::texture_from_raw(
                resource,
                desc.format,
                desc.dimension,
                desc.size,
                1,
                1,
            );
            let texture = self.device.create_texture_from_hal::<Dx12>(
                imported,
                &desc,
                wgpu::TextureUses::UNINITIALIZED,
            );
            Ok(Target {
                shared,
                texture,
                fence,
            })
        }
    }

    pub fn write(&self, target: &Target, draw: impl FnOnce()) -> Result<()> {
        target.shared.write(|sync| {
            let queue = || {
                unsafe { self.queue.as_hal::<Dx12>() }
                    .ok_or_else(|| Error::other("DX12 queue unavailable"))
            };
            // SAFETY: the imported fence belongs to this target. GPUI supplies ordered
            // values for each write, and this queue is private to synchronous draws.
            if sync.wait_for != 0 {
                queue()?.add_wait_fence(target.fence.clone(), sync.wait_for);
            }
            draw();
            queue()?.add_signal_fence(target.fence.clone(), sync.signal);
            // Flush the staged signal even when the renderer already submitted its work.
            self.queue.submit([]);
            let _ = self.device.poll(wgpu::PollType::Poll);
            if self.is_lost() {
                return Err(Error::other("DX12 device removed").into());
            }
            Ok(())
        })
    }
}
