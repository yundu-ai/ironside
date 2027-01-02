use super::*;
use ironside_core::agent::{ApprovalDecision, ApprovalId, ApprovalStatus};
use ironside_plugins::api::PluginLogLevel;

#[test]
fn wasm_plugin_drives_todo_agent_kernel_end_to_end() {
    let plugin_key = "org.ironside.todo-wasm";
    let mut data = DataBuilder::new(2048);
    let (log_ptr, log_len) = data.push_str("wasm todo plugin initialized");
    let (list_key_ptr, list_key_len) = data.push_str("todo/list");
    let (item1_toggle_ptr, item1_toggle_len) = data.push_str("todo/list/item:1/toggle");
    let (item1_key_ptr, item1_key_len) = data.push_str("todo/list/item:1");
    let (item2_key_ptr, item2_key_len) = data.push_str("todo/list/item:2");
    let (act_add_ptr, act_add_len) = data.push_str("todo.add");
    let (add_params_ptr, add_params_len) = data.push_str(r#"{"title":"WASM 插件创建待办"}"#);
    let (revoked_params_ptr, revoked_params_len) =
        data.push_str(r#"{"title":"内核撤权后尝试添加"}"#);
    let (act_rename_ptr, act_rename_len) = data.push_str("todo.rename");
    let (rename_params_ptr, rename_params_len) =
        data.push_str(r#"{"id":1,"title":"被人类租约拦截"}"#);
    let (act_delete_ptr, act_delete_len) = data.push_str("todo.delete");
    let (delete_params_ptr, delete_params_len) = data.push_str(r#"{"id":2}"#);
    let (ext_point_ptr, ext_point_len) = data.push_str("app.command");
    let (contrib_ptr, contrib_len) = data.push_str(r#"{"cmd":"todo.wasm.sync"}"#);
    let (island_key_ptr, island_key_len) = data.push_str("todo/plugins/wasm-panel");
    let (island_kind_ptr, island_kind_len) = data.push_str("webview");
    let (island_title_ptr, island_title_len) = data.push_str("WASM Todo Panel");

    let (err_summary_ptr, err_summary_len) = data.push_str("unexpected semantic summary");
    let (err_list_ptr, err_list_len) = data.push_str("unexpected todo/list node");
    let (err_item_ptr, err_item_len) = data.push_str("missing todo/list/item:1/toggle");
    let (err_add_ptr, err_add_len) = data.push_str("todo.add failed or wrong revision");
    let (err_lease_ptr, err_lease_len) = data.push_str("todo.rename did not return lease-conflict");
    let (err_approval_ptr, err_approval_len) =
        data.push_str("todo.delete did not return pending-approval id=1");
    let (err_contrib_ptr, err_contrib_len) = data.push_str("register-contribution failed");
    let (err_island_ptr, err_island_len) = data.push_str("declare-island failed");
    let (err_revoked_ptr, err_revoked_len) =
        data.push_str("revoked todo.add did not return permission-denied");

    let data_seg = data.wat_data_segment();
    let wat = format!(
        r#"
(module
  (import "ironside:plugin/semantic-read@0.1.0" "observe-summary"
    (func $observe_summary (param i32)))
  (import "ironside:plugin/semantic-read@0.1.0" "get-node"
    (func $get_node (param i32 i32 i32)))
  (import "ironside:plugin/action-dispatch@0.1.0" "dispatch"
    (func $dispatch (param i32 i32 i32 i32 i32 i32 i32 i32 i64 i32)))
  (import "ironside:plugin/extension-registry@0.1.0" "register-contribution"
    (func $register_contribution (param i32 i32 i32 i32 i32)))
  (import "ironside:plugin/native-island@0.1.0" "declare-island"
    (func $declare_island (param i32 i32 i32 i32 i32 i32 i32 i32 i32)))
  (import "ironside:plugin/diagnostics@0.1.0" "log"
    (func $log (param i32 i32 i32)))
  {COMMON_MEMORY_AND_REALLOC}
  {data_seg}

  ;; Step 1: Read Todo SemanticTree summary (rev=0, total_nodes=17) and sample nodes.
  (func (export "ironside:plugin/lifecycle@0.1.0#on-init")
    (param i32 i32 i32 i32 i32 i32) (result i32)
    (call $log (i32.const 2) (i32.const {log_ptr}) (i32.const {log_len}))
    (call $observe_summary (i32.const 512))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 512)) (i32.const 0))
          (i32.or
            (i64.ne (i64.load (i32.const 520)) (i64.const 0))
            (i32.ne (i32.load (i32.const 528)) (i32.const 17))))
      (then (return (call $err_result (i32.const {err_summary_ptr}) (i32.const {err_summary_len})))))

    (call $get_node (i32.const {list_key_ptr}) (i32.const {list_key_len}) (i32.const 640))
    ;; semantic-node-view @648: child_keys.len sits at 648 + 76 = 724.
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 640)) (i32.const 0))
          (i32.or
            (i32.ne (i32.load8_u (i32.const 644)) (i32.const 1))
            (i32.ne (i32.load (i32.const 724)) (i32.const 2))))
      (then (return (call $err_result (i32.const {err_list_ptr}) (i32.const {err_list_len})))))

    (call $get_node (i32.const {item1_toggle_ptr}) (i32.const {item1_toggle_len}) (i32.const 768))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 768)) (i32.const 0))
          (i32.ne (i32.load8_u (i32.const 772)) (i32.const 1)))
      (then (return (call $err_result (i32.const {err_item_ptr}) (i32.const {err_item_len})))))
    (i32.const 0))

  ;; Steps 2, 3, 4: Dispatch todo.add (applied), todo.rename on leased item (lease-conflict=4),
  ;; todo.delete (pending-approval id=1), plus extension contribution & native island.
  (func (export "ironside:plugin/lifecycle@0.1.0#on-activate") (result i32)
    (call $dispatch
      (i32.const {act_add_ptr}) (i32.const {act_add_len})
      (i32.const 0) (i32.const 0) (i32.const 0)
      (i32.const {add_params_ptr}) (i32.const {add_params_len})
      (i32.const 1) (i64.const 0)
      (i32.const 896))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 896)) (i32.const 0))
          (i32.or
            (i32.ne (i32.load8_u (i32.const 904)) (i32.const 0))
            (i64.ne (i64.load (i32.const 912)) (i64.const 1))))
      (then (return (call $err_result (i32.const {err_add_ptr}) (i32.const {err_add_len})))))

    ;; HostErrorCode::LeaseConflict discriminant = 4
    (call $dispatch
      (i32.const {act_rename_ptr}) (i32.const {act_rename_len})
      (i32.const 1) (i32.const {item1_key_ptr}) (i32.const {item1_key_len})
      (i32.const {rename_params_ptr}) (i32.const {rename_params_len})
      (i32.const 1) (i64.const 1)
      (i32.const 960))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 960)) (i32.const 1))
          (i32.ne (i32.load8_u (i32.const 968)) (i32.const 4)))
      (then (return (call $err_result (i32.const {err_lease_ptr}) (i32.const {err_lease_len})))))

    ;; ActionResult::PendingApproval tag = 1, approval_id @1040 = 1
    (call $dispatch
      (i32.const {act_delete_ptr}) (i32.const {act_delete_len})
      (i32.const 1) (i32.const {item2_key_ptr}) (i32.const {item2_key_len})
      (i32.const {delete_params_ptr}) (i32.const {delete_params_len})
      (i32.const 1) (i64.const 1)
      (i32.const 1024))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 1024)) (i32.const 0))
          (i32.or
            (i32.ne (i32.load8_u (i32.const 1032)) (i32.const 1))
            (i64.ne (i64.load (i32.const 1040)) (i64.const 1))))
      (then (return (call $err_result (i32.const {err_approval_ptr}) (i32.const {err_approval_len})))))

    (call $register_contribution
      (i32.const {ext_point_ptr}) (i32.const {ext_point_len})
      (i32.const {contrib_ptr}) (i32.const {contrib_len})
      (i32.const 1088))
    (if (i32.ne (i32.load8_u (i32.const 1088)) (i32.const 0))
      (then (return (call $err_result (i32.const {err_contrib_ptr}) (i32.const {err_contrib_len})))))

    (call $declare_island
      (i32.const {island_key_ptr}) (i32.const {island_key_len})
      (i32.const {island_kind_ptr}) (i32.const {island_kind_len})
      (i32.const 1) (i32.const {island_title_ptr}) (i32.const {island_title_len})
      (i32.const 1)
      (i32.const 1120))
    (if (i32.ne (i32.load8_u (i32.const 1120)) (i32.const 0))
      (then (return (call $err_result (i32.const {err_island_ptr}) (i32.const {err_island_len})))))
    (i32.const 0))

  ;; Step 5: After AgentKernel::set_policy revokes plugin rights, todo.add must fail with permission-denied (0).
  (func (export "ironside:plugin/lifecycle@0.1.0#on-deactivate") (result i32)
    (call $dispatch
      (i32.const {act_add_ptr}) (i32.const {act_add_len})
      (i32.const 0) (i32.const 0) (i32.const 0)
      (i32.const {revoked_params_ptr}) (i32.const {revoked_params_len})
      (i32.const 0) (i64.const 0)
      (i32.const 1152))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 1152)) (i32.const 1))
          (i32.ne (i32.load8_u (i32.const 1160)) (i32.const 0)))
      (then (return (call $err_result (i32.const {err_revoked_ptr}) (i32.const {err_revoked_len})))))
    (i32.const 0))

  (func (export "ironside:plugin/lifecycle@0.1.0#on-unload"))
)
"#
    );

    let component = compile_component_from_wat(&wat);
    let policy = todo_plugin_policy(plugin_key);

    let mut kernel = AgentKernel::mount_with_config(
        TodoKernelApp::with_sample_items(),
        KernelConfig::default()
            .with_policy(policy.clone())
            .with_human_attached(true),
    )
    .expect("mount TodoKernelApp");

    // Human user holds an active EditLease on item:1 before the plugin activates.
    let leased_key = SemanticKey::new("todo/list/item:1").unwrap();
    kernel
        .acquire_edit_lease(leased_key.clone(), Actor::human("alice"), 100)
        .expect("alice acquires edit lease on item:1");

    let mut runtime = PluginRuntime::with_policy(policy);
    runtime
        .registry_mut()
        .define_extension_point(ExtensionPointDefinition::new(
            ExtensionPointId::new("app.command"),
            "Todo command palette",
        ))
        .expect("define app.command extension point");

    let manifest = wasm_manifest(
        plugin_key,
        vec![
            "semantic.read",
            "extension.register",
            "island.declare",
            "todo.add",
            "todo.rename",
            "todo.delete",
        ],
        vec![],
    );

    let plugin_id = runtime
        .load_wasm_plugin(manifest, &component, SandboxLimits::default())
        .expect("load offline WASM component");

    let mut bridge = KernelPluginBridge::new(&mut kernel);
    runtime
        .init_plugin_with_bridge(plugin_id, &mut bridge)
        .expect("WASM on-init reads Todo SemanticTree summary and nodes");

    let logs = runtime.get_plugin_logs(plugin_id).expect("plugin logs");
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].level, PluginLogLevel::Info);
    assert_eq!(logs[0].message, "wasm todo plugin initialized");

    runtime
        .activate_plugin_with_bridge(plugin_id, &mut bridge)
        .expect("WASM on-activate verifies add, lease-conflict, and pending-approval");
    assert_eq!(
        runtime.get_plugin_state(plugin_id),
        Some(PluginState::Running)
    );

    // Verify Step 2 (todo.add applied) & Step 3 (todo.rename blocked by alice's lease).
    assert_eq!(bridge.kernel().revision(), Revision::new(1));
    assert_eq!(bridge.kernel().app().items().len(), 3);
    assert_eq!(
        bridge.kernel().app().items()[0].title,
        "体验 Ironside Agent Kernel"
    );
    assert_eq!(bridge.kernel().app().items()[2].title, "WASM 插件创建待办");
    assert_eq!(
        runtime.registry().contributions_for_plugin(plugin_id).len(),
        1
    );
    let island_key = SemanticKey::new("todo/plugins/wasm-panel").unwrap();
    assert_eq!(
        bridge
            .declared_island(plugin_key, &island_key)
            .and_then(|d| d.provider_plugin_id.as_deref()),
        Some(plugin_key)
    );

    // Verify Step 4 (part 1): todo.delete is pending human approval.
    let pending = bridge.kernel().pending_approvals();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].id, ApprovalId::new(1));
    assert_eq!(pending[0].request.actor, Actor::plugin(plugin_key));
    assert_eq!(pending[0].request.action, "todo.delete");
    assert!(
        bridge
            .kernel()
            .semantic_tree()
            .get_by_key(&SemanticKey::new("todo/list/item:2").unwrap())
            .is_some()
    );

    // Verify Step 4 (part 2): human approves pending todo.delete in AgentKernel.
    let resolution = bridge
        .kernel_mut()
        .decide_approval(
            ApprovalId::new(1),
            Actor::human("alice"),
            ApprovalDecision::Approve {
                reason: Some("允许插件删除已完成待办".to_string()),
            },
        )
        .expect("human approves pending plugin delete");
    assert_eq!(resolution.approval.status, ApprovalStatus::Approved);
    assert_eq!(
        resolution.outcome.as_ref().map(|o| o.revision),
        Some(Revision::new(2))
    );
    assert_eq!(bridge.kernel().revision(), Revision::new(2));
    assert!(bridge.kernel().pending_approvals().is_empty());
    assert!(
        bridge
            .kernel()
            .semantic_tree()
            .get_by_key(&SemanticKey::new("todo/list/item:2").unwrap())
            .is_none()
    );

    // Verify Step 5: dynamically revoke plugin capabilities in AgentKernel::set_policy.
    bridge
        .kernel_mut()
        .set_policy(CapabilityPolicy::human_and_system_default());
    runtime
        .deactivate_plugin_with_bridge(plugin_id, &mut bridge)
        .expect("WASM on-deactivate observes permission-denied after kernel policy revocation");
    assert_eq!(
        runtime.get_plugin_state(plugin_id),
        Some(PluginState::Deactivated)
    );
    assert_eq!(bridge.kernel().revision(), Revision::new(2));
    assert_eq!(runtime.registry().contribution_count(), 0);
    assert!(bridge.declared_islands().is_empty());

    // Audit the complete Action Log attribution across all 5 events.
    let log = bridge.kernel().action_log().expect("read action log");
    assert_eq!(log.len(), 5);
    for entry in &log {
        assert_eq!(entry.actor, Actor::plugin(plugin_key));
        assert_eq!(entry.actor.kind, ActorKind::Plugin);
    }
    assert_eq!(log[0].action, "todo.add");
    assert!(matches!(log[0].outcome, ActionLogOutcome::Applied { .. }));
    assert_eq!(log[1].action, "todo.rename");
    assert!(matches!(
        &log[1].outcome,
        ActionLogOutcome::Rejected {
            error: ActionError::LeaseConflict { target, held_by, .. }
        } if *target == leased_key && *held_by == Actor::human("alice")
    ));
    assert_eq!(log[2].action, "todo.delete");
    assert!(matches!(
        log[2].outcome,
        ActionLogOutcome::PendingApproval { approval_id } if approval_id == ApprovalId::new(1)
    ));
    assert_eq!(log[3].action, "todo.delete");
    assert!(matches!(
        &log[3].outcome,
        ActionLogOutcome::ApprovalDecided {
            approval_id,
            status: ApprovalStatus::Approved,
            decided_by,
            ..
        } if *approval_id == ApprovalId::new(1) && *decided_by == Actor::human("alice")
    ));
    assert_eq!(log[4].action, "todo.add");
    assert!(matches!(
        log[4].outcome,
        ActionLogOutcome::Rejected {
            error: ActionError::PermissionDenied { .. }
        }
    ));

    runtime
        .unload_plugin_with_bridge(plugin_id, &mut bridge)
        .expect("unload WASM plugin");
    assert_eq!(
        runtime.get_plugin_state(plugin_id),
        Some(PluginState::Unloaded)
    );
}
