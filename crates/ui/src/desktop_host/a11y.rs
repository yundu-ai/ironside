//! Accessibility projection and assistive-action dispatch bridge attached to [`DesktopApp`].
//!
//! Supports both `AgentKernel`-backed surfaces ([`KernelSurfaceSync`]) and plain `Component`
//! windows (including multi-window child windows) by projecting `WidgetTree` semantics directly.

use std::collections::BTreeMap;

use ironside_core::a11y::{
    A11yActionKind, A11yActionPayload, A11yActionRequestDto, A11yProjectionInput, A11ySnapshotDto,
    AccessibilityTree, AccessibilityTreeUpdate,
};
use ironside_core::agent::{Actor, Revision};
use ironside_core::component::{
    Component, Event, ImeEvent, ImeEventKind, PointerButton, PointerEvent, PointerEventKind,
};
use ironside_core::geometry::{Rect, Size};
use ironside_core::semantic::SemanticKey;
use ironside_core::types::WidgetId;
use ironside_engine::layout::LayoutTree;
use ironside_engine::runtime::Runtime;
use ironside_platform::AccessibilityHost;
use ironside_widget::semantic_surface::{
    A11yDispatchError, A11yDispatchResult, KernelSurfaceSync, SemanticA11yDispatcher,
    SemanticA11yProjector,
};

use super::DesktopApp;

pub(super) enum DesktopA11yBridge {
    Kernel {
        sync: KernelSurfaceSync,
        projector: Box<SemanticA11yProjector>,
        dispatcher: SemanticA11yDispatcher,
    },
    Standalone(StandaloneA11yBridge),
}

pub(super) struct StandaloneA11yBridge {
    current: Option<AccessibilityTree>,
    key_to_widget: BTreeMap<SemanticKey, WidgetId>,
    revision: u64,
}

impl StandaloneA11yBridge {
    fn new() -> Self {
        Self {
            current: None,
            key_to_widget: BTreeMap::new(),
            revision: 0,
        }
    }

    fn reset(&mut self) {
        self.current = None;
    }

    fn collect_widget_map(
        runtime: &Runtime,
        layout: &LayoutTree,
    ) -> (
        BTreeMap<SemanticKey, Rect>,
        BTreeMap<SemanticKey, WidgetId>,
        Option<SemanticKey>,
    ) {
        let mut bounds = BTreeMap::new();
        let mut key_to_widget = BTreeMap::new();
        let mut focused_key = None;
        let focused_id = runtime.focused_widget();

        let Some(tree) = runtime.widget_tree() else {
            return (bounds, key_to_widget, focused_key);
        };
        let mut stack = vec![tree.root_id()];
        while let Some(id) = stack.pop() {
            let Some(widget) = tree.get(id) else {
                continue;
            };
            stack.extend_from_slice(widget.children());
            if let Some(sem) = widget.semantics() {
                key_to_widget.insert(sem.key.clone(), id);
                if let Some(geom) = layout.geometry(id) {
                    bounds.insert(sem.key.clone(), geom.rect);
                }
                if focused_id == Some(id) {
                    focused_key = Some(sem.key.clone());
                }
            }
        }
        (bounds, key_to_widget, focused_key)
    }

    fn project_snapshot(
        &self,
        runtime: &Runtime,
        layout: &LayoutTree,
        scale_factor: f32,
        revision: u64,
    ) -> Option<(AccessibilityTree, BTreeMap<SemanticKey, WidgetId>)> {
        let root_key = SemanticKey::new("window/root").ok()?;
        let sem_tree = runtime
            .project_semantic_tree(root_key, "Window")
            .ok()
            .flatten()?;
        let (bounds, key_to_widget, focused_key) = Self::collect_widget_map(runtime, layout);
        let mut input = A11yProjectionInput::new(&sem_tree)
            .with_revision(Revision::new(revision))
            .with_scale_factor(scale_factor)
            .with_bounds(&bounds);
        if let Some(fk) = focused_key.as_ref() {
            input = input.with_focused_key(Some(fk));
        }
        Some((AccessibilityTree::project(input), key_to_widget))
    }

    fn project_update(
        &mut self,
        runtime: &Runtime,
        layout: &LayoutTree,
        scale_factor: f32,
        force_full: bool,
    ) -> Option<AccessibilityTreeUpdate> {
        let next_rev = self.revision.saturating_add(1);
        let (next, key_map) = self.project_snapshot(runtime, layout, scale_factor, next_rev)?;
        self.key_to_widget = key_map;
        let baseline = if force_full {
            None
        } else {
            self.current.as_ref()
        };
        let update = AccessibilityTree::diff(baseline, &next);
        if update.is_empty() {
            return None;
        }
        self.revision = next_rev;
        self.current = Some(next);
        Some(update)
    }

    fn resolve_target(&self, request: &A11yActionRequestDto) -> Option<WidgetId> {
        if let Some(key) = &request.target_key
            && let Some(&id) = self.key_to_widget.get(key)
        {
            return Some(id);
        }
        let tree = self.current.as_ref()?;
        let target_id = request.target_id?;
        let node = tree.nodes.iter().find(|n| n.id == target_id)?;
        let key = node.semantic_key.as_ref()?;
        self.key_to_widget.get(key).copied()
    }

    fn resolve_target_current(
        &self,
        runtime: &Runtime,
        layout: &LayoutTree,
        scale_factor: f32,
        request: &A11yActionRequestDto,
    ) -> Option<WidgetId> {
        let (tree, key_to_widget) =
            self.project_snapshot(runtime, layout, scale_factor, self.revision)?;
        if let Some(key) = &request.target_key
            && let Some(&id) = key_to_widget.get(key)
        {
            return Some(id);
        }
        let target_id = request.target_id?;
        let node = tree.nodes.iter().find(|n| n.id == target_id)?;
        let key = node.semantic_key.as_ref()?;
        key_to_widget.get(key).copied()
    }
}

impl DesktopA11yBridge {
    pub(super) fn standalone() -> Self {
        Self::Standalone(StandaloneA11yBridge::new())
    }

    pub(super) fn kernel(sync: KernelSurfaceSync) -> Self {
        Self::Kernel {
            sync,
            projector: Box::new(SemanticA11yProjector::new()),
            dispatcher: SemanticA11yDispatcher::new(),
        }
    }

    pub(super) fn kernel_with_actor(sync: KernelSurfaceSync, actor: Actor) -> Self {
        Self::Kernel {
            sync,
            projector: Box::new(SemanticA11yProjector::new()),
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
        self.a11y = Some(DesktopA11yBridge::kernel(sync));
    }

    /// Attaches a [`KernelSurfaceSync`] with an explicit human [`Actor`] for assistive actions.
    pub fn attach_kernel_sync_with_actor(&mut self, sync: KernelSurfaceSync, actor: Actor) {
        self.a11y = Some(DesktopA11yBridge::kernel_with_actor(sync, actor));
    }

    /// Computes a fresh [`AccessibilityTree`] snapshot from the attached kernel surface or plain
    /// component widget tree without advancing the incremental diff baseline.
    pub fn a11y_tree(&self) -> Option<AccessibilityTree> {
        match self.a11y.as_ref()? {
            DesktopA11yBridge::Kernel {
                sync, projector, ..
            } => Some(projector.project_snapshot(
                sync,
                &self.runtime,
                &self.layout,
                self.scale_factor,
            )),
            DesktopA11yBridge::Standalone(st) => st
                .project_snapshot(&self.runtime, &self.layout, self.scale_factor, st.revision)
                .map(|(tree, _)| tree),
        }
    }

    /// Returns the last projected [`AccessibilityTree`] cached by [`Self::take_a11y_update`].
    pub fn current_a11y_tree(&self) -> Option<&AccessibilityTree> {
        match self.a11y.as_ref()? {
            DesktopA11yBridge::Kernel { projector, .. } => projector.current_tree(),
            DesktopA11yBridge::Standalone(st) => st.current.as_ref(),
        }
    }

    /// Exports a serializable full [`A11ySnapshotDto`] for cross-boundary bridges.
    pub fn a11y_snapshot(&self) -> Option<A11ySnapshotDto> {
        self.a11y_tree().as_ref().map(A11ySnapshotDto::from)
    }

    /// Resets the incremental diff baseline so the next [`Self::take_a11y_update`] emits a full
    /// tree (used when an OS screen reader detaches and later re-attaches).
    pub fn reset_a11y_baseline(&mut self) {
        match self.a11y.as_mut() {
            Some(DesktopA11yBridge::Kernel { projector, .. }) => projector.reset(),
            Some(DesktopA11yBridge::Standalone(st)) => st.reset(),
            None => {}
        }
    }

    /// Projects the latest accessibility state and returns the minimal [`AccessibilityTreeUpdate`]
    /// since the previous call (or a full tree when `force_full` is `true` / on first call).
    pub fn take_a11y_update(&mut self, force_full: bool) -> Option<AccessibilityTreeUpdate> {
        match self.a11y.as_mut()? {
            DesktopA11yBridge::Kernel {
                sync, projector, ..
            } => projector.project_update(
                sync,
                &self.runtime,
                &self.layout,
                self.scale_factor,
                force_full,
            ),
            DesktopA11yBridge::Standalone(st) => {
                st.project_update(&self.runtime, &self.layout, self.scale_factor, force_full)
            }
        }
    }

    /// Routes a platform-agnostic assistive action request through `AgentKernel` governance (when
    /// kernel-backed) or directly into `Runtime` (for standalone component windows).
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

        let result = match &mut bridge {
            DesktopA11yBridge::Kernel {
                sync,
                projector,
                dispatcher,
            } => {
                if sync.sync_if_dirty() {
                    let _ = self.flush_changes();
                }
                dispatcher.dispatch(request, sync, &mut self.runtime, projector)
            }
            DesktopA11yBridge::Standalone(st) => {
                let target = st
                    .resolve_target_current(
                        &self.runtime,
                        &self.layout,
                        self.scale_factor,
                        &request,
                    )
                    .or_else(|| st.resolve_target(&request))
                    .ok_or_else(|| A11yDispatchError::TargetNotFound {
                        target_id: request.target_id,
                        target_key: request.target_key.clone(),
                    })?;
                match request.action {
                    A11yActionKind::Focus => {
                        let focus_target = self.runtime.nearest_focusable(target).or(Some(target));
                        let _ = self.runtime.set_focus(focus_target);
                    }
                    A11yActionKind::Blur => {
                        let _ = self.runtime.set_focus(None);
                    }
                    A11yActionKind::Click | A11yActionKind::Expand | A11yActionKind::Collapse => {
                        let pos = self
                            .layout
                            .geometry(target)
                            .map(|g| {
                                (
                                    g.rect.x + g.rect.width * 0.5,
                                    g.rect.y + g.rect.height * 0.5,
                                )
                            })
                            .unwrap_or((0.0, 0.0));
                        let _ = self.runtime.dispatch_pointer_with_layout(
                            &self.layout,
                            Some(target),
                            PointerEvent::down(target, pos, PointerButton::Left),
                        );
                        let mut up = PointerEvent::down(target, pos, PointerButton::Left);
                        up.kind = PointerEventKind::Up;
                        let _ = self.runtime.dispatch_pointer_with_layout(
                            &self.layout,
                            Some(target),
                            up,
                        );
                    }
                    A11yActionKind::SetValue => {
                        if let Some(A11yActionPayload::Text { value }) = &request.payload {
                            let focus_target =
                                self.runtime.nearest_focusable(target).or(Some(target));
                            let _ = self.runtime.set_focus(focus_target);
                            let _ = self.runtime.dispatch_event(Event::Ime(ImeEvent {
                                widget_id: focus_target.unwrap_or(target),
                                kind: ImeEventKind::Commit(value.clone()),
                            }));
                        }
                    }
                    A11yActionKind::Increment | A11yActionKind::Decrement => {}
                }
                Ok(A11yDispatchResult::FocusChanged {
                    focused_key: request.target_key.clone(),
                    lease_acquired: false,
                })
            }
        };
        self.a11y = Some(bridge);

        let flushed = self.flush_changes();
        if result.is_ok() || flushed {
            self.mark_needs_redraw();
        }
        result
    }

    /// Drains inbound actions from `host`, dispatches them through the active bridge, and pushes
    /// any resulting minimal accessibility update back to `host` while active.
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
