use super::*;

#[test]
fn guest_unregister_revoke_revision_conflict_and_bounded_on_unload() {
    let mut data = DataBuilder::new(2048);
    let (ext_ptr, ext_len) = data.push_str("app.command");
    let (missing_ext_ptr, missing_ext_len) = data.push_str("app.nonexistent");
    let (contrib_ptr, contrib_len) = data.push_str(r#"{"temp":true}"#);
    let (island_ptr, island_len) = data.push_str("app/public/temp-island");
    let (kind_ptr, kind_len) = data.push_str("panel");
    let (act_ptr, act_len) = data.push_str("todo.add");
    let (params_ptr, params_len) = data.push_str(r#"{}"#);
    let (err_unreg_ptr, err_unreg_len) = data.push_str("unregister-contribution failed");
    let (err_revoke_ptr, err_revoke_len) = data.push_str("revoke-island failed");
    let (err_rev_ptr, err_rev_len) = data.push_str("expected revision-conflict");
    let (err_missing_ptr, err_missing_len) = data.push_str("expected extension-point-not-found");
    let data_seg = data.wat_data_segment();

    let wat = format!(
        r#"
(module
  (import "ironside:plugin/action-dispatch@0.1.0" "dispatch"
    (func $dispatch (param i32 i32 i32 i32 i32 i32 i32 i32 i64 i32)))
  (import "ironside:plugin/extension-registry@0.1.0" "register-contribution"
    (func $register_contribution (param i32 i32 i32 i32 i32)))
  (import "ironside:plugin/extension-registry@0.1.0" "unregister-contribution"
    (func $unregister_contribution (param i32 i32 i32)))
  (import "ironside:plugin/native-island@0.1.0" "declare-island"
    (func $declare_island (param i32 i32 i32 i32 i32 i32 i32 i32 i32)))
  (import "ironside:plugin/native-island@0.1.0" "revoke-island"
    (func $revoke_island (param i32 i32 i32)))
  {COMMON_MEMORY_AND_REALLOC}
  {data_seg}
  (func (export "ironside:plugin/lifecycle@0.1.0#on-init")
    (param i32 i32 i32 i32 i32 i32) (result i32) (i32.const 0))

  (func (export "ironside:plugin/lifecycle@0.1.0#on-activate") (result i32)
    (call $register_contribution
      (i32.const {ext_ptr}) (i32.const {ext_len})
      (i32.const {contrib_ptr}) (i32.const {contrib_len})
      (i32.const 512))
    (if (i32.ne (i32.load8_u (i32.const 512)) (i32.const 0))
      (then (return (call $err_result (i32.const {err_unreg_ptr}) (i32.const {err_unreg_len})))))
    (call $unregister_contribution
      (i32.load (i32.const 516)) (i32.load (i32.const 520)) (i32.const 544))
    (if (i32.ne (i32.load8_u (i32.const 544)) (i32.const 0))
      (then (return (call $err_result (i32.const {err_unreg_ptr}) (i32.const {err_unreg_len})))))

    (call $register_contribution
      (i32.const {missing_ext_ptr}) (i32.const {missing_ext_len})
      (i32.const {contrib_ptr}) (i32.const {contrib_len})
      (i32.const 576))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 576)) (i32.const 1))
          (i32.ne (i32.load8_u (i32.const 580)) (i32.const 6)))
      (then (return (call $err_result (i32.const {err_missing_ptr}) (i32.const {err_missing_len})))))

    (call $declare_island
      (i32.const {island_ptr}) (i32.const {island_len})
      (i32.const {kind_ptr}) (i32.const {kind_len})
      (i32.const 0) (i32.const 0) (i32.const 0)
      (i32.const 1)
      (i32.const 608))
    (call $revoke_island (i32.const {island_ptr}) (i32.const {island_len}) (i32.const 640))
    (if (i32.ne (i32.load8_u (i32.const 640)) (i32.const 0))
      (then (return (call $err_result (i32.const {err_revoke_ptr}) (i32.const {err_revoke_len})))))

    (call $dispatch
      (i32.const {act_ptr}) (i32.const {act_len})
      (i32.const 0) (i32.const 0) (i32.const 0)
      (i32.const {params_ptr}) (i32.const {params_len})
      (i32.const 1) (i64.const 99)
      (i32.const 704))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 704)) (i32.const 1))
          (i32.ne (i32.load8_u (i32.const 712)) (i32.const 3)))
      (then (return (call $err_result (i32.const {err_rev_ptr}) (i32.const {err_rev_len})))))

    (i32.const 0))

  (func (export "ironside:plugin/lifecycle@0.1.0#on-deactivate") (result i32) (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-unload")
    (loop $hang
      (br $hang)))
)
"#
    );

    let component = compile_component_from_wat(&wat);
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

    let mut bridge = demo_host_bridge();
    let limits = SandboxLimits::default()
        .with_max_fuel_per_call(50_000)
        .with_epoch_deadline_ticks(None);
    let id = runtime
        .load_wasm_plugin(
            wasm_manifest(
                "org.ironside.cleanup",
                vec!["extension.register", "island.declare", "todo.add"],
                vec![],
            ),
            &component,
            limits,
        )
        .unwrap();
    runtime.init_plugin_with_bridge(id, &mut bridge).unwrap();
    runtime
        .activate_plugin_with_bridge(id, &mut bridge)
        .expect("unregister, revoke, extension-point-not-found and revision-conflict all verified");
    assert_eq!(runtime.registry().contribution_count(), 0);
    assert!(bridge.declared_islands().is_empty());

    runtime
        .unload_plugin_with_bridge(id, &mut bridge)
        .expect("unload must complete deterministically despite malicious on-unload loop");
    assert_eq!(runtime.get_plugin_state(id), Some(PluginState::Unloaded));
}
