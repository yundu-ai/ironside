//! GPU, decoupled [`RenderThreadHost`], CPU software fallback, and remote-scene backend
//! attachment & frame submission for [`AppController`] (ADR-0029).

mod threaded;

use std::sync::Arc;

use ironside_core::types::Error;
use ironside_render_gpu::{
    GpuRenderer, HeadlessFrame, RenderFrameSnapshot, RenderThreadHost, SurfaceTarget,
    SurfaceTargetUnsafe,
};
#[cfg(feature = "software-renderer")]
use ironside_render_software::SoftwareRenderer;

use super::{AppController, AppLifecycleState};

/// Active rendering backend selected by [`AppController`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderBackendKind {
    None,
    HeadlessGpu,
    ThreadedHeadlessGpu,
    LiveSurfaceGpu,
    ThreadedLiveSurfaceGpu,
    SoftwareCpu,
    RemoteScene,
}

pub(super) enum RenderBackend {
    Headless(GpuRenderer),
    ThreadedHeadless {
        host: RenderThreadHost,
        next_frame_id: u64,
    },
    LiveSurface(GpuRenderer),
    ThreadedLiveSurface {
        host: RenderThreadHost,
        next_frame_id: u64,
    },
    #[cfg(feature = "software-renderer")]
    Software(SoftwareRenderer),
    RemoteScene,
}

impl AppController {
    /// Returns which rendering backend is currently attached.
    pub fn backend_kind(&self) -> RenderBackendKind {
        match &self.backend {
            None => RenderBackendKind::None,
            Some(RenderBackend::Headless(_)) => RenderBackendKind::HeadlessGpu,
            Some(RenderBackend::ThreadedHeadless { .. }) => RenderBackendKind::ThreadedHeadlessGpu,
            Some(RenderBackend::LiveSurface(_)) => RenderBackendKind::LiveSurfaceGpu,
            Some(RenderBackend::ThreadedLiveSurface { .. }) => {
                RenderBackendKind::ThreadedLiveSurfaceGpu
            }
            #[cfg(feature = "software-renderer")]
            Some(RenderBackend::Software(_)) => RenderBackendKind::SoftwareCpu,
            Some(RenderBackend::RemoteScene) => RenderBackendKind::RemoteScene,
        }
    }

    /// Attaches an offscreen pure-Rust CPU [`SoftwareRenderer`] directly (ADR-0029 §3).
    #[cfg(feature = "software-renderer")]
    pub fn attach_software_surface(
        &mut self,
        physical_width: u32,
        physical_height: u32,
        scale_factor: f32,
    ) -> Result<(), Error> {
        let Some(app) = self.app.as_mut() else {
            return Err(Error::PlatformError(
                "AppController::attach_software_surface called before start()".into(),
            ));
        };
        app.handle_resize(physical_width, physical_height, scale_factor);
        self.teardown_backend();
        self.backend = Some(RenderBackend::Software(SoftwareRenderer::new()));
        self.sync_physics_viewport();
        self.activate_and_sync();
        Ok(())
    }

    /// Attaches a headless GPU renderer and automatically falls back to CPU [`SoftwareRenderer`]
    /// when no GPU adapter is available (or when `force_gpu_failure` simulates GPU unavailability).
    #[cfg(feature = "software-renderer")]
    pub fn attach_headless_or_software_fallback(
        &mut self,
        physical_width: u32,
        physical_height: u32,
        scale_factor: f32,
        force_gpu_failure: bool,
    ) -> Result<RenderBackendKind, Error> {
        if !force_gpu_failure
            && self
                .attach_headless_surface(physical_width, physical_height, scale_factor)
                .is_ok()
        {
            return Ok(RenderBackendKind::HeadlessGpu);
        }
        self.attach_software_surface(physical_width, physical_height, scale_factor)?;
        Ok(RenderBackendKind::SoftwareCpu)
    }

    /// Transitions an active controller to CPU [`SoftwareRenderer`] after an unrecoverable GPU
    /// `DeviceLost` event, preserving widget/kernel state and requesting an immediate redraw.
    #[cfg(feature = "software-renderer")]
    pub fn fallback_to_software_on_device_lost(&mut self) -> Result<(), Error> {
        if self.app.is_none() {
            return Err(Error::PlatformError(
                "AppController::fallback_to_software_on_device_lost called before start()".into(),
            ));
        }
        self.teardown_backend();
        self.backend = Some(RenderBackend::Software(SoftwareRenderer::new()));
        if let Some(app) = self.app.as_mut() {
            app.request_redraw();
        }
        self.activate_and_sync();
        Ok(())
    }

    /// Attaches an offscreen headless GPU renderer and transitions to [`AppLifecycleState::Active`].
    /// Fails if called before [`Self::start`] or [`Self::start_with_kernel`].
    pub fn attach_headless_surface(
        &mut self,
        physical_width: u32,
        physical_height: u32,
        scale_factor: f32,
    ) -> Result<(), Error> {
        let Some(app) = self.app.as_mut() else {
            return Err(Error::PlatformError(
                "AppController::attach_headless_surface called before start()".into(),
            ));
        };
        app.handle_resize(physical_width, physical_height, scale_factor);
        let gpu = GpuRenderer::new_headless()?;
        self.teardown_backend();
        self.backend = Some(RenderBackend::Headless(gpu));
        self.sync_physics_viewport();
        self.activate_and_sync();
        Ok(())
    }

    /// Attaches a native surface (`CAMetalLayer`, `ANativeWindow`, or `OHNativeWindow`) and
    /// transitions to [`AppLifecycleState::Active`].
    pub fn attach_surface(
        &mut self,
        target: impl Into<SurfaceTarget<'static>>,
        physical_width: u32,
        physical_height: u32,
        scale_factor: f32,
    ) -> Result<(), Error> {
        let Some(app) = self.app.as_mut() else {
            return Err(Error::PlatformError(
                "AppController::attach_surface called before start()".into(),
            ));
        };
        app.handle_resize(physical_width, physical_height, scale_factor);
        let gpu = GpuRenderer::new_with_surface(target, app.logical_size(), app.scale_factor())?;
        self.teardown_backend();
        self.backend = Some(RenderBackend::LiveSurface(gpu));
        self.sync_physics_viewport();
        self.activate_and_sync();
        Ok(())
    }

    /// Attaches a raw native surface (`CAMetalLayer`, `ANativeWindow`, or `OHNativeWindow`) via
    /// [`SurfaceTargetUnsafe`] and transitions to [`AppLifecycleState::Active`].
    ///
    /// # Safety
    /// The underlying native surface pointer inside `target` must remain valid until
    /// [`Self::detach_surface`] or [`Drop`].
    #[allow(unsafe_code)]
    pub unsafe fn attach_surface_unsafe(
        &mut self,
        target: SurfaceTargetUnsafe,
        physical_width: u32,
        physical_height: u32,
        scale_factor: f32,
    ) -> Result<(), Error> {
        let Some(app) = self.app.as_mut() else {
            return Err(Error::PlatformError(
                "AppController::attach_surface_unsafe called before start()".into(),
            ));
        };
        app.handle_resize(physical_width, physical_height, scale_factor);
        let logical_size = app.logical_size();
        let active_scale = app.scale_factor();
        // Release any prior surface before creating a new one: on EGL (Android/HarmonyOS),
        // calling `eglCreateWindowSurface` twice on the same native window fails while the
        // previous EGLSurface is still bound.
        self.teardown_backend();
        // SAFETY: Caller guarantees the native surface handle outlives the renderer until detach.
        let gpu =
            unsafe { GpuRenderer::new_with_surface_unsafe(target, logical_size, active_scale) }?;
        self.backend = Some(RenderBackend::LiveSurface(gpu));
        self.sync_physics_viewport();
        self.activate_and_sync();
        Ok(())
    }

    /// Reattaches a raw native surface after backgrounding, force-syncs the kernel snapshot, and
    /// schedules a full redraw.
    ///
    /// # Safety
    /// Same lifetime contract as [`Self::attach_surface_unsafe`].
    #[allow(unsafe_code)]
    pub unsafe fn resume_surface_unsafe(
        &mut self,
        target: SurfaceTargetUnsafe,
        physical_width: u32,
        physical_height: u32,
        scale_factor: f32,
    ) -> Result<(), Error> {
        unsafe { self.attach_surface_unsafe(target, physical_width, physical_height, scale_factor) }
    }

    pub fn resize(&mut self, physical_width: u32, physical_height: u32, scale_factor: f32) {
        let prev_orientation = self.orientation();
        let Some(app) = self.app.as_mut() else {
            return;
        };
        app.handle_resize(physical_width, physical_height, scale_factor);
        let logical = app.logical_size();
        let scale = app.scale_factor();
        match self.backend.as_mut() {
            Some(RenderBackend::LiveSurface(gpu)) => gpu.resize(logical, scale),
            Some(
                RenderBackend::ThreadedHeadless { host, .. }
                | RenderBackend::ThreadedLiveSurface { host, .. },
            ) => {
                let _ = host.resize_barrier(logical, scale);
            }
            _ => {}
        }
        self.sync_physics_viewport();
        let next_orientation = self.orientation();
        if next_orientation != prev_orientation {
            self.notify_orientation_change(next_orientation);
        }
        let _ = self.apply_mobile_viewport_offset();
    }

    /// Syncs pending kernel updates and renders a frame when dirty; returns `Ok(None)` when
    /// inactive, idle, or presenting to a live surface, and `Ok(Some(_))` for headless renders.
    pub fn render_frame(&mut self) -> Result<Option<HeadlessFrame>, Error> {
        if self.state != AppLifecycleState::Active {
            return Ok(None);
        }
        let _ = self.sync_if_dirty();
        let (Some(app), Some(backend)) = (self.app.as_mut(), self.backend.as_mut()) else {
            return Ok(None);
        };
        if app.flush_external_updates() {
            app.request_redraw();
        }
        let Some(scene) = app.take_scene_if_needed() else {
            return Ok(None);
        };
        match backend {
            RenderBackend::Headless(gpu) => {
                let frame = gpu.render_to_rgba(&scene, app.logical_size(), app.scale_factor())?;
                Ok(Some(frame))
            }
            RenderBackend::ThreadedHeadless {
                host,
                next_frame_id,
            } => {
                *next_frame_id = next_frame_id.wrapping_add(1).max(1);
                let snap = RenderFrameSnapshot::new(
                    Arc::new(scene),
                    app.logical_size(),
                    app.scale_factor(),
                    *next_frame_id,
                );
                let frame = host.render_readback_sync(snap)?;
                Ok(Some(frame))
            }
            RenderBackend::LiveSurface(gpu) => {
                gpu.render_to_surface(&scene)?;
                Ok(None)
            }
            RenderBackend::ThreadedLiveSurface {
                host,
                next_frame_id,
            } => {
                *next_frame_id = next_frame_id.wrapping_add(1).max(1);
                let snap = RenderFrameSnapshot::new(
                    Arc::new(scene),
                    app.logical_size(),
                    app.scale_factor(),
                    *next_frame_id,
                );
                if !host.submit_frame(snap) {
                    return Err(Error::RenderError(
                        "render thread rejected frame submission".into(),
                    ));
                }
                Ok(None)
            }
            #[cfg(feature = "software-renderer")]
            RenderBackend::Software(sw) => {
                let (frame, _) =
                    sw.render_to_rgba_incremental(&scene, app.logical_size(), app.scale_factor())?;
                Ok(Some(HeadlessFrame {
                    width: frame.width,
                    height: frame.height,
                    pixels: frame.pixels,
                }))
            }
            RenderBackend::RemoteScene => Ok(None),
        }
    }

    /// Recreates the headless surface after backgrounding, force-syncs the kernel snapshot, and
    /// schedules a full redraw.
    pub fn resume_headless_surface(
        &mut self,
        physical_width: u32,
        physical_height: u32,
        scale_factor: f32,
    ) -> Result<(), Error> {
        self.attach_headless_surface(physical_width, physical_height, scale_factor)
    }

    /// Reattaches a native surface after backgrounding, force-syncs the kernel snapshot, and
    /// schedules a full redraw.
    pub fn resume_surface(
        &mut self,
        target: impl Into<SurfaceTarget<'static>>,
        physical_width: u32,
        physical_height: u32,
        scale_factor: f32,
    ) -> Result<(), Error> {
        self.attach_surface(target, physical_width, physical_height, scale_factor)
    }

    pub(super) fn teardown_backend(&mut self) {
        if let Some(
            RenderBackend::ThreadedHeadless { host, .. }
            | RenderBackend::ThreadedLiveSurface { host, .. },
        ) = self.backend.take()
        {
            let _ = host.suspend_and_release_surface_barrier();
            let _ = host.shutdown_barrier();
        }
    }
}
