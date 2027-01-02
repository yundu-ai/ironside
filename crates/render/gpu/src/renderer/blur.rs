//! ROI-cropped, downsampled Dual-Kawase backdrop blur passes and layer pipeline builders.

use super::buffer_pool::DynamicVertexBuffer;
use super::layer::{LayerInstance, OffscreenTex};
use super::pipeline::ScissorRect;

pub(super) struct BlurScratch {
    pub(super) src_w: u32,
    pub(super) src_h: u32,
    pub(super) down_w: u32,
    pub(super) down_h: u32,
    pub(super) src: OffscreenTex,
    pub(super) down_a: OffscreenTex,
    pub(super) down_b: OffscreenTex,
    pub(super) backdrop_bg: wgpu::BindGroup,
    pub(super) idle_frames: u32,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct BlurRoi {
    pub(super) x: u32,
    pub(super) y: u32,
    pub(super) w: u32,
    pub(super) h: u32,
    pub(super) downsample: u32,
}

impl BlurRoi {
    /// Computes the clamped physical-pixel ROI covering `rect_px` plus blur spread padding.
    pub(super) fn from_rect(
        rect_px: [f32; 4],
        blur_px: f32,
        target_w: u32,
        target_h: u32,
    ) -> Option<Self> {
        let pad = (blur_px * 2.0).ceil().clamp(4.0, 96.0);
        let x0 = (rect_px[0] - pad).floor().max(0.0) as u32;
        let y0 = (rect_px[1] - pad).floor().max(0.0) as u32;
        let x1 = (rect_px[0] + rect_px[2] + pad)
            .ceil()
            .clamp(0.0, target_w as f32) as u32;
        let y1 = (rect_px[1] + rect_px[3] + pad)
            .ceil()
            .clamp(0.0, target_h as f32) as u32;
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let downsample = if blur_px > 16.0 { 8 } else { 4 };
        Some(Self {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
            downsample,
        })
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn encode_backdrop_passes(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    encoder: &mut wgpu::CommandEncoder,
    layer_buf: &mut DynamicVertexBuffer,
    blur_pipeline: &wgpu::RenderPipeline,
    backdrop_pipeline: &wgpu::RenderPipeline,
    scratch: &BlurScratch,
    src_texture: &wgpu::Texture,
    dst_view: &wgpu::TextureView,
    dst_resolve: Option<&wgpu::TextureView>,
    roi: BlurRoi,
    blur_px: f32,
    mut instance: LayerInstance,
    scissor: ScissorRect,
    clip_bg: &wgpu::BindGroup,
    clip_offset: u32,
) {
    // Copy only the padded local ROI instead of the entire framebuffer.
    encoder.copy_texture_to_texture(
        wgpu::TexelCopyTextureInfo {
            texture: src_texture,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: roi.x,
                y: roi.y,
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyTextureInfo {
            texture: &scratch.src.texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::Extent3d {
            width: roi.w,
            height: roi.h,
            depth_or_array_layers: 1,
        },
    );

    let dw = scratch.down_w.max(1);
    let dh = scratch.down_h.max(1);
    let down_rect = [0.0, 0.0, dw as f32, dh as f32];
    let down_vp = [dw as f32, dh as f32];
    let src_texel = [
        1.0 / scratch.src_w.max(1) as f32,
        1.0 / scratch.src_h.max(1) as f32,
    ];
    let down_texel = [1.0 / dw as f32, 1.0 / dh as f32];
    let scaled_step = (blur_px / roi.downsample as f32).clamp(0.5, 4.0);

    // Downsample + horizontal blur from ROI src into down_a, then vertical blur into down_b.
    run_blur_pass(
        device,
        queue,
        encoder,
        layer_buf,
        blur_pipeline,
        clip_bg,
        &scratch.src.bind_group,
        &scratch.down_a.view,
        down_rect,
        down_vp,
        [1.0, 0.0],
        src_texel,
        scaled_step * (roi.downsample as f32 * 0.5),
    );
    run_blur_pass(
        device,
        queue,
        encoder,
        layer_buf,
        blur_pipeline,
        clip_bg,
        &scratch.down_a.bind_group,
        &scratch.down_b.view,
        down_rect,
        down_vp,
        [0.0, 1.0],
        down_texel,
        scaled_step,
    );

    // Second Dual-Kawase refinement pass at reduced resolution for smooth large radii.
    if blur_px > 6.0 {
        let step2 = (scaled_step * 1.5).clamp(1.0, 6.0);
        run_blur_pass(
            device,
            queue,
            encoder,
            layer_buf,
            blur_pipeline,
            clip_bg,
            &scratch.down_b.bind_group,
            &scratch.down_a.view,
            down_rect,
            down_vp,
            [1.0, 0.0],
            down_texel,
            step2,
        );
        run_blur_pass(
            device,
            queue,
            encoder,
            layer_buf,
            blur_pipeline,
            clip_bg,
            &scratch.down_a.bind_group,
            &scratch.down_b.view,
            down_rect,
            down_vp,
            [0.0, 1.0],
            down_texel,
            step2,
        );
    }

    // Map fragment pixel coordinates into the ROI texture's normalized UV space.
    instance.extra = [
        roi.x as f32,
        roi.y as f32,
        scratch.src_w as f32,
        scratch.src_h as f32,
    ];
    let Some((buf, offset, len)) = layer_buf.write(device, queue, &[instance]) else {
        return;
    };
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("ironside-backdrop-composite-pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: dst_view,
            depth_slice: None,
            resolve_target: dst_resolve,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
    });
    pass.set_viewport(0.0, 0.0, instance.params[0], instance.params[1], 0.0, 1.0);
    pass.set_pipeline(backdrop_pipeline);
    pass.set_bind_group(0, clip_bg, &[clip_offset]);
    pass.set_bind_group(1, &scratch.backdrop_bg, &[]);
    pass.set_vertex_buffer(0, buf.slice(offset..(offset + len)));
    pass.set_scissor_rect(scissor.x, scissor.y, scissor.width, scissor.height);
    pass.draw(0..6, 0..1);
}

#[allow(clippy::too_many_arguments)]
fn run_blur_pass(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    encoder: &mut wgpu::CommandEncoder,
    layer_buf: &mut DynamicVertexBuffer,
    pipeline: &wgpu::RenderPipeline,
    clip_bg: &wgpu::BindGroup,
    src_bg: &wgpu::BindGroup,
    dst_view: &wgpu::TextureView,
    full_rect: [f32; 4],
    viewport: [f32; 2],
    dir: [f32; 2],
    texel: [f32; 2],
    step: f32,
) {
    let inst = LayerInstance {
        rect: full_rect,
        radii: [0.0; 4],
        params: [viewport[0], viewport[1], 1.0, step],
        extra: [dir[0], dir[1], texel[0], texel[1]],
    };
    let Some((buf, offset, len)) = layer_buf.write(device, queue, &[inst]) else {
        return;
    };
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("ironside-blur-pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: dst_view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, clip_bg, &[0]);
    pass.set_bind_group(1, src_bg, &[]);
    pass.set_vertex_buffer(0, buf.slice(offset..(offset + len)));
    pass.draw(0..6, 0..1);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_layer_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    label: &str,
    frag_entry: &str,
    target_format: wgpu::TextureFormat,
    blend: wgpu::BlendState,
    sample_count: u32,
    pipeline_cache: Option<&wgpu::PipelineCache>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_layer"),
            buffers: &[LayerInstance::layout()],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(frag_entry),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(blend),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: sample_count,
            ..Default::default()
        },
        multiview: None,
        cache: pipeline_cache,
    })
}

pub(super) fn create_msaa_texture(
    device: &wgpu::Device,
    label: &str,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    sample_count: u32,
) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view)
}
