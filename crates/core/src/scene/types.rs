use serde::{Deserialize, Serialize};

use crate::geometry::{Point, Transform};
use crate::rich_text::TextSpan;
use crate::style::{Color, CornerRadii, TextModifiers};

use super::draw_call::{Clip, DrawCall, PathOp, TransformOp};
use super::meta::{DrawMeta, NO_DRAW_META, SceneCursor, SceneTextStyle};

const DEFAULT_IMAGE_UV: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RenderScene {
    pub draw_calls: Vec<DrawCall>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<Clip>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transforms: Vec<TransformOp>,
    /// Dense O(1) per-draw-call index into `draw_meta` (`u32::MAX` means default metadata).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub draw_meta_index: Vec<u32>,
    /// Compact pool of non-default per-draw-call metadata slots addressed by `draw_meta_index`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub draw_meta: Vec<DrawMeta>,
    /// Active hardware text-caret placement for terminal and IME hosts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<SceneCursor>,
}

impl RenderScene {
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an empty scene with pre-allocated capacity for `draw_calls` entries to avoid
    /// repeated vector reallocations during `SceneBuilder` traversal.
    pub fn with_capacity(draw_calls: usize) -> Self {
        Self {
            draw_calls: Vec::with_capacity(draw_calls),
            clips: Vec::new(),
            transforms: Vec::new(),
            draw_meta_index: Vec::with_capacity(draw_calls),
            draw_meta: Vec::new(),
            cursor: None,
        }
    }

    pub fn add_draw_call(&mut self, call: DrawCall) -> usize {
        let idx = self.draw_calls.len();
        if self.draw_meta_index.len() < idx {
            self.draw_meta_index.resize(idx, NO_DRAW_META);
        }
        self.draw_calls.push(call);
        if self.draw_meta_index.len() == idx {
            self.draw_meta_index.push(NO_DRAW_META);
        } else {
            self.draw_meta_index[idx] = NO_DRAW_META;
        }
        idx
    }

    /// Pops the trailing draw call and releases any associated [`DrawMeta`] slot.
    pub fn pop_draw_call(&mut self) -> Option<DrawCall> {
        let call = self.draw_calls.pop()?;
        let idx = self.draw_calls.len();
        if idx < self.draw_meta_index.len() {
            self.free_meta_slot(idx);
            self.draw_meta_index.truncate(idx);
        }
        Some(call)
    }

    /// Returns the attached [`DrawMeta`] for `index` in O(1), or `None` when default.
    #[inline]
    pub fn draw_meta_for(&self, index: usize) -> Option<&DrawMeta> {
        let &meta_idx = self.draw_meta_index.get(index)?;
        if meta_idx == NO_DRAW_META {
            None
        } else {
            self.draw_meta.get(meta_idx as usize)
        }
    }

    /// Returns mutable access to the existing [`DrawMeta`] slot for `index`, if allocated.
    #[inline]
    pub fn draw_meta_mut(&mut self, index: usize) -> Option<&mut DrawMeta> {
        let &meta_idx = self.draw_meta_index.get(index)?;
        if meta_idx == NO_DRAW_META {
            None
        } else {
            self.draw_meta.get_mut(meta_idx as usize)
        }
    }

    /// Iterates all `(draw_call_index, Transform)` pairs with non-identity draw transforms.
    pub fn iter_draw_transforms(&self) -> impl Iterator<Item = (usize, Transform)> + '_ {
        self.draw_meta_index
            .iter()
            .enumerate()
            .filter_map(|(idx, &meta_idx)| {
                if meta_idx == NO_DRAW_META {
                    return None;
                }
                self.draw_meta
                    .get(meta_idx as usize)
                    .and_then(|m| m.draw_transform)
                    .map(|t| (idx, t))
            })
    }

    /// Iterates mutable references to all allocated [`SceneTextStyle`] entries.
    pub fn iter_text_styles_mut(&mut self) -> impl Iterator<Item = &mut SceneTextStyle> + '_ {
        self.draw_meta
            .iter_mut()
            .filter_map(|m| m.text_style.as_mut())
    }

    /// Iterates mutable references to all allocated [`TextModifiers`] entries.
    pub fn iter_text_modifiers_mut(&mut self) -> impl Iterator<Item = &mut TextModifiers> + '_ {
        self.draw_meta
            .iter_mut()
            .filter_map(|m| m.text_modifiers.as_mut())
    }

    /// Appends a [`DrawCall::Text`] together with optional typographic [`TextModifiers`].
    pub fn add_styled_text(
        &mut self,
        position: Point<f32>,
        text: impl Into<String>,
        color: Color,
        font_size: f32,
        modifiers: TextModifiers,
    ) -> usize {
        let index = self.add_draw_call(DrawCall::Text {
            position,
            text: text.into(),
            color,
            font_size,
        });
        if !modifiers.is_empty() {
            self.set_text_modifiers(index, modifiers);
        }
        index
    }

    /// Appends a [`DrawCall::Text`] with both [`TextModifiers`] and [`SceneTextStyle`].
    pub fn add_rich_styled_text(
        &mut self,
        position: Point<f32>,
        text: impl Into<String>,
        color: Color,
        font_size: f32,
        modifiers: TextModifiers,
        text_style: SceneTextStyle,
    ) -> usize {
        let index = self.add_styled_text(position, text, color, font_size, modifiers);
        if !text_style.is_default() {
            self.set_text_style(index, text_style);
        }
        index
    }

    /// Appends a native multi-style [`DrawCall::RichText`] paragraph.
    pub fn add_rich_text(
        &mut self,
        position: Point<f32>,
        spans: Vec<TextSpan>,
        default_color: Color,
        font_size: f32,
    ) -> usize {
        self.add_draw_call(DrawCall::RichText {
            position,
            spans,
            default_color,
            font_size,
        })
    }

    /// Appends a native [`DrawCall::RichText`] with base [`TextModifiers`] and [`SceneTextStyle`].
    pub fn add_styled_rich_text(
        &mut self,
        position: Point<f32>,
        spans: Vec<TextSpan>,
        default_color: Color,
        font_size: f32,
        modifiers: TextModifiers,
        text_style: SceneTextStyle,
    ) -> usize {
        let index = self.add_rich_text(position, spans, default_color, font_size);
        if !modifiers.is_empty() {
            self.set_text_modifiers(index, modifiers);
        }
        if !text_style.is_default() {
            self.set_text_style(index, text_style);
        }
        index
    }

    pub fn set_text_modifiers(&mut self, index: usize, modifiers: TextModifiers) {
        if !modifiers.is_empty() {
            self.ensure_meta_mut(index).text_modifiers = Some(modifiers);
        } else if let Some(meta) = self.draw_meta_mut(index) {
            meta.text_modifiers = None;
            self.compact_meta_if_default(index);
        }
    }

    pub fn set_text_style(&mut self, index: usize, style: SceneTextStyle) {
        if !style.is_default() {
            self.ensure_meta_mut(index).text_style = Some(style);
        } else if let Some(meta) = self.draw_meta_mut(index) {
            meta.text_style = None;
            self.compact_meta_if_default(index);
        }
    }

    pub fn set_corner_radii(&mut self, index: usize, radii: CornerRadii) {
        self.ensure_meta_mut(index).corner_radii = Some(radii);
    }

    pub fn corner_radii_for(&self, index: usize) -> Option<CornerRadii> {
        self.draw_meta_for(index).and_then(|m| m.corner_radii)
    }

    pub fn set_opacity(&mut self, index: usize, opacity: f32) {
        let clamped = if opacity.is_finite() {
            opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        if (clamped - 1.0).abs() > f32::EPSILON {
            self.ensure_meta_mut(index).opacity = Some(clamped);
        } else if let Some(meta) = self.draw_meta_mut(index) {
            meta.opacity = None;
            self.compact_meta_if_default(index);
        }
    }

    pub fn opacity_for(&self, index: usize) -> f32 {
        self.draw_meta_for(index)
            .and_then(|m| m.opacity)
            .unwrap_or(1.0)
    }

    pub fn set_draw_transform(&mut self, index: usize, transform: Transform) {
        if transform != Transform::identity() {
            self.ensure_meta_mut(index).draw_transform = Some(transform);
        } else if let Some(meta) = self.draw_meta_mut(index) {
            meta.draw_transform = None;
            self.compact_meta_if_default(index);
        }
    }

    pub fn draw_transform_for(&self, index: usize) -> Option<Transform> {
        self.draw_meta_for(index).and_then(|m| m.draw_transform)
    }

    pub fn set_image_uv(&mut self, index: usize, uv: [f32; 4]) {
        if uv != DEFAULT_IMAGE_UV {
            self.ensure_meta_mut(index).image_uv = Some(uv);
        } else if let Some(meta) = self.draw_meta_mut(index) {
            meta.image_uv = None;
            self.compact_meta_if_default(index);
        }
    }

    pub fn image_uv_for(&self, index: usize) -> [f32; 4] {
        self.draw_meta_for(index)
            .and_then(|m| m.image_uv)
            .unwrap_or(DEFAULT_IMAGE_UV)
    }

    pub fn set_gradient_stops(&mut self, index: usize, stops: Vec<(f32, Color)>) {
        if !stops.is_empty() {
            self.ensure_meta_mut(index).gradient_stops = Some(stops);
        } else if let Some(meta) = self.draw_meta_mut(index) {
            meta.gradient_stops = None;
            self.compact_meta_if_default(index);
        }
    }

    pub fn gradient_stops_for(&self, index: usize) -> Option<&[(f32, Color)]> {
        self.draw_meta_for(index)
            .and_then(|m| m.gradient_stops.as_deref())
    }

    pub fn set_path_fill(&mut self, index: usize, color: Color) {
        if color.a > 0 {
            self.ensure_meta_mut(index).path_fill = Some(color);
        } else if let Some(meta) = self.draw_meta_mut(index) {
            meta.path_fill = None;
            self.compact_meta_if_default(index);
        }
    }

    pub fn path_fill_for(&self, index: usize) -> Option<Color> {
        self.draw_meta_for(index).and_then(|m| m.path_fill)
    }

    /// Records whether the draw call at `index` is horizontally auto-flipped for RTL.
    pub fn set_auto_flip_rtl(&mut self, index: usize, flip: bool) {
        if flip {
            self.ensure_meta_mut(index).auto_flip_rtl = true;
        } else if let Some(meta) = self.draw_meta_mut(index) {
            meta.auto_flip_rtl = false;
            self.compact_meta_if_default(index);
        }
    }

    /// Returns `true` when the draw call at `index` is marked as auto-flipped for RTL.
    pub fn auto_flip_rtl_for(&self, index: usize) -> bool {
        self.draw_meta_for(index).is_some_and(|m| m.auto_flip_rtl)
    }

    /// Appends a [`DrawCall::Path`] with an optional fill color and stroke parameters.
    pub fn push_filled_path(
        &mut self,
        path: Vec<PathOp>,
        fill_color: Option<Color>,
        stroke_color: Color,
        stroke_width: f32,
    ) -> usize {
        let index = self.add_draw_call(DrawCall::Path {
            path,
            color: stroke_color,
            stroke_width,
        });
        if let Some(fill) = fill_color {
            self.set_path_fill(index, fill);
        }
        index
    }

    pub fn text_style_for(&self, index: usize) -> Option<&SceneTextStyle> {
        self.draw_meta_for(index)
            .and_then(|m| m.text_style.as_ref())
    }

    /// Looks up [`TextModifiers`] attached to the draw call at `index`, returning
    /// [`TextModifiers::NONE`] when absent.
    pub fn text_modifiers_for(&self, index: usize) -> TextModifiers {
        self.draw_meta_for(index)
            .and_then(|m| m.text_modifiers)
            .unwrap_or(TextModifiers::NONE)
    }

    pub fn set_cursor(&mut self, cursor: SceneCursor) {
        self.cursor = Some(cursor);
    }

    fn ensure_meta_mut(&mut self, index: usize) -> &mut DrawMeta {
        if self.draw_meta_index.len() <= index {
            self.draw_meta_index.resize(index + 1, NO_DRAW_META);
        }
        let meta_idx = self.draw_meta_index[index];
        if meta_idx == NO_DRAW_META || (meta_idx as usize) >= self.draw_meta.len() {
            let new_idx = u32::try_from(self.draw_meta.len())
                .expect("RenderScene draw_meta count exceeded u32::MAX - 1");
            debug_assert_ne!(new_idx, NO_DRAW_META);
            self.draw_meta.push(DrawMeta::default());
            self.draw_meta_index[index] = new_idx;
            &mut self.draw_meta[new_idx as usize]
        } else {
            &mut self.draw_meta[meta_idx as usize]
        }
    }

    fn compact_meta_if_default(&mut self, index: usize) {
        if self.draw_meta_for(index).is_some_and(DrawMeta::is_default) {
            self.free_meta_slot(index);
        }
    }

    fn free_meta_slot(&mut self, index: usize) {
        let Some(&meta_idx) = self.draw_meta_index.get(index) else {
            return;
        };
        if meta_idx == NO_DRAW_META {
            return;
        }
        self.draw_meta_index[index] = NO_DRAW_META;
        let slot = meta_idx as usize;
        if slot >= self.draw_meta.len() {
            return;
        }
        let last_slot = self.draw_meta.len() - 1;
        if slot == last_slot {
            self.draw_meta.pop();
        } else {
            self.draw_meta.swap_remove(slot);
            let old_last = last_slot as u32;
            for entry in &mut self.draw_meta_index {
                if *entry == old_last {
                    *entry = meta_idx;
                    break;
                }
            }
        }
    }
}
