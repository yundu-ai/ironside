use std::collections::HashSet;

use ironside_core::agent::{Revision, SubtreeQuery};
use ironside_core::semantic::SemanticKey;
use ironside_kernel::{KernelChangeEvent, KernelHandle};
use serde_json::{Value, json};

use crate::jsonrpc::{
    ERR_INTERNAL_ERROR, ERR_INVALID_PARAMS, ERR_TARGET_NOT_FOUND, JsonRpcNotification,
    JsonRpcResponse,
};

use super::tools::map_action_error_response;

pub const URI_SEMANTIC_SUMMARY: &str = "ironside://semantic/summary";
pub const URI_SEMANTIC_TREE: &str = "ironside://semantic/tree";
pub const URI_APPROVALS_PENDING: &str = "ironside://approvals/pending";
pub const URI_ACTION_LOG_NDJSON: &str = "ironside://action-log/ndjson";
const URI_NODE_PREFIX: &str = "ironside://semantic/node/";
const URI_CATCH_UP_PREFIX: &str = "ironside://semantic/catch-up/";

/// Normalizes a concrete MCP resource URI to a fixed low-cardinality template string.
pub(super) fn normalize_resource_template(uri: Option<&str>) -> &'static str {
    let Some(uri) = uri else {
        return "<missing>";
    };
    match uri {
        URI_SEMANTIC_SUMMARY => URI_SEMANTIC_SUMMARY,
        URI_SEMANTIC_TREE => URI_SEMANTIC_TREE,
        URI_APPROVALS_PENDING => URI_APPROVALS_PENDING,
        URI_ACTION_LOG_NDJSON => URI_ACTION_LOG_NDJSON,
        _ if uri.starts_with(URI_NODE_PREFIX) => "ironside://semantic/node/{semantic_key}",
        _ if uri.starts_with(URI_CATCH_UP_PREFIX) => "ironside://semantic/catch-up/{last_revision}",
        _ => "<unknown>",
    }
}

pub(super) fn list_resources(id: Value) -> JsonRpcResponse {
    let entries = [
        (
            URI_SEMANTIC_SUMMARY,
            "Semantic Tree Summary",
            "Low-overhead summary view of the current Semantic Tree",
            "application/json",
        ),
        (
            URI_SEMANTIC_TREE,
            "Semantic Tree Full Snapshot",
            "Complete Semantic Tree snapshot at the current Revision",
            "application/json",
        ),
        (
            URI_APPROVALS_PENDING,
            "Pending Approvals",
            "High-risk Actions awaiting human approval",
            "application/json",
        ),
        (
            URI_ACTION_LOG_NDJSON,
            "Action Log (NDJSON)",
            "Deterministic audit log in standard NDJSON format",
            "application/x-ndjson",
        ),
    ];
    let resources: Vec<Value> = entries
        .into_iter()
        .map(|(uri, name, description, mime)| {
            json!({ "uri": uri, "name": name, "description": description, "mimeType": mime })
        })
        .collect();
    JsonRpcResponse::ok(id, json!({ "resources": resources }))
}

pub(super) fn list_resource_templates(id: Value) -> JsonRpcResponse {
    JsonRpcResponse::ok(
        id,
        json!({
            "resourceTemplates": [
                {
                    "uriTemplate": "ironside://semantic/node/{semantic_key}",
                    "name": "Semantic Subtree by SemanticKey",
                    "description": "Query a localized subtree rooted at the specified SemanticKey",
                    "mimeType": "application/json"
                },
                {
                    "uriTemplate": "ironside://semantic/catch-up/{last_revision}",
                    "name": "RFC 6902 Revision Catch-up",
                    "description": "Fetch incremental RFC 6902 JSON Patches since last_revision",
                    "mimeType": "application/json"
                }
            ]
        }),
    )
}

pub(super) fn read_resource(kernel: &KernelHandle, id: Value, params: &Value) -> JsonRpcResponse {
    let Some(uri) = params.get("uri").and_then(Value::as_str) else {
        return JsonRpcResponse::err(
            id,
            ERR_INVALID_PARAMS,
            "resources/read requires string `uri`",
            None,
        );
    };

    match uri {
        URI_SEMANTIC_SUMMARY => {
            resource_json_response(id, uri, &kernel.observe_summary(None).wait())
        }
        URI_SEMANTIC_TREE => {
            resource_json_response(id, uri, &kernel.snapshot().wait().semantic_tree)
        }
        URI_APPROVALS_PENDING => {
            resource_json_response(id, uri, &kernel.snapshot().wait().pending_approvals)
        }
        URI_ACTION_LOG_NDJSON => match kernel.export_action_log_ndjson().wait() {
            Ok(ndjson) => resource_text_response(id, uri, "application/x-ndjson", ndjson),
            Err(err) => JsonRpcResponse::err(id, ERR_INTERNAL_ERROR, err.to_string(), None),
        },
        _ if uri.starts_with(URI_NODE_PREFIX) => {
            let raw_key = &uri[URI_NODE_PREFIX.len()..];
            let key = match SemanticKey::new(raw_key) {
                Ok(k) => k,
                Err(err) => {
                    return JsonRpcResponse::err(id, ERR_INVALID_PARAMS, err.to_string(), None);
                }
            };
            let query = SubtreeQuery {
                root_key: Some(key),
                ..SubtreeQuery::default()
            };
            match kernel.query_subtree(query).wait() {
                Ok(subtree) => resource_json_response(id, uri, &subtree),
                Err(err) => map_action_error_response(id, err),
            }
        }
        _ if uri.starts_with(URI_CATCH_UP_PREFIX) => {
            let raw_rev = &uri[URI_CATCH_UP_PREFIX.len()..];
            let Ok(rev_num) = raw_rev.parse::<u64>() else {
                return JsonRpcResponse::err(
                    id,
                    ERR_INVALID_PARAMS,
                    format!("invalid revision `{raw_rev}` in catch-up URI"),
                    None,
                );
            };
            match kernel.catch_up_since(Revision::new(rev_num)).wait() {
                Ok(catch_up) => resource_json_response(id, uri, &catch_up),
                Err(err) => JsonRpcResponse::err(id, ERR_INTERNAL_ERROR, err.to_string(), None),
            }
        }
        _ => JsonRpcResponse::err(
            id,
            ERR_TARGET_NOT_FOUND,
            format!("unknown MCP resource URI `{uri}`"),
            None,
        ),
    }
}

pub(super) fn notifications_for_change(
    subscribed_uris: &HashSet<String>,
    event: &KernelChangeEvent,
) -> Vec<JsonRpcNotification> {
    subscribed_uris
        .iter()
        .filter(|uri| {
            matches!(
                uri.as_str(),
                URI_SEMANTIC_SUMMARY
                    | URI_SEMANTIC_TREE
                    | URI_APPROVALS_PENDING
                    | URI_ACTION_LOG_NDJSON
            ) || uri.starts_with(URI_NODE_PREFIX)
        })
        .map(|uri| {
            JsonRpcNotification::new(
                "notifications/resources/updated",
                Some(json!({
                    "uri": uri,
                    "_meta": {
                        "revision": event.revision,
                        "pending_approvals": event.pending_approvals,
                        "patch": event.patch,
                    }
                })),
            )
        })
        .collect()
}

fn resource_text_response(id: Value, uri: &str, mime: &str, text: String) -> JsonRpcResponse {
    JsonRpcResponse::ok(
        id,
        json!({ "contents": [{ "uri": uri, "mimeType": mime, "text": text }] }),
    )
}

fn resource_json_response<T: serde::Serialize>(
    id: Value,
    uri: &str,
    payload: &T,
) -> JsonRpcResponse {
    match serde_json::to_string(payload) {
        Ok(text) => resource_text_response(id, uri, "application/json", text),
        Err(err) => JsonRpcResponse::err(id, ERR_INTERNAL_ERROR, err.to_string(), None),
    }
}
