//! Reusable headless CLI command implementations for `ironside-inspector`.

use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use ironside_core::agent::ActionLogOutcome;
use ironside_core::agent::Revision;
use ironside_kernel::parse_action_log_ndjson;
use serde_json::{Value, json};

use crate::discovery::{DiscoveryEntry, DiscoveryRegistry};
use crate::doctor::{FrameAnalyzer, TreeDoctor, UiDebugSnapshot};
use crate::inspector_tui::InspectorViewData;
use crate::mcp_inspector::{InspectorRpcState, handle_inspector_jsonrpc};
use crate::session::{query_live_endpoint_with_params, send_raw_jsonrpc_to_endpoint};
use crate::time_travel::TimeTravelReplayer;
use crate::trace::{
    export_chrome_trace_json, read_trace_ndjson, read_trace_ndjson_file, summarize_trace,
};

/// Returns a [`DiscoveryRegistry`] rooted at `dir` or the platform default directory.
pub fn registry_for(dir: Option<PathBuf>) -> DiscoveryRegistry {
    match dir {
        Some(path) => DiscoveryRegistry::new(path),
        None => DiscoveryRegistry::default(),
    }
}

/// Resolves a target Debug Mode process by PID or picks the first live discovered entry.
pub fn resolve_live_entry(
    pid: Option<u32>,
    dir: Option<PathBuf>,
) -> Result<DiscoveryEntry, String> {
    let reg = registry_for(dir);
    let entries = reg
        .list()
        .map_err(|err| format!("failed to read discovery registry: {err}"))?;
    match pid {
        Some(target) => entries
            .into_iter()
            .find(|e| e.pid == target)
            .ok_or_else(|| format!("no Debug Mode app found with PID {target}")),
        None => entries
            .into_iter()
            .next()
            .ok_or_else(|| format!("no Debug Mode apps found in {}", reg.dir().display())),
    }
}

/// Lists discovered Debug Mode applications from the local discovery registry.
pub fn cmd_list(dir: Option<PathBuf>, prune: bool) -> Result<(), String> {
    let reg = registry_for(dir);
    if prune {
        let pruned = reg
            .prune_stale()
            .map_err(|err| format!("failed to prune stale entries: {err}"))?;
        if !pruned.is_empty() {
            println!("Pruned {} stale entry(ies): {:?}", pruned.len(), pruned);
        }
    }
    let entries = reg
        .list()
        .map_err(|err| format!("failed to read discovery registry: {err}"))?;
    if entries.is_empty() {
        println!(
            "No Debug Mode Ironside apps found in {}",
            reg.dir().display()
        );
        return Ok(());
    }
    println!("{:<10} {:<24} {:<16} ENDPOINT", "PID", "APP", "PROTOCOL");
    for entry in entries {
        println!(
            "{:<10} {:<24} {:<16} {}",
            entry.pid, entry.app_name, entry.protocol_version, entry.endpoint
        );
    }
    Ok(())
}

/// Attaches read-only to a running Debug Mode application in the requested inspection mode.
pub fn cmd_attach(
    pid: Option<u32>,
    dir: Option<PathBuf>,
    show_events: bool,
    mode: &str,
    frame: Option<u64>,
) -> Result<(), String> {
    let entry = resolve_live_entry(pid, dir)?;
    let effective_mode = if show_events && mode.eq_ignore_ascii_case("summary") {
        "events"
    } else {
        mode
    };
    let (method, params) = match effective_mode.to_ascii_lowercase().as_str() {
        "summary" => ("debug/summary", json!({})),
        "events" => ("debug/events", json!({})),
        "frames" => ("debug/frames", json!({})),
        "doctor" => ("debug/doctor", json!({})),
        "tree" => ("debug/tree", json!({})),
        "explain-frame" | "explain_frame" => (
            "debug/explain_frame",
            match frame {
                Some(fid) => json!({ "frame_id": fid }),
                None => json!({}),
            },
        ),
        other => {
            return Err(format!(
                "unsupported attach mode `{other}` (expected one of: summary, events, frames, doctor, tree, explain-frame)"
            ));
        }
    };

    let payload = query_live_endpoint_with_params(&entry.endpoint, method, params)?;
    let pretty = serde_json::to_string_pretty(&payload)
        .map_err(|err| format!("failed to format JSON: {err}"))?;
    println!(
        "Attached (read-only, mode={effective_mode}) to {} (PID {}, {}):\n{pretty}",
        entry.app_name, entry.pid, entry.endpoint
    );
    Ok(())
}

/// Runs `TreeDoctor` on an offline `UiDebugSnapshot` JSON file or `FrameAnalyzer` on an
/// `.ironside-trace` NDJSON file.
pub fn cmd_doctor(input: &Path, output_json: bool) -> Result<(), String> {
    let raw = fs::read_to_string(input)
        .map_err(|err| format!("failed to read `{}`: {err}", input.display()))?;

    if let Ok(snapshot) = serde_json::from_str::<UiDebugSnapshot>(&raw) {
        let findings = TreeDoctor::diagnose(&snapshot);
        if output_json {
            let doc = json!({
                "mode": "tree_doctor",
                "widget_count": snapshot.widget_count,
                "finding_count": findings.len(),
                "findings": findings,
            });
            println!(
                "{}",
                serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".into())
            );
            return Ok(());
        }
        println!(
            "TreeDoctor ({} widget(s), viewport {:.0}x{:.0}): {} finding(s)",
            snapshot.widget_count,
            snapshot.viewport[0],
            snapshot.viewport[1],
            findings.len()
        );
        for finding in &findings {
            let wid = finding
                .widget_id
                .map(|id| format!(" widget=#{id}"))
                .unwrap_or_default();
            let key = finding
                .semantic_key
                .as_deref()
                .map(|k| format!(" key={k}"))
                .unwrap_or_default();
            println!(
                "  [{:?}] {}{wid}{key}: {}",
                finding.severity, finding.code, finding.summary
            );
            println!("    suggestion: {}", finding.suggestion);
        }
        return Ok(());
    }

    let records = read_trace_ndjson(&raw).map_err(|trace_err| {
        format!(
            "`{}` is neither a UiDebugSnapshot JSON nor a valid .ironside-trace NDJSON ({trace_err})",
            input.display()
        )
    })?;
    let frames = FrameAnalyzer::analyze(&records);
    if output_json {
        let doc = json!({
            "mode": "frame_analyzer",
            "frame_count": frames.len(),
            "frames": frames,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".into())
        );
        return Ok(());
    }

    println!(
        "{:<8} {:>8} {:>10} {:>10} {:>10} {:>9} {:>8} FLAGS",
        "FRAME", "EVENTS", "TOTAL_US", "LAYOUT_US", "RENDER_US", "SIGNALS", "DRAWS"
    );
    for frame in &frames {
        let mut flags = Vec::new();
        if frame.jank_60fps {
            flags.push("JANK_60");
        } else if frame.jank_120fps {
            flags.push("JANK_120");
        }
        if frame.signal_storm {
            flags.push("SIGNAL_STORM");
        }
        let flag_str = if flags.is_empty() {
            "OK".to_string()
        } else {
            flags.join(",")
        };
        println!(
            "{:<8} {:>8} {:>10} {:>10} {:>10} {:>9} {:>8} {}",
            frame.frame_id,
            frame.event_count,
            frame.total_us,
            frame.layout_us,
            frame.render_us,
            frame.signal_writes,
            frame.draw_calls,
            flag_str
        );
    }
    Ok(())
}

fn is_jsonrpc_notification(line: &str) -> bool {
    let Ok(val) = serde_json::from_str::<Value>(line) else {
        return false;
    };
    val.is_object() && val.get("method").is_some() && val.get("id").is_none()
}

/// Runs a line-delimited MCP `2026-07-28` / JSON-RPC 2.0 server over arbitrary `BufRead` / `Write`
/// streams, proxying live requests when `live_endpoint` is `Some` or serving offline state otherwise.
pub fn run_mcp_stdio_io<R: BufRead, W: Write>(
    reader: R,
    writer: &mut W,
    live_endpoint: Option<&str>,
    offline_state: &InspectorRpcState,
) -> Result<(), String> {
    for line_res in reader.lines() {
        let line = line_res.map_err(|err| format!("failed to read stdin line: {err}"))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if is_jsonrpc_notification(trimmed) {
            continue;
        }

        let response = match live_endpoint {
            Some(endpoint) => match send_raw_jsonrpc_to_endpoint(endpoint, trimmed) {
                Ok(resp) => resp,
                Err(err) => {
                    let id = serde_json::from_str::<Value>(trimmed)
                        .ok()
                        .and_then(|v| v.get("id").cloned())
                        .unwrap_or(Value::Null);
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": -32000, "message": err },
                    })
                }
            },
            None => handle_inspector_jsonrpc(offline_state, trimmed),
        };

        let encoded = serde_json::to_string(&response)
            .map_err(|err| format!("failed to serialize JSON-RPC response: {err}"))?;
        writeln!(writer, "{encoded}")
            .map_err(|err| format!("failed to write stdout line: {err}"))?;
        writer
            .flush()
            .map_err(|err| format!("failed to flush stdout: {err}"))?;
    }
    Ok(())
}

/// Runs the headless `mcp-stdio` MCP `2026-07-28` server on standard input/output.
pub fn cmd_mcp_stdio(
    pid: Option<u32>,
    dir: Option<PathBuf>,
    trace: Option<PathBuf>,
    snapshot: Option<PathBuf>,
) -> Result<(), String> {
    let has_offline_inputs = trace.is_some() || snapshot.is_some();
    let live_endpoint = if pid.is_some() {
        Some(resolve_live_entry(pid, dir)?.endpoint)
    } else if !has_offline_inputs {
        resolve_live_entry(None, dir)
            .ok()
            .map(|entry| entry.endpoint)
    } else {
        None
    };

    let records = match trace {
        Some(path) => read_trace_ndjson_file(&path)?,
        None => Vec::new(),
    };
    let ui_snapshot = match snapshot {
        Some(path) => {
            let raw = fs::read_to_string(&path)
                .map_err(|err| format!("failed to read `{}`: {err}", path.display()))?;
            let parsed: UiDebugSnapshot = serde_json::from_str(&raw).map_err(|err| {
                format!("invalid UiDebugSnapshot JSON `{}`: {err}", path.display())
            })?;
            Some(parsed)
        }
        None => None,
    };

    let offline_state = InspectorRpcState::new(records, ui_snapshot);
    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    run_mcp_stdio_io(
        stdin.lock(),
        &mut stdout,
        live_endpoint.as_deref(),
        &offline_state,
    )
}

/// Converts an `.ironside-trace` NDJSON file into Perfetto / Chrome Trace Event JSON.
pub fn cmd_trace_export(input: &Path, output: &Path) -> Result<(), String> {
    let records = read_trace_ndjson_file(input)?;
    let chrome_json = export_chrome_trace_json(&records);
    fs::write(output, chrome_json)
        .map_err(|err| format!("failed to write `{}`: {err}", output.display()))?;
    println!(
        "Exported {} trace event(s) -> {}",
        records.len(),
        output.display()
    );
    Ok(())
}

/// Prints a per-layer event count and total duration summary table for a trace file.
pub fn cmd_trace_summary(input: &Path) -> Result<(), String> {
    let records = read_trace_ndjson_file(input)?;
    let summaries = summarize_trace(&records);
    println!(
        "{:<14} {:>10} {:>10} {:>14} {:>12}",
        "LAYER", "EVENTS", "TIMED", "TOTAL_US", "MAX_US"
    );
    let mut total_events = 0usize;
    let mut total_duration = 0u64;
    for row in &summaries {
        total_events += row.event_count;
        total_duration = total_duration.saturating_add(row.total_duration_us);
        println!(
            "{:<14} {:>10} {:>10} {:>14} {:>12}",
            row.layer, row.event_count, row.timed_count, row.total_duration_us, row.max_duration_us
        );
    }
    println!(
        "{:<14} {:>10} {:>10} {:>14} {:>12}",
        "TOTAL", total_events, "-", total_duration, "-"
    );
    Ok(())
}

fn outcome_label(outcome: &ActionLogOutcome) -> &'static str {
    match outcome {
        ActionLogOutcome::Applied { .. } => "applied",
        ActionLogOutcome::PendingApproval { .. } => "pending_approval",
        ActionLogOutcome::ApprovalDecided { .. } => "approval_decided",
        ActionLogOutcome::Rejected { .. } => "rejected",
    }
}

/// Inspects ActionLog entries up to an optional target Revision.
pub fn cmd_inspect_snapshot(action_log: &Path, revision: Option<u64>) -> Result<(), String> {
    let raw = fs::read_to_string(action_log)
        .map_err(|err| format!("failed to read `{}`: {err}", action_log.display()))?;
    let replayer = TimeTravelReplayer::from_ndjson(&raw)?;
    let max_rev = replayer.max_revision();
    let target = revision.map(Revision::new).unwrap_or(max_rev);
    if target > max_rev {
        return Err(format!(
            "requested revision {target} exceeds log max revision {max_rev}"
        ));
    }

    let entries = replayer.entries_up_to(target);
    println!(
        "ActionLog snapshot: target={} max={} entries={}/{}",
        target,
        max_rev,
        entries.len(),
        replayer.entries().len()
    );
    println!(
        "{:<6} {:<16} {:<18} {:<24} {:<18} PATCH_OPS",
        "SEQ", "REVISION", "ACTOR", "ACTION", "OUTCOME"
    );
    for entry in &entries {
        let patch_ops = entry.patch.as_ref().map_or(0, |p| p.operations.len());
        println!(
            "{:<6} {:<16} {:<18} {:<24} {:<18} {}",
            entry.seq,
            format!("{}->{}", entry.revision_before, entry.revision_after),
            entry.actor.id,
            entry.action,
            outcome_label(&entry.outcome),
            patch_ops
        );
    }
    Ok(())
}

/// Loads discovery, trace, and action-log artifacts for the TUI Inspector.
pub fn load_tui_data(
    dir: Option<PathBuf>,
    trace: Option<PathBuf>,
    action_log: Option<PathBuf>,
) -> Result<InspectorViewData, String> {
    let reg = registry_for(dir);
    let apps = reg
        .list()
        .map_err(|err| format!("failed to read discovery registry: {err}"))?;
    let trace_records = match trace {
        Some(path) => read_trace_ndjson_file(path)?,
        None => Vec::new(),
    };
    let action_entries = match action_log {
        Some(path) => {
            let raw = fs::read_to_string(&path)
                .map_err(|err| format!("failed to read `{}`: {err}", path.display()))?;
            parse_action_log_ndjson(&raw)?
        }
        None => Vec::new(),
    };
    Ok(InspectorViewData {
        apps,
        trace_records,
        action_entries,
    })
}
