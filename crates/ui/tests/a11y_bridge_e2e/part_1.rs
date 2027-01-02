use super::*;

#[test]
fn seam1_all_eight_families_layout_geometry_schema_and_accesskit_integrity() {
    let agent = ActorSelector::Kind {
        kind: ActorKind::Agent,
    };
    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(agent.clone())
                .with_action_pattern("studio.*")
                .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(agent)
                .with_action_pattern("studio.*")
                .with_min_risk(ActionRisk::Destructive),
        );
    let app_model = RichStudioApp {
        badge: "LIVE".into(),
        purged: false,
    };
    let handle = KernelHandle::spawn(
        AgentKernel::mount_with_config(app_model, KernelConfig::default().with_policy(policy))
            .unwrap(),
    );

    let families: HashSet<SemanticFamily> = handle
        .snapshot()
        .wait()
        .semantic_tree
        .nodes()
        .values()
        .map(|n| n.role.family())
        .collect();
    assert_eq!(families.len(), 8);

    let (surface, sync) = KernelSurface::attach(
        handle.clone(),
        Actor::human("local-user").with_session("desktop"),
        SemanticRenderMetrics::desktop(),
        ViewOverrideRegistry::new(),
    );
    let mut app =
        DesktopApp::with_kernel_sync(surface, sync.clone(), Size::new(960.0, 1200.0), 2.0);

    let DispatchOutcome::PendingApproval(rec) = handle
        .dispatch(ActionRequest::new(
            Actor::agent("studio-bot"),
            "studio.purge",
            json!({}),
        ))
        .wait()
        .expect("purge queues approval")
    else {
        panic!("expected PendingApproval");
    };
    assert!(sync.sync_now() && app.flush_external_updates());

    let full = app.take_a11y_update(false).expect("initial full update");
    assert!(full.is_full_tree && app.take_a11y_update(false).is_none());

    let tree = app.current_a11y_tree().unwrap();
    let player = tree.get_by_semantic_key(&sk("studio/player")).unwrap();
    assert_eq!(player.role, Role::Video);
    assert!(
        player
            .description
            .as_deref()
            .is_some_and(|d| d.contains("欢迎体验 Ironside 无障碍桥接"))
    );

    let chart = tree.get_by_semantic_key(&sk("studio/chart")).unwrap();
    assert_eq!(chart.role, Role::GraphicsObject);
    assert_eq!(chart.label.as_deref(), Some("Latency Chart"));
    assert!(
        chart
            .description
            .as_deref()
            .is_some_and(|d| d.contains("P99 latency under 2ms") && d.contains("GPU"))
    );

    for key in [
        sk("studio"),
        sk("studio/header/title"),
        sk("studio/chapters"),
        sk("studio/play"),
        sk("studio/alert"),
        sk("studio/player"),
        sk("studio/chart"),
        sk("studio/waveform"),
        sk("studio/native"),
        sk("studio/custom"),
        sk(APPROVALS_ROOT_KEY),
        approval_action_key(rec.id, "approve"),
        approval_action_key(rec.id, "reject"),
    ] {
        let b = tree
            .get_by_semantic_key(&key)
            .unwrap_or_else(|| panic!("missing `{key}`"))
            .bounds;
        assert!(
            b.width > 0.0 && b.height > 0.0,
            "`{key}` zero bounds: {b:?}"
        );
    }

    assert_schema(
        CoreSchemaName::A11ySnapshotDto,
        &serde_json::to_value(app.a11y_snapshot().unwrap()).unwrap(),
    );
    assert_schema(
        CoreSchemaName::A11yTreeUpdateDto,
        &serde_json::to_value(A11yTreeUpdateDto::from(&full)).unwrap(),
    );

    handle
        .dispatch(ActionRequest::new(
            Actor::agent("studio-bot"),
            "studio.set_badge",
            json!({ "badge": "REC" }),
        ))
        .wait()
        .unwrap();
    assert!(sync.sync_now() && app.flush_external_updates());
    let delta = app.take_a11y_update(false).expect("minimal delta");
    assert!(!delta.is_full_tree && delta.updated_nodes.len() == 1);
    assert_eq!(
        delta.updated_nodes[0].semantic_key,
        Some(sk("studio/header/badge"))
    );

    #[cfg(feature = "a11y-accesskit")]
    verify_accesskit_tree_integrity(&full, &delta);
}

#[test]
fn seam2_todo_focus_migration_stable_ids_and_assertive_approval_announcement() {
    let handle = spawn_todo_kernel();
    let (mut app, sync) = mount_todo_desktop(&handle);
    assert!(app.take_a11y_update(false).unwrap().is_full_tree);

    let tree0 = app.current_a11y_tree().unwrap();
    let item1_id = tree0.id_for_key(&sk("todo/list/item:1")).unwrap();
    let item2_id_before = tree0.id_for_key(&sk("todo/list/item:2")).unwrap();
    let item2_toggle_before = tree0.id_for_key(&sk("todo/list/item:2/toggle")).unwrap();

    let input_key = sk("todo/input");
    app.dispatch_a11y_action(A11yActionRequestDto::by_key(
        input_key.clone(),
        A11yActionKind::Focus,
    ))
    .unwrap();
    let focus_delta = app.take_a11y_update(false).unwrap();
    assert!(!focus_delta.is_full_tree && focus_delta.focus_changed);
    assert_eq!(
        focus_delta.focus_id,
        app.current_a11y_tree().unwrap().id_for_key(&input_key)
    );

    let del_req = ActionRequest::new(
        Actor::human("local-user"),
        "todo.delete",
        json!({ "id": 1 }),
    )
    .with_target(sk("todo/list/item:1"));
    handle.dispatch(del_req).wait().expect("delete item 1");
    assert!(sync.sync_now() && app.flush_external_updates());

    let del_delta = app.take_a11y_update(false).unwrap();
    assert!(!del_delta.is_full_tree && del_delta.removed_nodes.contains(&item1_id));
    let tree1 = app.current_a11y_tree().unwrap();
    assert_eq!(
        tree1.id_for_key(&sk("todo/list/item:2")),
        Some(item2_id_before)
    );
    assert_eq!(
        tree1.id_for_key(&sk("todo/list/item:2/toggle")),
        Some(item2_toggle_before)
    );
    assert!(
        del_delta
            .updated_nodes
            .iter()
            .all(|n| n.semantic_key.as_ref().map(SemanticKey::as_str) != Some("todo/header/title"))
    );

    let agent_del = ActionRequest::new(
        Actor::agent("ai-assistant"),
        "todo.delete",
        json!({ "id": 2 }),
    )
    .with_target(sk("todo/list/item:2"));
    assert!(matches!(
        handle.dispatch(agent_del).wait().unwrap(),
        DispatchOutcome::PendingApproval(_)
    ));
    assert!(sync.sync_now() && app.flush_external_updates());

    let approval_delta = app.take_a11y_update(false).unwrap();
    assert!(
        approval_delta.updated_nodes.iter().any(|n| n
            .semantic_key
            .as_ref()
            .map(SemanticKey::as_str)
            == Some(APPROVALS_ROOT_KEY))
    );
    assert!(approval_delta.live_announcements.iter().any(|a| {
        a.semantic_key.as_str() == APPROVALS_ROOT_KEY
            && a.politeness == LiveRegionPoliteness::Assertive
    }));
}
