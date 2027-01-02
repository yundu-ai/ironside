use super::*;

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
    assert!(ctrl.take_a11y_update().is_none());
    ctrl.set_screen_reader_active(true);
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

#[test]
fn standalone_component_desktop_app_projects_a11y_tree_and_dispatches_actions() {
    use ironside_reactivity::Signal;
    use ironside_widget::Button;

    let clicks = Signal::new(0usize);
    let clicks_cb = clicks;
    let mut app = DesktopApp::new(
        Button::new("Save")
            .semantic_key(sk("plain/save"))
            .on_click(move || clicks_cb.set(clicks_cb.get() + 1)),
        Size::new(320.0, 120.0),
        2.0,
    );

    let full = app
        .take_a11y_update(true)
        .expect("plain Component DesktopApp emits accessibility tree without AgentKernel");
    assert!(full.is_full_tree);
    assert!(
        full.updated_nodes
            .iter()
            .any(|n| n.semantic_key.as_ref().map(SemanticKey::as_str) == Some("plain/save"))
    );

    let res = app
        .dispatch_a11y_action(A11yActionRequestDto::by_key(
            sk("plain/save"),
            A11yActionKind::Click,
        ))
        .expect("standalone a11y click dispatches to button");
    assert!(matches!(res, A11yDispatchResult::FocusChanged { .. }));
    assert_eq!(clicks.get(), 1);
}
