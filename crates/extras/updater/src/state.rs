//! Updater error types and deterministic lifecycle state machine.

use std::fmt;
use std::path::PathBuf;

use super::manifest::UpdateManifest;

/// Errors returned by cryptographic verification, manifest parsing, transport, and install stages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdaterError {
    InsecureUrl {
        url: String,
    },
    InvalidManifest {
        reason: String,
    },
    InvalidSignature {
        context: String,
    },
    ChecksumMismatch {
        expected: String,
        actual: String,
    },
    TargetNotFound {
        target: String,
    },
    TransportFailed {
        url: String,
        reason: String,
    },
    SelfUpdateDisabled {
        reason: String,
    },
    InvalidState {
        expected: &'static str,
        actual: String,
    },
    DeltaPatchFailed {
        reason: String,
    },
    IoFailed {
        path: PathBuf,
        reason: String,
    },
    RollbackFailed {
        reason: String,
    },
}

impl fmt::Display for UpdaterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InsecureUrl { url } => {
                write!(f, "insecure update URL rejected (HTTPS required): `{url}`")
            }
            Self::InvalidManifest { reason } => write!(f, "invalid update manifest: {reason}"),
            Self::InvalidSignature { context } => {
                write!(f, "Ed25519 signature verification failed: {context}")
            }
            Self::ChecksumMismatch { expected, actual } => write!(
                f,
                "SHA-256 checksum mismatch: expected `{expected}`, got `{actual}`"
            ),
            Self::TargetNotFound { target } => {
                write!(f, "update manifest has no entry for target `{target}`")
            }
            Self::TransportFailed { url, reason } => {
                write!(f, "update transport failed for `{url}`: {reason}")
            }
            Self::SelfUpdateDisabled { reason } => {
                write!(f, "in-app self-update disabled: {reason}")
            }
            Self::InvalidState { expected, actual } => {
                write!(
                    f,
                    "invalid updater state: expected {expected}, got {actual}"
                )
            }
            Self::DeltaPatchFailed { reason } => write!(f, "delta patch failed: {reason}"),
            Self::IoFailed { path, reason } => {
                write!(f, "updater I/O failure at `{}`: {reason}", path.display())
            }
            Self::RollbackFailed { reason } => write!(f, "atomic rollback failed: {reason}"),
        }
    }
}

impl std::error::Error for UpdaterError {}

/// Deterministic lifecycle state of [`super::AppUpdater`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdaterState {
    Idle,
    UpToDate {
        version: String,
    },
    UpdateAvailable {
        manifest: UpdateManifest,
        target_key: String,
    },
    Staged {
        manifest: UpdateManifest,
        target_key: String,
        staged_dir: PathBuf,
        artifact_path: PathBuf,
        used_delta: bool,
    },
    PendingRestart {
        from_version: String,
        to_version: String,
    },
    RolledBack {
        from_version: String,
        restored_version: String,
        reason: String,
    },
}

impl UpdaterState {
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::UpToDate { .. } => "up_to_date",
            Self::UpdateAvailable { .. } => "update_available",
            Self::Staged { .. } => "staged",
            Self::PendingRestart { .. } => "pending_restart",
            Self::RolledBack { .. } => "rolled_back",
        }
    }
}
