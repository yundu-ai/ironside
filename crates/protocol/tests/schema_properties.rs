//! Property tests proving exact equivalence between Rust `SemanticKey` validation and
//! exported JSON Schema Draft 2020-12 contracts, plus schema validator determinism.

use ironside_core::agent::{ActionDescriptor, ActionRisk};
use ironside_core::semantic::SemanticKey;
use ironside_protocol::schema::{
    CoreSchemaName, export_core_schema, validate_action_input_params, validate_action_output,
    validate_instance,
};
use proptest::prelude::*;
use serde_json::json;

fn candidate_key_string() -> impl Strategy<Value = String> {
    prop_oneof![
        // Known tricky boundary inputs
        Just(String::new()),
        Just(".".to_string()),
        Just("..".to_string()),
        Just("...".to_string()),
        Just("....".to_string()),
        Just(".a".to_string()),
        Just("a.".to_string()),
        Just("..a".to_string()),
        Just("a..".to_string()),
        Just("a/./b".to_string()),
        Just("a/../b".to_string()),
        Just("a/.../b".to_string()),
        Just("/a".to_string()),
        Just("a/".to_string()),
        Just("a//b".to_string()),
        // Random strings over path/punctuation/ASCII/Unicode alphabet
        "[A-Za-z0-9._:/ -]{0,20}",
        "(\\.{0,4}|[a-z0-9_:-]{1,3})(/(\\.{0,4}|[a-z0-9_:-]{1,3})){0,4}",
        ".{0,16}",
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Exact contract equivalence: exported Draft 2020-12 `SemanticKey` JSON Schema must accept
    /// a string if and only if `SemanticKey::new` accepts it.
    #[test]
    fn prop_semantic_key_json_schema_matches_rust_validator_exactly(raw in candidate_key_string()) {
        let tree_schema = export_core_schema(CoreSchemaName::SemanticSummary);
        let key_schema = tree_schema
            .pointer("/$defs/SemanticKey")
            .expect("SemanticSummary schema embeds SemanticKey $def");

        let rust_ok = SemanticKey::new(&raw).is_ok();
        let schema_ok = validate_instance(key_schema, &json!(raw)).is_ok();
        prop_assert_eq!(
            schema_ok,
            rust_ok,
            "mismatch for raw key {:?}: schema_ok={}, rust_ok={}",
            raw,
            schema_ok,
            rust_ok
        );
    }

    /// Repeated schema validation over arbitrary payloads is strictly deterministic.
    #[test]
    fn prop_action_schema_validation_is_deterministic(
        id in -10i64..20,
        title in ".{0,12}",
        extra in any::<bool>(),
    ) {
        let desc = ActionDescriptor::new(
            "items.update",
            "Update Item",
            "Update item title",
            ActionRisk::Write,
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "integer", "minimum": 1 },
                    "title": { "type": "string", "minLength": 1, "maxLength": 8 }
                },
                "required": ["id", "title"],
                "additionalProperties": false
            }),
        )
        .with_output_schema(json!({
            "type": "object",
            "properties": { "ok": { "type": "boolean" } },
            "required": ["ok"],
            "additionalProperties": false
        }));

        let payload = if extra {
            json!({ "id": id, "title": title, "unexpected": true })
        } else {
            json!({ "id": id, "title": title })
        };

        let expected_ok = !extra && id >= 1 && !title.is_empty() && title.chars().count() <= 8;
        let first = validate_action_input_params(&desc, &payload).is_ok();
        let second = validate_action_input_params(&desc, &payload).is_ok();
        prop_assert_eq!(first, expected_ok);
        prop_assert_eq!(second, expected_ok);

        let good_out = json!({ "ok": true });
        let bad_out = json!({ "ok": "nope" });
        prop_assert!(validate_action_output(&desc, &good_out).is_ok());
        prop_assert!(validate_action_output(&desc, &bad_out).is_err());
    }
}
