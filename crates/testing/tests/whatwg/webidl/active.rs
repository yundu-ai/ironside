use ironside_core::agent::{ActionDescriptor, ActionRisk};
use ironside_core::semantic::{CustomNodeData, SemanticRole};
use ironside_protocol::schema::{
    SCHEMA_DRAFT_2020_12, SchemaValidationError, ensure_draft_2020_12_schema_tag,
    export_core_schemas, validate_action_input_params, validate_action_output,
    validate_custom_node_payload, validate_instance, validate_meta_schema,
};
use serde_json::{Value, json};

// --- Active tests against shipped Ironside production contract APIs ---

#[test]
fn webidl_active_protocol_schema_export_and_meta_validation() {
    // All 22 shipped Ironside protocol contract schemas MUST conform to JSON Schema Draft 2020-12.
    let schemas = export_core_schemas();
    assert_eq!(schemas.len(), 22);
    for (name, mut schema) in schemas {
        ensure_draft_2020_12_schema_tag(&mut schema);
        assert_eq!(
            schema.get("$schema").and_then(Value::as_str),
            Some(SCHEMA_DRAFT_2020_12),
            "schema={name:?}"
        );
        validate_meta_schema(&schema)
            .unwrap_or_else(|err| panic!("meta-schema validation failed for {name:?}: {err}"));
    }

    // Table-driven primitive / range / nullable / required-member contract validation matrix.
    let contract = json!({
        "$schema": SCHEMA_DRAFT_2020_12,
        "type": "object",
        "required": ["enabled", "octet", "label"],
        "additionalProperties": false,
        "properties": {
            "enabled": { "type": "boolean" },
            "octet": { "type": "integer", "minimum": 0, "maximum": 255 },
            "label": { "type": "string", "minLength": 1 },
            "note": { "type": ["string", "null"] }
        }
    });
    validate_meta_schema(&contract).expect("contract schema must be valid Draft 2020-12");

    let cases: &[(Value, bool)] = &[
        (json!({"enabled": true, "octet": 0, "label": "ok"}), true),
        (
            json!({"enabled": false, "octet": 255, "label": "max", "note": null}),
            true,
        ),
        (
            json!({"enabled": true, "octet": 42, "label": "x", "note": "hi"}),
            true,
        ),
        (
            json!({"enabled": "true", "octet": 1, "label": "bad-bool"}),
            false,
        ),
        (
            json!({"enabled": true, "octet": -1, "label": "underflow"}),
            false,
        ),
        (
            json!({"enabled": true, "octet": 256, "label": "overflow"}),
            false,
        ),
        (
            json!({"enabled": true, "octet": 1.5, "label": "non-int"}),
            false,
        ),
        (json!({"enabled": true, "octet": 1, "label": ""}), false),
        (json!({"enabled": true, "octet": 1}), false),
        (
            json!({"enabled": true, "octet": 1, "label": "x", "extra": 1}),
            false,
        ),
    ];

    for (instance, expected_ok) in cases {
        let res = validate_instance(&contract, instance);
        assert_eq!(res.is_ok(), *expected_ok, "instance={instance} res={res:?}");
    }
}

#[test]
fn webidl_active_action_and_custom_node_contract_validation() {
    let mut descriptor = ActionDescriptor::new(
        "item.update",
        "Update Item",
        "Updates an item with typed schema contract",
        ActionRisk::Write,
        json!({
            "type": "object",
            "required": ["id"],
            "properties": {
                "id": { "type": "integer", "minimum": 1 },
                "title": { "type": ["string", "null"] }
            }
        }),
    );
    descriptor.output_schema = Some(json!({
        "type": "object",
        "required": ["updated"],
        "properties": { "updated": { "type": "boolean" } }
    }));

    assert!(validate_action_input_params(&descriptor, &json!({"id": 7, "title": null})).is_ok());
    assert!(matches!(
        validate_action_input_params(&descriptor, &json!({"id": 0})),
        Err(SchemaValidationError::ValidationFailed(_))
    ));
    assert!(validate_action_output(&descriptor, &json!({"updated": true})).is_ok());
    assert!(matches!(
        validate_action_output(&descriptor, &json!({"updated": "yes"})),
        Err(SchemaValidationError::ValidationFailed(_))
    ));

    // CustomNodeData schema enforcement + SemanticRole enum serialization roundtrip.
    let valid_custom = CustomNodeData {
        kind: "chart.sparkline".into(),
        schema_uri: None,
        schema: Some(json!({
            "$schema": SCHEMA_DRAFT_2020_12,
            "type": "object",
            "required": ["points"],
            "properties": { "points": { "type": "array", "items": { "type": "number" } } }
        })),
        payload: json!({"points": [1.0, 2.5, 3.0]}),
    };
    assert!(validate_custom_node_payload(&valid_custom).is_ok());

    let invalid_custom = CustomNodeData {
        payload: json!({"points": ["not-a-number"]}),
        ..valid_custom
    };
    assert!(matches!(
        validate_custom_node_payload(&invalid_custom),
        Err(SchemaValidationError::ValidationFailed(_))
    ));

    for role in [
        SemanticRole::Button,
        SemanticRole::TextInput,
        SemanticRole::Dialog,
        SemanticRole::Nav,
    ] {
        let encoded = serde_json::to_value(role).expect("serialize SemanticRole");
        let decoded: SemanticRole =
            serde_json::from_value(encoded).expect("deserialize SemanticRole");
        assert_eq!(decoded, role);
    }
}
