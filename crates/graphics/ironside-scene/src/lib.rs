//! Ironside RenderScene
//!
//! Renderer-independent RenderScene，描述与后端无关的视觉场景。

use ironside_geometry::{Point, Rect, Size};

/// 渲染场景（与后端无关的绘制描述）
#[derive(Debug, Clone, Default)]
pub struct RenderScene {
    pub draw_calls: Vec<DrawCall>,
    pub clips: Vec<Clip>,
    pub transforms: Vec<TransformOp>,
}

impl RenderScene {
    /// 创建新的 RenderScene
    pub fn new() -> Self {
        Self {
            draw_calls: Vec::new(),
            clips: Vec::new(),
            transforms: Vec::new(),
        }
    }

    /// 添加绘制调用
    pub fn add_draw_call(&mut self, call: DrawCall) {
        self.draw_calls.push(call);
    }
}

/// 绘制调用
#[derive(Debug, Clone)]
pub enum DrawCall {
    /// 渲染矩形
    Rectangle {
        rect: Rect<f32>,
        color: Color,
    },
    /// 渲染文本
    Text {
        position: Point<f32>,
        text: String,
        color: Color,
        font_size: f32,
    },
    /// 渲染图片
    Image {
        rect: Rect<f32>,
        image_id: ImageId,
    },
    /// 渲染路径
    Path {
        path: Vec<PathOp>,
        color: Color,
        stroke_width: f32,
    },
}

/// 颜色（简单的 RGBA）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub fn black() -> Self {
        Self::rgb(0, 0, 0)
    }

    pub fn white() -> Self {
        Self::rgb(255, 255, 255)
    }

    pub fn transparent() -> Self {
        Self::rgba(0, 0, 0, 0)
    }
}

/// 图片 ID
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImageId(pub u64);

impl ImageId {
    pub fn new(id: u64) -> Self {
        Self(id)
    }
}

/// 裁剪区域
#[derive(Debug, Clone)]
pub struct Clip {
    pub rect: Rect<f32>,
    pub rounding: f32,
}

/// 变换操作
#[derive(Debug, Clone)]
pub enum TransformOp {
    /// 平移
    Translate {
        x: f32,
        y: f32,
    },
    /// 缩放
    Scale {
        scale_x: f32,
        scale_y: f32,
    },
    /// 旋转
    Rotate {
        angle: f32,
        center: Point<f32>,
    },
}

/// 路径操作
#[derive(Debug, Clone)]
pub enum PathOp {
    MoveTo(Point<f32>),
    LineTo(Point<f32>),
    QuadraticCurveTo {
        control: Point<f32>,
        end: Point<f32>,
    },
    CubicCurveTo {
        control1: Point<f32>,
        control2: Point<f32>,
        end: Point<f32>,
    },
    ClosePath,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_render_scene() {
        let mut scene = RenderScene::new();
        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(0.0, 0.0, 100.0, 100.0),
            color: Color::black(),
        });
        assert_eq!(scene.draw_calls.len(), 1);
    }

    #[test]
    fn test_color() {
        let c = Color::rgb(128, 128, 128);
        assert_eq!(c.r, 128);
        assert_eq!(c.g, 128);
        assert_eq!(c.b, 128);
        assert_eq!(c.a, 255);
    }
}
