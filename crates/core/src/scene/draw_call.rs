//! Scene draw-call primitives, clip regions, transform ops, and vector path operations.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::geometry::{Point, Rect};
use crate::rich_text::TextSpan;
use crate::semantic::VectorGraphicData;
use crate::style::{Border, BoxShadow, Color, LinearGradient, RadialGradient};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    RadialGradientRect {
        rect: Rect<f32>,
        gradient: RadialGradient,
        corner_radius: f32,
    },
    InsetShadow {
        rect: Rect<f32>,
        shadow: BoxShadow,
        corner_radius: f32,
    },
    PushLayer {
        rect: Rect<f32>,
        opacity: f32,
        backdrop_blur: f32,
        corner_radius: f32,
    },
    PopLayer,
    Text {
        position: Point<f32>,
        text: String,
        color: Color,
        font_size: f32,
    },
    RichText {
        position: Point<f32>,
        spans: Vec<TextSpan>,
        default_color: Color,
        font_size: f32,
    },
    Image {
        rect: Rect<f32>,
        image_id: ImageId,
        alt_text: Option<String>,
    },
    Path {
        path: Vec<PathOp>,
        color: Color,
        stroke_width: f32,
    },
    VectorGraphic {
        rect: Rect<f32>,
        #[serde(with = "arc_vector_graphic_serde")]
        data: Arc<VectorGraphicData>,
        current_color: Color,
    },
    PushClip(Clip),
    PopClip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ImageId(pub u64);

impl ImageId {
    pub fn new(id: u64) -> Self {
        Self(id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub rect: Rect<f32>,
    pub corner_radius: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TransformOp {
    Translate { x: f32, y: f32 },
    Scale { scale_x: f32, scale_y: f32 },
    Rotate { angle: f32, center: Point<f32> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

mod arc_vector_graphic_serde {
    use std::sync::Arc;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::semantic::VectorGraphicData;

    pub fn serialize<S: Serializer>(
        value: &Arc<VectorGraphicData>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        value.as_ref().serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Arc<VectorGraphicData>, D::Error> {
        VectorGraphicData::deserialize(deserializer).map(Arc::new)
    }
}
