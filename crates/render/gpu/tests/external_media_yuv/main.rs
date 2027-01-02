use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ironside_core::geometry::{Rect, Size};
use ironside_core::scene::{Clip, Color, DrawCall, ImageId, RenderScene};
use ironside_core::style::CornerRadii;
use ironside_render_gpu::{
    ExternalTextureFallbackReason, ExternalTextureHandle, ExternalTextureImportMode,
    ExternalTexturePlatform, ExternalTextureReleaseGuard, ExternalTextureZeroCopyTier, GpuRenderer,
    YuvColorRange, YuvColorSpace, YuvFrameDescriptor,
};

#[cfg(target_os = "macos")]
mod metal_iosurface;
mod part_1;
mod part_2;

fn srgb_u8_to_linear(v: u8) -> f32 {
    let c = f32::from(v) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb_u8(v: f32) -> u8 {
    let c = v.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

fn assert_rgba_near(actual: [u8; 4], expected: [u8; 4], tol: u8, label: &str) {
    for ch in 0..4 {
        assert!(
            actual[ch].abs_diff(expected[ch]) <= tol,
            "{label}: channel {ch} expected {expected:?} (±{tol}), got {actual:?}"
        );
    }
}

fn rgb_to_ycbcr_normalized(rgb: [u8; 3], color_space: YuvColorSpace) -> (f32, f32, f32) {
    let r = f32::from(rgb[0]) / 255.0;
    let g = f32::from(rgb[1]) / 255.0;
    let b = f32::from(rgb[2]) / 255.0;
    let (kr, kb) = match color_space {
        YuvColorSpace::Bt709 => (0.2126_f32, 0.0722_f32),
        YuvColorSpace::Bt2020 => (0.2627_f32, 0.0593_f32),
    };
    let kg = 1.0 - kr - kb;
    let y = kr * r + kg * g + kb * b;
    let cb = (b - y) / (2.0 * (1.0 - kb));
    let cr = (r - y) / (2.0 * (1.0 - kr));
    (y, cb, cr)
}

fn encode_solid_nv12(
    width: u32,
    height: u32,
    rgb: [u8; 3],
    color_space: YuvColorSpace,
    range: YuvColorRange,
) -> (Vec<u8>, Vec<u8>) {
    let (y, cb, cr) = rgb_to_ycbcr_normalized(rgb, color_space);
    let (y_u8, cb_u8, cr_u8) = match range {
        YuvColorRange::Limited => (
            (16.0 + 219.0 * y).round().clamp(0.0, 255.0) as u8,
            (128.0 + 224.0 * cb).round().clamp(0.0, 255.0) as u8,
            (128.0 + 224.0 * cr).round().clamp(0.0, 255.0) as u8,
        ),
        YuvColorRange::Full => (
            (255.0 * y).round().clamp(0.0, 255.0) as u8,
            (128.0 + 255.0 * cb).round().clamp(0.0, 255.0) as u8,
            (128.0 + 255.0 * cr).round().clamp(0.0, 255.0) as u8,
        ),
    };
    let y_plane = vec![y_u8; (width * height) as usize];
    let chroma_count = (width.div_ceil(2) * height.div_ceil(2)) as usize;
    let mut uv_plane = Vec::with_capacity(chroma_count * 2);
    for _ in 0..chroma_count {
        uv_plane.push(cb_u8);
        uv_plane.push(cr_u8);
    }
    (y_plane, uv_plane)
}

fn encode_solid_p010(
    width: u32,
    height: u32,
    rgb: [u8; 3],
    color_space: YuvColorSpace,
    range: YuvColorRange,
) -> (Vec<u8>, Vec<u8>) {
    let (y, cb, cr) = rgb_to_ycbcr_normalized(rgb, color_space);
    let (y10, cb10, cr10) = match range {
        YuvColorRange::Limited => (
            (64.0 + 876.0 * y).round().clamp(0.0, 1023.0) as u16,
            (512.0 + 896.0 * cb).round().clamp(0.0, 1023.0) as u16,
            (512.0 + 896.0 * cr).round().clamp(0.0, 1023.0) as u16,
        ),
        YuvColorRange::Full => (
            (1023.0 * y).round().clamp(0.0, 1023.0) as u16,
            (512.0 + 1023.0 * cb).round().clamp(0.0, 1023.0) as u16,
            (512.0 + 1023.0 * cr).round().clamp(0.0, 1023.0) as u16,
        ),
    };
    // Standard P010 stores 10-bit values MSB-aligned in little-endian u16 (`v << 6`).
    let y_word = (y10 << 6).to_le_bytes();
    let cb_word = (cb10 << 6).to_le_bytes();
    let cr_word = (cr10 << 6).to_le_bytes();

    let pixel_count = (width * height) as usize;
    let mut y_plane = Vec::with_capacity(pixel_count * 2);
    for _ in 0..pixel_count {
        y_plane.extend_from_slice(&y_word);
    }
    let chroma_count = (width.div_ceil(2) * height.div_ceil(2)) as usize;
    let mut uv_plane = Vec::with_capacity(chroma_count * 4);
    for _ in 0..chroma_count {
        uv_plane.extend_from_slice(&cb_word);
        uv_plane.extend_from_slice(&cr_word);
    }
    (y_plane, uv_plane)
}

fn solid_rgba(width: u32, height: u32, rgba: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::with_capacity((width * height * 4) as usize);
    for _ in 0..(width * height) {
        out.extend_from_slice(&rgba);
    }
    out
}
