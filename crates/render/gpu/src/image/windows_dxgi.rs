#![allow(dead_code)]
//! Windows DXGI / D3D12 shared handle descriptor validation and explicit CPU upload fallback
//! status (ADR-0031, ADR-0053).
//!
//! **Status: `ExplicitUploadFallback` (not `VerifiedZeroCopy`).**
//!
//! This module validates Windows handle sentinels (`NULL`, `INVALID_HANDLE_VALUE`), pointer
//! alignment, and DXGI pixel formats, and always reports an explicit
//! [`super::ExternalTextureFallbackReason`] rather than silently returning `None` or claiming
//! zero-copy HAL import is wired.
//!
//! Promoting Windows DXGI to [`super::ExternalTextureZeroCopyTier::VerifiedZeroCopy`] requires
//! delivering all three ADR-0053 gates together:
//! 1. Real `ID3D12Device::OpenSharedHandle` + `wgpu-hal` DX12 native handle import.
//! 2. Target-platform Windows GPU sampling pixel readback tests (single-plane RGBA/BGRA and/or
//!    bi-planar NV12/P010).
//! 3. Exact-once [`super::ExternalTextureReleaseGuard`] release verification across GPU submission.

use ironside_core::types::Error;

use super::external::{ExternalTextureFallbackReason, ExternalTexturePlatform};
use super::yuv::YuvFrameDescriptor;

/// Windows `INVALID_HANDLE_VALUE` (`(HANDLE)-1`) on 64-bit targets.
pub const INVALID_HANDLE_VALUE_64: u64 = u64::MAX;
/// Windows `INVALID_HANDLE_VALUE` (`(HANDLE)-1`) zero-extended from 32-bit targets.
pub const INVALID_HANDLE_VALUE_32: u64 = u32::MAX as u64;

/// Classification of a Windows DXGI / D3D12 shared surface handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DxgiSharedHandleKind {
    /// Modern `CreateSharedHandle` NT `HANDLE` opened via `ID3D12Device::OpenSharedHandle`.
    NtHandle,
    /// Legacy D3D11 global shared handle (`D3D11_RESOURCE_MISC_SHARED`).
    LegacyGlobalHandle,
    /// Direct in-process COM `ID3D12Resource*` pointer.
    D3d12ResourcePtr,
}

/// Supported DXGI pixel formats for external surface descriptor validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DxgiFormat {
    /// `DXGI_FORMAT_B8G8R8A8_UNORM` / `_SRGB`.
    B8G8R8A8Unorm,
    /// `DXGI_FORMAT_R8G8B8A8_UNORM` / `_SRGB`.
    R8G8B8A8Unorm,
    /// `DXGI_FORMAT_NV12` (bi-planar 8-bit 4:2:0 YUV).
    Nv12,
    /// `DXGI_FORMAT_P010` (bi-planar 10-bit 4:2:0 HDR YUV).
    P010,
}

/// Validated metadata describing a Windows DXGI / D3D12 shared hardware surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DxgiSharedDescriptor {
    pub handle: u64,
    pub kind: DxgiSharedHandleKind,
    pub format: DxgiFormat,
    pub width: u32,
    pub height: u32,
}

/// Validates a raw Windows `HANDLE` or `ID3D12Resource*` encoded as `u64`.
///
/// Rejects `0` (`NULL`) and both 32-bit and 64-bit `INVALID_HANDLE_VALUE` sentinels.
pub fn validate_dxgi_handle(native_handle: u64) -> Option<u64> {
    if native_handle == 0
        || native_handle == INVALID_HANDLE_VALUE_64
        || native_handle == INVALID_HANDLE_VALUE_32
    {
        return None;
    }
    Some(native_handle)
}

/// Validates a [`DxgiSharedDescriptor`] for handle, alignment, and pixel-format integrity.
pub fn validate_dxgi_descriptor(desc: &DxgiSharedDescriptor) -> Result<(), Error> {
    if desc.width == 0 || desc.height == 0 {
        return Err(Error::RenderError(format!(
            "invalid DXGI shared surface dimensions: {}x{}",
            desc.width, desc.height
        )));
    }
    let handle = validate_dxgi_handle(desc.handle).ok_or_else(|| {
        Error::RenderError(format!(
            "invalid DXGI shared handle value: 0x{:x}",
            desc.handle
        ))
    })?;
    if desc.kind == DxgiSharedHandleKind::D3d12ResourcePtr {
        let align = std::mem::align_of::<usize>() as u64;
        if handle % align != 0 {
            return Err(Error::RenderError(format!(
                "unaligned ID3D12Resource pointer: 0x{handle:x}"
            )));
        }
    }
    if matches!(desc.format, DxgiFormat::Nv12 | DxgiFormat::P010)
        && (desc.width < 2 || desc.height < 2)
    {
        return Err(Error::RenderError(format!(
            "DXGI 4:2:0 YUV surface requires at least 2x2 dimensions, got {}x{}",
            desc.width, desc.height
        )));
    }
    Ok(())
}

/// Evaluates an incoming Windows DXGI/D3D12 RGBA/BGRA handle and returns the explicit upload
/// fallback reason (never silently returns `None`).
///
/// Windows DXGI is currently in [`super::ExternalTextureZeroCopyTier::ExplicitUploadFallback`]
/// per ADR-0053 until real DX12 shared-handle import, Windows pixel readback, and exact-once
/// release verification are all delivered.
pub(crate) fn evaluate_dxgi_rgba_fallback(
    native_handle: u64,
    width: u32,
    height: u32,
) -> ExternalTextureFallbackReason {
    if width == 0 || height == 0 || validate_dxgi_handle(native_handle).is_none() {
        return ExternalTextureFallbackReason::InvalidNativeHandle(
            ExternalTexturePlatform::WindowsDxgiShared,
        );
    }
    ExternalTextureFallbackReason::PlatformUploadFallbackOnly(
        ExternalTexturePlatform::WindowsDxgiShared,
    )
}

/// Evaluates an incoming Windows DXGI/D3D12 bi-planar YUV (`NV12` / `P010`) handle and returns
/// the explicit upload fallback reason (never silently returns `None`).
pub(crate) fn evaluate_dxgi_yuv_fallback(
    native_handle: u64,
    desc: YuvFrameDescriptor,
) -> ExternalTextureFallbackReason {
    if desc.width < 2 || desc.height < 2 || validate_dxgi_handle(native_handle).is_none() {
        return ExternalTextureFallbackReason::InvalidNativeHandle(
            ExternalTexturePlatform::WindowsDxgiShared,
        );
    }
    ExternalTextureFallbackReason::PlatformUploadFallbackOnly(
        ExternalTexturePlatform::WindowsDxgiShared,
    )
}
