use std::io::Write;
use std::path::PathBuf;

use ironside_protocol::cli::{EXIT_INTERNAL, EXIT_USAGE_OR_CONTRACT};
use serde_json::{Value, json};

use crate::cli::output::IoContext;
use crate::commands::apps::resolve_endpoint;
use crate::commands::kernel::{map_jsonrpc_error_exit, send_mcp_rpc};

pub fn run<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    method: String,
    params: String,
    pid: Option<u32>,
    endpoint: Option<String>,
    discovery_dir: Option<PathBuf>,
) -> u8 {
    let parsed_params: Value = match serde_json::from_str(&params) {
        Ok(v) => v,
        Err(err) => {
            return ctx.fail(
                "rpc",
                EXIT_USAGE_OR_CONTRACT,
                "invalid_json",
                format!("failed to parse `--params`: {err}"),
                Some("Pass a valid JSON object, e.g. `--params '{}'`. "),
                None,
            );
        }
    };
    let (endpoint, _) = match resolve_endpoint(pid, endpoint, discovery_dir) {
        Ok(res) => res,
        Err(err) => {
            return ctx.fail(
                "rpc",
                EXIT_USAGE_OR_CONTRACT,
                "no_target",
                err,
                Some("Run `is --json apps list` or pass `--endpoint <path>`."),
                None,
            );
        }
    };
    let resp = match send_mcp_rpc(&endpoint, &method, parsed_params) {
        Ok(r) => r,
        Err(err) => return ctx.fail("rpc", EXIT_INTERNAL, "transport_error", err, None, None),
    };
    if let Some(err) = resp.get("error") {
        let code = err["code"].as_i64().unwrap_or(-32603);
        let (exit, err_code, hint) = map_jsonrpc_error_exit(code);
        return ctx.fail(
            "rpc",
            exit,
            err_code,
            err["message"].as_str().unwrap_or("RPC error"),
            hint,
            err.get("data").cloned(),
        );
    }
    let result = resp.get("result").cloned().unwrap_or(Value::Null);
    let human = format!("{}\n", serde_json::to_string_pretty(&result).unwrap());
    ctx.succeed(
        "rpc",
        json!({ "endpoint": endpoint, "method": method, "result": result }),
        &human,
    )
}
