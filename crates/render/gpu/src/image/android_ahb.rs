#![allow(dead_code)]
//! Android `AHardwareBuffer` descriptor validation and explicit CPU upload fallback status
//! (ADR-0031, ADR-0053).
//!
//! **Status: `ExplicitUploadFallback` (not `VerifiedZeroCopy`).**
//!
//! This module validates `AHardwareBuffer*` pointer alignment, buffer dimensions, pixel format,
//! GPU sampled usage bits, and Vulkan extension names, and always reports an explicit
//! [`super::ExternalTextureFallbackReason`] rather than silently returning `None` or claiming
//! zero-copy HAL import is wired.
//!
//! Promoting Android `AHardwareBuffer` to [`super::ExternalTextureZeroCopyTier::VerifiedZeroCopy`]
//! requires delivering all three ADR-0053 gates together:
//! 1. Real `VK_ANDROID_external_memory_android_hardware_buffer` native handle import into
//!    `wgpu-hal` Vulkan.
//! 2. Target-platform Android GPU sampling pixel readback tests (single-plane RGBA and/or
//!    bi-planar NV12/P010).
//! 3. Exact-once [`super::ExternalTextureReleaseGuard`] release verification across GPU submission.

use std::ffi::CStr;

use ironside_core::types::Error;

use super::external::{ExternalTextureFallbackReason, ExternalTexturePlatform};
use super::yuv::YuvFrameDescriptor;

/// `AHARDWAREBUFFER_USAGE_GPU_SAMPLED_IMAGE` (`1 << 8`) required for shader sampling.
pub const AHARDWAREBUFFER_USAGE_GPU_SAMPLED_IMAGE: u64 = 1 << 8;

/// Required Vulkan device extension for Android `AHardwareBuffer` external memory import.
pub const VK_ANDROID_EXTERNAL_MEMORY_AHB_NAME: &CStr =
    c"VK_ANDROID_external_memory_android_hardware_buffer";

/// Supported Android `AHardwareBuffer_Format` values for descriptor validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AhbFormat {
    /// `AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM`.
    Rgba8888,
    /// `AHARDWAREBUFFER_FORMAT_R8G8B8X8_UNORM`.
    Rgbx8888,
    /// `AHARDWAREBUFFER_FORMAT_Y8Cb8Cr8_420` (NV12 / 4:2:0 flexible YUV).
    Y8Cb8Cr8_420,
    /// `AHARDWAREBUFFER_FORMAT_YCbCr_P010` (10-bit HDR 4:2:0 YUV).
    YcbcrP010,
}

/// Validated metadata describing an Android `AHardwareBuffer` surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AhbDescriptor {
    pub ptr: u64,
    pub width: u32,
    pub height: u32,
    pub stride_pixels: u32,
    pub format: AhbFormat,
    pub usage: u64,
}

/// Validates a raw `AHardwareBuffer*` pointer encoded as `u64` (non-null and pointer-aligned).
pub fn validate_ahb_pointer(native_handle: u64) -> Option<u64> {
    let align = std::mem::align_of::<usize>() as u64;
    if native_handle == 0 || native_handle % align != 0 {
        return None;
    }
    Some(native_handle)
}

/// Validates an [`AhbDescriptor`] for alignment, stride, and GPU sampled usage flags.
pub fn validate_ahb_descriptor(desc: &AhbDescriptor) -> Result<(), Error> {
    if desc.width == 0 || desc.height == 0 {
        return Err(Error::RenderError(format!(
            "invalid AHardwareBuffer dimensions: {}x{}",
            desc.width, desc.height
        )));
    }
    validate_ahb_pointer(desc.ptr).ok_or_else(|| {
        Error::RenderError(format!(
            "invalid or unaligned AHardwareBuffer pointer: 0x{:x}",
            desc.ptr
        ))
    })?;
    if desc.stride_pixels < desc.width {
        return Err(Error::RenderError(format!(
            "AHardwareBuffer stride ({}) smaller than width ({})",
            desc.stride_pixels, desc.width
        )));
    }
    if (desc.usage & AHARDWAREBUFFER_USAGE_GPU_SAMPLED_IMAGE) == 0 {
        return Err(Error::RenderError(
            "AHardwareBuffer missing AHARDWAREBUFFER_USAGE_GPU_SAMPLED_IMAGE flag".into(),
        ));
    }
    Ok(())
}

/// Returns `true` when the Vulkan device enables `VK_ANDROID_external_memory_android_hardware_buffer`.
pub fn has_ahb_vulkan_extension(enabled_extensions: &[&CStr]) -> bool {
    enabled_extensions.contains(&VK_ANDROID_EXTERNAL_MEMORY_AHB_NAME)
}

/// Evaluates an incoming Android `AHardwareBuffer` RGBA handle and returns the explicit upload
/// fallback reason (never silently returns `None`).
///
/// Android `AHardwareBuffer` is currently in
/// [`super::ExternalTextureZeroCopyTier::ExplicitUploadFallback`] per ADR-0053 until real Vulkan
/// external-memory import, Android pixel readback, and exact-once release verification are all
/// delivered.
pub(crate) fn evaluate_ahb_rgba_fallback(
    native_handle: u64,
    width: u32,
    height: u32,
) -> ExternalTextureFallbackReason {
    if width == 0 || height == 0 || validate_ahb_pointer(native_handle).is_none() {
        return ExternalTextureFallbackReason::InvalidNativeHandle(
            ExternalTexturePlatform::AndroidHardwareBuffer,
        );
    }
    ExternalTextureFallbackReason::PlatformUploadFallbackOnly(
        ExternalTexturePlatform::AndroidHardwareBuffer,
    )
}

/// Evaluates an incoming Android `AHardwareBuffer` bi-planar YUV (`NV12` / `P010`) handle and
/// returns the explicit upload fallback reason (never silently returns `None`).
pub(crate) fn evaluate_ahb_yuv_fallback(
    native_handle: u64,
    desc: YuvFrameDescriptor,
) -> ExternalTextureFallbackReason {
    if desc.width == 0 || desc.height == 0 || validate_ahb_pointer(native_handle).is_none() {
        return ExternalTextureFallbackReason::InvalidNativeHandle(
            ExternalTexturePlatform::AndroidHardwareBuffer,
        );
    }
    ExternalTextureFallbackReason::PlatformUploadFallbackOnly(
        ExternalTexturePlatform::AndroidHardwareBuffer,
    )
}
