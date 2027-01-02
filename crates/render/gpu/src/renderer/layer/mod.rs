//! Offscreen layer compositing, bucketed layer pool with idle reclamation, ROI backdrop blur
//! scratch pool, fallback main target, and MSAA attachment state.

mod pass;

use bytemuck::{Pod, Zeroable};

use super::blur::{
    BlurRoi, BlurScratch, build_layer_pipeline, create_msaa_texture, encode_backdrop_passes,
};
use super::buffer_pool::DynamicVertexBuffer;
use super::pipeline::ScissorRect;
use super::targets::FallbackMainTarget;

const IDLE_RECLAIM_FRAMES: u32 = 60;
const BUCKET_QUANTUM: u32 = 64;

fn bucket_dim(dim: u32) -> u32 {
    dim.max(1).div_ceil(BUCKET_QUANTUM) * BUCKET_QUANTUM
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(super) struct LayerInstance {
    pub(super) rect: [f32; 4],
    pub(super) radii: [f32; 4],
    pub(super) params: [f32; 4],
    pub(super) extra: [f32; 4],
}

impl LayerInstance {
    pub(super) fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
            0 => Float32x4,
            1 => Float32x4,
            2 => Float32x4,
            3 => Float32x4,
        ];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<LayerInstance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &ATTRS,
        }
    }
}

pub(super) struct OffscreenTex {
    pub(super) texture: wgpu::Texture,
    pub(super) view: wgpu::TextureView,
    pub(super) bind_group: wgpu::BindGroup,
}

pub(super) struct MsaaTarget {
    width: u32,
    height: u32,
    _texture: wgpu::Texture,
    pub(super) view: wgpu::TextureView,
}

pub(super) struct LayerSlot {
    width: u32,
    height: u32,
    pub(super) resolved: OffscreenTex,
    _msaa_texture: Option<wgpu::Texture>,
    pub(super) msaa_view: Option<wgpu::TextureView>,
    idle_frames: u32,
}

pub(super) struct LayerPipelineState {
    pub(super) target_format: wgpu::TextureFormat,
    sample_count: u32,
    pub(super) sampler: wgpu::Sampler,
    pub(super) layer_bgl: wgpu::BindGroupLayout,
    backdrop_bgl: wgpu::BindGroupLayout,
    blur_pipeline: wgpu::RenderPipeline,
    pub(super) composite_pipeline: wgpu::RenderPipeline,
    backdrop_pipeline: wgpu::RenderPipeline,
    blur_scratch: Option<BlurScratch>,
    layer_pool: Vec<Option<LayerSlot>>,
    pub(super) main_msaa: Option<MsaaTarget>,
    pub(super) fallback_main: Option<FallbackMainTarget>,
}

impl LayerPipelineState {
    pub(super) fn new(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        clip_bgl: &wgpu::BindGroupLayout,
        target_format: wgpu::TextureFormat,
        sample_count: u32,
        pipeline_cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ironside-layer-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let tex_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampler_entry = wgpu::BindGroupLayoutEntry {
            binding: 1,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };

        let layer_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ironside-layer-bgl"),
            entries: &[tex_entry(0), sampler_entry],
        });
        let backdrop_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ironside-backdrop-bgl"),
            entries: &[tex_entry(0), sampler_entry, tex_entry(2)],
        });

        let layer_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ironside-layer-pl"),
            bind_group_layouts: &[clip_bgl, &layer_bgl],
            push_constant_ranges: &[],
        });
        let backdrop_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ironside-backdrop-pl"),
            bind_group_layouts: &[clip_bgl, &backdrop_bgl],
            push_constant_ranges: &[],
        });

        let blur_pipeline = build_layer_pipeline(
            device,
            shader,
            &layer_pl,
            "ironside-blur-pipeline",
            "fs_blur",
            target_format,
            wgpu::BlendState::REPLACE,
            1,
            pipeline_cache,
        );
        let composite_pipeline = build_layer_pipeline(
            device,
            shader,
            &layer_pl,
            "ironside-composite-pipeline",
            "fs_composite",
            target_format,
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            sample_count,
            pipeline_cache,
        );
        let backdrop_pipeline = build_layer_pipeline(
            device,
            shader,
            &backdrop_pl,
            "ironside-backdrop-pipeline",
            "fs_backdrop",
            target_format,
            wgpu::BlendState::REPLACE,
            sample_count,
            pipeline_cache,
        );

        Self {
            target_format,
            sample_count,
            sampler,
            layer_bgl,
            backdrop_bgl,
            blur_pipeline,
            composite_pipeline,
            backdrop_pipeline,
            blur_scratch: None,
            layer_pool: Vec::new(),
            main_msaa: None,
            fallback_main: None,
        }
    }

    /// Advances idle counters and reclaims unused offscreen layer slots and blur scratch buffers.
    pub(super) fn begin_frame(&mut self) {
        for slot_opt in &mut self.layer_pool {
            if let Some(slot) = slot_opt {
                slot.idle_frames = slot.idle_frames.saturating_add(1);
                if slot.idle_frames > IDLE_RECLAIM_FRAMES {
                    *slot_opt = None;
                }
            }
        }
        while self.layer_pool.last().is_some_and(Option::is_none) {
            self.layer_pool.pop();
        }
        if let Some(scratch) = &mut self.blur_scratch {
            scratch.idle_frames = scratch.idle_frames.saturating_add(1);
            if scratch.idle_frames > IDLE_RECLAIM_FRAMES {
                self.blur_scratch = None;
            }
        }
    }

    /// Releases size-dependent offscreen resources after surface resize or loss.
    pub(super) fn reset_transient_targets(&mut self) {
        self.layer_pool.clear();
        self.blur_scratch = None;
        self.main_msaa = None;
        self.fallback_main = None;
    }

    pub(super) fn active_layer_slot_count(&self) -> usize {
        self.layer_pool.iter().filter(|s| s.is_some()).count()
    }

    pub(super) fn ensure_main_msaa(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        if self.sample_count <= 1 {
            return;
        }
        let needs_new = self
            .main_msaa
            .as_ref()
            .is_none_or(|m| m.width != width || m.height != height);
        if needs_new {
            let (tex, view) = create_msaa_texture(
                device,
                "ironside-main-msaa",
                width,
                height,
                self.target_format,
                self.sample_count,
            );
            self.main_msaa = Some(MsaaTarget {
                width,
                height,
                _texture: tex,
                view,
            });
        }
    }

    pub(super) fn main_msaa_view(&self) -> Option<&wgpu::TextureView> {
        self.main_msaa.as_ref().map(|m| &m.view)
    }

    pub(super) fn ensure_layer_slot(
        &mut self,
        device: &wgpu::Device,
        idx: usize,
        width: u32,
        height: u32,
    ) {
        let bw = bucket_dim(width);
        let bh = bucket_dim(height);
        while self.layer_pool.len() <= idx {
            self.layer_pool.push(None);
        }
        let needs_new = self.layer_pool[idx]
            .as_ref()
            .is_none_or(|s| s.width < bw || s.height < bh || s.width > bw * 2 || s.height > bh * 2);
        if needs_new {
            self.layer_pool[idx] = Some(self.create_layer_slot(device, bw, bh));
        }
        if let Some(slot) = &mut self.layer_pool[idx] {
            slot.idle_frames = 0;
        }
    }

    pub(super) fn layer_slot(&self, idx: usize) -> &LayerSlot {
        self.layer_pool[idx].as_ref().expect("layer slot allocated")
    }

    fn create_layer_slot(&self, device: &wgpu::Device, width: u32, height: u32) -> LayerSlot {
        let resolved = self.create_offscreen_tex(device, "ironside-layer-tex", width, height);
        let (msaa_tex, msaa_view) = if self.sample_count > 1 {
            let (t, v) = create_msaa_texture(
                device,
                "ironside-layer-msaa",
                width,
                height,
                self.target_format,
                self.sample_count,
            );
            (Some(t), Some(v))
        } else {
            (None, None)
        };
        LayerSlot {
            width,
            height,
            resolved,
            _msaa_texture: msaa_tex,
            msaa_view,
            idle_frames: 0,
        }
    }

    fn ensure_blur_scratch(&mut self, device: &wgpu::Device, roi: BlurRoi) {
        let src_w = roi.w.max(1);
        let src_h = roi.h.max(1);
        let down_w = src_w.div_ceil(roi.downsample).max(1);
        let down_h = src_h.div_ceil(roi.downsample).max(1);
        let needs_new = self.blur_scratch.as_ref().is_none_or(|s| {
            s.src_w != src_w || s.src_h != src_h || s.down_w != down_w || s.down_h != down_h
        });
        if needs_new {
            let src = self.create_offscreen_tex(device, "ironside-blur-src", src_w, src_h);
            let down_a = self.create_offscreen_tex(device, "ironside-blur-down-a", down_w, down_h);
            let down_b = self.create_offscreen_tex(device, "ironside-blur-down-b", down_w, down_h);
            let backdrop_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ironside-backdrop-bg"),
                layout: &self.backdrop_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&down_b.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&src.view),
                    },
                ],
            });
            self.blur_scratch = Some(BlurScratch {
                src_w,
                src_h,
                down_w,
                down_h,
                src,
                down_a,
                down_b,
                backdrop_bg,
                idle_frames: 0,
            });
        } else if let Some(s) = &mut self.blur_scratch {
            s.idle_frames = 0;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode_backdrop_blur_to_main(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        layer_buf: &mut DynamicVertexBuffer,
        src_texture: &wgpu::Texture,
        main_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        blur_px: f32,
        instance: LayerInstance,
        scissor: ScissorRect,
        clip_bg: &wgpu::BindGroup,
        clip_offset: u32,
    ) {
        let Some(roi) = BlurRoi::from_rect(instance.rect, blur_px, width, height) else {
            return;
        };
        self.ensure_blur_scratch(device, roi);
        let (dst_view, dst_resolve) = match &self.main_msaa {
            Some(msaa) => (&msaa.view, Some(main_view)),
            None => (main_view, None),
        };
        let scratch = self.blur_scratch.as_ref().expect("blur scratch allocated");
        encode_backdrop_passes(
            device,
            queue,
            encoder,
            layer_buf,
            &self.blur_pipeline,
            &self.backdrop_pipeline,
            scratch,
            src_texture,
            dst_view,
            dst_resolve,
            roi,
            blur_px,
            instance,
            scissor,
            clip_bg,
            clip_offset,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode_backdrop_blur_to_slot(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        layer_buf: &mut DynamicVertexBuffer,
        slot_idx: usize,
        width: u32,
        height: u32,
        blur_px: f32,
        instance: LayerInstance,
        scissor: ScissorRect,
        clip_bg: &wgpu::BindGroup,
        clip_offset: u32,
    ) {
        let Some(roi) = BlurRoi::from_rect(instance.rect, blur_px, width, height) else {
            return;
        };
        self.ensure_blur_scratch(device, roi);
        let slot = self.layer_pool[slot_idx].as_ref().expect("slot exists");
        let (dst_view, dst_resolve) = match &slot.msaa_view {
            Some(msaa) => (msaa, Some(&slot.resolved.view)),
            None => (&slot.resolved.view, None),
        };
        let scratch = self.blur_scratch.as_ref().expect("blur scratch allocated");
        encode_backdrop_passes(
            device,
            queue,
            encoder,
            layer_buf,
            &self.blur_pipeline,
            &self.backdrop_pipeline,
            scratch,
            &slot.resolved.texture,
            dst_view,
            dst_resolve,
            roi,
            blur_px,
            instance,
            scissor,
            clip_bg,
            clip_offset,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode_layer_composite(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        layer_buf: &mut DynamicVertexBuffer,
        pool_idx: usize,
        dst_view: &wgpu::TextureView,
        dst_resolve: Option<&wgpu::TextureView>,
        load_op: wgpu::LoadOp<wgpu::Color>,
        mut instance: LayerInstance,
        scissor: ScissorRect,
        clip_bg: &wgpu::BindGroup,
        clip_offset: u32,
    ) {
        let slot = self.layer_slot(pool_idx);
        instance.extra = [0.0, 0.0, slot.width as f32, slot.height as f32];
        let Some((buf, offset, len)) = layer_buf.write(device, queue, &[instance]) else {
            return;
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ironside-layer-composite-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: dst_view,
                depth_slice: None,
                resolve_target: dst_resolve,
                ops: wgpu::Operations {
                    load: load_op,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_viewport(0.0, 0.0, instance.params[0], instance.params[1], 0.0, 1.0);
        pass.set_pipeline(&self.composite_pipeline);
        pass.set_bind_group(0, clip_bg, &[clip_offset]);
        pass.set_bind_group(1, &slot.resolved.bind_group, &[]);
        pass.set_vertex_buffer(0, buf.slice(offset..(offset + len)));
        pass.set_scissor_rect(scissor.x, scissor.y, scissor.width, scissor.height);
        pass.draw(0..6, 0..1);
    }
}
