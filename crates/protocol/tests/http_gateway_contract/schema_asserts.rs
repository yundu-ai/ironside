use axum::http::{HeaderMap, StatusCode, header};
use ironside_protocol::http::MEDIA_TYPE_PROBLEM_JSON;
use ironside_protocol::schema::validate_instance;
use serde_json::{Value, json};

use super::parse_json;

/// Offline structural OpenAPI 3.1.0 Draft 2020-12 schema validating root document layout.
pub(super) fn offline_openapi_31_structure_schema() -> Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "type": "object",
        "required": ["openapi", "jsonSchemaDialect", "info", "paths", "components"],
        "properties": {
            "openapi": { "const": "3.1.0" },
            "jsonSchemaDialect": { "const": "https://json-schema.org/draft/2020-12/schema" },
            "info": {
                "type": "object",
                "required": ["title", "version"],
                "properties": {
                    "title": { "type": "string", "minLength": 1 },
                    "version": { "type": "string", "minLength": 1 }
                }
            },
            "paths": {
                "type": "object",
                "minProperties": 15,
                "additionalProperties": {
                    "type": "object",
                    "additionalProperties": {
                        "type": "object",
                        "required": ["operationId", "responses"],
                        "properties": {
                            "operationId": { "type": "string", "minLength": 1 },
                            "responses": {
                                "type": "object",
                                "minProperties": 1,
                                "additionalProperties": {
                                    "type": "object",
                                    "required": ["description"]
                                }
                            }
                        }
                    }
                }
            },
            "components": {
                "type": "object",
                "required": ["securitySchemes", "schemas"],
                "properties": {
                    "securitySchemes": { "type": "object", "minProperties": 1 },
                    "schemas": {
                        "type": "object",
                        "minProperties": 20,
                        "additionalProperties": { "type": "object" }
                    }
                }
            }
        }
    })
}

/// Resolves the OpenAPI 3.1.0 response schema for `(path, method, status, content_type)` and
/// validates `instance` against it using Draft 2020-12 with zero remote `$ref` fetching.
pub(super) fn validate_against_openapi_response(
    openapi_doc: &Value,
    path: &str,
    method: &str,
    status: StatusCode,
    content_type: &str,
    instance: &Value,
) {
    let status_str = status.as_u16().to_string();
    let raw_schema = openapi_doc["paths"][path][method]["responses"][&status_str]["content"]
        [content_type]["schema"]
        .clone();
    assert!(
        !raw_schema.is_null(),
        "OpenAPI missing schema for {method} {path} -> {status_str} ({content_type})"
    );
    let mut wrapped = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "components": {
            "schemas": openapi_doc["components"]["schemas"].clone()
        }
    });
    if let (Some(w_obj), Some(s_obj)) = (wrapped.as_object_mut(), raw_schema.as_object()) {
        for (k, v) in s_obj {
            w_obj.insert(k.clone(), v.clone());
        }
    }
    validate_instance(&wrapped, instance).unwrap_or_else(|err| {
        panic!("response for {method} {path} ({status_str}) failed OpenAPI Draft 2020-12 validation: {err}\nbody={instance}")
    });
}

pub(super) fn assert_problem_response(
    openapi_doc: &Value,
    route: Option<(&str, &str)>,
    expected: (StatusCode, &str, &str),
    resp: (StatusCode, &HeaderMap, &[u8]),
) -> Value {
    let (expected_status, expected_type, expected_code) = expected;
    let (status, headers, bytes) = resp;
    assert_eq!(status, expected_status);
    assert_eq!(
        headers
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some(MEDIA_TYPE_PROBLEM_JSON)
    );
    let body = parse_json(bytes);
    assert_eq!(body["type"].as_str(), Some(expected_type));
    assert_eq!(
        body["status"].as_u64(),
        Some(u64::from(expected_status.as_u16()))
    );
    assert_eq!(body["code"].as_str(), Some(expected_code));
    if let Some((p, m)) = route {
        validate_against_openapi_response(
            openapi_doc,
            p,
            m,
            expected_status,
            MEDIA_TYPE_PROBLEM_JSON,
            &body,
        );
    }
    body
}
