//! Text & rich-text draw call encoding with full 2D affine transform support for [`GpuRenderer`].

use ironside_core::geometry::{Point, Transform};
use ironside_core::rich_text::TextSpan;
use ironside_core::scene::RenderScene;
use ironside_core::style::Color;

use crate::text::{PreparedColoredRect, PreparedText, TextAffine};

use super::GpuRenderer;
use super::batch::{ClipEntry, push_glyph_batches, push_rect_batch};
use super::pass::PendingDraws;
use super::pipeline::{RECT_MODE_AFFINE_SOLID, RECT_MODE_SOLID, RectInstance};

fn is_finite_transform(t: Transform) -> bool {
    t.a.is_finite()
        && t.b.is_finite()
        && t.c.is_finite()
        && t.d.is_finite()
        && t.e.is_finite()
        && t.f.is_finite()
}

fn is_pure_translation(t: Transform) -> bool {
    (t.a - 1.0).abs() <= 1e-6 && t.b.abs() <= 1e-6 && t.c.abs() <= 1e-6 && (t.d - 1.0).abs() <= 1e-6
}

/// Splits `transform` into either a translated shape origin (preserving subpixel snapping for
/// identity/pure-translation draws) or an untransformed shape origin plus GPU 2D affine matrix.
fn split_text_transform(
    position: Point<f32>,
    transform: Option<Transform>,
    scale: f32,
) -> Option<(Point<f32>, Option<TextAffine>)> {
    if !position.x.is_finite() || !position.y.is_finite() {
        return None;
    }
    let Some(t) = transform else {
        return Some((position, None));
    };
    if !is_finite_transform(t) {
        return None;
    }
    if is_pure_translation(t) {
        let shifted = Point::new(position.x + t.e, position.y + t.f);
        if shifted.x.is_finite() && shifted.y.is_finite() {
            Some((shifted, None))
        } else {
            None
        }
    } else {
        Some((position, Some(TextAffine::from_transform(t, scale))))
    }
}

fn push_colored_rects(
    pending: &mut PendingDraws,
    clip: ClipEntry,
    rects: &[PreparedColoredRect],
    gpu_affine: Option<TextAffine>,
    viewport: [f32; 2],
) {
    for item in rects {
        if item.rect.width <= 0.0 || item.rect.height <= 0.0 {
            continue;
        }
        let start = pending.rects.len() as u32;
        let r = item.corner_radius.max(0.0);
        let inst = match gpu_affine {
            Some(aff) => RectInstance {
                rect: [item.rect.x, item.rect.y, item.rect.width, item.rect.height],
                fill_color: item.color,
                border_color: aff.abcd,
                radii: [r, r, r, r],
                params: [0.0, RECT_MODE_AFFINE_SOLID, viewport[0], viewport[1]],
                extra: [aff.tx_ty[0], aff.tx_ty[1], 0.0, 0.0],
            },
            None => RectInstance {
                rect: [item.rect.x, item.rect.y, item.rect.width, item.rect.height],
                fill_color: item.color,
                border_color: [0.0; 4],
                radii: [r, r, r, r],
                params: [0.0, RECT_MODE_SOLID, viewport[0], viewport[1]],
                extra: [0.0; 4],
            },
        };
        pending.rects.push(inst);
        push_rect_batch(
            &mut pending.batches,
            clip.scissor,
            clip.clip_slot,
            super::pipeline::BlendMode::Alpha,
            start,
        );
    }
}

fn emit_prepared_text(
    pending: &mut PendingDraws,
    clip: ClipEntry,
    prepared: PreparedText,
    gpu_affine: Option<TextAffine>,
    viewport: [f32; 2],
) {
    push_colored_rects(pending, clip, &prepared.backgrounds, gpu_affine, viewport);
    push_glyph_batches(
        &mut pending.batches,
        &mut pending.glyphs,
        clip.scissor,
        clip.clip_slot,
        prepared.glyphs,
    );
    push_colored_rects(pending, clip, &prepared.decorations, gpu_affine, viewport);
}

fn resolve_wrap_max(
    scene: &RenderScene,
    call_idx: usize,
    pos: Point<f32>,
    clip: ClipEntry,
    clip_depth: usize,
    has_affine: bool,
    scale: f32,
) -> Option<f32> {
    let text_style = scene.text_style_for(call_idx);
    if text_style.is_some_and(|s| s.no_wrap) {
        return None;
    }
    text_style
        .and_then(|s| s.box_width)
        .filter(|w| w.is_finite() && *w > 0.0)
        .or_else(|| {
            if has_affine || clip_depth <= 1 {
                return None;
            }
            let clip_right_logical = (clip.scissor.x + clip.scissor.width) as f32 / scale;
            Some((clip_right_logical - pos.x).max(1.0))
        })
}

impl GpuRenderer {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode_text_call(
        &mut self,
        pending: &mut PendingDraws,
        scene: &RenderScene,
        call_idx: usize,
        position: Point<f32>,
        text: &str,
        color: Color,
        font_size: f32,
        opacity: f32,
        transform: Option<Transform>,
        clip: ClipEntry,
        clip_depth: usize,
        scale: f32,
        viewport: [f32; 2],
    ) {
        let Some((pos, gpu_affine)) = split_text_transform(position, transform, scale) else {
            return;
        };
        let wrap_max = resolve_wrap_max(
            scene,
            call_idx,
            pos,
            clip,
            clip_depth,
            gpu_affine.is_some(),
            scale,
        );
        let prepared = self.text_state.prepare_text_styled(
            &self.device,
            &self.queue,
            pos,
            text,
            color,
            font_size,
            scene.text_modifiers_for(call_idx),
            scene.text_style_for(call_idx),
            opacity,
            scale,
            viewport,
            wrap_max,
            gpu_affine.unwrap_or(TextAffine::IDENTITY),
        );
        emit_prepared_text(pending, clip, prepared, gpu_affine, viewport);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode_rich_text_call(
        &mut self,
        pending: &mut PendingDraws,
        scene: &RenderScene,
        call_idx: usize,
        position: Point<f32>,
        spans: &[TextSpan],
        default_color: Color,
        font_size: f32,
        opacity: f32,
        transform: Option<Transform>,
        clip: ClipEntry,
        clip_depth: usize,
        scale: f32,
        viewport: [f32; 2],
    ) {
        let Some((pos, gpu_affine)) = split_text_transform(position, transform, scale) else {
            return;
        };
        let wrap_max = resolve_wrap_max(
            scene,
            call_idx,
            pos,
            clip,
            clip_depth,
            gpu_affine.is_some(),
            scale,
        );
        let prepared = self.text_state.prepare_rich_text(
            &self.device,
            &self.queue,
            pos,
            spans,
            default_color,
            font_size,
            scene.text_modifiers_for(call_idx),
            scene.text_style_for(call_idx),
            opacity,
            scale,
            viewport,
            wrap_max,
            gpu_affine.unwrap_or(TextAffine::IDENTITY),
        );
        emit_prepared_text(pending, clip, prepared, gpu_affine, viewport);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::clip::ClipUniform;
    use crate::renderer::pipeline::ScissorRect;
    use ironside_core::scene::SceneTextStyle;
    use ironside_core::style::TextModifiers;

    #[test]
    fn resolve_wrap_max_skips_clip_fallback_when_no_wrap_is_set() {
        let mut scene = RenderScene::new();
        let idx = scene.add_rich_styled_text(
            Point::new(10.0, 8.0),
            "搜索文件名、链接、分类… (Ctrl/⌘+F)".to_string(),
            Color::white(),
            14.0,
            TextModifiers::NONE,
            SceneTextStyle {
                no_wrap: true,
                ..SceneTextStyle::default()
            },
        );
        let clip = ClipEntry {
            scissor: ScissorRect {
                x: 0,
                y: 0,
                width: 145,
                height: 36,
            },
            rounded_clips: ClipUniform::empty(),
            clip_slot: 1,
        };
        assert_eq!(
            resolve_wrap_max(&scene, idx, Point::new(10.0, 8.0), clip, 2, false, 1.0),
            None,
            "explicit no_wrap must bypass clip.scissor wrapping fallback even when clip_depth > 1"
        );

        let wrapped_idx = scene.add_rich_styled_text(
            Point::new(10.0, 8.0),
            "wrapping text".to_string(),
            Color::white(),
            14.0,
            TextModifiers::NONE,
            SceneTextStyle::default(),
        );
        assert_eq!(
            resolve_wrap_max(
                &scene,
                wrapped_idx,
                Point::new(10.0, 8.0),
                clip,
                2,
                false,
                1.0
            ),
            Some(135.0),
            "default wrappable text inside a clip still falls back to remaining clip width"
        );
    }
}
