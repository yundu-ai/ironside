//! Empirical zero-copy hardware media tiers, explicit upload fallback reasons, and import status
//! types (ADR-0031, ADR-0053).
//!
//! Promoting any platform from [`ExternalTextureZeroCopyTier::ExplicitUploadFallback`] to
//! [`ExternalTextureZeroCopyTier::VerifiedZeroCopy`] requires all three ADR-0053 gates together:
//! 1. Real native OS handle import into `wgpu-hal` (no stub `return None` placeholder).
//! 2. Target-platform GPU sampling pixel readback test.
//! 3. Exact-once [`super::ExternalTextureReleaseGuard`] release verification across GPU submission.

use std::fmt;

use super::ExternalTexturePlatform;

/// Empirical hardware zero-copy tier for an [`ExternalTexturePlatform`] (ADR-0053).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExternalTextureZeroCopyTier {
    /// Verified native `wgpu-hal` zero-copy import backed by real GPU pixel readback and
    /// exact-once release tests (currently macOS / iOS Metal `IOSurface` only).
    VerifiedZeroCopy,
    /// Explicit CPU texture upload fallback path; native zero-copy HAL import is not yet
    /// implemented and verified on this platform transport.
    ExplicitUploadFallback,
}

impl ExternalTextureZeroCopyTier {
    /// Returns `true` only for [`Self::VerifiedZeroCopy`].
    pub const fn is_verified_zero_copy(self) -> bool {
        matches!(self, Self::VerifiedZeroCopy)
    }

    /// Returns `true` for [`Self::ExplicitUploadFallback`].
    pub const fn is_explicit_upload_fallback(self) -> bool {
        matches!(self, Self::ExplicitUploadFallback)
    }
}

/// Structured reason explaining why an external hardware texture import used explicit CPU upload
/// fallback instead of verified zero-copy GPU HAL import (ADR-0053).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExternalTextureFallbackReason {
    /// Caller supplied a [`ExternalTexturePlatform::HeadlessSimulated`] handle.
    HeadlessSimulatedHandle,
    /// Raw native handle was `0` (null / unbound).
    NullNativeHandle,
    /// Platform transport is in the [`ExternalTextureZeroCopyTier::ExplicitUploadFallback`] tier
    /// (Linux `DMA-BUF`, Windows DXGI, Android `AHardwareBuffer`, or HarmonyOS `OH_NativeBuffer`);
    /// native zero-copy HAL import has not been implemented and verified yet.
    PlatformUploadFallbackOnly(ExternalTexturePlatform),
    /// Handle targets a verified zero-copy platform (Apple Metal `IOSurface`) that does not match
    /// the current host compile target.
    PlatformMismatch {
        handle_platform: ExternalTexturePlatform,
        host_platform: ExternalTexturePlatform,
    },
    /// Native handle or surface metadata failed validation (e.g. out-of-bounds `IOSurface`,
    /// unsupported FourCC/planes, invalid POSIX fd, Windows `INVALID_HANDLE_VALUE`, or unaligned
    /// buffer pointer).
    InvalidNativeHandle(ExternalTexturePlatform),
    /// Active GPU adapter/backend cannot import this native handle via zero-copy HAL.
    UnsupportedGpuBackend(ExternalTexturePlatform),
}

impl fmt::Display for ExternalTextureFallbackReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::HeadlessSimulatedHandle => {
                write!(
                    f,
                    "headless simulated handle always uses explicit upload fallback"
                )
            }
            Self::NullNativeHandle => {
                write!(
                    f,
                    "null native handle (0) requires explicit upload fallback"
                )
            }
            Self::PlatformUploadFallbackOnly(platform) => write!(
                f,
                "{platform:?} is currently in ExplicitUploadFallback tier (ADR-0053: native zero-copy HAL import not yet implemented and verified)"
            ),
            Self::PlatformMismatch {
                handle_platform,
                host_platform,
            } => write!(
                f,
                "handle platform {handle_platform:?} does not match host platform {host_platform:?}"
            ),
            Self::InvalidNativeHandle(platform) => {
                write!(f, "native handle validation failed for {platform:?}")
            }
            Self::UnsupportedGpuBackend(platform) => write!(
                f,
                "active GPU backend does not support zero-copy HAL import for {platform:?}"
            ),
        }
    }
}

/// Explicit result mode reported when importing an [`super::ExternalTextureHandle`] into
/// `GpuRenderer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExternalTextureImportMode {
    /// Imported directly on GPU via verified native zero-copy HAL interoperability
    /// (currently macOS / iOS Metal `IOSurface` only).
    ZeroCopyHardware,
    /// Imported via explicit CPU texture upload fallback (RGBA8 or dual-plane NV12/P010 planes)
    /// with a structured [`ExternalTextureFallbackReason`].
    UploadFallback(ExternalTextureFallbackReason),
}

impl ExternalTextureImportMode {
    /// Returns `true` only when the texture was imported via verified zero-copy GPU HAL.
    pub const fn is_zero_copy(self) -> bool {
        matches!(self, Self::ZeroCopyHardware)
    }

    /// Returns `true` when the texture was imported via explicit CPU upload fallback.
    pub const fn is_upload_fallback(self) -> bool {
        matches!(self, Self::UploadFallback(_))
    }

    /// Returns the empirical tier corresponding to this import outcome.
    pub const fn tier(self) -> ExternalTextureZeroCopyTier {
        match self {
            Self::ZeroCopyHardware => ExternalTextureZeroCopyTier::VerifiedZeroCopy,
            Self::UploadFallback(_) => ExternalTextureZeroCopyTier::ExplicitUploadFallback,
        }
    }

    /// Returns the structured fallback reason when [`Self::UploadFallback`] was taken.
    pub const fn fallback_reason(self) -> Option<ExternalTextureFallbackReason> {
        match self {
            Self::ZeroCopyHardware => None,
            Self::UploadFallback(reason) => Some(reason),
        }
    }
}
