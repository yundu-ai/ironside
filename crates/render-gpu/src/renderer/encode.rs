use ironside_core::scene::{DrawCall, RenderScene};

use crate::text::GlyphInstance;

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
                DrawCall::Rectangle {
                    rect,
                    color,
                    corner_radius,
                    border,
                } => {
                    let Some(scissor) = active_clip else {
                        continue;
                    };
                    if !rect.x.is_finite()
                        || !rect.y.is_finite()
                        || !rect.width.is_finite()
                        || !rect.height.is_finite()
                        || rect.width <= 0.0
                        || rect.height <= 0.0
                    {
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
                    if let Some(DrawBatch::Rects {
                        scissor: prev,
                        count,
                        ..
                    }) = batches.last_mut()
                    {
                        if *prev == scissor {
                            *count += 1;
                            continue;
                        }
                    }
                    batches.push(DrawBatch::Rects {
                        scissor,
                        start,
                        count: 1,
                    });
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
                    if glyphs.is_empty() {
                        continue;
                    }
                    let start = glyph_instances.len() as u32;
                    let added = glyphs.len() as u32;
                    glyph_instances.extend(glyphs);
                    if let Some(DrawBatch::Glyphs {
                        scissor: prev,
                        count,
                        ..
                    }) = batches.last_mut()
                    {
                        if *prev == scissor {
                            *count += added;
                            continue;
                        }
                    }
                    batches.push(DrawBatch::Glyphs {
                        scissor,
                        start,
                        count: added,
                    });
                }
                DrawCall::Image { .. } | DrawCall::Path { .. } => {}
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
            }
        }
    }
}
