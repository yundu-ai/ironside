//! Honest development-only hot reload with zero release residue
//! (ADR-0034 / ADR-0038 as amended by ADR-0053).
//!
//! - **Level 1 (`assets`, `parsers`, `watcher`)**: watches external theme design tokens, i18n
//!   locale bundles, and vector/image assets and pushes validated updates into reactive `Signal`s
//!   within `<= 50ms` without restarting the process, while isolating malformed inputs so
//!   last-known-good state stays live.
//! - **State-Preserving Incremental Restart (`restart`)**: captures `AgentKernel`'s `Action Log`
//!   plus lightweight transient UI state (active route, scroll offset, draft text) across `is dev`
//!   incremental rebuild restarts, replays deterministically on relaunch, safely cold-falls back
//!   with explicit diagnostics on `Action` schema changes, and supports one-click cold reset.
//!
//! Note: self-built `dlopen`/`cdylib` Level 2 in-process hot-patching was withdrawn per ADR-0053.

pub mod assets;
pub(crate) mod parsers;
pub mod restart;
pub mod watcher;

#[cfg(test)]
mod tests;

pub use assets::{
    AssetEntry, AssetHotReloader, AssetKind, AssetRegistry, HotReloadError, PollSummary,
};
pub use parsers::AssetPayload;
pub use restart::{
    RESTART_SNAPSHOT_SCHEMA_VERSION, RecordedAction, RestartRestoreOutcome, RestartSnapshot,
    TransientUiState,
};
pub use watcher::{DEFAULT_POLL_INTERVAL, FilePollWatcher, MAX_POLL_INTERVAL_BUDGET};

/// Deterministic 64-bit FNV-1a hash used for content change detection.
pub(crate) const fn fnv1a64(bytes: &[u8]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET_BASIS;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(PRIME);
        i += 1;
    }
    hash
}
