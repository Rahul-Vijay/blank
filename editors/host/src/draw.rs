//! Rendering one egui frame into pixels.

use egui::ClippedPrimitive;

use crate::gpu::Graphics;

impl Graphics {
    /// Draw `jobs` into a `width` by `height` pixel picture and return its BGRA bytes.
    pub fn draw(
        &mut self,
        jobs: &[ClippedPrimitive],
        textures: &egui::TexturesDelta,
        width: u32,
        height: u32,
        scale: f32,
    ) -> Result<Vec<u8>, String> {
        for (id, deltas) in &textures.set {
            for delta in deltas {
                self.renderer
                    .update_texture(&self.device, &self.queue, *id, delta);
            }
        }
        self.ensure_target(width, height)?;
        let target = self.target.as_ref().expect("the target was just made");
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [width, height],
            pixels_per_point: scale,
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let extra =
            self.renderer
                .update_buffers(&self.device, &self.queue, &mut encoder, jobs, &screen);
        {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &target.view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                })
                .forget_lifetime();
            self.renderer.render(&mut pass, jobs, &screen);
        }
        encoder.copy_texture_to_buffer(
            target.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &target.buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(target.row_bytes),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue
            .submit(extra.into_iter().chain([encoder.finish()]));

        let slice = target.buffer.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        if let Err(error) = self.device.poll(wgpu::PollType::wait_indefinitely()) {
            return Err(format!("could not read the picture back: {error}"));
        }
        match receiver.recv() {
            Ok(Ok(())) => {}
            Ok(Err(error)) => return Err(format!("could not read the picture back: {error}")),
            Err(_) => return Err("could not read the picture back".into()),
        }
        let mut pixels = Vec::with_capacity((width as usize) * (height as usize) * 4);
        {
            let mapped = target
                .buffer
                .slice(..)
                .get_mapped_range()
                .map_err(|error| format!("could not read the picture back: {error}"))?;
            let row = target.row_bytes as usize;
            let row_len = width as usize * 4;
            for y in 0..height as usize {
                let start = y * row;
                pixels.extend_from_slice(&mapped[start..start + row_len]);
            }
        }
        target.buffer.unmap();
        for pixel in pixels.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        for id in &textures.free {
            self.renderer.free_texture(id);
        }
        Ok(pixels)
    }
}
