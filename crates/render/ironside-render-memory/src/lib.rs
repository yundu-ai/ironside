//! Ironside 内存渲染器（用于 POC）
//!
//! 简单的内存渲染后端，用于验证核心数据流。

use ironside_render::Renderer;
use ironside_scene::{Color, DrawCall, RenderScene, TransformOp};

/// 内存渲染器
///
/// 将 RenderScene 渲染到内存缓冲区。
pub struct MemoryRenderer {
    width: usize,
    height: usize,
    buffer: Vec<u8>,
}

impl MemoryRenderer {
    /// 创建新的内存渲染器
    pub fn new(width: usize, height: usize) -> Self {
        let buffer = vec![0u8; width * height * 4];
        Self { width, height, buffer }
    }

    /// 获取渲染缓冲区
    pub fn buffer(&self) -> &[u8] {
        &self.buffer
    }

    /// 填充矩形到缓冲区
    fn fill_rect(&mut self, x: f32, y: f32, width: f32, height: f32, color: [u8; 4]) {
        let x = x.max(0.0) as usize;
        let y = y.max(0.0) as usize;
        let width = width as usize;
        let height = height as usize;

        for dy in 0..height {
            for dx in 0..width {
                let px = x + dx;
                let py = y + dy;
                if px < self.width && py < self.height {
                    let idx = (py * self.width + px) * 4;
                    self.buffer[idx] = color[0];
                    self.buffer[idx + 1] = color[1];
                    self.buffer[idx + 2] = color[2];
                    self.buffer[idx + 3] = color[3];
                }
            }
        }
    }
}

impl Renderer for MemoryRenderer {
    fn render(&mut self, scene: &RenderScene) {
        // 清空缓冲区
        for byte in &mut self.buffer {
            *byte = 0;
        }

        // 渲染所有绘制调用
        for call in &scene.draw_calls {
            match call {
                DrawCall::Rectangle { rect, color } => {
                    self.fill_rect(
                        rect.x,
                        rect.y,
                        rect.width,
                        rect.height,
                        [color.r, color.g, color.b, color.a],
                    );
                }
                DrawCall::Text { position, text, color, .. } => {
                    // 简单的文本渲染占位
                    let cx = position.x as usize;
                    let cy = position.y as usize;
                    self.fill_rect(
                        cx as f32,
                        cy as f32,
                        10.0,
                        15.0,
                        [color.r, color.g, color.b, color.a],
                    );
                }
                DrawCall::Image { rect, .. } => {
                    // 图片渲染占位
                    self.fill_rect(
                        rect.x,
                        rect.y,
                        rect.width,
                        rect.height,
                        [128, 128, 128, 255],
                    );
                }
                DrawCall::Path { path, color, .. } => {
                    // 简单路径渲染占位
                    if let Some(first) = path.first() {
                        if let ironside_scene::PathOp::MoveTo(pos) = first {
                            self.fill_rect(
                                pos.x,
                                pos.y,
                                10.0,
                                10.0,
                                [color.r, color.g, color.b, color.a],
                            );
                        }
                    }
                }
            }
        }
    }

    fn name(&self) -> &'static str {
        "MemoryRenderer"
    }

    fn supports(&self, feature: &str) -> bool {
        matches!(feature, "render" | "rectangle" | "text" | "path")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_memory_renderer_creation() {
        let renderer = MemoryRenderer::new(100, 100);
        assert_eq!(renderer.buffer().len(), 100 * 100 * 4);
    }

    #[test]
    fn test_renderer_name() {
        let renderer = MemoryRenderer::new(100, 100);
        assert_eq!(renderer.name(), "MemoryRenderer");
    }
}
