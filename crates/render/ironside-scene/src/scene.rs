use ironside_geometry::{Point, Rect};
use ironside_style::{Border, Color};

/// 渲染场景（与后端无关的绘制描述）
#[derive(Debug, Clone, Default, PartialEq)]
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
#[derive(Debug, Clone, PartialEq)]
pub enum DrawCall {
    /// 渲染矩形（可选圆角与边框）
    Rectangle {
        rect: Rect<f32>,
        color: Color,
        corner_radius: f32,
        border: Option<Border>,
    },
    /// 渲染文本
    Text {
        position: Point<f32>,
        text: String,
        color: Color,
        font_size: f32,
    },
    /// 渲染图片
    Image { rect: Rect<f32>, image_id: ImageId },
    /// 渲染路径
    Path {
        path: Vec<PathOp>,
        color: Color,
        stroke_width: f32,
    },
    /// 推入裁剪区域
    PushClip(Clip),
    /// 弹出最近一次推入的裁剪区域
    PopClip,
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
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clip {
    pub rect: Rect<f32>,
    pub corner_radius: f32,
}

/// 变换操作
#[derive(Debug, Clone, PartialEq)]
pub enum TransformOp {
    /// 平移
    Translate { x: f32, y: f32 },
    /// 缩放
    Scale { scale_x: f32, scale_y: f32 },
    /// 旋转
    Rotate { angle: f32, center: Point<f32> },
}

/// 路径操作
#[derive(Debug, Clone, PartialEq)]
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
