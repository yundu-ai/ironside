//! RGBA8 / external hardware texture import, dual-plane YUV (`NV12`/`P010`) upload, texture cache
//! controls, exact-once GPU release callback arming, and pipeline cache metrics accessors.

use ironside_core::scene::ImageId;
use ironside_core::semantic::{MediaCapabilityMatrix, MediaRenderMode};
use ironside_core::types::Error;

use crate::image::{
    ExternalTextureHandle, ExternalTextureImportMode, ExternalTextureReleaseGuard,
    VECTOR_CACHE_ID_BIT, YuvFrameDescriptor,
};

use super::GpuRenderer;
use super::pipeline::cache::PipelineCacheMetrics;

impl GpuRenderer {
    /// Returns observability metrics for the persistent GPU pipeline cache used during creation.
    pub fn pipeline_cache_metrics(&self) -> &PipelineCacheMetrics {
        &self.pipeline_cache_metrics
    }

    /// Uploads or updates an external Straight RGBA8 texture (video frame or bitmap).
    ///
    /// IDs with the reserved high bit (`1u64 << 63`) are rejected to keep the internal vector cache isolated.
    pub fn upload_rgba_texture(
        &mut self,
        id: ImageId,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<(), Error> {
        if (id.0 & VECTOR_CACHE_ID_BIT) != 0 {
            return Err(Error::RenderError(format!(
                "ImageId({}) uses reserved high-bit vector cache namespace",
                id.0
            )));
        }
        self.yuv_state.remove(id);
        let _ = self.image_state.upload_rgba(
            &self.device,
            &self.queue,
            id,
            width,
            height,
            rgba,
            false,
        )?;
        Ok(())
    }

    /// Removes a cached external RGBA8 texture by `ImageId`.
    pub fn remove_rgba_texture(&mut self, id: ImageId) -> bool {
        if (id.0 & VECTOR_CACHE_ID_BIT) != 0 {
            return false;
        }
        self.image_state.remove(id)
    }

    /// Clears all external RGBA8 textures while retaining internal vector raster cache entries.
    pub fn clear_rgba_textures(&mut self) {
        self.image_state.clear_external();
    }

    /// Configures bounded LRU entry count and byte budget for the GPU texture cache.
    pub fn set_texture_cache_limits(&mut self, max_entries: usize, max_bytes: usize) {
        self.image_state.set_cache_limits(max_entries, max_bytes);
        self.yuv_state.set_cache_limits(max_entries, max_bytes);
    }

    /// Returns `(entry_count, total_bytes)` currently resident in the GPU texture cache.
    pub fn texture_cache_stats(&self) -> (usize, usize) {
        (
            self.image_state.cached_texture_count() + self.yuv_state.cached_count(),
            self.image_state.cached_texture_bytes() + self.yuv_state.cached_bytes(),
        )
    }

    /// Returns the media & vector capability matrix for this renderer configuration.
    pub fn media_capabilities(&self, has_media_provider: bool) -> MediaCapabilityMatrix {
        if cfg!(feature = "vector") {
            if has_media_provider {
                MediaCapabilityMatrix::gpu_with_media_provider()
            } else {
                MediaCapabilityMatrix::gpu_without_media_provider()
            }
        } else {
            MediaCapabilityMatrix {
                video: if has_media_provider {
                    MediaRenderMode::GpuTexture
                } else {
                    MediaRenderMode::FallbackSummary
                },
                audio: MediaRenderMode::FallbackSummary,
                vector_graphic: MediaRenderMode::FallbackSummary,
                canvas: MediaRenderMode::FallbackSummary,
            }
        }
    }

    /// Imports an external hardware RGBA/BGRA texture with explicit zero-copy vs upload-fallback
    /// reporting (ADR-0031, ADR-0053).
    ///
    /// - **Verified Zero-Copy** (`ExternalTextureImportMode::ZeroCopyHardware`): macOS / iOS Metal
    ///   `IOSurface` (`ExternalTexturePlatform::MacOsIosSurface`).
    /// - **Explicit Upload Fallback** (`ExternalTextureImportMode::UploadFallback(reason)`):
    ///   Linux `DMA-BUF`, Windows DXGI, Android `AHardwareBuffer`, HarmonyOS `OH_NativeBuffer`,
    ///   and `HeadlessSimulated`. When `fallback_rgba` is `None`, returns `Err` naming the
    ///   platform tier and structured reason while still firing the release guard exact-once.
    ///
    /// Promoting any new platform to Verified Zero-Copy requires real native handle import,
    /// target-platform GPU pixel readback tests, and exact-once release verification.
    pub fn import_external_texture(
        &mut self,
        id: ImageId,
        handle: ExternalTextureHandle,
        fallback_rgba: Option<&[u8]>,
    ) -> Result<ExternalTextureImportMode, Error> {
        self.import_external_rgba_texture(id, handle, fallback_rgba)
    }

    /// Imports a dual-plane `NV12` / `P010` hardware video surface with explicit zero-copy vs
    /// upload-fallback reporting (ADR-0031, ADR-0053).
    ///
    /// Only macOS / iOS Metal `IOSurface` currently supports verified zero-copy import
    /// (`ExternalTextureImportMode::ZeroCopyHardware`). Linux, Windows, Android, HarmonyOS, and
    /// simulated handles report `ExternalTextureImportMode::UploadFallback(reason)` when
    /// `fallback_planes` are provided, or return a diagnostic `Err` (firing the release guard
    /// exact-once) when `fallback_planes` is `None`.
    pub fn import_external_yuv_texture(
        &mut self,
        id: ImageId,
        descriptor: YuvFrameDescriptor,
        handle: ExternalTextureHandle,
        fallback_planes: Option<(&[u8], &[u8])>,
    ) -> Result<ExternalTextureImportMode, Error> {
        if (id.0 & VECTOR_CACHE_ID_BIT) != 0 {
            drop(handle);
            return Err(Error::RenderError(format!(
                "ImageId({}) uses reserved high-bit vector cache namespace",
                id.0
            )));
        }
        self.image_state.remove(id);
        self.yuv_state.import_external_frame(
            &self.device,
            &self.queue,
            id,
            descriptor,
            handle,
            fallback_planes,
        )
    }

    /// Imports an external hardware RGBA/BGRA texture handle via verified Apple Metal `IOSurface`
    /// zero-copy HAL on macOS/iOS, or uploads `fallback_rgba` and returns
    /// `ExternalTextureImportMode::UploadFallback(reason)` on explicit upload fallback platforms.
    ///
    /// The handle's [`ExternalTextureReleaseGuard`] is guaranteed to fire exact-once after all
    /// referencing GPU submissions complete and the entry is removed, replaced, or dropped.
    pub fn import_external_rgba_texture(
        &mut self,
        id: ImageId,
        handle: ExternalTextureHandle,
        fallback_rgba: Option<&[u8]>,
    ) -> Result<ExternalTextureImportMode, Error> {
        if (id.0 & VECTOR_CACHE_ID_BIT) != 0 {
            drop(handle);
            return Err(Error::RenderError(format!(
                "ImageId({}) uses reserved high-bit vector cache namespace",
                id.0
            )));
        }
        self.yuv_state.remove(id);
        self.image_state
            .import_external_rgba(&self.device, &self.queue, id, handle, fallback_rgba)
    }

    /// Uploads or updates a dual-plane `NV12` or `P010` YUV video frame with exact-once release
    /// synchronization bound to `wgpu::Queue::on_submitted_work_done`.
    pub fn upload_yuv_frame(
        &mut self,
        id: ImageId,
        descriptor: YuvFrameDescriptor,
        y_plane: &[u8],
        uv_plane: &[u8],
        release_guard: ExternalTextureReleaseGuard,
    ) -> Result<(), Error> {
        if (id.0 & VECTOR_CACHE_ID_BIT) != 0 {
            drop(release_guard);
            return Err(Error::RenderError(format!(
                "ImageId({}) uses reserved high-bit vector cache namespace",
                id.0
            )));
        }
        self.image_state.remove(id);
        let _ = self.yuv_state.upload_frame(
            &self.device,
            &self.queue,
            id,
            descriptor,
            y_plane,
            uv_plane,
            release_guard,
        )?;
        Ok(())
    }

    /// Removes a previously imported external RGBA or YUV texture by `ImageId`.
    pub fn remove_external_texture(&mut self, id: ImageId) -> bool {
        if (id.0 & VECTOR_CACHE_ID_BIT) != 0 {
            return false;
        }
        let removed_rgba = self.image_state.remove(id);
        let removed_yuv = self.yuv_state.remove(id);
        removed_rgba || removed_yuv
    }

    /// Clears all external RGBA and YUV textures while preserving internal vector raster entries.
    pub fn clear_external_textures(&mut self) {
        self.image_state.clear_external();
        self.yuv_state.clear();
    }

    /// Binds shared release tokens for every external/YUV texture referenced by the most recent
    /// `encode_scene` call to `wgpu::Queue::on_submitted_work_done`.
    pub(super) fn arm_external_release_callbacks(&mut self) {
        if self.frame_external_guards.is_empty() {
            return;
        }
        let guards = std::mem::take(&mut self.frame_external_guards);
        self.queue.on_submitted_work_done(move || {
            drop(guards);
        });
    }
}
