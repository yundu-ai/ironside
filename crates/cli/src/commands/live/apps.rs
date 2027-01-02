use std::io::Write;
use std::path::PathBuf;

use ironside_devtools::cli_commands::{registry_for, resolve_live_entry};
use ironside_devtools::discovery::DiscoveryEntry;
use ironside_protocol::cli::{EXIT_INTERNAL, EXIT_USAGE_OR_CONTRACT};
use serde_json::json;

use crate::cli::args::AppsCommand;
use crate::cli::output::IoContext;

/// Resolves a live local endpoint either from explicit `--endpoint`, `--pid`, or the first discovered app.
pub fn resolve_endpoint(
    pid: Option<u32>,
    endpoint: Option<String>,
    discovery_dir: Option<PathBuf>,
) -> Result<(String, Option<DiscoveryEntry>), String> {
    if let Some(ep) = endpoint {
        return Ok((ep, None));
    }
    let entry = resolve_live_entry(pid, discovery_dir)?;
    let ep = entry.endpoint.clone();
    Ok((ep, Some(entry)))
}

pub fn run<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    action: AppsCommand,
    discovery_dir: Option<PathBuf>,
) -> u8 {
    let reg = registry_for(discovery_dir);
    match action {
        AppsCommand::List { prune } => {
            let pruned = if prune {
                match reg.prune_stale() {
                    Ok(p) => p,
                    Err(err) => {
                        return ctx.fail(
                            "apps.list",
                            EXIT_INTERNAL,
                            "prune_failed",
                            format!("failed to prune stale discovery entries: {err}"),
                            None,
                            None,
                        );
                    }
                }
            } else {
                Vec::new()
            };
            let entries = match reg.list() {
                Ok(e) => e,
                Err(err) => {
                    return ctx.fail(
                        "apps.list",
                        EXIT_INTERNAL,
                        "discovery_failed",
                        format!("failed to read discovery registry: {err}"),
                        None,
                        None,
                    );
                }
            };
            let mut human = String::new();
            if !pruned.is_empty() {
                human.push_str(&format!("Pruned {} stale entry(ies).\n", pruned.len()));
            }
            if entries.is_empty() {
                human.push_str(&format!(
                    "No live Debug Mode Ironside apps found in {}.\n",
                    reg.dir().display()
                ));
            } else {
                human.push_str(&format!(
                    "{:<10} {:<24} {:<14} ENDPOINT\n",
                    "PID", "APP", "PROTOCOL"
                ));
                for e in &entries {
                    human.push_str(&format!(
                        "{:<10} {:<24} {:<14} {}\n",
                        e.pid, e.app_name, e.protocol_version, e.endpoint
                    ));
                }
            }
            ctx.succeed(
                "apps.list",
                json!({
                    "discovery_dir": reg.dir().display().to_string(),
                    "pruned_count": pruned.len(),
                    "count": entries.len(),
                    "apps": entries,
                }),
                &human,
            )
        }
        AppsCommand::Resolve { query } => {
            let entries = match reg.list() {
                Ok(e) => e,
                Err(err) => {
                    return ctx.fail(
                        "apps.resolve",
                        EXIT_INTERNAL,
                        "discovery_failed",
                        format!("failed to read discovery registry: {err}"),
                        None,
                        None,
                    );
                }
            };
            let parsed_pid = query.parse::<u32>().ok();
            let q_lower = query.to_ascii_lowercase();
            let matched = entries.into_iter().find(|e| {
                parsed_pid == Some(e.pid) || e.app_name.to_ascii_lowercase().contains(&q_lower)
            });
            match matched {
                Some(entry) => {
                    let human = format!(
                        "{} (pid={}) -> {}\n",
                        entry.app_name, entry.pid, entry.endpoint
                    );
                    ctx.succeed(
                        "apps.resolve",
                        serde_json::to_value(&entry).unwrap(),
                        &human,
                    )
                }
                None => ctx.fail(
                    "apps.resolve",
                    EXIT_USAGE_OR_CONTRACT,
                    "app_not_found",
                    format!("no live Debug Mode app matching `{query}`"),
                    Some("Run `is --json apps list` to inspect active PIDs and app names."),
                    None,
                ),
            }
        }
    }
}
