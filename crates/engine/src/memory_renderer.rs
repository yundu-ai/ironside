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

/// Software renderer that rasterizes a `RenderScene` into a row-major RGBA8 pixel buffer.
pub struct MemoryRenderer {
    width: usize,
    height: usize,
    buffer: Vec<u8>,
}

impl MemoryRenderer {
    pub fn new(width: usize, height: usize) -> Self {
        let buffer = vec![0u8; width * height * 4];
        Self {
            width,
            height,
            buffer,
        }
    }

    /// Returns the row-major RGBA8 framebuffer slice (`width * height * 4` bytes).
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
        self.buffer.fill(0);

        let fb_bounds = self.framebuffer_bounds();
        let mut clip_stack = vec![fb_bounds];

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
                DrawCall::BoxShadow { rect, shadow, .. } => {
                    let spread = shadow.spread_radius.max(0.0);
                    self.fill_rect_clipped(
                        rect.x + shadow.offset_x - spread,
                        rect.y + shadow.offset_y - spread,
                        rect.width + spread * 2.0,
                        rect.height + spread * 2.0,
                        [
                            shadow.color.r,
                            shadow.color.g,
                            shadow.color.b,
                            shadow.color.a,
                        ],
                        active_clip,
                    );
                }
                DrawCall::GradientRect { rect, gradient, .. } => {
                    self.fill_rect_clipped(
                        rect.x,
                        rect.y,
                        rect.width,
                        rect.height,
                        [
                            gradient.start.r,
                            gradient.start.g,
                            gradient.start.b,
                            gradient.start.a,
                        ],
                        active_clip,
                    );
                }
                DrawCall::VectorGraphic { rect, .. } => {
                    self.fill_rect_clipped(
                        rect.x,
                        rect.y,
                        rect.width,
                        rect.height,
                        [96, 128, 160, 255],
                        active_clip,
                    );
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

        scene.add_draw_call(DrawCall::PushClip(Clip {
            rect: Rect::new(5.0, 5.0, 25.0, 25.0),
            corner_radius: 0.0,
        }));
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

        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(0.0, 0.0, 12.0, 12.0),
            color: Color::rgb(0, 255, 0),
            corner_radius: 0.0,
            border: None,
        });
        scene.add_draw_call(DrawCall::PopClip);
        scene.add_draw_call(DrawCall::PopClip);

        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(0.0, 0.0, 4.0, 4.0),
            color: Color::rgb(0, 0, 255),
            corner_radius: 0.0,
            border: None,
        });

        renderer.render(&scene);

        assert_eq!(pixel_at(&renderer, 20, 15), [255, 0, 0, 255]);
        assert_eq!(pixel_at(&renderer, 10, 20), [0, 0, 0, 0]);
        assert_eq!(pixel_at(&renderer, 32, 15), [0, 0, 0, 0]);
        assert_eq!(pixel_at(&renderer, 8, 8), [0, 255, 0, 255]);
        assert_eq!(pixel_at(&renderer, 4, 8), [0, 0, 0, 0]);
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

        assert_eq!(pixel_at(&renderer, 2, 2), [10, 20, 30, 255]);
        assert_eq!(pixel_at(&renderer, 11, 11), [10, 20, 30, 255]);
        assert_eq!(pixel_at(&renderer, 6, 6), [0, 0, 0, 0]);
    }
}
