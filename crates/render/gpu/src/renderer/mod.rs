mod batch;
mod blur;
mod buffer_pool;
mod cache_codec;
mod clip;
pub(crate) mod color;
mod effects;
mod encode;
mod layer;
mod media;
mod pass;
pub(crate) mod pipeline;
mod present;
mod readback;
mod software_guard;
mod targets;
mod text;
mod vector;

pub use vector::VectorRenderStats;

use ironside_core::geometry::Size;
use ironside_core::render::Renderer;
use ironside_core::scene::RenderScene;
use ironside_core::types::Error;

use crate::image::{
    ExternalTextureReleaseGuard, ImagePipelineState, YUV_WGSL_SOURCE, YuvPipelineState,
};
use crate::surface::{SurfaceLifecycle, SurfaceState};
use crate::text::TextPipelineState;
#[cfg(feature = "vector")]
use crate::vector::VectorRasterizer;
use buffer_pool::InstanceBufferPool;
use clip::ClipUniformPool;
use color::{negotiate_sample_count, select_surface_format};
use layer::LayerPipelineState;
use pass::PendingDraws;
use pipeline::cache::{
    PipelineCacheConfig, PipelineCacheKey, PipelineCacheMetrics, PipelineCacheSession,
    combined_wgsl_hash,
};
use pipeline::{
    BlendedPipelines, MAIN_WGSL_SOURCE, VectorGradientPool, create_shader_module, request_adapter,
    request_device,
};
use software_guard::SoftwareDriverPermit;

struct ActiveSurface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    supports_copy_src: bool,
}

/// `wgpu`-based renderer supporting both headless offscreen RGBA readback and windowed surface presentation.
pub struct GpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    clip_pool: ClipUniformPool,
    vector_grad_pool: VectorGradientPool,
    buffer_pool: InstanceBufferPool,
    pending_draws: PendingDraws,
    shader: wgpu::ShaderModule,
    blended_pipelines: BlendedPipelines,
    text_state: TextPipelineState,
    image_state: ImagePipelineState,
    yuv_state: YuvPipelineState,
    layer_state: LayerPipelineState,
    #[cfg(feature = "vector")]
    vector_rasterizer: VectorRasterizer,
    vector_stats: VectorRenderStats,
    frame_external_guards: Vec<ExternalTextureReleaseGuard>,
    pipeline_cache_session: PipelineCacheSession,
    pipeline_cache_metrics: PipelineCacheMetrics,
    surface: Option<ActiveSurface>,
    lifecycle: SurfaceLifecycle,
    last_scene: Option<RenderScene>,
    // Kept last so all wgpu/Vulkan resources drop before releasing the software driver permit.
    _software_driver_permit: Option<SoftwareDriverPermit>,
}

impl GpuRenderer {
    /// Creates a headless renderer synchronously (`sample_count = 1`) on native targets.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_headless() -> Result<Self, Error> {
        Self::new_headless_msaa(1)
    }

    /// Creates a headless renderer synchronously with explicit persistent pipeline cache config.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_headless_with_cache(cache_config: PipelineCacheConfig) -> Result<Self, Error> {
        Self::new_headless_msaa_with_cache(1, cache_config)
    }

    /// Creates a headless renderer synchronously with explicit MSAA `sample_count` (`1` or `4`).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_headless_msaa(sample_count: u32) -> Result<Self, Error> {
        Self::new_headless_msaa_with_cache(sample_count, PipelineCacheConfig::default())
    }

    /// Creates a headless renderer synchronously with explicit MSAA and pipeline cache config.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_headless_msaa_with_cache(
        sample_count: u32,
        cache_config: PipelineCacheConfig,
    ) -> Result<Self, Error> {
        pollster::block_on(Self::new_headless_msaa_with_cache_async(
            sample_count,
            cache_config,
        ))
    }

    /// Asynchronously creates a headless renderer (`sample_count = 1`).
    pub async fn new_headless_async() -> Result<Self, Error> {
        Self::new_headless_msaa_async(1).await
    }

    /// Asynchronously creates a headless renderer with explicit MSAA `sample_count` (`1` or `4`).
    pub async fn new_headless_msaa_async(sample_count: u32) -> Result<Self, Error> {
        Self::new_headless_msaa_with_cache_async(sample_count, PipelineCacheConfig::default()).await
    }

    /// Asynchronously creates a headless renderer with explicit MSAA and pipeline cache config.
    pub async fn new_headless_msaa_with_cache_async(
        sample_count: u32,
        cache_config: PipelineCacheConfig,
    ) -> Result<Self, Error> {
        let probe_permit = SoftwareDriverPermit::acquire_for_probe();
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = request_adapter(&instance, None).await?;
        let adapter_info = adapter.get_info();
        let permit = SoftwareDriverPermit::finalize_for_adapter(probe_permit, &adapter_info);
        let target_format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let format_flags = adapter.get_texture_format_features(target_format).flags;
        let negotiated = negotiate_sample_count(sample_count, format_flags)?;
        let (device, queue, hw_cache_supported) = request_device(&adapter).await?;

        Ok(Self::build_renderer(
            device,
            queue,
            &adapter_info,
            hw_cache_supported,
            &cache_config,
            target_format,
            negotiated,
            None,
            SurfaceLifecycle::new(Size::new(1.0, 1.0), 1.0),
            permit,
        ))
    }

    /// Creates a windowed renderer synchronously (`sample_count = 1`) on native targets.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_with_surface(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        logical_size: Size<f32>,
        scale_factor: f32,
    ) -> Result<Self, Error> {
        Self::new_with_surface_msaa(target, logical_size, scale_factor, 1)
    }

    /// Creates a windowed renderer synchronously with configurable MSAA `sample_count` (`1` or `4`,
    /// negotiated against adapter surface format capabilities).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_with_surface_msaa(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        logical_size: Size<f32>,
        scale_factor: f32,
        sample_count: u32,
    ) -> Result<Self, Error> {
        pollster::block_on(Self::new_with_surface_msaa_async(
            target,
            logical_size,
            scale_factor,
            sample_count,
        ))
    }

    /// Creates a windowed renderer synchronously from a platform-provided unsafe raw surface
    /// target (`sample_count = 1`).
    ///
    /// # Safety
    /// The underlying native surface handle inside `target` must outlive the returned `GpuRenderer`.
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(unsafe_code)]
    pub unsafe fn new_with_surface_unsafe(
        target: wgpu::SurfaceTargetUnsafe,
        logical_size: Size<f32>,
        scale_factor: f32,
    ) -> Result<Self, Error> {
        // SAFETY: Forwarded from caller's lifetime guarantee.
        unsafe { Self::new_with_surface_unsafe_msaa(target, logical_size, scale_factor, 1) }
    }

    /// Creates a windowed renderer synchronously from an unsafe raw surface target with
    /// configurable MSAA `sample_count` (`1` or `4`, negotiated against adapter capabilities).
    ///
    /// # Safety
    /// The underlying native surface handle inside `target` must outlive the returned `GpuRenderer`.
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(unsafe_code)]
    pub unsafe fn new_with_surface_unsafe_msaa(
        target: wgpu::SurfaceTargetUnsafe,
        logical_size: Size<f32>,
        scale_factor: f32,
        sample_count: u32,
    ) -> Result<Self, Error> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        // SAFETY: Caller guarantees the native surface handle outlives the created surface.
        let surface = unsafe { instance.create_surface_unsafe(target) }.map_err(|err| {
            Error::RenderError(format!("failed to create unsafe wgpu surface: {err}"))
        })?;
        pollster::block_on(Self::finish_surface_init(
            instance,
            surface,
            logical_size,
            scale_factor,
            sample_count,
            PipelineCacheConfig::default(),
        ))
    }

    /// Asynchronously creates a windowed renderer bound to a platform-provided
    /// [`wgpu::SurfaceTarget`] (`sample_count = 1`).
    pub async fn new_with_surface_async(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        logical_size: Size<f32>,
        scale_factor: f32,
    ) -> Result<Self, Error> {
        Self::new_with_surface_msaa_async(target, logical_size, scale_factor, 1).await
    }

    /// Asynchronously creates a windowed renderer bound to a platform-provided
    /// [`wgpu::SurfaceTarget`] with configurable MSAA `sample_count` (`1` or `4`).
    pub async fn new_with_surface_msaa_async(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        logical_size: Size<f32>,
        scale_factor: f32,
        sample_count: u32,
    ) -> Result<Self, Error> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface = instance
            .create_surface(target)
            .map_err(|err| Error::RenderError(format!("failed to create wgpu surface: {err}")))?;
        Self::finish_surface_init(
            instance,
            surface,
            logical_size,
            scale_factor,
            sample_count,
            PipelineCacheConfig::default(),
        )
        .await
    }

    async fn finish_surface_init(
        instance: wgpu::Instance,
        surface: wgpu::Surface<'static>,
        logical_size: Size<f32>,
        scale_factor: f32,
        requested_sample_count: u32,
        cache_config: PipelineCacheConfig,
    ) -> Result<Self, Error> {
        let adapter = request_adapter(&instance, Some(&surface)).await?;
        let adapter_info = adapter.get_info();
        let caps = surface.get_capabilities(&adapter);
        let target_format = select_surface_format(&caps.formats)
            .ok_or_else(|| Error::RenderError("surface supports no texture formats".into()))?;
        let format_flags = adapter.get_texture_format_features(target_format).flags;
        let sample_count = negotiate_sample_count(requested_sample_count, format_flags)?;
        let (device, queue, hw_cache_supported) = request_device(&adapter).await?;

        let supports_copy_src = caps.usages.contains(wgpu::TextureUsages::COPY_SRC);
        let usage = if supports_copy_src {
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC
        } else {
            wgpu::TextureUsages::RENDER_ATTACHMENT
        };

        let mut lifecycle = SurfaceLifecycle::new(logical_size, scale_factor);
        let (phys_w, phys_h) = lifecycle.physical_size().unwrap_or((1, 1));
        let config = wgpu::SurfaceConfiguration {
            usage,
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
            // Keep 2 in-flight frames across platforms (including macOS): `RenderThreadHost`'s
            // 1-slot `ConflatingMailbox` already bounds input-to-render latency, while latency=2
            // avoids CPU-GPU serialization on `CAMetalLayer.nextDrawable` during heavy 120 Hz frames.
            desired_maximum_frame_latency: 2,
        };
        if lifecycle.state() == SurfaceState::Ready {
            surface.configure(&device, &config);
            lifecycle.finish_reconfigure();
        }

        Ok(Self::build_renderer(
            device,
            queue,
            &adapter_info,
            hw_cache_supported,
            &cache_config,
            target_format,
            sample_count,
            Some(ActiveSurface {
                surface,
                config,
                supports_copy_src,
            }),
            lifecycle,
            None,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn build_renderer(
        device: wgpu::Device,
        queue: wgpu::Queue,
        adapter_info: &wgpu::AdapterInfo,
        hw_cache_supported: bool,
        cache_config: &PipelineCacheConfig,
        target_format: wgpu::TextureFormat,
        sample_count: u32,
        surface: Option<ActiveSurface>,
        lifecycle: SurfaceLifecycle,
        software_driver_permit: Option<SoftwareDriverPermit>,
    ) -> Self {
        let wgsl_hash = cache_config
            .wgsl_override_hash
            .unwrap_or_else(|| combined_wgsl_hash(&[MAIN_WGSL_SOURCE, YUV_WGSL_SOURCE]));
        let cache_key = PipelineCacheKey::from_adapter_info(
            adapter_info,
            target_format,
            sample_count,
            wgsl_hash,
            cache_config.driver_override.as_deref(),
        );
        let mut cache_session =
            PipelineCacheSession::open(&device, hw_cache_supported, cache_key, cache_config);
        let wgpu_cache = cache_session.wgpu_cache();

        let clip_pool = ClipUniformPool::new(&device);
        let clip_bgl = clip_pool.bind_group_layout();
        let vector_grad_pool = VectorGradientPool::new(&device);
        let grad_bgl = vector_grad_pool.bind_group_layout();
        let shader = create_shader_module(&device);
        let blended_pipelines = BlendedPipelines::new(
            &device,
            &shader,
            clip_bgl,
            grad_bgl,
            target_format,
            sample_count,
            wgpu_cache,
        );
        let text_state = TextPipelineState::new(
            &device,
            &shader,
            clip_bgl,
            target_format,
            sample_count,
            wgpu_cache,
        );
        let image_state = ImagePipelineState::new(
            &device,
            &shader,
            clip_bgl,
            target_format,
            sample_count,
            wgpu_cache,
        );
        let yuv_state =
            YuvPipelineState::new(&device, clip_bgl, target_format, sample_count, wgpu_cache);
        let layer_state = LayerPipelineState::new(
            &device,
            &shader,
            clip_bgl,
            target_format,
            sample_count,
            wgpu_cache,
        );
        let pipeline_cache_metrics = cache_session.persist_snapshot();

        Self {
            device,
            queue,
            target_format,
            sample_count,
            clip_pool,
            vector_grad_pool,
            buffer_pool: InstanceBufferPool::new(),
            pending_draws: PendingDraws::new(),
            shader,
            blended_pipelines,
            text_state,
            image_state,
            yuv_state,
            layer_state,
            #[cfg(feature = "vector")]
            vector_rasterizer: VectorRasterizer::new(),
            vector_stats: VectorRenderStats::default(),
            frame_external_guards: Vec::new(),
            pipeline_cache_session: cache_session,
            pipeline_cache_metrics,
            surface,
            lifecycle,
            last_scene: None,
            _software_driver_permit: software_driver_permit,
        }
    }

    pub fn surface_lifecycle(&self) -> &SurfaceLifecycle {
        &self.lifecycle
    }

    pub fn sample_count(&self) -> u32 {
        self.sample_count
    }

    /// Returns total GPU buffer allocations performed by the persistent instance buffer pool.
    pub fn instance_buffer_alloc_count(&self) -> u64 {
        self.buffer_pool.total_alloc_count()
    }

    /// Returns the number of currently resident offscreen layer slots.
    pub fn active_layer_slot_count(&self) -> usize {
        self.layer_state.active_layer_slot_count()
    }

    /// Returns `(hits, misses)` for the bounded text shaping LRU cache.
    pub fn text_shaping_cache_stats(&self) -> (u64, u64) {
        self.text_state.shaping_cache_stats()
    }

    /// Registers additional in-memory TTF/OTF font bytes with the text rasterizer.
    pub fn register_font_bytes(&mut self, bytes: Vec<u8>) {
        self.text_state.load_font_bytes(bytes);
    }

    /// Replaces the text rasterizer's font database with only the supplied font bytes (zero host fonts).
    pub fn use_isolated_font_bytes(&mut self, bytes: Vec<u8>) {
        self.text_state.use_isolated_font_bytes(bytes);
    }

    pub fn texture_format(&self) -> wgpu::TextureFormat {
        self.target_format
    }

    /// Returns the number of lazily compiled extended blend pipelines (`Multiply` / `Screen`).
    pub fn extended_blend_pipeline_count(&self) -> usize {
        self.blended_pipelines.compiled_extended_count()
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
                | "radial_gradient"
                | "inset_shadow"
                | "backdrop_blur"
                | "opacity_group"
                | "msaa"
                | "blend_mode"
                | "pipeline_cache"
                | "pipeline_warmup"
                | "external_texture"
                | "yuv_nv12"
                | "yuv_p010"
                | "render_thread"
        ) || (cfg!(feature = "vector")
            && matches!(feature, "path" | "vector_graphic" | "vector_gradient"))
    }
}
