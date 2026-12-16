#![cfg(feature = "wasm-sandbox")]

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use ironside_core::agent::{
    ActionDescriptor, ActionRisk, Actor, ActorKind, ActorSelector, CapabilityPolicy, CapabilityRule,
};
use ironside_core::semantic::{
    ActionBinding, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTreeBuilder,
};
use ironside_plugins::api::{
    ExtensionPointDefinition, ExtensionPointId, InMemoryHostBridge, PluginLogLevel,
};
use ironside_plugins::error::{ManifestValidationError, PluginError};
use ironside_plugins::manifest::{Contribution, PluginInfo, PluginManifest, RuntimeType};
use ironside_plugins::runtime::{PluginRuntime, PluginState, SandboxLimits};
use serde_json::json;

fn compile_component_from_wat(wat_source: &str) -> Vec<u8> {
    let mut core_wasm = wat::parse_str(wat_source).expect("WAT fixture must parse");
    let mut resolve = wit_parser::Resolve::default();
    let wit_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("wit");
    let (pkg, _) = resolve
        .push_dir(&wit_dir)
        .expect("crates/plugins/wit/ironside-plugin.wit must parse");
    let world = resolve
        .select_world(pkg, Some("ironside-plugin"))
        .expect("world `ironside-plugin` must exist in WIT");
    wit_component::embed_component_metadata(
        &mut core_wasm,
        &resolve,
        world,
        wit_component::StringEncoding::UTF8,
    )
    .expect("embed component-type custom section");
    wit_component::ComponentEncoder::default()
        .module(&core_wasm)
        .expect("attach core module")
        .validate(true)
        .encode()
        .expect("encode validated WASM Component")
}

struct DataBuilder {
    base: usize,
    bytes: Vec<u8>,
}

impl DataBuilder {
    fn new(base: usize) -> Self {
        Self {
            base,
            bytes: Vec::new(),
        }
    }

    fn push_str(&mut self, text: &str) -> (usize, usize) {
        let offset = self.base + self.bytes.len();
        self.bytes.extend_from_slice(text.as_bytes());
        (offset, text.len())
    }

    fn wat_data_segment(&self) -> String {
        let mut escaped = String::with_capacity(self.bytes.len() * 4);
        for &b in &self.bytes {
            use std::fmt::Write as _;
            let _ = write!(&mut escaped, "\\{b:02x}");
        }
        format!(r#"(data (i32.const {}) "{escaped}")"#, self.base)
    }
}

// Canonical ABI memory layout: 0..16 zeroed Ok(()) slot, 16..28 Err(msg) slot, 512..1536 scratch retptrs, heap >= 16384.
const COMMON_MEMORY_AND_REALLOC: &str = r#"
  (memory (export "memory") 1)
  (global $heap (mut i32) (i32.const 16384))
  (func (export "cabi_realloc")
    (param $old_ptr i32) (param $old_size i32) (param $align i32) (param $new_size i32)
    (result i32)
    (local $mask i32)
    (local $ptr i32)
    (local.set $mask (i32.sub (local.get $align) (i32.const 1)))
    (local.set $ptr
      (i32.and
        (i32.add (global.get $heap) (local.get $mask))
        (i32.xor (local.get $mask) (i32.const -1))))
    (global.set $heap (i32.add (local.get $ptr) (local.get $new_size)))
    (local.get $ptr))
  (func $err_result (param $ptr i32) (param $len i32) (result i32)
    (i32.store (i32.const 16) (i32.const 1))
    (i32.store (i32.const 20) (local.get $ptr))
    (i32.store (i32.const 24) (local.get $len))
    (i32.const 16))
"#;

fn wasm_manifest(
    id: &str,
    capabilities: Vec<&str>,
    contributes: Vec<Contribution>,
) -> PluginManifest {
    PluginManifest {
        plugin: PluginInfo {
            id: id.to_string(),
            name: format!("WASM Plugin {id}"),
            version: "1.0.0".to_string(),
            api: "^0.1".to_string(),
            license: "MIT OR Apache-2.0".to_string(),
            entry: "plugin.wasm".to_string(),
            runtime: RuntimeType::Wasm,
            targets: vec![],
            description: Some("Offline WASM integration test plugin".to_string()),
            author: Some("Ironside".to_string()),
        },
        dependencies: vec![],
        capabilities: capabilities.into_iter().map(str::to_string).collect(),
        contributes,
    }
}

fn demo_host_bridge() -> InMemoryHostBridge {
    let mut builder = SemanticTreeBuilder::new();
    let root = builder
        .set_root(
            SemanticNodeDraft::new(SemanticKey::new("app").unwrap(), SemanticRole::Document)
                .with_label("Workspace"),
        )
        .unwrap();
    let public = builder
        .add_child(
            root,
            SemanticNodeDraft::new(
                SemanticKey::new("app/public").unwrap(),
                SemanticRole::Section,
            )
            .with_label("Public Section"),
        )
        .unwrap();
    builder
        .add_child(
            public,
            SemanticNodeDraft::new(
                SemanticKey::new("app/public/item-1").unwrap(),
                SemanticRole::ListItem,
            )
            .with_label("First Todo")
            .with_action(ActionBinding::new("todo.add")),
        )
        .unwrap();
    builder
        .add_child(
            root,
            SemanticNodeDraft::new(
                SemanticKey::new("app/secret/token").unwrap(),
                SemanticRole::Text,
            )
            .with_label("Secret Token"),
        )
        .unwrap();

    InMemoryHostBridge::new()
        .with_tree(builder.build().unwrap())
        .with_action(ActionDescriptor::new(
            "todo.add",
            "Add Todo",
            "Creates a todo item",
            ActionRisk::Write,
            json!({ "type": "object" }),
        ))
        .with_action(ActionDescriptor::new(
            "todo.delete",
            "Delete Todo",
            "Deletes a todo item",
            ActionRisk::Destructive,
            json!({ "type": "object" }),
        ))
        .with_action(ActionDescriptor::new(
            "admin.wipe",
            "Admin Wipe",
            "Wipes workspace",
            ActionRisk::Destructive,
            json!({ "type": "object" }),
        ))
}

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

fn infinite_loop_component() -> Vec<u8> {
    let wat = format!(
        r#"
(module
  {COMMON_MEMORY_AND_REALLOC}
  (func (export "ironside:plugin/lifecycle@0.1.0#on-init")
    (param i32 i32 i32 i32 i32 i32) (result i32)
    (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-activate") (result i32)
    (loop $spin
      (br $spin))
    (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-deactivate") (result i32)
    (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-unload"))
)
"#
    );
    compile_component_from_wat(&wat)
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
