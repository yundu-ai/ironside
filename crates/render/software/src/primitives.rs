//! Software rasterization of rectangles, borders, gradients, shadows, and bitmaps via `tiny-skia`.

use ironside_core::geometry::{Point, Rect};
use ironside_core::style::{Border, BorderStyle, BoxShadow, Color, CornerRadii};
use tiny_skia::{
    FillRule, FilterQuality, GradientStop as SkStop, LinearGradient, Mask, Paint, Pixmap,
    PixmapPaint, Point as SkPoint, RadialGradient, SpreadMode, Stroke, StrokeDash,
    Transform as SkTransform,
};

use crate::clip_layer::{build_rounded_rect_path, to_skia_color};

/// Renders a solid filled rounded rectangle with optional border.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_rectangle(
    pixmap: &mut Pixmap,
    rect: Rect<f32>,
    color: Color,
    radii: CornerRadii,
    border: Option<Border>,
    opacity: f32,
    transform: SkTransform,
    mask: Option<&Mask>,
) {
    let Some(path) = build_rounded_rect_path(rect, radii) else {
        return;
    };
    if color.a > 0 {
        let mut paint = Paint::default();
        paint.set_color(to_skia_color(color, opacity));
        paint.anti_alias = true;
        pixmap.fill_path(&path, &paint, FillRule::Winding, transform, mask);
    }
    if let Some(b) = border
        && b.width > 0.0
        && b.color.a > 0
    {
        draw_border(pixmap, rect, radii, b, opacity, transform, mask);
    }
}

fn draw_border(
    pixmap: &mut Pixmap,
    rect: Rect<f32>,
    radii: CornerRadii,
    border: Border,
    opacity: f32,
    transform: SkTransform,
    mask: Option<&Mask>,
) {
    let mut paint = Paint::default();
    paint.set_color(to_skia_color(border.color, opacity));
    paint.anti_alias = true;

    let inset = border.width * 0.5;
    let inner = Rect::new(
        rect.x + inset,
        rect.y + inset,
        (rect.width - border.width).max(0.5),
        (rect.height - border.width).max(0.5),
    );
    let adj_radii = CornerRadii {
        top_left: (radii.top_left - inset).max(0.0),
        top_right: (radii.top_right - inset).max(0.0),
        bottom_right: (radii.bottom_right - inset).max(0.0),
        bottom_left: (radii.bottom_left - inset).max(0.0),
    };
    let Some(path) = build_rounded_rect_path(inner, adj_radii) else {
        return;
    };

    let mut stroke = Stroke {
        width: border.width,
        ..Stroke::default()
    };
    match border.style {
        BorderStyle::Dashed => {
            stroke.dash = StrokeDash::new(vec![border.width * 3.0, border.width * 2.0], 0.0);
        }
        BorderStyle::Dotted => {
            stroke.dash = StrokeDash::new(vec![border.width, border.width * 1.5], 0.0);
        }
        BorderStyle::Double if border.width >= 3.0 => {
            let line_w = (border.width / 3.0).max(1.0);
            stroke.width = line_w;
            pixmap.stroke_path(&path, &paint, &stroke, transform, mask);
            let inner2 = Rect::new(
                rect.x + border.width - line_w * 0.5,
                rect.y + border.width - line_w * 0.5,
                (rect.width - border.width * 2.0 + line_w).max(0.5),
                (rect.height - border.width * 2.0 + line_w).max(0.5),
            );
            if let Some(p2) = build_rounded_rect_path(inner2, adj_radii) {
                pixmap.stroke_path(&p2, &paint, &stroke, transform, mask);
            }
            return;
        }
        _ => {}
    }
    pixmap.stroke_path(&path, &paint, &stroke, transform, mask);
}

/// Renders a linear gradient filled rounded rectangle.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_linear_gradient(
    pixmap: &mut Pixmap,
    rect: Rect<f32>,
    start_color: Color,
    end_color: Color,
    extra_stops: Option<&[(f32, Color)]>,
    angle_deg: f32,
    radii: CornerRadii,
    opacity: f32,
    transform: SkTransform,
    mask: Option<&Mask>,
) {
    let Some(path) = build_rounded_rect_path(rect, radii) else {
        return;
    };
    let rad = (angle_deg - 90.0).to_radians();
    let dx = rad.cos();
    let dy = rad.sin();
    let cx = rect.x + rect.width * 0.5;
    let cy = rect.y + rect.height * 0.5;
    let half_len = (rect.width * dx.abs() + rect.height * dy.abs()) * 0.5;
    let p0 = SkPoint::from_xy(cx - dx * half_len, cy - dy * half_len);
    let p1 = SkPoint::from_xy(cx + dx * half_len, cy + dy * half_len);

    let stops = build_gradient_stops(start_color, end_color, extra_stops, opacity);
    let Some(shader) = LinearGradient::new(p0, p1, stops, SpreadMode::Pad, SkTransform::identity())
    else {
        return;
    };
    let paint = Paint {
        shader,
        anti_alias: true,
        ..Paint::default()
    };
    pixmap.fill_path(&path, &paint, FillRule::Winding, transform, mask);
}

/// Renders a radial gradient filled rounded rectangle.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_radial_gradient(
    pixmap: &mut Pixmap,
    rect: Rect<f32>,
    center: Point<f32>,
    radius: f32,
    inner_color: Color,
    outer_color: Color,
    extra_stops: Option<&[(f32, Color)]>,
    radii: CornerRadii,
    opacity: f32,
    transform: SkTransform,
    mask: Option<&Mask>,
) {
    let Some(path) = build_rounded_rect_path(rect, radii) else {
        return;
    };
    let cx = rect.x + rect.width * center.x;
    let cy = rect.y + rect.height * center.y;
    let r = (rect.width.max(rect.height) * radius.max(0.01)).max(1.0);
    let c = SkPoint::from_xy(cx, cy);
    let stops = build_gradient_stops(inner_color, outer_color, extra_stops, opacity);
    let Some(shader) =
        RadialGradient::new(c, c, r, stops, SpreadMode::Pad, SkTransform::identity())
    else {
        return;
    };
    let paint = Paint {
        shader,
        anti_alias: true,
        ..Paint::default()
    };
    pixmap.fill_path(&path, &paint, FillRule::Winding, transform, mask);
}

fn build_gradient_stops(
    start: Color,
    end: Color,
    extra: Option<&[(f32, Color)]>,
    opacity: f32,
) -> Vec<SkStop> {
    if let Some(stops) = extra
        && stops.len() >= 2
    {
        return stops
            .iter()
            .map(|&(offset, color)| {
                SkStop::new(offset.clamp(0.0, 1.0), to_skia_color(color, opacity))
            })
            .collect();
    }
    vec![
        SkStop::new(0.0, to_skia_color(start, opacity)),
        SkStop::new(1.0, to_skia_color(end, opacity)),
    ]
}

/// Renders a multi-ring soft approximation of an outer drop shadow.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_box_shadow(
    pixmap: &mut Pixmap,
    rect: Rect<f32>,
    radii: CornerRadii,
    shadow: BoxShadow,
    opacity: f32,
    transform: SkTransform,
    mask: Option<&Mask>,
) {
    if shadow.color.a == 0 {
        return;
    }
    let steps: u32 = if shadow.blur_radius > 1.0 { 4 } else { 1 };
    for step in (0..steps).rev() {
        let frac = (step as f32 + 1.0) / (steps as f32);
        let expand = shadow.spread_radius + shadow.blur_radius * frac;
        let r = Rect::new(
            rect.x + shadow.offset_x - expand,
            rect.y + shadow.offset_y - expand,
            (rect.width + expand * 2.0).max(0.5),
            (rect.height + expand * 2.0).max(0.5),
        );
        let layer_alpha = opacity / (steps as f32 + 0.5);
        let adj_radii = CornerRadii {
            top_left: (radii.top_left + expand).max(0.0),
            top_right: (radii.top_right + expand).max(0.0),
            bottom_right: (radii.bottom_right + expand).max(0.0),
            bottom_left: (radii.bottom_left + expand).max(0.0),
        };
        if let Some(path) = build_rounded_rect_path(r, adj_radii) {
            let mut paint = Paint::default();
            paint.set_color(to_skia_color(shadow.color, layer_alpha));
            paint.anti_alias = true;
            pixmap.fill_path(&path, &paint, FillRule::Winding, transform, mask);
        }
    }
}

/// Renders an inset shadow clipped inside the rounded box bounds.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_inset_shadow(
    pixmap: &mut Pixmap,
    rect: Rect<f32>,
    radii: CornerRadii,
    shadow: BoxShadow,
    opacity: f32,
    transform: SkTransform,
    mask: Option<&Mask>,
) {
    if shadow.color.a == 0 {
        return;
    }
    let stroke_w = (shadow.blur_radius.max(1.0) + shadow.spread_radius.max(0.0))
        .min(rect.width.min(rect.height) * 0.5);
    let inset = stroke_w * 0.5;
    let inner = Rect::new(
        rect.x + inset + shadow.offset_x * 0.25,
        rect.y + inset + shadow.offset_y * 0.25,
        (rect.width - stroke_w).max(0.5),
        (rect.height - stroke_w).max(0.5),
    );
    if let Some(path) = build_rounded_rect_path(inner, radii) {
        let mut paint = Paint::default();
        paint.set_color(to_skia_color(shadow.color, opacity * 0.65));
        paint.anti_alias = true;
        let stroke = Stroke {
            width: stroke_w,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, transform, mask);
    }
}

/// Draws a premultiplied `tiny-skia::Pixmap` image into `dest_rect` with optional UV sub-rect.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_image(
    pixmap: &mut Pixmap,
    src: &Pixmap,
    dest_rect: Rect<f32>,
    uv_rect: Option<[f32; 4]>,
    opacity: f32,
    transform: SkTransform,
    mask: Option<&Mask>,
) {
    if dest_rect.width <= 0.0 || dest_rect.height <= 0.0 {
        return;
    }
    let [u0, v0, u1, v1] = uv_rect.unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let sw = src.width() as f32;
    let sh = src.height() as f32;
    let src_w = ((u1 - u0) * sw).max(1.0);
    let src_h = ((v1 - v0) * sh).max(1.0);
    let sx = dest_rect.width / src_w;
    let sy = dest_rect.height / src_h;
    let tx = dest_rect.x - u0 * sw * sx;
    let ty = dest_rect.y - v0 * sh * sy;
    let img_xform = transform.pre_concat(SkTransform::from_row(sx, 0.0, 0.0, sy, tx, ty));

    let paint = PixmapPaint {
        opacity: opacity.clamp(0.0, 1.0),
        blend_mode: tiny_skia::BlendMode::SourceOver,
        quality: FilterQuality::Bilinear,
    };
    // Clip strictly to `dest_rect` if a sub-UV crop is requested.
    if uv_rect.is_some() {
        let mut sub_mask = Mask::new(pixmap.width(), pixmap.height());
        if let Some(m) = sub_mask.as_mut() {
            if let Some(p) = build_rounded_rect_path(dest_rect, CornerRadii::uniform(0.0)) {
                m.fill_path(&p, FillRule::Winding, true, transform);
            }
            if let Some(parent) = mask {
                for (d, &s) in m.data_mut().iter_mut().zip(parent.data().iter()) {
                    *d = ((u16::from(*d) * u16::from(s) + 127) / 255) as u8;
                }
            }
            pixmap.draw_pixmap(0, 0, src.as_ref(), &paint, img_xform, Some(m));
            return;
        }
    }
    pixmap.draw_pixmap(0, 0, src.as_ref(), &paint, img_xform, mask);
}
