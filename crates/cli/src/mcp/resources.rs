use ironside_protocol::jsonrpc::{ERR_INVALID_PARAMS, ERR_TARGET_NOT_FOUND, JsonRpcResponse};
use ironside_protocol::schema::{SCHEMA_DRAFT_2020_12, export_core_schema, export_core_schemas};
use serde_json::{Value, json};

use crate::commands::schema::{canonical_schema_name, parse_schema_name};

pub fn semantic_families_catalog() -> Vec<Value> {
    vec![
        json!({ "family": "Structure", "roles": ["region", "section", "group", "list", "list_item"], "purpose": "Hierarchical landmarks and layout-independent grouping" }),
        json!({ "family": "TextAndDocument", "roles": ["heading", "text", "paragraph", "code"], "purpose": "Readable text, headings, and structured document blocks" }),
        json!({ "family": "ActionAndInput", "roles": ["button", "text_input", "checkbox", "switch", "select", "slider"], "purpose": "Interactive triggers and editable form controls" }),
        json!({ "family": "CollectionAndData", "roles": ["table", "row", "cell", "tree", "tree_item"], "purpose": "Tabular datasets, virtual lists, and hierarchical trees" }),
        json!({ "family": "NavigationAndOverlay", "roles": ["navigation", "tab_list", "tab", "dialog", "menu", "tooltip"], "purpose": "Routing chrome, tabs, menus, and modal overlays" }),
        json!({ "family": "StatusAndFeedback", "roles": ["status", "alert", "progress", "badge"], "purpose": "Live announcements, progress indicators, and validation feedback" }),
        json!({ "family": "MediaAndVector", "roles": ["image", "vector_graphic", "audio", "video"], "purpose": "Structured VectorGraphic and MediaTrack-equipped media nodes" }),
        json!({ "family": "Custom", "roles": ["custom"], "purpose": "Domain-specific nodes validated by JSON Schema Draft 2020-12" }),
    ]
}

pub fn list_resources(id: Value) -> JsonRpcResponse {
    JsonRpcResponse::ok(
        id,
        json!({
            "resources": [
                {
                    "uri": "ironside://schemas",
                    "name": "Ironside Core JSON Schemas",
                    "description": "Catalog of all Ironside JSON Schema Draft 2020-12 contracts",
                    "mimeType": "application/json"
                },
                {
                    "uri": "ironside://semantic-families",
                    "name": "Ironside Semantic Families",
                    "description": "The 8 standard Semantic Tree families and roles",
                    "mimeType": "application/json"
                }
            ]
        }),
    )
}

pub fn read_resource(id: Value, params: &Value) -> JsonRpcResponse {
    let Some(uri) = params.get("uri").and_then(Value::as_str) else {
        return JsonRpcResponse::err(
            id,
            ERR_INVALID_PARAMS,
            "resources/read requires `uri`",
            None,
        );
    };
    if uri == "ironside://schemas" {
        let names: Vec<&'static str> = export_core_schemas()
            .keys()
            .map(|k| canonical_schema_name(*k))
            .collect();
        let payload = json!({
            "draft": SCHEMA_DRAFT_2020_12,
            "count": names.len(),
            "schemas": names,
        });
        return JsonRpcResponse::ok(
            id,
            json!({
                "contents": [{
                    "uri": uri,
                    "mimeType": "application/json",
                    "text": serde_json::to_string_pretty(&payload).unwrap()
                }]
            }),
        );
    }
    if uri == "ironside://semantic-families" {
        let families = semantic_families_catalog();
        let payload = json!({ "count": families.len(), "families": families });
        return JsonRpcResponse::ok(
            id,
            json!({
                "contents": [{
                    "uri": uri,
                    "mimeType": "application/json",
                    "text": serde_json::to_string_pretty(&payload).unwrap()
                }]
            }),
        );
    }
    if let Some(name) = uri.strip_prefix("ironside://schema/")
        && let Some(schema_id) = parse_schema_name(name)
    {
        let schema = export_core_schema(schema_id);
        return JsonRpcResponse::ok(
            id,
            json!({
                "contents": [{
                    "uri": uri,
                    "mimeType": "application/schema+json",
                    "text": serde_json::to_string_pretty(&schema).unwrap()
                }]
            }),
        );
    }
    JsonRpcResponse::err(
        id,
        ERR_TARGET_NOT_FOUND,
        format!("unknown resource URI `{uri}`"),
        None,
    )
}
