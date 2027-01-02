//! Headless offscreen RGBA8 readback helper for [`super::GpuRenderer`].

use ironside_core::geometry::Size;
use ironside_core::scene::RenderScene;
use ironside_core::types::Error;

use crate::frame::HeadlessFrame;
use crate::surface::sanitize_scale;

use super::GpuRenderer;
use super::pipeline::{BlendMode, VectorGradient};

impl GpuRenderer {
    /// Renders `scene` to an offscreen sRGB RGBA8 texture scaled by `scale_factor` and reads back pixels.
    pub fn render_to_rgba(
        &mut self,
        scene: &RenderScene,
        logical_size: Size<f32>,
        scale_factor: f32,
    ) -> Result<HeadlessFrame, Error> {
        self.render_to_rgba_with_overrides(scene, logical_size, scale_factor, &[], &[])
    }

    /// Renders `scene` to an offscreen sRGB RGBA8 texture with per-draw-call [`BlendMode`] overrides
    /// (`(draw_call_index, mode)`) for rect primitives and native GPU vectors.
    pub fn render_to_rgba_with_blends(
        &mut self,
        scene: &RenderScene,
        logical_size: Size<f32>,
        scale_factor: f32,
        call_blends: &[(usize, BlendMode)],
    ) -> Result<HeadlessFrame, Error> {
        self.render_to_rgba_with_overrides(scene, logical_size, scale_factor, call_blends, &[])
    }

    /// Renders `scene` to an offscreen sRGB RGBA8 texture with per-draw-call GPU-native
    /// [`VectorGradient`] fill overrides (`(draw_call_index, gradient)`) for `DrawCall::Path`.
    pub fn render_to_rgba_with_vector_gradients(
        &mut self,
        scene: &RenderScene,
        logical_size: Size<f32>,
        scale_factor: f32,
        path_gradients: &[(usize, VectorGradient)],
    ) -> Result<HeadlessFrame, Error> {
        self.render_to_rgba_with_overrides(scene, logical_size, scale_factor, &[], path_gradients)
    }

    /// Renders `scene` to an offscreen sRGB RGBA8 texture with both per-draw-call [`BlendMode`]
    /// and GPU-native [`VectorGradient`] overrides.
    pub fn render_to_rgba_with_overrides(
        &mut self,
        scene: &RenderScene,
        logical_size: Size<f32>,
        scale_factor: f32,
        call_blends: &[(usize, BlendMode)],
        path_gradients: &[(usize, VectorGradient)],
    ) -> Result<HeadlessFrame, Error> {
        let scale = sanitize_scale(scale_factor);
        let width = ((logical_size.width * scale).round().max(1.0)) as u32;
        let height = ((logical_size.height * scale).round().max(1.0)) as u32;

        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ironside-headless-target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("ironside-headless-encoder"),
            });

        self.encode_scene_with_overrides(
            &mut encoder,
            &view,
            Some(&texture),
            scene,
            width,
            height,
            scale,
            call_blends,
            path_gradients,
        );

        let bytes_per_pixel = 4u32;
        let unpadded_bytes_per_row = width * bytes_per_pixel;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;

        let readback_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ironside-headless-readback"),
            size: u64::from(padded_bytes_per_row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback_buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );

        self.queue.submit(std::iter::once(encoder.finish()));
        self.arm_external_release_callbacks();

        let slice = readback_buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device
            .poll(wgpu::PollType::Wait)
            .map_err(|err| Error::RenderError(format!("device poll failed: {err}")))?;
        rx.recv()
            .map_err(|err| Error::RenderError(format!("readback channel error: {err}")))?
            .map_err(|err| Error::RenderError(format!("buffer map failed: {err}")))?;

        let mapped = slice.get_mapped_range();
        let mut pixels = Vec::with_capacity((unpadded_bytes_per_row * height) as usize);
        for row in 0..height {
            let start = (row * padded_bytes_per_row) as usize;
            let end = start + unpadded_bytes_per_row as usize;
            pixels.extend_from_slice(&mapped[start..end]);
        }
        drop(mapped);
        readback_buffer.unmap();

        Ok(HeadlessFrame {
            width,
            height,
            pixels,
        })
    }

    /// Encodes and submits `scene` to an offscreen GPU target without blocking for CPU readback.
    ///
    /// Used by decoupled headless render threads and async release-guard tests; call
    /// [`Self::poll_gpu_callbacks`] to wait for completion and drain `on_submitted_work_done`.
    pub fn submit_headless_frame(
        &mut self,
        scene: &RenderScene,
        logical_size: Size<f32>,
        scale_factor: f32,
    ) -> Result<(), Error> {
        let scale = sanitize_scale(scale_factor);
        let width = ((logical_size.width * scale).round().max(1.0)) as u32;
        let height = ((logical_size.height * scale).round().max(1.0)) as u32;

        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ironside-headless-submit-target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("ironside-headless-submit-encoder"),
            });
        self.encode_scene(
            &mut encoder,
            &view,
            Some(&texture),
            scene,
            width,
            height,
            scale,
        );
        self.queue.submit(std::iter::once(encoder.finish()));
        self.arm_external_release_callbacks();
        Ok(())
    }
}
