//! Ironside GPU 渲染器
//!
//! 基于 `wgpu 24` 的自绘渲染后端，与窗口系统解耦（窗口与 Surface 由 Platform Host 提供）。

mod frame;
mod renderer;
mod surface;
mod text;

pub use frame::HeadlessFrame;
pub use renderer::GpuRenderer;
pub use surface::{SurfaceLifecycle, SurfaceState};
pub use text::CosmicTextMeasurer;
pub use wgpu::SurfaceTarget;

#[cfg(test)]
mod tests {
    use ironside_core::render::Renderer;

    use super::*;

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
        assert!(!renderer.supports("image"));
        assert!(!renderer.supports("path"));
    }
}
