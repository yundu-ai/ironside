use super::*;

#[test]
fn enforces_default_deny_for_agent_and_plugin_and_optimistic_concurrency() {
    let mut kernel = AgentKernel::mount(NotesApp::sample()).unwrap();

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

    let human_edit = kernel.dispatch(
        ActionRequest::new(
            human.clone(),
            "notes.rename",
            json!({ "id": 2, "title": "Write More Tests" }),
        )
        .with_target(title_key.clone()),
    );
    assert!(matches!(human_edit, Ok(DispatchOutcome::Applied(_))));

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

    let agent_read = kernel
        .dispatch(ActionRequest::new(agent.clone(), "notes.read", json!({})).with_target(item_key));
    assert!(matches!(agent_read, Ok(DispatchOutcome::Applied(_))));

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
