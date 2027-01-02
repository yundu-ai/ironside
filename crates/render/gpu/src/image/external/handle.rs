//! External hardware texture handle descriptor and exact-once GPU release guard (ADR-0031).
//!
//! Internal GPU submission binds a shared token to `wgpu::Queue::on_submitted_work_done` while the
//! texture cache holds residency ownership; when both the cache entry and all in-flight GPU
//! submissions have released their references (or on early removal / drop), the platform release
//! callback is guaranteed to fire **exact-once**.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ironside_core::types::Error;

use super::{ExternalTexturePlatform, ExternalTextureZeroCopyTier};

struct ReleaseInner {
    fired: AtomicBool,
    callback: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl ReleaseInner {
    fn fire_once(&self) {
        if !self.fired.swap(true, Ordering::AcqRel)
            && let Ok(mut slot) = self.callback.lock()
            && let Some(cb) = slot.take()
        {
            cb();
        }
    }
}

impl Drop for ReleaseInner {
    fn drop(&mut self) {
        self.fire_once();
    }
}

/// Exact-once platform resource release guard attached to imported external / YUV textures.
///
/// Bound to both texture cache residency and `wgpu::Queue::on_submitted_work_done`, guaranteeing
/// the underlying native surface (`IOSurface`, DXGI handle, `DMA-BUF`, `AHardwareBuffer`, or
/// `OH_NativeBuffer`) is released **exact-once** whether the texture is rendered, replaced,
/// evicted, or removed early before any GPU submission.
pub struct ExternalTextureReleaseGuard {
    inner: Arc<ReleaseInner>,
}

impl ExternalTextureReleaseGuard {
    /// Creates a release guard invoking `on_release` exactly once when released or dropped.
    pub fn new(on_release: impl FnOnce() + Send + 'static) -> Self {
        Self {
            inner: Arc::new(ReleaseInner {
                fired: AtomicBool::new(false),
                callback: Mutex::new(Some(Box::new(on_release))),
            }),
        }
    }

    /// Creates a release guard wrapping a shared `Arc<dyn Fn() + Send + Sync>` callback.
    pub fn from_arc(on_release: Arc<dyn Fn() + Send + Sync>) -> Self {
        Self::new(move || on_release())
    }

    /// Creates a no-op release guard for textures that require no external platform cleanup.
    pub fn noop() -> Self {
        Self {
            inner: Arc::new(ReleaseInner {
                fired: AtomicBool::new(true),
                callback: Mutex::new(None),
            }),
        }
    }

    /// Returns `true` if the release callback has already been executed.
    pub fn is_released(&self) -> bool {
        self.inner.fired.load(Ordering::Acquire)
    }

    /// Explicitly triggers the exact-once release callback immediately if not already fired.
    pub fn release_now(&self) {
        self.inner.fire_once();
    }

    /// Clones a shared retention token for an in-flight `wgpu::Queue::on_submitted_work_done`
    /// submission so the platform surface stays alive until GPU execution finishes.
    pub(crate) fn share_for_gpu_submission(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl fmt::Debug for ExternalTextureReleaseGuard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExternalTextureReleaseGuard")
            .field("released", &self.is_released())
            .finish()
    }
}

/// Safe, platform-neutral descriptor for importing an external hardware texture into `GpuRenderer`.
#[derive(Debug)]
pub struct ExternalTextureHandle {
    platform: ExternalTexturePlatform,
    width: u32,
    height: u32,
    native_id: u64,
    premultiplied: bool,
    release_guard: ExternalTextureReleaseGuard,
}

impl ExternalTextureHandle {
    /// Creates a validated external texture handle.
    ///
    /// If `width == 0` or `height == 0`, returns an error and drops `release_guard` immediately
    /// so its exact-once release callback still executes cleanly.
    pub fn new(
        platform: ExternalTexturePlatform,
        width: u32,
        height: u32,
        native_id: u64,
        release_guard: ExternalTextureReleaseGuard,
    ) -> Result<Self, Error> {
        if width == 0 || height == 0 {
            drop(release_guard);
            return Err(Error::RenderError(format!(
                "invalid ExternalTextureHandle dimensions: {width}x{height}"
            )));
        }
        Ok(Self {
            platform,
            width,
            height,
            native_id,
            premultiplied: false,
            release_guard,
        })
    }

    /// Creates an external texture handle wrapping a native OS hardware surface pointer/handle
    /// (such as a macOS/iOS `IOSurfaceRef` cast to `u64`).
    pub fn from_native(
        platform: ExternalTexturePlatform,
        width: u32,
        height: u32,
        native_handle: u64,
        release_guard: ExternalTextureReleaseGuard,
    ) -> Result<Self, Error> {
        Self::new(platform, width, height, native_handle, release_guard)
    }

    /// Creates a headless simulated handle intended for offline verification and explicit CPU
    /// upload fallback.
    pub fn headless_simulated(
        width: u32,
        height: u32,
        release_guard: ExternalTextureReleaseGuard,
    ) -> Result<Self, Error> {
        Self::new(
            ExternalTexturePlatform::HeadlessSimulated,
            width,
            height,
            0,
            release_guard,
        )
    }

    /// Marks whether the imported RGBA texture carries premultiplied alpha.
    pub fn with_premultiplied(mut self, premultiplied: bool) -> Self {
        self.premultiplied = premultiplied;
        self
    }

    pub fn platform(&self) -> ExternalTexturePlatform {
        self.platform
    }

    /// Returns the empirical hardware zero-copy tier for this handle's platform transport.
    pub const fn zero_copy_tier(&self) -> ExternalTextureZeroCopyTier {
        self.platform.zero_copy_tier()
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn native_id(&self) -> u64 {
        self.native_id
    }

    /// Returns the raw native OS hardware surface handle (`0` when simulated/unbound).
    pub fn native_handle(&self) -> u64 {
        self.native_id
    }

    pub fn is_premultiplied(&self) -> bool {
        self.premultiplied
    }

    pub(crate) fn into_parts(
        self,
    ) -> (
        ExternalTexturePlatform,
        u32,
        u32,
        u64,
        bool,
        ExternalTextureReleaseGuard,
    ) {
        (
            self.platform,
            self.width,
            self.height,
            self.native_id,
            self.premultiplied,
            self.release_guard,
        )
    }
}
