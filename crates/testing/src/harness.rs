//! Core headless [`TestHarness`] coordinator driving runtime, layout, kernel, virtual clock,
//! and memory OS/clipboard doubles (ADR-0037 §1).

use std::sync::Arc;
use std::time::Duration;

use ironside_core::agent::{ActionRequest, Actor, ApprovalDecision, ApprovalId, DispatchOutcome};
use ironside_core::component::{Clipboard, ClipboardText, Component};
use ironside_core::geometry::Size;
use ironside_core::os_capabilities::MemoryOsCapabilities;
use ironside_core::scene::RenderScene;
use ironside_core::semantic::SemanticKey;
use ironside_core::types::WidgetId;
use ironside_engine::layout::{
    Constraints, LayoutTree, MonospaceTextMeasurer, SceneBuilder, TextMeasurer,
};
use ironside_engine::runtime::{DisplayRefreshRate, MemoryClipboard, Runtime};
use ironside_kernel::{
    AgentKernel, ApprovalResolution, KernelApp, KernelAppMetadata, KernelConfig, KernelHandle,
    KernelMountError,
};
use ironside_render_terminal::TerminalTextMeasurer;
use ironside_widget::{
    KernelSurface, WidgetActionCommand, WidgetSurfaceApp, WidgetSurfaceBridge, WidgetSurfaceQueue,
};

use crate::config::{HarnessConfig, HarnessError, IdleReport, KernelAttachment};
use crate::trace::{TraceAction, UiInteractionTrace};

pub struct TestHarness {
    pub(super) runtime: Runtime,
    pub(super) layout: LayoutTree,
    pub(super) viewport: Size<f32>,
    pub(super) scale_factor: f32,
    pub(super) root_id: WidgetId,
    pub(super) root_key: SemanticKey,
    pub(super) root_label: String,
    pub(super) clipboard: Arc<MemoryClipboard>,
    pub(super) os_capabilities: Arc<MemoryOsCapabilities>,
    pub(super) kernel: KernelAttachment,
    pub(super) terminal_mode: bool,
    pub(super) terminal_size: Option<(usize, usize)>,
    pub(super) trace: UiInteractionTrace,
    pub(super) recording: bool,
    pub(super) replaying: bool,
}

impl TestHarness {
    /// Mounts any [`Component`] at the default `800×600` (`1.0×`) logical viewport.
    pub fn mount<C: Component>(root: C) -> Self {
        Self::mount_with_config(root, HarnessConfig::default())
    }

    /// Mounts any [`Component`] with explicit viewport, scale factor, and recorder configuration.
    pub fn mount_with_config<C: Component>(root: C, config: HarnessConfig) -> Self {
        Self::mount_internal(root, config, KernelAttachment::None)
    }

    /// Mounts any [`Component`] paired with a live headless [`WidgetSurfaceApp`] backed by
    /// `AgentKernel`, automatically syncing projected `SemanticTree` revisions on every update.
    pub fn mount_component_with_kernel<C: Component>(
        root: C,
        kernel_config: KernelConfig,
        config: HarnessConfig,
    ) -> Result<Self, HarnessError> {
        let queue = WidgetSurfaceQueue::new();
        let metadata =
            KernelAppMetadata::new("harness-widget-surface", &config.root_label, "0.1.0");
        let app = WidgetSurfaceApp::new(
            metadata,
            config.root_key.clone(),
            config.root_label.clone(),
            queue.clone(),
        )?;
        let kernel = AgentKernel::mount_with_config(app, kernel_config)
            .map_err(|err| HarnessError::Runtime(err.to_string()))?;
        let handle = KernelHandle::local(kernel);
        let bridge = WidgetSurfaceBridge::new(
            handle.clone(),
            queue,
            config.root_key.clone(),
            config.root_label.clone(),
        );
        let mut harness = Self::mount_internal(
            root,
            config,
            KernelAttachment::WidgetSurface { handle, bridge },
        );
        harness.sync_kernel()?;
        Ok(harness)
    }

    /// Mounts any [`KernelApp`] through a local single-writer [`AgentKernel`] and
    /// [`KernelSurface`] projection.
    pub fn mount_kernel_app<A: KernelApp + Send + 'static>(
        app: A,
        kernel_config: KernelConfig,
        config: HarnessConfig,
    ) -> Result<Self, KernelMountError> {
        let kernel = AgentKernel::mount_with_config(app, kernel_config)?;
        let handle = KernelHandle::local(kernel);
        Ok(Self::mount_kernel_handle(handle, config))
    }

    /// Mounts an existing [`KernelHandle`] through [`KernelSurface`] so tests can also inject
    /// concurrent Agent actions or custom persistent stores through the shared handle.
    pub fn mount_kernel_handle(handle: KernelHandle, config: HarnessConfig) -> Self {
        let (surface, sync) = KernelSurface::attach(
            handle.clone(),
            config.actor.clone(),
            config.metrics,
            config.overrides.clone(),
        );
        Self::mount_internal(
            surface,
            config,
            KernelAttachment::KernelSurface { handle, sync },
        )
    }

    fn mount_internal<C: Component>(
        root: C,
        config: HarnessConfig,
        kernel: KernelAttachment,
    ) -> Self {
        let clipboard = Arc::new(MemoryClipboard::new());
        let os_capabilities = Arc::new(MemoryOsCapabilities::new());
        let mut runtime = Runtime::new();
        runtime.set_clipboard(Arc::clone(&clipboard) as Arc<dyn Clipboard>);
        let root_id = runtime.mount(root);

        let scale_factor = sanitize_scale(config.scale_factor);
        let viewport = Size::new(
            config.viewport.width.max(1.0),
            config.viewport.height.max(1.0),
        );
        let trace = UiInteractionTrace::new(viewport, scale_factor);

        let mut harness = Self {
            runtime,
            layout: LayoutTree::new(),
            viewport,
            scale_factor,
            root_id,
            root_key: config.root_key,
            root_label: config.root_label,
            clipboard,
            os_capabilities,
            kernel,
            terminal_mode: config.terminal_mode,
            terminal_size: config.terminal_size,
            trace,
            recording: config.record_trace,
            replaying: false,
        };
        harness.relayout();
        harness
    }

    pub const fn root_id(&self) -> WidgetId {
        self.root_id
    }

    pub const fn viewport(&self) -> Size<f32> {
        self.viewport
    }

    pub const fn scale_factor(&self) -> f32 {
        self.scale_factor
    }

    pub fn set_scale_factor(&mut self, scale_factor: f32) {
        self.scale_factor = sanitize_scale(scale_factor);
    }

    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }

    pub fn runtime_mut(&mut self) -> &mut Runtime {
        &mut self.runtime
    }

    pub fn layout(&self) -> &LayoutTree {
        &self.layout
    }

    /// Returns the virtual [`MemoryClipboard`] attached to the runtime.
    pub fn clipboard(&self) -> Arc<MemoryClipboard> {
        Arc::clone(&self.clipboard)
    }

    pub fn clipboard_text(&self) -> Option<String> {
        match self.clipboard.read_text() {
            ClipboardText::Ready(text) => text,
            ClipboardText::Deferred => None,
        }
    }

    pub fn set_clipboard_text(&self, text: &str) {
        self.clipboard.write_text(text);
    }

    /// Returns the virtual [`MemoryOsCapabilities`] double owned by this harness.
    pub fn os_capabilities(&self) -> Arc<MemoryOsCapabilities> {
        Arc::clone(&self.os_capabilities)
    }

    pub fn kernel_handle(&self) -> Option<&KernelHandle> {
        match &self.kernel {
            KernelAttachment::None => None,
            KernelAttachment::KernelSurface { handle, .. }
            | KernelAttachment::WidgetSurface { handle, .. } => Some(handle),
        }
    }

    /// Dispatches an [`ActionRequest`] directly against the attached `AgentKernel` and refreshes
    /// the projected UI surface and layout.
    pub fn dispatch_kernel_action(
        &mut self,
        request: ActionRequest,
    ) -> Result<DispatchOutcome, HarnessError> {
        let handle = self
            .kernel_handle()
            .ok_or(HarnessError::NoKernelAttached)?
            .clone();
        let outcome = handle.dispatch(request).wait()?;
        self.sync_kernel()?;
        Ok(outcome)
    }

    /// Resolves a pending approval on the attached `AgentKernel` and refreshes the UI surface.
    pub fn decide_approval(
        &mut self,
        id: ApprovalId,
        decided_by: Actor,
        decision: ApprovalDecision,
    ) -> Result<ApprovalResolution, HarnessError> {
        let handle = self
            .kernel_handle()
            .ok_or(HarnessError::NoKernelAttached)?
            .clone();
        let resolution = handle.decide_approval(id, decided_by, decision).wait()?;
        self.sync_kernel()?;
        Ok(resolution)
    }

    /// Drains queued Agent actions when mounted via [`Self::mount_component_with_kernel`].
    pub fn drain_widget_actions(&self) -> Vec<WidgetActionCommand> {
        match &self.kernel {
            KernelAttachment::WidgetSurface { bridge, .. } => bridge.drain_actions(),
            _ => Vec::new(),
        }
    }

    /// Pulls or pushes kernel state, runs reactive reconciliation, and recomputes Taffy layout.
    pub fn sync_kernel(&mut self) -> Result<(), HarnessError> {
        match &mut self.kernel {
            KernelAttachment::None => {}
            KernelAttachment::KernelSurface { sync, .. } => {
                sync.sync_now();
            }
            KernelAttachment::WidgetSurface { bridge, .. } => {
                self.runtime.update();
                let _ = bridge.sync_from_runtime(&self.runtime)?;
            }
        }
        self.update();
        Ok(())
    }

    /// Reconciles reactive signal changes and recomputes Taffy layout.
    pub fn update(&mut self) {
        if let KernelAttachment::KernelSurface { sync, .. } = &self.kernel {
            sync.sync_now();
        }
        self.runtime.update();
        if let KernelAttachment::WidgetSurface { bridge, .. } = &mut self.kernel {
            let _ = bridge.sync_from_runtime(&self.runtime);
        }
        self.relayout();
    }

    pub(crate) fn relayout(&mut self) {
        let Some(tree) = self.runtime.widget_tree() else {
            return;
        };
        self.layout.sync_widget_tree(tree);
        if self.terminal_mode {
            let measurer = TerminalTextMeasurer;
            self.layout
                .compute(Constraints::tight(self.viewport), &measurer);
        } else {
            let measurer = MonospaceTextMeasurer::default();
            self.layout
                .compute(Constraints::tight(self.viewport), &measurer);
        }
    }

    pub(crate) fn active_measurer(&self) -> Box<dyn TextMeasurer> {
        if self.terminal_mode {
            Box::new(TerminalTextMeasurer)
        } else {
            Box::new(MonospaceTextMeasurer::default())
        }
    }

    /// Resizes the logical viewport, recomputes layout, and records the resize when tracing.
    pub fn resize(&mut self, viewport: Size<f32>) {
        let width = viewport.width.max(1.0);
        let height = viewport.height.max(1.0);
        self.record_action(TraceAction::Resize { width, height });
        self.viewport = Size::new(width, height);
        self.relayout();
    }

    pub fn set_reduced_motion(&mut self, enabled: bool) {
        self.runtime.set_reduced_motion(enabled);
        self.update();
    }

    pub fn set_display_refresh_rate(&mut self, rate: DisplayRefreshRate) {
        self.runtime.set_display_refresh_rate(rate);
    }

    /// Current virtual monotonic clock time.
    pub const fn now(&self) -> Duration {
        self.runtime.now()
    }

    /// Current virtual monotonic clock time in nanoseconds.
    pub fn now_ns(&self) -> u64 {
        self.runtime.now_ns()
    }

    /// Earliest pending runtime wakeup deadline, or `None` when completely idle.
    pub fn next_deadline(&self) -> Option<Duration> {
        self.runtime.next_deadline()
    }

    pub fn next_deadline_ns(&self) -> Option<u64> {
        self.runtime.next_deadline_ns()
    }

    /// Advances the virtual monotonic clock by `delta`, firing timers/transitions and re-laying out.
    pub fn advance(&mut self, delta: Duration) -> usize {
        let delta_ns = u64::try_from(delta.as_nanos()).unwrap_or(u64::MAX);
        self.record_action(TraceAction::AdvanceTime { delta_ns });
        let target = self.runtime.now().saturating_add(delta);
        let fired = self.runtime.advance_time(target);
        self.update();
        fired
    }

    /// Advances the virtual monotonic clock monotonically to `target` timestamp.
    pub fn advance_to(&mut self, target: Duration) -> usize {
        let delta = target.saturating_sub(self.runtime.now());
        self.advance(delta)
    }

    /// Steps the virtual monotonic clock across pending deadlines until `next_deadline()` becomes
    /// `None` or `max_steps` iterations have been executed.
    pub fn run_until_idle(&mut self, max_steps: usize) -> IdleReport {
        let start = self.runtime.now();
        let mut steps = 0usize;
        let min_step = Duration::from_nanos(self.runtime.frame_interval_ns().max(1_000_000));

        while steps < max_steps {
            let Some(deadline) = self.runtime.next_deadline() else {
                return IdleReport {
                    steps,
                    elapsed: self.runtime.now().saturating_sub(start),
                    settled: true,
                    remaining_deadline: None,
                };
            };
            let now = self.runtime.now();
            let target = if deadline > now {
                deadline
            } else {
                now.saturating_add(min_step)
            };
            let delta = target.saturating_sub(now);
            let delta_ns = u64::try_from(delta.as_nanos()).unwrap_or(u64::MAX);
            self.record_action(TraceAction::AdvanceTime { delta_ns });
            let _ = self.runtime.advance_time(target);
            self.update();
            steps += 1;
        }

        let remaining = self.runtime.next_deadline();
        IdleReport {
            steps,
            elapsed: self.runtime.now().saturating_sub(start),
            settled: remaining.is_none(),
            remaining_deadline: remaining,
        }
    }

    /// Builds the current frame's [`RenderScene`] including interaction states, scroll offsets,
    /// active motion transitions, and overlays.
    pub fn scene(&self) -> RenderScene {
        let measurer = self.active_measurer();
        SceneBuilder::build_for_runtime_with_measurer(
            &self.runtime,
            &self.layout,
            measurer.as_ref(),
        )
        .unwrap_or_default()
    }

    /// Invokes a custom renderer callback with the current `RenderScene`, logical viewport, and
    /// `scale_factor`.
    pub fn render_with<R>(&self, f: impl FnOnce(&RenderScene, Size<f32>, f32) -> R) -> R {
        let scene = self.scene();
        f(&scene, self.viewport, self.scale_factor)
    }

    pub(crate) fn record_action(&mut self, action: TraceAction) {
        if self.recording && !self.replaying {
            self.trace.actions.push(action);
        }
    }
}

pub(crate) fn sanitize_scale(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}
