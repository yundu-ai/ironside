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
        let Some(app) = self.app.as_mut() else {
            return false;
        };
        let kernel_synced = self
            .kernel
            .as_ref()
            .is_some_and(|attachment| attachment.sync.sync_if_dirty());
        let flushed = app.flush_external_updates();
        if kernel_synced || flushed {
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

    /// Toggles screen-reader activity gating on this mobile / HarmonyOS controller.
    ///
    /// When `false`, incremental accessibility tree projection is bypassed for zero idle overhead.
    pub fn set_screen_reader_active(&mut self, active: bool) {
        self.screen_reader_active = active;
        if let Some(app) = self.app.as_mut() {
            let mut prefs = app.runtime().accessibility_preferences();
            prefs.screen_reader_active = active;
            app.runtime_mut().set_accessibility_preferences(prefs);
        }
    }

    pub const fn is_screen_reader_active(&self) -> bool {
        self.screen_reader_active
    }

    /// Exports a platform-agnostic full accessibility snapshot DTO for mobile / HarmonyOS hosts.
    pub fn export_a11y_snapshot(&self) -> Option<A11ySnapshotDto> {
        self.app.as_ref().and_then(DesktopApp::a11y_snapshot)
    }

    /// Syncs any pending kernel updates and returns the minimal incremental accessibility tree
    /// delta DTO (including live-region announcements), or `None` when no screen reader is active
    /// or nothing changed.
    pub fn take_a11y_update(&mut self) -> Option<A11yTreeUpdateDto> {
        if !self.screen_reader_active {
            return None;
        }
        let _ = self.sync_if_dirty();
        self.app
            .as_mut()
            .and_then(|app| app.take_a11y_update(false))
            .map(|update| A11yTreeUpdateDto::from(&update))
    }

    /// Registers or hot-replaces the synchronous native OS capability host callback used by all
    /// 8 ADR-0035 domains (`{"domain":"...","op":"...","params":{...}}` -> `Option<response_json>`).
    pub fn set_os_capability_callback<F>(&mut self, callback: F)
    where
        F: Fn(&str) -> Option<String> + Send + Sync + 'static,
    {
        self.os_capabilities_kernel
            .app()
            .host()
            .set_callback(callback);
    }

    /// Clears any registered native OS capability host callback.
    pub fn clear_os_capability_callback(&mut self) {
        self.os_capabilities_kernel.app().host().clear_callback();
    }

    /// Returns `true` when a native OS capability host callback is currently registered.
    pub fn has_os_capability_callback(&self) -> bool {
        self.os_capabilities_kernel.app().host().has_callback()
    }

    /// Resolves a pending approval queued in the governed OS capabilities kernel as the human
    /// mobile user, executing the underlying native host callback when approved.
    pub fn decide_os_capability_approval(
        &mut self,
        id: ApprovalId,
        decision: ApprovalDecision,
    ) -> Result<ApprovalResolution, ActionError> {
        self.os_capabilities_kernel.decide_approval(
            id,
            ironside_core::agent::Actor::human("mobile-user"),
            decision,
        )
    }

    /// Dispatches any of the 8 unified ADR-0035 OS capabilities through `AgentKernel` governance
    /// and stores the structured JSON response for retrieval via [`Self::take_os_capability_result_json`].
    /// Returns `0` when applied, `1` when pending approval, `-1` on invalid JSON, or `-2` on deny/error.
    pub fn dispatch_os_capability_json(&mut self, request_json: &str) -> i32 {
        let resp = self.invoke_os_capability_json(request_json);
        let code = serde_json::from_str::<serde_json::Value>(&resp)
            .ok()
            .map_or(-2, |v| {
                if v.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                    if v.get("status").and_then(|s| s.as_str()) == Some("pending_approval") {
                        1
                    } else {
                        0
                    }
                } else if v.get("code").and_then(|s| s.as_str()) == Some("invalid_input") {
                    -1
                } else {
                    -2
                }
            });
        self.last_os_capability_result = Some(resp);
        code
    }

    /// Takes the most recent structured JSON response produced by [`Self::dispatch_os_capability_json`].
    pub fn take_os_capability_result_json(&mut self) -> Option<String> {
        self.last_os_capability_result.take()
    }

    /// Executes any of the 8 unified ADR-0035 OS capabilities through `AgentKernel` governance
    /// (Default-Deny `Capability`, `Approval`, and `Action Log`) via a single declarative JSON
    /// request envelope (`{"action":"os.*","actor":"human"|"agent","params":{...}}`).
    pub fn invoke_os_capability_json(&mut self, request_json: &str) -> String {
        #[derive(serde::Deserialize)]
        struct Envelope {
            action: String,
            #[serde(default)]
            actor: Option<String>,
            #[serde(default)]
            params: serde_json::Value,
        }

        let env: Envelope = match serde_json::from_str(request_json) {
            Ok(parsed) => parsed,
            Err(err) => {
                return serde_json::json!({
                    "ok": false,
                    "code": "invalid_input",
                    "error": err.to_string()
                })
                .to_string();
            }
        };
        let actor = match env.actor.as_deref() {
            Some("agent") => ironside_core::agent::Actor::agent("mobile-agent"),
            _ => ironside_core::agent::Actor::human("mobile-user"),
        };
        let req = ironside_core::agent::ActionRequest::new(actor, env.action, env.params);
        match self.os_capabilities_kernel.dispatch(req) {
            Ok(ironside_core::agent::DispatchOutcome::Applied(outcome)) => serde_json::json!({
                "ok": true,
                "status": "applied",
                "revision": outcome.revision.value(),
                "output": outcome.output,
            })
            .to_string(),
            Ok(ironside_core::agent::DispatchOutcome::PendingApproval(approval)) => {
                serde_json::json!({
                    "ok": true,
                    "status": "pending_approval",
                    "approval_id": approval.id.value(),
                    "action": approval.request.action,
                })
                .to_string()
            }
            Err(err) => serde_json::json!({
                "ok": false,
                "code": "governance_or_execution_error",
                "error": err.to_string(),
            })
            .to_string(),
        }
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
