use ironside_protocol::jsonrpc::JsonRpcResponse;
use ironside_protocol::schema::SCHEMA_DRAFT_2020_12;
use serde_json::{Value, json};

fn ro_annotations() -> Value {
    json!({
        "readOnlyHint": true,
        "destructiveHint": false,
        "idempotentHint": true,
        "openWorldHint": false
    })
}

fn destructive_annotations() -> Value {
    json!({
        "readOnlyHint": false,
        "destructiveHint": true,
        "idempotentHint": false,
        "openWorldHint": false
    })
}

pub fn list_tools(id: Value) -> JsonRpcResponse {
    let tools = vec![
        json!({
            "name": "ironside_doctor",
            "description": "Inspect Ironside CLI/MCP versions, schema count, and local Debug Mode discovery status (offline safe).",
            "inputSchema": {
                "$schema": SCHEMA_DRAFT_2020_12,
                "type": "object",
                "properties": {
                    "response_format": { "type": "string", "enum": ["json", "markdown"] }
                },
                "additionalProperties": false
            },
            "annotations": ro_annotations()
        }),
        json!({
            "name": "ironside_list_schemas",
            "description": "List Ironside core JSON Schema Draft 2020-12 contract names with pagination.",
            "inputSchema": {
                "$schema": SCHEMA_DRAFT_2020_12,
                "type": "object",
                "properties": {
                    "offset": { "type": "integer", "minimum": 0 },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100 },
                    "response_format": { "type": "string", "enum": ["json", "markdown"] }
                },
                "additionalProperties": false
            },
            "annotations": ro_annotations()
        }),
        json!({
            "name": "ironside_get_schema",
            "description": "Fetch a specific Ironside core JSON Schema Draft 2020-12 document by name.",
            "inputSchema": {
                "$schema": SCHEMA_DRAFT_2020_12,
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "response_format": { "type": "string", "enum": ["json", "markdown"] }
                },
                "required": ["name"],
                "additionalProperties": false
            },
            "annotations": ro_annotations()
        }),
        json!({
            "name": "ironside_validate_schema",
            "description": "Validate a JSON instance offline against an Ironside core JSON Schema Draft 2020-12 contract.",
            "inputSchema": {
                "$schema": SCHEMA_DRAFT_2020_12,
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "instance": {}
                },
                "required": ["name", "instance"],
                "additionalProperties": false
            },
            "annotations": ro_annotations()
        }),
        json!({
            "name": "ironside_list_semantic_families",
            "description": "List the 8 standard Ironside Semantic Tree families and their roles.",
            "inputSchema": {
                "$schema": SCHEMA_DRAFT_2020_12,
                "type": "object",
                "properties": {
                    "offset": { "type": "integer", "minimum": 0 },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50 },
                    "response_format": { "type": "string", "enum": ["json", "markdown"] }
                },
                "additionalProperties": false
            },
            "annotations": ro_annotations()
        }),
        json!({
            "name": "ironside_summarize_trace",
            "description": "Summarize per-layer event counts and durations from a local `.ironside-trace` NDJSON file.",
            "inputSchema": {
                "$schema": SCHEMA_DRAFT_2020_12,
                "type": "object",
                "properties": {
                    "file": { "type": "string" },
                    "response_format": { "type": "string", "enum": ["json", "markdown"] }
                },
                "required": ["file"],
                "additionalProperties": false
            },
            "annotations": ro_annotations()
        }),
        json!({
            "name": "ironside_list_apps",
            "description": "Discover live local Debug Mode Ironside applications from the discovery registry.",
            "inputSchema": {
                "$schema": SCHEMA_DRAFT_2020_12,
                "type": "object",
                "properties": {
                    "prune": { "type": "boolean" },
                    "offset": { "type": "integer", "minimum": 0 },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100 },
                    "response_format": { "type": "string", "enum": ["json", "markdown"] }
                },
                "additionalProperties": false
            },
            "annotations": ro_annotations()
        }),
        json!({
            "name": "ironside_observe_tree",
            "description": "Observe the Semantic Tree of a live local Ironside app (summary, paginated subtree, or full).",
            "inputSchema": {
                "$schema": SCHEMA_DRAFT_2020_12,
                "type": "object",
                "properties": {
                    "pid": { "type": "integer", "minimum": 1 },
                    "endpoint": { "type": "string" },
                    "key": { "type": "string" },
                    "offset": { "type": "integer", "minimum": 0 },
                    "limit": { "type": "integer", "minimum": 1 },
                    "full": { "type": "boolean" },
                    "response_format": { "type": "string", "enum": ["json", "markdown"] }
                },
                "additionalProperties": false
            },
            "annotations": ro_annotations()
        }),
        json!({
            "name": "ironside_list_actions",
            "description": "List authorized Actions and Draft 2020-12 input schemas on a live local Ironside app.",
            "inputSchema": {
                "$schema": SCHEMA_DRAFT_2020_12,
                "type": "object",
                "properties": {
                    "pid": { "type": "integer", "minimum": 1 },
                    "endpoint": { "type": "string" },
                    "response_format": { "type": "string", "enum": ["json", "markdown"] }
                },
                "additionalProperties": false
            },
            "annotations": ro_annotations()
        }),
        json!({
            "name": "ironside_invoke_action",
            "description": "Invoke a typed Action on a live local Ironside app with optional target SemanticKey and expected Revision.",
            "inputSchema": {
                "$schema": SCHEMA_DRAFT_2020_12,
                "type": "object",
                "properties": {
                    "action": { "type": "string" },
                    "params": { "type": "object" },
                    "target": { "type": "string" },
                    "expected_revision": { "type": "integer", "minimum": 0 },
                    "pid": { "type": "integer", "minimum": 1 },
                    "endpoint": { "type": "string" }
                },
                "required": ["action"],
                "additionalProperties": false
            },
            "annotations": destructive_annotations()
        }),
        json!({
            "name": "ironside_replay_action_log",
            "description": "Read-only inspect and replay an Action Log NDJSON file up to an optional target Revision.",
            "inputSchema": {
                "$schema": SCHEMA_DRAFT_2020_12,
                "type": "object",
                "properties": {
                    "file": { "type": "string" },
                    "revision": { "type": "integer", "minimum": 0 },
                    "response_format": { "type": "string", "enum": ["json", "markdown"] }
                },
                "required": ["file"],
                "additionalProperties": false
            },
            "annotations": ro_annotations()
        }),
    ];
    let mut all_tools = tools;
    all_tools.extend(super::hardware_tools::hardware_tool_descriptors());
    JsonRpcResponse::ok(id, json!({ "tools": all_tools }))
}
