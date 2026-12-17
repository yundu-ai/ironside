//! GPU rendering backend powered by `wgpu`, decoupled from window and surface ownership (provided by the platform host).

mod frame;
mod image;
mod renderer;
mod surface;
mod text;
#[cfg(feature = "vector")]
mod vector;

pub use frame::HeadlessFrame;
#[cfg(feature = "svg")]
pub use ironside_engine::vector as svg;
pub use renderer::GpuRenderer;
pub use surface::{SurfaceLifecycle, SurfaceState};
pub use text::{CosmicTextMeasurer, SharedFontRegistry};
pub use wgpu::SurfaceTarget;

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
