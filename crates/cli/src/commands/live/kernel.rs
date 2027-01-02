use std::io::Write;
use std::path::PathBuf;

use ironside_devtools::send_raw_jsonrpc_to_endpoint;
use ironside_protocol::cli::{
    EXIT_APPROVAL_PENDING, EXIT_CONFLICT, EXIT_INTERNAL, EXIT_PERMISSION_DENIED,
    EXIT_USAGE_OR_CONTRACT,
};
use ironside_protocol::jsonrpc::{
    ERR_APPROVAL_ERROR, ERR_INVALID_PARAMS, ERR_LEASE_CONFLICT, ERR_METHOD_NOT_FOUND,
    ERR_PERMISSION_DENIED, ERR_REVISION_CONFLICT, ERR_SCHEMA_VALIDATION, ERR_TARGET_NOT_FOUND,
};
use ironside_protocol::mcp::{MCP_PROTOCOL_VERSION, META_PROTOCOL_VERSION};
use ironside_protocol::schema::validate_instance;
use serde_json::{Value, json};

use crate::cli::output::IoContext;
use crate::commands::apps::resolve_endpoint;

pub fn map_jsonrpc_error_exit(code: i64) -> (u8, &'static str, Option<&'static str>) {
    match code {
        ERR_PERMISSION_DENIED => (
            EXIT_PERMISSION_DENIED,
            "permission_denied",
            Some("Check CapabilityPolicy or Actor permissions on the target app."),
        ),
        ERR_REVISION_CONFLICT | ERR_LEASE_CONFLICT => (
            EXIT_CONFLICT,
            "conflict",
            Some("Run `is --json observe` to fetch the latest Revision before retrying."),
        ),
        ERR_INVALID_PARAMS
        | ERR_METHOD_NOT_FOUND
        | ERR_TARGET_NOT_FOUND
        | ERR_SCHEMA_VALIDATION
        | ERR_APPROVAL_ERROR => (
            EXIT_USAGE_OR_CONTRACT,
            "contract_error",
            Some("Run `is --json actions` to inspect valid action names and parameter schemas."),
        ),
        _ => (EXIT_INTERNAL, "rpc_error", None),
    }
}

pub fn send_mcp_rpc(endpoint: &str, method: &str, mut params: Value) -> Result<Value, String> {
    if let Some(obj) = params.as_object_mut() {
        let meta = obj.entry("_meta".to_string()).or_insert_with(|| json!({}));
        if let Some(meta_obj) = meta.as_object_mut() {
            meta_obj
                .entry(META_PROTOCOL_VERSION.to_string())
                .or_insert_with(|| Value::String(MCP_PROTOCOL_VERSION.to_string()));
        }
    }
    let req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params,
    });
    let line = serde_json::to_string(&req).map_err(|e| format!("serialize error: {e}"))?;
    send_raw_jsonrpc_to_endpoint(endpoint, &line)
}

pub struct ObserveArgs {
    pub pid: Option<u32>,
    pub endpoint: Option<String>,
    pub key: Option<String>,
    pub offset: usize,
    pub limit: Option<usize>,
    pub full: bool,
}

pub fn run_observe<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    args: ObserveArgs,
    discovery_dir: Option<PathBuf>,
) -> u8 {
    let (endpoint, _) = match resolve_endpoint(args.pid, args.endpoint, discovery_dir) {
        Ok(res) => res,
        Err(err) => {
            return ctx.fail(
                "observe",
                EXIT_USAGE_OR_CONTRACT,
                "no_target",
                err,
                Some("Run `is --json apps list` or pass `--endpoint <path>`."),
                None,
            );
        }
    };
    let uri = if let Some(key) = args.key {
        let mut qs = format!("ironside://semantic/node/{key}?offset={}", args.offset);
        if let Some(lim) = args.limit {
            qs.push_str(&format!("&limit={lim}"));
        }
        qs
    } else if args.full {
        "ironside://semantic/tree".to_string()
    } else {
        "ironside://semantic/summary".to_string()
    };

    let resp = match send_mcp_rpc(&endpoint, "resources/read", json!({ "uri": uri })) {
        Ok(r) => r,
        Err(err) => {
            return ctx.fail(
                "observe",
                EXIT_INTERNAL,
                "transport_error",
                err,
                Some("Verify the target Debug Mode app is still running."),
                None,
            );
        }
    };
    if let Some(err) = resp.get("error") {
        let code = err["code"].as_i64().unwrap_or(-32603);
        let (exit, err_code, hint) = map_jsonrpc_error_exit(code);
        return ctx.fail(
            "observe",
            exit,
            err_code,
            err["message"].as_str().unwrap_or("RPC error"),
            hint,
            err.get("data").cloned(),
        );
    }
    let parsed_payload = resp["result"]["contents"][0]["text"]
        .as_str()
        .and_then(|t| serde_json::from_str::<Value>(t).ok())
        .unwrap_or_else(|| resp["result"].clone());
    let human = format!(
        "{}\n",
        serde_json::to_string_pretty(&parsed_payload).unwrap()
    );
    ctx.succeed(
        "observe",
        json!({ "endpoint": endpoint, "uri": uri, "observation": parsed_payload }),
        &human,
    )
}

pub fn run_actions<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    pid: Option<u32>,
    endpoint: Option<String>,
    discovery_dir: Option<PathBuf>,
) -> u8 {
    let (endpoint, _) = match resolve_endpoint(pid, endpoint, discovery_dir) {
        Ok(res) => res,
        Err(err) => {
            return ctx.fail(
                "actions",
                EXIT_USAGE_OR_CONTRACT,
                "no_target",
                err,
                Some("Run `is --json apps list` or pass `--endpoint <path>`."),
                None,
            );
        }
    };
    let resp = match send_mcp_rpc(&endpoint, "tools/list", json!({})) {
        Ok(r) => r,
        Err(err) => return ctx.fail("actions", EXIT_INTERNAL, "transport_error", err, None, None),
    };
    if let Some(err) = resp.get("error") {
        let code = err["code"].as_i64().unwrap_or(-32603);
        let (exit, err_code, hint) = map_jsonrpc_error_exit(code);
        return ctx.fail(
            "actions",
            exit,
            err_code,
            err["message"].as_str().unwrap_or("RPC error"),
            hint,
            err.get("data").cloned(),
        );
    }
    let tools = resp["result"]["tools"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut human = format!("Authorized actions ({} total):\n", tools.len());
    for t in &tools {
        human.push_str(&format!(
            "  - {} : {}\n",
            t["name"].as_str().unwrap_or("<unnamed>"),
            t["description"].as_str().unwrap_or("")
        ));
    }
    ctx.succeed(
        "actions",
        json!({ "endpoint": endpoint, "count": tools.len(), "actions": tools }),
        &human,
    )
}

pub struct InvokeArgs {
    pub action: String,
    pub params: String,
    pub target: Option<String>,
    pub expected_revision: Option<u64>,
    pub dry_run: bool,
    pub pid: Option<u32>,
    pub endpoint: Option<String>,
}

pub fn run_invoke<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    args: InvokeArgs,
    discovery_dir: Option<PathBuf>,
) -> u8 {
    let parsed_params: Value = match serde_json::from_str(&args.params) {
        Ok(v) => v,
        Err(err) => {
            return ctx.fail(
                "invoke",
                EXIT_USAGE_OR_CONTRACT,
                "invalid_json",
                format!("failed to parse `--params`: {err}"),
                Some("Pass a valid JSON object, e.g. `--params '{\"title\":\"Demo\"}'`. "),
                None,
            );
        }
    };
    let (endpoint, _) = match resolve_endpoint(args.pid, args.endpoint, discovery_dir) {
        Ok(res) => res,
        Err(err) => {
            return ctx.fail(
                "invoke",
                EXIT_USAGE_OR_CONTRACT,
                "no_target",
                err,
                Some("Run `is --json apps list` or pass `--endpoint <path>`."),
                None,
            );
        }
    };

    if args.dry_run {
        let resp = match send_mcp_rpc(&endpoint, "tools/list", json!({})) {
            Ok(r) => r,
            Err(err) => {
                return ctx.fail("invoke", EXIT_INTERNAL, "transport_error", err, None, None);
            }
        };
        let tools = resp["result"]["tools"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let Some(tool) = tools
            .iter()
            .find(|t| t["name"].as_str() == Some(args.action.as_str()))
        else {
            return ctx.fail(
                "invoke",
                EXIT_USAGE_OR_CONTRACT,
                "unknown_action",
                format!("action `{}` is not exposed by target app", args.action),
                Some("Run `is --json actions` to list available actions."),
                None,
            );
        };
        if let Some(input_schema) = tool.get("inputSchema")
            && let Err(err) = validate_instance(input_schema, &parsed_params)
        {
            return ctx.fail(
                "invoke",
                EXIT_USAGE_OR_CONTRACT,
                "schema_validation_failed",
                err.to_string(),
                Some("Fix `--params` to satisfy the action's inputSchema."),
                None,
            );
        }
        return ctx.succeed(
            "invoke",
            json!({
                "dry_run": true,
                "valid": true,
                "action": args.action,
                "endpoint": endpoint,
                "target": args.target,
                "expected_revision": args.expected_revision,
                "params": parsed_params,
            }),
            &format!(
                "Dry-run OK: `{}` params passed inputSchema validation.\n",
                args.action
            ),
        );
    }

    let mut meta = json!({ META_PROTOCOL_VERSION: MCP_PROTOCOL_VERSION });
    if let Some(target) = &args.target {
        meta["target"] = Value::String(target.clone());
    }
    if let Some(rev) = args.expected_revision {
        meta["expected_revision"] = json!(rev);
    }

    let resp = match send_mcp_rpc(
        &endpoint,
        "tools/call",
        json!({
            "name": args.action,
            "arguments": parsed_params,
            "_meta": meta,
        }),
    ) {
        Ok(r) => r,
        Err(err) => return ctx.fail("invoke", EXIT_INTERNAL, "transport_error", err, None, None),
    };
    if let Some(err) = resp.get("error") {
        let code = err["code"].as_i64().unwrap_or(-32603);
        let (exit, err_code, hint) = map_jsonrpc_error_exit(code);
        return ctx.fail(
            "invoke",
            exit,
            err_code,
            err["message"].as_str().unwrap_or("RPC error"),
            hint,
            err.get("data").cloned(),
        );
    }
    let result = resp["result"].clone();
    let pending = result["_meta"]["pendingApproval"]
        .as_bool()
        .unwrap_or(false)
        || result["structuredContent"]["state"].as_str() == Some("pending_approval");
    let structured = result
        .get("structuredContent")
        .cloned()
        .unwrap_or_else(|| result.clone());
    if pending {
        let human = format!("Action `{}` queued for approval.\n", args.action);
        if ctx.as_json {
            let env = ironside_protocol::cli::CliJsonEnvelope {
                ok: true,
                exit_code: EXIT_APPROVAL_PENDING,
                command: "invoke".to_string(),
                data: Some(json!({ "action": args.action, "outcome": structured })),
                error: None,
            };
            let _ = writeln!(ctx.stdout, "{}", serde_json::to_string(&env).unwrap());
        } else {
            let _ = write!(ctx.stdout, "{human}");
        }
        return EXIT_APPROVAL_PENDING;
    }
    ctx.succeed(
        "invoke",
        json!({ "action": args.action, "endpoint": endpoint, "outcome": structured }),
        &format!("Invoked `{}` successfully.\n", args.action),
    )
}
