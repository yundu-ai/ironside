//! Atomic `.prev` swap journal and first-boot health-probe rollback recovery.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use super::json::{escape_json_str, optional_bool, optional_str, parse_json, require_str};
use super::state::UpdaterError;

/// Persistent status recorded in `install-journal.json` for boot-health verification and rollback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallJournalStatus {
    Idle,
    PendingHealthCheck,
    Healthy,
    RolledBack,
}

impl InstallJournalStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::PendingHealthCheck => "pending-health-check",
            Self::Healthy => "healthy",
            Self::RolledBack => "rolled-back",
        }
    }

    fn parse(raw: &str) -> Result<Self, UpdaterError> {
        match raw {
            "idle" => Ok(Self::Idle),
            "pending-health-check" => Ok(Self::PendingHealthCheck),
            "healthy" => Ok(Self::Healthy),
            "rolled-back" => Ok(Self::RolledBack),
            other => Err(UpdaterError::InvalidManifest {
                reason: format!("unknown journal status `{other}`"),
            }),
        }
    }
}

/// On-disk record describing the current atomic swap and rollback state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallJournalRecord {
    pub status: InstallJournalStatus,
    pub previous_version: String,
    pub active_version: String,
    pub install_path: PathBuf,
    pub backup_path: PathBuf,
    pub health_check_started: bool,
    pub last_rollback_reason: Option<String>,
}

impl InstallJournalRecord {
    fn to_json(&self) -> String {
        let mut out = String::with_capacity(256);
        out.push_str("{\n");
        let _ = writeln!(out, "  \"status\": \"{}\",", self.status.as_str());
        let _ = writeln!(
            out,
            "  \"previous_version\": \"{}\",",
            escape_json_str(&self.previous_version)
        );
        let _ = writeln!(
            out,
            "  \"active_version\": \"{}\",",
            escape_json_str(&self.active_version)
        );
        let _ = writeln!(
            out,
            "  \"install_path\": \"{}\",",
            escape_json_str(&self.install_path.to_string_lossy())
        );
        let _ = writeln!(
            out,
            "  \"backup_path\": \"{}\",",
            escape_json_str(&self.backup_path.to_string_lossy())
        );
        let _ = writeln!(
            out,
            "  \"health_check_started\": {},",
            self.health_check_started
        );
        match &self.last_rollback_reason {
            Some(reason) => {
                let _ = writeln!(
                    out,
                    "  \"last_rollback_reason\": \"{}\"",
                    escape_json_str(reason)
                );
            }
            None => out.push_str("  \"last_rollback_reason\": null\n"),
        }
        out.push_str("}\n");
        out
    }

    fn from_json(input: &str) -> Result<Self, UpdaterError> {
        let root = parse_json(input)?;
        let obj = root.as_object()?;
        Ok(Self {
            status: InstallJournalStatus::parse(&require_str(obj, "status")?)?,
            previous_version: require_str(obj, "previous_version")?,
            active_version: require_str(obj, "active_version")?,
            install_path: PathBuf::from(require_str(obj, "install_path")?),
            backup_path: PathBuf::from(require_str(obj, "backup_path")?),
            health_check_started: optional_bool(obj, "health_check_started")?.unwrap_or(false),
            last_rollback_reason: optional_str(obj, "last_rollback_reason")?,
        })
    }
}

/// Result of running first-boot health confirmation or recovery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BootRecoveryOutcome {
    NoPendingUpdate,
    ConfirmedHealthy {
        version: String,
    },
    RolledBack {
        failed_version: String,
        restored_version: String,
        reason: String,
    },
}

/// Manages `.prev` backups, `pending-health-check` markers, atomic swap, and automatic rollback.
#[derive(Debug, Clone)]
pub struct UpdateInstallJournal {
    journal_path: PathBuf,
}

impl UpdateInstallJournal {
    pub fn new(state_dir: impl AsRef<Path>) -> Self {
        Self {
            journal_path: state_dir.as_ref().join("install-journal.json"),
        }
    }

    pub fn journal_path(&self) -> &Path {
        &self.journal_path
    }

    pub fn load(&self) -> Result<Option<InstallJournalRecord>, UpdaterError> {
        if !self.journal_path.exists() {
            return Ok(None);
        }
        let raw = fs::read_to_string(&self.journal_path).map_err(|err| UpdaterError::IoFailed {
            path: self.journal_path.clone(),
            reason: err.to_string(),
        })?;
        InstallJournalRecord::from_json(&raw).map(Some)
    }

    pub fn save(&self, record: &InstallJournalRecord) -> Result<(), UpdaterError> {
        if let Some(parent) = self.journal_path.parent() {
            fs::create_dir_all(parent).map_err(|err| UpdaterError::IoFailed {
                path: parent.to_path_buf(),
                reason: err.to_string(),
            })?;
        }
        let tmp_path = append_extension(&self.journal_path, ".tmp");
        fs::write(&tmp_path, record.to_json()).map_err(|err| UpdaterError::IoFailed {
            path: tmp_path.clone(),
            reason: err.to_string(),
        })?;
        replace_file_or_dir(&tmp_path, &self.journal_path)
    }

    /// Atomically backs up `install_path` to `<install_path>.prev`, swaps in `staged_artifact`,
    /// and writes a `pending-health-check` journal marker.
    pub fn commit_atomic_swap(
        &self,
        install_path: &Path,
        staged_artifact: &Path,
        previous_version: &str,
        next_version: &str,
    ) -> Result<InstallJournalRecord, UpdaterError> {
        if !staged_artifact.exists() {
            return Err(UpdaterError::IoFailed {
                path: staged_artifact.to_path_buf(),
                reason: "staged artifact does not exist".to_string(),
            });
        }
        let backup_path = backup_path_for(install_path);
        remove_path_if_exists(&backup_path)?;

        let had_existing = install_path.exists();
        if had_existing {
            move_path(install_path, &backup_path)?;
        } else if let Some(parent) = install_path.parent() {
            fs::create_dir_all(parent).map_err(|err| UpdaterError::IoFailed {
                path: parent.to_path_buf(),
                reason: err.to_string(),
            })?;
        }

        if let Err(swap_err) = move_path(staged_artifact, install_path) {
            if had_existing && backup_path.exists() {
                let _ = move_path(&backup_path, install_path);
            }
            return Err(swap_err);
        }

        let record = InstallJournalRecord {
            status: InstallJournalStatus::PendingHealthCheck,
            previous_version: previous_version.to_string(),
            active_version: next_version.to_string(),
            install_path: install_path.to_path_buf(),
            backup_path,
            health_check_started: false,
            last_rollback_reason: None,
        };
        if let Err(save_err) = self.save(&record) {
            if had_existing && record.backup_path.exists() {
                let _ = remove_path_if_exists(install_path);
                let _ = move_path(&record.backup_path, install_path);
            }
            return Err(save_err);
        }
        Ok(record)
    }

    /// Marks the pending first-boot health probe as started before executing app startup checks.
    pub fn begin_boot_health_check(&self) -> Result<Option<InstallJournalRecord>, UpdaterError> {
        let Some(mut record) = self.load()? else {
            return Ok(None);
        };
        if record.status != InstallJournalStatus::PendingHealthCheck {
            return Ok(Some(record));
        }
        record.health_check_started = true;
        self.save(&record)?;
        Ok(Some(record))
    }

    /// Confirms the newly installed version booted cleanly, clearing the marker and `.prev` backup.
    pub fn confirm_boot_healthy(&self) -> Result<BootRecoveryOutcome, UpdaterError> {
        let Some(mut record) = self.load()? else {
            return Ok(BootRecoveryOutcome::NoPendingUpdate);
        };
        if record.status != InstallJournalStatus::PendingHealthCheck {
            return Ok(BootRecoveryOutcome::NoPendingUpdate);
        }
        let version = record.active_version.clone();
        record.status = InstallJournalStatus::Healthy;
        record.health_check_started = false;
        self.save(&record)?;
        remove_path_if_exists(&record.backup_path)?;
        Ok(BootRecoveryOutcome::ConfirmedHealthy { version })
    }

    /// Evaluates pending first-boot health on launch or atomically rolls back to `.prev`.
    pub fn recover_or_rollback_on_boot<F>(
        &self,
        health_probe: F,
    ) -> Result<BootRecoveryOutcome, UpdaterError>
    where
        F: FnOnce(&Path) -> Result<(), String>,
    {
        let Some(mut record) = self.load()? else {
            return Ok(BootRecoveryOutcome::NoPendingUpdate);
        };
        if record.status != InstallJournalStatus::PendingHealthCheck {
            return Ok(BootRecoveryOutcome::NoPendingUpdate);
        }
        if record.health_check_started {
            return self.rollback_record(
                record,
                "unconfirmed previous boot crashed before health check completed".to_string(),
            );
        }

        record.health_check_started = true;
        self.save(&record)?;

        match health_probe(&record.install_path) {
            Ok(()) => self.confirm_boot_healthy(),
            Err(reason) => self.rollback_record(record, reason),
        }
    }

    /// Explicitly rolls back a pending update with the supplied failure reason.
    pub fn rollback_pending_update(
        &self,
        reason: impl Into<String>,
    ) -> Result<BootRecoveryOutcome, UpdaterError> {
        let Some(record) = self.load()? else {
            return Ok(BootRecoveryOutcome::NoPendingUpdate);
        };
        if record.status != InstallJournalStatus::PendingHealthCheck {
            return Ok(BootRecoveryOutcome::NoPendingUpdate);
        }
        self.rollback_record(record, reason.into())
    }

    fn rollback_record(
        &self,
        mut record: InstallJournalRecord,
        reason: String,
    ) -> Result<BootRecoveryOutcome, UpdaterError> {
        if !record.backup_path.exists() {
            return Err(UpdaterError::RollbackFailed {
                reason: format!(
                    "backup path `{}` is missing; cannot restore version `{}`",
                    record.backup_path.display(),
                    record.previous_version
                ),
            });
        }

        let failed_tmp = append_extension(&record.install_path, ".failed");
        let _ = remove_path_if_exists(&failed_tmp);
        let moved_failed = if record.install_path.exists() {
            move_path(&record.install_path, &failed_tmp)?;
            true
        } else {
            false
        };

        if let Err(err) = move_path(&record.backup_path, &record.install_path) {
            if moved_failed && failed_tmp.exists() {
                let _ = move_path(&failed_tmp, &record.install_path);
            }
            return Err(UpdaterError::RollbackFailed {
                reason: err.to_string(),
            });
        }

        if moved_failed {
            let _ = remove_path_if_exists(&failed_tmp);
        }

        let failed_version = record.active_version.clone();
        let restored_version = record.previous_version.clone();
        record.status = InstallJournalStatus::RolledBack;
        record.active_version = restored_version.clone();
        record.health_check_started = false;
        record.last_rollback_reason = Some(reason.clone());
        self.save(&record)?;

        Ok(BootRecoveryOutcome::RolledBack {
            failed_version,
            restored_version,
            reason,
        })
    }
}

/// Computes the sibling `.prev` backup path for `install_path`.
pub fn backup_path_for(install_path: &Path) -> PathBuf {
    append_extension(install_path, ".prev")
}

pub(crate) fn append_extension(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

pub(crate) fn remove_path_if_exists(path: &Path) -> Result<(), UpdaterError> {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return Ok(());
    };
    let result = if meta.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    result.map_err(|err| UpdaterError::IoFailed {
        path: path.to_path_buf(),
        reason: err.to_string(),
    })
}

fn replace_file_or_dir(src: &Path, dst: &Path) -> Result<(), UpdaterError> {
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    remove_path_if_exists(dst)?;
    move_path(src, dst)
}

pub(crate) fn move_path(src: &Path, dst: &Path) -> Result<(), UpdaterError> {
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    let stage_same_vol = append_extension(dst, ".swap-tmp");
    let _ = remove_path_if_exists(&stage_same_vol);
    copy_recursive(src, &stage_same_vol)?;
    if let Err(err) = fs::rename(&stage_same_vol, dst) {
        let _ = remove_path_if_exists(&stage_same_vol);
        return Err(UpdaterError::IoFailed {
            path: dst.to_path_buf(),
            reason: err.to_string(),
        });
    }
    remove_path_if_exists(src)
}

fn copy_recursive(src: &Path, dst: &Path) -> Result<(), UpdaterError> {
    let meta = fs::metadata(src).map_err(|err| UpdaterError::IoFailed {
        path: src.to_path_buf(),
        reason: err.to_string(),
    })?;
    if meta.is_dir() {
        fs::create_dir_all(dst).map_err(|err| UpdaterError::IoFailed {
            path: dst.to_path_buf(),
            reason: err.to_string(),
        })?;
        for entry in fs::read_dir(src).map_err(|err| UpdaterError::IoFailed {
            path: src.to_path_buf(),
            reason: err.to_string(),
        })? {
            let entry = entry.map_err(|err| UpdaterError::IoFailed {
                path: src.to_path_buf(),
                reason: err.to_string(),
            })?;
            copy_recursive(&entry.path(), &dst.join(entry.file_name()))?;
        }
    } else {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|err| UpdaterError::IoFailed {
                path: parent.to_path_buf(),
                reason: err.to_string(),
            })?;
        }
        fs::copy(src, dst).map_err(|err| UpdaterError::IoFailed {
            path: dst.to_path_buf(),
            reason: err.to_string(),
        })?;
    }
    Ok(())
}
