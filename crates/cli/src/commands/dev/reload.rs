//! Script-free, Action-Log-backed State-Preserving Dev Reload snapshots for `is dev`
//! (ADR-0034 / ADR-0053).
//!
//! Strictly limited to development builds; `--release` and `is package` strip all dev reload hooks.

use std::fs;
use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Current JSON snapshot schema version for [`DevReloadSnapshot`].
pub const SNAPSHOT_SCHEMA_VERSION: u32 = 1;

/// Environment variable allowing one-click cold reset on `is dev` startup (`1` / `true` / `yes`).
pub const ENV_DEV_RESET_STATE: &str = "IRONSIDE_DEV_RESET_STATE";

/// Deterministic snapshot persisted across `is dev` incremental rebuild restarts.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DevReloadSnapshot {
    pub schema_version: u32,
    pub kernel_revision: u64,
    pub active_route: String,
    pub scroll_offset_y: f32,
    pub draft_text: String,
    pub action_log_tail: Vec<Value>,
}

impl Default for DevReloadSnapshot {
    fn default() -> Self {
        Self {
            schema_version: SNAPSHOT_SCHEMA_VERSION,
            kernel_revision: 0,
            active_route: "today".to_string(),
            scroll_offset_y: 0.0,
            draft_text: String::new(),
            action_log_tail: Vec::new(),
        }
    }
}

/// Outcome of restoring or resetting a persisted [`DevReloadSnapshot`] on `is dev` startup/restart.
#[derive(Debug, Clone, PartialEq)]
pub enum SnapshotRestoreStatus {
    /// No prior snapshot existed on disk; created a fresh initial snapshot.
    Fresh(DevReloadSnapshot),
    /// Loaded and validated an existing snapshot cleanly.
    Restored(DevReloadSnapshot),
    /// Snapshot was unreadable, used an incompatible schema version, or contained malformed
    /// `Action Log` entries; safely cold-fell back to a clean initial snapshot.
    ColdFallback {
        snapshot: DevReloadSnapshot,
        reason: String,
        diagnostic: String,
    },
    /// Explicitly cleared and re-initialized via one-click cold reset.
    ColdReset(DevReloadSnapshot),
}

impl SnapshotRestoreStatus {
    pub fn snapshot(&self) -> &DevReloadSnapshot {
        match self {
            Self::Fresh(s)
            | Self::Restored(s)
            | Self::ColdFallback { snapshot: s, .. }
            | Self::ColdReset(s) => s,
        }
    }

    pub fn diagnostic(&self) -> Option<&str> {
        match self {
            Self::ColdFallback { diagnostic, .. } => Some(diagnostic.as_str()),
            Self::Fresh(_) | Self::Restored(_) | Self::ColdReset(_) => None,
        }
    }

    pub fn cold_fallback_reason(&self) -> Option<&str> {
        match self {
            Self::ColdFallback { reason, .. } => Some(reason.as_str()),
            Self::Fresh(_) | Self::Restored(_) | Self::ColdReset(_) => None,
        }
    }
}

/// Returns true when the environment requests an explicit cold reset on `is dev` launch.
pub fn env_cold_reset_requested() -> bool {
    std::env::var(ENV_DEV_RESET_STATE).is_ok_and(|raw| {
        matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes"
        )
    })
}

/// Atomically writes `snapshot` to `path` via a sibling temporary file + rename.
pub fn save_reload_snapshot(path: &Path, snapshot: &DevReloadSnapshot) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("create dev-reload parent dir failed: {e}"))?;
    }
    let bytes = serde_json::to_vec_pretty(snapshot)
        .map_err(|e| format!("serialize dev-reload snapshot failed: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, &bytes).map_err(|e| format!("write temp dev-reload snapshot failed: {e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("commit dev-reload snapshot failed: {e}"))?;
    Ok(())
}

/// Loads and validates a persisted [`DevReloadSnapshot`] on dev-mode restart.
pub fn load_reload_snapshot(path: &Path) -> Result<Option<DevReloadSnapshot>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let raw =
        fs::read_to_string(path).map_err(|e| format!("read dev-reload snapshot failed: {e}"))?;
    let snap: DevReloadSnapshot =
        serde_json::from_str(&raw).map_err(|e| format!("parse dev-reload snapshot failed: {e}"))?;
    if snap.schema_version != SNAPSHOT_SCHEMA_VERSION {
        return Err(format!(
            "unsupported dev-reload snapshot schema_version: {} (expected {})",
            snap.schema_version, SNAPSHOT_SCHEMA_VERSION
        ));
    }
    for (idx, entry) in snap.action_log_tail.iter().enumerate() {
        let valid_action = entry
            .as_object()
            .and_then(|obj| obj.get("action"))
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        if !valid_action {
            return Err(format!(
                "invalid Action-Log entry at index {idx}: expected JSON object with non-empty string `action` field"
            ));
        }
    }
    Ok(Some(snap))
}

/// Removes any persisted dev-reload snapshot file on disk.
pub fn clear_reload_snapshot(path: &Path) -> Result<(), String> {
    if path.exists() {
        fs::remove_file(path).map_err(|e| format!("remove dev-reload snapshot failed: {e}"))?;
    }
    Ok(())
}

/// One-click cold reset: clears any stale persisted snapshot and writes a clean initial snapshot.
pub fn reset_reload_snapshot(path: &Path) -> Result<DevReloadSnapshot, String> {
    clear_reload_snapshot(path)?;
    let fresh = DevReloadSnapshot::default();
    save_reload_snapshot(path, &fresh)?;
    Ok(fresh)
}

/// Loads a persisted snapshot or safely cold-falls back to a clean initial snapshot on schema
/// incompatibility or corruption without crashing dev startup.
pub fn load_or_cold_fallback(path: &Path) -> Result<SnapshotRestoreStatus, String> {
    match load_reload_snapshot(path) {
        Ok(Some(snap)) => Ok(SnapshotRestoreStatus::Restored(snap)),
        Ok(None) => {
            let fresh = DevReloadSnapshot::default();
            let _ = save_reload_snapshot(path, &fresh);
            Ok(SnapshotRestoreStatus::Fresh(fresh))
        }
        Err(reason) => {
            let diagnostic = format!(
                "warning[dev_reload_cold_fallback]: unable to restore dev reload snapshot `{}` ({reason}); resetting to clean initial state (revision=0)",
                path.display()
            );
            let snapshot = reset_reload_snapshot(path)?;
            Ok(SnapshotRestoreStatus::ColdFallback {
                snapshot,
                reason,
                diagnostic,
            })
        }
    }
}

/// Initializes, restores, cold-falls back, or explicitly cold-resets `state_path`, emitting
/// clear human diagnostics to `stderr` whenever cold fallback or cold reset occurs.
pub fn prepare_dev_snapshot<E: Write>(
    state_path: &Path,
    cold_reset: bool,
    stderr: &mut E,
) -> Result<SnapshotRestoreStatus, String> {
    if cold_reset {
        let fresh = reset_reload_snapshot(state_path)?;
        let _ = writeln!(
            stderr,
            "info[dev_reload_cold_reset]: cleared persisted snapshot `{}` and started clean (revision=0)",
            state_path.display()
        );
        return Ok(SnapshotRestoreStatus::ColdReset(fresh));
    }
    let status = load_or_cold_fallback(state_path)?;
    if let Some(diag) = status.diagnostic() {
        let _ = writeln!(stderr, "{diag}");
    }
    Ok(status)
}
