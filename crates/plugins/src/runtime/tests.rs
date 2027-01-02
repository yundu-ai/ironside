use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ironside_core::agent::{
    ActionDescriptor, ActionRisk, ActorKind, ActorSelector, CapabilityRule, DispatchOutcome,
};
use ironside_core::semantic::{
    NativeIslandData, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTreeBuilder,
};
use serde_json::json;

use crate::api::{
    ExtensionPointDefinition, ExtensionPointId, HostServices, InMemoryHostBridge, PluginContext,
    PluginLifecycle,
};
use crate::manifest::{ActivationEvent, Contribution, LazyPluginManifest, PluginInfo, RuntimeType};

use super::*;

fn sample_manifest(id: &str, runtime: RuntimeType, capabilities: Vec<String>) -> PluginManifest {
    PluginManifest {
        plugin: PluginInfo {
            id: id.into(),
            name: format!("Plugin {id}"),
            version: "1.0.0".into(),
            api: "^0.1".into(),
            license: "Apache-2.0".into(),
            entry: "plugin.static".into(),
            runtime,
            targets: vec![],
            description: Some("Test plugin".into()),
            author: Some("Ironside".into()),
        },
        dependencies: vec![],
        capabilities,
        contributes: vec![],
    }
}

struct SampleStaticPlugin {
    fail_on_activate: bool,
    events: Vec<&'static str>,
}

impl PluginLifecycle for SampleStaticPlugin {
    fn on_init(
        &mut self,
        _context: &PluginContext,
        host: &mut HostServices<'_>,
    ) -> Result<(), String> {
        self.events.push("init");
        let summary = host.observe_summary().map_err(|e| e.to_string())?;
        assert_eq!(summary.total_nodes, 2);
        Ok(())
    }

    fn on_activate(&mut self, host: &mut HostServices<'_>) -> Result<(), String> {
        self.events.push("activate");
        host.register_contribution(ExtensionPointId::new("app.sidebar"), json!({"tab": "todo"}))
            .map_err(|e| e.to_string())?;
        host.declare_native_island(
            SemanticKey::new("app/island").unwrap(),
            NativeIslandData {
                host_kind: "panel".into(),
                provider_plugin_id: None,
                title: Some("Plugin Panel".into()),
                interactive: true,
            },
        )
        .map_err(|e| e.to_string())?;

        if self.fail_on_activate {
            return Err("simulated activation failure".into());
        }

        let outcome = host
            .dispatch_action("todo.add", None, json!({"title": "from static"}), None)
            .map_err(|e| e.to_string())?;
        assert!(matches!(outcome, DispatchOutcome::Applied(_)));
        Ok(())
    }

    fn on_deactivate(&mut self, _host: &mut HostServices<'_>) -> Result<(), String> {
        self.events.push("deactivate");
        Ok(())
    }

    fn on_unload(&mut self) {
        self.events.push("unload");
    }
}

fn sample_bridge() -> InMemoryHostBridge {
    let mut builder = SemanticTreeBuilder::new();
    let root = builder
        .set_root(
            SemanticNodeDraft::new(SemanticKey::new("app").unwrap(), SemanticRole::Document)
                .with_label("App"),
        )
        .unwrap();
    builder
        .add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("app/list").unwrap(), SemanticRole::List),
        )
        .unwrap();
    InMemoryHostBridge::new()
        .with_tree(builder.build().unwrap())
        .with_action(ActionDescriptor::new(
            "todo.add",
            "Add Todo",
            "Adds a todo item",
            ActionRisk::Write,
            json!({"type": "object"}),
        ))
}

#[test]
fn enforces_unified_default_deny_capability_policy_and_require_approval_load() {
    let mut denied_rt = PluginRuntime::new();
    assert!(matches!(
        denied_rt.load_plugin(sample_manifest(
            "org.example.media",
            RuntimeType::Wasm,
            vec!["media.decode".into()],
        )),
        Err(PluginError::CapabilityDenied { .. })
    ));

    let policy = CapabilityPolicy::default_deny()
        .with_rule(
            CapabilityRule::allow(ActorSelector::Exact {
                kind: ActorKind::Plugin,
                id: "org.example.media".into(),
            })
            .with_action_pattern("media.*"),
        )
        .with_rule(
            CapabilityRule::require_approval(ActorSelector::Exact {
                kind: ActorKind::Plugin,
                id: "org.example.media".into(),
            })
            .with_action_pattern("todo.delete")
            .with_min_risk(ActionRisk::Destructive),
        );
    let mut allowed_rt = PluginRuntime::with_policy(policy);
    let id = allowed_rt
        .load_plugin(sample_manifest(
            "org.example.media",
            RuntimeType::Wasm,
            vec!["media.decode".into(), "todo.delete".into()],
        ))
        .expect("allow and require_approval capabilities load");
    assert_eq!(allowed_rt.get_plugin_state(id), Some(PluginState::Loaded));
}

#[test]
fn static_plugin_full_lifecycle_and_automatic_cleanup_on_deactivate_and_failure() {
    let policy =
        CapabilityPolicy::default_deny().with_rule(CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Plugin,
        }));
    let mut rt = PluginRuntime::with_policy(policy);
    rt.registry_mut()
        .define_extension_point(ExtensionPointDefinition::new(
            ExtensionPointId::new("app.sidebar"),
            "Sidebar",
        ))
        .unwrap();

    let mut manifest = sample_manifest(
        "org.example.static",
        RuntimeType::Static,
        vec![
            "semantic.read".into(),
            "extension.register".into(),
            "island.declare".into(),
            "todo.add".into(),
        ],
    );
    manifest.contributes.push(Contribution {
        extension_point: "app.sidebar".into(),
        data: json!({"manifest_panel": true}),
    });

    let mut bridge = sample_bridge();
    let id = rt
        .load_static_plugin(
            manifest,
            Box::new(SampleStaticPlugin {
                fail_on_activate: false,
                events: Vec::new(),
            }),
        )
        .expect("load static plugin");

    assert!(matches!(
        rt.activate_plugin_with_bridge(id, &mut bridge),
        Err(PluginError::InvalidStateTransition { .. })
    ));

    rt.init_plugin_with_bridge(id, &mut bridge)
        .expect("init static plugin");
    rt.activate_plugin_with_bridge(id, &mut bridge)
        .expect("activate static plugin");
    assert_eq!(rt.get_plugin_state(id), Some(PluginState::Running));
    assert_eq!(rt.registry().contributions_for_plugin(id).len(), 2);
    assert_eq!(bridge.declared_islands().len(), 1);
    assert_eq!(bridge.dispatched_requests().len(), 1);

    rt.deactivate_plugin_with_bridge(id, &mut bridge)
        .expect("deactivate static plugin");
    assert_eq!(rt.get_plugin_state(id), Some(PluginState::Deactivated));
    assert_eq!(rt.registry().contributions_for_plugin(id).len(), 0);
    assert!(bridge.declared_islands().is_empty());

    rt.unload_plugin_with_bridge(id, &mut bridge)
        .expect("unload static plugin");
    assert_eq!(rt.get_plugin_state(id), Some(PluginState::Unloaded));

    let failing_manifest = sample_manifest(
        "org.example.failing",
        RuntimeType::Static,
        vec![
            "semantic.read".into(),
            "extension.register".into(),
            "island.declare".into(),
            "todo.add".into(),
        ],
    );
    let fail_id = rt
        .load_static_plugin(
            failing_manifest,
            Box::new(SampleStaticPlugin {
                fail_on_activate: true,
                events: Vec::new(),
            }),
        )
        .unwrap();
    rt.init_plugin_with_bridge(fail_id, &mut bridge).unwrap();
    assert!(
        rt.activate_plugin_with_bridge(fail_id, &mut bridge)
            .is_err()
    );
    assert!(matches!(
        rt.get_plugin_state(fail_id),
        Some(PluginState::Failed(_))
    ));
    assert_eq!(rt.registry().contributions_for_plugin(fail_id).len(), 0);
    assert!(bridge.declared_islands().is_empty());
}

fn permissive_plugin_policy() -> CapabilityPolicy {
    CapabilityPolicy::default_deny().with_rule(CapabilityRule::allow(ActorSelector::Kind {
        kind: ActorKind::Plugin,
    }))
}

fn counting_static_factory(
    counter: &Arc<AtomicUsize>,
) -> impl FnOnce() -> Box<dyn PluginLifecycle> + Send + 'static {
    let counter = Arc::clone(counter);
    move || {
        counter.fetch_add(1, Ordering::SeqCst);
        Box::new(SampleStaticPlugin {
            fail_on_activate: false,
            events: Vec::new(),
        })
    }
}

#[test]
fn static_plugin_lazy_activation_defers_instantiation_until_matching_event() {
    let mut rt = PluginRuntime::with_policy(permissive_plugin_policy());
    rt.registry_mut()
        .define_extension_point(ExtensionPointDefinition::new(
            ExtensionPointId::new("app.sidebar"),
            "Sidebar",
        ))
        .unwrap();

    let eager_calls = Arc::new(AtomicUsize::new(0));
    let ext_calls = Arc::new(AtomicUsize::new(0));
    let action_calls = Arc::new(AtomicUsize::new(0));
    let cmd_calls = Arc::new(AtomicUsize::new(0));
    let full_caps = || {
        vec![
            "semantic.read".into(),
            "extension.register".into(),
            "island.declare".into(),
            "todo.add".into(),
        ]
    };

    // 1. Empty activation_events preserves eager cold-start loading.
    let eager_id = rt
        .register_static_plugin(
            sample_manifest("org.example.eager", RuntimeType::Static, full_caps()),
            counting_static_factory(&eager_calls),
        )
        .expect("eager plugin loads");
    assert_eq!(rt.get_plugin_state(eager_id), Some(PluginState::Loaded));
    assert_eq!(eager_calls.load(Ordering::SeqCst), 1);

    // 2. Non-startup activation_events stay RegisteredLazy with ZERO factory calls.
    let ext_id = rt
        .register_static_plugin(
            LazyPluginManifest::new(sample_manifest(
                "org.example.lazy-ext",
                RuntimeType::Static,
                full_caps(),
            ))
            .with_activation_event(ActivationEvent::OnExtensionPoint("app.sidebar".into())),
            counting_static_factory(&ext_calls),
        )
        .expect("register lazy ext plugin");
    let action_id = rt
        .register_static_plugin(
            LazyPluginManifest::new(sample_manifest(
                "org.example.lazy-action",
                RuntimeType::Static,
                full_caps(),
            ))
            .with_activation_event(ActivationEvent::OnAction("todo.add".into())),
            counting_static_factory(&action_calls),
        )
        .expect("register lazy action plugin");
    let cmd_id = rt
        .register_lazy_static_plugin(
            LazyPluginManifest::new(sample_manifest(
                "org.example.lazy-cmd",
                RuntimeType::Static,
                full_caps(),
            ))
            .with_activation_event(ActivationEvent::OnCommand("export.pdf".into())),
            counting_static_factory(&cmd_calls),
        )
        .expect("register lazy command plugin");

    for id in [ext_id, action_id, cmd_id] {
        assert_eq!(
            rt.get_plugin_state(id),
            Some(PluginLifecycleState::RegisteredLazy)
        );
    }
    assert_eq!(ext_calls.load(Ordering::SeqCst), 0);
    assert_eq!(action_calls.load(Ordering::SeqCst), 0);
    assert_eq!(cmd_calls.load(Ordering::SeqCst), 0);

    let cold_stats = rt.lazy_activation_stats();
    assert_eq!(cold_stats.total_registered, 4);
    assert_eq!(cold_stats.eager_loaded, 1);
    assert_eq!(cold_stats.deferred_registered, 3);
    assert_eq!(cold_stats.currently_deferred, 3);
    assert_eq!(cold_stats.skipped_cold_start_instantiations, 3);

    // 3. Unmatched events do NOT instantiate any deferred plugin.
    let mut bridge = sample_bridge();
    let miss = rt.notify_extension_point_with_bridge("app.unmatched", &mut bridge);
    assert!(miss.activated.is_empty());
    assert_eq!(ext_calls.load(Ordering::SeqCst), 0);

    // 4. Matching extension point instantiates & activates ONLY `ext_id`.
    let hit_ext = rt.notify_extension_point_with_bridge("app.sidebar", &mut bridge);
    assert_eq!(hit_ext.activated, vec![ext_id]);
    assert!(hit_ext.failed.is_empty());
    assert_eq!(rt.get_plugin_state(ext_id), Some(PluginState::Running));
    assert_eq!(ext_calls.load(Ordering::SeqCst), 1);
    assert_eq!(action_calls.load(Ordering::SeqCst), 0);

    // Repeated notification is idempotent (no duplicate instantiation).
    let repeat = rt.notify_extension_point_with_bridge("app.sidebar", &mut bridge);
    assert!(repeat.activated.is_empty());
    assert_eq!(ext_calls.load(Ordering::SeqCst), 1);

    // 5. Matching action activates `action_id`; unloading `cmd_id` while lazy never instantiates it.
    let hit_action = rt.notify_action_with_bridge("todo.add", &mut bridge);
    assert_eq!(hit_action.activated, vec![action_id]);
    assert_eq!(rt.get_plugin_state(action_id), Some(PluginState::Running));
    assert_eq!(action_calls.load(Ordering::SeqCst), 1);

    rt.unload_plugin_with_bridge(cmd_id, &mut bridge).unwrap();
    assert_eq!(rt.get_plugin_state(cmd_id), Some(PluginState::Unloaded));
    assert_eq!(cmd_calls.load(Ordering::SeqCst), 0);
    assert_eq!(rt.lazy_activation_stats().activated_on_demand, 2);
    assert_eq!(rt.lazy_activation_stats().currently_deferred, 0);
}

#[cfg(feature = "wasm-sandbox")]
fn compile_minimal_wasm_component() -> Vec<u8> {
    let wat = r#"
(module
  (memory (export "memory") 1)
  (func (export "cabi_realloc")
    (param i32 i32 i32 i32) (result i32)
    (i32.const 1024))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-init")
    (param i32 i32 i32 i32 i32 i32) (result i32)
    (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-activate") (result i32)
    (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-deactivate") (result i32)
    (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-unload"))
)
"#;
    let mut core_wasm = wat::parse_str(wat).expect("parse minimal WAT");
    let mut resolve = wit_parser::Resolve::default();
    let pkg = resolve
        .push_str("ironside-plugin.wit", crate::wasm::WIT_CONTRACT_SOURCE)
        .expect("parse WIT contract");
    let world = resolve
        .select_world(pkg, Some("ironside-plugin"))
        .expect("select ironside-plugin world");
    wit_component::embed_component_metadata(
        &mut core_wasm,
        &resolve,
        world,
        wit_component::StringEncoding::UTF8,
    )
    .expect("embed WIT metadata");
    wit_component::ComponentEncoder::default()
        .module(&core_wasm)
        .expect("attach core module")
        .validate(true)
        .encode()
        .expect("encode WASM component")
}

#[cfg(feature = "wasm-sandbox")]
#[test]
fn wasm_plugin_lazy_activation_skips_wasmtime_at_cold_start_and_starts_sandbox_on_command() {
    let component_bytes = compile_minimal_wasm_component();
    let mut rt = PluginRuntime::with_policy(permissive_plugin_policy());
    rt.registry_mut()
        .define_extension_point(ExtensionPointDefinition::new(
            ExtensionPointId::new("app.command"),
            "Commands",
        ))
        .unwrap();

    let mut base = sample_manifest(
        "org.example.wasm-pdf",
        RuntimeType::Wasm,
        vec!["extension.register".into()],
    );
    base.plugin.entry = "pdf.wasm".into();
    base.contributes.push(Contribution {
        extension_point: "app.command".into(),
        data: json!({ "command": "export.pdf" }),
    });
    let lazy_manifest = LazyPluginManifest::new(base)
        .with_activation_event(ActivationEvent::OnCommand("export.pdf".into()));

    let id = rt
        .register_wasm_plugin(lazy_manifest, component_bytes, SandboxLimits::default())
        .expect("register lazy wasm plugin");

    // Cold startup: zero Wasmtime engine initialization and zero sandbox instantiations!
    assert_eq!(rt.get_plugin_state(id), Some(PluginState::RegisteredLazy));
    assert!(!rt.is_wasm_engine_initialized());
    assert_eq!(rt.lazy_activation_stats().wasm_instantiations, 0);
    assert_eq!(
        rt.lazy_activation_stats().skipped_cold_start_instantiations,
        1
    );

    // Unrelated command leaves Wasmtime completely uninitialized.
    let miss = rt.notify_command("unrelated.cmd");
    assert!(miss.activated.is_empty());
    assert!(!rt.is_wasm_engine_initialized());

    // Matching command lazily initializes Wasmtime, instantiates the real sandbox, and runs it!
    let hit = rt.notify_command("export.pdf");
    assert_eq!(hit.activated, vec![id]);
    assert!(hit.failed.is_empty());
    assert!(rt.is_wasm_engine_initialized());
    assert_eq!(rt.get_plugin_state(id), Some(PluginState::Running));
    assert_eq!(hit.stats.wasm_instantiations, 1);
    assert_eq!(hit.stats.activated_on_demand, 1);
    assert_eq!(hit.stats.currently_deferred, 0);
    assert_eq!(rt.registry().contributions_for_plugin(id).len(), 1);
}
