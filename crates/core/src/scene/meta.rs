//! Compact per-draw-call metadata types for [`super::RenderScene`].

use serde::{Deserialize, Serialize};

use crate::geometry::{Point, Transform};
use crate::style::{CaretShape, Color, CornerRadii, FontWeight, TextModifiers};
use crate::text::TextAlign;

/// Sentinel index in [`super::RenderScene::draw_meta_index`] indicating default metadata.
pub const NO_DRAW_META: u32 = u32::MAX;

/// Hardware text-caret placement emitted into a [`super::RenderScene`] for focused inputs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SceneCursor {
    pub position: Point<f32>,
    pub shape: CaretShape,
}

/// Optional rich font & spacing metadata attached to a [`super::DrawCall::Text`] or
/// [`super::DrawCall::RichText`] entry.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SceneTextStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<FontWeight>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_height: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub letter_spacing: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_align: Option<TextAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub box_width: Option<f32>,
    #[serde(skip_serializing_if = "is_false")]
    pub no_wrap: bool,
}

impl SceneTextStyle {
    pub fn is_default(&self) -> bool {
        self.font_family.is_none()
            && self.font_weight.is_none()
            && self.line_height.is_none()
            && self.letter_spacing.is_none()
            && self.text_align.is_none()
            && self.box_width.is_none()
            && !self.no_wrap
    }
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// Compact per-draw-call optional metadata entry stored in [`super::RenderScene::draw_meta`].
///
/// Allocated lazily only when at least one non-default property is attached to a draw call,
/// replacing nine separate sparse `(usize, T)` lookup tables with O(1) indexed access.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DrawMeta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_modifiers: Option<TextModifiers>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_style: Option<SceneTextStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corner_radii: Option<CornerRadii>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draw_transform: Option<Transform>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_uv: Option<[f32; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gradient_stops: Option<Vec<(f32, Color)>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path_fill: Option<Color>,
    #[serde(skip_serializing_if = "is_false")]
    pub auto_flip_rtl: bool,
}

impl DrawMeta {
    /// Returns `true` when every field holds its default / absent value.
    pub fn is_default(&self) -> bool {
        self.text_modifiers.is_none_or(TextModifiers::is_empty)
            && self
                .text_style
                .as_ref()
                .is_none_or(SceneTextStyle::is_default)
            && self.corner_radii.is_none()
            && self.opacity.is_none()
            && self.draw_transform.is_none()
            && self.image_uv.is_none()
            && self.gradient_stops.as_ref().is_none_or(Vec::is_empty)
            && self.path_fill.is_none()
            && !self.auto_flip_rtl
    }
}
