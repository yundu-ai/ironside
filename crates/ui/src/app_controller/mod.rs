//! Unified lifecycle controller for external native mobile shells (Android, iOS, HarmonyOS; ADR-0011).

mod input;
mod kernel;
mod mobile_input;
#[cfg(test)]
mod tests;

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use ironside_core::component::Component;
use ironside_core::geometry::Size;
use ironside_core::types::Error;
use ironside_render_gpu::{GpuRenderer, HeadlessFrame, SurfaceTarget};

use crate::desktop_host::DesktopApp;

pub use kernel::RedrawCallback;
pub use mobile_input::{SafeAreaInsets, SoftKeyboardCallback};

use kernel::KernelAttachment;
use mobile_input::MobileInputState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppLifecycleState {
    /// Before [`AppController::start`] or [`AppController::start_with_kernel`] mounts the root.
    Uninitialized,
    /// Root component mounted; awaiting a host rendering surface.
    StartedNoSurface,
    /// Rendering surface attached and ready to draw frames.
    Active,
    /// Backgrounded with the GPU surface released while retaining state and `KernelHandle`.
    Paused,
}

/// Platform-independent single-touch phase mapped into engine pointer events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchPhase {
    Down,
    Move,
    Up,
    Cancel,
}

enum RenderBackend {
    Headless(GpuRenderer),
    LiveSurface(GpuRenderer),
}

/// Controlled lifecycle boundary for external mobile and HarmonyOS native hosts.
pub struct AppController {
    state: AppLifecycleState,
    app: Option<DesktopApp>,
    backend: Option<RenderBackend>,
    touch_active: bool,
    kernel: Option<KernelAttachment>,
    redraw_callback: Option<RedrawCallback>,
    is_paused: Arc<AtomicBool>,
    wake_pending: Arc<AtomicBool>,
    mobile: MobileInputState,
}

impl AppController {
    pub fn new() -> Self {
        Self {
            state: AppLifecycleState::Uninitialized,
            app: None,
            backend: None,
            touch_active: false,
            kernel: None,
            redraw_callback: None,
            is_paused: Arc::new(AtomicBool::new(false)),
            wake_pending: Arc::new(AtomicBool::new(false)),
            mobile: MobileInputState::default(),
        }
    }

    pub fn state(&self) -> AppLifecycleState {
        self.state
    }

    pub fn app(&self) -> Option<&DesktopApp> {
        self.app.as_ref()
    }

    /// Mounts a standalone `Component` and transitions to [`AppLifecycleState::StartedNoSurface`].
    pub fn start<C: Component>(&mut self, root: C) {
        self.cleanup_kernel_attachment();
        let mut app = DesktopApp::new(root, Size::new(360.0, 640.0), 1.0);
        app.focus_next();
        self.app = Some(app);
        self.backend = None;
        self.touch_active = false;
        self.is_paused.store(false, Ordering::SeqCst);
        self.wake_pending.store(false, Ordering::SeqCst);
        self.state = AppLifecycleState::StartedNoSurface;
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
        self.backend = Some(RenderBackend::Headless(gpu));
        self.activate_and_sync();
        Ok(())
    }

    /// Attaches a native surface (`CAMetalLayer`, `ANativeWindow`, or `OHNativeWindow`) and
    /// transitions to [`AppLifecycleState::Active`]. Fails if called before [`Self::start`] or
    /// [`Self::start_with_kernel`].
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
        self.backend = Some(RenderBackend::LiveSurface(gpu));
        self.activate_and_sync();
        Ok(())
    }

    pub fn resize(&mut self, physical_width: u32, physical_height: u32, scale_factor: f32) {
        let Some(app) = self.app.as_mut() else {
            return;
        };
        app.handle_resize(physical_width, physical_height, scale_factor);
        if let Some(RenderBackend::LiveSurface(gpu)) = self.backend.as_mut() {
            gpu.resize(app.logical_size(), app.scale_factor());
        }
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
        let Some(scene) = app.take_scene_if_needed() else {
            return Ok(None);
        };
        match backend {
            RenderBackend::Headless(gpu) => {
                let frame = gpu.render_to_rgba(&scene, app.logical_size(), app.scale_factor())?;
                Ok(Some(frame))
            }
            RenderBackend::LiveSurface(gpu) => {
                gpu.render_to_surface(&scene)?;
                Ok(None)
            }
        }
    }

    /// Executes the deterministic 5-step background teardown:
    /// 1. Suppresses redraw wakeups (`is_paused = true`).
    /// 2. Clears runtime focus so focused inputs receive blur events.
    /// 3. Releases all active `EditLease` entries held by the attached human actor while keeping
    ///    `human_attached = true` so high-risk agent actions queue for foreground approval.
    /// 4. Drops the GPU `Surface` and touch state while keeping `KernelHandle` alive.
    /// 5. Transitions to [`AppLifecycleState::Paused`].
    pub fn detach_surface(&mut self) {
        if self.app.is_none() {
            return;
        }
        self.is_paused.store(true, Ordering::SeqCst);
        if let Some(app) = self.app.as_mut() {
            let _ = app.clear_focus();
        }
        if let Some(attachment) = self.kernel.as_ref() {
            let _ = attachment.sync.release_active_leases();
        }
        self.backend = None;
        self.touch_active = false;
        self.state = AppLifecycleState::Paused;
    }

    /// Semantic alias for [`Self::detach_surface`] when the host enters the background.
    pub fn on_background(&mut self) {
        self.detach_surface();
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

    fn activate_and_sync(&mut self) {
        self.is_paused.store(false, Ordering::SeqCst);
        self.wake_pending.store(false, Ordering::SeqCst);
        self.state = AppLifecycleState::Active;
        if self.kernel.is_some() {
            let _ = self.sync_now();
            if let Some(app) = self.app.as_mut() {
                app.request_redraw();
            }
        }
    }

    fn cleanup_kernel_attachment(&mut self) {
        if let Some(app) = self.app.as_mut() {
            let _ = app.clear_focus();
        }
        if let Some(mut attachment) = self.kernel.take() {
            attachment.shutdown();
        }
    }
}

impl Drop for AppController {
    fn drop(&mut self) {
        self.is_paused.store(true, Ordering::SeqCst);
        // Drop `KernelSubscription` first so any in-flight worker callback returns before
        // releasing leases or running callback drop hooks (such as FFI `release_fn`).
        if let Some(attachment) = self.kernel.as_mut() {
            attachment.subscription = None;
        }
        if let Some(attachment) = self.kernel.as_ref() {
            let _ = attachment.sync.release_active_leases();
        }
        self.redraw_callback = None;
        self.backend = None;
        self.kernel = None;
        self.app = None;
    }
}

impl Default for AppController {
    fn default() -> Self {
        Self::new()
    }
}
