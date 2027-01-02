pub(crate) mod blend;
pub(crate) mod cache;
pub(crate) mod gradient;
pub(crate) mod warmup;

pub use blend::BlendMode;
pub(crate) use blend::BlendedPipelines;
pub(crate) use gradient::VectorGradientPool;
pub use gradient::{GradientSpread, GradientStop, VectorGradient};
pub use warmup::PipelineWarmupReport;

use bytemuck::{Pod, Zeroable};
use ironside_core::geometry::Rect;
use ironside_core::scene::ImageId;
use ironside_core::types::Error;

pub(super) const RECT_MODE_SOLID: f32 = 0.0;
pub(super) const RECT_MODE_GRADIENT: f32 = 1.0;
pub(super) const RECT_MODE_SHADOW: f32 = 2.0;
pub(super) const RECT_MODE_RADIAL: f32 = 3.0;
pub(super) const RECT_MODE_INSET_SHADOW: f32 = 4.0;
pub(super) const RECT_MODE_AFFINE_SOLID: f32 = 5.0;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(super) struct RectInstance {
    pub(super) rect: [f32; 4],
    pub(super) fill_color: [f32; 4],
    pub(super) border_color: [f32; 4],
    pub(super) radii: [f32; 4],
    pub(super) params: [f32; 4],
    pub(super) extra: [f32; 4],
}

impl RectInstance {
    pub(super) fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
            0 => Float32x4,
            1 => Float32x4,
            2 => Float32x4,
            3 => Float32x4,
            4 => Float32x4,
            5 => Float32x4,
        ];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<RectInstance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &ATTRS,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct VectorVertex {
    pub(crate) ndc_pos: [f32; 2],
    pub(crate) color: [f32; 4],
    pub(crate) local_pos: [f32; 2],
}

impl VectorVertex {
    pub(super) fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![
            0 => Float32x2,
            1 => Float32x4,
            2 => Float32x2,
        ];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<VectorVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRS,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ScissorRect {
    pub(super) x: u32,
    pub(super) y: u32,
    pub(super) width: u32,
    pub(super) height: u32,
}

impl ScissorRect {
    pub(super) fn full(width: u32, height: u32) -> Self {
        Self {
            x: 0,
            y: 0,
            width,
            height,
        }
    }

    pub(super) fn from_logical(
        rect: Rect<f32>,
        scale: f32,
        target_w: u32,
        target_h: u32,
    ) -> Option<Self> {
        if !rect.x.is_finite()
            || !rect.y.is_finite()
            || !rect.width.is_finite()
            || !rect.height.is_finite()
            || rect.width <= 0.0
            || rect.height <= 0.0
        {
            return None;
        }
        let x0 = (rect.x * scale).floor().max(0.0) as u32;
        let y0 = (rect.y * scale).floor().max(0.0) as u32;
        let x1 = ((rect.x + rect.width) * scale)
            .ceil()
            .clamp(0.0, target_w as f32) as u32;
        let y1 = ((rect.y + rect.height) * scale)
            .ceil()
            .clamp(0.0, target_h as f32) as u32;
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        Some(Self {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        })
    }

    pub(super) fn intersect(self, other: Self) -> Option<Self> {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = (self.x + self.width).min(other.x + other.width);
        let y1 = (self.y + self.height).min(other.y + other.height);
        if x1 <= x0 || y1 <= y0 {
            None
        } else {
            Some(Self {
                x: x0,
                y: y0,
                width: x1 - x0,
                height: y1 - y0,
            })
        }
    }
}

pub(super) const MAIN_WGSL_SOURCE: &str = crate::shader::MAIN_WGSL_SOURCE;

pub(super) enum DrawBatch {
    Rects {
        scissor: ScissorRect,
        clip_slot: u32,
        blend: BlendMode,
        start: u32,
        count: u32,
    },
    Glyphs {
        scissor: ScissorRect,
        clip_slot: u32,
        page: crate::text::AtlasPageRef,
        start: u32,
        count: u32,
    },
    Images {
        scissor: ScissorRect,
        clip_slot: u32,
        image_id: ImageId,
        start: u32,
        count: u32,
    },
    YuvImages {
        scissor: ScissorRect,
        clip_slot: u32,
        image_id: ImageId,
        start: u32,
        count: u32,
    },
    Vectors {
        scissor: ScissorRect,
        clip_slot: u32,
        blend: BlendMode,
        gradient_slot: u32,
        start: u32,
        count: u32,
    },
}

pub(super) async fn request_adapter(
    instance: &wgpu::Instance,
    compatible_surface: Option<&wgpu::Surface<'_>>,
) -> Result<wgpu::Adapter, Error> {
    if let Ok(adapter) = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::default(),
            compatible_surface,
            force_fallback_adapter: false,
        })
        .await
    {
        return Ok(adapter);
    }

    instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface,
            force_fallback_adapter: true,
        })
        .await
        .map_err(|err| Error::RenderError(format!("no compatible wgpu adapter found: {err}")))
}

pub(super) async fn request_device(
    adapter: &wgpu::Adapter,
) -> Result<(wgpu::Device, wgpu::Queue, bool), Error> {
    let supports_pipeline_cache = adapter.features().contains(wgpu::Features::PIPELINE_CACHE);
    let required_features = if supports_pipeline_cache {
        wgpu::Features::PIPELINE_CACHE
    } else {
        wgpu::Features::empty()
    };
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("ironside-gpu-device"),
            required_features,
            required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                .using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::default(),
            trace: wgpu::Trace::Off,
        })
        .await
        .map_err(|err| Error::RenderError(format!("failed to create wgpu device: {err}")))?;
    Ok((device, queue, supports_pipeline_cache))
}

pub(super) fn create_shader_module(device: &wgpu::Device) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("ironside-gpu-shader"),
        source: wgpu::ShaderSource::Wgsl(MAIN_WGSL_SOURCE.into()),
    })
}

pub(super) fn create_rect_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    clip_bgl: &wgpu::BindGroupLayout,
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    blend: BlendMode,
    pipeline_cache: Option<&wgpu::PipelineCache>,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("ironside-rect-pipeline-layout"),
        bind_group_layouts: &[clip_bgl],
        push_constant_ranges: &[],
    });
    let label = format!("ironside-rect-pipeline-{}", blend.label_suffix());

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(&label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_rect"),
            buffers: &[RectInstance::layout()],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_rect"),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(blend.wgpu_blend_state()),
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

#[allow(clippy::too_many_arguments)]
pub(super) fn create_vector_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    clip_bgl: &wgpu::BindGroupLayout,
    grad_bgl: &wgpu::BindGroupLayout,
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    blend: BlendMode,
    pipeline_cache: Option<&wgpu::PipelineCache>,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("ironside-vector-pipeline-layout"),
        bind_group_layouts: &[clip_bgl, grad_bgl],
        push_constant_ranges: &[],
    });
    let label = format!("ironside-vector-pipeline-{}", blend.label_suffix());

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(&label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_vector"),
            buffers: &[VectorVertex::layout()],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_vector"),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(blend.wgpu_blend_state()),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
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
