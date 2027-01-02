//! Dual-plane YUV (`NV12` / `P010`) frame metadata, instance vertex layout, and plane validation.

use bytemuck::{Pod, Zeroable};
use ironside_core::types::Error;

use super::super::external::ExternalTexturePlatform;

/// Semi-planar 4:2:0 YUV pixel format supported by the GPU media pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum YuvFormat {
    /// 8-bit 4:2:0 semi-planar (`Y` plane in `R8`, interleaved `UV` plane in `RG8`).
    Nv12,
    /// 10-bit 4:2:0 semi-planar with MSB-aligned little-endian 16-bit samples (`P010`).
    P010,
}

/// YCbCr color matrix standard for converting video frames to linear sRGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum YuvColorSpace {
    /// ITU-R BT.709 (HD / SDR standard).
    Bt709,
    /// ITU-R BT.2020 NCL (UHD / HDR10 standard).
    Bt2020,
}

/// Quantization range of YCbCr luma and chroma channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum YuvColorRange {
    /// Studio / video range (`[16..235]` / `[16..240]` in 8-bit; `[64..940]` / `[64..960]` in 10-bit).
    Limited,
    /// Full `[0..255]` (8-bit) or `[0..1023]` (10-bit) range.
    Full,
}

/// Metadata describing an uploaded or zero-copy imported dual-plane YUV video frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct YuvFrameDescriptor {
    pub width: u32,
    pub height: u32,
    pub format: YuvFormat,
    pub color_space: YuvColorSpace,
    pub color_range: YuvColorRange,
    pub platform: ExternalTexturePlatform,
}

impl YuvFrameDescriptor {
    /// Creates an `NV12` descriptor with [`ExternalTexturePlatform::HeadlessSimulated`].
    pub const fn nv12(
        width: u32,
        height: u32,
        color_space: YuvColorSpace,
        color_range: YuvColorRange,
    ) -> Self {
        Self {
            width,
            height,
            format: YuvFormat::Nv12,
            color_space,
            color_range,
            platform: ExternalTexturePlatform::HeadlessSimulated,
        }
    }

    /// Creates a `P010` descriptor with [`ExternalTexturePlatform::HeadlessSimulated`].
    pub const fn p010(
        width: u32,
        height: u32,
        color_space: YuvColorSpace,
        color_range: YuvColorRange,
    ) -> Self {
        Self {
            width,
            height,
            format: YuvFormat::P010,
            color_space,
            color_range,
            platform: ExternalTexturePlatform::HeadlessSimulated,
        }
    }

    /// Overrides the originating hardware platform metadata.
    pub const fn with_platform(mut self, platform: ExternalTexturePlatform) -> Self {
        self.platform = platform;
        self
    }

    /// Encodes `(format, color_space, color_range, 0.0)` for [`YuvInstance::yuv_mode`].
    pub(crate) const fn shader_mode(self) -> [f32; 4] {
        let fmt = match self.format {
            YuvFormat::Nv12 => 0.0,
            YuvFormat::P010 => 1.0,
        };
        let cs = match self.color_space {
            YuvColorSpace::Bt709 => 0.0,
            YuvColorSpace::Bt2020 => 1.0,
        };
        let range = match self.color_range {
            YuvColorRange::Limited => 0.0,
            YuvColorRange::Full => 1.0,
        };
        [fmt, cs, range, 0.0]
    }

    /// Returns `(chroma_w, chroma_h, total_bytes)` for cache accounting.
    pub(crate) fn byte_budget(self) -> usize {
        let chroma_w = self.width.div_ceil(2) as usize;
        let chroma_h = self.height.div_ceil(2) as usize;
        let (y_bpp, uv_bpp) = match self.format {
            YuvFormat::Nv12 => (1usize, 2usize),
            YuvFormat::P010 => (2usize, 4usize),
        };
        let y_bytes = (self.width as usize)
            .saturating_mul(self.height as usize)
            .saturating_mul(y_bpp);
        let uv_bytes = chroma_w.saturating_mul(chroma_h).saturating_mul(uv_bpp);
        y_bytes.saturating_add(uv_bytes)
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct YuvInstance {
    pub(crate) rect: [f32; 4],
    pub(crate) uv: [f32; 4],
    pub(crate) params: [f32; 4],
    pub(crate) yuv_mode: [f32; 4],
}

impl YuvInstance {
    pub(crate) fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
            0 => Float32x4,
            1 => Float32x4,
            2 => Float32x4,
            3 => Float32x4,
        ];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<YuvInstance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &ATTRS,
        }
    }
}

pub(crate) fn validate_yuv_planes(
    desc: YuvFrameDescriptor,
    y_plane: &[u8],
    uv_plane: &[u8],
) -> Result<(u32, u32, usize), Error> {
    if desc.width == 0 || desc.height == 0 {
        return Err(Error::RenderError(format!(
            "invalid YUV dimensions: {}x{}",
            desc.width, desc.height
        )));
    }
    let chroma_w = desc.width.div_ceil(2);
    let chroma_h = desc.height.div_ceil(2);
    let (y_bpp, uv_bpp) = match desc.format {
        YuvFormat::Nv12 => (1usize, 2usize),
        YuvFormat::P010 => (2usize, 4usize),
    };
    let expected_y = (desc.width as usize)
        .checked_mul(desc.height as usize)
        .and_then(|n| n.checked_mul(y_bpp));
    let expected_uv = (chroma_w as usize)
        .checked_mul(chroma_h as usize)
        .and_then(|n| n.checked_mul(uv_bpp));
    if expected_y != Some(y_plane.len()) {
        return Err(Error::RenderError(format!(
            "invalid {:?} Y plane length for {}x{}: expected {:?}, got {}",
            desc.format,
            desc.width,
            desc.height,
            expected_y,
            y_plane.len()
        )));
    }
    if expected_uv != Some(uv_plane.len()) {
        return Err(Error::RenderError(format!(
            "invalid {:?} UV plane length for {}x{} (chroma {}x{}): expected {:?}, got {}",
            desc.format,
            desc.width,
            desc.height,
            chroma_w,
            chroma_h,
            expected_uv,
            uv_plane.len()
        )));
    }
    Ok((chroma_w, chroma_h, y_plane.len() + uv_plane.len()))
}
