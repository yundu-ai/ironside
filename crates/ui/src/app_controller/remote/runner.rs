//! Multi-viewport headless session coordinator driving one independent [`AppController`] per
//! connected preview device while sharing a single [`KernelHandle`] (ADR-0042 / ADR-0053).

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ironside_core::agent::Actor;
use ironside_core::component::Component;
use ironside_core::native_control::{
    NativeControlEvent, NativeControlEventEnvelope, NativeControlGuard, NativeControlSnapshot,
};
use ironside_core::scene::{ImageId, RenderScene};
use ironside_core::types::{Error, WidgetId};
use ironside_core::viewport::with_target_platform;
use ironside_engine::bitmap::{BitmapSyncState, BitmapTextureRegistry, DecodedBitmap};
use ironside_engine::runtime::{Modifiers as KeyModifiers, ScrollDelta};
use ironside_kernel::{KernelHandle, KernelSubscription};
use ironside_widget::semantic_surface::{SemanticRenderMetrics, ViewOverrideRegistry};

use super::super::{AppController, TouchPhase};
use super::{RemoteViewportSpec, ThemeStateGuard};

/// Rendered scene snapshot produced for a single connected preview device.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteSessionFrame {
    pub session_id: u64,
    pub kernel_revision: u64,
    pub scene: RenderScene,
    pub native_controls: Vec<NativeControlSnapshot>,
}

/// Newly registered or updated bitmap payload queued for preview asset upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadedBitmapAsset {
    pub id: ImageId,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

enum RunnerSource {
    SharedKernel {
        kernel: KernelHandle,
        metrics: SemanticRenderMetrics,
        kernel_dirty: Arc<AtomicBool>,
        _subscription: KernelSubscription,
    },
    ComponentFactory(Arc<dyn Fn() -> Box<dyn Component> + Send + Sync>),
}

struct BoxedComponent(Box<dyn Component>);

impl Component for BoxedComponent {
    fn build(
        &self,
        ctx: &mut ironside_core::component::BuildContext,
    ) -> ironside_core::component::WidgetNode {
        self.0.build(ctx)
    }
}

/// Multi-device headless coordinator driving one independent [`AppController`] per connected
/// preview device while sharing a single [`KernelHandle`] (ADR-0042 / ADR-0053).
pub struct MultiViewportPreviewRunner {
    source: RunnerSource,
    sessions: HashMap<u64, AppController>,
    guards: HashMap<u64, NativeControlGuard>,
    bitmaps: BitmapTextureRegistry,
    bitmap_sync: BitmapSyncState,
}

impl MultiViewportPreviewRunner {
    /// Creates a multi-viewport runner backed by a single shared [`KernelHandle`].
    pub fn with_shared_kernel(kernel: KernelHandle, metrics: SemanticRenderMetrics) -> Self {
        let kernel_dirty = Arc::new(AtomicBool::new(false));
        let dirty_flag = Arc::clone(&kernel_dirty);
        let subscription = kernel.subscribe(move |_event| {
            dirty_flag.store(true, Ordering::SeqCst);
        });
        Self {
            source: RunnerSource::SharedKernel {
                kernel,
                metrics,
                kernel_dirty,
                _subscription: subscription,
            },
            sessions: HashMap::new(),
            guards: HashMap::new(),
            bitmaps: BitmapTextureRegistry::new(),
            bitmap_sync: BitmapSyncState::new(),
        }
    }

    /// Creates a multi-viewport runner that instantiates a fresh root component per device.
    pub fn with_component_factory<F, C>(factory: F) -> Self
    where
        F: Fn() -> C + Send + Sync + 'static,
        C: Component + 'static,
    {
        Self {
            source: RunnerSource::ComponentFactory(Arc::new(move || Box::new(factory()))),
            sessions: HashMap::new(),
            guards: HashMap::new(),
            bitmaps: BitmapTextureRegistry::new(),
            bitmap_sync: BitmapSyncState::new(),
        }
    }

    /// Returns the shared [`KernelHandle`] when backed by an `AgentKernel`.
    pub fn kernel_handle(&self) -> Option<&KernelHandle> {
        match &self.source {
            RunnerSource::SharedKernel { kernel, .. } => Some(kernel),
            RunnerSource::ComponentFactory(_) => None,
        }
    }

    /// Returns `true` when this runner shares an [`AgentKernel`] across devices.
    pub fn is_kernel_backed(&self) -> bool {
        self.kernel_handle().is_some()
    }

    /// Atomically checks and clears whether the shared [`KernelHandle`] emitted a change since
    /// the last poll.
    pub fn take_kernel_dirty(&self) -> bool {
        match &self.source {
            RunnerSource::SharedKernel { kernel_dirty, .. } => {
                kernel_dirty.swap(false, Ordering::SeqCst)
            }
            RunnerSource::ComponentFactory(_) => false,
        }
    }

    /// Registers a decoded bitmap in the shared texture registry so it will be incrementally
    /// exported via [`Self::take_pending_bitmap_uploads`].
    pub fn register_bitmap(&mut self, bitmap: DecodedBitmap) -> ImageId {
        self.bitmaps.insert(bitmap)
    }

    /// Computes the incremental bitmap sync plan and returns newly registered/updated RGBA assets.
    pub fn take_pending_bitmap_uploads(&mut self) -> Vec<UploadedBitmapAsset> {
        let delta = self.bitmaps.sync_delta(&mut self.bitmap_sync, false);
        delta
            .uploads
            .into_iter()
            .map(|(id, bitmap)| UploadedBitmapAsset {
                id,
                width: bitmap.width(),
                height: bitmap.height(),
                rgba: bitmap.rgba().to_vec(),
            })
            .collect()
    }

    /// Attaches a new heterogeneous preview device session and produces its initial frame without
    /// altering the host thread's [`ironside_widget::ThemeState`].
    pub fn attach_session(
        &mut self,
        session_id: u64,
        viewport: RemoteViewportSpec,
    ) -> Result<RemoteSessionFrame, Error> {
        let mut controller = AppController::new();
        let font_scale = if viewport.font_scale.is_finite() && viewport.font_scale > 0.0 {
            viewport.font_scale.clamp(0.5, 3.0)
        } else {
            1.0
        };
        with_target_platform(viewport.target_platform, || {
            let _theme = ThemeStateGuard::apply(
                Some(viewport.dark_mode),
                font_scale,
                viewport.reduce_motion,
                false,
            );
            match &self.source {
                RunnerSource::SharedKernel {
                    kernel, metrics, ..
                } => {
                    controller.start_with_kernel(
                        kernel.clone(),
                        Actor::human(format!("preview-device-{session_id}")),
                        *metrics,
                        ViewOverrideRegistry::new(),
                    );
                }
                RunnerSource::ComponentFactory(factory) => {
                    controller.start(BoxedComponent(factory()));
                }
            }
        });
        controller.attach_remote_preview(
            viewport.logical_width,
            viewport.logical_height,
            viewport.scale_factor,
        )?;
        controller.apply_remote_viewport(&viewport);
        let scene = controller.render_remote_scene(true).unwrap_or_default();
        let mut guard = NativeControlGuard::new();
        let native_controls = reconcile_session_controls(&mut guard, &controller);
        let rev = controller.revision().map(|r| r.value()).unwrap_or(0);
        self.sessions.insert(session_id, controller);
        self.guards.insert(session_id, guard);
        Ok(RemoteSessionFrame {
            session_id,
            kernel_revision: rev,
            scene,
            native_controls,
        })
    }

    pub fn detach_session(&mut self, session_id: u64) -> bool {
        self.guards.remove(&session_id);
        self.sessions.remove(&session_id).is_some()
    }

    pub fn session_count(&self) -> usize {
        self.sessions.len()
    }

    pub fn session_ids(&self) -> Vec<u64> {
        let mut ids: Vec<u64> = self.sessions.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    pub fn controller(&self, session_id: u64) -> Option<&AppController> {
        self.sessions.get(&session_id)
    }

    pub fn controller_mut(&mut self, session_id: u64) -> Option<&mut AppController> {
        self.sessions.get_mut(&session_id)
    }

    pub fn update_viewport(&mut self, session_id: u64, viewport: &RemoteViewportSpec) -> bool {
        let Some(ctrl) = self.sessions.get_mut(&session_id) else {
            return false;
        };
        ctrl.apply_remote_viewport(viewport);
        true
    }

    pub fn dispatch_touch(&mut self, session_id: u64, phase: TouchPhase, x: f32, y: f32) -> bool {
        self.sessions.get_mut(&session_id).is_some_and(|ctrl| {
            ctrl.with_remote_context(false, |c| {
                let scale = c.app().map_or(1.0, |a| a.scale_factor());
                c.on_touch(phase, x * scale, y * scale)
            })
        })
    }

    pub fn dispatch_scroll(
        &mut self,
        session_id: u64,
        x: f32,
        y: f32,
        delta_x: f32,
        delta_y: f32,
    ) -> bool {
        self.sessions.get_mut(&session_id).is_some_and(|ctrl| {
            ctrl.with_remote_context(false, |c| {
                let Some(app) = c.app.as_mut() else {
                    return false;
                };
                let scale = f64::from(app.scale_factor());
                app.handle_physical_wheel(
                    f64::from(x) * scale,
                    f64::from(y) * scale,
                    ScrollDelta::Pixels(delta_x, delta_y),
                    KeyModifiers::default(),
                )
            })
        })
    }

    pub fn dispatch_ime_preedit(
        &mut self,
        session_id: u64,
        text: &str,
        cursor: Option<usize>,
    ) -> bool {
        self.sessions.get_mut(&session_id).is_some_and(|ctrl| {
            ctrl.with_remote_context(false, |c| c.on_ime_preedit(text, cursor.map(|p| (p, p))))
        })
    }

    pub fn dispatch_ime_commit(&mut self, session_id: u64, text: &str) -> bool {
        self.sessions
            .get_mut(&session_id)
            .is_some_and(|ctrl| ctrl.with_remote_context(false, |c| c.on_text_input(text)))
    }

    pub fn set_keyboard_height(&mut self, session_id: u64, height: f32) -> bool {
        self.sessions.get_mut(&session_id).is_some_and(|ctrl| {
            ctrl.with_remote_context(false, |c| {
                let _ = c.set_soft_keyboard_height(height);
                true
            })
        })
    }

    pub fn dispatch_native_control_envelope(
        &mut self,
        session_id: u64,
        envelope: NativeControlEventEnvelope,
    ) -> bool {
        let Some(ctrl) = self.sessions.get_mut(&session_id) else {
            return false;
        };
        let guard = self.guards.entry(session_id).or_default();
        if !guard.validate_inbound(&envelope).is_accepted() {
            return false;
        }
        ctrl.with_remote_context(false, |c| {
            c.app
                .as_mut()
                .is_some_and(|app| app.dispatch_native_control_event(envelope.event))
        })
    }

    pub fn dispatch_native_control_event(
        &mut self,
        session_id: u64,
        event: NativeControlEvent,
    ) -> bool {
        self.dispatch_native_control_envelope(
            session_id,
            NativeControlEventEnvelope::new(event, 0, 0),
        )
    }

    pub fn dispatch_native_control_event_json(&mut self, session_id: u64, json: &str) -> bool {
        let Ok(envelope) = serde_json::from_str::<NativeControlEventEnvelope>(json) else {
            return false;
        };
        self.dispatch_native_control_envelope(session_id, envelope)
    }

    /// Renders a single attached session's latest `RenderScene` and guarded `.native()` snapshot.
    pub fn render_session(&mut self, session_id: u64, force: bool) -> Option<RemoteSessionFrame> {
        let ctrl = self.sessions.get_mut(&session_id)?;
        let scene = ctrl.render_remote_scene(force)?;
        let guard = self.guards.entry(session_id).or_default();
        let native_controls = reconcile_session_controls(guard, ctrl);
        let rev = ctrl.revision().map(|r| r.value()).unwrap_or(0);
        Some(RemoteSessionFrame {
            session_id,
            kernel_revision: rev,
            scene,
            native_controls,
        })
    }

    /// Synchronizes all attached device controllers against the shared kernel (if any) and returns
    /// fresh frames for every dirty session (or all sessions when `force_all` is true).
    pub fn render_dirty_sessions(&mut self, force_all: bool) -> Vec<RemoteSessionFrame> {
        let kernel_dirty = self.take_kernel_dirty();
        let force = force_all || kernel_dirty;
        let session_ids = self.session_ids();
        let mut frames = Vec::new();
        for session_id in session_ids {
            if let Some(frame) = self.render_session(session_id, force) {
                frames.push(frame);
            }
        }
        frames
    }
}

fn reconcile_session_controls(
    guard: &mut NativeControlGuard,
    ctrl: &AppController,
) -> Vec<NativeControlSnapshot> {
    let mut controls = ctrl.collect_native_controls();
    let _ = guard.reconcile_snapshots(&mut controls, |wid: WidgetId| {
        ctrl.app()
            .and_then(|app| app.runtime().widget_tree())
            .and_then(|tree| tree.get(wid))
            .and_then(|w| w.semantic_key().map(|k| k.as_str().to_string()))
    });
    controls
}
