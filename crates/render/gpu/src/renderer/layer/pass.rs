//! Offscreen layer frame push/pop orchestration for [`super::super::GpuRenderer`].

use ironside_core::geometry::{Rect, Transform};
use ironside_core::scene::RenderScene;

use super::super::GpuRenderer;
use super::super::batch::{ClipEntry, apply_rect_transform, is_valid_positive_rect, resolve_radii};
use super::super::pass::{
    LayerFrame, PendingDraws, TargetRef, TargetState, flush_pending, resolve_views,
};
use super::LayerInstance;

impl GpuRenderer {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::renderer) fn push_layer_call(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        main_view: &wgpu::TextureView,
        main_texture: Option<&wgpu::Texture>,
        scene: &RenderScene,
        call_idx: usize,
        rect: Rect<f32>,
        combined_opacity: f32,
        backdrop_blur: f32,
        corner_radius: f32,
        transform: Option<Transform>,
        active_clip: Option<ClipEntry>,
        target_w: u32,
        target_h: u32,
        scale: f32,
        viewport: [f32; 2],
        clip_stack: &mut Vec<Option<ClipEntry>>,
        target_stack: &mut Vec<TargetState>,
        layer_stack: &mut Vec<LayerFrame>,
        offscreen_depth: &mut usize,
        pending: &mut PendingDraws,
    ) {
        let eff_opacity = if combined_opacity.is_finite() {
            combined_opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let Some(clip) = active_clip.filter(|_| eff_opacity > 0.0) else {
            clip_stack.push(None);
            layer_stack.push(LayerFrame::Skipped);
            return;
        };
        let (t_rect, _) = apply_rect_transform(rect, transform);
        let (rect_px, radii) = if is_valid_positive_rect(t_rect) {
            (
                [
                    t_rect.x * scale,
                    t_rect.y * scale,
                    t_rect.width * scale,
                    t_rect.height * scale,
                ],
                resolve_radii(scene, call_idx, corner_radius, scale),
            )
        } else {
            ([0.0, 0.0, viewport[0], viewport[1]], [0.0; 4])
        };
        let blur_px = if backdrop_blur.is_finite() && backdrop_blur > 0.0 {
            backdrop_blur * scale
        } else {
            0.0
        };

        let instance = LayerInstance {
            rect: rect_px,
            radii,
            params: [viewport[0], viewport[1], eff_opacity, 0.0],
            extra: [0.0; 4],
        };

        if blur_px > 0.0 {
            let cur = target_stack.last_mut().expect("target stack non-empty");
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
                cur,
                pending,
                true,
            );
            self.clip_pool.upload(&self.device, &self.queue);
            let clip_offset = self.clip_pool.dynamic_offset(clip.clip_slot);
            match cur.target {
                TargetRef::Main => {
                    if let Some(src_tex) = main_texture {
                        self.layer_state.encode_backdrop_blur_to_main(
                            &self.device,
                            &self.queue,
                            encoder,
                            &mut self.buffer_pool.layers,
                            src_tex,
                            main_view,
                            target_w,
                            target_h,
                            blur_px,
                            instance,
                            clip.scissor,
                            self.clip_pool.bind_group(),
                            clip_offset,
                        );
                    }
                }
                TargetRef::Offscreen(slot_idx) => {
                    self.layer_state.encode_backdrop_blur_to_slot(
                        &self.device,
                        &self.queue,
                        encoder,
                        &mut self.buffer_pool.layers,
                        slot_idx,
                        target_w,
                        target_h,
                        blur_px,
                        instance,
                        clip.scissor,
                        self.clip_pool.bind_group(),
                        clip_offset,
                    );
                }
            }
        }

        if eff_opacity < 1.0 {
            let cur = target_stack.last_mut().expect("target stack non-empty");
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
                cur,
                pending,
                false,
            );
            let pool_idx = *offscreen_depth;
            *offscreen_depth += 1;
            self.layer_state
                .ensure_layer_slot(&self.device, pool_idx, target_w, target_h);
            target_stack.push(TargetState {
                target: TargetRef::Offscreen(pool_idx),
                cleared: false,
            });
            layer_stack.push(LayerFrame::Offscreen {
                pool_idx,
                instance,
                scissor: clip.scissor,
                clip_slot: clip.clip_slot,
            });
        } else {
            layer_stack.push(LayerFrame::Inline);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::renderer) fn finish_layer_frame(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        main_view: &wgpu::TextureView,
        frame: LayerFrame,
        clip_stack: &mut Vec<Option<ClipEntry>>,
        target_stack: &mut Vec<TargetState>,
        offscreen_depth: &mut usize,
        pending: &mut PendingDraws,
    ) {
        match frame {
            LayerFrame::Skipped => {
                if clip_stack.len() > 1 {
                    clip_stack.pop();
                }
            }
            LayerFrame::Inline => {}
            LayerFrame::Offscreen {
                pool_idx,
                instance,
                scissor,
                clip_slot,
            } => {
                let mut child = target_stack.pop().expect("offscreen target");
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
                    &mut child,
                    pending,
                    false,
                );
                *offscreen_depth = offscreen_depth.saturating_sub(1);
                if child.cleared {
                    let parent = target_stack.last_mut().expect("parent target");
                    let load_op = if parent.cleared {
                        wgpu::LoadOp::Load
                    } else {
                        wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                    };
                    parent.cleared = true;
                    self.clip_pool.upload(&self.device, &self.queue);
                    let clip_offset = self.clip_pool.dynamic_offset(clip_slot);
                    let (dst_view, dst_resolve) =
                        resolve_views(parent.target, main_view, &self.layer_state);
                    self.layer_state.encode_layer_composite(
                        &self.device,
                        &self.queue,
                        encoder,
                        &mut self.buffer_pool.layers,
                        pool_idx,
                        dst_view,
                        dst_resolve,
                        load_op,
                        instance,
                        scissor,
                        self.clip_pool.bind_group(),
                        clip_offset,
                    );
                }
            }
        }
    }
}
