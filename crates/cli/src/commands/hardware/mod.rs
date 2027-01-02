//! `is hardware` subcommand family (`list`, `resolve`, `inspect`, `init-bridge`,
//! `flash-bridge`, `send-input`, `frame`) following `cli-creator` composable patterns (ADR-0044).

pub mod bridge_gen;
pub mod discovery;
pub mod ops;
#[cfg(test)]
mod tests;
pub mod toolchain;

use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use ironside_core::hardware::HardwareTransportKind;
use ironside_devtools::preview::hardware::{
    HardwarePreviewRelay, SerialPortTransport, SimulatedHardwareBridge, TcpHardwareTransport,
};
use ironside_protocol::cli::{EXIT_INTERNAL, EXIT_USAGE_OR_CONTRACT};
use serde_json::json;

use crate::cli::args::{
    HardwareBoardArg, HardwareBridgeTransportArg, HardwareCommand, HardwareDisplayPresetArg,
    HardwareTransportFilterArg,
};
use crate::cli::output::IoContext;

use bridge_gen::{InitBridgeSpec, build_flash_bridge_command, generate_bridge_project};
use discovery::{discover_devices, effective_baud, load_user_config, resolve_device};

/// Dispatches `is hardware <action>`.
pub fn run<O: Write, E: Write>(ctx: &mut IoContext<'_, O, E>, action: HardwareCommand) -> u8 {
    match action {
        HardwareCommand::List { transport, limit } => run_list(ctx, transport, limit),
        HardwareCommand::Resolve { query } => run_resolve(ctx, &query),
        HardwareCommand::Inspect { device, baud } => run_inspect(ctx, &device, baud),
        HardwareCommand::InitBridge {
            dir,
            board,
            display,
            transport,
            dry_run,
        } => run_init_bridge(ctx, dir, board, display, transport, dry_run),
        HardwareCommand::FlashBridge {
            dir,
            device,
            baud,
            dry_run,
        } => run_flash_bridge(ctx, dir, &device, baud, dry_run),
        HardwareCommand::SendInput {
            device,
            kind,
            params,
            dry_run,
        } => ops::run_send_input(ctx, &device, kind, &params, dry_run),
        HardwareCommand::Frame {
            device,
            op,
            payload,
            baud,
        } => ops::run_frame(ctx, &device, op, payload.as_deref(), baud),
    }
}

fn run_list<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    filter: HardwareTransportFilterArg,
    limit: usize,
) -> u8 {
    let cfg = load_user_config();
    let kind_filter = match filter {
        HardwareTransportFilterArg::All => None,
        HardwareTransportFilterArg::Serial => Some(HardwareTransportKind::Serial),
        HardwareTransportFilterArg::Tcp => Some(HardwareTransportKind::Tcp),
        HardwareTransportFilterArg::Sim => Some(HardwareTransportKind::Simulated),
    };
    let all = discover_devices(kind_filter, &cfg);
    let total = all.len();
    let cap = limit.max(1);
    let items: Vec<_> = all.into_iter().take(cap).collect();
    let mut human = format!(
        "Hardware devices ({} shown / {} total):\n",
        items.len(),
        total
    );
    for dev in &items {
        human.push_str(&format!(
            "  - {} [{}] {} ({}x{} {:?})\n",
            dev.id,
            dev.transport.as_str(),
            dev.endpoint,
            dev.display.width,
            dev.display.height,
            dev.display.pixel_format
        ));
    }
    ctx.succeed(
        "hardware.list",
        json!({
            "total": total,
            "count": items.len(),
            "limit": cap,
            "has_more": total > items.len(),
            "devices": items,
        }),
        &human,
    )
}

fn run_resolve<O: Write, E: Write>(ctx: &mut IoContext<'_, O, E>, query: &str) -> u8 {
    let cfg = load_user_config();
    match resolve_device(query, &cfg) {
        Ok(dev) => {
            let human = format!(
                "Resolved `{query}` -> {} [{}] ({}, {}x{} {:?})\n",
                dev.id,
                dev.transport.as_str(),
                dev.endpoint,
                dev.display.width,
                dev.display.height,
                dev.display.pixel_format
            );
            ctx.succeed("hardware.resolve", json!({ "device": dev }), &human)
        }
        Err(err) => ctx.fail(
            "hardware.resolve",
            EXIT_USAGE_OR_CONTRACT,
            "device_not_found",
            err,
            Some("Run `is --json hardware list` to view connected and simulated hardware targets."),
            None,
        ),
    }
}

fn run_inspect<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    query: &str,
    baud_flag: Option<u32>,
) -> u8 {
    let cfg = load_user_config();
    let device = match resolve_device(query, &cfg) {
        Ok(d) => d,
        Err(err) => {
            return ctx.fail(
                "hardware.inspect",
                EXIT_USAGE_OR_CONTRACT,
                "device_not_found",
                err,
                None,
                None,
            );
        }
    };
    let (baud, baud_source) = effective_baud(baud_flag, &cfg);
    let (status, ping_rtt_us) = match device.transport {
        HardwareTransportKind::Simulated => {
            let sim = SimulatedHardwareBridge::new(
                device.chip_family.as_deref().unwrap_or("esp32s3"),
                &device.display,
            );
            let mut relay = HardwarePreviewRelay::new(sim, &device.id, device.display.clone());
            if let Err(err) = relay.handshake(Duration::from_secs(1)) {
                return ctx.fail(
                    "hardware.inspect",
                    EXIT_INTERNAL,
                    "handshake_failed",
                    err,
                    None,
                    None,
                );
            }
            let rtt = relay.ping(0x1234_5678, Duration::from_secs(1)).unwrap_or(0);
            (relay.status(), rtt)
        }
        HardwareTransportKind::Tcp => {
            let transport =
                match TcpHardwareTransport::connect(&device.endpoint, Duration::from_secs(2)) {
                    Ok(t) => t,
                    Err(err) => {
                        return ctx.fail(
                            "hardware.inspect",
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
            if let Err(err) = relay.handshake(Duration::from_secs(2)) {
                return ctx.fail(
                    "hardware.inspect",
                    EXIT_INTERNAL,
                    "handshake_failed",
                    err,
                    None,
                    None,
                );
            }
            let rtt = relay.ping(0x1234_5678, Duration::from_secs(2)).unwrap_or(0);
            (relay.status(), rtt)
        }
        HardwareTransportKind::Serial => {
            let transport = match SerialPortTransport::open(&device.endpoint, baud) {
                Ok(t) => t,
                Err(err) => {
                    return ctx.fail(
                        "hardware.inspect",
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
            if let Err(err) = relay.handshake(Duration::from_secs(2)) {
                return ctx.fail(
                    "hardware.inspect",
                    EXIT_INTERNAL,
                    "handshake_failed",
                    err,
                    None,
                    None,
                );
            }
            let rtt = relay.ping(0x1234_5678, Duration::from_secs(2)).unwrap_or(0);
            (relay.status(), rtt)
        }
    };

    let human = format!(
        "Hardware Inspect `{}` — connected={} display={}x{} {:?} rtt={}us\n",
        device.id,
        status.connected,
        status.display.width,
        status.display.height,
        status.display.pixel_format,
        ping_rtt_us
    );
    ctx.succeed(
        "hardware.inspect",
        json!({
            "device": device,
            "baud": baud,
            "baud_source": baud_source,
            "ping_rtt_us": ping_rtt_us,
            "status": status,
        }),
        &human,
    )
}

fn run_init_bridge<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    dir: PathBuf,
    board: HardwareBoardArg,
    display: HardwareDisplayPresetArg,
    transport: HardwareBridgeTransportArg,
    dry_run: bool,
) -> u8 {
    let spec = InitBridgeSpec {
        board: board.as_str().to_string(),
        display: display.as_str().to_string(),
        transport: transport.as_str().to_string(),
    };
    match generate_bridge_project(&dir, &spec, dry_run) {
        Ok(files) => {
            let human = format!(
                "{} {} bridge file(s) for `{}` ({}, {}) at {}\n",
                if dry_run { "Planned" } else { "Generated" },
                files.len(),
                spec.board,
                spec.display,
                spec.transport,
                dir.display()
            );
            ctx.succeed(
                "hardware.init_bridge",
                json!({
                    "dry_run": dry_run,
                    "dir": dir.display().to_string(),
                    "board": spec.board,
                    "display": spec.display,
                    "transport": spec.transport,
                    "files": files,
                }),
                &human,
            )
        }
        Err(err) => ctx.fail(
            "hardware.init_bridge",
            EXIT_INTERNAL,
            "write_failed",
            err,
            None,
            None,
        ),
    }
}

fn run_flash_bridge<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    dir: PathBuf,
    query: &str,
    baud_flag: Option<u32>,
    dry_run: bool,
) -> u8 {
    let cfg = load_user_config();
    let device = match resolve_device(query, &cfg) {
        Ok(d) => d,
        Err(err) => {
            return ctx.fail(
                "hardware.flash_bridge",
                EXIT_USAGE_OR_CONTRACT,
                "device_not_found",
                err,
                None,
                None,
            );
        }
    };
    let (baud, baud_source) = effective_baud(baud_flag, &cfg);
    let (program, args) = build_flash_bridge_command(&dir, &device.endpoint, baud);
    if dry_run || device.transport == HardwareTransportKind::Simulated {
        let human = format!(
            "Flash bridge plan (dry_run=true): {} {}\n",
            program,
            args.join(" ")
        );
        return ctx.succeed(
            "hardware.flash_bridge",
            json!({
                "dry_run": true,
                "simulated_device": device.transport == HardwareTransportKind::Simulated,
                "device": device,
                "baud": baud,
                "baud_source": baud_source,
                "command": { "program": program, "args": args },
            }),
            &human,
        );
    }

    match Command::new(&program).args(&args).status() {
        Ok(status) if status.success() => ctx.succeed(
            "hardware.flash_bridge",
            json!({
                "dry_run": false,
                "device": device,
                "baud": baud,
                "exit_code": 0,
            }),
            &format!("Flashed bridge firmware to `{}`.\n", device.endpoint),
        ),
        Ok(status) => ctx.fail(
            "hardware.flash_bridge",
            EXIT_INTERNAL,
            "flash_failed",
            format!("`espflash` exited with status {:?}", status.code()),
            Some("Verify USB cable, BOOT/RESET strap, and serial permissions."),
            None,
        ),
        Err(err) => ctx.fail(
            "hardware.flash_bridge",
            EXIT_INTERNAL,
            "espflash_missing",
            format!("failed to invoke `espflash`: {err}"),
            Some("Install espflash via `cargo install espflash --locked`."),
            None,
        ),
    }
}
