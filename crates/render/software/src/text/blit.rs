//! Dual-channel CPU glyph blitters onto premultiplied `tiny_skia::Pixmap`:
//! - `blit_mask_r8`: tints `R8` coverage masks by foreground `Color`.
//! - `blit_color_rgba8`: preserves native `RGBA8` emoji/symbol colors without tinting.

use ironside_core::style::Color;
use tiny_skia::{BlendMode, FilterQuality, Mask, Pixmap, PixmapPaint, Transform as SkTransform};

pub(super) fn is_pure_scale_translate(t: SkTransform, scale: f32) -> bool {
    (t.sx - scale).abs() <= 1e-5
        && (t.sy - scale).abs() <= 1e-5
        && t.kx.abs() <= 1e-5
        && t.ky.abs() <= 1e-5
}

#[allow(clippy::too_many_arguments)]
pub(super) fn glyph_affine_transform(
    transform: SkTransform,
    scale: f32,
    bounds_x: f32,
    bounds_y: f32,
    rel_x_px: f32,
    rel_y_px: f32,
    left: i32,
    top: i32,
) -> SkTransform {
    let inv_scale = 1.0 / scale.max(1e-4);
    let gx_logical = bounds_x + (rel_x_px + left as f32) * inv_scale;
    let gy_logical = bounds_y + (rel_y_px - top as f32) * inv_scale;
    transform.pre_concat(SkTransform::from_row(
        inv_scale, 0.0, 0.0, inv_scale, gx_logical, gy_logical,
    ))
}

/// Blits an `R8` coverage glyph through an arbitrary 2D affine `tiny-skia` transform.
#[allow(clippy::too_many_arguments)]
pub(super) fn blit_mask_r8_transformed(
    pixmap: &mut Pixmap,
    gw: u32,
    gh: u32,
    alpha_r8: &[u8],
    color: Color,
    alpha_scale: f32,
    glyph_xform: SkTransform,
    mask: Option<&Mask>,
) {
    if gw == 0 || gh == 0 || alpha_scale <= 0.0 {
        return;
    }
    let Some(mut src) = Pixmap::new(gw, gh) else {
        return;
    };
    let dst = src.data_mut();
    let count = (gw as usize)
        .saturating_mul(gh as usize)
        .min(alpha_r8.len());
    for (i, &cov) in alpha_r8.iter().enumerate().take(count) {
        let a_f = (f32::from(cov) / 255.0) * alpha_scale;
        let a = (a_f * 255.0).round().clamp(0.0, 255.0) as u8;
        if a == 0 {
            continue;
        }
        let off = i * 4;
        dst[off] = ((f32::from(color.r) * a_f).round().clamp(0.0, 255.0) as u8).min(a);
        dst[off + 1] = ((f32::from(color.g) * a_f).round().clamp(0.0, 255.0) as u8).min(a);
        dst[off + 2] = ((f32::from(color.b) * a_f).round().clamp(0.0, 255.0) as u8).min(a);
        dst[off + 3] = a;
    }
    let paint = PixmapPaint {
        opacity: 1.0,
        blend_mode: BlendMode::SourceOver,
        quality: FilterQuality::Bilinear,
    };
    pixmap.draw_pixmap(0, 0, src.as_ref(), &paint, glyph_xform, mask);
}

/// Blits an `RGBA8` full-color glyph through an arbitrary 2D affine `tiny-skia` transform.
#[allow(clippy::too_many_arguments)]
pub(super) fn blit_color_rgba8_transformed(
    pixmap: &mut Pixmap,
    gw: u32,
    gh: u32,
    rgba8: &[u8],
    alpha_scale: f32,
    glyph_xform: SkTransform,
    mask: Option<&Mask>,
) {
    if gw == 0 || gh == 0 || alpha_scale <= 0.0 {
        return;
    }
    let Some(mut src) = Pixmap::new(gw, gh) else {
        return;
    };
    let dst = src.data_mut();
    let count = (gw as usize)
        .saturating_mul(gh as usize)
        .min(rgba8.len() / 4);
    for i in 0..count {
        let off = i * 4;
        let a_f = (f32::from(rgba8[off + 3]) / 255.0) * alpha_scale;
        let a = (a_f * 255.0).round().clamp(0.0, 255.0) as u8;
        if a == 0 {
            continue;
        }
        dst[off] = ((f32::from(rgba8[off]) * a_f).round().clamp(0.0, 255.0) as u8).min(a);
        dst[off + 1] = ((f32::from(rgba8[off + 1]) * a_f).round().clamp(0.0, 255.0) as u8).min(a);
        dst[off + 2] = ((f32::from(rgba8[off + 2]) * a_f).round().clamp(0.0, 255.0) as u8).min(a);
        dst[off + 3] = a;
    }
    let paint = PixmapPaint {
        opacity: 1.0,
        blend_mode: BlendMode::SourceOver,
        quality: FilterQuality::Bilinear,
    };
    pixmap.draw_pixmap(0, 0, src.as_ref(), &paint, glyph_xform, mask);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn blit_mask_r8(
    pixmap: &mut Pixmap,
    gx: i32,
    gy: i32,
    gw: u32,
    gh: u32,
    alpha_r8: &[u8],
    color: Color,
    alpha_scale: f32,
    mask: Option<&Mask>,
) {
    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let mask_bytes = mask.map(Mask::data);
    let dst = pixmap.data_mut();

    for row in 0..gh as i32 {
        let py = gy + row;
        if py < 0 || py >= ph {
            continue;
        }
        for col in 0..gw as i32 {
            let px = gx + col;
            if px < 0 || px >= pw {
                continue;
            }
            let src_idx = (row as usize) * (gw as usize) + (col as usize);
            let cov = f32::from(*alpha_r8.get(src_idx).unwrap_or(&0)) / 255.0;
            blend_over_premul(
                dst,
                mask_bytes,
                pw,
                px,
                py,
                color.r,
                color.g,
                color.b,
                cov * alpha_scale,
            );
        }
    }
}

/// Blits an `RGBA8` full-color glyph directly in native colors (never foreground-tinted).
#[allow(clippy::too_many_arguments)]
pub(super) fn blit_color_rgba8(
    pixmap: &mut Pixmap,
    gx: i32,
    gy: i32,
    gw: u32,
    gh: u32,
    rgba8: &[u8],
    alpha_scale: f32,
    mask: Option<&Mask>,
) {
    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let mask_bytes = mask.map(Mask::data);
    let dst = pixmap.data_mut();

    for row in 0..gh as i32 {
        let py = gy + row;
        if py < 0 || py >= ph {
            continue;
        }
        for col in 0..gw as i32 {
            let px = gx + col;
            if px < 0 || px >= pw {
                continue;
            }
            let base = ((row as usize) * (gw as usize) + (col as usize)) * 4;
            let r = *rgba8.get(base).unwrap_or(&0);
            let g = *rgba8.get(base + 1).unwrap_or(&0);
            let b = *rgba8.get(base + 2).unwrap_or(&0);
            let a = f32::from(*rgba8.get(base + 3).unwrap_or(&0)) / 255.0;
            blend_over_premul(dst, mask_bytes, pw, px, py, r, g, b, a * alpha_scale);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn blend_over_premul(
    dst: &mut [u8],
    mask_bytes: Option<&[u8]>,
    pw: i32,
    px: i32,
    py: i32,
    sr: u8,
    sg: u8,
    sb: u8,
    sa: f32,
) {
    if sa <= 0.0 {
        return;
    }
    let dst_pixel_idx = (py as usize) * (pw as usize) + (px as usize);
    let clip_cov = mask_bytes
        .and_then(|m| m.get(dst_pixel_idx).copied())
        .map_or(1.0, |v| f32::from(v) / 255.0);
    let a = (sa * clip_cov).clamp(0.0, 1.0);
    if a <= 0.0 {
        return;
    }
    let off = dst_pixel_idx * 4;
    let inv = 1.0 - a;
    dst[off] = (f32::from(sr) * a + f32::from(dst[off]) * inv)
        .round()
        .clamp(0.0, 255.0) as u8;
    dst[off + 1] = (f32::from(sg) * a + f32::from(dst[off + 1]) * inv)
        .round()
        .clamp(0.0, 255.0) as u8;
    dst[off + 2] = (f32::from(sb) * a + f32::from(dst[off + 2]) * inv)
        .round()
        .clamp(0.0, 255.0) as u8;
    dst[off + 3] = (255.0 * a + f32::from(dst[off + 3]) * inv)
        .round()
        .clamp(0.0, 255.0) as u8;
}
