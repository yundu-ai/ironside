#![allow(dead_code)]
//! Linux `DMA-BUF` descriptor validation and explicit CPU upload fallback status (ADR-0031,
//! ADR-0053).
//!
//! **Status: `ExplicitUploadFallback` (not `VerifiedZeroCopy`).**
//!
//! This module validates POSIX `DMA-BUF` file descriptors, DRM FourCC formats, plane strides, and
//! required Vulkan extension names, and always reports an explicit
//! [`super::ExternalTextureFallbackReason`] rather than silently returning `None` or claiming
//! zero-copy HAL import is wired.
//!
//! Promoting Linux `DMA-BUF` to [`super::ExternalTextureZeroCopyTier::VerifiedZeroCopy`] requires
//! delivering all three ADR-0053 gates together:
//! 1. Real `VK_EXT_external_memory_dma_buf` + `VK_KHR_external_memory_fd` native handle import
//!    into `wgpu-hal` Vulkan.
//! 2. Target-platform Linux GPU sampling pixel readback tests (single-plane RGBA/BGRA and/or
//!    bi-planar NV12/P010).
//! 3. Exact-once [`super::ExternalTextureReleaseGuard`] release verification across GPU submission.

use std::ffi::CStr;

use ironside_core::types::Error;

use super::external::{ExternalTextureFallbackReason, ExternalTexturePlatform};
use super::yuv::YuvFrameDescriptor;

/// DRM FourCC `'AR24'` (`DRM_FORMAT_ARGB8888`, little-endian BGRA8888 in memory).
pub const DRM_FORMAT_ARGB8888: u32 = u32::from_le_bytes(*b"AR24");
/// DRM FourCC `'AB24'` (`DRM_FORMAT_ABGR8888`, little-endian RGBA8888 in memory).
pub const DRM_FORMAT_ABGR8888: u32 = u32::from_le_bytes(*b"AB24");
/// DRM FourCC `'XR24'` (`DRM_FORMAT_XRGB8888`, opaque BGRA8888).
pub const DRM_FORMAT_XRGB8888: u32 = u32::from_le_bytes(*b"XR24");
/// DRM FourCC `'NV12'` (`DRM_FORMAT_NV12`, bi-planar 8-bit 4:2:0 YUV).
pub const DRM_FORMAT_NV12: u32 = u32::from_le_bytes(*b"NV12");
/// DRM FourCC `'P010'` (`DRM_FORMAT_P010`, bi-planar 10-bit 4:2:0 HDR YUV).
pub const DRM_FORMAT_P010: u32 = u32::from_le_bytes(*b"P010");

/// Required Vulkan device extension for DMA-BUF external memory import.
pub const VK_EXT_EXTERNAL_MEMORY_DMA_BUF_NAME: &CStr = c"VK_EXT_external_memory_dma_buf";
/// Required Vulkan device extension for POSIX file descriptor external memory import.
pub const VK_KHR_EXTERNAL_MEMORY_FD_NAME: &CStr = c"VK_KHR_external_memory_fd";

/// Per-plane metadata for a Linux `DMA-BUF` surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmaBufPlaneDescriptor {
    pub fd: i32,
    pub offset: u32,
    pub stride: u32,
}

/// Validated metadata describing a single-plane or bi-planar Linux `DMA-BUF` buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DmaBufDescriptor {
    pub width: u32,
    pub height: u32,
    pub drm_fourcc: u32,
    pub modifier: u64,
    pub planes: Vec<DmaBufPlaneDescriptor>,
}

/// Validates a raw `u64` handle encoding a POSIX `DMA-BUF` file descriptor.
///
/// Rejects `0` (stdin / unbound handle) and values outside `1..=i32::MAX`.
pub fn validate_dmabuf_fd(native_handle: u64) -> Option<i32> {
    if native_handle == 0 || native_handle > i32::MAX as u64 {
        return None;
    }
    Some(native_handle as i32)
}

/// Validates a [`DmaBufDescriptor`] for RGBA/BGRA or bi-planar NV12/P010 metadata integrity.
pub fn validate_dmabuf_descriptor(desc: &DmaBufDescriptor) -> Result<(), Error> {
    if desc.width == 0 || desc.height == 0 {
        return Err(Error::RenderError(format!(
            "invalid DMA-BUF dimensions: {}x{}",
            desc.width, desc.height
        )));
    }
    let min_planes: usize = match desc.drm_fourcc {
        DRM_FORMAT_ARGB8888 | DRM_FORMAT_ABGR8888 | DRM_FORMAT_XRGB8888 => 1,
        DRM_FORMAT_NV12 | DRM_FORMAT_P010 => 2,
        other => {
            return Err(Error::RenderError(format!(
                "unsupported DMA-BUF DRM FourCC: 0x{other:08x}"
            )));
        }
    };
    if desc.planes.len() < min_planes {
        return Err(Error::RenderError(format!(
            "DMA-BUF format 0x{:08x} requires at least {min_planes} planes, got {}",
            desc.drm_fourcc,
            desc.planes.len()
        )));
    }

    for (idx, plane) in desc.planes.iter().take(min_planes).enumerate() {
        if plane.fd <= 0 {
            return Err(Error::RenderError(format!(
                "invalid DMA-BUF plane {idx} file descriptor: {}",
                plane.fd
            )));
        }
        let min_stride = min_plane_stride(desc.drm_fourcc, desc.width, idx)?;
        if plane.stride < min_stride {
            return Err(Error::RenderError(format!(
                "DMA-BUF plane {idx} stride {} smaller than minimum row bytes {min_stride}",
                plane.stride
            )));
        }
    }
    Ok(())
}

fn min_plane_stride(drm_fourcc: u32, width: u32, plane_idx: usize) -> Result<u32, Error> {
    let bytes = match (drm_fourcc, plane_idx) {
        (DRM_FORMAT_ARGB8888 | DRM_FORMAT_ABGR8888 | DRM_FORMAT_XRGB8888, 0) => {
            width.checked_mul(4)
        }
        (DRM_FORMAT_NV12, 0) => Some(width),
        (DRM_FORMAT_NV12, 1) => width.div_ceil(2).checked_mul(2),
        (DRM_FORMAT_P010, 0) => width.checked_mul(2),
        (DRM_FORMAT_P010, 1) => width.div_ceil(2).checked_mul(4),
        _ => None,
    };
    bytes.ok_or_else(|| Error::RenderError("DMA-BUF plane stride overflow".into()))
}

/// Returns `true` when the Vulkan device enables both `VK_EXT_external_memory_dma_buf` and
/// `VK_KHR_external_memory_fd`.
pub fn has_dmabuf_vulkan_extensions(enabled_extensions: &[&CStr]) -> bool {
    let has_dmabuf = enabled_extensions.contains(&VK_EXT_EXTERNAL_MEMORY_DMA_BUF_NAME);
    let has_fd = enabled_extensions.contains(&VK_KHR_EXTERNAL_MEMORY_FD_NAME);
    has_dmabuf && has_fd
}

/// Evaluates an incoming Linux `DMA-BUF` RGBA/BGRA handle and returns the explicit upload
/// fallback reason (never silently returns `None`).
///
/// Linux `DMA-BUF` is currently in [`super::ExternalTextureZeroCopyTier::ExplicitUploadFallback`]
/// per ADR-0053 until real Vulkan external-memory import, Linux pixel readback, and exact-once
/// release verification are all delivered.
pub(crate) fn evaluate_dmabuf_rgba_fallback(
    native_handle: u64,
    width: u32,
    height: u32,
) -> ExternalTextureFallbackReason {
    if width == 0 || height == 0 || validate_dmabuf_fd(native_handle).is_none() {
        return ExternalTextureFallbackReason::InvalidNativeHandle(
            ExternalTexturePlatform::LinuxDmaBuf,
        );
    }
    ExternalTextureFallbackReason::PlatformUploadFallbackOnly(ExternalTexturePlatform::LinuxDmaBuf)
}

/// Evaluates an incoming Linux `DMA-BUF` bi-planar YUV (`NV12` / `P010`) handle and returns the
/// explicit upload fallback reason (never silently returns `None`).
pub(crate) fn evaluate_dmabuf_yuv_fallback(
    native_handle: u64,
    desc: YuvFrameDescriptor,
) -> ExternalTextureFallbackReason {
    if desc.width == 0 || desc.height == 0 || validate_dmabuf_fd(native_handle).is_none() {
        return ExternalTextureFallbackReason::InvalidNativeHandle(
            ExternalTexturePlatform::LinuxDmaBuf,
        );
    }
    ExternalTextureFallbackReason::PlatformUploadFallbackOnly(ExternalTexturePlatform::LinuxDmaBuf)
}
