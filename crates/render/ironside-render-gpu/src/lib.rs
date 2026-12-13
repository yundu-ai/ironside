//! Ironside GPU Renderer
//!
//! 基于 wgpu 的 GPU 自绘后端。
//!
//! 注意：由于 wgpu 22 和 winit 的生命周期限制，需要特别注意 Window 的生命周期管理。
//! 这是一个已知的问题，需要等待依赖更新或使用不同的架构。

use ironside_render::Renderer;
use ironside_scene::RenderScene;

/// GPU Renderer
pub struct GpuRenderer {
    // 暂时注释掉，等待 wgpu 生命周期问题解决
    // device: wgpu::Device,
    // queue: wgpu::Queue,
    // surface: wgpu::Surface<'static>,
    // config: wgpu::SurfaceConfiguration,
    // pipeline: wgpu::RenderPipeline,
    texture_format: wgpu::TextureFormat,
}

impl GpuRenderer {
    /// 创建新的 GPU Renderer
    pub async fn new(window: &winit::window::Window, texture_format: wgpu::TextureFormat) -> Self {
        // TODO: 实现 GPU 渲染器，需要解决 wgpu 生命周期问题
        let _size = window.inner_size();

        Self { texture_format }
    }

    /// 获取纹理格式
    pub fn texture_format(&self) -> wgpu::TextureFormat {
        self.texture_format
    }

    /// 更新窗口大小
    pub fn resize(&mut self, size: winit::dpi::PhysicalSize<u32>) {
        // TODO: 实现窗口大小调整
        let _ = size;
    }
}

impl Renderer for GpuRenderer {
    fn render(&mut self, _scene: &RenderScene) {
        // TODO: 实现 GPU 渲染
        // 这是一个占位实现
    }

    fn name(&self) -> &'static str {
        "GpuRenderer"
    }

    fn supports(&self, feature: &str) -> bool {
        matches!(
            feature,
            "render" | "rectangle" | "text" | "path" | "gpu" | "transform"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gpu_renderer_structure() {
        // 确保 GpuRenderer 结构体可以被创建
        let _renderer = GpuRenderer {
            texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        };
    }
}
