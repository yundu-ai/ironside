//! Scene draw-call dispatch and dirty-rect intersection filtering for [`crate::SoftwareRenderer`].

use std::collections::HashMap;

use ironside_core::geometry::{Point, Rect};
use ironside_core::scene::{DrawCall, ImageId, RenderScene};
use ironside_core::style::CornerRadii;
use tiny_skia::{Mask, Pixmap, Transform as SkTransform};

use crate::clip_layer::{
    OffscreenLayer, apply_backdrop_blur_in_place, composite_layer, push_clip_mask,
    to_skia_transform,
};
use crate::primitives::{
    draw_box_shadow, draw_image, draw_inset_shadow, draw_linear_gradient, draw_radial_gradient,
    draw_rectangle,
};
use crate::text::SoftwareTextEngine;
#[cfg(feature = "vector")]
use crate::vector::{draw_path_ops, draw_vector_graphic};

/// Rasterizes all draw calls in `scene` (optionally skipping top-level calls disjoint from
/// `dirty_filter`) onto `pixmap` at exact physical `scale`.
pub(crate) fn rasterize_scene_filtered(
    pixmap: &mut Pixmap,
    scene: &RenderScene,
    scale: f32,
    dirty_filter: Option<&[Rect<f32>]>,
    text_engine: &mut SoftwareTextEngine,
    images: &HashMap<ImageId, Pixmap>,
) {
    let pw = pixmap.width();
    let ph = pixmap.height();
    let base_scale = SkTransform::from_scale(scale, scale);

    let mut clip_stack: Vec<Option<Mask>> = vec![None];
    let mut layer_stack: Vec<OffscreenLayer> = Vec::new();

    for (idx, call) in scene.draw_calls.iter().enumerate() {
        if layer_stack.is_empty()
            && let Some(dirty_rects) = dirty_filter
            && !draw_call_may_intersect(call, scene.draw_transform_for(idx), dirty_rects)
        {
            continue;
        }
        let draw_xform = match scene.draw_transform_for(idx) {
            Some(t) => base_scale.pre_concat(to_skia_transform(t)),
            None => base_scale,
        };
        let cur_mask = clip_stack.last().and_then(Option::as_ref);
        let opacity = scene.opacity_for(idx);
        let extra_radii = scene.corner_radii_for(idx);

        match call {
            DrawCall::PushClip(clip) => {
                let radii = extra_radii.unwrap_or(CornerRadii::uniform(clip.corner_radius));
                let next = push_clip_mask(pw, ph, cur_mask, clip.rect, radii, draw_xform);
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
                ..
            } => {
                if *backdrop_blur > 0.0 {
                    apply_backdrop_blur_in_place(pixmap, *rect, *backdrop_blur, scale);
                }
                if let Some(fresh) = Pixmap::new(pw, ph) {
                    let saved = std::mem::replace(pixmap, fresh);
                    layer_stack.push(OffscreenLayer {
                        saved_pixmap: saved,
                        opacity: *layer_opacity,
                        clip_mask: cur_mask.cloned(),
                    });
                    clip_stack.push(cur_mask.cloned());
                }
            }
            DrawCall::PopLayer => {
                if let Some(layer) = layer_stack.pop() {
                    if clip_stack.len() > 1 {
                        clip_stack.pop();
                    }
                    let rendered_layer = std::mem::replace(pixmap, layer.saved_pixmap);
                    composite_layer(
                        pixmap,
                        &rendered_layer,
                        layer.opacity,
                        layer.clip_mask.as_ref(),
                    );
                }
            }
            DrawCall::Rectangle {
                rect,
                color,
                corner_radius,
                border,
            } => {
                let radii = extra_radii.unwrap_or(CornerRadii::uniform(*corner_radius));
                draw_rectangle(
                    pixmap, *rect, *color, radii, *border, opacity, draw_xform, cur_mask,
                );
            }
            DrawCall::GradientRect {
                rect,
                gradient,
                corner_radius,
            } => {
                let radii = extra_radii.unwrap_or(CornerRadii::uniform(*corner_radius));
                draw_linear_gradient(
                    pixmap,
                    *rect,
                    gradient.start,
                    gradient.end,
                    scene.gradient_stops_for(idx),
                    gradient.angle_deg,
                    radii,
                    opacity,
                    draw_xform,
                    cur_mask,
                );
            }
            DrawCall::RadialGradientRect {
                rect,
                gradient,
                corner_radius,
            } => {
                let radii = extra_radii.unwrap_or(CornerRadii::uniform(*corner_radius));
                draw_radial_gradient(
                    pixmap,
                    *rect,
                    Point::new(gradient.center.0, gradient.center.1),
                    0.5,
                    gradient.start,
                    gradient.end,
                    scene.gradient_stops_for(idx),
                    radii,
                    opacity,
                    draw_xform,
                    cur_mask,
                );
            }
            DrawCall::BoxShadow {
                rect,
                corner_radius,
                shadow,
            } => {
                let radii = extra_radii.unwrap_or(CornerRadii::uniform(*corner_radius));
                draw_box_shadow(pixmap, *rect, radii, *shadow, opacity, draw_xform, cur_mask);
            }
            DrawCall::InsetShadow {
                rect,
                corner_radius,
                shadow,
            } => {
                let radii = extra_radii.unwrap_or(CornerRadii::uniform(*corner_radius));
                draw_inset_shadow(pixmap, *rect, radii, *shadow, opacity, draw_xform, cur_mask);
            }
            DrawCall::Text {
                position,
                text,
                color,
                font_size,
            } => {
                let style = scene.text_style_for(idx);
                let mods = scene.text_modifiers_for(idx);
                let max_w = if style.is_some_and(|s| s.no_wrap) {
                    0.0
                } else {
                    style.and_then(|s| s.box_width).unwrap_or(0.0)
                };
                let bounds = Rect::new(position.x, position.y, max_w, (*font_size) * 2.0);
                text_engine.draw_text(
                    pixmap, text, bounds, *color, *font_size, style, mods, opacity, scale,
                    draw_xform, cur_mask,
                );
            }
            DrawCall::RichText {
                position,
                spans,
                default_color,
                font_size,
            } => {
                let style = scene.text_style_for(idx);
                let mods = scene.text_modifiers_for(idx);
                let max_w = if style.is_some_and(|s| s.no_wrap) {
                    0.0
                } else {
                    style.and_then(|s| s.box_width).unwrap_or(0.0)
                };
                let bounds = Rect::new(position.x, position.y, max_w, (*font_size) * 2.0);
                text_engine.draw_rich_text(
                    pixmap,
                    spans,
                    bounds,
                    *default_color,
                    *font_size,
                    style,
                    mods,
                    opacity,
                    scale,
                    draw_xform,
                    cur_mask,
                );
            }
            DrawCall::Image { image_id, rect, .. } => {
                if let Some(src) = images.get(image_id) {
                    let uv = scene.image_uv_for(idx);
                    let opt_uv = (uv != [0.0, 0.0, 1.0, 1.0]).then_some(uv);
                    draw_image(pixmap, src, *rect, opt_uv, opacity, draw_xform, cur_mask);
                }
            }
            #[cfg(feature = "vector")]
            DrawCall::Path {
                path,
                color,
                stroke_width,
            } => {
                let fill = scene.path_fill_for(idx);
                let stroke = (*stroke_width > 0.0).then_some(*color);
                draw_path_ops(
                    pixmap,
                    path,
                    fill,
                    stroke,
                    *stroke_width,
                    opacity,
                    draw_xform,
                    cur_mask,
                );
            }
            #[cfg(feature = "vector")]
            DrawCall::VectorGraphic {
                rect,
                data,
                current_color,
            } => {
                draw_vector_graphic(
                    pixmap,
                    data,
                    *rect,
                    *current_color,
                    opacity,
                    draw_xform,
                    cur_mask,
                );
            }
            #[cfg(not(feature = "vector"))]
            DrawCall::Path { .. } | DrawCall::VectorGraphic { .. } => {}
        }
    }
}

fn draw_call_may_intersect(
    call: &DrawCall,
    transform: Option<ironside_core::geometry::Transform>,
    dirty: &[Rect<f32>],
) -> bool {
    if transform.is_some() {
        return true;
    }
    let rect = match call {
        DrawCall::PushClip(_)
        | DrawCall::PopClip
        | DrawCall::PushLayer { .. }
        | DrawCall::PopLayer
        | DrawCall::Text { .. }
        | DrawCall::RichText { .. }
        | DrawCall::Path { .. } => return true,
        DrawCall::Rectangle { rect, .. }
        | DrawCall::GradientRect { rect, .. }
        | DrawCall::RadialGradientRect { rect, .. }
        | DrawCall::InsetShadow { rect, .. }
        | DrawCall::Image { rect, .. }
        | DrawCall::VectorGraphic { rect, .. } => *rect,
        DrawCall::BoxShadow { rect, shadow, .. } => {
            let pad = shadow.blur_radius.max(0.0) + shadow.spread_radius.max(0.0) + 2.0;
            Rect::new(
                rect.x + shadow.offset_x - pad,
                rect.y + shadow.offset_y - pad,
                rect.width + pad * 2.0,
                rect.height + pad * 2.0,
            )
        }
    };
    dirty.iter().any(|d| {
        rect.x <= d.x + d.width + 2.0
            && rect.x + rect.width + 2.0 >= d.x
            && rect.y <= d.y + d.height + 2.0
            && rect.y + rect.height + 2.0 >= d.y
    })
}
