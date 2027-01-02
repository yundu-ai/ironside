//! Unified lifecycle controller for external native mobile shells (Android, iOS, HarmonyOS; ADR-0011).

mod input;
mod kernel;
mod mobile;
pub mod reload_state;
mod remote;
mod render_backend;
#[cfg(test)]
mod tests;

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use ironside_core::component::Component;
use ironside_core::geometry::Size;
use ironside_core::scene::ImageId;
use ironside_core::viewport::TargetPlatform;

use crate::desktop_host::DesktopApp;

pub use kernel::RedrawCallback;
pub use mobile::{
    HapticCallback, HapticFeedbackKind, ImeRectDto, ImeSnapshot, ImeTextContextDto,
    OVERSCROLL_MAX_LOGICAL_PX, OVERSCROLL_RESISTANCE, OVERSCROLL_SETTLE_THRESHOLD_PX,
    OVERSCROLL_SPRING_DECAY_PER_SEC, OrientationCallback, SafeAreaInsets, ScreenOrientation,
    SoftKeyboardCallback,
};
pub use reload_state::{ActionReplayEntry, DevReloadState, ReplayOutcome};
pub use remote::{
    MultiViewportPreviewRunner, RemoteSessionFrame, RemoteViewportSpec, UploadedBitmapAsset,
};
pub use render_backend::RenderBackendKind;

use kernel::KernelAttachment;
use mobile::MobileInputState;
use render_backend::RenderBackend;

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
    target_platform: TargetPlatform,
    dark_mode: Option<bool>,
    screen_reader_active: bool,
    last_os_capability_result: Option<String>,
    preloaded_rgba_textures: Vec<(ImageId, u32, u32, Vec<u8>)>,
    os_capabilities_kernel: ironside_kernel::AgentKernel<
        ironside_kernel::OsCapabilitiesApp<
            ironside_platform::os_capabilities::CallbackOsCapabilityHost,
        >,
    >,
}

fn build_os_capabilities_kernel(
    host: ironside_platform::os_capabilities::CallbackOsCapabilityHost,
) -> ironside_kernel::AgentKernel<
    ironside_kernel::OsCapabilitiesApp<
        ironside_platform::os_capabilities::CallbackOsCapabilityHost,
    >,
> {
    let mut policy = ironside_core::agent::CapabilityPolicy::default_deny();
    for &cap in ironside_core::os_capabilities::ALL_OS_CAPABILITIES {
        let rule = if ironside_core::os_capabilities::is_high_sensitivity_capability(cap) {
            ironside_core::agent::CapabilityRule::allow(ironside_core::agent::ActorSelector::Kind {
                kind: ironside_core::agent::ActorKind::Human,
            })
            .with_action_pattern(cap)
        } else {
            ironside_core::agent::CapabilityRule::allow(ironside_core::agent::ActorSelector::Any)
                .with_action_pattern(cap)
        };
        policy.add_rule(rule);
        if ironside_core::os_capabilities::is_high_sensitivity_capability(cap) {
            policy.add_rule(
                ironside_core::agent::CapabilityRule::require_approval(
                    ironside_core::agent::ActorSelector::Kind {
                        kind: ironside_core::agent::ActorKind::Agent,
                    },
                )
                .with_action_pattern(cap),
            );
        }
    }
    ironside_kernel::AgentKernel::mount_with_config(
        ironside_kernel::OsCapabilitiesApp::new(host),
        ironside_kernel::KernelConfig {
            policy,
            ..ironside_kernel::KernelConfig::default()
        },
    )
    .expect("OsCapabilitiesApp mount must succeed")
}

impl AppController {
    /// Creates a production [`AppController`] wired to [`ironside_platform::CallbackOsCapabilityHost`].
    ///
    /// Until a native host registers an OS capability handler (via
    /// [`Self::set_os_capability_callback`] or `ironside_app_set_os_capability_handler`), all
    /// 8 OS capability domains strictly return `Unsupported` rather than succeeding in memory.
    pub fn new() -> Self {
        Self::with_os_capability_host(
            ironside_platform::os_capabilities::CallbackOsCapabilityHost::new(),
        )
    }

    /// Creates a headless test [`AppController`] backed by an in-memory OS capability double for
    /// unhandled domains while still honoring any subsequently registered host callback.
    pub fn with_memory_os_capabilities() -> Self {
        let mem = Arc::new(ironside_core::os_capabilities::MemoryOsCapabilities::new());
        Self::with_os_capability_host(
            ironside_platform::os_capabilities::CallbackOsCapabilityHost::with_fallback(mem),
        )
    }

    fn with_os_capability_host(
        host: ironside_platform::os_capabilities::CallbackOsCapabilityHost,
    ) -> Self {
        let os_kernel = build_os_capabilities_kernel(host);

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
            target_platform: TargetPlatform::current(),
            dark_mode: None,
            screen_reader_active: false,
            last_os_capability_result: None,
            preloaded_rgba_textures: Vec::new(),
            os_capabilities_kernel: os_kernel,
        }
    }

    /// Registers an RGBA8 bitmap texture to be uploaded automatically whenever a GPU or software
    /// rendering backend attaches (and re-uploaded after background resume).
    pub fn preload_rgba_texture(&mut self, id: ImageId, width: u32, height: u32, rgba: Vec<u8>) {
        if let Some(slot) = self
            .preloaded_rgba_textures
            .iter_mut()
            .find(|(existing, ..)| *existing == id)
        {
            *slot = (id, width, height, rgba);
        } else {
            self.preloaded_rgba_textures.push((id, width, height, rgba));
        }
        self.flush_preloaded_textures();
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
        self.teardown_backend();
        self.touch_active = false;
        self.is_paused.store(false, Ordering::SeqCst);
        self.wake_pending.store(false, Ordering::SeqCst);
        self.sync_physics_viewport();
        self.state = AppLifecycleState::StartedNoSurface;
    }

    /// Executes the deterministic 5-step background teardown:
    /// 1. Suppresses redraw wakeups (`is_paused = true`).
    /// 2. Clears runtime focus so focused inputs receive blur events.
    /// 3. Releases all active `EditLease` entries held by the attached human actor while keeping
    ///    `human_attached = true` so high-risk agent actions queue for foreground approval.
    /// 4. Drops the GPU `Surface` / render thread and touch state while keeping `KernelHandle` alive.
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
        self.teardown_backend();
        self.touch_active = false;
        self.mobile.reset_interaction();
        let _ = self.apply_mobile_viewport_offset();
        self.state = AppLifecycleState::Paused;
    }

    /// Semantic alias for [`Self::detach_surface`] when the host enters the background.
    pub fn on_background(&mut self) {
        self.detach_surface();
    }

    fn activate_and_sync(&mut self) {
        self.is_paused.store(false, Ordering::SeqCst);
        self.wake_pending.store(false, Ordering::SeqCst);
        self.state = AppLifecycleState::Active;
        self.flush_preloaded_textures();
        if self.kernel.is_some() {
            let _ = self.sync_now();
            if let Some(app) = self.app.as_mut() {
                app.request_redraw();
            }
        }
    }

    fn flush_preloaded_textures(&mut self) {
        let Some(backend) = self.backend.as_mut() else {
            return;
        };
        for (id, width, height, rgba) in &self.preloaded_rgba_textures {
            match backend {
                RenderBackend::Headless(gpu) | RenderBackend::LiveSurface(gpu) => {
                    let _ = gpu.upload_rgba_texture(*id, *width, *height, rgba);
                }
                #[cfg(feature = "software-renderer")]
                RenderBackend::Software(sw) => {
                    let _ = sw.upload_rgba_texture(*id, *width, *height, rgba);
                }
                RenderBackend::ThreadedHeadless { .. }
                | RenderBackend::ThreadedLiveSurface { .. }
                | RenderBackend::RemoteScene => {}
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
        self.mobile.haptic_callback = None;
        self.mobile.orientation_callback = None;
        self.mobile.soft_keyboard_callback = None;
        self.os_capabilities_kernel.app().host().clear_callback();
        self.teardown_backend();
        self.kernel = None;
        self.app = None;
    }
}

impl Default for AppController {
    fn default() -> Self {
        Self::new()
    }
}
