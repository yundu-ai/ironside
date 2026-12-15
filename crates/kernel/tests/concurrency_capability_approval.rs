use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    ApprovalDecision, ApprovalStatus, CapabilityPolicy, CapabilityRule, DispatchOutcome,
    HeadlessApprovalPolicy, LeaseConflictPolicy, LogicalTick, Revision,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelConfig};
use serde_json::{Value, json};

struct NotesApp {
    items: Vec<(u64, String)>,
}

impl NotesApp {
    fn sample() -> Self {
        Self {
            items: vec![(1, "Draft Architecture".into()), (2, "Write Tests".into())],
        }
    }
}

impl KernelApp for NotesApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("notes.app", "Notes", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "notes.read",
                "Read Notes",
                "Read current notes count",
                ActionRisk::Read,
                json!({ "type": "object", "additionalProperties": false }),
            ),
            ActionDescriptor::new(
                "notes.rename",
                "Rename Note",
                "Rename an existing note",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer", "minimum": 1 },
                        "title": { "type": "string", "minLength": 1 }
                    },
                    "required": ["id", "title"],
                    "additionalProperties": false
                }),
            ),
            ActionDescriptor::new(
                "notes.delete",
                "Delete Note",
                "Permanently delete a note",
                ActionRisk::Destructive,
                json!({
                    "type": "object",
                    "properties": { "id": { "type": "integer", "minimum": 1 } },
                    "required": ["id"],
                    "additionalProperties": false
                }),
            ),
        ]
    }

    fn validate_params(&self, request: &ActionRequest) -> Result<(), ActionError> {
        if request.action == "notes.rename" {
            let valid = request
                .params
                .get("title")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty());
            if !valid {
                return Err(ActionError::InvalidParams {
                    reason: "title must be non-empty".into(),
                });
            }
        }
        Ok(())
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "notes.read" => Ok(json!({ "count": self.items.len() })),
            "notes.rename" => {
                let id = request
                    .params
                    .get("id")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "missing id".into(),
                    })?;
                let title = request
                    .params
                    .get("title")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "missing title".into(),
                    })?;
                let item = self
                    .items
                    .iter_mut()
                    .find(|(item_id, _)| *item_id == id)
                    .ok_or_else(|| ActionError::ExecutionFailed {
                        reason: format!("note {id} not found"),
                    })?;
                item.1 = title.to_string();
                Ok(json!({ "id": id, "title": title }))
            }
            "notes.delete" => {
                let id = request
                    .params
                    .get("id")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "missing id".into(),
                    })?;
                let before = self.items.len();
                self.items.retain(|(item_id, _)| *item_id != id);
                if self.items.len() == before {
                    return Err(ActionError::ExecutionFailed {
                        reason: format!("note {id} not found"),
                    });
                }
                Ok(json!({ "deleted": id }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.into(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("notes")?, SemanticRole::Document)
                .with_label("Notes"),
        )?;
        let list = b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("notes/list")?, SemanticRole::List),
        )?;
        for (id, title) in &self.items {
            let item = b.add_child(
                list,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("notes/list/item:{id}"))?,
                    SemanticRole::ListItem,
                ),
            )?;
            b.add_child(
                item,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("notes/list/item:{id}/title"))?,
                    SemanticRole::TextInput,
                )
                .with_value(title.clone()),
            )?;
        }
        b.build()
    }
}

fn agent_policy() -> CapabilityPolicy {
    CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("notes.*")
            .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("notes.*")
            .with_min_risk(ActionRisk::Destructive),
        )
}

#[test]
fn enforces_default_deny_for_agent_and_plugin_and_optimistic_concurrency() {
    let mut kernel = AgentKernel::mount(NotesApp::sample()).unwrap();

    // Agent and Plugin are blocked by Default-Deny
    let agent_denied = kernel.dispatch(ActionRequest::new(
        Actor::agent("bot-1"),
        "notes.rename",
        json!({ "id": 1, "title": "Updated" }),
    ));
    assert!(matches!(
        agent_denied,
        Err(ActionError::PermissionDenied { .. })
    ));

    let plugin_denied = kernel.dispatch(ActionRequest::new(
        Actor::plugin("org.example.sync"),
        "notes.read",
        json!({}),
    ));
    assert!(matches!(
        plugin_denied,
        Err(ActionError::PermissionDenied { .. })
    ));

    // Human advances revision to 1
    let res = kernel
        .dispatch(
            ActionRequest::new(
                Actor::human("alice"),
                "notes.rename",
                json!({ "id": 1, "title": "Architecture v2" }),
            )
            .with_expected_revision(Revision::initial()),
        )
        .unwrap();
    assert!(matches!(res, DispatchOutcome::Applied(_)));
    assert_eq!(kernel.revision(), Revision::new(1));

    // Stale expected_revision fails cleanly without changing state
    let conflict = kernel.dispatch(
        ActionRequest::new(
            Actor::human("bob"),
            "notes.rename",
            json!({ "id": 1, "title": "Stale Overwrite" }),
        )
        .with_expected_revision(Revision::initial()),
    );
    assert_eq!(
        conflict,
        Err(ActionError::RevisionConflict {
            expected: Revision::initial(),
            current: Revision::new(1),
        })
    );
    assert_eq!(kernel.revision(), Revision::new(1));
    assert_eq!(
        kernel
            .semantic_tree()
            .get_by_key(&SemanticKey::new("notes/list/item:1/title").unwrap())
            .unwrap()
            .value
            .as_deref(),
        Some("Architecture v2")
    );
}

#[test]
fn edit_lease_protects_ancestors_and_expires_deterministically_on_logical_clock() {
    let mut kernel = AgentKernel::mount_with_config(
        NotesApp::sample(),
        KernelConfig::default()
            .with_policy(agent_policy())
            .with_human_attached(true),
    )
    .unwrap();

    let human = Actor::human("alice").with_session("term-1");
    let agent = Actor::agent("bot-1");
    let title_key = SemanticKey::new("notes/list/item:2/title").unwrap();
    let item_key = SemanticKey::new("notes/list/item:2").unwrap();

    let lease = kernel
        .acquire_edit_lease(title_key.clone(), human.clone(), 10)
        .expect("human acquires lease");
    assert_eq!(lease.expires_at, LogicalTick::new(10));

    // Same human holder can keep editing while holding the lease
    let human_edit = kernel.dispatch(
        ActionRequest::new(
            human.clone(),
            "notes.rename",
            json!({ "id": 2, "title": "Write More Tests" }),
        )
        .with_target(title_key.clone()),
    );
    assert!(matches!(human_edit, Ok(DispatchOutcome::Applied(_))));

    // Agent trying to overwrite the leased node or delete its ancestor is blocked
    let agent_overwrite = kernel.dispatch(
        ActionRequest::new(
            agent.clone(),
            "notes.rename",
            json!({ "id": 2, "title": "Agent Hijack" }),
        )
        .with_target(title_key.clone()),
    );
    assert!(matches!(
        agent_overwrite,
        Err(ActionError::LeaseConflict { .. })
    ));

    let agent_delete_ancestor = kernel.dispatch(
        ActionRequest::new(agent.clone(), "notes.delete", json!({ "id": 2 }))
            .with_target(item_key.clone()),
    );
    assert!(matches!(
        agent_delete_ancestor,
        Err(ActionError::LeaseConflict { .. })
    ));

    // Read actions remain unaffected by edit leases
    let agent_read = kernel
        .dispatch(ActionRequest::new(agent.clone(), "notes.read", json!({})).with_target(item_key));
    assert!(matches!(agent_read, Ok(DispatchOutcome::Applied(_))));

    // Advance logical clock past TTL -> lease auto-purged -> agent write succeeds
    let report = kernel.advance_clock(10);
    assert_eq!(report.expired_leases, vec![title_key.clone()]);
    assert!(kernel.active_leases().is_empty());

    let after_expiry = kernel.dispatch(
        ActionRequest::new(
            agent,
            "notes.rename",
            json!({ "id": 2, "title": "Agent Updated After Expiry" }),
        )
        .with_target(title_key),
    );
    assert!(matches!(after_expiry, Ok(DispatchOutcome::Applied(_))));
}

#[test]
fn approval_state_machine_handles_approve_reject_stale_escalation_and_headless_policies() {
    // 1. Human attached: destructive action suspends -> approved -> executes & advances revision
    let mut kernel = AgentKernel::mount_with_config(
        NotesApp::sample(),
        KernelConfig::default()
            .with_policy(agent_policy())
            .with_human_attached(true),
    )
    .unwrap();
    let human = Actor::human("alice");
    let agent = Actor::agent("bot-1");

    let DispatchOutcome::PendingApproval(approval) = kernel
        .dispatch(
            ActionRequest::new(agent.clone(), "notes.delete", json!({ "id": 2 }))
                .with_target(SemanticKey::new("notes/list/item:2").unwrap()),
        )
        .unwrap()
    else {
        panic!("expected pending approval");
    };
    assert_eq!(approval.status, ApprovalStatus::Pending);
    assert_eq!(kernel.revision(), Revision::initial());

    let resolution = kernel
        .decide_approval(
            approval.id,
            human.clone(),
            ApprovalDecision::Approve {
                reason: Some("looks safe".into()),
            },
        )
        .unwrap();
    assert_eq!(resolution.approval.status, ApprovalStatus::Approved);
    assert_eq!(
        resolution.approval.execution_revision,
        Some(Revision::new(1))
    );
    assert_eq!(kernel.revision(), Revision::new(1));
    assert!(
        kernel
            .semantic_tree()
            .get_by_key(&SemanticKey::new("notes/list/item:2").unwrap())
            .is_none()
    );

    // 2. Stale approval guard: another mutation lands before approval -> Approve rejected as stale
    let DispatchOutcome::PendingApproval(stale_req) = kernel
        .dispatch(ActionRequest::new(
            agent.clone(),
            "notes.delete",
            json!({ "id": 1 }),
        ))
        .unwrap()
    else {
        panic!("expected pending approval");
    };
    kernel
        .dispatch(ActionRequest::new(
            human.clone(),
            "notes.rename",
            json!({ "id": 1, "title": "Changed Meanwhile" }),
        ))
        .unwrap();
    let stale_err = kernel.decide_approval(
        stale_req.id,
        human.clone(),
        ApprovalDecision::Approve { reason: None },
    );
    assert_eq!(
        stale_err,
        Err(ActionError::ApprovalStale {
            id: stale_req.id,
            requested_at: Revision::new(1),
            current: Revision::new(2),
        })
    );
    assert_eq!(
        kernel.approval(stale_req.id).unwrap().status,
        ApprovalStatus::Cancelled
    );

    // 3. Reject & EscalateToApproval on EditLease
    let mut esc_kernel = AgentKernel::mount_with_config(
        NotesApp::sample(),
        KernelConfig::default()
            .with_policy(agent_policy())
            .with_lease_conflict_policy(LeaseConflictPolicy::EscalateToApproval)
            .with_human_attached(true),
    )
    .unwrap();
    let key = SemanticKey::new("notes/list/item:1/title").unwrap();
    esc_kernel
        .acquire_edit_lease(key.clone(), human.clone(), 20)
        .unwrap();
    let DispatchOutcome::PendingApproval(esc) = esc_kernel
        .dispatch(
            ActionRequest::new(
                agent.clone(),
                "notes.rename",
                json!({ "id": 1, "title": "Escalated" }),
            )
            .with_target(key),
        )
        .unwrap()
    else {
        panic!("lease conflict should escalate to approval");
    };
    let rejected = esc_kernel
        .decide_approval(
            esc.id,
            human,
            ApprovalDecision::Reject {
                reason: "still typing".into(),
            },
        )
        .unwrap();
    assert_eq!(rejected.approval.status, ApprovalStatus::Rejected);
    assert!(rejected.outcome.is_none());

    // 4. Headless policies: PendingWithTimeout, ImmediateReject, WhitelistOrTimeout
    let mut timeout_kernel = AgentKernel::mount_with_config(
        NotesApp::sample(),
        KernelConfig::default()
            .with_policy(agent_policy())
            .with_human_attached(false)
            .with_headless_approval_policy(HeadlessApprovalPolicy::PendingWithTimeout {
                ttl_ticks: 5,
            }),
    )
    .unwrap();
    let DispatchOutcome::PendingApproval(p) = timeout_kernel
        .dispatch(ActionRequest::new(
            agent.clone(),
            "notes.delete",
            json!({ "id": 1 }),
        ))
        .unwrap()
    else {
        panic!("expected pending");
    };
    let report = timeout_kernel.advance_clock(5);
    assert_eq!(report.expired_approvals, vec![p.id]);
    assert_eq!(
        timeout_kernel.approval(p.id).unwrap().status,
        ApprovalStatus::Expired
    );

    let mut imm_reject = AgentKernel::mount_with_config(
        NotesApp::sample(),
        KernelConfig::default()
            .with_policy(agent_policy())
            .with_human_attached(false)
            .with_headless_approval_policy(HeadlessApprovalPolicy::ImmediateReject),
    )
    .unwrap();
    assert!(matches!(
        imm_reject.dispatch(ActionRequest::new(
            agent.clone(),
            "notes.delete",
            json!({ "id": 1 }),
        )),
        Err(ActionError::PermissionDenied { .. })
    ));

    let mut whitelist = AgentKernel::mount_with_config(
        NotesApp::sample(),
        KernelConfig::default()
            .with_policy(agent_policy())
            .with_human_attached(false)
            .with_headless_approval_policy(HeadlessApprovalPolicy::WhitelistOrTimeout {
                whitelisted_actions: vec!["notes.delete".into()],
                ttl_ticks: 5,
            }),
    )
    .unwrap();
    let whitelisted_res = whitelist
        .dispatch(ActionRequest::new(
            agent,
            "notes.delete",
            json!({ "id": 1 }),
        ))
        .unwrap();
    assert!(matches!(whitelisted_res, DispatchOutcome::Applied(_)));
}

#[test]
fn blocks_agent_self_approval_targetless_lease_bypass_and_exposes_prefix_authorized_actions() {
    let prefix = SemanticKey::new("notes/list").unwrap();
    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("notes.rename")
            .with_target_prefix(prefix),
        )
        .with_rule(
            CapabilityRule::require_approval(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("notes.delete"),
        );

    let mut kernel = AgentKernel::mount_with_config(
        NotesApp::sample(),
        KernelConfig::default()
            .with_policy(policy)
            .with_human_attached(true),
    )
    .unwrap();

    let agent = Actor::agent("bot-1");
    let human = Actor::human("alice");

    // 1. Target-prefix-scoped rule still appears in authorized_actions_for
    let visible: Vec<String> = kernel
        .authorized_actions_for(&agent)
        .into_iter()
        .map(|d| d.name)
        .collect();
    assert!(visible.contains(&"notes.rename".to_string()));
    assert!(visible.contains(&"notes.delete".to_string()));

    // 2. Omitting `target` on destructive action cannot bypass an active EditLease
    let title_key = SemanticKey::new("notes/list/item:1/title").unwrap();
    kernel
        .acquire_edit_lease(title_key.clone(), human.clone(), 20)
        .unwrap();
    let targetless_bypass = kernel.dispatch(ActionRequest::new(
        agent.clone(),
        "notes.delete",
        json!({ "id": 1 }),
    ));
    assert!(matches!(
        targetless_bypass,
        Err(ActionError::LeaseConflict { .. })
    ));
    kernel.release_edit_lease(&title_key, &human);

    // 3. Agent cannot self-approve its own pending approval
    let DispatchOutcome::PendingApproval(pending) = kernel
        .dispatch(ActionRequest::new(
            agent.clone(),
            "notes.delete",
            json!({ "id": 1 }),
        ))
        .unwrap()
    else {
        panic!("expected pending approval");
    };
    let self_approve = kernel.decide_approval(
        pending.id,
        agent.clone(),
        ApprovalDecision::Approve {
            reason: Some("self-approved".into()),
        },
    );
    assert!(matches!(
        self_approve,
        Err(ActionError::PermissionDenied { .. })
    ));
    assert_eq!(
        kernel.approval(pending.id).unwrap().status,
        ApprovalStatus::Pending
    );

    // Original requester may still cancel its own pending approval
    let cancelled = kernel
        .decide_approval(
            pending.id,
            agent,
            ApprovalDecision::Cancel {
                reason: "withdrawn by agent".into(),
            },
        )
        .unwrap();
    assert_eq!(cancelled.approval.status, ApprovalStatus::Cancelled);
}
