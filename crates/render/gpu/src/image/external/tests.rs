use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ironside_core::scene::ImageId;

use super::{
    ExternalTextureFallbackReason, ExternalTextureHandle, ExternalTextureImportMode,
    ExternalTexturePlatform, ExternalTextureReleaseGuard, ExternalTextureZeroCopyTier,
    evaluate_harmonyos_native_buffer_fallback,
};
use crate::GpuRenderer;
use crate::image::android_ahb::{evaluate_ahb_rgba_fallback, evaluate_ahb_yuv_fallback};
use crate::image::linux_dmabuf::{evaluate_dmabuf_rgba_fallback, evaluate_dmabuf_yuv_fallback};
use crate::image::windows_dxgi::{
    INVALID_HANDLE_VALUE_64, evaluate_dxgi_rgba_fallback, evaluate_dxgi_yuv_fallback,
};
use crate::image::{YuvColorRange, YuvColorSpace, YuvFrameDescriptor};

#[test]
fn external_release_guard_fires_exact_once_across_shared_tokens_and_invalid_handles() {
    let count = Arc::new(AtomicUsize::new(0));
    let c = Arc::clone(&count);
    let guard = ExternalTextureReleaseGuard::from_arc(Arc::new(move || {
        c.fetch_add(1, Ordering::SeqCst);
    }));
    let gpu_token = guard.share_for_gpu_submission();
    drop(guard);
    assert_eq!(count.load(Ordering::SeqCst), 0);

    gpu_token.release_now();
    assert_eq!(count.load(Ordering::SeqCst), 1);
    assert!(gpu_token.is_released());
    gpu_token.release_now();
    drop(gpu_token);
    assert_eq!(count.load(Ordering::SeqCst), 1);

    let err_count = Arc::new(AtomicUsize::new(0));
    let ec = Arc::clone(&err_count);
    let err_guard = ExternalTextureReleaseGuard::new(move || {
        ec.fetch_add(1, Ordering::SeqCst);
    });
    assert!(ExternalTextureHandle::headless_simulated(0, 16, err_guard).is_err());
    assert_eq!(err_count.load(Ordering::SeqCst), 1);
}

#[test]
fn platform_zero_copy_tiers_and_fallback_evaluators_match_adr_0053() {
    assert_eq!(
        ExternalTexturePlatform::MacOsIosSurface.zero_copy_tier(),
        ExternalTextureZeroCopyTier::VerifiedZeroCopy
    );
    assert!(
        ExternalTexturePlatform::MacOsIosSurface
            .zero_copy_tier()
            .is_verified_zero_copy()
    );
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        assert!(
            ExternalTexturePlatform::MacOsIosSurface
                .supports_verified_zero_copy_on_current_target()
        );
        assert_eq!(
            ExternalTexturePlatform::MacOsIosSurface.static_fallback_reason(),
            None
        );
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    {
        assert!(
            !ExternalTexturePlatform::MacOsIosSurface
                .supports_verified_zero_copy_on_current_target()
        );
        assert!(matches!(
            ExternalTexturePlatform::MacOsIosSurface.static_fallback_reason(),
            Some(ExternalTextureFallbackReason::PlatformMismatch {
                handle_platform: ExternalTexturePlatform::MacOsIosSurface,
                ..
            })
        ));
    }

    for platform in [
        ExternalTexturePlatform::LinuxDmaBuf,
        ExternalTexturePlatform::WindowsDxgiShared,
        ExternalTexturePlatform::AndroidHardwareBuffer,
        ExternalTexturePlatform::HarmonyOsNativeBuffer,
    ] {
        assert_eq!(
            platform.zero_copy_tier(),
            ExternalTextureZeroCopyTier::ExplicitUploadFallback
        );
        assert!(platform.zero_copy_tier().is_explicit_upload_fallback());
        assert!(!platform.supports_verified_zero_copy_on_current_target());
        assert_eq!(
            platform.static_fallback_reason(),
            Some(ExternalTextureFallbackReason::PlatformUploadFallbackOnly(
                platform
            ))
        );
    }
    assert_eq!(
        ExternalTexturePlatform::HeadlessSimulated.static_fallback_reason(),
        Some(ExternalTextureFallbackReason::HeadlessSimulatedHandle)
    );

    let nv12 = YuvFrameDescriptor::nv12(16, 16, YuvColorSpace::Bt709, YuvColorRange::Limited);
    assert_eq!(
        evaluate_dmabuf_rgba_fallback(42, 16, 16),
        ExternalTextureFallbackReason::PlatformUploadFallbackOnly(
            ExternalTexturePlatform::LinuxDmaBuf
        )
    );
    assert_eq!(
        evaluate_dmabuf_yuv_fallback(u64::MAX, nv12),
        ExternalTextureFallbackReason::InvalidNativeHandle(ExternalTexturePlatform::LinuxDmaBuf)
    );
    assert_eq!(
        evaluate_dxgi_rgba_fallback(0x1234, 16, 16),
        ExternalTextureFallbackReason::PlatformUploadFallbackOnly(
            ExternalTexturePlatform::WindowsDxgiShared
        )
    );
    assert_eq!(
        evaluate_dxgi_yuv_fallback(INVALID_HANDLE_VALUE_64, nv12),
        ExternalTextureFallbackReason::InvalidNativeHandle(
            ExternalTexturePlatform::WindowsDxgiShared
        )
    );
    assert_eq!(
        evaluate_ahb_rgba_fallback(0x2000, 16, 16),
        ExternalTextureFallbackReason::PlatformUploadFallbackOnly(
            ExternalTexturePlatform::AndroidHardwareBuffer
        )
    );
    assert_eq!(
        evaluate_ahb_yuv_fallback(0x2003, nv12),
        ExternalTextureFallbackReason::InvalidNativeHandle(
            ExternalTexturePlatform::AndroidHardwareBuffer
        )
    );
    assert_eq!(
        evaluate_harmonyos_native_buffer_fallback(0x4000, 16, 16),
        ExternalTextureFallbackReason::PlatformUploadFallbackOnly(
            ExternalTexturePlatform::HarmonyOsNativeBuffer
        )
    );
    assert_eq!(
        evaluate_harmonyos_native_buffer_fallback(0x4005, 16, 16),
        ExternalTextureFallbackReason::InvalidNativeHandle(
            ExternalTexturePlatform::HarmonyOsNativeBuffer
        )
    );
}

#[test]
fn non_native_platform_handles_fallback_cleanly_and_fire_release_guard_exact_once() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    for (idx, platform) in [
        ExternalTexturePlatform::LinuxDmaBuf,
        ExternalTexturePlatform::WindowsDxgiShared,
        ExternalTexturePlatform::AndroidHardwareBuffer,
        ExternalTexturePlatform::HarmonyOsNativeBuffer,
    ]
    .into_iter()
    .enumerate()
    {
        let fired = Arc::new(AtomicUsize::new(0));
        let f = Arc::clone(&fired);
        let handle = ExternalTextureHandle::from_native(
            platform,
            4,
            4,
            0x1000,
            ExternalTextureReleaseGuard::new(move || {
                f.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .expect("valid external handle");
        assert_eq!(
            handle.zero_copy_tier(),
            ExternalTextureZeroCopyTier::ExplicitUploadFallback
        );

        let fallback = vec![255u8; 4 * 4 * 4];
        let id = ImageId::new(900 + idx as u64);
        let mode = renderer
            .import_external_texture(id, handle, Some(&fallback))
            .expect("explicit upload fallback succeeds");
        assert_eq!(
            mode,
            ExternalTextureImportMode::UploadFallback(
                ExternalTextureFallbackReason::PlatformUploadFallbackOnly(platform)
            )
        );
        assert!(mode.is_upload_fallback());
        assert!(!mode.is_zero_copy());
        assert_eq!(
            mode.tier(),
            ExternalTextureZeroCopyTier::ExplicitUploadFallback
        );
        assert_eq!(
            mode.fallback_reason(),
            Some(ExternalTextureFallbackReason::PlatformUploadFallbackOnly(
                platform
            ))
        );
        assert_eq!(fired.load(Ordering::SeqCst), 0);

        assert!(renderer.remove_external_texture(id));
        assert_eq!(fired.load(Ordering::SeqCst), 1);
    }
}
