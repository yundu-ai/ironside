//! Action-Log-backed two-layer State-Preserving Dev Reload persistence and replay
//! for business app processes running under `is dev --qr` (ADR-0034 / ADR-0042 / Ticket 04).

use std::fs;
use std::path::Path;

use ironside_core::agent::{ActionRequest, Actor};
use ironside_kernel::{AgentKernel, KernelApp};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Single recorded action entry persisted in the reload snapshot tail.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionReplayEntry {
    pub action: String,
    #[serde(default)]
    pub params: Value,
    #[serde(default)]
    pub actor_id: Option<String>,
}

/// Two-layer state-preserving reload snapshot:
/// 1. Semantic state via `action_log_tail` replayed against `AgentKernel`.
/// 2. Lightweight transient UI state (`active_route`, `scroll_offset_y`, `draft_text`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DevReloadState {
    pub schema_version: u32,
    pub kernel_revision: u64,
    pub active_route: String,
    pub scroll_offset_y: f32,
    pub draft_text: String,
    #[serde(default)]
    pub action_log_tail: Vec<ActionReplayEntry>,
}

impl Default for DevReloadState {
    fn default() -> Self {
        Self {
            schema_version: 1,
            kernel_revision: 0,
            active_route: "today".to_string(),
            scroll_offset_y: 0.0,
            draft_text: String::new(),
            action_log_tail: Vec::new(),
        }
    }
}

/// Outcome of replaying a [`DevReloadState`] into a newly restarted [`AgentKernel`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayOutcome {
    /// All recorded actions replayed cleanly.
    Applied {
        replayed_count: usize,
        revision: u64,
    },
    /// An action failed validation/execution (typically due to an Action Schema change during dev).
    /// Caller should log the diagnostic warning and fall back to a clean initial kernel state.
    SchemaMismatchFallback {
        failed_action: String,
        reason: String,
    },
}

impl DevReloadState {
    /// Atomically writes this snapshot to `path` via a sibling temporary file + rename.
    pub fn save_atomic(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .map_err(|e| format!("create dev-reload parent dir failed: {e}"))?;
        }
        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|e| format!("serialize dev-reload state failed: {e}"))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, &bytes).map_err(|e| format!("write temp dev-reload state failed: {e}"))?;
        fs::rename(&tmp, path).map_err(|e| format!("commit dev-reload state failed: {e}"))?;
        Ok(())
    }

    /// Loads an existing snapshot from `path`, or returns `Default` when absent.
    pub fn load_or_default(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw =
            fs::read_to_string(path).map_err(|e| format!("read dev-reload state failed: {e}"))?;
        let snap: Self = serde_json::from_str(&raw)
            .map_err(|e| format!("parse dev-reload state failed: {e}"))?;
        if snap.schema_version != 1 {
            return Err(format!(
                "unsupported dev-reload schema_version: {}",
                snap.schema_version
            ));
        }
        Ok(snap)
    }

    /// Removes any persisted snapshot file (used by cold reset from terminal `r` or client menu).
    pub fn clear(path: &Path) -> Result<(), String> {
        if path.exists() {
            fs::remove_file(path).map_err(|e| format!("remove dev-reload state failed: {e}"))?;
        }
        Ok(())
    }

    /// Replays `action_log_tail` into `kernel`. If any action fails due to a schema change,
    /// returns [`ReplayOutcome::SchemaMismatchFallback`] so the caller can cleanly reset.
    pub fn replay_into_kernel<A: KernelApp>(&self, kernel: &mut AgentKernel<A>) -> ReplayOutcome {
        let mut replayed = 0usize;
        for entry in &self.action_log_tail {
            let actor = Actor::human(entry.actor_id.as_deref().unwrap_or("dev-reload"));
            let req = ActionRequest::new(actor, entry.action.clone(), entry.params.clone());
            match kernel.dispatch(req) {
                Ok(_) => replayed += 1,
                Err(err) => {
                    return ReplayOutcome::SchemaMismatchFallback {
                        failed_action: entry.action.clone(),
                        reason: err.to_string(),
                    };
                }
            }
        }
        ReplayOutcome::Applied {
            replayed_count: replayed,
            revision: kernel.revision().value(),
        }
    }
}
