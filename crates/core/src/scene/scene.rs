use std::sync::Arc;

use crate::geometry::{Point, Rect};
use crate::semantic::VectorGraphicData;
use crate::style::{Border, BoxShadow, Color, LinearGradient};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RenderScene {
    pub draw_calls: Vec<DrawCall>,
    pub clips: Vec<Clip>,
    pub transforms: Vec<TransformOp>,
}

impl RenderScene {
    pub fn new() -> Self {
        Self {
            draw_calls: Vec::new(),
            clips: Vec::new(),
            transforms: Vec::new(),
        }
    }

    pub fn add_draw_call(&mut self, call: DrawCall) {
        self.draw_calls.push(call);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum DrawCall {
    Rectangle {
        rect: Rect<f32>,
        color: Color,
        corner_radius: f32,
        border: Option<Border>,
    },
    BoxShadow {
        rect: Rect<f32>,
        shadow: BoxShadow,
        corner_radius: f32,
    },
    GradientRect {
        rect: Rect<f32>,
        gradient: LinearGradient,
        corner_radius: f32,
    },
    Text {
        position: Point<f32>,
        text: String,
        color: Color,
        font_size: f32,
    },
    Image {
        rect: Rect<f32>,
        image_id: ImageId,
    },
    Path {
        path: Vec<PathOp>,
        color: Color,
        stroke_width: f32,
    },
    VectorGraphic {
        rect: Rect<f32>,
        data: Arc<VectorGraphicData>,
        current_color: Color,
    },
    PushClip(Clip),
    PopClip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImageId(pub u64);

impl ImageId {
    pub fn new(id: u64) -> Self {
        Self(id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clip {
    pub rect: Rect<f32>,
    pub corner_radius: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TransformOp {
    Translate { x: f32, y: f32 },
    Scale { scale_x: f32, scale_y: f32 },
    Rotate { angle: f32, center: Point<f32> },
}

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
