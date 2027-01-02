use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

fn is_bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_is"))
}

#[test]
fn is_mcp_stdio_supports_2026_07_28_discover_tools_resources_pagination_and_version_errors() {
    let requests = [
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "server/discover",
            "params": {
                "_meta": { "io.modelcontextprotocol/protocolVersion": "2026-07-28" }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list",
            "params": {
                "_meta": { "io.modelcontextprotocol/protocolVersion": "2026-07-28" }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "ironside_doctor",
                "arguments": { "response_format": "json" },
                "_meta": { "io.modelcontextprotocol/protocolVersion": "2026-07-28" }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "ironside_list_schemas",
                "arguments": { "limit": 5, "offset": 0, "response_format": "markdown" },
                "_meta": { "io.modelcontextprotocol/protocolVersion": "2026-07-28" }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "ironside_list_semantic_families",
                "arguments": {},
                "_meta": { "io.modelcontextprotocol/protocolVersion": "2026-07-28" }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "resources/read",
            "params": {
                "uri": "ironside://schema/SemanticSummary",
                "_meta": { "io.modelcontextprotocol/protocolVersion": "2026-07-28" }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/list",
            "params": {
                "_meta": { "io.modelcontextprotocol/protocolVersion": "1999-01-01" }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 8,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-03-26",
                "_meta": { "io.modelcontextprotocol/protocolVersion": "2025-03-26" }
            }
        }),
    ];

    let mut child = is_bin()
        .args(["mcp", "--transport", "stdio"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn is mcp");

    {
        let stdin = child.stdin.as_mut().unwrap();
        for req in &requests {
            writeln!(stdin, "{}", serde_json::to_string(req).unwrap()).unwrap();
        }
    }

    let output = child.wait_with_output().expect("wait is mcp");
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stderr.is_empty(),
        "expected empty stderr on clean stdio session"
    );

    let frames: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).expect("every stdout line must be valid JSON-RPC"))
        .collect();
    let by_id = |id: u64| -> &Value {
        frames
            .iter()
            .find(|f| f.get("id").and_then(Value::as_u64) == Some(id))
            .unwrap_or_else(|| panic!("missing response for id={id}"))
    };

    // 1. server/discover
    assert_eq!(by_id(1)["result"]["resultType"].as_str(), Some("complete"));
    assert_eq!(by_id(1)["result"]["cacheScope"].as_str(), Some("public"));

    // 2. tools/list has all 14 ironside_* tools (11 core + 3 hardware) with annotations
    let tools = by_id(2)["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 14);
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert!(name.starts_with("ironside_"));
        assert!(tool["annotations"]["readOnlyHint"].is_boolean());
        assert!(tool["annotations"]["destructiveHint"].is_boolean());
    }
    let invoke_tool = tools
        .iter()
        .find(|t| t["name"].as_str() == Some("ironside_invoke_action"))
        .unwrap();
    assert_eq!(
        invoke_tool["annotations"]["destructiveHint"].as_bool(),
        Some(true)
    );

    // 3. ironside_doctor
    assert_eq!(
        by_id(3)["result"]["structuredContent"]["mcp_protocol_version"].as_str(),
        Some("2026-07-28")
    );
    assert_eq!(
        by_id(3)["result"]["structuredContent"]["binary"].as_str(),
        Some("is")
    );

    // 4. ironside_list_schemas pagination + markdown
    let s4 = &by_id(4)["result"]["structuredContent"];
    assert_eq!(s4["count"].as_u64(), Some(5));
    assert_eq!(s4["has_more"].as_bool(), Some(true));
    assert_eq!(s4["next_offset"].as_u64(), Some(5));
    assert!(
        by_id(4)["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("# Core JSON Schemas")
    );

    // 5. ironside_list_semantic_families returns all 8
    assert_eq!(
        by_id(5)["result"]["structuredContent"]["total"].as_u64(),
        Some(8)
    );

    // 6. resources/read schema
    assert!(
        by_id(6)["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("SemanticSummary")
    );

    // 7. Unsupported version returns -32022
    assert_eq!(by_id(7)["error"]["code"].as_i64(), Some(-32022));

    // 8. Legacy 2025-03-26 initialize succeeds
    assert_eq!(
        by_id(8)["result"]["protocolVersion"].as_str(),
        Some("2026-07-28")
    );
}

#[test]
fn mcp_stdio_hardware_tools_discover_inspect_and_send_input() {
    let mut child = is_bin()
        .args(["mcp", "--transport", "stdio"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn `is mcp`");

    let frames = vec![
        json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "tools/call",
            "params": {
                "name": "ironside_hardware_list",
                "arguments": { "transport": "sim" },
                "_meta": { "io.modelcontextprotocol/protocolVersion": "2026-07-28" }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tools/call",
            "params": {
                "name": "ironside_hardware_inspect",
                "arguments": { "device": "sim-st7789" },
                "_meta": { "io.modelcontextprotocol/protocolVersion": "2026-07-28" }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 12,
            "method": "tools/call",
            "params": {
                "name": "ironside_hardware_send_input",
                "arguments": {
                    "device": "sim-ssd1306",
                    "kind": "button",
                    "params": { "code": 1, "state": "pressed" },
                    "dry_run": false
                },
                "_meta": { "io.modelcontextprotocol/protocolVersion": "2026-07-28" }
            }
        }),
    ];

    {
        let mut stdin = child.stdin.take().unwrap();
        for f in &frames {
            writeln!(stdin, "{}", serde_json::to_string(f).unwrap()).unwrap();
        }
    }

    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let responses: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(responses.len(), 3);
    assert_eq!(responses[0]["result"]["structuredContent"]["count"], 2);
    assert_eq!(
        responses[1]["result"]["structuredContent"]["status"]["connected"],
        true
    );
    assert_eq!(responses[2]["result"]["structuredContent"]["delivered"], 1);
}
