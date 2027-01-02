use super::*;

#[test]
fn unauthorized_calls_payload_limits_and_dynamic_revocation_are_blocked_without_crashing() {
    let mut data = DataBuilder::new(2048);
    let (secret_key_ptr, secret_key_len) = data.push_str("app/secret/token");
    let (public_key_ptr, public_key_len) = data.push_str("app/public/item-1");
    let (wipe_action_ptr, wipe_action_len) = data.push_str("admin.wipe");
    let (add_action_ptr, add_action_len) = data.push_str("todo.add");
    let (small_json_ptr, small_json_len) = data.push_str(r#"{"ok":true}"#);
    let oversized_json = format!(r#"{{"blob":"{}"}}"#, "x".repeat(96));
    let (big_json_ptr, big_json_len) = data.push_str(&oversized_json);
    let (admin_point_ptr, admin_point_len) = data.push_str("app.admin");
    let (sidebar_point_ptr, sidebar_point_len) = data.push_str("app.sidebar");
    let (island_key_ptr, island_key_len) = data.push_str("app/public/denied-island");
    let (island_kind_ptr, island_kind_len) = data.push_str("native");
    let (err_secret_ptr, err_secret_len) = data.push_str("secret read was not permission-denied");
    let (err_wipe_ptr, err_wipe_len) = data.push_str("admin.wipe was not permission-denied");
    let (err_point_ptr, err_point_len) = data.push_str("app.admin was not permission-denied");
    let (err_island_ptr, err_island_len) =
        data.push_str("declare-island was not permission-denied");
    let (err_big_act_ptr, err_big_act_len) =
        data.push_str("oversized action was not payload-too-large");
    let (err_big_ext_ptr, err_big_ext_len) =
        data.push_str("oversized contrib was not payload-too-large");
    let (err_lease_ptr, err_lease_len) = data.push_str("leased target was not lease-conflict");
    let (err_revoked_ptr, err_revoked_len) =
        data.push_str("revoked read was not permission-denied");

    let data_seg = data.wat_data_segment();
    let wat = format!(
        r#"
(module
  (import "ironside:plugin/semantic-read@0.1.0" "get-node"
    (func $get_node (param i32 i32 i32)))
  (import "ironside:plugin/action-dispatch@0.1.0" "dispatch"
    (func $dispatch (param i32 i32 i32 i32 i32 i32 i32 i32 i64 i32)))
  (import "ironside:plugin/extension-registry@0.1.0" "register-contribution"
    (func $register_contribution (param i32 i32 i32 i32 i32)))
  (import "ironside:plugin/native-island@0.1.0" "declare-island"
    (func $declare_island (param i32 i32 i32 i32 i32 i32 i32 i32 i32)))
  {COMMON_MEMORY_AND_REALLOC}
  {data_seg}

  ;; WIT host-error-code discriminants: permission-denied = 0, lease-conflict = 4, payload-too-large = 5
  (func (export "ironside:plugin/lifecycle@0.1.0#on-init")
    (param i32 i32 i32 i32 i32 i32) (result i32)
    (i32.const 0))

  (func (export "ironside:plugin/lifecycle@0.1.0#on-activate") (result i32)
    (call $get_node (i32.const {secret_key_ptr}) (i32.const {secret_key_len}) (i32.const 512))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 512)) (i32.const 1))
          (i32.ne (i32.load8_u (i32.const 516)) (i32.const 0)))
      (then (return (call $err_result (i32.const {err_secret_ptr}) (i32.const {err_secret_len})))))

    (call $dispatch
      (i32.const {wipe_action_ptr}) (i32.const {wipe_action_len})
      (i32.const 0) (i32.const 0) (i32.const 0)
      (i32.const {small_json_ptr}) (i32.const {small_json_len})
      (i32.const 0) (i64.const 0)
      (i32.const 576))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 576)) (i32.const 1))
          (i32.ne (i32.load8_u (i32.const 584)) (i32.const 0)))
      (then (return (call $err_result (i32.const {err_wipe_ptr}) (i32.const {err_wipe_len})))))

    (call $register_contribution
      (i32.const {admin_point_ptr}) (i32.const {admin_point_len})
      (i32.const {small_json_ptr}) (i32.const {small_json_len})
      (i32.const 640))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 640)) (i32.const 1))
          (i32.ne (i32.load8_u (i32.const 644)) (i32.const 0)))
      (then (return (call $err_result (i32.const {err_point_ptr}) (i32.const {err_point_len})))))

    (call $declare_island
      (i32.const {island_key_ptr}) (i32.const {island_key_len})
      (i32.const {island_kind_ptr}) (i32.const {island_kind_len})
      (i32.const 0) (i32.const 0) (i32.const 0)
      (i32.const 1)
      (i32.const 704))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 704)) (i32.const 1))
          (i32.ne (i32.load8_u (i32.const 708)) (i32.const 0)))
      (then (return (call $err_result (i32.const {err_island_ptr}) (i32.const {err_island_len})))))

    (call $dispatch
      (i32.const {add_action_ptr}) (i32.const {add_action_len})
      (i32.const 0) (i32.const 0) (i32.const 0)
      (i32.const {big_json_ptr}) (i32.const {big_json_len})
      (i32.const 0) (i64.const 0)
      (i32.const 768))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 768)) (i32.const 1))
          (i32.ne (i32.load8_u (i32.const 776)) (i32.const 5)))
      (then (return (call $err_result (i32.const {err_big_act_ptr}) (i32.const {err_big_act_len})))))

    (call $register_contribution
      (i32.const {sidebar_point_ptr}) (i32.const {sidebar_point_len})
      (i32.const {big_json_ptr}) (i32.const {big_json_len})
      (i32.const 832))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 832)) (i32.const 1))
          (i32.ne (i32.load8_u (i32.const 836)) (i32.const 5)))
      (then (return (call $err_result (i32.const {err_big_ext_ptr}) (i32.const {err_big_ext_len})))))

    (call $dispatch
      (i32.const {add_action_ptr}) (i32.const {add_action_len})
      (i32.const 1) (i32.const {public_key_ptr}) (i32.const {public_key_len})
      (i32.const {small_json_ptr}) (i32.const {small_json_len})
      (i32.const 0) (i64.const 0)
      (i32.const 896))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 896)) (i32.const 1))
          (i32.ne (i32.load8_u (i32.const 904)) (i32.const 4)))
      (then (return (call $err_result (i32.const {err_lease_ptr}) (i32.const {err_lease_len})))))

    (i32.const 0))

  (func (export "ironside:plugin/lifecycle@0.1.0#on-deactivate") (result i32)
    (call $get_node (i32.const {public_key_ptr}) (i32.const {public_key_len}) (i32.const 960))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 960)) (i32.const 1))
          (i32.ne (i32.load8_u (i32.const 964)) (i32.const 0)))
      (then (return (call $err_result (i32.const {err_revoked_ptr}) (i32.const {err_revoked_len})))))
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
                id: "org.ironside.probe".into(),
            })
            .with_action_pattern("semantic.read")
            .with_target_prefix(SemanticKey::new("app/public").unwrap()),
        )
        .with_rule(
            CapabilityRule::allow(ActorSelector::Exact {
                kind: ActorKind::Plugin,
                id: "org.ironside.probe".into(),
            })
            .with_action_pattern("todo.add"),
        )
        .with_rule(
            CapabilityRule::allow(ActorSelector::Exact {
                kind: ActorKind::Plugin,
                id: "org.ironside.probe".into(),
            })
            .with_action_pattern("extension.register.app.sidebar"),
        );

    let mut runtime = PluginRuntime::with_policy(policy);
    runtime
        .registry_mut()
        .define_extension_point(ExtensionPointDefinition::new(
            ExtensionPointId::new("app.sidebar"),
            "Sidebar",
        ))
        .unwrap();
    runtime
        .registry_mut()
        .define_extension_point(ExtensionPointDefinition::new(
            ExtensionPointId::new("app.admin"),
            "Admin only",
        ))
        .unwrap();

    let manifest = wasm_manifest(
        "org.ironside.probe",
        vec![
            "semantic.read",
            "todo.add",
            "extension.register.app.sidebar",
        ],
        vec![],
    );
    let limits = SandboxLimits::default().with_max_host_payload_bytes(64);
    let mut bridge = demo_host_bridge();
    bridge.set_lease(
        SemanticKey::new("app/public/item-1").unwrap(),
        Actor::human("alice"),
    );

    let id = runtime
        .load_wasm_plugin(manifest, &component, limits)
        .expect("probe plugin loads");
    runtime.init_plugin_with_bridge(id, &mut bridge).unwrap();
    runtime
        .activate_plugin_with_bridge(id, &mut bridge)
        .expect("all unauthorized/oversized calls return structured errors without crashing");

    assert_eq!(runtime.get_plugin_state(id), Some(PluginState::Running));
    assert!(bridge.dispatched_requests().is_empty());
    assert_eq!(runtime.registry().contribution_count(), 0);
    assert!(bridge.declared_islands().is_empty());

    runtime.set_policy(CapabilityPolicy::default_deny());
    runtime
        .deactivate_plugin_with_bridge(id, &mut bridge)
        .expect("revoked capability is immediately denied during on-deactivate");
    assert_eq!(runtime.get_plugin_state(id), Some(PluginState::Deactivated));
}

#[test]
fn infinite_loop_plugin_is_isolated_by_fuel_metering() {
    let component = infinite_loop_component();
    let policy =
        CapabilityPolicy::default_deny().with_rule(CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Plugin,
        }));
    let mut runtime = PluginRuntime::with_policy(policy);
    runtime
        .registry_mut()
        .define_extension_point(ExtensionPointDefinition::new(
            ExtensionPointId::new("app.command"),
            "Commands",
        ))
        .unwrap();

    let manifest = wasm_manifest(
        "org.ironside.spin-fuel",
        vec!["extension.register"],
        vec![Contribution {
            extension_point: "app.command".into(),
            data: json!({ "cmd": "spin" }),
        }],
    );
    let limits = SandboxLimits::default()
        .with_max_fuel_per_call(25_000)
        .with_epoch_deadline_ticks(None);

    let id = runtime
        .load_wasm_plugin(manifest, &component, limits)
        .unwrap();
    runtime.init_plugin(id).unwrap();

    let err = runtime
        .activate_plugin(id)
        .expect_err("infinite loop must exhaust fuel");
    assert_eq!(
        err,
        PluginError::FuelExhausted {
            plugin_id: "org.ironside.spin-fuel".into(),
            limit: 25_000,
        }
    );
    assert!(matches!(
        runtime.get_plugin_state(id),
        Some(PluginState::Failed(_))
    ));
    assert_eq!(runtime.registry().contribution_count(), 0);
}

#[test]
fn infinite_loop_plugin_is_isolated_by_epoch_timeout_interruption() {
    let component = infinite_loop_component();
    let policy =
        CapabilityPolicy::default_deny().with_rule(CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Plugin,
        }));
    let mut runtime = PluginRuntime::with_policy(policy);
    runtime
        .registry_mut()
        .define_extension_point(ExtensionPointDefinition::new(
            ExtensionPointId::new("app.command"),
            "Commands",
        ))
        .unwrap();

    let manifest = wasm_manifest(
        "org.ironside.spin-epoch",
        vec!["extension.register"],
        vec![Contribution {
            extension_point: "app.command".into(),
            data: json!({ "cmd": "spin-epoch" }),
        }],
    );
    let limits = SandboxLimits::default()
        .with_max_fuel_per_call(u64::MAX / 4)
        .with_epoch_deadline_ticks(Some(2));

    let id = runtime
        .load_wasm_plugin(manifest, &component, limits)
        .unwrap();
    runtime.init_plugin(id).unwrap();

    let ticker = runtime.wasm_epoch_ticker();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = Arc::clone(&stop);
    let watchdog = thread::spawn(move || {
        while !stop_flag.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(5));
            ticker.increment();
        }
    });

    let err = runtime
        .activate_plugin(id)
        .expect_err("infinite loop must be interrupted by epoch deadline");
    stop.store(true, Ordering::Relaxed);
    watchdog.join().expect("watchdog thread exits cleanly");

    assert_eq!(
        err,
        PluginError::ExecutionTimeout {
            plugin_id: "org.ironside.spin-epoch".into(),
        }
    );
    assert!(matches!(
        runtime.get_plugin_state(id),
        Some(PluginState::Failed(_))
    ));
    assert_eq!(runtime.registry().contribution_count(), 0);
}
