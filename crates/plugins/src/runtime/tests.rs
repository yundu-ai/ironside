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
use crate::manifest::{Contribution, PluginInfo, RuntimeType};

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
