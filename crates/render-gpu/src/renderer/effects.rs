use ironside_core::geometry::Rect;
use ironside_core::style::{BoxShadow, Color, LinearGradient};

use super::pipeline::{RectInstance, color_to_f32};

pub(super) fn push_box_shadow_instances(
    rect_instances: &mut Vec<RectInstance>,
    rect: Rect<f32>,
    shadow: BoxShadow,
    corner_radius: f32,
    scale: f32,
    viewport: [f32; 2],
) -> usize {
    let before = rect_instances.len();
    let spread = shadow.spread_radius;
    let blur = shadow.blur_radius.max(0.0);
    let steps = if blur > 0.0 { 3u32 } else { 1u32 };
    for step in (0..steps).rev() {
        let expand = spread + blur * (step as f32 + 1.0) / (steps as f32);
        let alpha = (f32::from(shadow.color.a) / (steps as f32 + 1.0)).round() as u8;
        let w = (rect.width + expand * 2.0).max(0.0);
        let h = (rect.height + expand * 2.0).max(0.0);
        if w <= 0.0 || h <= 0.0 {
            continue;
        }
        let layer_color = Color::rgba(shadow.color.r, shadow.color.g, shadow.color.b, alpha);
        let radius = (corner_radius + expand.max(0.0)).max(0.0) * scale;
        rect_instances.push(RectInstance {
            rect: [
                (rect.x + shadow.offset_x - expand) * scale,
                (rect.y + shadow.offset_y - expand) * scale,
                w * scale,
                h * scale,
            ],
            fill_color: color_to_f32(layer_color),
            border_color: [0.0, 0.0, 0.0, 0.0],
            params: [radius, 0.0, viewport[0], viewport[1]],
        });
    }
    rect_instances.len() - before
}

pub(super) fn push_gradient_instances(
    rect_instances: &mut Vec<RectInstance>,
    rect: Rect<f32>,
    gradient: LinearGradient,
    corner_radius: f32,
    scale: f32,
    viewport: [f32; 2],
) -> usize {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return 0;
    }
    let before = rect_instances.len();
    let horizontal = (gradient.angle_deg.rem_euclid(180.0) - 90.0).abs() < 45.0;
    let bands = 16usize;
    for i in 0..bands {
        let t = i as f32 / (bands - 1) as f32;
        let lerp = |a: u8, b: u8| -> u8 {
            (f32::from(a) + (f32::from(b) - f32::from(a)) * t)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        let band_color = Color::rgba(
            lerp(gradient.start.r, gradient.end.r),
            lerp(gradient.start.g, gradient.end.g),
            lerp(gradient.start.b, gradient.end.b),
            lerp(gradient.start.a, gradient.end.a),
        );
        let (bx, by, bw, bh) = if horizontal {
            let w = rect.width / bands as f32;
            (rect.x + w * i as f32, rect.y, w + 0.5, rect.height)
        } else {
            let h = rect.height / bands as f32;
            (rect.x, rect.y + h * i as f32, rect.width, h + 0.5)
        };
        let radius = if i == 0 || i + 1 == bands {
            corner_radius.max(0.0) * scale
        } else {
            0.0
        };
        rect_instances.push(RectInstance {
            rect: [bx * scale, by * scale, bw * scale, bh * scale],
            fill_color: color_to_f32(band_color),
            border_color: [0.0, 0.0, 0.0, 0.0],
            params: [radius, 0.0, viewport[0], viewport[1]],
        });
    }
    rect_instances.len() - before
}
