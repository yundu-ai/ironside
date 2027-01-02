//! Headless UI end-to-end test harness (`TestHarness`) and deterministic input trace
//! record/replay (ADR-0037).
//!
//! Lives in Layer 5 (`ironside-devtools`) so production release binaries never depend on test
//! tooling while both framework maintainers and application authors can mount any `Component` or
//! `KernelApp` without a window or GPU, drive semantic-first pointer/keyboard/IME/gesture inputs,
//! advance the virtual monotonic clock, and jointly assert `AgentKernel` state, layout geometry,
//! focus, accessibility projection, and offline rendered frames.

pub mod asserts;
pub mod clock;
pub mod config;
mod geometry;
pub mod input;
pub mod locator;
#[cfg(test)]
mod tests;
pub mod trace;

use std::sync::Arc;

use ironside_core::agent::{ActionRequest, Actor, ApprovalDecision, ApprovalId, DispatchOutcome};
use ironside_core::component::{Clipboard, ClipboardText, Component};
use ironside_core::geometry::Size;
use ironside_core::os_capabilities::MemoryOsCapabilities;
use ironside_core::scene::RenderScene;
use ironside_core::semantic::SemanticKey;
use ironside_core::text::TextLayoutEngine;
use ironside_core::types::WidgetId;
use ironside_engine::layout::{LayoutTree, SceneBuilder};
use ironside_engine::runtime::{MemoryClipboard, Runtime};
use ironside_kernel::{
    AgentKernel, ApprovalResolution, KernelApp, KernelAppMetadata, KernelConfig, KernelHandle,
    KernelMountError,
};
use ironside_widget::semantic_surface::SemanticA11yProjector;
use ironside_widget::{
    KernelSurface, KernelSurfaceSync, WidgetActionCommand, WidgetSurfaceApp, WidgetSurfaceBridge,
    WidgetSurfaceQueue,
};

pub use asserts::{HarnessDigest, MemoryFrame, TerminalFrame, project_semantic_tree_to_a11y};
pub use config::{
    DEFAULT_VIEWPORT_HEIGHT, DEFAULT_VIEWPORT_WIDTH, HarnessConfig, HarnessError, IdleReport,
};
pub use locator::{Locator, NodeHandle};
pub use trace::{
    ReplayReport, TraceAction, TraceKey, TraceModifiers, TracePointerButton, TraceScrollDelta,
    UI_TRACE_FORMAT_VERSION, UiInteractionTrace,
};

use config::sanitize_scale;

pub(super) enum KernelAttachment {
    None,
    KernelSurface {
        handle: KernelHandle,
        sync: KernelSurfaceSync,
    },
    WidgetSurface {
        handle: KernelHandle,
        bridge: WidgetSurfaceBridge,
    },
}

/// Deterministic, zero-window headless UI end-to-end test harness.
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
    pub(super) text_layout_engine: Option<Arc<dyn TextLayoutEngine>>,
    pub(super) kernel: KernelAttachment,
    pub(super) a11y_projector: SemanticA11yProjector,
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
        let clipboard = config
            .clipboard
            .unwrap_or_else(|| Arc::new(MemoryClipboard::new()));
        let os_capabilities = config
            .os_capabilities
            .unwrap_or_else(|| Arc::new(MemoryOsCapabilities::new()));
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
            text_layout_engine: config.text_layout_engine,
            kernel,
            a11y_projector: SemanticA11yProjector::new(),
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

    pub(super) fn record_action(&mut self, action: TraceAction) {
        if self.recording && !self.replaying {
            self.trace.actions.push(action);
        }
    }
}
