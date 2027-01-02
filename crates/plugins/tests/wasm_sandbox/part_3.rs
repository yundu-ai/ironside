use super::*;

#[test]
fn memory_bomb_plugin_is_isolated_by_store_limits() {
    let grow_wat = format!(
        r#"
(module
  {COMMON_MEMORY_AND_REALLOC}
  (func (export "ironside:plugin/lifecycle@0.1.0#on-init")
    (param i32 i32 i32 i32 i32 i32) (result i32)
    (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-activate") (result i32)
    (drop (memory.grow (i32.const 16)))
    (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-deactivate") (result i32)
    (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-unload"))
)
"#
    );
    let grow_component = compile_component_from_wat(&grow_wat);

    let policy =
        CapabilityPolicy::default_deny().with_rule(CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Plugin,
        }));
    let mut runtime = PluginRuntime::with_policy(policy);
    runtime
        .registry_mut()
        .define_extension_point(ExtensionPointDefinition::new(
            ExtensionPointId::new("app.sidebar"),
            "Sidebar",
        ))
        .unwrap();

    let max_bytes = 256 * 1024;
    let limits = SandboxLimits::default().with_max_memory_bytes(max_bytes);
    let manifest = wasm_manifest(
        "org.ironside.mem-bomb",
        vec!["extension.register"],
        vec![Contribution {
            extension_point: "app.sidebar".into(),
            data: json!({ "panel": "bomb" }),
        }],
    );

    let id = runtime
        .load_wasm_plugin(manifest, &grow_component, limits.clone())
        .unwrap();
    runtime.init_plugin(id).unwrap();
    let err = runtime
        .activate_plugin(id)
        .expect_err("memory.grow beyond limit must fail");
    assert_eq!(
        err,
        PluginError::MemoryLimitExceeded {
            plugin_id: "org.ironside.mem-bomb".into(),
            max_bytes,
        }
    );
    assert!(matches!(
        runtime.get_plugin_state(id),
        Some(PluginState::Failed(_))
    ));
    assert_eq!(runtime.registry().contribution_count(), 0);

    let huge_initial_wat = r#"
(module
  (memory (export "memory") 16)
  (func (export "cabi_realloc") (param i32 i32 i32 i32) (result i32) (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-init")
    (param i32 i32 i32 i32 i32 i32) (result i32) (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-activate") (result i32) (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-deactivate") (result i32) (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-unload"))
)
"#;
    let huge_initial_component = compile_component_from_wat(huge_initial_wat);
    let huge_manifest = wasm_manifest("org.ironside.mem-initial", vec![], vec![]);
    let init_err = runtime
        .load_wasm_plugin(huge_manifest, &huge_initial_component, limits)
        .expect_err("oversized initial memory must be rejected on instantiation");
    assert_eq!(
        init_err,
        PluginError::MemoryLimitExceeded {
            plugin_id: "org.ironside.mem-initial".into(),
            max_bytes,
        }
    );
}

#[test]
fn healthy_plugin_continues_working_after_faulty_plugin_traps_and_malformed_manifests_are_rejected()
{
    let mut good_data = DataBuilder::new(2048);
    let (ext_ptr, ext_len) = good_data.push_str("app.sidebar");
    let (good_json_ptr, good_json_len) = good_data.push_str(r#"{"panel":"healthy"}"#);
    let (good_island_ptr, good_island_len) = good_data.push_str("app/public/healthy-island");
    let (kind_ptr, kind_len) = good_data.push_str("panel");
    let (act_ptr, act_len) = good_data.push_str("todo.add");
    let (act_params_ptr, act_params_len) = good_data.push_str(r#"{"from":"healthy"}"#);
    let good_seg = good_data.wat_data_segment();
    let healthy_wat = format!(
        r#"
(module
  (import "ironside:plugin/action-dispatch@0.1.0" "dispatch"
    (func $dispatch (param i32 i32 i32 i32 i32 i32 i32 i32 i64 i32)))
  (import "ironside:plugin/extension-registry@0.1.0" "register-contribution"
    (func $register_contribution (param i32 i32 i32 i32 i32)))
  (import "ironside:plugin/native-island@0.1.0" "declare-island"
    (func $declare_island (param i32 i32 i32 i32 i32 i32 i32 i32 i32)))
  {COMMON_MEMORY_AND_REALLOC}
  {good_seg}
  (func (export "ironside:plugin/lifecycle@0.1.0#on-init")
    (param i32 i32 i32 i32 i32 i32) (result i32) (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-activate") (result i32)
    (call $register_contribution
      (i32.const {ext_ptr}) (i32.const {ext_len})
      (i32.const {good_json_ptr}) (i32.const {good_json_len})
      (i32.const 512))
    (call $declare_island
      (i32.const {good_island_ptr}) (i32.const {good_island_len})
      (i32.const {kind_ptr}) (i32.const {kind_len})
      (i32.const 0) (i32.const 0) (i32.const 0)
      (i32.const 1)
      (i32.const 576))
    (call $dispatch
      (i32.const {act_ptr}) (i32.const {act_len})
      (i32.const 0) (i32.const 0) (i32.const 0)
      (i32.const {act_params_ptr}) (i32.const {act_params_len})
      (i32.const 0) (i64.const 0)
      (i32.const 640))
    (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-deactivate") (result i32)
    (call $dispatch
      (i32.const {act_ptr}) (i32.const {act_len})
      (i32.const 0) (i32.const 0) (i32.const 0)
      (i32.const {act_params_ptr}) (i32.const {act_params_len})
      (i32.const 0) (i64.const 0)
      (i32.const 704))
    (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-unload"))
)
"#
    );

    let mut bad_data = DataBuilder::new(2048);
    let (b_ext_ptr, b_ext_len) = bad_data.push_str("app.sidebar");
    let (b_json_ptr, b_json_len) = bad_data.push_str(r#"{"panel":"faulty"}"#);
    let (b_island_ptr, b_island_len) = bad_data.push_str("app/public/faulty-island");
    let (b_kind_ptr, b_kind_len) = bad_data.push_str("panel");
    let bad_seg = bad_data.wat_data_segment();
    let faulty_wat = format!(
        r#"
(module
  (import "ironside:plugin/extension-registry@0.1.0" "register-contribution"
    (func $register_contribution (param i32 i32 i32 i32 i32)))
  (import "ironside:plugin/native-island@0.1.0" "declare-island"
    (func $declare_island (param i32 i32 i32 i32 i32 i32 i32 i32 i32)))
  {COMMON_MEMORY_AND_REALLOC}
  {bad_seg}
  (func (export "ironside:plugin/lifecycle@0.1.0#on-init")
    (param i32 i32 i32 i32 i32 i32) (result i32) (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-activate") (result i32)
    (call $register_contribution
      (i32.const {b_ext_ptr}) (i32.const {b_ext_len})
      (i32.const {b_json_ptr}) (i32.const {b_json_len})
      (i32.const 512))
    (call $declare_island
      (i32.const {b_island_ptr}) (i32.const {b_island_len})
      (i32.const {b_kind_ptr}) (i32.const {b_kind_len})
      (i32.const 0) (i32.const 0) (i32.const 0)
      (i32.const 1)
      (i32.const 576))
    unreachable)
  (func (export "ironside:plugin/lifecycle@0.1.0#on-deactivate") (result i32) (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-unload"))
)
"#
    );

    let healthy_component = compile_component_from_wat(&healthy_wat);
    let faulty_component = compile_component_from_wat(&faulty_wat);

    let policy =
        CapabilityPolicy::default_deny().with_rule(CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Plugin,
        }));
    let mut runtime = PluginRuntime::with_policy(policy);
    runtime
        .registry_mut()
        .define_extension_point(ExtensionPointDefinition::new(
            ExtensionPointId::new("app.sidebar"),
            "Sidebar",
        ))
        .unwrap();

    let mut bridge = demo_host_bridge();

    let id_a = runtime
        .load_wasm_plugin(
            wasm_manifest(
                "org.ironside.healthy",
                vec!["extension.register", "island.declare", "todo.add"],
                vec![],
            ),
            &healthy_component,
            SandboxLimits::default(),
        )
        .unwrap();
    runtime.init_plugin_with_bridge(id_a, &mut bridge).unwrap();
    runtime
        .activate_plugin_with_bridge(id_a, &mut bridge)
        .unwrap();

    let id_b = runtime
        .load_wasm_plugin(
            wasm_manifest(
                "org.ironside.faulty",
                vec!["extension.register", "island.declare"],
                vec![],
            ),
            &faulty_component,
            SandboxLimits::default(),
        )
        .unwrap();
    runtime.init_plugin_with_bridge(id_b, &mut bridge).unwrap();
    let trap_err = runtime
        .activate_plugin_with_bridge(id_b, &mut bridge)
        .expect_err("faulty plugin trap must be caught and isolated");
    assert!(matches!(
        trap_err,
        PluginError::SandboxTrap { ref plugin_id, .. } if plugin_id == "org.ironside.faulty"
    ));

    assert!(matches!(
        runtime.get_plugin_state(id_b),
        Some(PluginState::Failed(_))
    ));
    assert_eq!(runtime.registry().contributions_for_plugin(id_b).len(), 0);
    assert!(
        !bridge
            .declared_islands()
            .contains_key(&SemanticKey::new("app/public/faulty-island").unwrap())
    );

    assert_eq!(runtime.get_plugin_state(id_a), Some(PluginState::Running));
    assert_eq!(runtime.registry().contributions_for_plugin(id_a).len(), 1);
    assert!(
        bridge
            .declared_islands()
            .contains_key(&SemanticKey::new("app/public/healthy-island").unwrap())
    );
    assert_eq!(bridge.dispatched_requests().len(), 1);

    runtime
        .deactivate_plugin_with_bridge(id_a, &mut bridge)
        .expect("healthy plugin continues operating normally after sibling trap");
    assert_eq!(bridge.dispatched_requests().len(), 2);
    runtime
        .activate_plugin_with_bridge(id_a, &mut bridge)
        .expect("healthy plugin can reactivate cleanly");
    assert_eq!(bridge.dispatched_requests().len(), 3);

    let mut bad_semver = wasm_manifest("org.ironside.bad-semver", vec![], vec![]);
    bad_semver.plugin.version = "01.2.3".into();
    assert!(matches!(
        runtime.load_wasm_plugin(bad_semver, b"invalid-wasm-bytes", SandboxLimits::default()),
        Err(PluginError::Manifest(
            ManifestValidationError::InvalidVersion { .. }
        ))
    ));

    let mut bad_spdx = wasm_manifest("org.ironside.bad-spdx", vec![], vec![]);
    bad_spdx.plugin.license = "NOT-AN-SPDX-ID-999".into();
    assert!(matches!(
        runtime.load_wasm_plugin(bad_spdx, b"invalid-wasm-bytes", SandboxLimits::default()),
        Err(PluginError::Manifest(
            ManifestValidationError::InvalidLicense { .. }
        ))
    ));

    let mut bad_api = wasm_manifest("org.ironside.bad-api", vec![], vec![]);
    bad_api.plugin.api = "^9.0".into();
    assert!(matches!(
        runtime.load_wasm_plugin(bad_api, b"invalid-wasm-bytes", SandboxLimits::default()),
        Err(PluginError::Manifest(
            ManifestValidationError::IncompatibleApiVersion { .. }
        ))
    ));

    let mut wrong_runtime = wasm_manifest("org.ironside.wrong-rt", vec![], vec![]);
    wrong_runtime.plugin.runtime = RuntimeType::Static;
    assert!(matches!(
        runtime.load_wasm_plugin(
            wrong_runtime,
            b"invalid-wasm-bytes",
            SandboxLimits::default()
        ),
        Err(PluginError::RuntimeMismatch { .. })
    ));

    let mut strict_rt = PluginRuntime::new();
    assert!(matches!(
        strict_rt.load_wasm_plugin(
            wasm_manifest("org.ironside.denied", vec!["todo.add"], vec![]),
            b"invalid-wasm-bytes",
            SandboxLimits::default(),
        ),
        Err(PluginError::CapabilityDenied { .. })
    ));
}
