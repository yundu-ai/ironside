use std::fs;
use std::io::Write;

use ironside_core::agent::ActionLogOutcome;
use ironside_devtools::{export_chrome_trace_json, read_trace_ndjson_file, summarize_trace};
use ironside_kernel::parse_action_log_ndjson;
use ironside_protocol::cli::{EXIT_INTERNAL, EXIT_USAGE_OR_CONTRACT};
use serde_json::json;

use crate::cli::args::TraceCommand;
use crate::cli::output::IoContext;

pub fn run<O: Write, E: Write>(ctx: &mut IoContext<'_, O, E>, action: TraceCommand) -> u8 {
    match action {
        TraceCommand::Summary { file } => {
            let records = match read_trace_ndjson_file(&file) {
                Ok(r) => r,
                Err(err) => {
                    return ctx.fail(
                        "trace.summary",
                        EXIT_USAGE_OR_CONTRACT,
                        "read_failed",
                        format!("failed to read `{}`: {err}", file.display()),
                        None,
                        None,
                    );
                }
            };
            let summary = summarize_trace(&records);
            let mut human = format!(
                "Trace summary for {} ({} events):\n",
                file.display(),
                records.len()
            );
            let mut layers = Vec::with_capacity(summary.len());
            for row in &summary {
                human.push_str(&format!(
                    "  - {:<14} count={:<6} total_us={:<10} max_us={}\n",
                    row.layer, row.event_count, row.total_duration_us, row.max_duration_us
                ));
                layers.push(json!({
                    "layer": row.layer,
                    "count": row.event_count,
                    "timed_count": row.timed_count,
                    "total_duration_us": row.total_duration_us,
                    "max_duration_us": row.max_duration_us,
                }));
            }
            ctx.succeed(
                "trace.summary",
                json!({
                    "file": file.display().to_string(),
                    "event_count": records.len(),
                    "layers": layers,
                }),
                &human,
            )
        }
        TraceCommand::Export { file, out } => {
            let records = match read_trace_ndjson_file(&file) {
                Ok(r) => r,
                Err(err) => {
                    return ctx.fail(
                        "trace.export",
                        EXIT_USAGE_OR_CONTRACT,
                        "read_failed",
                        format!("failed to read `{}`: {err}", file.display()),
                        None,
                        None,
                    );
                }
            };
            let chrome_json = export_chrome_trace_json(&records);
            if let Err(err) = fs::write(&out, &chrome_json) {
                return ctx.fail(
                    "trace.export",
                    EXIT_INTERNAL,
                    "write_failed",
                    format!("failed to write `{}`: {err}", out.display()),
                    None,
                    None,
                );
            }
            ctx.succeed(
                "trace.export",
                json!({
                    "source": file.display().to_string(),
                    "out": out.display().to_string(),
                    "event_count": records.len(),
                    "bytes": chrome_json.len(),
                }),
                &format!(
                    "Exported {} events to {} ({} bytes)\n",
                    records.len(),
                    out.display(),
                    chrome_json.len()
                ),
            )
        }
        TraceCommand::Replay { file, revision } => {
            let raw = match fs::read_to_string(&file) {
                Ok(content) => content,
                Err(err) => {
                    return ctx.fail(
                        "trace.replay",
                        EXIT_USAGE_OR_CONTRACT,
                        "read_failed",
                        format!("failed to read `{}`: {err}", file.display()),
                        None,
                        None,
                    );
                }
            };
            let entries = match parse_action_log_ndjson(&raw) {
                Ok(e) => e,
                Err(err) => {
                    return ctx.fail(
                        "trace.replay",
                        EXIT_USAGE_OR_CONTRACT,
                        "invalid_action_log",
                        err,
                        Some("Ensure the file is valid Ironside ActionLog NDJSON."),
                        None,
                    );
                }
            };
            let filtered: Vec<_> = match revision {
                Some(max_rev) => entries
                    .into_iter()
                    .filter(|e| e.revision_after.value() <= max_rev)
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
            let human = format!(
                "Replayed {} entries from {} (applied={}, final_revision={})\n",
                filtered.len(),
                file.display(),
                applied,
                last_rev
            );
            ctx.succeed(
                "trace.replay",
                json!({
                    "file": file.display().to_string(),
                    "target_revision": revision,
                    "entry_count": filtered.len(),
                    "applied_count": applied,
                    "final_revision": last_rev,
                    "entries": filtered,
                }),
                &human,
            )
        }
    }
}
