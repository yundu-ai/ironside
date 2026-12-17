mod effects;
mod encode;
mod pipeline;

use ironside_core::geometry::Size;
use ironside_core::render::Renderer;
use ironside_core::scene::{ImageId, RenderScene};
use ironside_core::semantic::{MediaCapabilityMatrix, MediaRenderMode};
use ironside_core::types::Error;

use crate::frame::HeadlessFrame;
use crate::image::{ImagePipelineState, VECTOR_CACHE_ID_BIT};
use crate::surface::{SurfaceLifecycle, SurfaceState, sanitize_scale};
use crate::text::TextPipelineState;
#[cfg(feature = "vector")]
use crate::vector::VectorRasterizer;
use pipeline::{create_rect_pipeline, create_shader_module, request_adapter, request_device};

struct ActiveSurface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

/// `wgpu`-based renderer supporting both headless offscreen RGBA readback and windowed surface presentation.
pub struct GpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    target_format: wgpu::TextureFormat,
    rect_pipeline: wgpu::RenderPipeline,
    text_state: TextPipelineState,
    image_state: ImagePipelineState,
    #[cfg(feature = "vector")]
    vector_rasterizer: VectorRasterizer,
    surface: Option<ActiveSurface>,
    lifecycle: SurfaceLifecycle,
    last_scene: Option<RenderScene>,
}

impl GpuRenderer {
    /// Creates a headless renderer synchronously on native targets by blocking on
    /// [`Self::new_headless_async`].
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_headless() -> Result<Self, Error> {
        pollster::block_on(Self::new_headless_async())
    }

    /// Asynchronously creates a headless renderer, preferring a hardware adapter and falling back
    /// to a software adapter.
    pub async fn new_headless_async() -> Result<Self, Error> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = request_adapter(&instance, None).await?;
        let (device, queue) = request_device(&adapter).await?;
        let target_format = wgpu::TextureFormat::Rgba8Unorm;
        let shader = create_shader_module(&device);
        let rect_pipeline = create_rect_pipeline(&device, &shader, target_format);
        let text_state = TextPipelineState::new(&device, &shader, target_format);
        let image_state = ImagePipelineState::new(&device, &shader, target_format);
        Ok(Self {
            device,
            queue,
            target_format,
            rect_pipeline,
            text_state,
            image_state,
            #[cfg(feature = "vector")]
            vector_rasterizer: VectorRasterizer::new(),
            surface: None,
            lifecycle: SurfaceLifecycle::new(Size::new(1.0, 1.0), 1.0),
            last_scene: None,
        })
    }

    /// Creates a windowed renderer synchronously on native targets by blocking on
    /// [`Self::new_with_surface_async`].
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_with_surface(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        logical_size: Size<f32>,
        scale_factor: f32,
    ) -> Result<Self, Error> {
        pollster::block_on(Self::new_with_surface_async(
            target,
            logical_size,
            scale_factor,
        ))
    }

    /// Asynchronously creates a windowed renderer bound to a platform-provided
    /// [`wgpu::SurfaceTarget`].
    pub async fn new_with_surface_async(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        logical_size: Size<f32>,
        scale_factor: f32,
    ) -> Result<Self, Error> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface = instance
            .create_surface(target)
            .map_err(|err| Error::RenderError(format!("failed to create wgpu surface: {err}")))?;
        let adapter = request_adapter(&instance, Some(&surface)).await?;
        let (device, queue) = request_device(&adapter).await?;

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
        let image_state = ImagePipelineState::new(&device, &shader, target_format);

        Ok(Self {
            device,
            queue,
            target_format,
            rect_pipeline,
            text_state,
            image_state,
            #[cfg(feature = "vector")]
            vector_rasterizer: VectorRasterizer::new(),
            surface: Some(ActiveSurface { surface, config }),
            lifecycle,
            last_scene: None,
        })
    }

    pub fn surface_lifecycle(&self) -> &SurfaceLifecycle {
        &self.lifecycle
    }

    /// Reconfigures the surface for a new logical size or scale factor and marks a full redraw.
    pub fn resize(&mut self, logical_size: Size<f32>, scale_factor: f32) {
        self.lifecycle.begin_resize(logical_size, scale_factor);
        self.reconfigure_surface_if_active();
    }

    /// Suspends surface submission while minimized or backgrounded.
    pub fn pause(&mut self) {
        self.lifecycle.pause();
    }

    /// Resumes rendering after minimization or backgrounding, reconfiguring the surface for a full redraw.
    pub fn resume(&mut self, logical_size: Size<f32>, scale_factor: f32) {
        self.lifecycle.begin_resume(logical_size, scale_factor);
        self.reconfigure_surface_if_active();
    }

    /// Recovers from a lost or outdated surface by reconfiguring it and marking a full redraw.
    pub fn handle_surface_lost(&mut self) {
        self.lifecycle.mark_lost();
        self.reconfigure_surface_if_active();
    }

    /// Presents `scene` to the active surface; returns `Ok(false)` without error when paused or timed out.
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

    /// Registers additional in-memory TTF/OTF font bytes with the text rasterizer.
    pub fn register_font_bytes(&mut self, bytes: Vec<u8>) {
        self.text_state.load_font_bytes(bytes);
    }

    /// Uploads or updates an external Straight RGBA8 texture (video frame or bitmap).
    ///
    /// IDs with the reserved high bit (`1u64 << 63`) are rejected to keep the internal vector cache isolated.
    pub fn upload_rgba_texture(
        &mut self,
        id: ImageId,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<(), Error> {
        if (id.0 & VECTOR_CACHE_ID_BIT) != 0 {
            return Err(Error::RenderError(format!(
                "ImageId({}) uses reserved high-bit vector cache namespace",
                id.0
            )));
        }
        let _ = self.image_state.upload_rgba(
            &self.device,
            &self.queue,
            id,
            width,
            height,
            rgba,
            false,
        )?;
        Ok(())
    }

    /// Removes a cached external RGBA8 texture by `ImageId`.
    pub fn remove_rgba_texture(&mut self, id: ImageId) -> bool {
        if (id.0 & VECTOR_CACHE_ID_BIT) != 0 {
            return false;
        }
        self.image_state.remove(id)
    }

    /// Clears all external RGBA8 textures while retaining internal vector raster cache entries.
    pub fn clear_rgba_textures(&mut self) {
        self.image_state.clear_external();
    }

    /// Configures bounded LRU entry count and byte budget for the GPU texture cache.
    pub fn set_texture_cache_limits(&mut self, max_entries: usize, max_bytes: usize) {
        self.image_state.set_cache_limits(max_entries, max_bytes);
    }

    /// Returns `(entry_count, total_bytes)` currently resident in the GPU texture cache.
    pub fn texture_cache_stats(&self) -> (usize, usize) {
        (
            self.image_state.cached_texture_count(),
            self.image_state.cached_texture_bytes(),
        )
    }

    /// Returns the media & vector capability matrix for this renderer configuration.
    pub fn media_capabilities(&self, has_media_provider: bool) -> MediaCapabilityMatrix {
        if cfg!(feature = "vector") {
            if has_media_provider {
                MediaCapabilityMatrix::gpu_with_media_provider()
            } else {
                MediaCapabilityMatrix::gpu_without_media_provider()
            }
        } else {
            MediaCapabilityMatrix {
                video: if has_media_provider {
                    MediaRenderMode::GpuTexture
                } else {
                    MediaRenderMode::FallbackSummary
                },
                audio: MediaRenderMode::FallbackSummary,
                vector_graphic: MediaRenderMode::FallbackSummary,
                canvas: MediaRenderMode::FallbackSummary,
            }
        }
    }

    pub fn texture_format(&self) -> wgpu::TextureFormat {
        self.target_format
    }

    /// Renders `scene` to an offscreen `Rgba8Unorm` texture scaled by `scale_factor` and reads back pixels.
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
            "rectangle"
                | "corner_radius"
                | "border"
                | "clip"
                | "text"
                | "hidpi"
                | "headless"
                | "image"
        ) || (cfg!(feature = "vector") && matches!(feature, "path" | "vector_graphic"))
    }
}
