use bytemuck::{Pod, Zeroable};
use ironside_geometry::{Rect, Size};
use ironside_render::Renderer;
use ironside_scene::{DrawCall, RenderScene};
use ironside_style::Color;
use ironside_types::Error;

use crate::frame::HeadlessFrame;
use crate::surface::{SurfaceLifecycle, SurfaceState, sanitize_scale};
use crate::text::{GlyphInstance, TextPipelineState};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct RectInstance {
    rect: [f32; 4],
    fill_color: [f32; 4],
    border_color: [f32; 4],
    params: [f32; 4],
}

impl RectInstance {
    fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
            0 => Float32x4,
            1 => Float32x4,
            2 => Float32x4,
            3 => Float32x4,
        ];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<RectInstance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &ATTRS,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ScissorRect {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

impl ScissorRect {
    fn full(width: u32, height: u32) -> Self {
        Self {
            x: 0,
            y: 0,
            width,
            height,
        }
    }

    fn from_logical(rect: Rect<f32>, scale: f32, target_w: u32, target_h: u32) -> Option<Self> {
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

    fn intersect(self, other: Self) -> Option<Self> {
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

enum DrawBatch {
    Rects {
        scissor: ScissorRect,
        start: u32,
        count: u32,
    },
    Glyphs {
        scissor: ScissorRect,
        start: u32,
        count: u32,
    },
}

struct ActiveSurface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

/// 基于 `wgpu 24` 的 GPU 渲染器，支持无头离屏像素输出与窗口 Surface 渲染。
pub struct GpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    target_format: wgpu::TextureFormat,
    rect_pipeline: wgpu::RenderPipeline,
    text_state: TextPipelineState,
    surface: Option<ActiveSurface>,
    lifecycle: SurfaceLifecycle,
    last_scene: Option<RenderScene>,
}

impl GpuRenderer {
    /// 创建无头离屏模式的 `GpuRenderer`（自动优先硬件适配器，必要时回退软件适配器）。
    pub fn new_headless() -> Result<Self, Error> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = request_adapter(&instance, None)?;
        let (device, queue) = request_device(&adapter)?;
        let target_format = wgpu::TextureFormat::Rgba8Unorm;
        let shader = create_shader_module(&device);
        let rect_pipeline = create_rect_pipeline(&device, &shader, target_format);
        let text_state = TextPipelineState::new(&device, &shader, target_format);
        Ok(Self {
            device,
            queue,
            target_format,
            rect_pipeline,
            text_state,
            surface: None,
            lifecycle: SurfaceLifecycle::new(Size::new(1.0, 1.0), 1.0),
            last_scene: None,
        })
    }

    /// 基于 Platform Host 提供的 `wgpu::SurfaceTarget<'static>`（如 `Arc<winit::window::Window>`）创建窗口模式渲染器。
    pub fn new_with_surface(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        logical_size: Size<f32>,
        scale_factor: f32,
    ) -> Result<Self, Error> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface = instance
            .create_surface(target)
            .map_err(|err| Error::RenderError(format!("failed to create wgpu surface: {err}")))?;
        let adapter = request_adapter(&instance, Some(&surface))?;
        let (device, queue) = request_device(&adapter)?;

        let caps = surface.get_capabilities(&adapter);
        let target_format = caps
            .formats
            .iter()
            .copied()
            .find(|fmt| !fmt.is_srgb())
            .or_else(|| caps.formats.first().copied())
            .ok_or_else(|| Error::RenderError("surface supports no texture formats".into()))?;

        let mut lifecycle = SurfaceLifecycle::new(logical_size, scale_factor);
        let (phys_w, phys_h) = lifecycle.physical_size().unwrap_or((1, 1));
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: target_format,
            width: phys_w,
            height: phys_h,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        if lifecycle.state() == SurfaceState::Ready {
            surface.configure(&device, &config);
            lifecycle.finish_reconfigure();
        }

        let shader = create_shader_module(&device);
        let rect_pipeline = create_rect_pipeline(&device, &shader, target_format);
        let text_state = TextPipelineState::new(&device, &shader, target_format);

        Ok(Self {
            device,
            queue,
            target_format,
            rect_pipeline,
            text_state,
            surface: Some(ActiveSurface { surface, config }),
            lifecycle,
            last_scene: None,
        })
    }

    /// 返回当前 Surface 生命周期状态机。
    pub fn surface_lifecycle(&self) -> &SurfaceLifecycle {
        &self.lifecycle
    }

    /// 窗口尺寸或高分屏倍率变化时重建 Surface 配置并标记全量重绘。
    pub fn resize(&mut self, logical_size: Size<f32>, scale_factor: f32) {
        self.lifecycle.begin_resize(logical_size, scale_factor);
        self.reconfigure_surface_if_active();
    }

    /// 窗口最小化或切后台时暂停渲染提交。
    pub fn pause(&mut self) {
        self.lifecycle.pause();
    }

    /// 窗口恢复或切前台时重建配置并标记全量重绘。
    pub fn resume(&mut self, logical_size: Size<f32>, scale_factor: f32) {
        self.lifecycle.begin_resume(logical_size, scale_factor);
        self.reconfigure_surface_if_active();
    }

    /// 主动恢复丢失/过期的 Surface 配置并标记全量重绘。
    pub fn handle_surface_lost(&mut self) {
        self.lifecycle.mark_lost();
        self.reconfigure_surface_if_active();
    }

    /// 将 `RenderScene` 渲染提交到当前窗口 Surface；处于 `Paused` 时安全跳过并返回 `Ok(false)`。
    pub fn render_to_surface(&mut self, scene: &RenderScene) -> Result<bool, Error> {
        if self.lifecycle.state() == SurfaceState::Paused {
            return Ok(false);
        }
        if self.lifecycle.state() != SurfaceState::Ready {
            self.reconfigure_surface_if_active();
        }
        if self.lifecycle.state() != SurfaceState::Ready {
            return Ok(false);
        }

        let output = {
            let Some(active) = self.surface.as_ref() else {
                return Err(Error::RenderError(
                    "render_to_surface called on headless GpuRenderer".into(),
                ));
            };
            match active.surface.get_current_texture() {
                Ok(frame) => frame,
                Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                    self.handle_surface_lost();
                    let active = self.surface.as_ref().expect("surface exists");
                    active.surface.get_current_texture().map_err(|err| {
                        Error::RenderError(format!("surface recovery failed: {err}"))
                    })?
                }
                Err(wgpu::SurfaceError::Timeout) => return Ok(false),
                Err(err) => {
                    return Err(Error::RenderError(format!("surface acquire failed: {err}")));
                }
            }
        };

        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let (width, height) = self.lifecycle.physical_size().unwrap_or((1, 1));
        let scale = self.lifecycle.scale_factor();

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("ironside-surface-encoder"),
            });
        self.encode_scene(&mut encoder, &view, scene, width, height, scale);
        self.queue.submit(std::iter::once(encoder.finish()));
        output.present();
        self.lifecycle.mark_rendered();
        Ok(true)
    }

    fn reconfigure_surface_if_active(&mut self) {
        let Some((w, h)) = self.lifecycle.physical_size() else {
            self.lifecycle.pause();
            return;
        };
        if let Some(active) = self.surface.as_mut() {
            active.config.width = w;
            active.config.height = h;
            active.surface.configure(&self.device, &active.config);
        }
        self.lifecycle.finish_reconfigure();
    }

    /// 向内置文字光栅化器注册额外的内存字体数据（TTF / OTF）作为补充或兜底字体。
    pub fn register_font_bytes(&mut self, bytes: Vec<u8>) {
        self.text_state.load_font_bytes(bytes);
    }

    /// 获取当前渲染管线使用的纹理格式。
    pub fn texture_format(&self) -> wgpu::TextureFormat {
        self.target_format
    }

    /// 将 `RenderScene` 渲染到无头离屏 `Rgba8Unorm` 纹理并回读像素缓冲区。
    pub fn render_to_rgba(
        &mut self,
        scene: &RenderScene,
        logical_size: Size<f32>,
        scale_factor: f32,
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

        self.encode_scene(&mut encoder, &view, scene, width, height, scale);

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

        let slice = readback_buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device.poll(wgpu::Maintain::Wait);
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

    fn encode_scene(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        scene: &RenderScene,
        target_w: u32,
        target_h: u32,
        scale: f32,
    ) {
        let mut rect_instances: Vec<RectInstance> = Vec::new();
        let mut glyph_instances: Vec<GlyphInstance> = Vec::new();
        let mut batches: Vec<DrawBatch> = Vec::new();
        let mut clip_stack: Vec<Option<ScissorRect>> =
            vec![Some(ScissorRect::full(target_w, target_h))];
        let viewport = [target_w as f32, target_h as f32];

        for call in &scene.draw_calls {
            let active_clip = clip_stack.last().copied().flatten();
            match call {
                DrawCall::PushClip(clip) => {
                    let next = active_clip.and_then(|cur| {
                        ScissorRect::from_logical(clip.rect, scale, target_w, target_h)
                            .and_then(|r| cur.intersect(r))
                    });
                    clip_stack.push(next);
                }
                DrawCall::PopClip => {
                    if clip_stack.len() > 1 {
                        clip_stack.pop();
                    }
                }
                DrawCall::Rectangle {
                    rect,
                    color,
                    corner_radius,
                    border,
                } => {
                    let Some(scissor) = active_clip else {
                        continue;
                    };
                    if !rect.x.is_finite()
                        || !rect.y.is_finite()
                        || !rect.width.is_finite()
                        || !rect.height.is_finite()
                        || rect.width <= 0.0
                        || rect.height <= 0.0
                    {
                        continue;
                    }
                    let (border_color, border_width) = match border {
                        Some(b) if b.width.is_finite() && b.width > 0.0 && b.color.a > 0 => {
                            (color_to_f32(b.color), b.width * scale)
                        }
                        _ => ([0.0, 0.0, 0.0, 0.0], 0.0),
                    };
                    let radius = if corner_radius.is_finite() && *corner_radius > 0.0 {
                        *corner_radius * scale
                    } else {
                        0.0
                    };
                    let start = rect_instances.len() as u32;
                    rect_instances.push(RectInstance {
                        rect: [
                            rect.x * scale,
                            rect.y * scale,
                            rect.width * scale,
                            rect.height * scale,
                        ],
                        fill_color: color_to_f32(*color),
                        border_color,
                        params: [radius, border_width, viewport[0], viewport[1]],
                    });
                    if let Some(DrawBatch::Rects {
                        scissor: prev,
                        count,
                        ..
                    }) = batches.last_mut()
                    {
                        if *prev == scissor {
                            *count += 1;
                            continue;
                        }
                    }
                    batches.push(DrawBatch::Rects {
                        scissor,
                        start,
                        count: 1,
                    });
                }
                DrawCall::Text {
                    position,
                    text,
                    color,
                    font_size,
                } => {
                    let Some(scissor) = active_clip else {
                        continue;
                    };
                    if !position.x.is_finite() || !position.y.is_finite() {
                        continue;
                    }
                    let clip_right_logical = (scissor.x + scissor.width) as f32 / scale;
                    let wrap_max = if clip_stack.len() > 1 {
                        Some((clip_right_logical - position.x).max(1.0))
                    } else {
                        None
                    };
                    let glyphs = self.text_state.prepare_text(
                        &self.queue,
                        *position,
                        text,
                        *color,
                        *font_size,
                        scale,
                        viewport,
                        wrap_max,
                    );
                    if glyphs.is_empty() {
                        continue;
                    }
                    let start = glyph_instances.len() as u32;
                    let added = glyphs.len() as u32;
                    glyph_instances.extend(glyphs);
                    if let Some(DrawBatch::Glyphs {
                        scissor: prev,
                        count,
                        ..
                    }) = batches.last_mut()
                    {
                        if *prev == scissor {
                            *count += added;
                            continue;
                        }
                    }
                    batches.push(DrawBatch::Glyphs {
                        scissor,
                        start,
                        count: added,
                    });
                }
                DrawCall::Image { .. } | DrawCall::Path { .. } => {}
            }
        }

        let rect_buffer = upload_vertex_slice(
            &self.device,
            &self.queue,
            "ironside-rect-instances",
            &rect_instances,
        );
        let glyph_buffer = upload_vertex_slice(
            &self.device,
            &self.queue,
            "ironside-glyph-instances",
            &glyph_instances,
        );

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ironside-scene-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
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

        for batch in &batches {
            match *batch {
                DrawBatch::Rects {
                    scissor,
                    start,
                    count,
                } => {
                    if let Some(buf) = &rect_buffer {
                        pass.set_pipeline(&self.rect_pipeline);
                        pass.set_vertex_buffer(0, buf.slice(..));
                        pass.set_scissor_rect(scissor.x, scissor.y, scissor.width, scissor.height);
                        pass.draw(0..6, start..(start + count));
                    }
                }
                DrawBatch::Glyphs {
                    scissor,
                    start,
                    count,
                } => {
                    if let Some(buf) = &glyph_buffer {
                        pass.set_pipeline(self.text_state.pipeline());
                        pass.set_bind_group(0, self.text_state.bind_group(), &[]);
                        pass.set_vertex_buffer(0, buf.slice(..));
                        pass.set_scissor_rect(scissor.x, scissor.y, scissor.width, scissor.height);
                        pass.draw(0..6, start..(start + count));
                    }
                }
            }
        }
    }
}

impl Renderer for GpuRenderer {
    fn render(&mut self, scene: &RenderScene) {
        self.last_scene = Some(scene.clone());
    }

    fn name(&self) -> &'static str {
        "GpuRenderer"
    }

    fn supports(&self, feature: &str) -> bool {
        matches!(
            feature,
            "rectangle" | "corner_radius" | "border" | "clip" | "text" | "hidpi" | "headless"
        )
    }
}

fn upload_vertex_slice<T: Pod>(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    items: &[T],
) -> Option<wgpu::Buffer> {
    if items.is_empty() {
        return None;
    }
    let raw = bytemuck::cast_slice(items);
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: raw.len() as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&buf, 0, raw);
    Some(buf)
}

fn color_to_f32(color: Color) -> [f32; 4] {
    [
        f32::from(color.r) / 255.0,
        f32::from(color.g) / 255.0,
        f32::from(color.b) / 255.0,
        f32::from(color.a) / 255.0,
    ]
}

fn request_adapter(
    instance: &wgpu::Instance,
    compatible_surface: Option<&wgpu::Surface<'_>>,
) -> Result<wgpu::Adapter, Error> {
    if let Some(adapter) =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::default(),
            compatible_surface,
            force_fallback_adapter: false,
        }))
    {
        return Ok(adapter);
    }

    pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface,
        force_fallback_adapter: true,
    }))
    .ok_or_else(|| Error::RenderError("no compatible wgpu adapter found".into()))
}

fn request_device(adapter: &wgpu::Adapter) -> Result<(wgpu::Device, wgpu::Queue), Error> {
    pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("ironside-gpu-device"),
            required_features: wgpu::Features::empty(),
            required_limits:
                wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::default(),
        },
        None,
    ))
    .map_err(|err| Error::RenderError(format!("failed to create wgpu device: {err}")))
}

fn create_shader_module(device: &wgpu::Device) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("ironside-gpu-shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
    })
}

fn create_rect_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    target_format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("ironside-rect-pipeline-layout"),
        bind_group_layouts: &[],
        push_constant_ranges: &[],
    });

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("ironside-rect-pipeline"),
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
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}
