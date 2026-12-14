//! Ironside 内存渲染器（用于 POC）
//!
//! 简单的内存渲染后端，用于验证核心数据流。

use ironside_core::render::Renderer;
use ironside_core::scene::{DrawCall, RenderScene};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PixelRect {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

impl PixelRect {
    const EMPTY: Self = Self {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };

    fn is_empty(self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    fn intersect(self, other: Self) -> Self {
        let left = self.left.max(other.left);
        let top = self.top.max(other.top);
        let right = self.right.min(other.right);
        let bottom = self.bottom.min(other.bottom);
        if left >= right || top >= bottom {
            Self::EMPTY
        } else {
            Self {
                left,
                top,
                right,
                bottom,
            }
        }
    }
}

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
        Self {
            width,
            height,
            buffer,
        }
    }

    /// 获取渲染缓冲区
    pub fn buffer(&self) -> &[u8] {
        &self.buffer
    }

    fn framebuffer_bounds(&self) -> PixelRect {
        PixelRect {
            left: 0,
            top: 0,
            right: self.width,
            bottom: self.height,
        }
    }

    fn to_pixel_rect(&self, x: f32, y: f32, width: f32, height: f32) -> PixelRect {
        if !x.is_finite()
            || !y.is_finite()
            || !width.is_finite()
            || !height.is_finite()
            || width <= 0.0
            || height <= 0.0
        {
            return PixelRect::EMPTY;
        }
        let max_w = self.width as f32;
        let max_h = self.height as f32;
        let left = x.clamp(0.0, max_w) as usize;
        let top = y.clamp(0.0, max_h) as usize;
        let right = (x + width).clamp(0.0, max_w) as usize;
        let bottom = (y + height).clamp(0.0, max_h) as usize;
        if left >= right || top >= bottom {
            PixelRect::EMPTY
        } else {
            PixelRect {
                left,
                top,
                right,
                bottom,
            }
        }
    }

    /// 在给定裁剪区域内填充矩形到缓冲区
    fn fill_rect_clipped(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        color: [u8; 4],
        clip: PixelRect,
    ) {
        if color[3] == 0 {
            return;
        }
        let target = self.to_pixel_rect(x, y, width, height).intersect(clip);
        if target.is_empty() {
            return;
        }

        for py in target.top..target.bottom {
            for px in target.left..target.right {
                let idx = (py * self.width + px) * 4;
                self.buffer[idx] = color[0];
                self.buffer[idx + 1] = color[1];
                self.buffer[idx + 2] = color[2];
                self.buffer[idx + 3] = color[3];
            }
        }
    }
}

impl Renderer for MemoryRenderer {
    fn render(&mut self, scene: &RenderScene) {
        // 清空缓冲区
        self.buffer.fill(0);

        let fb_bounds = self.framebuffer_bounds();
        let mut clip_stack = vec![fb_bounds];

        // 渲染所有绘制调用
        for call in &scene.draw_calls {
            let active_clip = *clip_stack.last().unwrap_or(&fb_bounds);
            match call {
                DrawCall::Rectangle {
                    rect,
                    color,
                    border,
                    ..
                } => {
                    if !rect.x.is_finite()
                        || !rect.y.is_finite()
                        || !rect.width.is_finite()
                        || !rect.height.is_finite()
                        || rect.width <= 0.0
                        || rect.height <= 0.0
                    {
                        continue;
                    }
                    self.fill_rect_clipped(
                        rect.x,
                        rect.y,
                        rect.width,
                        rect.height,
                        [color.r, color.g, color.b, color.a],
                        active_clip,
                    );
                    if let Some(border) = border {
                        if border.width.is_finite() && border.width > 0.0 && border.color.a > 0 {
                            let bw = border.width;
                            let bc = [
                                border.color.r,
                                border.color.g,
                                border.color.b,
                                border.color.a,
                            ];
                            let h_edge = bw.min(rect.height);
                            let v_edge = bw.min(rect.width);
                            self.fill_rect_clipped(
                                rect.x,
                                rect.y,
                                rect.width,
                                h_edge,
                                bc,
                                active_clip,
                            );
                            self.fill_rect_clipped(
                                rect.x,
                                (rect.y + rect.height - h_edge).max(rect.y),
                                rect.width,
                                h_edge,
                                bc,
                                active_clip,
                            );
                            self.fill_rect_clipped(
                                rect.x,
                                rect.y,
                                v_edge,
                                rect.height,
                                bc,
                                active_clip,
                            );
                            self.fill_rect_clipped(
                                (rect.x + rect.width - v_edge).max(rect.x),
                                rect.y,
                                v_edge,
                                rect.height,
                                bc,
                                active_clip,
                            );
                        }
                    }
                }
                DrawCall::Text {
                    position,
                    text: _,
                    color,
                    ..
                } => {
                    // 简单的文本渲染占位
                    self.fill_rect_clipped(
                        position.x,
                        position.y,
                        10.0,
                        15.0,
                        [color.r, color.g, color.b, color.a],
                        active_clip,
                    );
                }
                DrawCall::Image { rect, .. } => {
                    // 图片渲染占位
                    self.fill_rect_clipped(
                        rect.x,
                        rect.y,
                        rect.width,
                        rect.height,
                        [128, 128, 128, 255],
                        active_clip,
                    );
                }
                DrawCall::Path { path, color, .. } => {
                    // 简单路径渲染占位
                    if let Some(ironside_core::scene::PathOp::MoveTo(pos)) = path.first() {
                        self.fill_rect_clipped(
                            pos.x,
                            pos.y,
                            10.0,
                            10.0,
                            [color.r, color.g, color.b, color.a],
                            active_clip,
                        );
                    }
                }
                DrawCall::PushClip(clip) => {
                    let clip_rect = self.to_pixel_rect(
                        clip.rect.x,
                        clip.rect.y,
                        clip.rect.width,
                        clip.rect.height,
                    );
                    clip_stack.push(active_clip.intersect(clip_rect));
                }
                DrawCall::PopClip => {
                    if clip_stack.len() > 1 {
                        clip_stack.pop();
                    }
                }
            }
        }
    }

    fn name(&self) -> &'static str {
        "MemoryRenderer"
    }

    fn supports(&self, feature: &str) -> bool {
        matches!(feature, "render" | "rectangle" | "text" | "path" | "clip")
    }
}

#[cfg(test)]
mod tests {
    use ironside_core::geometry::Rect;
    use ironside_core::scene::{Clip, Color};
    use ironside_core::style::{Border, BorderStyle};

    use super::*;

    fn pixel_at(renderer: &MemoryRenderer, x: usize, y: usize) -> [u8; 4] {
        let idx = (y * renderer.width + x) * 4;
        let buf = renderer.buffer();
        [buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]]
    }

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

    #[test]
    fn test_clip_stack_intersects_and_restores_framebuffer_bounds() {
        let mut renderer = MemoryRenderer::new(40, 40);
        let mut scene = RenderScene::new();

        // Outer clip: [5, 30) x [5, 30)
        scene.add_draw_call(DrawCall::PushClip(Clip {
            rect: Rect::new(5.0, 5.0, 25.0, 25.0),
            corner_radius: 0.0,
        }));
        // Inner clip: [15, 35) x [10, 30) -> intersection is [15, 30) x [10, 30)
        scene.add_draw_call(DrawCall::PushClip(Clip {
            rect: Rect::new(15.0, 10.0, 20.0, 20.0),
            corner_radius: 0.0,
        }));
        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(0.0, 0.0, 40.0, 40.0),
            color: Color::rgb(255, 0, 0),
            corner_radius: 0.0,
            border: None,
        });
        scene.add_draw_call(DrawCall::PopClip);

        // Restored to outer clip [5, 30) x [5, 30)
        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(0.0, 0.0, 12.0, 12.0),
            color: Color::rgb(0, 255, 0),
            corner_radius: 0.0,
            border: None,
        });
        scene.add_draw_call(DrawCall::PopClip);
        // Extra unmatched PopClip must safely keep framebuffer bounds intact
        scene.add_draw_call(DrawCall::PopClip);

        // Restored to full framebuffer
        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(0.0, 0.0, 4.0, 4.0),
            color: Color::rgb(0, 0, 255),
            corner_radius: 0.0,
            border: None,
        });

        renderer.render(&scene);

        // Inside nested intersection -> red
        assert_eq!(pixel_at(&renderer, 20, 15), [255, 0, 0, 255]);
        // Inside outer clip but outside inner intersection (and outside green rect) -> untouched
        assert_eq!(pixel_at(&renderer, 10, 20), [0, 0, 0, 0]);
        // Outside outer clip -> untouched
        assert_eq!(pixel_at(&renderer, 32, 15), [0, 0, 0, 0]);
        // Drawn after popping inner clip -> clipped to outer [5, 12) x [5, 12)
        assert_eq!(pixel_at(&renderer, 8, 8), [0, 255, 0, 255]);
        assert_eq!(pixel_at(&renderer, 4, 8), [0, 0, 0, 0]);
        // Drawn after popping outer clip -> full framebuffer restored
        assert_eq!(pixel_at(&renderer, 1, 1), [0, 0, 255, 255]);
    }

    #[test]
    fn test_rectangle_with_transparent_fill_and_border() {
        let mut renderer = MemoryRenderer::new(20, 20);
        let mut scene = RenderScene::new();

        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(2.0, 2.0, 10.0, 10.0),
            color: Color::transparent(),
            corner_radius: 0.0,
            border: Some(Border {
                width: 2.0,
                color: Color::rgb(10, 20, 30),
                style: BorderStyle::Solid,
            }),
        });

        renderer.render(&scene);

        // Border edges painted
        assert_eq!(pixel_at(&renderer, 2, 2), [10, 20, 30, 255]);
        assert_eq!(pixel_at(&renderer, 11, 11), [10, 20, 30, 255]);
        // Interior stays transparent
        assert_eq!(pixel_at(&renderer, 6, 6), [0, 0, 0, 0]);
    }
}
