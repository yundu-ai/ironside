use ironside_core::geometry::Rect;
use ironside_core::scene::{DrawCall, ImageId, RenderScene};

use crate::image::ImageInstance;
use crate::text::GlyphInstance;
#[cfg(feature = "vector")]
use crate::vector::rasterize::{VectorSegment, ViewBoxMapping, split_vector_segments};

use super::GpuRenderer;
use super::pipeline::{DrawBatch, RectInstance, ScissorRect, color_to_f32, upload_vertex_slice};

impl GpuRenderer {
    pub(super) fn encode_scene(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        scene: &RenderScene,
        target_w: u32,
        target_h: u32,
        scale: f32,
    ) {
        let mut rect_instances: Vec<RectInstance> = Vec::new();
        let mut glyph_instances: Vec<GlyphInstance> = Vec::new();
        let mut image_instances: Vec<ImageInstance> = Vec::new();
        let mut batches: Vec<DrawBatch> = Vec::new();
        let mut clip_stack: Vec<Option<ScissorRect>> =
            vec![Some(ScissorRect::full(target_w, target_h))];
        let viewport = [target_w as f32, target_h as f32];

        for call in &scene.draw_calls {
            let active_clip = clip_stack.last().copied().flatten();
            match call {
                DrawCall::PushClip(clip) => {
                    let next = active_clip.and_then(|cur| {
                        ScissorRect::from_logical(clip.rect, scale, target_w, target_h)
                            .and_then(|r| cur.intersect(r))
                    });
                    clip_stack.push(next);
                }
                DrawCall::PopClip => {
                    if clip_stack.len() > 1 {
                        clip_stack.pop();
                    }
                }
                DrawCall::BoxShadow {
                    rect,
                    shadow,
                    corner_radius,
                } => {
                    let Some(scissor) = active_clip else {
                        continue;
                    };
                    let start = rect_instances.len() as u32;
                    let added = super::effects::push_box_shadow_instances(
                        &mut rect_instances,
                        *rect,
                        *shadow,
                        *corner_radius,
                        scale,
                        viewport,
                    );
                    for offset in 0..added as u32 {
                        push_rect_batch(&mut batches, scissor, start + offset);
                    }
                }
                DrawCall::GradientRect {
                    rect,
                    gradient,
                    corner_radius,
                } => {
                    let Some(scissor) = active_clip else {
                        continue;
                    };
                    let start = rect_instances.len() as u32;
                    let added = super::effects::push_gradient_instances(
                        &mut rect_instances,
                        *rect,
                        *gradient,
                        *corner_radius,
                        scale,
                        viewport,
                    );
                    for offset in 0..added as u32 {
                        push_rect_batch(&mut batches, scissor, start + offset);
                    }
                }
                DrawCall::Rectangle {
                    rect,
                    color,
                    corner_radius,
                    border,
                } => {
                    let Some(scissor) = active_clip else {
                        continue;
                    };
                    if !is_valid_positive_rect(*rect) {
                        continue;
                    }
                    let (border_color, border_width) = match border {
                        Some(b) if b.width.is_finite() && b.width > 0.0 && b.color.a > 0 => {
                            (color_to_f32(b.color), b.width * scale)
                        }
                        _ => ([0.0, 0.0, 0.0, 0.0], 0.0),
                    };
                    let radius = if corner_radius.is_finite() && *corner_radius > 0.0 {
                        *corner_radius * scale
                    } else {
                        0.0
                    };
                    let start = rect_instances.len() as u32;
                    rect_instances.push(RectInstance {
                        rect: [
                            rect.x * scale,
                            rect.y * scale,
                            rect.width * scale,
                            rect.height * scale,
                        ],
                        fill_color: color_to_f32(*color),
                        border_color,
                        params: [radius, border_width, viewport[0], viewport[1]],
                    });
                    push_rect_batch(&mut batches, scissor, start);
                }
                DrawCall::Text {
                    position,
                    text,
                    color,
                    font_size,
                } => {
                    let Some(scissor) = active_clip else {
                        continue;
                    };
                    if !position.x.is_finite() || !position.y.is_finite() {
                        continue;
                    }
                    let clip_right_logical = (scissor.x + scissor.width) as f32 / scale;
                    let wrap_max = if clip_stack.len() > 1 {
                        Some((clip_right_logical - position.x).max(1.0))
                    } else {
                        None
                    };
                    let glyphs = self.text_state.prepare_text(
                        &self.queue,
                        *position,
                        text,
                        *color,
                        *font_size,
                        scale,
                        viewport,
                        wrap_max,
                    );
                    push_glyph_batch(&mut batches, &mut glyph_instances, scissor, glyphs);
                }
                DrawCall::Image { rect, image_id } => {
                    let Some(scissor) = active_clip else {
                        continue;
                    };
                    if !is_valid_positive_rect(*rect) {
                        continue;
                    }
                    let Some(premultiplied) = self.image_state.touch_premultiplied(*image_id)
                    else {
                        continue;
                    };
                    push_image_quad(
                        &mut batches,
                        &mut image_instances,
                        scissor,
                        *rect,
                        *image_id,
                        premultiplied,
                        scale,
                        viewport,
                    );
                }
                DrawCall::Path {
                    path,
                    color,
                    stroke_width,
                } => {
                    let Some(scissor) = active_clip else {
                        continue;
                    };
                    #[cfg(feature = "vector")]
                    {
                        if let Some((logical_rect, image_id)) =
                            self.vector_rasterizer.get_or_rasterize_path(
                                &self.device,
                                &self.queue,
                                &mut self.image_state,
                                path,
                                *color,
                                *stroke_width,
                                scale,
                                target_w,
                                target_h,
                            )
                        {
                            push_image_quad(
                                &mut batches,
                                &mut image_instances,
                                scissor,
                                logical_rect,
                                image_id,
                                true,
                                scale,
                                viewport,
                            );
                        }
                    }
                    #[cfg(not(feature = "vector"))]
                    {
                        let _ = (scissor, path, color, stroke_width);
                    }
                }
                DrawCall::VectorGraphic {
                    rect,
                    data,
                    current_color,
                } => {
                    let Some(scissor) = active_clip else {
                        continue;
                    };
                    #[cfg(feature = "vector")]
                    {
                        let Some(mapping) = ViewBoxMapping::compute(data.view_box, *rect, scale)
                        else {
                            continue;
                        };
                        let Some(vg_scissor) = ScissorRect::from_logical(
                            mapping.fitted_logical_rect,
                            scale,
                            target_w,
                            target_h,
                        )
                        .and_then(|r| scissor.intersect(r)) else {
                            continue;
                        };

                        for segment in split_vector_segments(data, &mapping, *current_color) {
                            match segment {
                                VectorSegment::Raster { primitives } => {
                                    if let Some(image_id) =
                                        self.vector_rasterizer.get_or_rasterize_segment(
                                            &self.device,
                                            &self.queue,
                                            &mut self.image_state,
                                            primitives,
                                            &mapping,
                                            *current_color,
                                        )
                                    {
                                        push_image_quad(
                                            &mut batches,
                                            &mut image_instances,
                                            vg_scissor,
                                            mapping.fitted_logical_rect,
                                            image_id,
                                            true,
                                            scale,
                                            viewport,
                                        );
                                    }
                                }
                                VectorSegment::Text {
                                    position,
                                    content,
                                    color,
                                    font_size,
                                } => {
                                    let glyphs = self.text_state.prepare_text(
                                        &self.queue,
                                        position,
                                        content,
                                        color,
                                        font_size,
                                        scale,
                                        viewport,
                                        None,
                                    );
                                    push_glyph_batch(
                                        &mut batches,
                                        &mut glyph_instances,
                                        vg_scissor,
                                        glyphs,
                                    );
                                }
                            }
                        }
                    }
                    #[cfg(not(feature = "vector"))]
                    {
                        let _ = (scissor, rect, data);
                    }
                }
            }
        }

        let rect_buffer = upload_vertex_slice(
            &self.device,
            &self.queue,
            "ironside-rect-instances",
            &rect_instances,
        );
        let glyph_buffer = upload_vertex_slice(
            &self.device,
            &self.queue,
            "ironside-glyph-instances",
            &glyph_instances,
        );
        let image_buffer = upload_vertex_slice(
            &self.device,
            &self.queue,
            "ironside-image-instances",
            &image_instances,
        );

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ironside-scene-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });

        for batch in &batches {
            match *batch {
                DrawBatch::Rects {
                    scissor,
                    start,
                    count,
                } => {
                    if let Some(buf) = &rect_buffer {
                        pass.set_pipeline(&self.rect_pipeline);
                        pass.set_vertex_buffer(0, buf.slice(..));
                        pass.set_scissor_rect(scissor.x, scissor.y, scissor.width, scissor.height);
                        pass.draw(0..6, start..(start + count));
                    }
                }
                DrawBatch::Glyphs {
                    scissor,
                    start,
                    count,
                } => {
                    if let Some(buf) = &glyph_buffer {
                        pass.set_pipeline(self.text_state.pipeline());
                        pass.set_bind_group(0, self.text_state.bind_group(), &[]);
                        pass.set_vertex_buffer(0, buf.slice(..));
                        pass.set_scissor_rect(scissor.x, scissor.y, scissor.width, scissor.height);
                        pass.draw(0..6, start..(start + count));
                    }
                }
                DrawBatch::Images {
                    scissor,
                    image_id,
                    start,
                    count,
                } => {
                    if let (Some(buf), Some(bind_group)) =
                        (&image_buffer, self.image_state.bind_group(image_id))
                    {
                        pass.set_pipeline(self.image_state.pipeline());
                        pass.set_bind_group(0, bind_group, &[]);
                        pass.set_vertex_buffer(0, buf.slice(..));
                        pass.set_scissor_rect(scissor.x, scissor.y, scissor.width, scissor.height);
                        pass.draw(0..6, start..(start + count));
                    }
                }
            }
        }
    }
}

fn is_valid_positive_rect(rect: Rect<f32>) -> bool {
    rect.x.is_finite()
        && rect.y.is_finite()
        && rect.width.is_finite()
        && rect.height.is_finite()
        && rect.width > 0.0
        && rect.height > 0.0
}

fn push_rect_batch(batches: &mut Vec<DrawBatch>, scissor: ScissorRect, start: u32) {
    if let Some(DrawBatch::Rects {
        scissor: prev,
        count,
        ..
    }) = batches.last_mut()
        && *prev == scissor
    {
        *count += 1;
        return;
    }
    batches.push(DrawBatch::Rects {
        scissor,
        start,
        count: 1,
    });
}

fn push_glyph_batch(
    batches: &mut Vec<DrawBatch>,
    glyph_instances: &mut Vec<GlyphInstance>,
    scissor: ScissorRect,
    glyphs: Vec<GlyphInstance>,
) {
    if glyphs.is_empty() {
        return;
    }
    let start = glyph_instances.len() as u32;
    let added = glyphs.len() as u32;
    glyph_instances.extend(glyphs);
    if let Some(DrawBatch::Glyphs {
        scissor: prev,
        count,
        ..
    }) = batches.last_mut()
        && *prev == scissor
    {
        *count += added;
        return;
    }
    batches.push(DrawBatch::Glyphs {
        scissor,
        start,
        count: added,
    });
}

#[allow(clippy::too_many_arguments)]
fn push_image_quad(
    batches: &mut Vec<DrawBatch>,
    image_instances: &mut Vec<ImageInstance>,
    scissor: ScissorRect,
    rect: Rect<f32>,
    image_id: ImageId,
    premultiplied: bool,
    scale: f32,
    viewport: [f32; 2],
) {
    let start = image_instances.len() as u32;
    image_instances.push(ImageInstance {
        rect: [
            rect.x * scale,
            rect.y * scale,
            rect.width * scale,
            rect.height * scale,
        ],
        uv: [0.0, 0.0, 1.0, 1.0],
        params: [
            viewport[0],
            viewport[1],
            if premultiplied { 1.0 } else { 0.0 },
            1.0,
        ],
    });
    if let Some(DrawBatch::Images {
        scissor: prev_scissor,
        image_id: prev_id,
        count,
        ..
    }) = batches.last_mut()
        && *prev_scissor == scissor
        && *prev_id == image_id
    {
        *count += 1;
        return;
    }
    batches.push(DrawBatch::Images {
        scissor,
        image_id,
        start,
        count: 1,
    });
}
