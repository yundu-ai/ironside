use std::fmt;

use ironside_core::semantic::SemanticTreeError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    Io {
        path: Option<String>,
        message: String,
    },
    Corruption {
        detail: String,
    },
    SchemaVersionTooNew {
        found: u32,
        max_supported: u32,
    },
    MigrationFailed {
        from: u32,
        to: u32,
        reason: String,
    },
    Serialization {
        context: String,
        reason: String,
    },
    RecoveryMismatch {
        reason: String,
    },
    CompactionRejected {
        reason: String,
    },
    Backend {
        code: Option<i32>,
        reason: String,
    },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => match path {
                Some(p) => write!(f, "store I/O error at `{p}`: {message}"),
                None => write!(f, "store I/O error: {message}"),
            },
            Self::Corruption { detail } => write!(f, "store corruption detected: {detail}"),
            Self::SchemaVersionTooNew {
                found,
                max_supported,
            } => write!(
                f,
                "store schema version {found} is newer than max supported {max_supported}"
            ),
            Self::MigrationFailed { from, to, reason } => {
                write!(f, "store migration v{from} -> v{to} failed: {reason}")
            }
            Self::Serialization { context, reason } => {
                write!(f, "store serialization error ({context}): {reason}")
            }
            Self::RecoveryMismatch { reason } => write!(f, "kernel recovery mismatch: {reason}"),
            Self::CompactionRejected { reason } => {
                write!(f, "log compaction rejected: {reason}")
            }
            Self::Backend { code, reason } => match code {
                Some(c) => write!(f, "store backend error ({c}): {reason}"),
                None => write!(f, "store backend error: {reason}"),
            },
        }
    }
}

impl std::error::Error for StoreError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KernelMountError {
    SemanticTree(SemanticTreeError),
    Store(StoreError),
    InvalidActionDescriptor { action: String, reason: String },
}

impl fmt::Display for KernelMountError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SemanticTree(err) => write!(f, "invalid semantic tree on mount: {err}"),
            Self::Store(err) => write!(f, "kernel store error on mount: {err}"),
            Self::InvalidActionDescriptor { action, reason } => {
                write!(f, "invalid action descriptor `{action}`: {reason}")
            }
        }
    }
}

impl std::error::Error for KernelMountError {}

impl From<SemanticTreeError> for KernelMountError {
    fn from(err: SemanticTreeError) -> Self {
        Self::SemanticTree(err)
    }
}

impl From<StoreError> for KernelMountError {
    fn from(err: StoreError) -> Self {
        Self::Store(err)
    }
}
