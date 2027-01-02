use super::*;

#[test]
fn valid_wasm_plugin_full_lifecycle_host_calls_and_auto_reclamation() {
    let mut data = DataBuilder::new(2048);
    let (log_init_ptr, log_init_len) = data.push_str("wasm plugin initialized");
    let (node_key_ptr, node_key_len) = data.push_str("app/public");
    let (role_list_item_ptr, role_list_item_len) = data.push_str("list_item");
    let (action_add_ptr, action_add_len) = data.push_str("todo.add");
    let (action_params_ptr, action_params_len) = data.push_str(r#"{"title":"from wasm"}"#);
    let (action_del_ptr, action_del_len) = data.push_str("todo.delete");
    let (action_del_params_ptr, action_del_params_len) = data.push_str(r#"{"id":"1"}"#);
    let (ext_point_ptr, ext_point_len) = data.push_str("app.command");
    let (contrib_json_ptr, contrib_json_len) = data.push_str(r#"{"cmd":"wasm.run"}"#);
    let (island_key_ptr, island_key_len) = data.push_str("app/public/wasm-island");
    let (island_kind_ptr, island_kind_len) = data.push_str("webview");
    let (island_title_ptr, island_title_len) = data.push_str("WASM Panel");
    let (err_summary_ptr, err_summary_len) = data.push_str("observe-summary failed");
    let (err_node_ptr, err_node_len) = data.push_str("get-node failed or missing child-keys");
    let (err_subtree_ptr, err_subtree_len) = data.push_str("query-subtree failed");
    let (err_dispatch_ptr, err_dispatch_len) = data.push_str("todo.add dispatch failed");
    let (err_approval_ptr, err_approval_len) = data.push_str("expected pending-approval outcome");
    let (err_points_ptr, err_points_len) = data.push_str("list-extension-points failed");
    let (err_contrib_ptr, err_contrib_len) = data.push_str("register-contribution failed");
    let (err_island_ptr, err_island_len) = data.push_str("declare-island failed");
    let (err_ctx_ptr, err_ctx_len) = data.push_str("empty plugin-context");

    let data_seg = data.wat_data_segment();
    let wat = format!(
        r#"
(module
  (import "ironside:plugin/semantic-read@0.1.0" "observe-summary"
    (func $observe_summary (param i32)))
  (import "ironside:plugin/semantic-read@0.1.0" "get-node"
    (func $get_node (param i32 i32 i32)))
  (import "ironside:plugin/semantic-read@0.1.0" "query-subtree"
    (func $query_subtree (param i32 i32 i32 i32 i32 i32 i32 i32 i32 i32)))
  (import "ironside:plugin/action-dispatch@0.1.0" "dispatch"
    (func $dispatch (param i32 i32 i32 i32 i32 i32 i32 i32 i64 i32)))
  (import "ironside:plugin/extension-registry@0.1.0" "register-contribution"
    (func $register_contribution (param i32 i32 i32 i32 i32)))
  (import "ironside:plugin/extension-registry@0.1.0" "list-extension-points"
    (func $list_extension_points (param i32)))
  (import "ironside:plugin/native-island@0.1.0" "declare-island"
    (func $declare_island (param i32 i32 i32 i32 i32 i32 i32 i32 i32)))
  (import "ironside:plugin/diagnostics@0.1.0" "log"
    (func $log (param i32 i32 i32)))
  {COMMON_MEMORY_AND_REALLOC}
  {data_seg}

  (func (export "ironside:plugin/lifecycle@0.1.0#on-init")
    (param $id_ptr i32) (param $id_len i32)
    (param $api_ptr i32) (param $api_len i32)
    (param $caps_ptr i32) (param $caps_len i32)
    (result i32)
    (if (i32.or (i32.eqz (local.get $id_len)) (i32.eqz (local.get $caps_len)))
      (then (return (call $err_result (i32.const {err_ctx_ptr}) (i32.const {err_ctx_len})))))
    (call $log (i32.const 2) (i32.const {log_init_ptr}) (i32.const {log_init_len}))
    (call $observe_summary (i32.const 512))
    (if (i32.ne (i32.load8_u (i32.const 512)) (i32.const 0))
      (then (return (call $err_result (i32.const {err_summary_ptr}) (i32.const {err_summary_len})))))
    (if (i32.ne (i32.load (i32.const 528)) (i32.const 4))
      (then (return (call $err_result (i32.const {err_summary_ptr}) (i32.const {err_summary_len})))))
    (i32.const 0))

  (func (export "ironside:plugin/lifecycle@0.1.0#on-activate") (result i32)
    (call $get_node (i32.const {node_key_ptr}) (i32.const {node_key_len}) (i32.const 640))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 640)) (i32.const 0))
          (i32.ne (i32.load8_u (i32.const 644)) (i32.const 1)))
      (then (return (call $err_result (i32.const {err_node_ptr}) (i32.const {err_node_len})))))
    ;; Canonical ABI semantic-node-view @648: child_keys.len sits at 648 + 76 = 724.
    (if (i32.ne (i32.load (i32.const 724)) (i32.const 1))
      (then (return (call $err_result (i32.const {err_node_ptr}) (i32.const {err_node_len})))))

    (i32.store (i32.const 400) (i32.const {role_list_item_ptr}))
    (i32.store (i32.const 404) (i32.const {role_list_item_len}))
    (call $query_subtree
      (i32.const 1) (i32.const {node_key_ptr}) (i32.const {node_key_len})
      (i32.const 1) (i32.const 400) (i32.const 1)
      (i32.const 0)
      (i32.const 1) (i32.const 10)
      (i32.const 800))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 800)) (i32.const 0))
          (i32.eqz (i32.load (i32.const 808))))
      (then (return (call $err_result (i32.const {err_subtree_ptr}) (i32.const {err_subtree_len})))))

    (call $dispatch
      (i32.const {action_add_ptr}) (i32.const {action_add_len})
      (i32.const 0) (i32.const 0) (i32.const 0)
      (i32.const {action_params_ptr}) (i32.const {action_params_len})
      (i32.const 1) (i64.const 0)
      (i32.const 896))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 896)) (i32.const 0))
          (i32.or
            (i32.ne (i32.load8_u (i32.const 904)) (i32.const 0))
            (i64.ne (i64.load (i32.const 912)) (i64.const 1))))
      (then (return (call $err_result (i32.const {err_dispatch_ptr}) (i32.const {err_dispatch_len})))))

    (call $dispatch
      (i32.const {action_del_ptr}) (i32.const {action_del_len})
      (i32.const 0) (i32.const 0) (i32.const 0)
      (i32.const {action_del_params_ptr}) (i32.const {action_del_params_len})
      (i32.const 0) (i64.const 0)
      (i32.const 960))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 960)) (i32.const 0))
          (i32.ne (i32.load8_u (i32.const 968)) (i32.const 1)))
      (then (return (call $err_result (i32.const {err_approval_ptr}) (i32.const {err_approval_len})))))

    (call $list_extension_points (i32.const 1024))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 1024)) (i32.const 0))
          (i32.eqz (i32.load (i32.const 1032))))
      (then (return (call $err_result (i32.const {err_points_ptr}) (i32.const {err_points_len})))))

    (call $register_contribution
      (i32.const {ext_point_ptr}) (i32.const {ext_point_len})
      (i32.const {contrib_json_ptr}) (i32.const {contrib_json_len})
      (i32.const 1056))
    (if (i32.ne (i32.load8_u (i32.const 1056)) (i32.const 0))
      (then (return (call $err_result (i32.const {err_contrib_ptr}) (i32.const {err_contrib_len})))))

    (call $declare_island
      (i32.const {island_key_ptr}) (i32.const {island_key_len})
      (i32.const {island_kind_ptr}) (i32.const {island_kind_len})
      (i32.const 1) (i32.const {island_title_ptr}) (i32.const {island_title_len})
      (i32.const 1)
      (i32.const 1088))
    (if (i32.ne (i32.load8_u (i32.const 1088)) (i32.const 0))
      (then (return (call $err_result (i32.const {err_island_ptr}) (i32.const {err_island_len})))))

    (i32.const 0))

  (func (export "ironside:plugin/lifecycle@0.1.0#on-deactivate") (result i32)
    (i32.const 0))

  (func (export "ironside:plugin/lifecycle@0.1.0#on-unload"))
)
"#
    );

    let component = compile_component_from_wat(&wat);
    let policy = CapabilityPolicy::default_deny()
        .with_rule(
            CapabilityRule::allow(ActorSelector::Exact {
                kind: ActorKind::Plugin,
                id: "org.ironside.good".into(),
            })
            .with_action_pattern("semantic.read"),
        )
        .with_rule(
            CapabilityRule::allow(ActorSelector::Exact {
                kind: ActorKind::Plugin,
                id: "org.ironside.good".into(),
            })
            .with_action_pattern("extension.register"),
        )
        .with_rule(
            CapabilityRule::allow(ActorSelector::Exact {
                kind: ActorKind::Plugin,
                id: "org.ironside.good".into(),
            })
            .with_action_pattern("island.declare"),
        )
        .with_rule(
            CapabilityRule::allow(ActorSelector::Exact {
                kind: ActorKind::Plugin,
                id: "org.ironside.good".into(),
            })
            .with_action_pattern("todo.add"),
        )
        .with_rule(
            CapabilityRule::require_approval(ActorSelector::Exact {
                kind: ActorKind::Plugin,
                id: "org.ironside.good".into(),
            })
            .with_action_pattern("todo.delete")
            .with_min_risk(ActionRisk::Destructive),
        );

    let mut runtime = PluginRuntime::with_policy(policy);
    runtime
        .registry_mut()
        .define_extension_point(ExtensionPointDefinition::new(
            ExtensionPointId::new("app.command"),
            "Command palette",
        ))
        .unwrap();

    let manifest = wasm_manifest(
        "org.ironside.good",
        vec![
            "semantic.read",
            "extension.register",
            "island.declare",
            "todo.add",
            "todo.delete",
        ],
        vec![Contribution {
            extension_point: "app.command".into(),
            data: json!({ "cmd": "wasm.manifest" }),
        }],
    );

    let mut bridge = demo_host_bridge();
    bridge.mark_action_requires_approval("todo.delete");

    let plugin_id = runtime
        .load_wasm_plugin(manifest, &component, SandboxLimits::default())
        .expect("load valid wasm plugin");
    assert_eq!(
        runtime.get_plugin_state(plugin_id),
        Some(PluginState::Loaded)
    );

    runtime
        .init_plugin_with_bridge(plugin_id, &mut bridge)
        .expect("on-init succeeds");
    assert_eq!(
        runtime.get_plugin_state(plugin_id),
        Some(PluginState::Initialized)
    );
    let logs = runtime.get_plugin_logs(plugin_id).unwrap();
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].level, PluginLogLevel::Info);
    assert_eq!(logs[0].message, "wasm plugin initialized");

    runtime
        .activate_plugin_with_bridge(plugin_id, &mut bridge)
        .expect("on-activate succeeds");
    assert_eq!(
        runtime.get_plugin_state(plugin_id),
        Some(PluginState::Running)
    );
    assert_eq!(bridge.dispatched_requests().len(), 1);
    assert_eq!(
        bridge.dispatched_requests()[0].actor,
        Actor::plugin("org.ironside.good")
    );
    assert_eq!(bridge.dispatched_requests()[0].action, "todo.add");
    assert_eq!(
        runtime.registry().contributions_for_plugin(plugin_id).len(),
        2
    );
    let island_key = SemanticKey::new("app/public/wasm-island").unwrap();
    let island = &bridge.declared_islands()[&island_key];
    assert_eq!(
        island.provider_plugin_id.as_deref(),
        Some("org.ironside.good")
    );
    assert_eq!(island.host_kind, "webview");
    assert_eq!(island.title.as_deref(), Some("WASM Panel"));

    runtime
        .deactivate_plugin_with_bridge(plugin_id, &mut bridge)
        .expect("on-deactivate succeeds");
    assert_eq!(
        runtime.get_plugin_state(plugin_id),
        Some(PluginState::Deactivated)
    );
    assert_eq!(runtime.registry().contribution_count(), 0);
    assert!(bridge.declared_islands().is_empty());

    runtime
        .unload_plugin_with_bridge(plugin_id, &mut bridge)
        .expect("on-unload succeeds");
    assert_eq!(
        runtime.get_plugin_state(plugin_id),
        Some(PluginState::Unloaded)
    );
    assert_eq!(runtime.registry().contribution_count(), 0);
    assert!(bridge.declared_islands().is_empty());
}
