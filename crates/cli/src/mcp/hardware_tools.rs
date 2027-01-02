//! MCP `2026-07-28` hardware tool definitions and execution handlers (ADR-0044).

use std::time::Duration;

use ironside_core::hardware::HardwareTransportKind;
use ironside_devtools::preview::hardware::{HardwarePreviewRelay, SimulatedHardwareBridge};
use ironside_protocol::jsonrpc::{ERR_INVALID_PARAMS, JsonRpcResponse};
use ironside_protocol::schema::SCHEMA_DRAFT_2020_12;
use serde_json::{Value, json};

use crate::cli::args::HardwareInputKindArg;
use crate::commands::hardware::discovery::{discover_devices, load_user_config, resolve_device};
use crate::commands::hardware::ops::build_hardware_input_event;

fn ro_annotations() -> Value {
    json!({
        "readOnlyHint": true,
        "destructiveHint": false,
        "idempotentHint": true,
        "openWorldHint": false
    })
}

fn write_annotations() -> Value {
    json!({
        "readOnlyHint": false,
        "destructiveHint": false,
        "idempotentHint": false,
        "openWorldHint": false
    })
}

/// Returns the 3 hardware developer MCP `2026-07-28` tool descriptors appended to `tools/list`.
pub fn hardware_tool_descriptors() -> Vec<Value> {
    vec![
        json!({
            "name": "ironside_hardware_list",
            "description": "Discover connected USB-CDC/UART hardware boards, configured TCP bridges, and built-in simulated ESP32 display targets.",
            "inputSchema": {
                "$schema": SCHEMA_DRAFT_2020_12,
                "type": "object",
                "properties": {
                    "transport": { "type": "string", "enum": ["all", "serial", "tcp", "sim"] },
                    "offset": { "type": "integer", "minimum": 0 },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100 },
                    "response_format": { "type": "string", "enum": ["json", "markdown"] }
                },
                "additionalProperties": false
            },
            "annotations": ro_annotations()
        }),
        json!({
            "name": "ironside_hardware_inspect",
            "description": "Perform a read-only BinaryV1 handshake and Ping against a resolved Hardware Preview Bridge or simulated ESP32 display target.",
            "inputSchema": {
                "$schema": SCHEMA_DRAFT_2020_12,
                "type": "object",
                "properties": {
                    "device": { "type": "string" },
                    "response_format": { "type": "string", "enum": ["json", "markdown"] }
                },
                "required": ["device"],
                "additionalProperties": false
            },
            "annotations": ro_annotations()
        }),
        json!({
            "name": "ironside_hardware_send_input",
            "description": "Validate against Draft 2020-12 and inject a HardwareInputEvent (button, rotary encoder, touch, gpio, or sensor) into a hardware bridge target.",
            "inputSchema": {
                "$schema": SCHEMA_DRAFT_2020_12,
                "type": "object",
                "properties": {
                    "device": { "type": "string" },
                    "kind": { "type": "string", "enum": ["button", "encoder", "touch", "gpio", "sensor"] },
                    "params": { "type": "object" },
                    "dry_run": { "type": "boolean" },
                    "response_format": { "type": "string", "enum": ["json", "markdown"] }
                },
                "required": ["device", "kind", "params"],
                "additionalProperties": false
            },
            "annotations": write_annotations()
        }),
    ]
}

fn format_ok(id: Value, structured: Value, markdown: String, args: &Value) -> JsonRpcResponse {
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

/// Dispatches hardware MCP tools; returns `None` if `name` is not a hardware tool.
pub fn try_call_hardware_tool(name: &str, id: Value, args: &Value) -> Option<JsonRpcResponse> {
    match name {
        "ironside_hardware_list" => {
            let filter = match args
                .get("transport")
                .and_then(Value::as_str)
                .unwrap_or("all")
            {
                "serial" => Some(HardwareTransportKind::Serial),
                "tcp" => Some(HardwareTransportKind::Tcp),
                "sim" => Some(HardwareTransportKind::Simulated),
                _ => None,
            };
            let cfg = load_user_config();
            let all = discover_devices(filter, &cfg);
            let total = all.len();
            let offset = args.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(20)
                .max(1) as usize;
            let items: Vec<_> = all.into_iter().skip(offset).take(limit).collect();
            let next_offset = offset + items.len();
            let has_more = next_offset < total;
            let data = json!({
                "total": total,
                "count": items.len(),
                "offset": offset,
                "has_more": has_more,
                "next_offset": if has_more { json!(next_offset) } else { Value::Null },
                "items": items,
            });
            let md = format!("Discovered {} hardware target(s).", total);
            Some(format_ok(id, data, md, args))
        }
        "ironside_hardware_inspect" => {
            let Some(query) = args.get("device").and_then(Value::as_str) else {
                return Some(JsonRpcResponse::err(
                    id,
                    ERR_INVALID_PARAMS,
                    "missing `device`",
                    None,
                ));
            };
            let cfg = load_user_config();
            let device = match resolve_device(query, &cfg) {
                Ok(d) => d,
                Err(err) => return Some(JsonRpcResponse::err(id, ERR_INVALID_PARAMS, err, None)),
            };
            if device.transport == HardwareTransportKind::Simulated {
                let sim = SimulatedHardwareBridge::new(
                    device.chip_family.as_deref().unwrap_or("esp32s3"),
                    &device.display,
                );
                let mut relay = HardwarePreviewRelay::new(sim, &device.id, device.display.clone());
                if let Err(err) = relay.handshake(Duration::from_secs(1)) {
                    return Some(JsonRpcResponse::err(id, ERR_INVALID_PARAMS, err, None));
                }
                let rtt_us = relay.ping(0x4953_0002, Duration::from_secs(1)).unwrap_or(0);
                let data = json!({
                    "device": device,
                    "ping_rtt_us": rtt_us,
                    "status": relay.status(),
                });
                let md = format!(
                    "Inspected `{}` (rtt={}us).",
                    data["device"]["id"].as_str().unwrap_or(""),
                    rtt_us
                );
                Some(format_ok(id, data, md, args))
            } else {
                let data = json!({ "device": device, "note": "use `is hardware inspect` for live serial/TCP probe" });
                Some(format_ok(id, data, format!("Resolved `{query}`."), args))
            }
        }
        "ironside_hardware_send_input" => {
            let Some(query) = args.get("device").and_then(Value::as_str) else {
                return Some(JsonRpcResponse::err(
                    id,
                    ERR_INVALID_PARAMS,
                    "missing `device`",
                    None,
                ));
            };
            let Some(kind_str) = args.get("kind").and_then(Value::as_str) else {
                return Some(JsonRpcResponse::err(
                    id,
                    ERR_INVALID_PARAMS,
                    "missing `kind`",
                    None,
                ));
            };
            let kind = match kind_str {
                "button" => HardwareInputKindArg::Button,
                "encoder" => HardwareInputKindArg::Encoder,
                "touch" => HardwareInputKindArg::Touch,
                "gpio" => HardwareInputKindArg::Gpio,
                "sensor" => HardwareInputKindArg::Sensor,
                other => {
                    return Some(JsonRpcResponse::err(
                        id,
                        ERR_INVALID_PARAMS,
                        format!("unknown hardware input kind `{other}`"),
                        None,
                    ));
                }
            };
            let params = args.get("params").cloned().unwrap_or_else(|| json!({}));
            let dry_run = args
                .get("dry_run")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let cfg = load_user_config();
            let device = match resolve_device(query, &cfg) {
                Ok(d) => d,
                Err(err) => return Some(JsonRpcResponse::err(id, ERR_INVALID_PARAMS, err, None)),
            };
            let event = match build_hardware_input_event(kind, &params) {
                Ok(e) => e,
                Err(err) => return Some(JsonRpcResponse::err(id, ERR_INVALID_PARAMS, err, None)),
            };
            let delivered = if !dry_run && device.transport == HardwareTransportKind::Simulated {
                let mut sim = SimulatedHardwareBridge::new(
                    device.chip_family.as_deref().unwrap_or("esp32s3"),
                    &device.display,
                );
                let _ = sim.inject_input(&event);
                let mut relay = HardwarePreviewRelay::new(sim, &device.id, device.display.clone());
                relay
                    .poll_inputs(Duration::from_millis(50))
                    .map(|v| v.len())
                    .unwrap_or(0)
            } else {
                0
            };
            let data = json!({
                "device_id": device.id,
                "dry_run": dry_run,
                "schema_valid": true,
                "delivered": delivered,
                "event": event,
            });
            Some(format_ok(
                id,
                data,
                format!("Hardware input validated (delivered={delivered})."),
                args,
            ))
        }
        _ => None,
    }
}
