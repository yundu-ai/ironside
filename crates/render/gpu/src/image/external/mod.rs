//! Platform-neutral external hardware texture tiers, explicit upload fallback reporting, and
//! exact-once GPU release guards (ADR-0031, ADR-0053).
//!
//! Public types intentionally expose zero `wgpu` or native OS pointer types. Empirical zero-copy
//! support is partitioned into two explicit tiers:
//! - [`ExternalTextureZeroCopyTier::VerifiedZeroCopy`]: macOS / iOS Metal `IOSurface` via
//!   `wgpu-hal` Metal, backed by real GPU pixel readback and exact-once release tests.
//! - [`ExternalTextureZeroCopyTier::ExplicitUploadFallback`]: Linux `DMA-BUF`, Windows DXGI,
//!   Android `AHardwareBuffer`, HarmonyOS `OH_NativeBuffer`, and `HeadlessSimulated`.

mod handle;
#[cfg(test)]
mod tests;
mod tier;

#[cfg(any(target_os = "macos", target_os = "ios"))]
use ironside_core::types::Error;

pub use handle::{ExternalTextureHandle, ExternalTextureReleaseGuard};
pub use tier::{
    ExternalTextureFallbackReason, ExternalTextureImportMode, ExternalTextureZeroCopyTier,
};

use super::yuv::YuvFrameDescriptor;

/// Native platform external hardware buffer transport backing an [`ExternalTextureHandle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExternalTexturePlatform {
    /// macOS / iOS VideoToolbox `IOSurface` (`CVPixelBuffer`) — [`ExternalTextureZeroCopyTier::VerifiedZeroCopy`].
    MacOsIosSurface,
    /// Windows Media Foundation / D3D11VA DXGI Shared Handle (`NT HANDLE`) — [`ExternalTextureZeroCopyTier::ExplicitUploadFallback`].
    WindowsDxgiShared,
    /// Linux VA-API / GStreamer `DMA-BUF` file descriptor — [`ExternalTextureZeroCopyTier::ExplicitUploadFallback`].
    LinuxDmaBuf,
    /// Android MediaCodec `AHardwareBuffer` — [`ExternalTextureZeroCopyTier::ExplicitUploadFallback`].
    AndroidHardwareBuffer,
    /// HarmonyOS AVCodec `OH_NativeBuffer` — [`ExternalTextureZeroCopyTier::ExplicitUploadFallback`].
    HarmonyOsNativeBuffer,
    /// Deterministic headless / simulated handle for offline tests and explicit CPU upload fallback.
    HeadlessSimulated,
}

impl ExternalTexturePlatform {
    /// Returns the primary hardware external texture transport for the current compile target.
    pub const fn current_native() -> Self {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            Self::MacOsIosSurface
        }
        #[cfg(target_os = "windows")]
        {
            Self::WindowsDxgiShared
        }
        #[cfg(target_os = "android")]
        {
            Self::AndroidHardwareBuffer
        }
        #[cfg(target_env = "ohos")]
        {
            Self::HarmonyOsNativeBuffer
        }
        #[cfg(all(
            target_os = "linux",
            not(any(target_os = "android", target_env = "ohos"))
        ))]
        {
            Self::LinuxDmaBuf
        }
        #[cfg(not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "windows",
            target_os = "android",
            target_env = "ohos",
            target_os = "linux"
        )))]
        {
            Self::HeadlessSimulated
        }
    }

    /// Returns the empirical hardware zero-copy tier for this platform transport (ADR-0053).
    ///
    /// Only [`Self::MacOsIosSurface`] is currently [`ExternalTextureZeroCopyTier::VerifiedZeroCopy`].
    /// Linux `DMA-BUF`, Windows DXGI, Android `AHardwareBuffer`, HarmonyOS `OH_NativeBuffer`, and
    /// `HeadlessSimulated` all report [`ExternalTextureZeroCopyTier::ExplicitUploadFallback`].
    pub const fn zero_copy_tier(self) -> ExternalTextureZeroCopyTier {
        match self {
            Self::MacOsIosSurface => ExternalTextureZeroCopyTier::VerifiedZeroCopy,
            Self::WindowsDxgiShared
            | Self::LinuxDmaBuf
            | Self::AndroidHardwareBuffer
            | Self::HarmonyOsNativeBuffer
            | Self::HeadlessSimulated => ExternalTextureZeroCopyTier::ExplicitUploadFallback,
        }
    }

    /// Returns `true` iff this transport is [`ExternalTextureZeroCopyTier::VerifiedZeroCopy`] and
    /// supported on the current compile target (`macos` or `ios`).
    pub const fn supports_verified_zero_copy_on_current_target(self) -> bool {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            matches!(self, Self::MacOsIosSurface)
        }
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        {
            let _ = self;
            false
        }
    }

    /// Returns the static fallback reason if this transport always requires explicit upload
    /// fallback on the current compile target, or `None` only when
    /// [`Self::supports_verified_zero_copy_on_current_target`] is `true`.
    pub const fn static_fallback_reason(self) -> Option<ExternalTextureFallbackReason> {
        match self {
            Self::HeadlessSimulated => Some(ExternalTextureFallbackReason::HeadlessSimulatedHandle),
            Self::WindowsDxgiShared
            | Self::LinuxDmaBuf
            | Self::AndroidHardwareBuffer
            | Self::HarmonyOsNativeBuffer => Some(
                ExternalTextureFallbackReason::PlatformUploadFallbackOnly(self),
            ),
            Self::MacOsIosSurface => {
                if self.supports_verified_zero_copy_on_current_target() {
                    None
                } else {
                    Some(ExternalTextureFallbackReason::PlatformMismatch {
                        handle_platform: Self::MacOsIosSurface,
                        host_platform: Self::current_native(),
                    })
                }
            }
        }
    }

    /// Allocates and fills a real Apple `IOSurface` (`'BGRA'`), returning its retained raw
    /// `IOSurfaceRef` as `u64`. Call [`Self::release_macos_iosurface`] exact-once (typically inside
    /// [`ExternalTextureReleaseGuard`]) to release the CoreFoundation reference.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub fn create_macos_iosurface_bgra8(
        width: u32,
        height: u32,
        bgra: &[u8],
    ) -> Result<u64, Error> {
        super::metal_iosurface::apple_iosurface::create_raw_bgra8(width, height, bgra)
    }

    /// Allocates and fills a real Apple `IOSurface` (`'RGBA'`), returning its retained raw
    /// `IOSurfaceRef` as `u64`.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub fn create_macos_iosurface_rgba8(
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<u64, Error> {
        super::metal_iosurface::apple_iosurface::create_raw_rgba8(width, height, rgba)
    }

    /// Allocates and fills a real bi-planar Apple `NV12` `IOSurface` (`'420v'` / `'420f'`).
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub fn create_macos_iosurface_nv12(
        width: u32,
        height: u32,
        full_range: bool,
        y_plane: &[u8],
        uv_plane: &[u8],
    ) -> Result<u64, Error> {
        super::metal_iosurface::apple_iosurface::create_raw_nv12(
            width, height, full_range, y_plane, uv_plane,
        )
    }

    /// Allocates and fills a real bi-planar Apple `P010` `IOSurface` (`'x420'` / `'xf20'`).
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub fn create_macos_iosurface_p010(
        width: u32,
        height: u32,
        full_range: bool,
        y_plane: &[u8],
        uv_plane: &[u8],
    ) -> Result<u64, Error> {
        super::metal_iosurface::apple_iosurface::create_raw_p010(
            width, height, full_range, y_plane, uv_plane,
        )
    }

    /// Releases a CoreFoundation-retained Apple `IOSurfaceRef` handle (`0` is a safe no-op).
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub fn release_macos_iosurface(native_handle: u64) {
        super::metal_iosurface::apple_iosurface::release_raw(native_handle);
    }
}

/// Attempts native RGBA/BGRA zero-copy `wgpu-hal` import on verified Apple Metal targets, or
/// returns `Err(reason)` with a structured [`ExternalTextureFallbackReason`] for explicit upload
/// fallback platforms (never silently returning `Option::None`).
pub(crate) fn attempt_zero_copy_rgba_hal(
    device: &wgpu::Device,
    platform: ExternalTexturePlatform,
    native_id: u64,
    width: u32,
    height: u32,
    use_srgb: bool,
) -> Result<wgpu::Texture, ExternalTextureFallbackReason> {
    if matches!(platform, ExternalTexturePlatform::HeadlessSimulated) {
        return Err(ExternalTextureFallbackReason::HeadlessSimulatedHandle);
    }
    if native_id == 0 {
        return Err(ExternalTextureFallbackReason::NullNativeHandle);
    }
    match platform {
        ExternalTexturePlatform::MacOsIosSurface => {
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            {
                super::metal_iosurface::import_rgba_or_bgra_iosurface(
                    device, native_id, width, height, use_srgb,
                )
            }
            #[cfg(not(any(target_os = "macos", target_os = "ios")))]
            {
                let _ = (device, width, height, use_srgb);
                Err(ExternalTextureFallbackReason::PlatformMismatch {
                    handle_platform: ExternalTexturePlatform::MacOsIosSurface,
                    host_platform: ExternalTexturePlatform::current_native(),
                })
            }
        }
        ExternalTexturePlatform::LinuxDmaBuf => {
            let _ = (device, use_srgb);
            Err(super::linux_dmabuf::evaluate_dmabuf_rgba_fallback(
                native_id, width, height,
            ))
        }
        ExternalTexturePlatform::WindowsDxgiShared => {
            let _ = (device, use_srgb);
            Err(super::windows_dxgi::evaluate_dxgi_rgba_fallback(
                native_id, width, height,
            ))
        }
        ExternalTexturePlatform::AndroidHardwareBuffer => {
            let _ = (device, use_srgb);
            Err(super::android_ahb::evaluate_ahb_rgba_fallback(
                native_id, width, height,
            ))
        }
        ExternalTexturePlatform::HarmonyOsNativeBuffer => {
            let _ = (device, use_srgb);
            Err(evaluate_harmonyos_native_buffer_fallback(
                native_id, width, height,
            ))
        }
        ExternalTexturePlatform::HeadlessSimulated => {
            Err(ExternalTextureFallbackReason::HeadlessSimulatedHandle)
        }
    }
}

/// Attempts native bi-planar YUV (`NV12` / `P010`) zero-copy `wgpu-hal` import on verified Apple
/// Metal targets, or returns `Err(reason)` with a structured [`ExternalTextureFallbackReason`]
/// for explicit upload fallback platforms (never silently returning `Option::None`).
pub(crate) fn attempt_zero_copy_yuv_hal(
    device: &wgpu::Device,
    platform: ExternalTexturePlatform,
    native_id: u64,
    descriptor: YuvFrameDescriptor,
) -> Result<(wgpu::Texture, wgpu::Texture), ExternalTextureFallbackReason> {
    if matches!(platform, ExternalTexturePlatform::HeadlessSimulated) {
        return Err(ExternalTextureFallbackReason::HeadlessSimulatedHandle);
    }
    if native_id == 0 {
        return Err(ExternalTextureFallbackReason::NullNativeHandle);
    }
    match platform {
        ExternalTexturePlatform::MacOsIosSurface => {
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            {
                super::metal_iosurface::import_yuv_iosurface(device, native_id, descriptor)
            }
            #[cfg(not(any(target_os = "macos", target_os = "ios")))]
            {
                let _ = (device, descriptor);
                Err(ExternalTextureFallbackReason::PlatformMismatch {
                    handle_platform: ExternalTexturePlatform::MacOsIosSurface,
                    host_platform: ExternalTexturePlatform::current_native(),
                })
            }
        }
        ExternalTexturePlatform::LinuxDmaBuf => {
            let _ = device;
            Err(super::linux_dmabuf::evaluate_dmabuf_yuv_fallback(
                native_id, descriptor,
            ))
        }
        ExternalTexturePlatform::WindowsDxgiShared => {
            let _ = device;
            Err(super::windows_dxgi::evaluate_dxgi_yuv_fallback(
                native_id, descriptor,
            ))
        }
        ExternalTexturePlatform::AndroidHardwareBuffer => {
            let _ = device;
            Err(super::android_ahb::evaluate_ahb_yuv_fallback(
                native_id, descriptor,
            ))
        }
        ExternalTexturePlatform::HarmonyOsNativeBuffer => {
            let _ = device;
            Err(evaluate_harmonyos_native_buffer_fallback(
                native_id,
                descriptor.width,
                descriptor.height,
            ))
        }
        ExternalTexturePlatform::HeadlessSimulated => {
            Err(ExternalTextureFallbackReason::HeadlessSimulatedHandle)
        }
    }
}

/// Validates a HarmonyOS `OH_NativeBuffer*` pointer handle and reports explicit upload fallback
/// status (ADR-0053: HarmonyOS zero-copy import is not implemented or verified yet).
pub(crate) fn evaluate_harmonyos_native_buffer_fallback(
    native_handle: u64,
    width: u32,
    height: u32,
) -> ExternalTextureFallbackReason {
    let align = std::mem::align_of::<usize>() as u64;
    if width == 0 || height == 0 || native_handle == 0 || native_handle % align != 0 {
        return ExternalTextureFallbackReason::InvalidNativeHandle(
            ExternalTexturePlatform::HarmonyOsNativeBuffer,
        );
    }
    ExternalTextureFallbackReason::PlatformUploadFallbackOnly(
        ExternalTexturePlatform::HarmonyOsNativeBuffer,
    )
}
