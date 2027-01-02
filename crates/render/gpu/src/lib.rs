//! GPU rendering backend powered by `wgpu`, decoupled from window and surface ownership (provided by the platform host).
//!
//! **Stability Tier:** Tier 3 (evolving backend/platform layer — experimental items marked in rustdoc; see `docs/STABILITY.md`).

mod frame;
mod image;
mod renderer;
pub(crate) mod shader;
mod surface;
mod text;
mod thread;
#[cfg(feature = "vector")]
mod vector;

pub use frame::HeadlessFrame;
pub use image::{
    ExternalTextureFallbackReason, ExternalTextureHandle, ExternalTextureImportMode,
    ExternalTexturePlatform, ExternalTextureReleaseGuard, ExternalTextureZeroCopyTier,
    YuvColorRange, YuvColorSpace, YuvFormat, YuvFrameDescriptor,
};
#[cfg(feature = "svg")]
pub use ironside_engine::vector as svg;
pub use renderer::pipeline::cache::{
    PipelineCacheConfig, PipelineCacheKey, PipelineCacheMetrics, PipelineCacheStatus,
    default_pipeline_cache_dir,
};
pub use renderer::pipeline::{
    BlendMode, GradientSpread, GradientStop, PipelineWarmupReport, VectorGradient,
};
pub use renderer::{GpuRenderer, VectorRenderStats};
pub use surface::{SurfaceLifecycle, SurfaceState};
#[cfg(any(target_os = "android", test))]
pub use text::discover_android_system_font_paths;
#[cfg(any(target_env = "ohos", test))]
pub use text::discover_harmonyos_system_font_paths;
pub use text::{
    AtlasPageRef, CosmicTextLayoutEngine, CosmicTextMeasurer, GlyphChannel, SharedFontRegistry,
    quantize_horizontal_subpixel_quarter,
};
#[cfg(not(target_arch = "wasm32"))]
pub use thread::RenderThreadHost;
pub use thread::{
    ConflatingMailbox, DEFAULT_TEXTURE_UPLOAD_BUDGET_BYTES, RenderFrameSnapshot, RenderThreadStats,
    RenderThreadStatus, RgbaTextureUpload,
};
pub use wgpu::{SurfaceTarget, SurfaceTargetUnsafe};

#[cfg(test)]
mod tests {
    use ironside_core::render::Renderer;
    use ironside_core::semantic::MediaRenderMode;

    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn test_gpu_renderer_headless_creation() {
        let renderer = GpuRenderer::new_headless().expect("headless wgpu adapter available");
        assert_eq!(renderer.name(), "GpuRenderer");
        assert!(renderer.supports("rectangle"));
        assert!(renderer.supports("corner_radius"));
        assert!(renderer.supports("border"));
        assert!(renderer.supports("clip"));
        assert!(renderer.supports("text"));
        assert!(renderer.supports("hidpi"));
        assert!(renderer.supports("headless"));
        assert!(renderer.supports("image"));
        assert_eq!(renderer.supports("path"), cfg!(feature = "vector"));
        assert_eq!(
            renderer.supports("vector_graphic"),
            cfg!(feature = "vector")
        );

        let caps_no_media = renderer.media_capabilities(false);
        assert_eq!(caps_no_media.video, MediaRenderMode::FallbackSummary);
        assert_eq!(
            caps_no_media.vector_graphic,
            if cfg!(feature = "vector") {
                MediaRenderMode::GpuTexture
            } else {
                MediaRenderMode::FallbackSummary
            }
        );

        let caps_with_media = renderer.media_capabilities(true);
        assert_eq!(caps_with_media.video, MediaRenderMode::GpuTexture);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn test_gpu_renderer_headless_async_creation() {
        let renderer = pollster::block_on(GpuRenderer::new_headless_async())
            .expect("async headless wgpu adapter available");
        assert_eq!(renderer.name(), "GpuRenderer");
        assert!(renderer.supports("headless"));
    }
}
