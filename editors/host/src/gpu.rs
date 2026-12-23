//! Drawing an egui frame off screen and reading its pixels back.

pub(crate) struct Target {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) row_bytes: u32,
    pub(crate) texture: wgpu::Texture,
    pub(crate) view: wgpu::TextureView,
    pub(crate) buffer: wgpu::Buffer,
}

/// The off-screen renderer.
pub struct Graphics {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) renderer: egui_wgpu::Renderer,
    pub(crate) target: Option<Target>,
}

impl Graphics {
    /// Find a graphics adapter for this system and make the renderer.
    pub fn new() -> Result<Self, String> {
        for backends in backends() {
            let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
            descriptor.backends = backends;
            let instance = wgpu::Instance::new(descriptor);
            let Ok(adapter) = pollster::block_on(
                instance.request_adapter(&wgpu::RequestAdapterOptions::default()),
            ) else {
                continue;
            };
            let Ok((device, queue)) =
                pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                    required_limits: adapter.limits(),
                    ..Default::default()
                }))
            else {
                continue;
            };
            let renderer = egui_wgpu::Renderer::new(
                &device,
                wgpu::TextureFormat::Bgra8Unorm,
                Default::default(),
            );
            return Ok(Self {
                device,
                queue,
                renderer,
                target: None,
            });
        }
        Err("this computer has no graphics adapter".into())
    }

    pub(crate) fn ensure_target(&mut self, width: u32, height: u32) -> Result<(), String> {
        if self
            .target
            .as_ref()
            .is_some_and(|t| t.width == width && t.height == height)
        {
            return Ok(());
        }
        self.target = None;
        let row_bytes = (width * 4).next_multiple_of(256);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row_bytes) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        self.target = Some(Target {
            width,
            height,
            row_bytes,
            texture,
            view,
            buffer,
        });
        Ok(())
    }
}

fn backends() -> Vec<wgpu::Backends> {
    if cfg!(target_os = "macos") {
        vec![wgpu::Backends::METAL]
    } else if cfg!(target_os = "windows") {
        vec![wgpu::Backends::DX12]
    } else {
        vec![wgpu::Backends::VULKAN, wgpu::Backends::GL]
    }
}
