use ironside_core::a11y::{
    A11yActionKind, A11yActionPayload, A11yActionRequestDto, A11yProjectionInput,
    AccessibilityTree, parse_approval_action_key,
};
use ironside_core::agent::{
    ActionRequest, Actor, ApprovalDecision, ApprovalId, DispatchOutcome, Revision,
};
use ironside_core::semantic::{SemanticKey, SemanticNode, SemanticRole};
use serde_json::{Value, json};

use ironside_engine::runtime::Runtime;

use super::super::KernelSurfaceSync;
use super::super::widgets::build_submit_params;
use super::{
    A11yDispatchError, A11yDispatchResult, SemanticA11yProjector, build_numeric_params,
    find_binding, find_widget_id_for_key, invalid_payload, unsupported,
};

struct ApprovalActionTarget<'a> {
    key: &'a SemanticKey,
    approval_id: ApprovalId,
    is_approve: bool,
    action: A11yActionKind,
}

/// Routes platform-agnostic assistive actions into `AgentKernel` under human-actor governance
/// (defaulting to `Actor::human("local-user").with_session("a11y")`).
pub struct SemanticA11yDispatcher {
    actor: Actor,
    active_lease: Option<SemanticKey>,
}

impl SemanticA11yDispatcher {
    pub fn new() -> Self {
        Self::with_actor(Actor::human("local-user").with_session("a11y"))
    }

    pub fn with_actor(actor: Actor) -> Self {
        Self {
            actor,
            active_lease: None,
        }
    }

    pub fn actor(&self) -> &Actor {
        &self.actor
    }

    pub fn dispatch(
        &mut self,
        request: A11yActionRequestDto,
        sync: &KernelSurfaceSync,
        runtime: &mut Runtime,
        projector: &SemanticA11yProjector,
    ) -> Result<A11yDispatchResult, A11yDispatchError> {
        let target_key = self.resolve_target_key(&request, sync, projector)?;

        if let Some((approval_id, is_approve)) = parse_approval_action_key(&target_key) {
            return self.dispatch_approval(
                ApprovalActionTarget {
                    key: &target_key,
                    approval_id,
                    is_approve,
                    action: request.action,
                },
                sync,
                runtime,
                projector,
            );
        }

        let snap = sync.snapshot();
        let node = snap
            .semantic_tree
            .get_by_key(&target_key)
            .cloned()
            .ok_or_else(|| A11yDispatchError::TargetNotFound {
                target_id: request.target_id,
                target_key: Some(target_key.clone()),
            })?;

        if node.state.disabled && request.action != A11yActionKind::Blur {
            return Err(A11yDispatchError::NodeNotInteractive {
                target: target_key,
                action: request.action,
                reason: "node is disabled".into(),
            });
        }

        match request.action {
            A11yActionKind::Focus => self.handle_focus(&node, sync, runtime, projector),
            A11yActionKind::Blur => self.handle_blur(&target_key, sync, runtime, projector),
            A11yActionKind::Click => self.handle_click(&node, snap.revision, sync),
            A11yActionKind::SetValue => {
                self.handle_set_value(&node, snap.revision, request.payload, sync)
            }
            A11yActionKind::Increment | A11yActionKind::Decrement => {
                self.handle_step(&node, snap.revision, request.action, request.payload, sync)
            }
            A11yActionKind::Expand | A11yActionKind::Collapse => {
                self.handle_expand_collapse(&node, snap.revision, request.action, sync)
            }
        }
    }

    fn resolve_target_key(
        &self,
        request: &A11yActionRequestDto,
        sync: &KernelSurfaceSync,
        projector: &SemanticA11yProjector,
    ) -> Result<SemanticKey, A11yDispatchError> {
        if let Some(key) = projector.resolve_key(request.target_id, request.target_key.as_ref()) {
            return Ok(key);
        }
        if let Some(id) = request.target_id {
            let snap = sync.snapshot();
            let notice = sync.last_notice();
            let fallback = AccessibilityTree::project(
                A11yProjectionInput::new(&snap.semantic_tree)
                    .with_revision(snap.revision)
                    .with_pending_approvals(&snap.pending_approvals)
                    .with_last_notice(notice.as_deref()),
            );
            if let Some(key) = fallback.semantic_key_of_id(id) {
                return Ok(key.clone());
            }
        }
        Err(A11yDispatchError::TargetNotFound {
            target_id: request.target_id,
            target_key: request.target_key.clone(),
        })
    }

    fn dispatch_approval(
        &mut self,
        target: ApprovalActionTarget<'_>,
        sync: &KernelSurfaceSync,
        runtime: &mut Runtime,
        projector: &SemanticA11yProjector,
    ) -> Result<A11yDispatchResult, A11yDispatchError> {
        let ApprovalActionTarget {
            key: target_key,
            approval_id,
            is_approve,
            action,
        } = target;
        let view_ctx = sync.view_context();
        match action {
            A11yActionKind::Focus => {
                self.release_previous_lease(Some(target_key), sync);
                if let Some(wid) = resolve_widget_id(projector, runtime, target_key) {
                    let _ = runtime.set_focus(Some(wid));
                }
                view_ctx.set_focused_key(Some(target_key.clone()));
                Ok(A11yDispatchResult::FocusChanged {
                    focused_key: Some(target_key.clone()),
                    lease_acquired: false,
                })
            }
            A11yActionKind::Blur => self.handle_blur(target_key, sync, runtime, projector),
            A11yActionKind::Click => {
                let decision = if is_approve {
                    ApprovalDecision::Approve {
                        reason: Some("approved via a11y".into()),
                    }
                } else {
                    ApprovalDecision::Reject {
                        reason: "rejected via a11y".into(),
                    }
                };
                match sync
                    .kernel()
                    .decide_approval(approval_id, self.actor.clone(), decision)
                    .wait()
                {
                    Ok(resolution) => {
                        view_ctx.set_last_notice(None);
                        let _ = sync.sync_now();
                        Ok(A11yDispatchResult::ApprovalDecided {
                            approval_id,
                            approved: is_approve,
                            status: resolution.approval.status,
                        })
                    }
                    Err(err) => {
                        view_ctx.set_last_notice(Some(format!("审批失败: {err}")));
                        let _ = sync.sync_now();
                        Err(A11yDispatchError::Kernel(err))
                    }
                }
            }
            other => Err(unsupported(
                target_key,
                other,
                "approval controls only support focus, blur, and click",
            )),
        }
    }

    fn handle_focus(
        &mut self,
        node: &SemanticNode,
        sync: &KernelSurfaceSync,
        runtime: &mut Runtime,
        projector: &SemanticA11yProjector,
    ) -> Result<A11yDispatchResult, A11yDispatchError> {
        self.release_previous_lease(Some(&node.key), sync);
        if let Some(wid) = resolve_widget_id(projector, runtime, &node.key) {
            let _ = runtime.set_focus(Some(wid));
        }

        let view_ctx = sync.view_context();
        if is_text_editable(node.role) {
            view_ctx.acquire_or_renew_lease_as(&node.key, &self.actor)?;
            self.active_lease = Some(node.key.clone());
            return Ok(A11yDispatchResult::FocusChanged {
                focused_key: Some(node.key.clone()),
                lease_acquired: true,
            });
        }

        view_ctx.set_focused_key(Some(node.key.clone()));
        let _ = sync.sync_now();
        Ok(A11yDispatchResult::FocusChanged {
            focused_key: Some(node.key.clone()),
            lease_acquired: false,
        })
    }

    fn handle_blur(
        &mut self,
        target_key: &SemanticKey,
        sync: &KernelSurfaceSync,
        runtime: &mut Runtime,
        projector: &SemanticA11yProjector,
    ) -> Result<A11yDispatchResult, A11yDispatchError> {
        let view_ctx = sync.view_context();
        let _ = view_ctx.release_lease_as(target_key, &self.actor);
        view_ctx.release_lease(target_key);
        if self.active_lease.as_ref() == Some(target_key) {
            self.active_lease = None;
        }
        let target_wid = resolve_widget_id(projector, runtime, target_key);
        if target_wid.is_some() && runtime.focused_widget() == target_wid {
            let _ = runtime.set_focus(None);
        }
        if view_ctx.focused_key().as_ref() == Some(target_key) {
            view_ctx.set_focused_key(None);
        }
        Ok(A11yDispatchResult::FocusChanged {
            focused_key: view_ctx.focused_key(),
            lease_acquired: false,
        })
    }

    fn handle_click(
        &self,
        node: &SemanticNode,
        revision: Revision,
        sync: &KernelSurfaceSync,
    ) -> Result<A11yDispatchResult, A11yDispatchError> {
        let view_ctx = sync.view_context();
        if is_text_editable(node.role) {
            let binding = find_binding(node, &["submit"])
                .or_else(|| node.actions.first())
                .ok_or_else(|| {
                    unsupported(&node.key, A11yActionKind::Click, "no submit binding")
                })?;
            let fallback = node.value.as_deref().unwrap_or("");
            let draft = view_ctx.draft_for(&node.key, fallback);
            let trimmed = draft.trim();
            if trimmed.is_empty() {
                return Err(invalid_payload(
                    &node.key,
                    A11yActionKind::Click,
                    "cannot submit an empty text input draft",
                ));
            }
            let params = build_submit_params(binding, trimmed);
            let res = self.dispatch_bound(&binding.action, &node.key, params, revision, sync)?;
            view_ctx.clear_draft(&node.key);
            return Ok(res);
        }

        let binding = find_binding(node, &["press", "click"])
            .or_else(|| node.actions.first())
            .ok_or_else(|| unsupported(&node.key, A11yActionKind::Click, "no bound action"))?;
        let params = binding.default_params.clone().unwrap_or_else(|| json!({}));
        self.dispatch_bound(&binding.action, &node.key, params, revision, sync)
    }

    fn handle_set_value(
        &mut self,
        node: &SemanticNode,
        revision: Revision,
        payload: Option<A11yActionPayload>,
        sync: &KernelSurfaceSync,
    ) -> Result<A11yDispatchResult, A11yDispatchError> {
        if node.state.readonly {
            return Err(A11yDispatchError::NodeNotInteractive {
                target: node.key.clone(),
                action: A11yActionKind::SetValue,
                reason: "node is read-only".into(),
            });
        }
        let payload = payload.ok_or_else(|| {
            invalid_payload(
                &node.key,
                A11yActionKind::SetValue,
                "SetValue requires a text or numeric payload",
            )
        })?;

        let view_ctx = sync.view_context();
        if is_text_editable(node.role) {
            let text = match payload {
                A11yActionPayload::Text { value } => value,
                A11yActionPayload::Numeric { value } => value.to_string(),
            };
            self.release_previous_lease(Some(&node.key), sync);
            view_ctx.acquire_or_renew_lease_as(&node.key, &self.actor)?;
            self.active_lease = Some(node.key.clone());
            view_ctx.set_draft(&node.key, text.clone());

            let dispatched = if let Some(binding) = find_binding(node, &["change"]) {
                let params = build_submit_params(binding, &text);
                Some(self.dispatch_raw(&binding.action, &node.key, params, revision, sync)?)
            } else {
                None
            };
            return Ok(A11yDispatchResult::DraftUpdated {
                target: node.key.clone(),
                value: text,
                dispatched,
            });
        }

        let binding = find_binding(node, &["change", "set_value"])
            .or_else(|| node.actions.first())
            .ok_or_else(|| unsupported(&node.key, A11yActionKind::SetValue, "no value binding"))?;
        let params = match payload {
            A11yActionPayload::Text { value } => build_submit_params(binding, &value),
            A11yActionPayload::Numeric { value } => build_numeric_params(binding, value),
        };
        self.dispatch_bound(&binding.action, &node.key, params, revision, sync)
    }

    fn handle_step(
        &self,
        node: &SemanticNode,
        revision: Revision,
        action: A11yActionKind,
        payload: Option<A11yActionPayload>,
        sync: &KernelSurfaceSync,
    ) -> Result<A11yDispatchResult, A11yDispatchError> {
        let trigger = if action == A11yActionKind::Increment {
            "increment"
        } else {
            "decrement"
        };
        if let Some(binding) = find_binding(node, &[trigger]) {
            let params = binding.default_params.clone().unwrap_or_else(|| json!({}));
            return self.dispatch_bound(&binding.action, &node.key, params, revision, sync);
        }

        if matches!(node.role, SemanticRole::Slider | SemanticRole::SpinButton)
            && let Some(binding) = node.actions.first()
        {
            let current = node
                .value
                .as_deref()
                .and_then(|v| v.trim().parse::<f64>().ok())
                .unwrap_or(0.0);
            let step = match payload {
                Some(A11yActionPayload::Numeric { value }) if value.is_finite() => value.abs(),
                _ => 1.0,
            };
            let next = if action == A11yActionKind::Increment {
                current + step
            } else {
                current - step
            };
            let params = build_numeric_params(binding, next);
            return self.dispatch_bound(&binding.action, &node.key, params, revision, sync);
        }

        Err(unsupported(&node.key, action, "no step action binding"))
    }

    fn handle_expand_collapse(
        &self,
        node: &SemanticNode,
        revision: Revision,
        action: A11yActionKind,
        sync: &KernelSurfaceSync,
    ) -> Result<A11yDispatchResult, A11yDispatchError> {
        let want_expanded = action == A11yActionKind::Expand;
        let trigger = if want_expanded { "expand" } else { "collapse" };
        let expandable = matches!(
            node.role,
            SemanticRole::Disclosure
                | SemanticRole::Combobox
                | SemanticRole::Select
                | SemanticRole::TreeItem
        );
        let binding = find_binding(node, &[trigger])
            .or_else(|| {
                expandable
                    .then(|| find_binding(node, &["toggle"]).or_else(|| node.actions.first()))
                    .flatten()
            })
            .ok_or_else(|| unsupported(&node.key, action, "does not support expand/collapse"))?;

        let mut params = binding.default_params.clone().unwrap_or_else(|| json!({}));
        if let Some(obj) = params.as_object_mut()
            && obj.contains_key("expanded")
        {
            obj.insert("expanded".into(), Value::Bool(want_expanded));
        }
        self.dispatch_bound(&binding.action, &node.key, params, revision, sync)
    }

    fn dispatch_bound(
        &self,
        action: &str,
        target: &SemanticKey,
        params: Value,
        expected_revision: Revision,
        sync: &KernelSurfaceSync,
    ) -> Result<A11yDispatchResult, A11yDispatchError> {
        let outcome = self.dispatch_raw(action, target, params, expected_revision, sync)?;
        Ok(A11yDispatchResult::ActionDispatched {
            target: target.clone(),
            action: action.to_string(),
            outcome,
        })
    }

    fn dispatch_raw(
        &self,
        action: &str,
        target: &SemanticKey,
        params: Value,
        expected_revision: Revision,
        sync: &KernelSurfaceSync,
    ) -> Result<DispatchOutcome, A11yDispatchError> {
        let view_ctx = sync.view_context();
        let req = ActionRequest::new(self.actor.clone(), action.to_string(), params)
            .with_target(target.clone())
            .with_expected_revision(expected_revision);
        let result = sync.kernel().dispatch(req).wait();
        match &result {
            Ok(DispatchOutcome::Applied(_)) => view_ctx.set_last_notice(None),
            Ok(DispatchOutcome::PendingApproval(approval)) => {
                view_ctx.set_last_notice(Some(format!(
                    "待审批 {}: {}",
                    approval.id, approval.impact_summary
                )));
            }
            Err(err) => view_ctx.set_last_notice(Some(format!("操作未执行: {err}"))),
        }
        let _ = sync.sync_now();
        result.map_err(A11yDispatchError::Kernel)
    }

    fn release_previous_lease(
        &mut self,
        next_target: Option<&SemanticKey>,
        sync: &KernelSurfaceSync,
    ) {
        if let Some(prev) = self.active_lease.as_ref()
            && next_target != Some(prev)
        {
            let prev = prev.clone();
            let _ = sync.view_context().release_lease_as(&prev, &self.actor);
            self.active_lease = None;
        }
    }
}

impl Default for SemanticA11yDispatcher {
    fn default() -> Self {
        Self::new()
    }
}

fn is_text_editable(role: SemanticRole) -> bool {
    matches!(role, SemanticRole::TextInput | SemanticRole::TextArea)
}

fn resolve_widget_id(
    projector: &SemanticA11yProjector,
    runtime: &Runtime,
    key: &SemanticKey,
) -> Option<ironside_core::types::WidgetId> {
    projector
        .widget_id_for_key(key)
        .or_else(|| find_widget_id_for_key(runtime, key))
}
