//! Offscreen texture construction and intermediate `COPY_SRC` fallback main target for surfaces
//! that do not expose `TextureUsages::COPY_SRC`.

use super::buffer_pool::DynamicVertexBuffer;
use super::layer::{LayerInstance, LayerPipelineState, OffscreenTex};

pub(super) struct FallbackMainTarget {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) tex: OffscreenTex,
}

impl LayerPipelineState {
    pub(super) fn create_offscreen_tex(
        &self,
        device: &wgpu::Device,
        label: &str,
        width: u32,
        height: u32,
    ) -> OffscreenTex {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ironside-layer-bg"),
            layout: &self.layer_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        OffscreenTex {
            texture,
            view,
            bind_group,
        }
    }

    /// Ensures an intermediate `COPY_SRC`-capable main target for surfaces lacking `COPY_SRC`.
    pub(super) fn ensure_fallback_main(
        &mut self,
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> &OffscreenTex {
        let needs_new = self
            .fallback_main
            .as_ref()
            .is_none_or(|f| f.width != width || f.height != height);
        if needs_new {
            let tex = self.create_offscreen_tex(device, "ironside-fallback-main", width, height);
            self.fallback_main = Some(FallbackMainTarget { width, height, tex });
        }
        &self.fallback_main.as_ref().expect("fallback main").tex
    }

    /// Blits the intermediate fallback main texture onto the final swapchain view.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn blit_fallback_main_to_surface(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        layer_buf: &mut DynamicVertexBuffer,
        surface_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        clip_bg: &wgpu::BindGroup,
    ) {
        let Some(fallback) = &self.fallback_main else {
            return;
        };
        let inst = LayerInstance {
            rect: [0.0, 0.0, width as f32, height as f32],
            radii: [0.0; 4],
            params: [width as f32, height as f32, 1.0, 0.0],
            extra: [0.0; 4],
        };
        let Some((buf, offset, len)) = layer_buf.write(device, queue, &[inst]) else {
            return;
        };
        let (dst_view, dst_resolve) = match &self.main_msaa {
            Some(msaa) => (&msaa.view, Some(surface_view)),
            None => (surface_view, None),
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ironside-fallback-present-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: dst_view,
                depth_slice: None,
                resolve_target: dst_resolve,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&self.composite_pipeline);
        pass.set_bind_group(0, clip_bg, &[0]);
        pass.set_bind_group(1, &fallback.tex.bind_group, &[]);
        pass.set_vertex_buffer(0, buf.slice(offset..(offset + len)));
        pass.draw(0..6, 0..1);
    }
}
