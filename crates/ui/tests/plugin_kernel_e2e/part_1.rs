use super::*;

#[test]
fn static_plugin_kernel_bridge_e2e_and_unload_reclamation() {
    let plugin_key = "org.ironside.todo-static";
    let policy = todo_plugin_policy(plugin_key);

    let mut kernel = AgentKernel::mount_with_config(
        TodoKernelApp::with_sample_items(),
        KernelConfig::default()
            .with_policy(policy.clone())
            .with_human_attached(true),
    )
    .expect("mount TodoKernelApp");

    let mut runtime = PluginRuntime::with_policy(policy);
    runtime
        .registry_mut()
        .define_extension_point(ExtensionPointDefinition::new(
            ExtensionPointId::new("app.command"),
            "Todo command palette",
        ))
        .expect("define app.command extension point");

    let manifest = PluginManifest {
        plugin: PluginInfo {
            id: plugin_key.to_string(),
            name: "Static Todo Plugin".to_string(),
            version: "1.0.0".to_string(),
            api: "^0.1".to_string(),
            license: "MIT OR Apache-2.0".to_string(),
            entry: "todo-static".to_string(),
            runtime: RuntimeType::Static,
            targets: vec![],
            description: Some("Static plugin E2E test".to_string()),
            author: Some("Ironside".to_string()),
        },
        dependencies: vec![],
        capabilities: vec![
            "semantic.read".to_string(),
            "extension.register".to_string(),
            "island.declare".to_string(),
            "todo.add".to_string(),
        ],
        contributes: vec![Contribution {
            extension_point: "app.command".to_string(),
            data: json!({ "cmd": "todo.static.manifest" }),
        }],
    };

    let plugin_id = runtime
        .load_static_plugin(manifest, Box::new(TodoStaticPlugin))
        .expect("load static plugin");

    let mut bridge = KernelPluginBridge::new(&mut kernel);
    runtime
        .init_plugin_with_bridge(plugin_id, &mut bridge)
        .expect("static on_init succeeds");
    runtime
        .activate_plugin_with_bridge(plugin_id, &mut bridge)
        .expect("static on_activate succeeds");

    assert_eq!(
        runtime.get_plugin_state(plugin_id),
        Some(PluginState::Running)
    );
    assert_eq!(bridge.kernel().revision(), Revision::new(1));
    assert_eq!(bridge.kernel().app().items().len(), 3);
    assert_eq!(bridge.kernel().app().items()[2].title, "静态插件添加待办");
    assert!(
        bridge
            .kernel()
            .semantic_tree()
            .get_by_key(&SemanticKey::new("todo/list/item:3").unwrap())
            .is_some()
    );

    let log = bridge.kernel().action_log().expect("read action log");
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].actor, Actor::plugin(plugin_key));
    assert_eq!(log[0].actor.kind, ActorKind::Plugin);
    assert_eq!(log[0].action, "todo.add");
    assert_eq!(log[0].revision_before, Revision::initial());
    assert_eq!(log[0].revision_after, Revision::new(1));
    assert!(matches!(log[0].outcome, ActionLogOutcome::Applied { .. }));

    assert_eq!(
        runtime.registry().contributions_for_plugin(plugin_id).len(),
        2
    );
    let island_key = SemanticKey::new("todo/plugins/static-panel").unwrap();
    let island = bridge
        .declared_island(plugin_key, &island_key)
        .expect("declared native island is registered");
    assert_eq!(island.provider_plugin_id.as_deref(), Some(plugin_key));
    assert_eq!(island.host_kind, "panel");
    assert_eq!(bridge.declared_islands_for_plugin(plugin_key).len(), 1);

    runtime
        .unload_plugin_with_bridge(plugin_id, &mut bridge)
        .expect("unload static plugin");
    assert_eq!(
        runtime.get_plugin_state(plugin_id),
        Some(PluginState::Unloaded)
    );
    assert_eq!(runtime.registry().contribution_count(), 0);
    assert!(bridge.declared_islands().is_empty());
    assert!(bridge.declared_islands_for_plugin(plugin_key).is_empty());

    // Confirm unknown action and nonexistent subtree errors map cleanly through KernelPluginBridge.
    assert!(
        ironside_plugins::api::PluginHostBridge::describe_action(&bridge, "todo.add").is_some()
    );
    let missing_err = ironside_plugins::api::PluginHostBridge::query_subtree(
        &bridge,
        &SubtreeQuery {
            root_key: Some(SemanticKey::new("todo/missing").unwrap()),
            roles: None,
            offset: 0,
            limit: None,
        },
    )
    .expect_err("missing subtree root returns NotFound");
    assert!(matches!(
        missing_err,
        ironside_plugins::error::HostBridgeError::NotFound(_)
    ));

    // Confirm ActionError stays consistent if kernel denies an unauthorized actor directly.
    let denied = ironside_plugins::api::PluginHostBridge::dispatch_action(
        &mut bridge,
        ironside_core::agent::ActionRequest::new(
            Actor::plugin("org.ironside.untrusted"),
            "todo.add",
            json!({ "title": "blocked" }),
        ),
    )
    .expect_err("untrusted plugin actor denied by kernel");
    assert!(matches!(denied, ActionError::PermissionDenied { .. }));
}
