//! Accessibility projection and assistive-action dispatch bridge attached to [`DesktopApp`].

use ironside_core::a11y::{
    A11yActionRequestDto, A11ySnapshotDto, AccessibilityTree, AccessibilityTreeUpdate,
};
use ironside_core::agent::Actor;
use ironside_core::component::Component;
use ironside_core::geometry::Size;
use ironside_platform::AccessibilityHost;
use ironside_widget::semantic_surface::{
    A11yDispatchError, A11yDispatchResult, KernelSurfaceSync, SemanticA11yDispatcher,
    SemanticA11yProjector,
};

use super::DesktopApp;

pub(super) struct DesktopA11yBridge {
    sync: KernelSurfaceSync,
    projector: SemanticA11yProjector,
    dispatcher: SemanticA11yDispatcher,
}

impl DesktopA11yBridge {
    pub(super) fn new(sync: KernelSurfaceSync) -> Self {
        Self {
            sync,
            projector: SemanticA11yProjector::new(),
            dispatcher: SemanticA11yDispatcher::new(),
        }
    }

    pub(super) fn with_actor(sync: KernelSurfaceSync, actor: Actor) -> Self {
        Self {
            sync,
            projector: SemanticA11yProjector::new(),
            dispatcher: SemanticA11yDispatcher::with_actor(actor),
        }
    }
}

impl DesktopApp {
    /// Mounts `root` alongside a [`KernelSurfaceSync`], enabling deterministic incremental
    /// accessibility projection and assistive-action routing into `AgentKernel`.
    pub fn with_kernel_sync<C: Component>(
        root: C,
        sync: KernelSurfaceSync,
        logical_size: Size<f32>,
        scale_factor: f32,
    ) -> Self {
        let mut app = Self::new(root, logical_size, scale_factor);
        app.attach_kernel_sync(sync);
        app
    }

    /// Attaches (or replaces) the [`KernelSurfaceSync`] used for accessibility projection and
    /// assistive-action dispatch with the default human a11y actor
    /// (`Actor::human("local-user").with_session("a11y")`).
    pub fn attach_kernel_sync(&mut self, sync: KernelSurfaceSync) {
        self.a11y = Some(DesktopA11yBridge::new(sync));
    }

    /// Attaches a [`KernelSurfaceSync`] with an explicit human [`Actor`] for assistive actions.
    pub fn attach_kernel_sync_with_actor(&mut self, sync: KernelSurfaceSync, actor: Actor) {
        self.a11y = Some(DesktopA11yBridge::with_actor(sync, actor));
    }

    /// Computes a fresh [`AccessibilityTree`] snapshot from the attached kernel surface, runtime
    /// focus, and Taffy layout geometry without advancing the incremental diff baseline.
    pub fn a11y_tree(&self) -> Option<AccessibilityTree> {
        let bridge = self.a11y.as_ref()?;
        Some(bridge.projector.project_snapshot(
            &bridge.sync,
            &self.runtime,
            &self.layout,
            self.scale_factor,
        ))
    }

    /// Returns the last projected [`AccessibilityTree`] cached by [`Self::take_a11y_update`].
    pub fn current_a11y_tree(&self) -> Option<&AccessibilityTree> {
        self.a11y.as_ref()?.projector.current_tree()
    }

    /// Exports a serializable full [`A11ySnapshotDto`] for cross-boundary bridges.
    pub fn a11y_snapshot(&self) -> Option<A11ySnapshotDto> {
        self.a11y_tree().as_ref().map(A11ySnapshotDto::from)
    }

    /// Resets the incremental diff baseline so the next [`Self::take_a11y_update`] emits a full
    /// tree (used when an OS screen reader detaches and later re-attaches).
    pub fn reset_a11y_baseline(&mut self) {
        if let Some(bridge) = self.a11y.as_mut() {
            bridge.projector.reset();
        }
    }

    /// Projects the latest accessibility state and returns the minimal [`AccessibilityTreeUpdate`]
    /// since the previous call (or a full tree when `force_full` is `true` / on first call).
    /// Returns `None` when no kernel sync is attached or when nothing changed.
    pub fn take_a11y_update(&mut self, force_full: bool) -> Option<AccessibilityTreeUpdate> {
        let bridge = self.a11y.as_mut()?;
        bridge.projector.project_update(
            &bridge.sync,
            &self.runtime,
            &self.layout,
            self.scale_factor,
            force_full,
        )
    }

    /// Routes a platform-agnostic assistive action request through `AgentKernel` governance,
    /// refreshes `Runtime` + `LayoutTree`, and schedules a redraw on success.
    pub fn dispatch_a11y_action(
        &mut self,
        request: A11yActionRequestDto,
    ) -> Result<A11yDispatchResult, A11yDispatchError> {
        let mut bridge = self
            .a11y
            .take()
            .ok_or_else(|| A11yDispatchError::TargetNotFound {
                target_id: request.target_id,
                target_key: request.target_key.clone(),
            })?;

        if bridge.sync.sync_if_dirty() {
            let _ = self.flush_changes();
        }
        let result =
            bridge
                .dispatcher
                .dispatch(request, &bridge.sync, &mut self.runtime, &bridge.projector);
        self.a11y = Some(bridge);

        let flushed = self.flush_changes();
        if result.is_ok() || flushed {
            self.needs_redraw = true;
        }
        result
    }

    /// Drains inbound actions from `host`, dispatches them through `AgentKernel`, and pushes any
    /// resulting minimal accessibility update back to `host` while active.
    pub fn pump_accessibility_host<H: AccessibilityHost>(
        &mut self,
        host: &mut H,
    ) -> Vec<Result<A11yDispatchResult, A11yDispatchError>> {
        let actions = host.drain_actions();
        let mut outcomes = Vec::with_capacity(actions.len());
        for req in actions {
            outcomes.push(self.dispatch_a11y_action(req));
        }
        if host.is_active()
            && let Some(update) = self.take_a11y_update(false)
        {
            host.push_update(update);
        }
        outcomes
    }
}
