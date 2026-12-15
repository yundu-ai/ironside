//! State-machine property tests for `AgentKernel` invariants:
//! - Monotonic `Revision` & `LogicalTick`
//! - Exact RFC 6902 patch roundtrip (`apply_rfc6902_patch(prev, patch) == next`)
//! - `catch_up_since` reconstruction equivalence
//! - `EditLease` pairwise mutual exclusion and `affected_targets` enforcement on both dispatch & approve
//! - `Approval` security (no Agent/Plugin self-approval), TTL >= 1 active-on-creation, terminal monotonicity
//! - Deterministic `replay_action_log_ndjson` equivalence (including `EscalateToApproval` and `ApprovalStale`)

use std::collections::BTreeMap;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    ApprovalDecision, ApprovalId, ApprovalStatus, CapabilityPolicy, CapabilityRule,
    CatchUpResponse, DispatchOutcome, LeaseConflictPolicy, Revision,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{
    AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, apply_rfc6902_patch,
    replay_action_log_ndjson,
};
use proptest::prelude::*;
use serde_json::{Value, json};

#[derive(Clone)]
struct ModelApp {
    items: BTreeMap<u64, String>,
    next_id: u64,
}

impl ModelApp {
    fn new() -> Self {
        let mut items = BTreeMap::new();
        items.insert(1, "alpha".to_string());
        items.insert(2, "beta".to_string());
        Self { items, next_id: 3 }
    }
}

impl KernelApp for ModelApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("model.app", "Model", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "item.read",
                "Read",
                "Read item count",
                ActionRisk::Read,
                json!({ "type": "object" }),
            ),
            ActionDescriptor::new(
                "item.add",
                "Add",
                "Add item",
                ActionRisk::Write,
                json!({ "type": "object" }),
            ),
            ActionDescriptor::new(
                "item.rename",
                "Rename",
                "Rename item",
                ActionRisk::Write,
                json!({ "type": "object" }),
            ),
            ActionDescriptor::new(
                "item.delete",
                "Delete",
                "Delete item",
                ActionRisk::Destructive,
                json!({ "type": "object" }),
            ),
        ]
    }

    fn affected_targets(&self, request: &ActionRequest) -> Vec<SemanticKey> {
        let mut out = Vec::new();
        if let Some(t) = &request.target {
            out.push(t.clone());
        }
        if matches!(request.action.as_str(), "item.rename" | "item.delete")
            && let Some(id) = request.params.get("id").and_then(Value::as_u64)
            && let Ok(key) = SemanticKey::new(format!("app/list/item:{id}"))
            && !out.contains(&key)
        {
            out.push(key);
        }
        out
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "item.read" => Ok(json!({ "count": self.items.len() })),
            "item.add" => {
                let id = self.next_id;
                self.next_id += 1;
                let title = request
                    .params
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("new")
                    .to_string();
                self.items.insert(id, title);
                Ok(json!({ "id": id }))
            }
            "item.rename" => {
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
                    .unwrap_or("renamed")
                    .to_string();
                let slot = self
                    .items
                    .get_mut(&id)
                    .ok_or_else(|| ActionError::ExecutionFailed {
                        reason: format!("item {id} missing"),
                    })?;
                *slot = title;
                Ok(json!({ "id": id }))
            }
            "item.delete" => {
                let id = request
                    .params
                    .get("id")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "missing id".into(),
                    })?;
                if self.items.remove(&id).is_none() {
                    return Err(ActionError::ExecutionFailed {
                        reason: format!("item {id} missing"),
                    });
                }
                Ok(json!({ "deleted": id }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("app")?, SemanticRole::Document)
                .with_label("Model"),
        )?;
        let list = b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("app/list")?, SemanticRole::List),
        )?;
        for (id, title) in &self.items {
            b.add_child(
                list,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("app/list/item:{id}"))?,
                    SemanticRole::ListItem,
                )
                .with_label(title.clone())
                .with_value(title.clone()),
            )?;
        }
        b.build()
    }
}

fn model_config(lease_policy: LeaseConflictPolicy, approval_ttl: u64) -> KernelConfig {
    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("item.*")
            .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("item.delete")
            .with_min_risk(ActionRisk::Destructive),
        );
    KernelConfig::default()
        .with_policy(policy)
        .with_human_attached(true)
        .with_lease_conflict_policy(lease_policy)
        .with_default_approval_ttl(Some(approval_ttl))
        .with_action_log_capacity(512)
}

#[derive(Debug, Clone)]
enum Cmd {
    Add {
        by_agent: bool,
        title: String,
    },
    Rename {
        by_agent: bool,
        id: u64,
        title: String,
        omit_target: bool,
    },
    Delete {
        by_agent: bool,
        id: u64,
        omit_target: bool,
    },
    AcquireLease {
        by_agent: bool,
        id: u64,
        ttl: u64,
    },
    ReleaseLease {
        by_agent: bool,
        id: u64,
    },
    DecideApproval {
        id: u64,
        decider: u8,
        mode: u8,
    },
    AdvanceClock(u64),
}

fn cmd_strategy() -> impl Strategy<Value = Cmd> {
    prop_oneof![
        3 => (any::<bool>(), "[a-z]{1,6}").prop_map(|(by_agent, title)| Cmd::Add { by_agent, title }),
        4 => (any::<bool>(), 1u64..6, "[a-z]{1,6}", any::<bool>()).prop_map(|(by_agent, id, title, omit_target)| Cmd::Rename { by_agent, id, title, omit_target }),
        4 => (any::<bool>(), 1u64..6, any::<bool>()).prop_map(|(by_agent, id, omit_target)| Cmd::Delete { by_agent, id, omit_target }),
        2 => (any::<bool>(), 1u64..5, 0u64..6).prop_map(|(by_agent, id, ttl)| Cmd::AcquireLease { by_agent, id, ttl }),
        2 => (any::<bool>(), 1u64..5).prop_map(|(by_agent, id)| Cmd::ReleaseLease { by_agent, id }),
        4 => (1u64..10, 0u8..3, 0u8..3).prop_map(|(id, decider, mode)| Cmd::DecideApproval { id, decider, mode }),
        2 => (0u64..4).prop_map(Cmd::AdvanceClock),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Full AgentKernel state-machine model check:
    /// verifies RFC 6902 patch exactness, catch-up equivalence, lease mutual exclusion,
    /// approval security & terminal-state monotonicity, and deterministic NDJSON replay.
    #[test]
    fn prop_agent_kernel_state_machine_and_deterministic_replay(
        cmds in prop::collection::vec(cmd_strategy(), 1..40),
        escalate_leases in any::<bool>(),
        approval_ttl in 0u64..5,
    ) {
        let lease_policy = if escalate_leases {
            LeaseConflictPolicy::EscalateToApproval
        } else {
            LeaseConflictPolicy::Reject
        };
        let cfg = model_config(lease_policy, approval_ttl);
        let mut kernel = AgentKernel::mount_with_config(ModelApp::new(), cfg.clone()).unwrap();
        let human = Actor::human("alice");
        let agent = Actor::agent("bot");
        let plugin = Actor::plugin("plug");

        let mut snapshots: BTreeMap<Revision, SemanticTree> = BTreeMap::new();
        snapshots.insert(kernel.revision(), kernel.semantic_tree().clone());
        let mut terminal_approvals: BTreeMap<ApprovalId, ApprovalStatus> = BTreeMap::new();

        for cmd in cmds {
            let prev_rev = kernel.revision();
            let prev_tree = kernel.semantic_tree().clone();
            let prev_clock = kernel.clock();

            match cmd {
                Cmd::Add { by_agent, title } => {
                    let actor = if by_agent { agent.clone() } else { human.clone() };
                    let res = kernel.dispatch(ActionRequest::new(actor, "item.add", json!({ "title": title })));
                    if let Ok(DispatchOutcome::Applied(out)) = res {
                        prop_assert_eq!(out.revision, prev_rev.next());
                        let patch = kernel.last_patch().expect("commit produces patch");
                        let patched = apply_rfc6902_patch(&prev_tree, patch).expect("patch applies cleanly");
                        prop_assert_eq!(&patched, kernel.semantic_tree());
                    } else {
                        prop_assert_eq!(kernel.revision(), prev_rev);
                    }
                }
                Cmd::Rename { by_agent, id, title, omit_target } => {
                    let actor = if by_agent { agent.clone() } else { human.clone() };
                    let mut req = ActionRequest::new(actor, "item.rename", json!({ "id": id, "title": title }));
                    if !omit_target {
                        req = req.with_target(SemanticKey::new(format!("app/list/item:{id}")).unwrap());
                    }
                    let res = kernel.dispatch(req);
                    match res {
                        Ok(DispatchOutcome::Applied(out)) => {
                            prop_assert_eq!(out.revision, prev_rev.next());
                            let patch = kernel.last_patch().expect("commit produces patch");
                            let patched = apply_rfc6902_patch(&prev_tree, patch).expect("patch applies cleanly");
                            prop_assert_eq!(&patched, kernel.semantic_tree());
                        }
                        Ok(DispatchOutcome::PendingApproval(rec)) => {
                            prop_assert_eq!(kernel.revision(), prev_rev);
                            // Newly created approval must never be immediately expired at creation tick
                            if let Some(exp) = rec.expires_at {
                                prop_assert!(exp > kernel.clock());
                            }
                        }
                        Err(_) => {
                            prop_assert_eq!(kernel.revision(), prev_rev);
                        }
                    }
                }
                Cmd::Delete { by_agent, id, omit_target } => {
                    let actor = if by_agent { agent.clone() } else { human.clone() };
                    let mut req = ActionRequest::new(actor, "item.delete", json!({ "id": id }));
                    if !omit_target {
                        req = req.with_target(SemanticKey::new(format!("app/list/item:{id}")).unwrap());
                    }
                    let res = kernel.dispatch(req);
                    match res {
                        Ok(DispatchOutcome::Applied(out)) => {
                            prop_assert_eq!(out.revision, prev_rev.next());
                            let patch = kernel.last_patch().expect("commit produces patch");
                            let patched = apply_rfc6902_patch(&prev_tree, patch).expect("patch applies cleanly");
                            prop_assert_eq!(&patched, kernel.semantic_tree());
                        }
                        Ok(DispatchOutcome::PendingApproval(rec)) => {
                            prop_assert_eq!(kernel.revision(), prev_rev);
                            if let Some(exp) = rec.expires_at {
                                prop_assert!(exp > kernel.clock());
                            }
                        }
                        Err(_) => {
                            prop_assert_eq!(kernel.revision(), prev_rev);
                        }
                    }
                }
                Cmd::AcquireLease { by_agent, id, ttl } => {
                    let actor = if by_agent { agent.clone() } else { human.clone() };
                    let key = SemanticKey::new(format!("app/list/item:{id}")).unwrap();
                    let _ = kernel.acquire_edit_lease(key, actor, ttl);
                }
                Cmd::ReleaseLease { by_agent, id } => {
                    let actor = if by_agent { agent.clone() } else { human.clone() };
                    let key = SemanticKey::new(format!("app/list/item:{id}")).unwrap();
                    let _ = kernel.release_edit_lease(&key, &actor);
                }
                Cmd::DecideApproval { id, decider, mode } => {
                    let approval_id = ApprovalId::new(id);
                    let actor = match decider {
                        0 => human.clone(),
                        1 => agent.clone(),
                        _ => plugin.clone(),
                    };
                    let decision = match mode {
                        0 => ApprovalDecision::Approve { reason: Some("ok".into()) },
                        1 => ApprovalDecision::Reject { reason: "no".into() },
                        _ => ApprovalDecision::Cancel { reason: "cancel".into() },
                    };
                    let was_pending = kernel
                        .approval(approval_id)
                        .is_some_and(|r| r.status == ApprovalStatus::Pending && r.expires_at.is_none_or(|e| kernel.clock() < e));
                    let res = kernel.decide_approval(approval_id, actor.clone(), decision.clone());

                    // Security invariant: Agent/Plugin can never Approve or Reject
                    if matches!(actor.kind, ActorKind::Agent | ActorKind::Plugin)
                        && matches!(decision, ApprovalDecision::Approve { .. } | ApprovalDecision::Reject { .. })
                        && was_pending
                    {
                        let denied = matches!(res, Err(ActionError::PermissionDenied { .. }));
                        prop_assert!(denied, "expected PermissionDenied, got {:?}", res);
                    }

                    if let Ok(resolution) = res {
                        if let Some(out) = resolution.outcome {
                            prop_assert_eq!(out.revision, prev_rev.next());
                            let patch = kernel.last_patch().expect("approved commit produces patch");
                            let patched = apply_rfc6902_patch(&prev_tree, patch).expect("patch applies cleanly");
                            prop_assert_eq!(&patched, kernel.semantic_tree());
                        } else {
                            prop_assert_eq!(kernel.revision(), prev_rev);
                        }
                    }
                }
                Cmd::AdvanceClock(delta) => {
                    let report = kernel.advance_clock(delta);
                    prop_assert!(report.now >= prev_clock);
                }
            }

            // Record snapshot on revision advance
            if kernel.revision() != prev_rev {
                snapshots.insert(kernel.revision(), kernel.semantic_tree().clone());
            }

            // Invariant: active leases never conflict pairwise
            let leases = kernel.active_leases();
            for i in 0..leases.len() {
                for j in (i + 1)..leases.len() {
                    prop_assert!(!leases[i].conflicts_with(&leases[j].holder, &leases[j].target));
                }
            }

            // Invariant: terminal approval statuses never mutate again
            for rec in kernel.approvals() {
                if let Some(&prev_status) = terminal_approvals.get(&rec.id) {
                    prop_assert_eq!(rec.status, prev_status);
                } else if rec.status != ApprovalStatus::Pending {
                    terminal_approvals.insert(rec.id, rec.status);
                }
            }
        }

        // Invariant: catch_up_since reconstructs exact current tree from every historical revision
        for (rev, base_tree) in &snapshots {
            match kernel.catch_up_since(*rev) {
                CatchUpResponse::UpToDate { revision } => {
                    prop_assert_eq!(revision, kernel.revision());
                    prop_assert_eq!(base_tree, kernel.semantic_tree());
                }
                CatchUpResponse::Patches { from, to, patches } => {
                    prop_assert_eq!(from, *rev);
                    prop_assert_eq!(to, kernel.revision());
                    let mut rebuilt = base_tree.clone();
                    for p in &patches {
                        rebuilt = apply_rfc6902_patch(&rebuilt, p).expect("catch-up patch applies");
                    }
                    prop_assert_eq!(&rebuilt, kernel.semantic_tree());
                }
                CatchUpResponse::ResyncRequired { .. } => {
                    // Window capacity is 512 and sequence <= 40, so resync should not trigger here
                    prop_assert!(false, "unexpected ResyncRequired within capacity");
                }
            }
        }

        // Invariant: NDJSON deterministic replay reproduces exact revision, SemanticTree, and approvals
        let ndjson = kernel.export_action_log_ndjson().expect("export ndjson");
        let replayed = replay_action_log_ndjson(ModelApp::new(), cfg, &ndjson)
            .expect("deterministic replay succeeds");
        prop_assert_eq!(replayed.revision(), kernel.revision());
        prop_assert_eq!(replayed.semantic_tree(), kernel.semantic_tree());
        for live_rec in kernel.approvals() {
            let replayed_rec = replayed.approval(live_rec.id).expect("approval exists in replay");
            if live_rec.status != ApprovalStatus::Expired {
                prop_assert_eq!(replayed_rec.status, live_rec.status);
            }
        }
    }
}

/// Regression for Counterexample #8: approving a pending action whose `target` was omitted
/// must still enforce `KernelApp::affected_targets` against active `EditLease`s.
#[test]
fn approval_enforces_affected_targets_edit_lease_when_target_omitted() {
    let mut kernel = AgentKernel::mount_with_config(
        ModelApp::new(),
        model_config(LeaseConflictPolicy::Reject, 60),
    )
    .unwrap();
    let human = Actor::human("alice");
    let agent = Actor::agent("bot");

    // Agent requests targetless `item.delete` on id=1 -> suspended for approval
    let DispatchOutcome::PendingApproval(pending) = kernel
        .dispatch(ActionRequest::new(agent, "item.delete", json!({ "id": 1 })))
        .unwrap()
    else {
        panic!("expected PendingApproval");
    };

    // Human acquires EditLease on `app/list/item:1` while approval is pending
    let item_key = SemanticKey::new("app/list/item:1").unwrap();
    kernel
        .acquire_edit_lease(item_key.clone(), human.clone(), 20)
        .unwrap();

    // Approving must detect conflict via `affected_targets` even though `request.target` is None
    let err = kernel
        .decide_approval(
            pending.id,
            human,
            ApprovalDecision::Approve { reason: None },
        )
        .unwrap_err();
    assert!(matches!(err, ActionError::LeaseConflict { target, .. } if target == item_key));
    assert_eq!(kernel.revision(), Revision::initial());
}
