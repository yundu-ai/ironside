//! Non-blocking Live Preview relay, child process supervision, and honest file-watch reload loop
//! for `is dev --qr` (ADR-0042 / ADR-0053).
//!
//! - External assets / theme tokens / i18n JSON -> Level 1 in-place reload (`<= 50ms`, no restart).
//! - Rust source / manifest changes -> incremental compile + `Action Log` state-preserving restart.
//! - One-click cold reset -> wipes persisted snapshot and restarts child on clean initial state.

use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use ironside_devtools::DevToolsWebServer;
use ironside_protocol::cli::EXIT_OK;
use serde_json::json;

use crate::cli::output::IoContext;

use super::HONEST_DEV_RELOAD_MODE;
use super::adapter::{CommandStep, RunningChildProcess, TargetToolchainAdapter};
use super::devtools_host::devtools_json_summary;
use super::preview_relay::PreviewRelayHandle;
use super::reload::{SnapshotRestoreStatus, load_or_cold_fallback, reset_reload_snapshot};
use super::watch::{ReloadKind, WorkspaceWatcher};

const RELAY_PUMP_INTERVAL: Duration = Duration::from_millis(8);
const WATCH_POLL_INTERVAL: Duration = Duration::from_millis(60);
const DEVTOOLS_SYNC_INTERVAL: Duration = Duration::from_millis(250);

/// Supervises the child business app process while continuously pumping Live Preview TCP/IPC
/// frames, broadcasting live updates to Web DevTools, handling Level 1 asset hot reloads without
/// restarts, and performing honest incremental rebuilds with `Action Log` state-preserving
/// restarts (plus one-click cold reset).
#[allow(clippy::too_many_arguments)]
pub(super) fn run_qr_dev_loop<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    steps: &[CommandStep],
    adapter: &dyn TargetToolchainAdapter,
    root: &Path,
    mut relay: Option<&mut PreviewRelayHandle>,
    devtools: Option<&DevToolsWebServer>,
    watcher: &mut WorkspaceWatcher,
    state_path: &Path,
    cold_reset_trigger: Option<Arc<AtomicBool>>,
) -> u8 {
    let Some((run_step, prep_steps)) = steps.split_last() else {
        return ctx.succeed(
            "dev",
            json!({
                "dry_run": false,
                "hot_reload_mode": HONEST_DEV_RELOAD_MODE,
                "executed_steps": 0,
            }),
            "Completed 0 step(s).\n",
        );
    };

    for step in prep_steps {
        match adapter.execute_step(step, root) {
            Ok(0) => {}
            Ok(code) => {
                return ctx.fail(
                    "dev",
                    1,
                    "step_failed",
                    format!("step `{}` exited with status {code}", step.label),
                    None,
                    None,
                );
            }
            Err(err) => {
                return ctx.fail("dev", 1, "step_launch_error", err, None, None);
            }
        }
    }

    let mut child: Box<dyn RunningChildProcess> = match adapter.spawn_step(run_step, root) {
        Ok(c) => c,
        Err(err) => return ctx.fail("dev", 1, "step_launch_error", err, None, None),
    };

    let mut asset_reloads: u32 = 0;
    let mut restarts: u32 = 0;
    let mut cold_resets: u32 = 0;
    let mut cold_fallbacks: u32 = 0;
    let mut forwarded_total: usize = 0;
    let mut last_watch_poll = Instant::now();
    let mut last_devtools_sync = Instant::now();
    let final_code: i32;

    if let Some(dt) = devtools {
        dt.notify_reload_status("ready", "App running");
    }

    loop {
        if let Some(r) = relay.as_deref_mut() {
            forwarded_total = forwarded_total.saturating_add(r.pump_once());
        }

        if let Some(trigger) = &cold_reset_trigger
            && trigger.swap(false, Ordering::SeqCst)
        {
            if let Err(err) = reset_reload_snapshot(state_path) {
                let _ = writeln!(
                    ctx.stderr,
                    "warning[dev_reload_cold_reset]: failed to reset snapshot `{}`: {err}",
                    state_path.display()
                );
            }
            if let Some(dt) = devtools {
                dt.notify_reload_status("rebuilding", "Cold-resetting Action-Log state...");
            }
            if let Some(r) = relay.as_deref_mut() {
                let _ =
                    r.notify_rebuilding("cold-resetting Action-Log state and restarting cleanly");
                let _ = r.notify_shutdown();
            }
            let _ = child.kill_and_wait();
            match adapter.spawn_step(run_step, root) {
                Ok(next) => {
                    child = next;
                    cold_resets = cold_resets.saturating_add(1);
                    restarts = restarts.saturating_add(1);
                    if let Some(dt) = devtools {
                        dt.notify_reload_status("reloaded", "Cold reset complete");
                    }
                }
                Err(err) => {
                    return ctx.fail("dev", 1, "step_launch_error", err, None, None);
                }
            }
        }

        let now = Instant::now();
        if let Some(dt) = devtools
            && now.saturating_duration_since(last_devtools_sync) >= DEVTOOLS_SYNC_INTERVAL
        {
            last_devtools_sync = now;
            dt.sync_live_telemetry(&[], None);
        }

        if now.saturating_duration_since(last_watch_poll) >= WATCH_POLL_INTERVAL {
            last_watch_poll = now;
            if let Some(reload_kind) = watcher.poll(now) {
                match reload_kind {
                    ReloadKind::Level1AssetHotReload(paths) => {
                        let rels: Vec<String> =
                            paths.into_iter().map(|p| p.display().to_string()).collect();
                        let count = rels.len();
                        if let Some(r) = relay.as_deref_mut() {
                            let _ = r.notify_asset_reload(rels);
                        }
                        if let Some(dt) = devtools {
                            dt.notify_reload_status(
                                "reloaded",
                                format!("Level 1 hot-reloaded {count} asset(s)"),
                            );
                        }
                        asset_reloads = asset_reloads.saturating_add(1);
                    }
                    ReloadKind::IncrementalRebuild(_) => {
                        if let Some(dt) = devtools {
                            dt.notify_reload_status(
                                "rebuilding",
                                "Incremental Rust compile + Action-Log restart...",
                            );
                        }
                        if let Some(r) = relay.as_deref_mut() {
                            let _ = r.notify_rebuilding(
                                "rebuilding workspace (incremental Rust compile + Action-Log state-preserving restart)",
                            );
                            let _ = r.notify_shutdown();
                        }
                        let _ = child.kill_and_wait();
                        if let Ok(SnapshotRestoreStatus::ColdFallback { diagnostic, .. }) =
                            load_or_cold_fallback(state_path)
                        {
                            let _ = writeln!(ctx.stderr, "{diagnostic}");
                            cold_fallbacks = cold_fallbacks.saturating_add(1);
                        }
                        match adapter.spawn_step(run_step, root) {
                            Ok(next) => {
                                child = next;
                                restarts = restarts.saturating_add(1);
                                if let Some(dt) = devtools {
                                    dt.notify_reload_status(
                                        "reloaded",
                                        format!("Restart #{restarts} live"),
                                    );
                                }
                            }
                            Err(err) => {
                                return ctx.fail("dev", 1, "step_launch_error", err, None, None);
                            }
                        }
                    }
                }
            }
        }

        match child.try_wait() {
            Ok(Some(code)) => {
                if let Some(r) = relay.as_deref_mut() {
                    forwarded_total = forwarded_total.saturating_add(r.pump_once());
                }
                final_code = code;
                break;
            }
            Ok(None) => {}
            Err(err) => {
                let _ = child.kill_and_wait();
                return ctx.fail("dev", 1, "child_poll_error", err, None, None);
            }
        }

        std::thread::sleep(RELAY_PUMP_INTERVAL);
    }

    if final_code != 0 {
        return ctx.fail(
            "dev",
            1,
            "step_failed",
            format!("step `{}` exited with status {final_code}", run_step.label),
            None,
            None,
        );
    }

    let _ = EXIT_OK;
    let mut payload = json!({
        "dry_run": false,
        "hot_reload_mode": HONEST_DEV_RELOAD_MODE,
        "executed_steps": steps.len(),
        "preview_relay_forwarded": forwarded_total,
        "level1_asset_reloads": asset_reloads,
        "watch_restarts": restarts,
        "cold_resets": cold_resets,
        "cold_fallbacks": cold_fallbacks,
    });
    if let Some(dt) = devtools {
        payload["devtools"] = devtools_json_summary(dt);
    }
    ctx.succeed(
        "dev",
        payload,
        &format!(
            "Completed {} step(s) (mode={HONEST_DEV_RELOAD_MODE}, preview forwarded {forwarded_total} message(s), {asset_reloads} Level 1 asset reload(s), {restarts} state-preserving restart(s), {cold_resets} cold reset(s)).\n",
            steps.len()
        ),
    )
}

pub(super) fn run_steps<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    cmd_name: &str,
    steps: &[CommandStep],
    dry_run: bool,
    adapter: &dyn TargetToolchainAdapter,
    root: &Path,
) -> u8 {
    if dry_run {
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
        return ctx.succeed(cmd_name, json!({ "dry_run": true, "steps": steps }), &human);
    }

    for step in steps {
        match adapter.execute_step(step, root) {
            Ok(0) => {}
            Ok(code) => {
                return ctx.fail(
                    cmd_name,
                    1,
                    "step_failed",
                    format!("step `{}` exited with status {code}", step.label),
                    None,
                    None,
                );
            }
            Err(err) => {
                return ctx.fail(cmd_name, 1, "step_launch_error", err, None, None);
            }
        }
    }

    ctx.succeed(
        cmd_name,
        json!({ "dry_run": false, "executed_steps": steps.len() }),
        &format!("Completed {} step(s).\n", steps.len()),
    )
}
