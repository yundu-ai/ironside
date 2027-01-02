//! Read-only Inspector-side Revision time-travel replay (ADR-0019 §7).
//!
//! Replays committed `ActionLogEntry` prefixes into a fresh headless [`AgentKernel`] copy
//! so live running applications, active `EditLease` holders, and pending `Approval` flows
//! are never mutated or rolled back.

use ironside_core::agent::{ActionLogEntry, Revision, SemanticSummary};
use ironside_core::semantic::SemanticTree;
use ironside_kernel::{
    AgentKernel, KernelApp, KernelConfig, export_action_log_ndjson, parse_action_log_ndjson,
    replay_action_log_ndjson,
};

/// Immutable inspection snapshot reconstructed at a specific historical [`Revision`].
#[derive(Debug, Clone)]
pub struct TimeTravelSnapshot {
    pub revision: Revision,
    pub applied_entries: usize,
    pub semantic_tree: SemanticTree,
    pub summary: SemanticSummary,
    pub pending_approvals: usize,
}

/// Replays an `ActionLog` slice into a fresh headless [`AgentKernel`] up to any chosen [`Revision`].
#[derive(Debug, Clone)]
pub struct TimeTravelReplayer {
    entries: Vec<ActionLogEntry>,
}

impl TimeTravelReplayer {
    /// Creates a replayer owning the given action log entries.
    pub fn new(entries: Vec<ActionLogEntry>) -> Self {
        Self { entries }
    }

    /// Creates a replayer cloned from a borrowed action log slice.
    pub fn from_slice(entries: &[ActionLogEntry]) -> Self {
        Self {
            entries: entries.to_vec(),
        }
    }

    /// Parses standard NDJSON action log text into a [`TimeTravelReplayer`].
    pub fn from_ndjson(ndjson: &str) -> Result<Self, String> {
        let entries = parse_action_log_ndjson(ndjson)?;
        Ok(Self { entries })
    }

    /// Returns all loaded log entries.
    pub fn entries(&self) -> &[ActionLogEntry] {
        &self.entries
    }

    /// Returns the highest [`Revision`] reachable in this action log.
    pub fn max_revision(&self) -> Revision {
        self.entries
            .iter()
            .map(|e| e.revision_after)
            .max()
            .unwrap_or_else(Revision::initial)
    }

    /// Returns the sorted, deduplicated list of historical revisions starting at `Revision(0)`.
    pub fn available_revisions(&self) -> Vec<Revision> {
        let mut revs = vec![Revision::initial()];
        for entry in &self.entries {
            if revs.last().copied() != Some(entry.revision_after) {
                revs.push(entry.revision_after);
            }
        }
        revs.sort();
        revs.dedup();
        revs
    }

    /// Returns the prefix of entries whose `revision_after <= target_revision`.
    pub fn entries_up_to(&self, target_revision: Revision) -> Vec<ActionLogEntry> {
        self.entries
            .iter()
            .take_while(|entry| entry.revision_after <= target_revision)
            .cloned()
            .collect()
    }

    /// Replays entries up to `target_revision` into a brand-new headless [`AgentKernel<A>`].
    pub fn replay_to<A: KernelApp>(
        &self,
        app: A,
        config: KernelConfig,
        target_revision: Revision,
    ) -> Result<AgentKernel<A>, String> {
        Self::replay_entries_to(&self.entries, app, config, target_revision)
    }

    /// Directly replays a borrowed `&[ActionLogEntry]` slice up to `target_revision` into a
    /// fresh headless [`AgentKernel<A>`].
    pub fn replay_entries_to<A: KernelApp>(
        entries: &[ActionLogEntry],
        app: A,
        config: KernelConfig,
        target_revision: Revision,
    ) -> Result<AgentKernel<A>, String> {
        let max_rev = entries
            .iter()
            .map(|e| e.revision_after)
            .max()
            .unwrap_or_else(Revision::initial);
        if target_revision > max_rev {
            return Err(format!(
                "target revision {target_revision} exceeds action log max revision {max_rev}"
            ));
        }

        let prefix: Vec<ActionLogEntry> = entries
            .iter()
            .take_while(|entry| entry.revision_after <= target_revision)
            .cloned()
            .collect();

        if prefix.is_empty() {
            return AgentKernel::mount_with_config(app, config).map_err(|err| err.to_string());
        }

        let ndjson = export_action_log_ndjson(&prefix)?;
        replay_action_log_ndjson(app, config, &ndjson)
    }

    /// Replays to `target_revision` and extracts an immutable [`TimeTravelSnapshot`].
    pub fn snapshot_at<A: KernelApp>(
        &self,
        app: A,
        config: KernelConfig,
        target_revision: Revision,
    ) -> Result<TimeTravelSnapshot, String> {
        let applied_entries = self.entries_up_to(target_revision).len();
        let kernel = self.replay_to(app, config, target_revision)?;
        Ok(TimeTravelSnapshot {
            revision: kernel.revision(),
            applied_entries,
            semantic_tree: kernel.semantic_tree().clone(),
            summary: kernel.observe_summary(),
            pending_approvals: kernel.pending_approvals().len(),
        })
    }
}
