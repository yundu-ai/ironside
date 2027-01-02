//! Action-Log-backed state-preserving incremental restart for development builds
//! (ADR-0034 / ADR-0038 as amended by ADR-0053).
//!
//! Strictly gated behind `#[cfg(feature = "hot-reload")]` at the parent module so default and
//! release builds carry zero development reload symbols or persistence paths.

use std::fmt;
use std::fs;
use std::path::Path;

use ironside_core::agent::{ActionLogOutcome, ActionRequest, Actor, ActorKind};
use ironside_core::semantic::SemanticKey;
use ironside_kernel::{AgentKernel, KernelApp};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Current on-disk JSON schema version for [`RestartSnapshot`].
pub const RESTART_SNAPSHOT_SCHEMA_VERSION: u32 = 1;

/// Lightweight transient UI state preserved alongside `AgentKernel`'s `Action Log` across
/// incremental Rust rebuild restarts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TransientUiState {
    pub active_route: String,
    pub scroll_offset_y: f32,
    pub draft_text: String,
}

impl Default for TransientUiState {
    fn default() -> Self {
        Self {
            active_route: String::new(),
            scroll_offset_y: 0.0,
            draft_text: String::new(),
        }
    }
}

/// Single applied `Action` entry captured from `AgentKernel`'s `Action Log` for replay after
/// an incremental rebuild restart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordedAction {
    pub action: String,
    #[serde(default)]
    pub params: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_kind: Option<ActorKind>,
}

impl RecordedAction {
    pub fn new(action: impl Into<String>, params: Value) -> Self {
        Self {
            action: action.into(),
            params,
            target: None,
            actor_id: None,
            actor_kind: None,
        }
    }

    fn to_request(&self) -> Result<ActionRequest, String> {
        let actor_id = self.actor_id.as_deref().unwrap_or("dev-reload");
        let actor = match self.actor_kind.unwrap_or(ActorKind::Human) {
            ActorKind::Human => Actor::human(actor_id),
            ActorKind::Agent => Actor::agent(actor_id),
            ActorKind::System => Actor::system(actor_id),
            ActorKind::Plugin => Actor::plugin(actor_id),
        };
        let mut req = ActionRequest::new(actor, self.action.clone(), self.params.clone());
        if let Some(raw_target) = &self.target {
            let key = SemanticKey::new(raw_target)
                .map_err(|e| format!("invalid semantic target `{raw_target}`: {e}"))?;
            req = req.with_target(key);
        }
        Ok(req)
    }
}

/// Wire-compatible persisted snapshot shared with `is dev` (`IRONSIDE_DEV_RELOAD_STATE`).
///
/// Captures two layers:
/// 1. Business state via `action_log_tail` replayed deterministically into `AgentKernel`.
/// 2. Lightweight UI transient state (`active_route`, `scroll_offset_y`, `draft_text`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RestartSnapshot {
    pub schema_version: u32,
    pub kernel_revision: u64,
    pub active_route: String,
    pub scroll_offset_y: f32,
    pub draft_text: String,
    #[serde(default)]
    pub action_log_tail: Vec<RecordedAction>,
}

impl Default for RestartSnapshot {
    fn default() -> Self {
        let ui = TransientUiState::default();
        Self {
            schema_version: RESTART_SNAPSHOT_SCHEMA_VERSION,
            kernel_revision: 0,
            active_route: ui.active_route,
            scroll_offset_y: ui.scroll_offset_y,
            draft_text: ui.draft_text,
            action_log_tail: Vec::new(),
        }
    }
}

/// Structured outcome produced by [`RestartSnapshot::restore_or_cold_fallback`].
#[derive(Debug, Clone, PartialEq)]
pub enum RestartRestoreOutcome {
    /// No prior snapshot existed on disk; started cleanly at initial state.
    CleanStart { ui: TransientUiState },
    /// Persisted `Action Log` and transient UI state replayed cleanly.
    Restored {
        replayed_actions: usize,
        kernel_revision: u64,
        ui: TransientUiState,
    },
    /// Snapshot was unreadable, used an unsupported schema version, or an action failed
    /// validation/execution (for example, after an `Action` parameter schema change).
    /// Partial kernel mutations were discarded and the app safely cold-booted into clean state.
    ColdFallback {
        failed_action: Option<String>,
        reason: String,
        diagnostic: String,
        ui: TransientUiState,
    },
}

impl RestartRestoreOutcome {
    pub fn transient_ui(&self) -> &TransientUiState {
        match self {
            Self::CleanStart { ui } | Self::Restored { ui, .. } | Self::ColdFallback { ui, .. } => {
                ui
            }
        }
    }

    pub fn diagnostic(&self) -> Option<&str> {
        match self {
            Self::ColdFallback { diagnostic, .. } => Some(diagnostic.as_str()),
            Self::CleanStart { .. } | Self::Restored { .. } => None,
        }
    }
}

impl fmt::Display for RestartRestoreOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CleanStart { ui } => {
                write!(f, "clean dev start (route=`{}`)", ui.active_route)
            }
            Self::Restored {
                replayed_actions,
                kernel_revision,
                ui,
            } => write!(
                f,
                "restored {replayed_actions} action(s) to revision {kernel_revision} (route=`{}`)",
                ui.active_route
            ),
            Self::ColdFallback { diagnostic, .. } => f.write_str(diagnostic),
        }
    }
}

impl RestartSnapshot {
    /// Captures all applied `Action Log` entries from `kernel` together with lightweight UI state.
    pub fn capture_from_kernel<A: KernelApp>(
        kernel: &AgentKernel<A>,
        ui: TransientUiState,
    ) -> Result<Self, String> {
        let log = kernel
            .action_log()
            .map_err(|e| format!("read kernel ActionLog failed: {e}"))?;
        let action_log_tail = log
            .into_iter()
            .filter_map(|entry| match entry.outcome {
                ActionLogOutcome::Applied { .. } => Some(RecordedAction {
                    action: entry.action,
                    params: entry.params,
                    target: entry.target.map(|k| k.as_str().to_string()),
                    actor_id: Some(entry.actor.id),
                    actor_kind: Some(entry.actor.kind),
                }),
                _ => None,
            })
            .collect();

        Ok(Self {
            schema_version: RESTART_SNAPSHOT_SCHEMA_VERSION,
            kernel_revision: kernel.revision().value(),
            active_route: ui.active_route,
            scroll_offset_y: ui.scroll_offset_y,
            draft_text: ui.draft_text,
            action_log_tail,
        })
    }

    pub fn transient_ui(&self) -> TransientUiState {
        TransientUiState {
            active_route: self.active_route.clone(),
            scroll_offset_y: self.scroll_offset_y,
            draft_text: self.draft_text.clone(),
        }
    }

    /// Atomically persists this snapshot to `path` via a sibling temporary file + rename.
    pub fn save_atomic(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .map_err(|e| format!("create dev-reload parent dir failed: {e}"))?;
        }
        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|e| format!("serialize dev-reload snapshot failed: {e}"))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, &bytes)
            .map_err(|e| format!("write temp dev-reload snapshot failed: {e}"))?;
        fs::rename(&tmp, path).map_err(|e| format!("commit dev-reload snapshot failed: {e}"))?;
        Ok(())
    }

    /// Reads and validates a persisted snapshot from `path`.
    pub fn load(path: &Path) -> Result<Option<Self>, String> {
        if !path.exists() {
            return Ok(None);
        }
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("read dev-reload snapshot failed: {e}"))?;
        let snap: Self = serde_json::from_str(&raw)
            .map_err(|e| format!("parse dev-reload snapshot failed: {e}"))?;
        if snap.schema_version != RESTART_SNAPSHOT_SCHEMA_VERSION {
            return Err(format!(
                "unsupported dev-reload snapshot schema_version {} (expected {})",
                snap.schema_version, RESTART_SNAPSHOT_SCHEMA_VERSION
            ));
        }
        Ok(Some(snap))
    }

    /// Removes any persisted snapshot file on disk (one-click cold reset primitive).
    pub fn clear(path: &Path) -> Result<(), String> {
        if path.exists() {
            fs::remove_file(path).map_err(|e| format!("remove dev-reload snapshot failed: {e}"))?;
        }
        Ok(())
    }

    /// Restores a restarted [`AgentKernel`] by replaying the persisted `Action Log` at `path`.
    ///
    /// If the snapshot file cannot be parsed, uses an incompatible schema version, or any
    /// replayed action fails validation/execution (e.g. an `Action` parameter schema changed
    /// during development), any partial kernel mutations are discarded, the incompatible snapshot
    /// is cleared, a clear diagnostic warning is emitted to `stderr`, and a brand-new clean
    /// initial kernel is returned without panicking.
    pub fn restore_or_cold_fallback<A, F>(
        path: &Path,
        build_kernel: F,
    ) -> Result<(AgentKernel<A>, RestartRestoreOutcome), String>
    where
        A: KernelApp,
        F: Fn() -> Result<AgentKernel<A>, String>,
    {
        let snapshot = match Self::load(path) {
            Ok(None) => {
                let kernel = build_kernel()?;
                return Ok((
                    kernel,
                    RestartRestoreOutcome::CleanStart {
                        ui: TransientUiState::default(),
                    },
                ));
            }
            Ok(Some(snap)) => snap,
            Err(reason) => {
                let diagnostic = format!(
                    "warning[dev_reload_cold_fallback]: unable to load Action-Log snapshot `{}` ({reason}); falling back to clean initial state",
                    path.display()
                );
                eprintln!("{diagnostic}");
                let _ = Self::clear(path);
                let kernel = build_kernel()?;
                return Ok((
                    kernel,
                    RestartRestoreOutcome::ColdFallback {
                        failed_action: None,
                        reason,
                        diagnostic,
                        ui: TransientUiState::default(),
                    },
                ));
            }
        };

        let mut candidate = build_kernel()?;
        let mut replayed = 0usize;
        for (idx, entry) in snapshot.action_log_tail.iter().enumerate() {
            let req = match entry.to_request() {
                Ok(req) => req,
                Err(reason) => {
                    return Self::cold_fallback_after_replay_error(
                        path,
                        &build_kernel,
                        idx,
                        &entry.action,
                        reason,
                    );
                }
            };
            match candidate.dispatch(req) {
                Ok(_) => replayed += 1,
                Err(err) => {
                    return Self::cold_fallback_after_replay_error(
                        path,
                        &build_kernel,
                        idx,
                        &entry.action,
                        err.to_string(),
                    );
                }
            }
        }

        let kernel_revision = candidate.revision().value();
        let ui = snapshot.transient_ui();
        Ok((
            candidate,
            RestartRestoreOutcome::Restored {
                replayed_actions: replayed,
                kernel_revision,
                ui,
            },
        ))
    }

    /// One-click cold reset: removes any persisted snapshot at `path` and mounts a clean initial
    /// [`AgentKernel`] alongside default [`TransientUiState`].
    pub fn cold_reset<A, F>(
        path: &Path,
        build_kernel: F,
    ) -> Result<(AgentKernel<A>, TransientUiState), String>
    where
        A: KernelApp,
        F: Fn() -> Result<AgentKernel<A>, String>,
    {
        Self::clear(path)?;
        let kernel = build_kernel()?;
        Ok((kernel, TransientUiState::default()))
    }

    fn cold_fallback_after_replay_error<A, F>(
        path: &Path,
        build_kernel: &F,
        step_index: usize,
        action: &str,
        reason: String,
    ) -> Result<(AgentKernel<A>, RestartRestoreOutcome), String>
    where
        A: KernelApp,
        F: Fn() -> Result<AgentKernel<A>, String>,
    {
        let diagnostic = format!(
            "warning[dev_reload_cold_fallback]: Action-Log replay failed at step #{step_index} (`{action}`): {reason}; discarding partial replay and falling back to clean initial state"
        );
        eprintln!("{diagnostic}");
        let _ = Self::clear(path);
        let clean_kernel = build_kernel()?;
        Ok((
            clean_kernel,
            RestartRestoreOutcome::ColdFallback {
                failed_action: Some(action.to_string()),
                reason,
                diagnostic,
                ui: TransientUiState::default(),
            },
        ))
    }
}
