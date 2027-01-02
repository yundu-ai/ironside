//! Unified `is doctor --target`, `is run`, `is dev`, and `is package` orchestration
//! (ADR-0034 / ADR-0053).

pub mod adapter;
mod devtools_host;
pub(crate) mod harmonyos;
mod loop_runner;
pub mod preview_relay;
pub mod qr;
pub mod reload;
#[cfg(test)]
mod tests;
pub mod usb_forward;
pub mod watch;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use ironside_protocol::cli::{EXIT_OK, EXIT_USAGE_OR_CONTRACT};
use serde_json::json;

use crate::cli::args::{DevTarget, HardwareTransportArg};
use crate::cli::output::IoContext;

use adapter::{RunPlanOptions, SystemToolchainAdapter, TargetToolchainAdapter};
use preview_relay::{
    PreviewRelayConfig, PreviewRelayHandle, detect_custom_native_bridges,
    format_custom_bridge_fallback_notice,
};
use reload::{SnapshotRestoreStatus, env_cold_reset_requested, prepare_dev_snapshot};

/// Canonical honest development reload mode identifier per ADR-0053:
/// Level 1 `<= 50ms` external asset/token/i18n hot reload + Action-Log state-preserving restart.
pub const HONEST_DEV_RELOAD_MODE: &str = "level1-assets+action-log-restart";

/// Options parsed for `is dev`.
#[derive(Debug, Clone)]
pub struct DevCommandOptions {
    pub target: DevTarget,
    pub device: Option<String>,
    pub state_file: Option<PathBuf>,
    pub once: bool,
    pub qr: bool,
    pub host: Option<String>,
    pub port: u16,
    pub usb: bool,
    /// Deprecated & withdrawn per ADR-0053; kept solely to fail loudly if legacy callers pass it.
    pub hotpatch: bool,
    pub package: Option<String>,
    pub bin: Option<String>,
    pub example: Option<String>,
    pub allow_wildcard_bind: bool,
    pub transport: Option<HardwareTransportArg>,
    pub baud: Option<u32>,
    pub display: Option<String>,
    pub watch: Option<PathBuf>,
    pub devtools: bool,
    pub devtools_port: u16,
}

const EXIT_DEV_FAILURE: u8 = 1;

fn workspace_root() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Runs platform-targeted diagnostics (`is doctor --target <desktop|ios|...>`).
pub fn run_target_doctor<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    target: DevTarget,
) -> u8 {
    run_target_doctor_with(ctx, target, &SystemToolchainAdapter, &workspace_root())
}

pub fn run_target_doctor_with<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    target: DevTarget,
    adapter: &dyn TargetToolchainAdapter,
    root: &Path,
) -> u8 {
    let report = adapter.probe_doctor(target, root);
    let mut human = format!(
        "Ironside Doctor [{}] — {}\n",
        report.target,
        if report.ready {
            "READY"
        } else {
            "ACTION REQUIRED"
        }
    );
    for check in &report.checks {
        let tag = if check.ok { "PASS" } else { "FAIL" };
        human.push_str(&format!("  [{tag}] {}: {}\n", check.name, check.detail));
        if let Some(hint) = &check.fix_hint {
            human.push_str(&format!("         Fix: {hint}\n"));
        }
    }
    if !report.detected_devices.is_empty() {
        human.push_str("  Devices:\n");
        for d in &report.detected_devices {
            human.push_str(&format!("    - {d}\n"));
        }
    }
    if report.ready {
        ctx.succeed("doctor", json!(report), &human)
    } else {
        if !ctx.as_json {
            let _ = write!(ctx.stdout, "{human}");
        }
        ctx.fail(
            "doctor",
            EXIT_DEV_FAILURE,
            "toolchain_not_ready",
            format!("target `{}` has failing doctor checks", report.target),
            None,
            Some(json!(report)),
        )
    }
}

/// Executes `is run --target <...> [--device <id>] [--release] [--dry-run]`.
pub fn run_app<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    target: DevTarget,
    device: Option<String>,
    release: bool,
    dry_run: bool,
) -> u8 {
    let opts = RunPlanOptions {
        target,
        device,
        release,
        dev_reload_state: None,
        swift_only_fast_path: false,
        package: None,
        bin: None,
        example: None,
    };
    execute_plan_with(
        ctx,
        "run",
        &opts,
        dry_run,
        &SystemToolchainAdapter,
        &workspace_root(),
    )
}

/// Executes `is dev --target <...> [--device <id>] [--state-file <path>] [--once] [--qr] [--host <ip>] [--port <u16>] [--usb]`.
pub fn dev_app<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    dev_opts: DevCommandOptions,
) -> u8 {
    dev_app_with(ctx, dev_opts, &SystemToolchainAdapter, &workspace_root())
}

pub fn dev_app_with<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    dev_opts: DevCommandOptions,
    adapter: &dyn TargetToolchainAdapter,
    root: &Path,
) -> u8 {
    dev_app_with_control(
        ctx,
        dev_opts,
        env_cold_reset_requested(),
        None,
        adapter,
        root,
    )
}

pub(crate) fn dev_app_with_control<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    dev_opts: DevCommandOptions,
    cold_reset: bool,
    live_reset_trigger: Option<Arc<AtomicBool>>,
    adapter: &dyn TargetToolchainAdapter,
    root: &Path,
) -> u8 {
    if dev_opts.hotpatch {
        return ctx.fail(
            "dev",
            EXIT_USAGE_OR_CONTRACT,
            "hotpatch_withdrawn",
            "`--hotpatch` (self-built dylib Level 2 sub-500ms hot-patching) was withdrawn per ADR-0053; `is dev` runs Level 1 <=50ms external asset/token/i18n hot reload plus Action-Log state-preserving incremental restart",
            Some("Run `is dev` without `--hotpatch`."),
            Some(json!({
                "adr": "ADR-0053",
                "supported_mode": HONEST_DEV_RELOAD_MODE,
            })),
        );
    }

    if matches!(dev_opts.target, DevTarget::Esp32 | DevTarget::Embedded) {
        return crate::commands::hardware::toolchain::run_hardware_dev_session(
            ctx, &dev_opts, root,
        );
    }

    let state_path = dev_opts
        .state_file
        .unwrap_or_else(|| root.join(".scratch/dev-reload-state.json"));
    let restore_status = match prepare_dev_snapshot(&state_path, cold_reset, ctx.stderr) {
        Ok(status) => status,
        Err(err) => {
            return ctx.fail("dev", EXIT_DEV_FAILURE, "dev_reload_error", err, None, None);
        }
    };
    let restored = restore_status.snapshot();

    let mut relay = if dev_opts.qr {
        match PreviewRelayHandle::start(PreviewRelayConfig {
            host: dev_opts.host.clone(),
            port: dev_opts.port,
            usb: dev_opts.usb,
            allow_wildcard_bind: dev_opts.allow_wildcard_bind,
            token: None,
            discovery_dir: None,
            app_name: Some(
                dev_opts
                    .example
                    .clone()
                    .or_else(|| dev_opts.bin.clone())
                    .or_else(|| dev_opts.package.clone())
                    .unwrap_or_else(|| "daypulse".to_string()),
            ),
        }) {
            Ok(handle) => Some(handle),
            Err(err) => {
                return ctx.fail(
                    "dev",
                    EXIT_DEV_FAILURE,
                    "preview_relay_error",
                    err,
                    None,
                    None,
                );
            }
        }
    } else {
        None
    };

    let _usb_guard = if dev_opts.qr && dev_opts.usb && !dev_opts.once {
        relay.as_ref().map(|h| {
            let guard = usb_forward::UsbForwardGuard::start(
                h.local_port(),
                &usb_forward::SystemUsbForwardBackend,
            );
            if !ctx.as_json {
                for line in &guard.status().messages {
                    let _ = writeln!(ctx.stdout, "  {line}");
                }
            }
            guard
        })
    } else {
        None
    };

    let bridge_report = if dev_opts.qr {
        Some(detect_custom_native_bridges(root))
    } else {
        None
    };

    let mut devtools = if dev_opts.devtools {
        let uri = relay.as_ref().map(|h| h.uri_string());
        match devtools_host::start_devtools_host(dev_opts.devtools_port, uri) {
            Ok(srv) => {
                if !ctx.as_json {
                    let _ = write!(
                        ctx.stdout,
                        "{}",
                        devtools_host::format_devtools_banner(&srv)
                    );
                }
                Some(srv)
            }
            Err(err) => {
                return ctx.fail(
                    "dev",
                    EXIT_DEV_FAILURE,
                    "devtools_server_error",
                    err,
                    None,
                    None,
                );
            }
        }
    } else {
        None
    };

    if let Some(handle) = &relay {
        if !ctx.as_json {
            let _ = write!(ctx.stdout, "{}", handle.format_banner());
            if let Some(notice) = bridge_report
                .as_ref()
                .and_then(format_custom_bridge_fallback_notice)
            {
                let _ = write!(ctx.stdout, "{notice}");
            }
        }
        if !dev_opts.once {
            let _ = handle.notify_rebuilding(
                "rebuilding workspace (incremental Rust compile + Action-Log state-preserving restart)",
            );
        }
    }

    let opts = RunPlanOptions {
        target: dev_opts.target,
        device: dev_opts.device,
        release: false,
        dev_reload_state: Some(state_path.clone()),
        swift_only_fast_path: false,
        package: dev_opts.package,
        bin: dev_opts.bin,
        example: dev_opts.example,
    };

    let mut steps = match adapter.plan_run(&opts, root) {
        Ok(s) => s,
        Err(err) => {
            return ctx.fail("dev", EXIT_DEV_FAILURE, "plan_failed", err, None, None);
        }
    };

    if let Some(handle) = &relay {
        let ipc_env = handle.child_ipc_env();
        for step in &mut steps {
            step.env.extend(ipc_env.iter().cloned());
        }
    }

    if dev_opts.once {
        let mut human = String::new();
        for (idx, step) in steps.iter().enumerate() {
            human.push_str(&format!(
                "[{}/{}] {} -> {} {}\n",
                idx + 1,
                steps.len(),
                step.label,
                step.program,
                step.args.join(" ")
            ));
        }
        let is_cold_fallback = restore_status.cold_fallback_reason().is_some();
        let is_cold_reset = matches!(restore_status, SnapshotRestoreStatus::ColdReset(_));
        human.push_str(&format!(
            "State-preserving dev reload ready (mode={HONEST_DEV_RELOAD_MODE}, route=`{}`, revision={}, state={})\n",
            restored.active_route,
            restored.kernel_revision,
            state_path.display()
        ));
        let mut payload = json!({
            "dry_run": true,
            "hot_reload_mode": HONEST_DEV_RELOAD_MODE,
            "level1_asset_hot_reload": true,
            "action_log_state_preserving_restart": true,
            "steps": steps,
            "reload_route": restored.active_route,
            "reload_revision": restored.kernel_revision,
            "cold_reset": is_cold_reset,
            "cold_fallback": is_cold_fallback,
        });
        if let Some(reason) = restore_status.cold_fallback_reason() {
            payload["cold_fallback_reason"] = json!(reason);
        }
        if let Some(handle) = &relay {
            payload["preview_relay"] = json!({
                "uri": handle.uri_string(),
                "port": handle.local_port(),
                "usb": dev_opts.usb,
                "qr_version": handle.qr_code().version(),
                "discovery_endpoint": handle.discovery_endpoint(),
                "custom_native_bridges": bridge_report,
            });
        }
        if let Some(dt) = &devtools {
            payload["devtools"] = devtools_host::devtools_json_summary(dt);
        }
        return ctx.succeed("dev", payload, &human);
    }

    let code = if relay.is_some() || devtools.is_some() {
        let watch_root = dev_opts.watch.clone().unwrap_or_else(|| root.to_path_buf());
        let mut watcher = watch::WorkspaceWatcher::new(watch_root, watch::DEFAULT_DEBOUNCE);
        let rc = loop_runner::run_qr_dev_loop(
            ctx,
            &steps,
            adapter,
            root,
            relay.as_mut(),
            devtools.as_ref(),
            &mut watcher,
            &state_path,
            live_reset_trigger,
        );
        if let Some(h) = &mut relay {
            h.stop();
        }
        if let Some(dt) = &mut devtools {
            dt.stop();
        }
        rc
    } else {
        loop_runner::run_steps(ctx, "dev", &steps, false, adapter, root)
    };
    if !ctx.as_json && code == EXIT_OK {
        let _ = writeln!(
            ctx.stdout,
            "State-preserving dev reload ready (mode={HONEST_DEV_RELOAD_MODE}, route=`{}`, revision={}, state={})",
            restored.active_route,
            restored.kernel_revision,
            state_path.display()
        );
    }
    code
}

/// Executes `is package --target <...> [--dry-run]`.
pub fn package_app<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    target: DevTarget,
    dry_run: bool,
) -> u8 {
    package_app_with(
        ctx,
        target,
        dry_run,
        &SystemToolchainAdapter,
        &workspace_root(),
    )
}

pub fn package_app_with<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    target: DevTarget,
    dry_run: bool,
    adapter: &dyn TargetToolchainAdapter,
    root: &Path,
) -> u8 {
    let steps = match adapter.plan_package(target, root) {
        Ok(s) => s,
        Err(err) => {
            return ctx.fail("package", EXIT_DEV_FAILURE, "plan_failed", err, None, None);
        }
    };
    loop_runner::run_steps(ctx, "package", &steps, dry_run, adapter, root)
}

pub fn execute_plan_with<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    cmd_name: &str,
    opts: &RunPlanOptions,
    dry_run: bool,
    adapter: &dyn TargetToolchainAdapter,
    root: &Path,
) -> u8 {
    let steps = match adapter.plan_run(opts, root) {
        Ok(s) => s,
        Err(err) => {
            return ctx.fail(cmd_name, EXIT_DEV_FAILURE, "plan_failed", err, None, None);
        }
    };
    loop_runner::run_steps(ctx, cmd_name, &steps, dry_run, adapter, root)
}
