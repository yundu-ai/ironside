//! Agent Kernel attachment, coalesced wakeup callbacks, and approval helpers for `AppController`.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use ironside_core::a11y::{A11yActionRequestDto, A11ySnapshotDto, A11yTreeUpdateDto};
use ironside_core::agent::{
    ActionError, Actor, ApprovalDecision, ApprovalId, ApprovalRecord, Revision,
};
use ironside_core::geometry::Size;
use ironside_kernel::{ApprovalResolution, KernelHandle, KernelSubscription};
use ironside_widget::semantic_surface::{
    A11yDispatchError, A11yDispatchResult, KernelSurface, KernelSurfaceSync, SemanticRenderMetrics,
    ViewOverrideRegistry,
};

use crate::desktop_host::DesktopApp;

use super::{AppController, AppLifecycleState};

/// Thread-safe wakeup callback invoked from the `ironside-agent-kernel` worker thread when new
/// revisions or approvals require a main-thread sync and redraw.
pub type RedrawCallback = Arc<dyn Fn() + Send + Sync + 'static>;

pub(super) struct KernelAttachment {
    pub(super) sync: KernelSurfaceSync,
    pub(super) subscription: Option<KernelSubscription>,
}

impl KernelAttachment {
    pub(super) fn rebind_wakeup(
        &mut self,
        callback: Option<&RedrawCallback>,
        is_paused: &Arc<AtomicBool>,
        wake_pending: &Arc<AtomicBool>,
    ) {
        self.subscription = None;
        self.subscription = Some(match callback {
            Some(cb) => {
                let is_paused = Arc::clone(is_paused);
                let wake_pending = Arc::clone(wake_pending);
                let cb = Arc::clone(cb);
                self.sync.bind_wakeup(move |_event| {
                    if is_paused.load(Ordering::SeqCst) {
                        return;
                    }
                    if !wake_pending.swap(true, Ordering::SeqCst) {
                        cb();
                    }
                })
            }
            // Keep dirty tracking active even when no host wakeup callback is registered
            // (e.g. VSync / CADisplayLink polling hosts calling `sync_if_dirty` / `render_frame`).
            None => self.sync.bind_wakeup(|_event| {}),
        });
    }

    pub(super) fn shutdown(&mut self) {
        self.subscription = None;
        let _ = self.sync.release_active_leases();
    }
}

impl AppController {
    /// Mounts a headless `AgentKernel` via `KernelSurface` without pre-focusing any input widget
    /// (avoiding premature `EditLease` acquisition before user interaction).
    pub fn start_with_kernel(
        &mut self,
        kernel: KernelHandle,
        actor: Actor,
        metrics: SemanticRenderMetrics,
        overrides: ViewOverrideRegistry,
    ) {
        self.cleanup_kernel_attachment();
        let (surface, sync) = KernelSurface::attach(kernel, actor, metrics, overrides);
        let app = DesktopApp::with_kernel_sync(surface, sync.clone(), Size::new(360.0, 640.0), 1.0);
        self.app = Some(app);
        self.touch_active = false;
        self.is_paused.store(false, Ordering::SeqCst);
        self.wake_pending.store(false, Ordering::SeqCst);
        self.state = AppLifecycleState::StartedNoSurface;

        let mut attachment = KernelAttachment {
            sync,
            subscription: None,
        };
        attachment.rebind_wakeup(
            self.redraw_callback.as_ref(),
            &self.is_paused,
            &self.wake_pending,
        );
        self.kernel = Some(attachment);
    }

    /// Registers or replaces the thread-safe redraw wakeup callback.
    ///
    /// Any existing `KernelSubscription` is dropped before replacing the stored closure so
    /// in-flight callbacks finish before the previous closure's resources are dropped.
    pub fn set_redraw_callback<F>(&mut self, callback: F)
    where
        F: Fn() + Send + Sync + 'static,
    {
        if let Some(attachment) = self.kernel.as_mut() {
            attachment.subscription = None;
        }
        self.wake_pending.store(false, Ordering::SeqCst);
        let cb: RedrawCallback = Arc::new(callback);
        self.redraw_callback = Some(Arc::clone(&cb));
        if let Some(app) = self.app.as_ref() {
            let is_paused = Arc::clone(&self.is_paused);
            app.ui_proxy().set_wakeup(move || {
                if !is_paused.load(Ordering::SeqCst) {
                    cb();
                }
            });
        }
        if let Some(attachment) = self.kernel.as_mut() {
            attachment.rebind_wakeup(
                self.redraw_callback.as_ref(),
                &self.is_paused,
                &self.wake_pending,
            );
        }
    }

    /// Unregisters the redraw callback, silently awaiting any in-flight worker callback before
    /// dropping the closure while preserving dirty-flag tracking.
    pub fn clear_redraw_callback(&mut self) {
        if let Some(attachment) = self.kernel.as_mut() {
            attachment.subscription = None;
        }
        self.wake_pending.store(false, Ordering::SeqCst);
        self.redraw_callback = None;
        if let Some(app) = self.app.as_ref() {
            app.ui_proxy().clear_wakeup();
        }
        if let Some(attachment) = self.kernel.as_mut() {
            attachment.rebind_wakeup(None, &self.is_paused, &self.wake_pending);
        }
    }

    /// Returns a `Send + Clone` UI update proxy for posting cross-thread tasks to this controller
    /// without requiring `AgentKernel` (issue 28).
    pub fn ui_proxy(&self) -> Option<ironside_engine::runtime::UiProxy> {
        self.app.as_ref().map(DesktopApp::ui_proxy)
    }

    /// Drains pending cross-thread UI tasks posted via [`AppController::ui_proxy`].
    pub fn drain_ui_tasks(&mut self) -> bool {
        self.app.as_mut().is_some_and(DesktopApp::drain_ui_tasks)
    }

    /// Pulls external kernel updates into the UI thread projection only if marked dirty.
    pub fn sync_if_dirty(&mut self) -> bool {
        self.wake_pending.store(false, Ordering::SeqCst);
        let (Some(attachment), Some(app)) = (self.kernel.as_ref(), self.app.as_mut()) else {
            return false;
        };
        if attachment.sync.sync_if_dirty() {
            app.flush_external_updates();
            app.request_redraw();
            true
        } else {
            false
        }
    }

    /// Alias for [`Self::sync_if_dirty`].
    pub fn sync_from_kernel_if_dirty(&mut self) -> bool {
        self.sync_if_dirty()
    }

    /// Unconditionally pulls the latest kernel snapshot into the UI projection and flushes layout.
    pub fn sync_now(&mut self) -> bool {
        self.wake_pending.store(false, Ordering::SeqCst);
        let (Some(attachment), Some(app)) = (self.kernel.as_ref(), self.app.as_mut()) else {
            return false;
        };
        let changed = attachment.sync.sync_now();
        if changed {
            app.flush_external_updates();
            app.request_redraw();
        }
        changed
    }

    pub fn kernel_handle(&self) -> Option<&KernelHandle> {
        self.kernel.as_ref().map(|k| k.sync.kernel())
    }

    /// Returns the currently synced kernel [`Revision`], or `None` when not attached to a kernel.
    pub fn revision(&self) -> Option<Revision> {
        self.kernel.as_ref().map(|k| k.sync.revision())
    }

    /// Alias for [`Self::revision`].
    pub fn kernel_revision(&self) -> Option<Revision> {
        self.revision()
    }

    pub fn pending_approvals(&self) -> Vec<ApprovalRecord> {
        self.kernel
            .as_ref()
            .map(|k| k.sync.pending_approvals())
            .unwrap_or_default()
    }

    /// Submits an approval decision as the attached human actor and refreshes the UI tree.
    pub fn decide_approval(
        &mut self,
        id: ApprovalId,
        decision: ApprovalDecision,
    ) -> Result<ApprovalResolution, ActionError> {
        let Some(attachment) = self.kernel.as_ref() else {
            return Err(ActionError::ExecutionFailed {
                reason: "AppController is not attached to an AgentKernel".into(),
            });
        };
        let result = attachment.sync.decide_approval(id, decision);
        self.wake_pending.store(false, Ordering::SeqCst);
        if let Some(app) = self.app.as_mut() {
            app.flush_external_updates();
            app.request_redraw();
        }
        result
    }

    /// Exports a platform-agnostic full accessibility snapshot DTO for mobile / HarmonyOS hosts.
    pub fn export_a11y_snapshot(&self) -> Option<A11ySnapshotDto> {
        self.app.as_ref().and_then(DesktopApp::a11y_snapshot)
    }

    /// Syncs any pending kernel updates and returns the minimal incremental accessibility tree
    /// delta DTO (including live-region announcements), or `None` when nothing changed.
    pub fn take_a11y_update(&mut self) -> Option<A11yTreeUpdateDto> {
        let _ = self.sync_if_dirty();
        self.app
            .as_mut()
            .and_then(|app| app.take_a11y_update(false))
            .map(|update| A11yTreeUpdateDto::from(&update))
    }

    /// Routes an inbound assistive action request from a mobile or HarmonyOS host through
    /// `AgentKernel` governance while in [`AppLifecycleState::Active`] or
    /// [`AppLifecycleState::StartedNoSurface`].
    pub fn dispatch_a11y_action(
        &mut self,
        request: A11yActionRequestDto,
    ) -> Result<A11yDispatchResult, A11yDispatchError> {
        if !matches!(
            self.state,
            AppLifecycleState::Active | AppLifecycleState::StartedNoSurface
        ) {
            return Err(A11yDispatchError::TargetNotFound {
                target_id: request.target_id,
                target_key: request.target_key,
            });
        }
        let _ = self.sync_if_dirty();
        let Some(app) = self.app.as_mut() else {
            return Err(A11yDispatchError::TargetNotFound {
                target_id: request.target_id,
                target_key: request.target_key,
            });
        };
        let result = app.dispatch_a11y_action(request);
        self.wake_pending.store(false, Ordering::SeqCst);
        result
    }
}
