//! Rounded-rectangle path helpers, clip mask management, and offscreen opacity / blur layer stack
//! for [`crate::SoftwareRenderer`].

use ironside_core::geometry::{Rect, Transform};
use ironside_core::style::CornerRadii;
use tiny_skia::{
    Color as SkColor, FillRule, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint,
    Transform as SkTransform,
};

/// Builds a `tiny-skia` path for a rectangle with independent four-corner radii.
pub(crate) fn build_rounded_rect_path(rect: Rect<f32>, radii: CornerRadii) -> Option<Path> {
    if !rect.width.is_finite()
        || !rect.height.is_finite()
        || rect.width <= 0.0
        || rect.height <= 0.0
    {
        return None;
    }
    let max_r = (rect.width * 0.5).min(rect.height * 0.5);
    let tl = radii.top_left.clamp(0.0, max_r);
    let tr = radii.top_right.clamp(0.0, max_r);
    let br = radii.bottom_right.clamp(0.0, max_r);
    let bl = radii.bottom_left.clamp(0.0, max_r);

    let (x0, y0, x1, y1) = (rect.x, rect.y, rect.x + rect.width, rect.y + rect.height);
    const KAPPA: f32 = 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(x0 + tl, y0);
    pb.line_to(x1 - tr, y0);
    if tr > 0.0 {
        let k = tr * KAPPA;
        pb.cubic_to(x1 - tr + k, y0, x1, y0 + tr - k, x1, y0 + tr);
    }
    pb.line_to(x1, y1 - br);
    if br > 0.0 {
        let k = br * KAPPA;
        pb.cubic_to(x1, y1 - br + k, x1 - br + k, y1, x1 - br, y1);
    }
    pb.line_to(x0 + bl, y1);
    if bl > 0.0 {
        let k = bl * KAPPA;
        pb.cubic_to(x0 + bl - k, y1, x0, y1 - bl + k, x0, y1 - bl);
    }
    pb.line_to(x0, y0 + tl);
    if tl > 0.0 {
        let k = tl * KAPPA;
        pb.cubic_to(x0, y0 + tl - k, x0 + tl - k, y0, x0 + tl, y0);
    }
    pb.close();
    pb.finish()
}

/// Converts an Ironside 2D affine [`Transform`] into a `tiny-skia` transform.
pub(crate) fn to_skia_transform(t: Transform) -> SkTransform {
    SkTransform::from_row(t.a, t.b, t.c, t.d, t.e, t.f)
}

/// Converts an Ironside sRGB `Color` with optional `opacity` multiplier into a `tiny-skia` color.
pub(crate) fn to_skia_color(c: ironside_core::style::Color, opacity: f32) -> SkColor {
    let alpha = ((f32::from(c.a) / 255.0) * opacity.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    SkColor::from_rgba(
        f32::from(c.r) / 255.0,
        f32::from(c.g) / 255.0,
        f32::from(c.b) / 255.0,
        alpha,
    )
    .unwrap_or(SkColor::TRANSPARENT)
}

/// Converts a premultiplied `tiny-skia::Pixmap` to straight (unpremultiplied) RGBA8 pixels.
pub(crate) fn pixmap_to_straight_rgba(pixmap: &Pixmap) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixmap.data().len());
    for px in pixmap.pixels() {
        let a = px.alpha();
        if a == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            out.extend_from_slice(&[px.red(), px.green(), px.blue(), 255]);
        } else {
            let af = f32::from(a) / 255.0;
            let r = (f32::from(px.red()) / af).round().clamp(0.0, 255.0) as u8;
            let g = (f32::from(px.green()) / af).round().clamp(0.0, 255.0) as u8;
            let b = (f32::from(px.blue()) / af).round().clamp(0.0, 255.0) as u8;
            out.extend_from_slice(&[r, g, b, a]);
        }
    }
    out
}

/// Intersects `base_mask` with a new rounded-rect clip in physical pixel coordinates.
pub(crate) fn push_clip_mask(
    width: u32,
    height: u32,
    base_mask: Option<&Mask>,
    rect: Rect<f32>,
    radii: CornerRadii,
    transform: SkTransform,
) -> Option<Mask> {
    let mut mask = Mask::new(width, height)?;
    if let Some(path) = build_rounded_rect_path(rect, radii) {
        mask.fill_path(&path, FillRule::Winding, true, transform);
    }
    if let Some(parent) = base_mask {
        for (dst, &src) in mask.data_mut().iter_mut().zip(parent.data().iter()) {
            *dst = ((u16::from(*dst) * u16::from(src) + 127) / 255) as u8;
        }
    }
    Some(mask)
}

/// Offscreen layer frame pushed onto the software compositor stack.
pub(crate) struct OffscreenLayer {
    pub(crate) saved_pixmap: Pixmap,
    pub(crate) opacity: f32,
    pub(crate) clip_mask: Option<Mask>,
}

/// Applies a lightweight separable box blur inside `bounds` on `pixmap` for `backdrop_blur`.
pub(crate) fn apply_backdrop_blur_in_place(
    pixmap: &mut Pixmap,
    bounds: Rect<f32>,
    radius_logical: f32,
    scale: f32,
) {
    let radius = (radius_logical * scale * 0.5).round().clamp(1.0, 12.0) as usize;
    let w = pixmap.width() as usize;
    let h = pixmap.height() as usize;
    let x0 = (bounds.x * scale).floor().clamp(0.0, w as f32) as usize;
    let y0 = (bounds.y * scale).floor().clamp(0.0, h as f32) as usize;
    let x1 = ((bounds.x + bounds.width) * scale)
        .ceil()
        .clamp(0.0, w as f32) as usize;
    let y1 = ((bounds.y + bounds.height) * scale)
        .ceil()
        .clamp(0.0, h as f32) as usize;
    if x1 <= x0 || y1 <= y0 {
        return;
    }

    let src = pixmap.data().to_vec();
    let mut temp = src.clone();
    // Horizontal pass inside ROI
    for y in y0..y1 {
        for x in x0..x1 {
            let lo = x.saturating_sub(radius).max(x0);
            let hi = (x + radius + 1).min(x1);
            let count = (hi - lo) as u32;
            let mut acc = [0u32; 4];
            for sx in lo..hi {
                let idx = (y * w + sx) * 4;
                for c in 0..4 {
                    acc[c] += u32::from(src[idx + c]);
                }
            }
            let dst = (y * w + x) * 4;
            for c in 0..4 {
                temp[dst + c] = (acc[c] / count) as u8;
            }
        }
    }
    // Vertical pass inside ROI
    let dst_data = pixmap.data_mut();
    for y in y0..y1 {
        let lo = y.saturating_sub(radius).max(y0);
        let hi = (y + radius + 1).min(y1);
        let count = (hi - lo) as u32;
        for x in x0..x1 {
            let mut acc = [0u32; 4];
            for sy in lo..hi {
                let idx = (sy * w + x) * 4;
                for c in 0..4 {
                    acc[c] += u32::from(temp[idx + c]);
                }
            }
            let dst = (y * w + x) * 4;
            for c in 0..4 {
                dst_data[dst + c] = (acc[c] / count) as u8;
            }
        }
    }
}

/// Composites an offscreen layer pixmap onto `dst` with group `opacity` and active `mask`.
pub(crate) fn composite_layer(dst: &mut Pixmap, layer: &Pixmap, opacity: f32, mask: Option<&Mask>) {
    let paint = PixmapPaint {
        opacity: opacity.clamp(0.0, 1.0),
        blend_mode: tiny_skia::BlendMode::SourceOver,
        quality: tiny_skia::FilterQuality::Nearest,
    };
    dst.draw_pixmap(0, 0, layer.as_ref(), &paint, SkTransform::identity(), mask);
}

/// Helper for filling an axis-aligned rectangle with a solid paint.
pub(crate) fn fill_solid_rect(
    pixmap: &mut Pixmap,
    rect: Rect<f32>,
    color: SkColor,
    transform: SkTransform,
    mask: Option<&Mask>,
) {
    let Some(sk_rect) = tiny_skia::Rect::from_xywh(rect.x, rect.y, rect.width, rect.height) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    pixmap.fill_rect(sk_rect, &paint, transform, mask);
}
