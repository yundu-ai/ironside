//! Shared GPU glyph instance layout, subpixel quantization, and 2D affine text types.

use bytemuck::{Pod, Zeroable};
use cosmic_text::SubpixelBin;
use ironside_core::geometry::{Rect, Transform};

use super::AtlasPageRef;

/// Quantizes a horizontal glyph position into `(whole_px, subpixel_quarter_bin)`.
///
/// Below `2.0x` display scale, retains 4 quarter-pixel bins (`0..=3`, i.e. 1/4 logical px steps)
/// for crisp low-DPI text spacing; at `>= 2.0x` HiDPI scale, collapses to whole-pixel caching
/// (`bin == 0`) to conserve atlas memory (ADR-0036 §2).
pub fn quantize_horizontal_subpixel_quarter(x_px: f32, scale_factor: f32) -> (i32, u8) {
    if !x_px.is_finite() {
        return (0, 0);
    }
    if !scale_factor.is_finite() || scale_factor >= 2.0 {
        return (x_px.round() as i32, 0);
    }
    let quarters = (x_px * 4.0).round() as i64;
    let whole = quarters.div_euclid(4) as i32;
    let bin = quarters.rem_euclid(4) as u8;
    (whole, bin)
}

pub(super) fn quarter_bin_to_cosmic(bin: u8) -> SubpixelBin {
    match bin & 3 {
        0 => SubpixelBin::Zero,
        1 => SubpixelBin::One,
        2 => SubpixelBin::Two,
        _ => SubpixelBin::Three,
    }
}

/// Physical-pixel 2D affine matrix applied to glyph quads, span backgrounds, and decorations.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TextAffine {
    pub(crate) abcd: [f32; 4],
    pub(crate) tx_ty: [f32; 2],
}

impl TextAffine {
    pub(crate) const IDENTITY: Self = Self {
        abcd: [1.0, 0.0, 0.0, 1.0],
        tx_ty: [0.0, 0.0],
    };

    pub(crate) fn from_transform(t: Transform, scale: f32) -> Self {
        Self {
            abcd: [t.a, t.b, t.c, t.d],
            tx_ty: [t.e * scale, t.f * scale],
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct GlyphInstance {
    pub(crate) rect: [f32; 4],
    pub(crate) uv: [f32; 4],
    pub(crate) color: [f32; 4],
    pub(crate) params: [f32; 4], // viewport_w, viewport_h, tx_phys, ty_phys
    pub(crate) affine: [f32; 4], // 2x2 affine linear matrix: a, b, c, d
}

impl GlyphInstance {
    pub(crate) fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
            0 => Float32x4,
            1 => Float32x4,
            2 => Float32x4,
            3 => Float32x4,
            4 => Float32x4,
        ];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<GlyphInstance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &ATTRS,
        }
    }
}

/// Colored physical-pixel rectangle (span highlight background or underline/strikethrough bar).
#[derive(Debug, Clone, Copy)]
pub(crate) struct PreparedColoredRect {
    pub(crate) rect: Rect<f32>,
    pub(crate) color: [f32; 4],
    pub(crate) corner_radius: f32,
}

/// Output of text shaping & glyph rasterization: span backgrounds, page-tagged glyph quads, and
/// decoration bars (underline / strikethrough) in physical pixel coordinates.
#[derive(Default)]
pub(crate) struct PreparedText {
    pub(crate) backgrounds: Vec<PreparedColoredRect>,
    pub(crate) glyphs: Vec<(AtlasPageRef, GlyphInstance)>,
    pub(crate) decorations: Vec<PreparedColoredRect>,
}
