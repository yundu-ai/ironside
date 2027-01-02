use std::fs;
use std::path::Path;

use ironside_core::agent::ActionLogOutcome;
use ironside_devtools::cli_commands::registry_for;
use ironside_devtools::{read_trace_ndjson_file, summarize_trace};
use ironside_kernel::parse_action_log_ndjson;
use ironside_protocol::jsonrpc::{ERR_INVALID_PARAMS, ERR_METHOD_NOT_FOUND, JsonRpcResponse};
use ironside_protocol::mcp::{MCP_PROTOCOL_VERSION, MCP_SUPPORTED_VERSIONS, META_PROTOCOL_VERSION};
use ironside_protocol::schema::{
    SCHEMA_DRAFT_2020_12, export_core_schema, export_core_schemas, validate_instance,
};
use serde_json::{Value, json};

use crate::commands::apps::resolve_endpoint;
use crate::commands::kernel::send_mcp_rpc;
use crate::commands::schema::{canonical_schema_name, parse_schema_name};

use super::DevMcpServer;
use super::resources::semantic_families_catalog;

fn format_tool_ok(id: Value, structured: Value, markdown: String, args: &Value) -> JsonRpcResponse {
    let want_md = args.get("response_format").and_then(Value::as_str) == Some("markdown");
    let text = if want_md {
        markdown
    } else {
        serde_json::to_string(&structured).unwrap_or_default()
    };
    JsonRpcResponse::ok(
        id,
        json!({
            "content": [{ "type": "text", "text": text }],
            "structuredContent": structured,
            "isError": false
        }),
    )
}

fn paginate<T: Clone>(items: &[T], args: &Value, default_limit: usize) -> (Vec<T>, Value) {
    let total = items.len();
    let offset = args.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .map(|v| v as usize)
        .unwrap_or(default_limit)
        .max(1);
    let page: Vec<T> = items.iter().skip(offset).take(limit).cloned().collect();
    let next_offset = offset + page.len();
    let has_more = next_offset < total;
    let meta = json!({
        "total": total,
        "count": page.len(),
        "offset": offset,
        "has_more": has_more,
        "next_offset": if has_more { json!(next_offset) } else { Value::Null },
    });
    (page, meta)
}

pub fn call_tool(server: &DevMcpServer, id: Value, params: &Value) -> JsonRpcResponse {
    let Some(name) = params.get("name").and_then(Value::as_str) else {
        return JsonRpcResponse::err(id, ERR_INVALID_PARAMS, "tools/call requires `name`", None);
    };
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    if let Some(resp) = super::hardware_tools::try_call_hardware_tool(name, id.clone(), &args) {
        return resp;
    }

    match name {
        "ironside_doctor" => {
            let reg = registry_for(server.discovery_dir.clone());
            let apps = reg.list().unwrap_or_default();
            let schemas = export_core_schemas();
            let data = json!({
                "status": "ok",
                "binary": "is",
                "cli_version": env!("CARGO_PKG_VERSION"),
                "mcp_protocol_version": MCP_PROTOCOL_VERSION,
                "mcp_supported_versions": MCP_SUPPORTED_VERSIONS,
                "schema_draft": SCHEMA_DRAFT_2020_12,
                "core_schema_count": schemas.len(),
                "live_app_count": apps.len(),
            });
            let md = format!(
                "# Ironside Doctor\n- Status: ok\n- MCP: `{MCP_PROTOCOL_VERSION}`\n- Core Schemas: {}\n- Live Apps: {}\n",
                schemas.len(),
                apps.len()
            );
            format_tool_ok(id, data, md, &args)
        }
        "ironside_list_schemas" => {
            let all: Vec<String> = export_core_schemas()
                .keys()
                .map(|k| canonical_schema_name(*k).to_string())
                .collect();
            let (items, mut page_meta) = paginate(&all, &args, 20);
            page_meta["draft"] = json!(SCHEMA_DRAFT_2020_12);
            page_meta["items"] = json!(items);
            let md = format!(
                "# Core JSON Schemas ({} / {})\n{}",
                items.len(),
                all.len(),
                items
                    .iter()
                    .map(|s| format!("- `{s}`"))
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            format_tool_ok(id, page_meta, md, &args)
        }
        "ironside_get_schema" => {
            let Some(raw) = args.get("name").and_then(Value::as_str) else {
                return JsonRpcResponse::err(id, ERR_INVALID_PARAMS, "missing `name`", None);
            };
            let Some(schema_id) = parse_schema_name(raw) else {
                return JsonRpcResponse::err(
                    id,
                    ERR_INVALID_PARAMS,
                    format!("unknown core schema `{raw}`"),
                    None,
                );
            };
            let canonical = canonical_schema_name(schema_id);
            let schema = export_core_schema(schema_id);
            let data = json!({ "name": canonical, "schema": schema });
            let md = format!(
                "# Schema `{canonical}`\n```json\n{}\n```",
                serde_json::to_string_pretty(&data["schema"]).unwrap()
            );
            format_tool_ok(id, data, md, &args)
        }
        "ironside_validate_schema" => {
            let Some(raw) = args.get("name").and_then(Value::as_str) else {
                return JsonRpcResponse::err(id, ERR_INVALID_PARAMS, "missing `name`", None);
            };
            let Some(instance) = args.get("instance") else {
                return JsonRpcResponse::err(id, ERR_INVALID_PARAMS, "missing `instance`", None);
            };
            let Some(schema_id) = parse_schema_name(raw) else {
                return JsonRpcResponse::err(
                    id,
                    ERR_INVALID_PARAMS,
                    format!("unknown core schema `{raw}`"),
                    None,
                );
            };
            let canonical = canonical_schema_name(schema_id);
            let schema = export_core_schema(schema_id);
            let (valid, error) = match validate_instance(&schema, instance) {
                Ok(()) => (true, Value::Null),
                Err(err) => (false, Value::String(err.to_string())),
            };
            let data = json!({ "name": canonical, "valid": valid, "error": error });
            let md = format!("Validation for `{canonical}`: valid={valid}");
            format_tool_ok(id, data, md, &args)
        }
        "ironside_list_semantic_families" => {
            let all = semantic_families_catalog();
            let (items, mut page_meta) = paginate(&all, &args, 20);
            page_meta["items"] = json!(items);
            let md = items
                .iter()
                .map(|f| {
                    format!(
                        "- **{}**: {}",
                        f["family"].as_str().unwrap_or(""),
                        f["purpose"].as_str().unwrap_or("")
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            format_tool_ok(id, page_meta, md, &args)
        }
        "ironside_summarize_trace" => {
            let Some(file) = args.get("file").and_then(Value::as_str) else {
                return JsonRpcResponse::err(id, ERR_INVALID_PARAMS, "missing `file`", None);
            };
            let records = match read_trace_ndjson_file(Path::new(file)) {
                Ok(r) => r,
                Err(err) => {
                    return JsonRpcResponse::err(
                        id,
                        ERR_INVALID_PARAMS,
                        format!("failed to read trace `{file}`: {err}"),
                        None,
                    );
                }
            };
            let summary = summarize_trace(&records);
            let layers: Vec<Value> = summary
                .iter()
                .map(|row| {
                    json!({
                        "layer": row.layer,
                        "count": row.event_count,
                        "timed_count": row.timed_count,
                        "total_duration_us": row.total_duration_us,
                        "max_duration_us": row.max_duration_us,
                    })
                })
                .collect();
            let data = json!({ "file": file, "event_count": records.len(), "layers": layers });
            let md = format!("# Trace Summary `{file}`\nTotal events: {}", records.len());
            format_tool_ok(id, data, md, &args)
        }
        "ironside_list_apps" => {
            let reg = registry_for(server.discovery_dir.clone());
            if args.get("prune").and_then(Value::as_bool).unwrap_or(false) {
                let _ = reg.prune_stale();
            }
            let entries = reg.list().unwrap_or_default();
            let (items, mut page_meta) = paginate(&entries, &args, 20);
            page_meta["items"] = json!(items);
            let md = format!("Discovered {} live Ironside app(s).", entries.len());
            format_tool_ok(id, page_meta, md, &args)
        }
        "ironside_observe_tree" => {
            let pid = args
                .get("pid")
                .and_then(Value::as_u64)
                .map(|v| v as u32)
                .or(server.default_pid);
            let endpoint = args
                .get("endpoint")
                .and_then(Value::as_str)
                .map(ToString::to_string)
                .or_else(|| server.default_endpoint.clone());
            let Ok((ep, _)) = resolve_endpoint(pid, endpoint, server.discovery_dir.clone()) else {
                return JsonRpcResponse::err(
                    id,
                    ERR_INVALID_PARAMS,
                    "no live Debug Mode app found; pass `pid` or `endpoint`",
                    None,
                );
            };
            let uri = if let Some(key) = args.get("key").and_then(Value::as_str) {
                let off = args.get("offset").and_then(Value::as_u64).unwrap_or(0);
                match args.get("limit").and_then(Value::as_u64) {
                    Some(lim) => format!("ironside://semantic/node/{key}?offset={off}&limit={lim}"),
                    None => format!("ironside://semantic/node/{key}?offset={off}"),
                }
            } else if args.get("full").and_then(Value::as_bool).unwrap_or(false) {
                "ironside://semantic/tree".to_string()
            } else {
                "ironside://semantic/summary".to_string()
            };
            match send_mcp_rpc(&ep, "resources/read", json!({ "uri": uri })) {
                Ok(resp) => {
                    let obs = resp["result"]["contents"][0]["text"]
                        .as_str()
                        .and_then(|t| serde_json::from_str::<Value>(t).ok())
                        .unwrap_or_else(|| resp["result"].clone());
                    let data = json!({ "endpoint": ep, "uri": uri, "observation": obs });
                    format_tool_ok(
                        id,
                        data.clone(),
                        format!("Observed `{uri}` on `{ep}`."),
                        &args,
                    )
                }
                Err(err) => JsonRpcResponse::err(id, ERR_INVALID_PARAMS, err, None),
            }
        }
        "ironside_list_actions" => {
            let pid = args
                .get("pid")
                .and_then(Value::as_u64)
                .map(|v| v as u32)
                .or(server.default_pid);
            let endpoint = args
                .get("endpoint")
                .and_then(Value::as_str)
                .map(ToString::to_string)
                .or_else(|| server.default_endpoint.clone());
            let Ok((ep, _)) = resolve_endpoint(pid, endpoint, server.discovery_dir.clone()) else {
                return JsonRpcResponse::err(
                    id,
                    ERR_INVALID_PARAMS,
                    "no live Debug Mode app found; pass `pid` or `endpoint`",
                    None,
                );
            };
            match send_mcp_rpc(&ep, "tools/list", json!({})) {
                Ok(resp) => {
                    let tools = resp["result"]["tools"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                    let data = json!({ "endpoint": ep, "count": tools.len(), "actions": tools });
                    format_tool_ok(
                        id,
                        data,
                        format!("Found {} authorized action(s).", tools.len()),
                        &args,
                    )
                }
                Err(err) => JsonRpcResponse::err(id, ERR_INVALID_PARAMS, err, None),
            }
        }
        "ironside_invoke_action" => {
            let Some(action) = args.get("action").and_then(Value::as_str) else {
                return JsonRpcResponse::err(id, ERR_INVALID_PARAMS, "missing `action`", None);
            };
            let pid = args
                .get("pid")
                .and_then(Value::as_u64)
                .map(|v| v as u32)
                .or(server.default_pid);
            let endpoint = args
                .get("endpoint")
                .and_then(Value::as_str)
                .map(ToString::to_string)
                .or_else(|| server.default_endpoint.clone());
            let Ok((ep, _)) = resolve_endpoint(pid, endpoint, server.discovery_dir.clone()) else {
                return JsonRpcResponse::err(
                    id,
                    ERR_INVALID_PARAMS,
                    "no live Debug Mode app found; pass `pid` or `endpoint`",
                    None,
                );
            };
            let mut meta = json!({ META_PROTOCOL_VERSION: MCP_PROTOCOL_VERSION });
            if let Some(t) = args.get("target").and_then(Value::as_str) {
                meta["target"] = json!(t);
            }
            if let Some(rev) = args.get("expected_revision").and_then(Value::as_u64) {
                meta["expected_revision"] = json!(rev);
            }
            let call_params = args.get("params").cloned().unwrap_or_else(|| json!({}));
            match send_mcp_rpc(
                &ep,
                "tools/call",
                json!({ "name": action, "arguments": call_params, "_meta": meta }),
            ) {
                Ok(resp) => {
                    if let Some(err) = resp.get("error") {
                        return JsonRpcResponse::err(
                            id,
                            err["code"].as_i64().unwrap_or(ERR_INVALID_PARAMS),
                            err["message"].as_str().unwrap_or("action error"),
                            err.get("data").cloned(),
                        );
                    }
                    let outcome = resp["result"]
                        .get("structuredContent")
                        .cloned()
                        .unwrap_or_else(|| resp["result"].clone());
                    let data = json!({ "endpoint": ep, "action": action, "outcome": outcome });
                    format_tool_ok(id, data, format!("Invoked `{action}`."), &args)
                }
                Err(err) => JsonRpcResponse::err(id, ERR_INVALID_PARAMS, err, None),
            }
        }
        "ironside_replay_action_log" => {
            let Some(file) = args.get("file").and_then(Value::as_str) else {
                return JsonRpcResponse::err(id, ERR_INVALID_PARAMS, "missing `file`", None);
            };
            let raw = match fs::read_to_string(file) {
                Ok(c) => c,
                Err(err) => {
                    return JsonRpcResponse::err(
                        id,
                        ERR_INVALID_PARAMS,
                        format!("failed to read `{file}`: {err}"),
                        None,
                    );
                }
            };
            let entries = match parse_action_log_ndjson(&raw) {
                Ok(e) => e,
                Err(err) => return JsonRpcResponse::err(id, ERR_INVALID_PARAMS, err, None),
            };
            let max_rev = args.get("revision").and_then(Value::as_u64);
            let filtered: Vec<_> = match max_rev {
                Some(r) => entries
                    .into_iter()
                    .filter(|e| e.revision_after.value() <= r)
                    .collect(),
                None => entries,
            };
            let applied = filtered
                .iter()
                .filter(|e| matches!(e.outcome, ActionLogOutcome::Applied { .. }))
                .count();
            let last_rev = filtered
                .last()
                .map(|e| e.revision_after.value())
                .unwrap_or(0);
            let data = json!({
                "file": file,
                "entry_count": filtered.len(),
                "applied_count": applied,
                "final_revision": last_rev,
                "entries": filtered,
            });
            format_tool_ok(
                id,
                data,
                format!("Replayed {} entries (final_revision={last_rev}).", applied),
                &args,
            )
        }
        other => JsonRpcResponse::err(
            id,
            ERR_METHOD_NOT_FOUND,
            format!("unknown tool `{other}`"),
            None,
        ),
    }
}
