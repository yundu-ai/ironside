use std::collections::BTreeSet;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRisk, ActorKind, ActorSelector, CapabilityEffect,
    CapabilityPolicy, CapabilityRule, DispatchOutcome,
};
use ironside_core::semantic::{
    NativeIslandData, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTreeBuilder,
};
use serde_json::json;

use crate::error::{HostBridgeError, RegistryError};

use super::*;

fn sample_tree() -> ironside_core::semantic::SemanticTree {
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
            SemanticNodeDraft::new(
                SemanticKey::new("app/public/title").unwrap(),
                SemanticRole::Heading,
            )
            .with_label("Public Title"),
        )
        .unwrap();
    builder
        .add_child(
            root,
            SemanticNodeDraft::new(
                SemanticKey::new("app/secret/token").unwrap(),
                SemanticRole::Text,
            )
            .with_value("s3cr3t"),
        )
        .unwrap();
    builder.build().unwrap()
}

#[test]
fn plugin_version_supports_full_semver_and_ordering() {
    let alpha = PluginVersion::parse("1.2.3-alpha.1+build.7").expect("valid semver");
    let stable = PluginVersion::parse("1.2.3").expect("valid semver");
    assert_eq!(alpha.major, 1);
    assert_eq!(alpha.minor, 2);
    assert_eq!(alpha.patch, 3);
    assert_eq!(alpha.pre, "alpha.1");
    assert_eq!(alpha.build, "build.7");
    assert!(alpha < stable);
    assert_eq!(alpha.to_string(), "1.2.3-alpha.1+build.7");

    assert!(PluginVersion::parse("1.2").is_none());
    assert!(PluginVersion::parse("01.2.3").is_none());
    assert!(PluginVersion::parse("invalid").is_none());
}

#[test]
fn extension_point_id_supports_static_const_and_dynamic_validation() {
    const SIDEBAR: ExtensionPointId = ExtensionPointId::new("app.sidebar");
    assert_eq!(SIDEBAR.as_str(), "app.sidebar");

    let dynamic = ExtensionPointId::from_owned("media.provider").expect("valid id");
    assert_eq!(dynamic.as_str(), "media.provider");
    assert!(ExtensionPointId::from_owned("../bad").is_err());
    assert!(ExtensionPointId::from_owned("BadCase").is_err());
    assert!(ExtensionPointId::from_owned("").is_err());
}

#[test]
fn registry_enforces_capabilities_quotas_ownership_and_idempotent_revoke() {
    let mut registry = RegistryHandle::new();
    let sidebar = ExtensionPointId::new("app.sidebar");
    let singleton = ExtensionPointId::new("app.status_bar");

    registry
        .define_extension_point(
            ExtensionPointDefinition::new(sidebar.clone(), "Sidebar panels")
                .with_max_contributions_per_plugin(2),
        )
        .expect("define sidebar");
    registry
        .define_extension_point(
            ExtensionPointDefinition::new(singleton.clone(), "Single status provider")
                .with_required_capability("status.provide")
                .with_allow_multiple(false),
        )
        .expect("define status bar");
    assert!(matches!(
        registry.define_extension_point(ExtensionPointDefinition::new(sidebar.clone(), "Dup")),
        Err(RegistryError::ExtensionPointAlreadyDefined(_))
    ));

    let policy = CapabilityPolicy::default_deny()
        .with_rule(
            CapabilityRule::allow(ActorSelector::Exact {
                kind: ActorKind::Plugin,
                id: "org.example.alpha".into(),
            })
            .with_action_pattern("extension.register"),
        )
        .with_rule(
            CapabilityRule::allow(ActorSelector::Exact {
                kind: ActorKind::Plugin,
                id: "org.example.alpha".into(),
            })
            .with_action_pattern("status.provide"),
        )
        .with_rule(
            CapabilityRule::allow(ActorSelector::Exact {
                kind: ActorKind::Plugin,
                id: "org.example.beta".into(),
            })
            .with_action_pattern("status.provide"),
        );

    let alpha_caps = CapabilityHandle::for_plugin_with_grants(
        "org.example.alpha",
        policy.clone(),
        [
            "extension.register".to_string(),
            "status.provide".to_string(),
        ],
    );
    let beta_caps = CapabilityHandle::for_plugin_with_grants(
        "org.example.beta",
        policy,
        ["status.provide".to_string()],
    );

    let c1 = registry
        .register_contribution(
            PluginId::new(1),
            &alpha_caps,
            sidebar.clone(),
            json!({"i": 1}),
        )
        .expect("first sidebar contribution");
    let c2 = registry
        .register_contribution(
            PluginId::new(1),
            &alpha_caps,
            sidebar.clone(),
            json!({"i": 2}),
        )
        .expect("second sidebar contribution");
    assert!(matches!(
        registry.register_contribution(
            PluginId::new(1),
            &alpha_caps,
            sidebar.clone(),
            json!({"i": 3})
        ),
        Err(RegistryError::QuotaExceeded { limit: 2, .. })
    ));

    assert!(matches!(
        registry.register_contribution(PluginId::new(2), &beta_caps, sidebar.clone(), json!({})),
        Err(RegistryError::PermissionDenied { .. })
    ));

    registry
        .register_contribution(
            PluginId::new(1),
            &alpha_caps,
            singleton.clone(),
            json!({"ok": true}),
        )
        .expect("singleton accepted");
    assert!(matches!(
        registry.register_contribution(PluginId::new(2), &beta_caps, singleton, json!({})),
        Err(RegistryError::SingleContributionOnly { .. })
    ));

    assert!(matches!(
        registry.unregister_contribution(PluginId::new(2), "org.example.beta", c1),
        Err(RegistryError::NotContributionOwner { .. })
    ));

    let removed = registry
        .unregister_contribution(PluginId::new(1), "org.example.alpha", c1)
        .expect("owner unregister");
    assert_eq!(removed.id, c1);
    assert_eq!(registry.contributions_for_point(&sidebar).len(), 1);
    assert_eq!(registry.contributions_for_point(&sidebar)[0].id, c2);

    assert_eq!(registry.revoke_all_for_plugin(PluginId::new(1)), 2);
    assert_eq!(registry.revoke_all_for_plugin(PluginId::new(1)), 0);
    assert_eq!(registry.contribution_count(), 0);
}

#[test]
fn host_services_enforces_trusted_actor_prefix_and_island_provider_override() {
    let mut registry = RegistryHandle::new();
    let mut bridge = InMemoryHostBridge::new()
        .with_tree(sample_tree())
        .with_action(ActionDescriptor::new(
            "todo.add",
            "Add Todo",
            "Adds a todo",
            ActionRisk::Write,
            json!({ "type": "object" }),
        ));

    let policy = CapabilityPolicy::default_deny()
        .with_rule(
            CapabilityRule::allow(ActorSelector::Exact {
                kind: ActorKind::Plugin,
                id: "org.example.worker".into(),
            })
            .with_action_pattern("semantic.read")
            .with_target_prefix(SemanticKey::new("app/public").unwrap()),
        )
        .with_rule(
            CapabilityRule::allow(ActorSelector::Exact {
                kind: ActorKind::Plugin,
                id: "org.example.worker".into(),
            })
            .with_action_pattern("todo.add"),
        )
        .with_rule(
            CapabilityRule::allow(ActorSelector::Exact {
                kind: ActorKind::Plugin,
                id: "org.example.worker".into(),
            })
            .with_action_pattern("island.declare"),
        );

    let caps = CapabilityHandle::for_plugin_with_grants(
        "org.example.worker",
        policy,
        [
            "semantic.read".to_string(),
            "todo.add".to_string(),
            "island.declare".to_string(),
        ],
    );
    assert_eq!(
        caps.evaluate(
            "semantic.read",
            ActionRisk::Read,
            Some(&SemanticKey::new("app/public/title").unwrap())
        ),
        CapabilityEffect::Allow
    );

    let mut islands = BTreeSet::new();
    let mut logs = Vec::new();
    let mut host = HostServices::new(
        PluginId::new(7),
        "org.example.worker",
        &caps,
        &mut registry,
        &mut bridge,
        &mut islands,
        &mut logs,
        DEFAULT_MAX_HOST_PAYLOAD_BYTES,
    );

    let public_node = host
        .query_node(&SemanticKey::new("app/public/title").unwrap())
        .expect("public key allowed")
        .expect("node exists");
    assert_eq!(public_node.label.as_deref(), Some("Public Title"));

    assert!(matches!(
        host.query_node(&SemanticKey::new("app/secret/token").unwrap()),
        Err(HostBridgeError::PermissionDenied(_))
    ));

    let outcome = host
        .dispatch_action("todo.add", None, json!({"title": "test"}), None)
        .expect("allowed action succeeds");
    assert!(matches!(outcome, DispatchOutcome::Applied(_)));
    assert!(matches!(
        host.dispatch_action("todo.delete", None, json!({}), None),
        Err(ActionError::PermissionDenied { .. })
    ));

    let island_key = SemanticKey::new("app/public/video").unwrap();
    host.declare_native_island(
        island_key.clone(),
        NativeIslandData {
            host_kind: "webview".into(),
            provider_plugin_id: Some("spoofed.plugin".into()),
            title: Some("Player".into()),
            interactive: true,
        },
    )
    .expect("declare island");
    assert!(islands.contains(&island_key));
    assert_eq!(
        bridge.declared_islands()[&island_key]
            .provider_plugin_id
            .as_deref(),
        Some("org.example.worker")
    );
}
