//! Child-process Live Preview loopback IPC bridge (`#[cfg(feature = "debug")]`, ADR-0042 / ADR-0053).
//!
//! Drives one independent headless [`crate::app_controller::AppController`] per connected mobile
//! session via [`crate::app_controller::MultiViewportPreviewRunner`] sharing one [`KernelHandle`]
//! (or component factory), so remote device viewports, DPI, safe areas, dark/light schemes, and
//! Dynamic Type never overwrite the host developer's local [`DesktopApp`] window.

mod dispatch;

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use ironside_core::native_control::NativeControlGuard;
use ironside_devtools::preview::{
    AppToRelayMsg, PreviewInputEvent, PreviewIpcClient, RelayToAppMsg, ViewportMetrics,
};
use ironside_engine::layout::{LayoutTree, SceneBuilder};

use super::DesktopApp;
use dispatch::{
    dispatch_standalone_input, reconcile_desktop_controls, sync_desktop_kernel, sync_scratch_layout,
};

#[cfg(feature = "app-controller")]
use {
    super::a11y::DesktopA11yBridge,
    crate::app_controller::MultiViewportPreviewRunner,
    dispatch::{dispatch_runner_input, viewport_metrics_to_spec},
    ironside_core::component::Component,
    ironside_kernel::KernelHandle,
    ironside_widget::semantic_surface::SemanticRenderMetrics,
};

const MAX_MESSAGES_PER_PUMP: usize = 64;
const IPC_POLL_TIMEOUT: Duration = Duration::from_millis(1);

/// Summary of one non-blocking [`PreviewIpcBridge::pump`] cycle.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PreviewPumpResult {
    pub messages_processed: usize,
    pub frames_sent: usize,
    pub shutdown_requested: bool,
    pub app_mutated: bool,
}

/// Live Preview IPC bridge streaming per-device isolated `RenderScene` frames to `PreviewIpcHost`
/// without mutating the local [`DesktopApp`] viewport or theme.
pub struct PreviewIpcBridge {
    client: PreviewIpcClient,
    sessions: BTreeMap<u64, ViewportMetrics>,
    #[cfg(feature = "app-controller")]
    runner: Option<MultiViewportPreviewRunner>,
    /// Per-session scratch layouts used only for standalone apps without a kernel/factory.
    scratch_layouts: BTreeMap<u64, LayoutTree>,
    /// Per-session native control guards used for standalone apps without a runner.
    scratch_guards: BTreeMap<u64, NativeControlGuard>,
    last_broadcast_generation: u64,
    last_broadcast_revision: u64,
}

#[cfg(feature = "app-controller")]
impl PreviewIpcBridge {
    pub fn connect_with_kernel(
        addr: &str,
        secret: &str,
        kernel: KernelHandle,
        metrics: SemanticRenderMetrics,
    ) -> Result<Self, String> {
        let r = MultiViewportPreviewRunner::with_shared_kernel(kernel, metrics);
        Ok(Self::connect(addr, secret)?.with_runner(r))
    }

    pub fn connect_with_component_factory<F, C>(
        addr: &str,
        secret: &str,
        factory: F,
    ) -> Result<Self, String>
    where
        F: Fn() -> C + Send + Sync + 'static,
        C: Component + 'static,
    {
        let r = MultiViewportPreviewRunner::with_component_factory(factory);
        Ok(Self::connect(addr, secret)?.with_runner(r))
    }

    pub fn with_runner(mut self, runner: MultiViewportPreviewRunner) -> Self {
        self.runner = Some(runner);
        self
    }

    pub fn runner(&self) -> Option<&MultiViewportPreviewRunner> {
        self.runner.as_ref()
    }

    pub fn runner_mut(&mut self) -> Option<&mut MultiViewportPreviewRunner> {
        self.runner.as_mut()
    }
}

impl PreviewIpcBridge {
    pub fn from_env() -> Result<Option<Self>, String> {
        Ok(PreviewIpcClient::from_env()?.map(Self::from_client))
    }

    /// Connects to `PreviewIpcHost`; auto-attaches a shared [`MultiViewportPreviewRunner`] when
    /// pumped against a kernel-backed [`DesktopApp`].
    pub fn connect(addr: &str, secret: &str) -> Result<Self, String> {
        Ok(Self::from_client(PreviewIpcClient::connect(addr, secret)?))
    }

    fn from_client(client: PreviewIpcClient) -> Self {
        Self {
            client,
            sessions: BTreeMap::new(),
            #[cfg(feature = "app-controller")]
            runner: None,
            scratch_layouts: BTreeMap::new(),
            scratch_guards: BTreeMap::new(),
            last_broadcast_generation: u64::MAX,
            last_broadcast_revision: u64::MAX,
        }
    }

    pub fn active_session_count(&self) -> usize {
        self.sessions.len()
    }

    pub fn active_session_ids(&self) -> Vec<u64> {
        self.sessions.keys().copied().collect()
    }

    /// Drains relay messages, routes each device's viewport and input to its isolated headless
    /// controller, syncs shared kernel revisions with `app`, and streams tailored `RenderScene`
    /// frames without altering `app`'s viewport or theme.
    pub fn pump(
        &mut self,
        app: &mut DesktopApp,
        kernel_revision: u64,
    ) -> Result<PreviewPumpResult, String> {
        #[cfg(feature = "app-controller")]
        if self.runner.is_none()
            && let Some(DesktopA11yBridge::Kernel { sync, .. }) = app.a11y.as_ref()
        {
            self.runner = Some(MultiViewportPreviewRunner::with_shared_kernel(
                sync.kernel().clone(),
                SemanticRenderMetrics::mobile(),
            ));
        }

        let mut result = PreviewPumpResult::default();
        let mut sent = BTreeSet::<u64>::new();
        let (mut broadcast, mut input_mutated, mut used_runner) = (false, false, false);

        use RelayToAppMsg as M;
        for _ in 0..MAX_MESSAGES_PER_PUMP {
            let Some(msg) = self.client.recv_timeout(IPC_POLL_TIMEOUT)? else {
                break;
            };
            result.messages_processed += 1;
            match msg {
                M::AuthAck => {}
                M::SessionConnected {
                    session_id: sid,
                    viewport: vp,
                }
                | M::ViewportChanged {
                    session_id: sid,
                    viewport: vp,
                } => {
                    self.upsert_session(sid, vp)?;
                    if self.send_session_frame(sid, app, kernel_revision, &mut used_runner)? {
                        result.frames_sent += 1;
                        sent.insert(sid);
                    }
                }
                M::InputBatch {
                    session_id: sid,
                    events,
                } => {
                    if !events.is_empty() {
                        self.dispatch_session_inputs(app, sid, events);
                        let _ = app.flush_external_updates();
                        input_mutated = true;
                        broadcast = true;
                        sent.clear();
                    }
                    let (_, rev) = sync_desktop_kernel(app, input_mutated);
                    let eff_rev = rev.unwrap_or(kernel_revision);
                    if self.sessions.contains_key(&sid)
                        && self.send_session_frame(sid, app, eff_rev, &mut used_runner)?
                    {
                        result.frames_sent += 1;
                        sent.insert(sid);
                    }
                }
                M::SessionDisconnected { session_id: sid } => {
                    self.sessions.remove(&sid);
                    self.scratch_layouts.remove(&sid);
                    self.scratch_guards.remove(&sid);
                    sent.remove(&sid);
                    #[cfg(feature = "app-controller")]
                    if let Some(r) = self.runner.as_mut() {
                        r.detach_session(sid);
                    }
                }
                M::ReloadAssets { .. } | M::ResetState => {
                    let _ = app.flush_external_updates();
                    app.request_redraw();
                    result.app_mutated = true;
                    broadcast = true;
                    sent.clear();
                }
                M::KernelRpcRequest { request_id, .. } => {
                    self.client.send(&AppToRelayMsg::KernelRpcResponse {
                        request_id,
                        response_json: format!(
                            r#"{{"jsonrpc":"2.0","id":{request_id},"error":{{"code":-32601,"message":"kernel RPC requires kernel-backed session"}}}}"#
                        ),
                    })?;
                }
                M::Shutdown => {
                    result.shutdown_requested = true;
                    break;
                }
            }
        }
        if result.shutdown_requested {
            return Ok(result);
        }

        #[cfg(feature = "app-controller")]
        let runner_dirty = self.runner.as_ref().is_some_and(|r| r.take_kernel_dirty());
        #[cfg(not(feature = "app-controller"))]
        let runner_dirty = false;
        let (kernel_synced, desktop_rev) = sync_desktop_kernel(app, input_mutated || runner_dirty);
        let flushed = app.flush_external_updates();
        let desktop_flushed = flushed && (!used_runner || input_mutated || runner_dirty);
        if input_mutated || kernel_synced || desktop_flushed {
            result.app_mutated = true;
            app.request_redraw();
        }

        let effective_rev = desktop_rev.unwrap_or(kernel_revision);
        let changed = broadcast
            || runner_dirty
            || kernel_synced
            || desktop_flushed
            || (result.frames_sent == 0
                && (app.scene_generation() != self.last_broadcast_generation
                    || effective_rev != self.last_broadcast_revision));
        if !self.sessions.is_empty() && changed {
            for sid in self.active_session_ids() {
                if !sent.contains(&sid)
                    && self.send_session_frame(sid, app, effective_rev, &mut used_runner)?
                {
                    result.frames_sent += 1;
                }
            }
            if used_runner {
                let _ = app.flush_external_updates();
            }
        }

        self.last_broadcast_generation = app.scene_generation();
        self.last_broadcast_revision = effective_rev;
        Ok(result)
    }

    fn upsert_session(&mut self, sid: u64, vp: ViewportMetrics) -> Result<(), String> {
        self.sessions.insert(sid, vp.clone());
        #[cfg(feature = "app-controller")]
        if let Some(r) = self.runner.as_mut() {
            let spec = viewport_metrics_to_spec(&vp);
            if !r.update_viewport(sid, &spec) {
                r.attach_session(sid, spec)
                    .map_err(|e| format!("failed to attach preview session {sid}: {e}"))?;
            }
        }
        Ok(())
    }

    fn dispatch_session_inputs(
        &mut self,
        app: &mut DesktopApp,
        sid: u64,
        events: Vec<PreviewInputEvent>,
    ) {
        #[cfg(feature = "app-controller")]
        if let Some(r) = self.runner.as_mut() {
            for ev in events {
                dispatch_runner_input(r, sid, ev);
            }
            return;
        }
        let Some(vp) = self.sessions.get(&sid).cloned() else {
            return;
        };
        let scratch = self.scratch_layouts.entry(sid).or_default();
        let guard = self.scratch_guards.entry(sid).or_default();
        let safe = sync_scratch_layout(app, scratch, &vp);
        for ev in events {
            dispatch_standalone_input(app, scratch, guard, safe, ev);
        }
    }

    fn send_session_frame(
        &mut self,
        sid: u64,
        app: &mut DesktopApp,
        fallback_rev: u64,
        used_runner: &mut bool,
    ) -> Result<bool, String> {
        #[cfg(feature = "app-controller")]
        if let Some(r) = self.runner.as_mut() {
            let Some(f) = r.render_session(sid, true) else {
                return Ok(false);
            };
            *used_runner = true;
            let rev = if r.is_kernel_backed() {
                f.kernel_revision
            } else {
                fallback_rev
            };
            return self.write_session_frame(sid, rev, f.scene, f.native_controls);
        }
        let _ = used_runner;
        let Some(vp) = self.sessions.get(&sid).cloned() else {
            return Ok(false);
        };
        let scratch = self.scratch_layouts.entry(sid).or_default();
        let s = sync_scratch_layout(app, scratch, &vp);
        let prev = app.runtime().viewport_offset();
        app.runtime_mut().set_viewport_offset((s.left, s.top));
        let scene =
            SceneBuilder::build_for_runtime_with_measurer(app.runtime(), scratch, &app.measurer)
                .unwrap_or_default();
        app.runtime_mut().set_viewport_offset(prev);
        let guard = self.scratch_guards.entry(sid).or_default();
        let native_controls = reconcile_desktop_controls(guard, app);
        self.write_session_frame(sid, fallback_rev, scene, native_controls)
    }

    fn write_session_frame(
        &mut self,
        session_id: u64,
        kernel_revision: u64,
        scene: ironside_core::scene::RenderScene,
        native_controls: Vec<ironside_devtools::preview::PreviewNativeControlItem>,
    ) -> Result<bool, String> {
        self.client.send(&AppToRelayMsg::SessionFrame {
            session_id,
            kernel_revision,
            scene: Box::new(scene),
            native_controls,
        })?;
        Ok(true)
    }
}
