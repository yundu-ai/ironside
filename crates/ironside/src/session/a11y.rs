//! Accessibility incremental diffing, assistive-action dispatch, and default desktop AccessKit
//! export attached to [`DesktopSession`].

use std::collections::BTreeMap;

use ironside_core::a11y::{
    A11yActionKind, A11yActionPayload, A11yActionRequestDto, A11yProjectionInput,
    AccessibilityTree, AccessibilityTreeUpdate,
};
use ironside_core::agent::Revision;
use ironside_core::component::{
    Event, ImeEvent, ImeEventKind, PointerButton, PointerEvent, PointerEventKind,
};
use ironside_core::semantic::SemanticKey;
use ironside_core::types::WidgetId;
use ironside_engine::layout::LayoutTree;
use ironside_engine::runtime::Runtime;
use ironside_widget::semantic_surface::{
    A11yDispatchError, A11yDispatchResult, KernelSurfaceSync, SemanticA11yDispatcher,
    SemanticA11yProjector,
};

use super::DesktopSession;
use super::projection::build_standalone_semantic_tree;

pub(crate) enum SessionA11yBridge {
    Kernel {
        sync: KernelSurfaceSync,
        projector: Box<SemanticA11yProjector>,
        dispatcher: SemanticA11yDispatcher,
    },
    Standalone(StandaloneA11yBridge),
}

impl SessionA11yBridge {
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
}

pub(crate) struct StandaloneA11yBridge {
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

    fn project_snapshot(
        &self,
        runtime: &Runtime,
        layout: &LayoutTree,
        scale_factor: f32,
        revision: u64,
    ) -> Option<(AccessibilityTree, BTreeMap<SemanticKey, WidgetId>)> {
        let widget_tree = runtime.widget_tree()?;
        let proj = build_standalone_semantic_tree(widget_tree, runtime, layout)?;
        let mut input = A11yProjectionInput::new(&proj.tree)
            .with_revision(Revision::new(revision))
            .with_scale_factor(scale_factor)
            .with_bounds(&proj.bounds);
        if let Some(fk) = proj.focused_key.as_ref() {
            input = input.with_focused_key(Some(fk));
        }
        Some((AccessibilityTree::project(input), proj.key_to_widget))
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
}

impl DesktopSession {
    /// Computes a fresh [`AccessibilityTree`] snapshot without advancing the incremental diff baseline.
    pub fn a11y_tree(&self) -> Option<AccessibilityTree> {
        match &self.a11y {
            SessionA11yBridge::Kernel {
                sync, projector, ..
            } => Some(projector.project_snapshot(
                sync,
                &self.runtime,
                &self.layout,
                self.scale_factor,
            )),
            SessionA11yBridge::Standalone(st) => st
                .project_snapshot(&self.runtime, &self.layout, self.scale_factor, st.revision)
                .map(|(tree, _)| tree),
        }
    }

    /// Returns the last [`AccessibilityTree`] cached by [`Self::take_a11y_update`].
    pub fn current_a11y_tree(&self) -> Option<&AccessibilityTree> {
        match &self.a11y {
            SessionA11yBridge::Kernel { projector, .. } => projector.current_tree(),
            SessionA11yBridge::Standalone(st) => st.current.as_ref(),
        }
    }

    /// Resets the incremental diff baseline so the next update emits a full tree.
    pub fn reset_a11y_baseline(&mut self) {
        match &mut self.a11y {
            SessionA11yBridge::Kernel { projector, .. } => projector.reset(),
            SessionA11yBridge::Standalone(st) => st.reset(),
        }
    }

    /// Projects the latest accessibility state and returns the minimal [`AccessibilityTreeUpdate`].
    pub fn take_a11y_update(&mut self, force_full: bool) -> Option<AccessibilityTreeUpdate> {
        match &mut self.a11y {
            SessionA11yBridge::Kernel {
                sync, projector, ..
            } => projector.project_update(
                sync,
                &self.runtime,
                &self.layout,
                self.scale_factor,
                force_full,
            ),
            SessionA11yBridge::Standalone(st) => {
                st.project_update(&self.runtime, &self.layout, self.scale_factor, force_full)
            }
        }
    }

    /// Routes a platform-agnostic assistive action request into `AgentKernel` or `Runtime`.
    pub fn dispatch_a11y_action(
        &mut self,
        request: A11yActionRequestDto,
    ) -> Result<A11yDispatchResult, A11yDispatchError> {
        let mut bridge = std::mem::replace(&mut self.a11y, SessionA11yBridge::standalone());
        let result = match &mut bridge {
            SessionA11yBridge::Kernel {
                sync,
                projector,
                dispatcher,
            } => {
                if sync.sync_if_dirty() {
                    let _ = self.flush();
                }
                dispatcher.dispatch(request, sync, &mut self.runtime, projector)
            }
            SessionA11yBridge::Standalone(st) => {
                if let Some(target) = st.resolve_target(&request) {
                    match request.action {
                        A11yActionKind::Focus => {
                            let focus_target =
                                self.runtime.nearest_focusable(target).or(Some(target));
                            let _ = self.runtime.set_focus(focus_target);
                        }
                        A11yActionKind::Blur => {
                            let _ = self.runtime.set_focus(None);
                        }
                        A11yActionKind::Click
                        | A11yActionKind::Expand
                        | A11yActionKind::Collapse => {
                            let pos = self
                                .resolve_widget_rect(target)
                                .map(|r| (r.x + r.width * 0.5, r.y + r.height * 0.5))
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
                } else {
                    Err(A11yDispatchError::TargetNotFound {
                        target_id: request.target_id,
                        target_key: request.target_key.clone(),
                    })
                }
            }
        };
        self.a11y = bridge;

        let flushed = self.flush();
        if result.is_ok() || flushed {
            self.needs_redraw = true;
        }
        result
    }

    /// Exports the full or incremental AccessKit [`accesskit::TreeUpdate`] (enabled by default on
    /// desktop builds, ADR-0053).
    #[cfg(feature = "desktop")]
    pub fn export_accesskit_update(
        &mut self,
        force_full: bool,
    ) -> Option<ironside_platform::a11y::accesskit::TreeUpdate> {
        let update = self.take_a11y_update(force_full)?;
        Some(ironside_platform::to_accesskit_update(
            &update,
            self.scale_factor,
        ))
    }

    /// Decodes and dispatches an inbound AccessKit [`accesskit::ActionRequest`] against this session.
    #[cfg(feature = "desktop")]
    pub fn dispatch_accesskit_action(
        &mut self,
        request: &ironside_platform::a11y::accesskit::ActionRequest,
    ) -> bool {
        if self.current_a11y_tree().is_none() {
            let _ = self.take_a11y_update(true);
        }
        let Some(tree) = self
            .current_a11y_tree()
            .cloned()
            .or_else(|| self.a11y_tree())
        else {
            return false;
        };
        let Some(dto) = ironside_platform::from_accesskit_action(request, &tree) else {
            return false;
        };
        self.dispatch_a11y_action(dto).is_ok()
    }
}
