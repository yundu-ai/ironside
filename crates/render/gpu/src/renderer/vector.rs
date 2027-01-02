//! Native GPU-tessellated vector path and `VectorGraphic` encoding with seamless CPU fallback
//! and observability counters (`gpu_direct_hits` / `cpu_fallback_hits`).

#[cfg(feature = "vector")]
use ironside_core::geometry::Transform;
#[cfg(feature = "vector")]
use ironside_core::scene::PathOp;
#[cfg(feature = "vector")]
use ironside_core::semantic::VectorGraphicData;
#[cfg(feature = "vector")]
use ironside_core::style::Color;

use super::GpuRenderer;
#[cfg(feature = "vector")]
use super::batch::{
    ClipEntry, RectTransform, decompose_rect_transform, flip_uv, is_valid_positive_rect,
    push_glyph_batches, push_image_quad,
};
#[cfg(feature = "vector")]
use super::pass::PendingDraws;
#[cfg(feature = "vector")]
use super::pipeline::{BlendMode, DrawBatch, ScissorRect, VectorGradient};

/// Observability counters tracking native GPU vector tessellation vs CPU `tiny-skia` fallback.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VectorRenderStats {
    /// Number of `DrawCall::Path` or `VectorGraphic` raster segments rendered directly via GPU
    /// tessellation (`vs_vector` / `fs_vector`) without CPU rasterization or texture upload.
    pub gpu_direct_hits: u64,
    /// Number of `DrawCall::Path` or `VectorGraphic` raster segments that fell back to CPU
    /// `tiny-skia` rasterization (e.g. compound holes or self-intersecting fills).
    pub cpu_fallback_hits: u64,
}

impl GpuRenderer {
    /// Returns cumulative native GPU vector tessellation hit/fallback statistics.
    pub fn vector_render_stats(&self) -> VectorRenderStats {
        self.vector_stats
    }

    /// Resets the cumulative GPU vector tessellation hit/fallback counters to zero.
    pub fn reset_vector_render_stats(&mut self) {
        self.vector_stats = VectorRenderStats::default();
    }
}

#[cfg(feature = "vector")]
pub(super) fn push_vector_range(
    batches: &mut Vec<DrawBatch>,
    scissor: ScissorRect,
    clip_slot: u32,
    blend: BlendMode,
    gradient_slot: u32,
    start: u32,
    count: u32,
) {
    if count == 0 {
        return;
    }
    if let Some(DrawBatch::Vectors {
        scissor: prev_s,
        clip_slot: prev_c,
        blend: prev_blend,
        gradient_slot: prev_grad,
        start: prev_start,
        count: prev_count,
    }) = batches.last_mut()
        && *prev_s == scissor
        && *prev_c == clip_slot
        && *prev_blend == blend
        && *prev_grad == gradient_slot
        && *prev_start + *prev_count == start
    {
        *prev_count += count;
        return;
    }
    batches.push(DrawBatch::Vectors {
        scissor,
        clip_slot,
        blend,
        gradient_slot,
        start,
        count,
    });
}

#[cfg(feature = "vector")]
impl GpuRenderer {
    fn ensure_vector_blend_pipeline(&mut self, mode: BlendMode) {
        self.blended_pipelines.ensure_vector(
            mode,
            &self.device,
            &self.shader,
            self.clip_pool.bind_group_layout(),
            self.vector_grad_pool.bind_group_layout(),
            self.target_format,
            self.sample_count,
            self.pipeline_cache_session.wgpu_cache(),
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode_path_call(
        &mut self,
        pending: &mut PendingDraws,
        path: &[PathOp],
        fill_color: Option<Color>,
        fill_gradient: Option<&VectorGradient>,
        stroke_color: Color,
        stroke_width: f32,
        transform: Option<Transform>,
        opacity: f32,
        clip: ClipEntry,
        blend: BlendMode,
        is_srgb: bool,
        scale: f32,
        viewport: [f32; 2],
    ) {
        let grad_uniform =
            fill_gradient.and_then(|g| g.to_uniform(transform, opacity, is_srgb, scale));
        let effective_fill = if grad_uniform.is_some() {
            Some(Color::white())
        } else {
            fill_color
        };

        let start = pending.vector_vertices.len() as u32;
        if let Some((fill_count, stroke_count)) =
            crate::vector::tessellate::tessellate_draw_call_path_ranges(
                path,
                effective_fill,
                stroke_color,
                stroke_width,
                transform,
                opacity,
                is_srgb,
                scale,
                viewport,
                &mut pending.vector_vertices,
            )
        {
            let total = fill_count + stroke_count;
            if total > 0 {
                self.ensure_vector_blend_pipeline(blend);
                let fill_grad_slot = grad_uniform
                    .map(|u| self.vector_grad_pool.intern(u))
                    .unwrap_or(0);
                if fill_count > 0 {
                    push_vector_range(
                        &mut pending.batches,
                        clip.scissor,
                        clip.clip_slot,
                        blend,
                        fill_grad_slot,
                        start,
                        fill_count,
                    );
                }
                if stroke_count > 0 {
                    push_vector_range(
                        &mut pending.batches,
                        clip.scissor,
                        clip.clip_slot,
                        blend,
                        0,
                        start + fill_count,
                        stroke_count,
                    );
                }
                self.vector_stats.gpu_direct_hits += 1;
            }
            return;
        }

        // Seamless fallback to cached CPU `tiny-skia` rasterization for complex paths.
        if let Some((logical_rect, image_id)) = self.vector_rasterizer.get_or_rasterize_path(
            &self.device,
            &self.queue,
            &mut self.image_state,
            path,
            fill_color,
            stroke_color,
            stroke_width,
            scale,
        ) {
            let tr = decompose_rect_transform(logical_rect, transform);
            if !is_valid_positive_rect(tr.rect) || opacity <= 0.0 {
                return;
            }
            push_image_quad(
                &mut pending.batches,
                &mut pending.images,
                clip.scissor,
                clip.clip_slot,
                tr.rect,
                image_id,
                flip_uv([0.0, 0.0, 1.0, 1.0], tr.flip_x, tr.flip_y),
                opacity,
                true,
                is_srgb,
                scale,
                viewport,
            );
            self.vector_stats.cpu_fallback_hits += 1;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode_vector_graphic(
        &mut self,
        pending: &mut PendingDraws,
        tr: RectTransform,
        data: &VectorGraphicData,
        current_color: Color,
        opacity: f32,
        clip: ClipEntry,
        blend: BlendMode,
        is_srgb: bool,
        scale: f32,
        target_w: u32,
        target_h: u32,
        viewport: [f32; 2],
    ) {
        use crate::vector::rasterize::{VectorSegment, ViewBoxMapping, split_vector_segments};
        use ironside_core::style::TextModifiers;

        let Some(mapping) = ViewBoxMapping::compute(data.view_box, tr.rect, scale) else {
            return;
        };
        let Some(vg_scissor) =
            ScissorRect::from_logical(mapping.fitted_logical_rect, scale, target_w, target_h)
                .and_then(|r| clip.scissor.intersect(r))
        else {
            return;
        };
        let uv = flip_uv([0.0, 0.0, 1.0, 1.0], tr.flip_x, tr.flip_y);
        for segment in split_vector_segments(data, &mapping, current_color) {
            match segment {
                VectorSegment::Raster { primitives } => {
                    let start = pending.vector_vertices.len() as u32;
                    if crate::vector::tessellate::tessellate_vector_primitives(
                        primitives,
                        &mapping,
                        tr.flip_x,
                        tr.flip_y,
                        current_color,
                        opacity,
                        is_srgb,
                        scale,
                        viewport,
                        &mut pending.vector_vertices,
                    ) {
                        let count = pending.vector_vertices.len() as u32 - start;
                        if count > 0 {
                            self.ensure_vector_blend_pipeline(blend);
                            push_vector_range(
                                &mut pending.batches,
                                vg_scissor,
                                clip.clip_slot,
                                blend,
                                0,
                                start,
                                count,
                            );
                            self.vector_stats.gpu_direct_hits += 1;
                        }
                        continue;
                    }

                    if let Some(image_id) = self.vector_rasterizer.get_or_rasterize_segment(
                        &self.device,
                        &self.queue,
                        &mut self.image_state,
                        primitives,
                        &mapping,
                        current_color,
                    ) {
                        push_image_quad(
                            &mut pending.batches,
                            &mut pending.images,
                            vg_scissor,
                            clip.clip_slot,
                            mapping.fitted_logical_rect,
                            image_id,
                            uv,
                            opacity,
                            true,
                            is_srgb,
                            scale,
                            viewport,
                        );
                        self.vector_stats.cpu_fallback_hits += 1;
                    }
                }
                VectorSegment::Text {
                    position,
                    content,
                    color,
                    font_size,
                } => {
                    let prepared = self.text_state.prepare_text_styled(
                        &self.device,
                        &self.queue,
                        position,
                        content,
                        color,
                        font_size,
                        TextModifiers::NONE,
                        None,
                        opacity,
                        scale,
                        viewport,
                        None,
                        crate::text::TextAffine::IDENTITY,
                    );
                    push_glyph_batches(
                        &mut pending.batches,
                        &mut pending.glyphs,
                        vg_scissor,
                        clip.clip_slot,
                        prepared.glyphs,
                    );
                }
            }
        }
    }
}
