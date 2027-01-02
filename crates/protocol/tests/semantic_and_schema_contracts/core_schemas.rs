use std::collections::HashSet;

use ironside_core::a11y::{
    A11yActionKind, A11yActionRequestDto, A11ySnapshotDto, A11yTreeUpdateDto, AccessibilityTree,
    Role,
};
use ironside_core::agent::{
    ActionDescriptor, ActionOutcome, ActionRequest, ActionRisk, Actor, PluginInfo, PluginManifest,
    PluginRuntimeType, Revision,
};
use ironside_core::semantic::{
    MediaCapabilityMatrix, MediaRenderMode, SemanticFamily, SemanticKey, SemanticPayload,
};
use ironside_protocol::schema::{
    CoreSchemaName, export_core_schema, export_core_schemas, validate_action_output,
    validate_custom_node_payload, validate_instance, validate_meta_schema,
};
use serde_json::{Value, json};

use crate::build_all_families_tree;

#[test]
fn covers_all_eight_families_fallback_summaries_and_a11y_projection() {
    let tree = build_all_families_tree();

    let families: HashSet<SemanticFamily> =
        tree.nodes().values().map(|n| n.role.family()).collect();
    assert_eq!(families.len(), 8);

    let matrix = MediaCapabilityMatrix::headless_or_terminal();
    assert_eq!(matrix.video, MediaRenderMode::FallbackSummary);

    let player = tree
        .get_by_key(&SemanticKey::new("media.studio/player").unwrap())
        .unwrap();
    let summary = player.fallback_summary().expect("video fallback summary");
    assert!(summary.contains("[video:playing 2000ms/120000ms]"));
    assert!(summary.contains("欢迎体验 Ironside Agent Kernel"));

    let a11y = AccessibilityTree::from_semantic_tree(&tree);
    assert_eq!(a11y.nodes.len(), tree.len());
    let projected_player = a11y
        .get_by_semantic_key(&SemanticKey::new("media.studio/player").unwrap())
        .unwrap();
    assert_eq!(projected_player.role, Role::Video);
    assert_eq!(
        projected_player.description.as_deref(),
        Some(summary.as_str())
    );
}

#[test]
fn exported_core_schemas_pass_draft_2020_12_meta_schema_validation() {
    let schemas = export_core_schemas();
    assert!(schemas.len() >= 7);
    for (name, schema) in &schemas {
        assert_eq!(
            schema.get("$schema").and_then(Value::as_str),
            Some("https://json-schema.org/draft/2020-12/schema"),
            "schema `{name:?}` must declare Draft 2020-12 dialect"
        );
        validate_meta_schema(schema)
            .unwrap_or_else(|err| panic!("meta-schema validation failed for {name:?}: {err}"));
    }
}

#[test]
fn validates_real_instances_and_rejects_malformed_boundary_inputs() {
    let tree = build_all_families_tree();
    let tree_schema = export_core_schema(CoreSchemaName::SemanticTree);
    let tree_json = serde_json::to_value(&tree).unwrap();
    validate_instance(&tree_schema, &tree_json).expect("valid semantic tree passes");

    let mut unknown_field_tree = tree_json.clone();
    unknown_field_tree
        .as_object_mut()
        .unwrap()
        .insert("unexpected".into(), json!(true));
    assert!(validate_instance(&tree_schema, &unknown_field_tree).is_err());

    let req_schema = export_core_schema(CoreSchemaName::ActionRequest);
    let valid_req = serde_json::to_value(
        ActionRequest::new(Actor::agent("a-1"), "todo.add", json!({ "title": "hi" }))
            .with_target(SemanticKey::new("todo.app/input").unwrap())
            .with_expected_revision(Revision::new(2)),
    )
    .unwrap();
    validate_instance(&req_schema, &valid_req).expect("valid action request passes");

    assert!(
        validate_instance(&req_schema, &json!({ "action": "todo.add" })).is_err(),
        "missing required actor must fail"
    );
    assert!(
        validate_instance(
            &req_schema,
            &json!({
                "actor": { "kind": "agent", "id": 123 },
                "action": "todo.add"
            })
        )
        .is_err(),
        "wrong field type must fail"
    );
    assert!(
        validate_instance(
            &req_schema,
            &json!({
                "actor": { "kind": "agent", "id": "a-1" },
                "action": null
            })
        )
        .is_err(),
        "null required action must fail"
    );
    assert!(
        validate_instance(
            &req_schema,
            &json!({
                "actor": { "kind": "agent", "id": "a-1" },
                "action": "todo.add",
                "target": "/invalid key"
            })
        )
        .is_err(),
        "invalid SemanticKey pattern must fail"
    );

    let desc_schema = export_core_schema(CoreSchemaName::ActionDescriptor);
    let valid_desc = serde_json::to_value(ActionDescriptor::new(
        "todo.add",
        "Add Todo",
        "Adds a todo item",
        ActionRisk::Write,
        json!({ "type": "object" }),
    ))
    .unwrap();
    validate_instance(&desc_schema, &valid_desc).expect("valid descriptor passes");
    assert_eq!(valid_desc.get("audit"), Some(&json!(true)));
    let non_audited_desc = serde_json::to_value(
        ActionDescriptor::new(
            "todo.progress",
            "Push Progress",
            "Non-audited progress push",
            ActionRisk::Write,
            json!({ "type": "object" }),
        )
        .with_audit(false),
    )
    .unwrap();
    validate_instance(&desc_schema, &non_audited_desc).expect("non-audited descriptor passes");
    assert_eq!(non_audited_desc.get("audit"), Some(&json!(false)));

    let out_schema = export_core_schema(CoreSchemaName::ActionOutcome);
    let valid_out = serde_json::to_value(ActionOutcome {
        revision: Revision::new(1),
        output: json!({ "ok": true }),
    })
    .unwrap();
    validate_instance(&out_schema, &valid_out).expect("valid outcome passes");

    let manifest_schema = export_core_schema(CoreSchemaName::PluginManifest);
    let valid_manifest = serde_json::to_value(PluginManifest {
        plugin: PluginInfo {
            id: "org.example.video".into(),
            name: "Video Provider".into(),
            version: "1.0.0".into(),
            api: "^0.3".into(),
            license: "Apache-2.0".into(),
            entry: "plugin.wasm".into(),
            runtime: PluginRuntimeType::Wasm,
            targets: vec!["macos".into(), "linux".into()],
            description: None,
            author: None,
        },
        dependencies: vec![],
        capabilities: vec!["media.decode".into()],
        contributes: vec![],
    })
    .unwrap();
    validate_instance(&manifest_schema, &valid_manifest).expect("valid manifest passes");

    let mut bad_manifest = valid_manifest;
    bad_manifest
        .as_object_mut()
        .unwrap()
        .insert("extra_field".into(), json!("nope"));
    assert!(validate_instance(&manifest_schema, &bad_manifest).is_err());

    let a11y_tree = AccessibilityTree::from_semantic_tree(&tree);
    let a11y_snap = serde_json::to_value(A11ySnapshotDto::from(&a11y_tree)).unwrap();
    let a11y_snap_schema = export_core_schema(CoreSchemaName::A11ySnapshotDto);
    validate_instance(&a11y_snap_schema, &a11y_snap).expect("valid a11y snapshot passes");
    let mut bad_a11y_snap = a11y_snap;
    bad_a11y_snap
        .as_object_mut()
        .unwrap()
        .insert("extra".into(), json!(1));
    assert!(validate_instance(&a11y_snap_schema, &bad_a11y_snap).is_err());

    let a11y_update = AccessibilityTree::diff(None, &a11y_tree);
    let a11y_update_val = serde_json::to_value(A11yTreeUpdateDto::from(&a11y_update)).unwrap();
    let a11y_update_schema = export_core_schema(CoreSchemaName::A11yTreeUpdateDto);
    validate_instance(&a11y_update_schema, &a11y_update_val)
        .expect("valid a11y tree update passes");

    let a11y_req = serde_json::to_value(
        A11yActionRequestDto::by_key(
            SemanticKey::new("media.studio/player").unwrap(),
            A11yActionKind::SetValue,
        )
        .with_text("hello"),
    )
    .unwrap();
    let a11y_req_schema = export_core_schema(CoreSchemaName::A11yActionRequestDto);
    validate_instance(&a11y_req_schema, &a11y_req).expect("valid a11y action request passes");
    let mut bad_a11y_req = a11y_req;
    bad_a11y_req
        .as_object_mut()
        .unwrap()
        .insert("unknown".into(), json!(true));
    assert!(validate_instance(&a11y_req_schema, &bad_a11y_req).is_err());

    let custom_node = tree
        .get_by_key(&SemanticKey::new("media.studio/timeline").unwrap())
        .unwrap();
    let Some(SemanticPayload::Custom(custom_data)) = &custom_node.payload else {
        panic!("expected custom payload");
    };
    validate_custom_node_payload(custom_data).expect("valid custom payload passes");

    let mut invalid_custom = custom_data.clone();
    invalid_custom.payload = json!({ "fps": 0, "zoom": 1.0, "extra": true });
    assert!(validate_custom_node_payload(&invalid_custom).is_err());

    let desc_with_output = ActionDescriptor::new(
        "todo.add",
        "Add Todo",
        "Add item",
        ActionRisk::Write,
        json!({ "type": "object" }),
    )
    .with_output_schema(json!({
        "type": "object",
        "properties": { "id": { "type": "integer", "minimum": 1 } },
        "required": ["id"],
        "additionalProperties": false
    }));
    validate_action_output(&desc_with_output, &json!({ "id": 42 })).expect("valid output passes");
    assert!(validate_action_output(&desc_with_output, &json!({ "id": 0 })).is_err());
    assert!(validate_action_output(&desc_with_output, &json!({ "id": 1, "extra": true })).is_err());
}
