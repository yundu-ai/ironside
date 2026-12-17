//! Offline 3-Seam E2E verification for Phase 3C:
//! - Seam 1: All 8 semantic families + MediaTrack + VectorGraphic + Approval -> layout geometry + DTO Schema + AccessKit TreeUpdate
//! - Seam 2: TodoKernelApp focus shift, list head deletion ID stability, and Assertive Approval live announcement
//! - Seam 3: MockAccessibilityHost + DesktopApp + AppController action replay driving TodoKernelApp + error notice flush

mod common;

use std::collections::HashSet;

use common::{RichStudioApp, assert_schema, mount_todo_desktop, sk, spawn_todo_kernel};
use ironside_core::a11y::{
    A11yActionKind, A11yActionRequestDto, A11ySnapshotDto, A11yTreeUpdateDto, APPROVALS_ROOT_KEY,
    Role, approval_action_key,
};
use ironside_core::agent::{
    ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector, ApprovalStatus,
    CapabilityPolicy, CapabilityRule, DispatchOutcome, Revision,
};
use ironside_core::geometry::Size;
use ironside_core::semantic::{LiveRegionPoliteness, SemanticFamily, SemanticKey};
use ironside_kernel::{AgentKernel, KernelConfig, KernelHandle};
use ironside_platform::MockAccessibilityHost;
use ironside_protocol::schema::CoreSchemaName;
use ironside_ui::todo_app::todo_view_overrides;
use ironside_ui::{AppController, AppLifecycleState, DesktopApp};
use ironside_widget::semantic_surface::{
    A11yDispatchResult, KernelSurface, SemanticRenderMetrics, ViewOverrideRegistry,
};
use serde_json::json;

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

#[cfg(feature = "a11y-accesskit")]
fn verify_accesskit_tree_integrity(
    full: &ironside_core::a11y::AccessibilityTreeUpdate,
    delta: &ironside_core::a11y::AccessibilityTreeUpdate,
) {
    use ironside_platform::a11y::accesskit;
    use ironside_ui::to_accesskit_update;
    use std::collections::HashMap;

    let ak_full = to_accesskit_update(full, 2.0);
    assert_eq!(ak_full.tree_id, accesskit::TreeId::ROOT);
    let root_ak = ak_full.tree.as_ref().expect("TreeInfo on full tree").root;
    let by_id: HashMap<_, _> = ak_full.nodes.iter().map(|(id, n)| (*id, n)).collect();
    let (mut reachable, mut stack) = (HashSet::new(), vec![root_ak]);
    while let Some(id) = stack.pop() {
        assert!(by_id.contains_key(&id), "missing child {id:?}");
        if reachable.insert(id) {
            stack.extend_from_slice(by_id[&id].children());
        }
    }
    assert_eq!(reachable.len(), by_id.len(), "zero orphan nodes");

    let play = full
        .updated_nodes
        .iter()
        .find(|n| n.semantic_key.as_ref().map(SemanticKey::as_str) == Some("studio/play"))
        .unwrap();
    let b = by_id[&accesskit::NodeId(play.id.value())].bounds().unwrap();
    assert!((b.x0 - f64::from(play.bounds.x) * 2.0).abs() < 1e-3);
    assert!((b.y0 - f64::from(play.bounds.y) * 2.0).abs() < 1e-3);
    assert!((b.x1 - f64::from(play.bounds.x + play.bounds.width) * 2.0).abs() < 1e-3);
    assert!((b.y1 - f64::from(play.bounds.y + play.bounds.height) * 2.0).abs() < 1e-3);

    let ak_delta = to_accesskit_update(delta, 2.0);
    assert!(ak_delta.tree.is_none() && ak_delta.nodes.len() == 1);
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

#[test]
fn seam3_mock_host_and_app_controller_replay_todo_e2e_with_action_log_audit() {
    let handle = spawn_todo_kernel();
    let (mut app, sync) = mount_todo_desktop(&handle);
    let mut host = MockAccessibilityHost::new();
    assert!(app.pump_accessibility_host(&mut host).is_empty());
    assert!(host.pushed_updates().len() == 1 && host.pushed_updates()[0].is_full_tree);

    let input_key = sk("todo/input");
    let focus_req = A11yActionRequestDto::by_key(input_key.clone(), A11yActionKind::Focus);
    assert_schema(
        CoreSchemaName::A11yActionRequestDto,
        &serde_json::to_value(&focus_req).unwrap(),
    );
    host.enqueue_action(focus_req);
    assert_eq!(
        app.pump_accessibility_host(&mut host)[0],
        Ok(A11yDispatchResult::FocusChanged {
            focused_key: Some(input_key.clone()),
            lease_acquired: true
        })
    );

    let agent = Actor::agent("agent-bot").with_session("mcp");
    let conflict = handle
        .dispatch(ActionRequest::new(
            agent.clone(),
            "todo.add",
            json!({ "title": "x" }),
        ))
        .wait();
    assert!(matches!(conflict, Err(ActionError::LeaseConflict { .. })));

    let set_req = A11yActionRequestDto::by_key(input_key.clone(), A11yActionKind::SetValue)
        .with_text("买牛奶");
    assert_schema(
        CoreSchemaName::A11yActionRequestDto,
        &serde_json::to_value(&set_req).unwrap(),
    );
    host.enqueue_action(set_req);
    assert!(matches!(
        app.pump_accessibility_host(&mut host)[0],
        Ok(A11yDispatchResult::DraftUpdated {
            dispatched: None,
            ..
        })
    ));
    assert_eq!(sync.revision(), Revision::initial());
    assert_eq!(
        app.current_a11y_tree()
            .unwrap()
            .get_by_semantic_key(&input_key)
            .unwrap()
            .value
            .as_deref(),
        Some("买牛奶")
    );

    host.enqueue_action(decode_or_direct_click(&app, &input_key));
    assert!(matches!(
        app.pump_accessibility_host(&mut host)[0],
        Ok(A11yDispatchResult::ActionDispatched { ref action, outcome: DispatchOutcome::Applied(_), .. }) if action == "todo.add"
    ));
    assert_eq!(sync.revision(), Revision::new(1));
    assert!(
        handle
            .snapshot()
            .wait()
            .semantic_tree
            .nodes()
            .values()
            .any(|n| n.label.as_deref() == Some("买牛奶"))
    );

    let toggle_key = sk("todo/list/item:1/toggle");
    host.enqueue_action(A11yActionRequestDto::by_key(
        toggle_key.clone(),
        A11yActionKind::Click,
    ));
    assert!(matches!(
        app.pump_accessibility_host(&mut host)[0],
        Ok(A11yDispatchResult::ActionDispatched { ref action, outcome: DispatchOutcome::Applied(_), .. }) if action == "todo.toggle"
    ));
    assert_eq!(sync.revision(), Revision::new(2));
    assert_eq!(
        handle
            .snapshot()
            .wait()
            .semantic_tree
            .get_by_key(&toggle_key)
            .unwrap()
            .state
            .checked,
        Some(true)
    );

    let DispatchOutcome::PendingApproval(rec) = handle
        .dispatch(
            ActionRequest::new(agent, "todo.delete", json!({ "id": 1 }))
                .with_target(sk("todo/list/item:1")),
        )
        .wait()
        .unwrap()
    else {
        panic!("expected PendingApproval");
    };
    assert!(sync.sync_now() && app.flush_external_updates());
    let _ = app.pump_accessibility_host(&mut host);

    host.enqueue_action(decode_or_direct_click(
        &app,
        &approval_action_key(rec.id, "approve"),
    ));
    assert_eq!(
        app.pump_accessibility_host(&mut host)[0],
        Ok(A11yDispatchResult::ApprovalDecided {
            approval_id: rec.id,
            approved: true,
            status: ApprovalStatus::Approved
        })
    );
    assert_eq!(sync.revision(), Revision::new(3));
    assert!(handle.snapshot().wait().pending_approvals.is_empty());

    let log = handle.action_log().wait().unwrap();
    let a11y_actions: Vec<&str> = log
        .iter()
        .filter(|e| {
            e.actor.kind == ActorKind::Human
                && e.actor.id == "local-user"
                && e.actor.session_id.as_deref() == Some("a11y")
        })
        .map(|e| e.action.as_str())
        .collect();
    assert!(a11y_actions.contains(&"todo.add") && a11y_actions.contains(&"todo.toggle"));

    // Part B: AppController mobile/HarmonyOS hooks across StartedNoSurface, Active, and Paused.
    let mobile_handle = spawn_todo_kernel();
    let mut ctrl = AppController::new();
    ctrl.start_with_kernel(
        mobile_handle.clone(),
        Actor::human("mobile-user").with_session("mobile"),
        SemanticRenderMetrics::mobile(),
        todo_view_overrides(),
    );
    assert_eq!(ctrl.state(), AppLifecycleState::StartedNoSurface);

    let snap = ctrl.export_a11y_snapshot().unwrap();
    let rt: A11ySnapshotDto = serde_json::from_str(&serde_json::to_string(&snap).unwrap()).unwrap();
    assert_eq!(snap, rt);
    assert_schema(
        CoreSchemaName::A11ySnapshotDto,
        &serde_json::to_value(&snap).unwrap(),
    );
    assert!(ctrl.take_a11y_update().unwrap().is_full_tree && ctrl.take_a11y_update().is_none());

    ctrl.dispatch_a11y_action(A11yActionRequestDto::by_key(
        input_key.clone(),
        A11yActionKind::Focus,
    ))
    .unwrap();
    assert_eq!(mobile_handle.snapshot().wait().active_leases.len(), 1);

    ctrl.attach_headless_surface(780, 1688, 2.0).unwrap();
    ctrl.dispatch_a11y_action(
        A11yActionRequestDto::by_key(input_key.clone(), A11yActionKind::SetValue)
            .with_text("移动端读屏待办"),
    )
    .unwrap();
    ctrl.dispatch_a11y_action(A11yActionRequestDto::by_key(
        input_key,
        A11yActionKind::Click,
    ))
    .unwrap();
    assert_eq!(ctrl.revision(), Some(Revision::new(1)));
    assert_schema(
        CoreSchemaName::A11yTreeUpdateDto,
        &serde_json::to_value(ctrl.take_a11y_update().unwrap()).unwrap(),
    );

    ctrl.on_background();
    assert_eq!(ctrl.state(), AppLifecycleState::Paused);
    assert!(mobile_handle.snapshot().wait().active_leases.is_empty());
}

fn decode_or_direct_click(app: &DesktopApp, key: &SemanticKey) -> A11yActionRequestDto {
    #[cfg(feature = "a11y-accesskit")]
    {
        use ironside_platform::a11y::accesskit;
        use ironside_ui::from_accesskit_action;
        let tree = app.current_a11y_tree().unwrap();
        let node_id = tree.id_for_key(key).unwrap();
        let ak_req = accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target_tree: accesskit::TreeId::ROOT,
            target_node: accesskit::NodeId(node_id.value()),
            data: None,
        };
        from_accesskit_action(&ak_req, tree).expect("AccessKit Click decodes")
    }
    #[cfg(not(feature = "a11y-accesskit"))]
    {
        let _ = app;
        A11yActionRequestDto::by_key(key.clone(), A11yActionKind::Click)
    }
}
