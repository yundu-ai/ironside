use ironside_core::agent::{
    ActionDescriptor, ActionRisk, ActorKind, ActorSelector, CapabilityPolicy, CapabilityRule,
};
use ironside_core::semantic::{
    NativeIslandData, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTreeBuilder,
};
use ironside_plugins::api::{
    ExtensionPointDefinition, ExtensionPointId, HostServices, InMemoryHostBridge, PluginContext,
    PluginLifecycle,
};
use ironside_plugins::error::{ManifestValidationError, PluginError, RegistryError};
use ironside_plugins::manifest::{
    Contribution, HostManifestContext, PluginInfo, PluginManifest, PluginManifestTomlExt,
    RuntimeType, validate_manifest,
};
use ironside_plugins::runtime::{PluginRuntime, PluginState};
use serde_json::json;

struct DemoStaticPlugin {
    island_key: SemanticKey,
}

impl PluginLifecycle for DemoStaticPlugin {
    fn on_init(&mut self, ctx: &PluginContext, host: &mut HostServices<'_>) -> Result<(), String> {
        assert_eq!(ctx.plugin_key, host.plugin_key());
        let summary = host.observe_summary().map_err(|e| e.to_string())?;
        assert!(summary.total_nodes >= 1);
        Ok(())
    }

    fn on_activate(&mut self, host: &mut HostServices<'_>) -> Result<(), String> {
        let points = host.list_extension_points();
        assert!(points.iter().any(|p| p.as_str() == "app.command"));
        host.register_contribution(
            ExtensionPointId::new("app.command"),
            json!({ "command": "demo.run" }),
        )
        .map_err(|e| e.to_string())?;
        host.declare_native_island(
            self.island_key.clone(),
            NativeIslandData {
                host_kind: "external-panel".into(),
                provider_plugin_id: Some("impostor.plugin".into()),
                title: Some("Demo Island".into()),
                interactive: true,
            },
        )
        .map_err(|e| e.to_string())?;
        host.dispatch_action("demo.ping", None, json!({ "ok": true }), None)
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn demo_bridge() -> InMemoryHostBridge {
    let mut builder = SemanticTreeBuilder::new();
    builder
        .set_root(
            SemanticNodeDraft::new(SemanticKey::new("app").unwrap(), SemanticRole::Document)
                .with_label("Demo Root"),
        )
        .unwrap();
    InMemoryHostBridge::new()
        .with_tree(builder.build().unwrap())
        .with_action(ActionDescriptor::new(
            "demo.ping",
            "Demo Ping",
            "Ping action",
            ActionRisk::Write,
            json!({ "type": "object" }),
        ))
}

#[test]
fn manifest_toml_validation_covers_semver_spdx_and_api_compatibility() {
    let valid_toml = r#"
capabilities = ["semantic.read", "extension.register"]

[plugin]
id = "org.ironside.demo"
name = "Demo Plugin"
version = "0.2.0-rc.1+sha.abc123"
api = "^0.1"
license = "MIT OR Apache-2.0"
entry = "lib/demo.wasm"
runtime = "wasm"
targets = ["macos", "linux", "windows"]
description = "Offline demo plugin"
author = "Ironside"

[[dependencies]]
name = "org.ironside.shared"
version = ">=1.0.0, <2.0.0"

[[contributes]]
extension_point = "app.command"
data = { command = "demo.hello" }
"#;
    let parsed = PluginManifest::from_toml(valid_toml).expect("valid TOML parses");
    let validated =
        validate_manifest(&parsed, &HostManifestContext::default()).expect("valid manifest passes");
    assert_eq!(validated.version.pre, "rc.1");
    assert_eq!(validated.version.build, "sha.abc123");

    let bad_spdx = valid_toml.replace("MIT OR Apache-2.0", "CUSTOM-UNLICENSED-999");
    let bad_spdx_manifest = PluginManifest::from_toml(&bad_spdx).unwrap();
    assert!(matches!(
        validate_manifest(&bad_spdx_manifest, &HostManifestContext::default()),
        Err(ManifestValidationError::InvalidLicense { .. })
    ));

    let bad_semver = valid_toml.replace("0.2.0-rc.1+sha.abc123", "01.2.3");
    let bad_semver_manifest = PluginManifest::from_toml(&bad_semver).unwrap();
    assert!(matches!(
        validate_manifest(&bad_semver_manifest, &HostManifestContext::default()),
        Err(ManifestValidationError::InvalidVersion { .. })
    ));

    let bad_api = valid_toml.replace("^0.1", "^5.0");
    let bad_api_manifest = PluginManifest::from_toml(&bad_api).unwrap();
    assert!(matches!(
        validate_manifest(&bad_api_manifest, &HostManifestContext::default()),
        Err(ManifestValidationError::IncompatibleApiVersion { .. })
    ));
}

#[test]
fn registry_capability_quota_and_static_plugin_auto_reclamation() {
    let policy = CapabilityPolicy::default_deny()
        .with_rule(
            CapabilityRule::allow(ActorSelector::Exact {
                kind: ActorKind::Plugin,
                id: "org.ironside.demo".into(),
            })
            .with_action_pattern("*"),
        )
        .with_rule(
            CapabilityRule::allow(ActorSelector::Exact {
                kind: ActorKind::Plugin,
                id: "org.ironside.limited".into(),
            })
            .with_action_pattern("extension.register.app.command"),
        );

    let mut runtime = PluginRuntime::with_policy(policy);
    runtime
        .registry_mut()
        .define_extension_point(
            ExtensionPointDefinition::new(ExtensionPointId::new("app.command"), "Command palette")
                .with_max_contributions_per_plugin(2),
        )
        .unwrap();

    let manifest = PluginManifest {
        plugin: PluginInfo {
            id: "org.ironside.demo".into(),
            name: "Demo Static".into(),
            version: "1.0.0".into(),
            api: "^0.1".into(),
            license: "Apache-2.0".into(),
            entry: "static::demo".into(),
            runtime: RuntimeType::Static,
            targets: vec![],
            description: None,
            author: None,
        },
        dependencies: vec![],
        capabilities: vec![
            "semantic.read".into(),
            "extension.register".into(),
            "island.declare".into(),
            "demo.ping".into(),
        ],
        contributes: vec![Contribution {
            extension_point: "app.command".into(),
            data: json!({ "command": "demo.manifest" }),
        }],
    };

    let island_key = SemanticKey::new("app/demo-island").unwrap();
    let mut bridge = demo_bridge();
    let id = runtime
        .load_static_plugin(
            manifest,
            Box::new(DemoStaticPlugin {
                island_key: island_key.clone(),
            }),
        )
        .unwrap();
    runtime.init_plugin_with_bridge(id, &mut bridge).unwrap();
    runtime
        .activate_plugin_with_bridge(id, &mut bridge)
        .unwrap();

    assert_eq!(runtime.get_plugin_state(id), Some(PluginState::Running));
    assert_eq!(
        runtime
            .registry()
            .contributions_for_point(&ExtensionPointId::new("app.command"))
            .len(),
        2
    );
    assert_eq!(
        bridge.declared_islands()[&island_key]
            .provider_plugin_id
            .as_deref(),
        Some("org.ironside.demo")
    );

    runtime
        .mark_plugin_failed_with_bridge(id, "watchdog timeout", &mut bridge)
        .unwrap();
    assert_eq!(
        runtime.get_plugin_state(id),
        Some(PluginState::Failed("watchdog timeout".into()))
    );
    assert_eq!(runtime.registry().contribution_count(), 0);
    assert!(bridge.declared_islands().is_empty());

    let over_quota = PluginManifest {
        plugin: PluginInfo {
            id: "org.ironside.limited".into(),
            name: "Over Quota".into(),
            version: "1.0.0".into(),
            api: "^0.1".into(),
            license: "MIT".into(),
            entry: "static::limited".into(),
            runtime: RuntimeType::Static,
            targets: vec![],
            description: None,
            author: None,
        },
        dependencies: vec![],
        capabilities: vec!["extension.register.app.command".into()],
        contributes: vec![
            Contribution {
                extension_point: "app.command".into(),
                data: json!({"n": 1}),
            },
            Contribution {
                extension_point: "app.command".into(),
                data: json!({"n": 2}),
            },
            Contribution {
                extension_point: "app.command".into(),
                data: json!({"n": 3}),
            },
        ],
    };
    let limited_id = runtime.load_plugin(over_quota).unwrap();
    runtime.init_plugin(limited_id).unwrap();
    let err = runtime.activate_plugin(limited_id).unwrap_err();
    assert!(matches!(
        err,
        PluginError::Registry(RegistryError::QuotaExceeded { limit: 2, .. })
    ));
    assert!(matches!(
        runtime.get_plugin_state(limited_id),
        Some(PluginState::Failed(_))
    ));
    assert_eq!(runtime.registry().contribution_count(), 0);
}
