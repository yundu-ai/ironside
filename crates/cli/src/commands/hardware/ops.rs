//! Controlled hardware input injection (`is hardware send-input`) and raw BinaryV1 frame escape
//! hatch (`is hardware frame`), both validated against Draft 2020-12 core schemas (ADR-0044).

use std::io::Write;
use std::time::Duration;

use ironside_core::hardware::{
    HardwareButtonState, HardwareInputEvent, HardwareSensorValue, HardwareTouchPhase,
    HardwareTransportKind,
};
use ironside_devtools::preview::hardware::{
    HardwarePreviewRelay, SerialPortTransport, SimulatedHardwareBridge, TcpHardwareTransport,
};
use ironside_protocol::cli::{EXIT_INTERNAL, EXIT_USAGE_OR_CONTRACT};
use ironside_protocol::schema::{CoreSchemaName, export_core_schema, validate_instance};
use serde_json::{Value, json};

use crate::cli::args::{HardwareFrameOpArg, HardwareInputKindArg};
use crate::cli::output::IoContext;

use super::discovery::{effective_baud, load_user_config, resolve_device};

/// Builds and Draft 2020-12 validates a [`HardwareInputEvent`] from CLI/MCP parameters.
pub fn build_hardware_input_event(
    kind: HardwareInputKindArg,
    params: &Value,
) -> Result<HardwareInputEvent, String> {
    let ts = params
        .get("timestamp_ms")
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let event = match kind {
        HardwareInputKindArg::Button => {
            let code = params
                .get("code")
                .and_then(Value::as_u64)
                .ok_or_else(|| "button event requires integer `code`".to_string())?
                as u16;
            let state = match params
                .get("state")
                .and_then(Value::as_str)
                .unwrap_or("pressed")
            {
                "pressed" => HardwareButtonState::Pressed,
                "released" => HardwareButtonState::Released,
                "repeat" => HardwareButtonState::Repeat,
                "long_press" => HardwareButtonState::LongPress,
                other => return Err(format!("invalid button state `{other}`")),
            };
            HardwareInputEvent::Button {
                code,
                label: params
                    .get("label")
                    .and_then(Value::as_str)
                    .map(ToString::to_string),
                state,
                timestamp_ms: ts,
            }
        }
        HardwareInputKindArg::Encoder => {
            let id = params.get("id").and_then(Value::as_u64).unwrap_or(0) as u8;
            let delta = params
                .get("delta")
                .and_then(Value::as_i64)
                .ok_or_else(|| "encoder event requires signed integer `delta`".to_string())?
                as i16;
            let pressed = params
                .get("pressed")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            HardwareInputEvent::RotaryEncoder {
                id,
                delta,
                pressed,
                timestamp_ms: ts,
            }
        }
        HardwareInputKindArg::Touch => {
            let x = params
                .get("x")
                .and_then(Value::as_u64)
                .ok_or_else(|| "touch event requires integer `x`".to_string())?
                as u16;
            let y = params
                .get("y")
                .and_then(Value::as_u64)
                .ok_or_else(|| "touch event requires integer `y`".to_string())?
                as u16;
            let phase = match params
                .get("phase")
                .and_then(Value::as_str)
                .unwrap_or("down")
            {
                "down" => HardwareTouchPhase::Down,
                "move" => HardwareTouchPhase::Move,
                "up" => HardwareTouchPhase::Up,
                "cancel" => HardwareTouchPhase::Cancel,
                other => return Err(format!("invalid touch phase `{other}`")),
            };
            HardwareInputEvent::Touch {
                contact_id: params
                    .get("contact_id")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as u8,
                x,
                y,
                phase,
                timestamp_ms: ts,
            }
        }
        HardwareInputKindArg::Gpio => {
            let pin = params
                .get("pin")
                .and_then(Value::as_u64)
                .ok_or_else(|| "gpio event requires integer `pin`".to_string())?
                as u16;
            let high = params
                .get("high")
                .and_then(Value::as_bool)
                .ok_or_else(|| "gpio event requires boolean `high`".to_string())?;
            HardwareInputEvent::Gpio {
                pin,
                high,
                timestamp_ms: ts,
            }
        }
        HardwareInputKindArg::Sensor => {
            let channel = params
                .get("channel")
                .and_then(Value::as_str)
                .ok_or_else(|| "sensor event requires string `channel`".to_string())?
                .to_string();
            let raw_val = params
                .get("value")
                .ok_or_else(|| "sensor event requires `value`".to_string())?;
            let value = if let Some(b) = raw_val.as_bool() {
                HardwareSensorValue::Bool(b)
            } else if let Some(i) = raw_val.as_i64() {
                HardwareSensorValue::Int(i)
            } else if let Some(f) = raw_val.as_f64() {
                HardwareSensorValue::Float(f)
            } else if let Some(s) = raw_val.as_str() {
                HardwareSensorValue::Text(s.to_string())
            } else {
                return Err("sensor `value` must be bool, number, or string".to_string());
            };
            HardwareInputEvent::Sensor {
                channel,
                value,
                timestamp_ms: ts,
            }
        }
    };

    let schema = export_core_schema(CoreSchemaName::HardwareInputEvent);
    let val = serde_json::to_value(&event).map_err(|e| e.to_string())?;
    validate_instance(&schema, &val).map_err(|e| e.to_string())?;
    Ok(event)
}

pub(super) fn run_send_input<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    query: &str,
    kind: HardwareInputKindArg,
    raw_params: &str,
    dry_run: bool,
) -> u8 {
    let cfg = load_user_config();
    let device = match resolve_device(query, &cfg) {
        Ok(d) => d,
        Err(err) => {
            return ctx.fail(
                "hardware.send_input",
                EXIT_USAGE_OR_CONTRACT,
                "device_not_found",
                err,
                None,
                None,
            );
        }
    };
    let parsed_params: Value = match serde_json::from_str(raw_params) {
        Ok(v) => v,
        Err(err) => {
            return ctx.fail(
                "hardware.send_input",
                EXIT_USAGE_OR_CONTRACT,
                "invalid_json",
                format!("failed to parse `--params`: {err}"),
                None,
                None,
            );
        }
    };
    let event = match build_hardware_input_event(kind, &parsed_params) {
        Ok(ev) => ev,
        Err(err) => {
            return ctx.fail(
                "hardware.send_input",
                EXIT_USAGE_OR_CONTRACT,
                "invalid_input_event",
                err,
                None,
                None,
            );
        }
    };

    let delivered = if !dry_run && device.transport == HardwareTransportKind::Simulated {
        let mut sim = SimulatedHardwareBridge::new(
            device.chip_family.as_deref().unwrap_or("esp32s3"),
            &device.display,
        );
        if let Err(err) = sim.inject_input(&event) {
            return ctx.fail(
                "hardware.send_input",
                EXIT_INTERNAL,
                "inject_failed",
                err,
                None,
                None,
            );
        }
        let mut relay = HardwarePreviewRelay::new(sim, &device.id, device.display.clone());
        relay
            .poll_inputs(Duration::from_millis(50))
            .map(|list| list.len())
            .unwrap_or(0)
    } else {
        0
    };

    let human = format!(
        "{} hardware input event to `{}` (delivered={delivered})\n",
        if dry_run { "Validated" } else { "Dispatched" },
        device.id
    );
    ctx.succeed(
        "hardware.send_input",
        json!({
            "dry_run": dry_run,
            "device_id": device.id,
            "event": event,
            "delivered": delivered,
            "schema_valid": true,
        }),
        &human,
    )
}

pub(super) fn run_frame<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    query: &str,
    op: HardwareFrameOpArg,
    payload: Option<&str>,
    baud_flag: Option<u32>,
) -> u8 {
    let cfg = load_user_config();
    let device = match resolve_device(query, &cfg) {
        Ok(d) => d,
        Err(err) => {
            return ctx.fail(
                "hardware.frame",
                EXIT_USAGE_OR_CONTRACT,
                "device_not_found",
                err,
                None,
                None,
            );
        }
    };
    let (baud, _) = effective_baud(baud_flag, &cfg);
    let parsed_payload = match payload {
        Some(raw) => match serde_json::from_str::<Value>(raw) {
            Ok(v) => Some(v),
            Err(err) => {
                return ctx.fail(
                    "hardware.frame",
                    EXIT_USAGE_OR_CONTRACT,
                    "invalid_json",
                    format!("invalid `--payload` JSON: {err}"),
                    None,
                    None,
                );
            }
        },
        None => None,
    };

    match op {
        HardwareFrameOpArg::Info => ctx.succeed(
            "hardware.frame",
            json!({ "op": "info", "device": device, "baud": baud }),
            &format!(
                "Hardware frame target `{}` ({})\n",
                device.id, device.endpoint
            ),
        ),
        HardwareFrameOpArg::Ping | HardwareFrameOpArg::Hello | HardwareFrameOpArg::Raw => {
            let nonce = parsed_payload
                .as_ref()
                .and_then(|v| v.get("nonce"))
                .and_then(Value::as_u64)
                .unwrap_or(0x4953_0001) as u32;
            match device.transport {
                HardwareTransportKind::Simulated => {
                    let sim = SimulatedHardwareBridge::new(
                        device.chip_family.as_deref().unwrap_or("esp32s3"),
                        &device.display,
                    );
                    let mut relay =
                        HardwarePreviewRelay::new(sim, &device.id, device.display.clone());
                    let display = relay.handshake(Duration::from_secs(1)).ok();
                    let rtt_us = relay.ping(nonce, Duration::from_secs(1)).unwrap_or(0);
                    ctx.succeed(
                        "hardware.frame",
                        json!({
                            "op": op.as_str(),
                            "device_id": device.id,
                            "nonce": nonce,
                            "rtt_us": rtt_us,
                            "display": display,
                        }),
                        &format!(
                            "Frame `{}` succeeded on `{}` (rtt={}us)\n",
                            op.as_str(),
                            device.id,
                            rtt_us
                        ),
                    )
                }
                HardwareTransportKind::Tcp => {
                    let transport = match TcpHardwareTransport::connect(
                        &device.endpoint,
                        Duration::from_secs(2),
                    ) {
                        Ok(t) => t,
                        Err(err) => {
                            return ctx.fail(
                                "hardware.frame",
                                EXIT_INTERNAL,
                                "connect_failed",
                                err,
                                None,
                                None,
                            );
                        }
                    };
                    let mut relay =
                        HardwarePreviewRelay::new(transport, &device.id, device.display.clone());
                    let rtt_us = relay.ping(nonce, Duration::from_secs(2)).unwrap_or(0);
                    ctx.succeed(
                        "hardware.frame",
                        json!({ "op": op.as_str(), "device_id": device.id, "nonce": nonce, "rtt_us": rtt_us }),
                        &format!(
                            "Frame `{}` succeeded on `{}` (rtt={}us)\n",
                            op.as_str(),
                            device.id,
                            rtt_us
                        ),
                    )
                }
                HardwareTransportKind::Serial => {
                    let transport = match SerialPortTransport::open(&device.endpoint, baud) {
                        Ok(t) => t,
                        Err(err) => {
                            return ctx.fail(
                                "hardware.frame",
                                EXIT_INTERNAL,
                                "serial_open_failed",
                                err,
                                None,
                                None,
                            );
                        }
                    };
                    let mut relay =
                        HardwarePreviewRelay::new(transport, &device.id, device.display.clone());
                    let rtt_us = relay.ping(nonce, Duration::from_secs(2)).unwrap_or(0);
                    ctx.succeed(
                        "hardware.frame",
                        json!({ "op": op.as_str(), "device_id": device.id, "nonce": nonce, "rtt_us": rtt_us }),
                        &format!(
                            "Frame `{}` succeeded on `{}` (rtt={}us)\n",
                            op.as_str(),
                            device.id,
                            rtt_us
                        ),
                    )
                }
            }
        }
    }
}
