use super::*;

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

    let visible: Vec<String> = kernel
        .authorized_actions_for(&agent)
        .into_iter()
        .map(|d| d.name)
        .collect();
    assert!(visible.contains(&"notes.rename".to_string()));
    assert!(visible.contains(&"notes.delete".to_string()));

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
