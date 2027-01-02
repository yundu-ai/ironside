use ironside_core::scene::{DrawCall, RenderScene};

use super::GpuRenderer;
use super::batch::{
    ClipEntry, decompose_rect_transform, encode_solid_rect, flip_uv, is_valid_positive_rect,
    push_image_quad, push_rect_range, push_yuv_quad, resolve_radii,
};
use super::clip::ClipUniform;
use super::pass::{LayerFrame, PendingDraws, TargetRef, TargetState, flush_pending};
use super::pipeline::{BlendMode, ScissorRect, VectorGradient};

impl GpuRenderer {
    fn push_blended_rect_range(
        &mut self,
        pending: &mut PendingDraws,
        clip: ClipEntry,
        blend: BlendMode,
        start: u32,
        added: usize,
    ) {
        if added > 0 {
            self.blended_pipelines.ensure_rect(
                blend,
                &self.device,
                &self.shader,
                self.clip_pool.bind_group_layout(),
                self.target_format,
                self.sample_count,
                self.pipeline_cache_session.wgpu_cache(),
            );
            push_rect_range(pending, clip.scissor, clip.clip_slot, blend, start, added);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode_scene(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        main_view: &wgpu::TextureView,
        main_texture: Option<&wgpu::Texture>,
        scene: &RenderScene,
        target_w: u32,
        target_h: u32,
        scale: f32,
    ) {
        self.encode_scene_with_overrides(
            encoder,
            main_view,
            main_texture,
            scene,
            target_w,
            target_h,
            scale,
            &[],
            &[],
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode_scene_with_overrides(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        main_view: &wgpu::TextureView,
        main_texture: Option<&wgpu::Texture>,
        scene: &RenderScene,
        target_w: u32,
        target_h: u32,
        scale: f32,
        call_blends: &[(usize, BlendMode)],
        path_gradients: &[(usize, VectorGradient)],
    ) {
        #[cfg(feature = "debug")]
        let _debug_span = ironside_debug::debug_span!(
            ironside_debug::DebugLayer::Render,
            ironside_debug::DebugEventKind::FrameTiming,
            "ui.render.gpu.encode",
            format!("draw_calls={} target={}x{} scale={scale:.2}", scene.draw_calls.len(), target_w, target_h);
            "render.draw_calls" => scene.draw_calls.len(),
            "render.width" => target_w,
            "render.height" => target_h,
            "render.scale" => scale,
        );
        self.frame_external_guards.clear();
        self.text_state.begin_frame();
        self.clip_pool.begin_frame();
        self.vector_grad_pool.begin_frame();
        self.buffer_pool.begin_frame();
        self.layer_state.begin_frame();
        self.layer_state
            .ensure_main_msaa(&self.device, target_w, target_h);

        let is_srgb = self.target_format.is_srgb();
        let mut pending = std::mem::replace(&mut self.pending_draws, PendingDraws::new());
        pending.clear();
        let mut clip_stack: Vec<Option<ClipEntry>> = vec![Some(ClipEntry {
            scissor: ScissorRect::full(target_w, target_h),
            rounded_clips: ClipUniform::empty(),
            clip_slot: 0,
        })];
        let mut target_stack = vec![TargetState {
            target: TargetRef::Main,
            cleared: false,
        }];
        let mut layer_stack: Vec<LayerFrame> = Vec::new();
        let mut offscreen_depth: usize = 0;
        let viewport = [target_w as f32, target_h as f32];
        pending.viewport = viewport;

        for (call_idx, call) in scene.draw_calls.iter().enumerate() {
            let active_clip = clip_stack.last().copied().flatten();
            let opacity = scene.opacity_for(call_idx);
            let transform = scene.draw_transform_for(call_idx);
            let blend = BlendMode::for_call(call_blends, call_idx);

            match call {
                DrawCall::PushClip(clip) => {
                    let next = active_clip.and_then(|cur| {
                        let scissor =
                            ScissorRect::from_logical(clip.rect, scale, target_w, target_h)
                                .and_then(|r| cur.scissor.intersect(r))?;
                        let radii = resolve_radii(scene, call_idx, clip.corner_radius, scale);
                        let phys_rect = [
                            clip.rect.x * scale,
                            clip.rect.y * scale,
                            clip.rect.width * scale,
                            clip.rect.height * scale,
                        ];
                        let rounded_clips = cur.rounded_clips.with_pushed(phys_rect, radii);
                        let clip_slot = self.clip_pool.intern(rounded_clips);
                        Some(ClipEntry {
                            scissor,
                            rounded_clips,
                            clip_slot,
                        })
                    });
                    clip_stack.push(next);
                }
                DrawCall::PopClip => {
                    if clip_stack.len() > 1 {
                        clip_stack.pop();
                    }
                }
                DrawCall::PushLayer {
                    rect,
                    opacity: layer_opacity,
                    backdrop_blur,
                    corner_radius,
                } => {
                    self.text_state.flush_atlas_uploads(&self.queue);
                    self.push_layer_call(
                        encoder,
                        main_view,
                        main_texture,
                        scene,
                        call_idx,
                        *rect,
                        *layer_opacity * opacity,
                        *backdrop_blur,
                        *corner_radius,
                        transform,
                        active_clip,
                        target_w,
                        target_h,
                        scale,
                        viewport,
                        &mut clip_stack,
                        &mut target_stack,
                        &mut layer_stack,
                        &mut offscreen_depth,
                        &mut pending,
                    );
                }
                DrawCall::PopLayer => {
                    if let Some(frame) = layer_stack.pop() {
                        self.text_state.flush_atlas_uploads(&self.queue);
                        self.finish_layer_frame(
                            encoder,
                            main_view,
                            frame,
                            &mut clip_stack,
                            &mut target_stack,
                            &mut offscreen_depth,
                            &mut pending,
                        );
                    }
                }
                DrawCall::BoxShadow {
                    rect,
                    shadow,
                    corner_radius,
                } => {
                    let Some(clip) = active_clip else { continue };
                    let tr = decompose_rect_transform(*rect, transform);
                    let radii = resolve_radii(scene, call_idx, *corner_radius, scale);
                    let start = pending.rects.len() as u32;
                    let added = super::effects::push_box_shadow_instances(
                        &mut pending.rects,
                        tr,
                        *shadow,
                        radii,
                        opacity,
                        is_srgb,
                        scale,
                        viewport,
                    );
                    self.push_blended_rect_range(&mut pending, clip, blend, start, added);
                }
                DrawCall::InsetShadow {
                    rect,
                    shadow,
                    corner_radius,
                } => {
                    let Some(clip) = active_clip else { continue };
                    let tr = decompose_rect_transform(*rect, transform);
                    let radii = resolve_radii(scene, call_idx, *corner_radius, scale);
                    let start = pending.rects.len() as u32;
                    let added = super::effects::push_inset_shadow_instances(
                        &mut pending.rects,
                        tr,
                        *shadow,
                        radii,
                        opacity,
                        is_srgb,
                        scale,
                        viewport,
                    );
                    self.push_blended_rect_range(&mut pending, clip, blend, start, added);
                }
                DrawCall::GradientRect {
                    rect,
                    gradient,
                    corner_radius,
                } => {
                    let Some(clip) = active_clip else { continue };
                    let tr = decompose_rect_transform(*rect, transform);
                    let radii = resolve_radii(scene, call_idx, *corner_radius, scale);
                    let start = pending.rects.len() as u32;
                    let added = super::effects::push_gradient_instances(
                        &mut pending.rects,
                        tr,
                        *gradient,
                        radii,
                        opacity,
                        is_srgb,
                        scale,
                        viewport,
                    );
                    self.push_blended_rect_range(&mut pending, clip, blend, start, added);
                }
                DrawCall::RadialGradientRect {
                    rect,
                    gradient,
                    corner_radius,
                } => {
                    let Some(clip) = active_clip else { continue };
                    let tr = decompose_rect_transform(*rect, transform);
                    let radii = resolve_radii(scene, call_idx, *corner_radius, scale);
                    let start = pending.rects.len() as u32;
                    let added = super::effects::push_radial_gradient_instances(
                        &mut pending.rects,
                        tr,
                        *gradient,
                        radii,
                        opacity,
                        is_srgb,
                        scale,
                        viewport,
                    );
                    self.push_blended_rect_range(&mut pending, clip, blend, start, added);
                }
                DrawCall::Rectangle {
                    rect,
                    color,
                    corner_radius,
                    border,
                } => {
                    let Some(clip) = active_clip else { continue };
                    let tr = decompose_rect_transform(*rect, transform);
                    self.blended_pipelines.ensure_rect(
                        blend,
                        &self.device,
                        &self.shader,
                        self.clip_pool.bind_group_layout(),
                        self.target_format,
                        self.sample_count,
                        self.pipeline_cache_session.wgpu_cache(),
                    );
                    encode_solid_rect(
                        &mut pending,
                        scene,
                        call_idx,
                        tr,
                        *color,
                        *corner_radius,
                        *border,
                        opacity,
                        clip,
                        blend,
                        is_srgb,
                        scale,
                        viewport,
                    );
                }
                DrawCall::Text {
                    position,
                    text,
                    color,
                    font_size,
                } => {
                    let Some(clip) = active_clip else { continue };
                    self.encode_text_call(
                        &mut pending,
                        scene,
                        call_idx,
                        *position,
                        text,
                        *color,
                        *font_size,
                        opacity,
                        transform,
                        clip,
                        clip_stack.len(),
                        scale,
                        viewport,
                    );
                }
                DrawCall::RichText {
                    position,
                    spans,
                    default_color,
                    font_size,
                } => {
                    let Some(clip) = active_clip else { continue };
                    self.encode_rich_text_call(
                        &mut pending,
                        scene,
                        call_idx,
                        *position,
                        spans,
                        *default_color,
                        *font_size,
                        opacity,
                        transform,
                        clip,
                        clip_stack.len(),
                        scale,
                        viewport,
                    );
                }
                DrawCall::Image { rect, image_id, .. } => {
                    let Some(clip) = active_clip else { continue };
                    let tr = decompose_rect_transform(*rect, transform);
                    let t_rect = tr.rect;
                    if !is_valid_positive_rect(t_rect) || opacity <= 0.0 {
                        continue;
                    }
                    let uv = flip_uv(scene.image_uv_for(call_idx), tr.flip_x, tr.flip_y);
                    if let Some(yuv_desc) = self.yuv_state.touch_descriptor(*image_id) {
                        if let Some(guard) = self.yuv_state.share_release_guard(*image_id) {
                            self.frame_external_guards.push(guard);
                        }
                        push_yuv_quad(
                            &mut pending.batches,
                            &mut pending.yuv_images,
                            clip.scissor,
                            clip.clip_slot,
                            t_rect,
                            *image_id,
                            uv,
                            opacity,
                            yuv_desc,
                            is_srgb,
                            scale,
                            viewport,
                        );
                        continue;
                    }
                    let Some(premultiplied) = self.image_state.touch_premultiplied(*image_id)
                    else {
                        continue;
                    };
                    if let Some(guard) = self.image_state.share_release_guard(*image_id) {
                        self.frame_external_guards.push(guard);
                    }
                    push_image_quad(
                        &mut pending.batches,
                        &mut pending.images,
                        clip.scissor,
                        clip.clip_slot,
                        t_rect,
                        *image_id,
                        uv,
                        opacity,
                        premultiplied,
                        is_srgb,
                        scale,
                        viewport,
                    );
                }
                DrawCall::Path {
                    path,
                    color,
                    stroke_width,
                } => {
                    let Some(clip) = active_clip else { continue };
                    #[cfg(feature = "vector")]
                    {
                        let fill_color = scene.path_fill_for(call_idx);
                        let fill_gradient = VectorGradient::for_call(path_gradients, call_idx);
                        self.encode_path_call(
                            &mut pending,
                            path,
                            fill_color,
                            fill_gradient,
                            *color,
                            *stroke_width,
                            transform,
                            opacity,
                            clip,
                            blend,
                            is_srgb,
                            scale,
                            viewport,
                        );
                    }
                    #[cfg(not(feature = "vector"))]
                    let _ = (clip, blend, path, color, stroke_width, path_gradients);
                }
                DrawCall::VectorGraphic {
                    rect,
                    data,
                    current_color,
                } => {
                    let Some(clip) = active_clip else { continue };
                    #[cfg(feature = "vector")]
                    {
                        let mut tr = decompose_rect_transform(*rect, transform);
                        if transform.is_none() && scene.auto_flip_rtl_for(call_idx) {
                            tr.flip_x = true;
                        }
                        self.encode_vector_graphic(
                            &mut pending,
                            tr,
                            data,
                            *current_color,
                            opacity,
                            clip,
                            blend,
                            is_srgb,
                            scale,
                            target_w,
                            target_h,
                            viewport,
                        );
                    }
                    #[cfg(not(feature = "vector"))]
                    let _ = (clip, blend, rect, data, current_color);
                }
            }
        }

        self.text_state.flush_atlas_uploads(&self.queue);
        while let Some(frame) = layer_stack.pop() {
            self.finish_layer_frame(
                encoder,
                main_view,
                frame,
                &mut clip_stack,
                &mut target_stack,
                &mut offscreen_depth,
                &mut pending,
            );
        }

        let main_target = target_stack.last_mut().expect("main target exists");
        flush_pending(
            &self.device,
            &self.queue,
            &self.blended_pipelines,
            &mut self.buffer_pool,
            &mut self.clip_pool,
            &mut self.vector_grad_pool,
            &self.text_state,
            &self.image_state,
            &self.yuv_state,
            &self.layer_state,
            encoder,
            main_view,
            main_target,
            &mut pending,
            true,
        );
        self.pending_draws = pending;
    }
}
