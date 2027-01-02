//! Platform-independent cryptographically verified desktop auto-updater (ADR-0031).
//!
//! Enforces three hard security invariants:
//! 1. HTTPS-only endpoints (plain `http://` and non-HTTPS schemes are always rejected).
//! 2. Pinned 32-byte RFC 8032 Ed25519 public key verification for manifests and artifacts.
//! 3. Isolated staging with SHA-256 verification, zero-residue failure cleanup, atomic `.prev`
//!    swap, and automatic first-boot health rollback.

pub mod adapters;
pub mod crypto;
pub mod delta;
pub mod ed25519;
#[cfg(all(feature = "updater-https", not(target_arch = "wasm32")))]
pub mod https;
pub mod journal;
mod json;
pub mod manifest;
pub mod state;
#[cfg(test)]
mod tests;
pub mod transport;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub use adapters::{
    LinuxUpdaterAdapter, MacOsUpdaterAdapter, PlatformUpdaterAdapter, StagedUpdateContext,
    UpdateApplyOutcome, WindowsUpdaterAdapter,
};
pub use crypto::{
    Sha256, Sha512, constant_time_eq, hex_decode, hex_decode_array, hex_encode, sha256, sha256_hex,
    sha512,
};
pub use delta::{apply_block_delta, encode_block_delta};
pub use ed25519::{ed25519_public_key_from_seed, ed25519_sign, ed25519_verify};
#[cfg(all(feature = "updater-https", not(target_arch = "wasm32")))]
pub use https::{HttpsTransportConfig, HttpsUpdateTransport};
pub use journal::{
    BootRecoveryOutcome, InstallJournalRecord, InstallJournalStatus, UpdateInstallJournal,
    backup_path_for,
};
pub use manifest::{SemVer, UpdateManifest, UpdateTargetArtifact, validate_https_url};
pub use state::{UpdaterError, UpdaterState};
pub use transport::{MemoryUpdateTransport, SignedManifest, UpdateTransport};

use journal::remove_path_if_exists;

static STAGE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Static configuration for an [`AppUpdater`] instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppUpdaterConfig {
    pub current_version: String,
    pub target_key: String,
    pub manifest_url: String,
    /// Pinned 32-byte RFC 8032 Ed25519 public key compiled into the application binary.
    pub public_key_ed25519: [u8; 32],
    pub install_path: PathBuf,
    pub staging_root: PathBuf,
    pub state_dir: PathBuf,
    pub prefer_delta: bool,
}

/// Result of checking a signed HTTPS update endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckOutcome {
    UpToDate {
        current_version: String,
    },
    UpdateAvailable {
        manifest: UpdateManifest,
        target_key: String,
    },
    DisabledByPolicy {
        reason: String,
    },
}

/// Receipt produced after an artifact is downloaded into isolated staging and verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedUpdateReceipt {
    pub version: String,
    pub target_key: String,
    pub staged_dir: PathBuf,
    pub artifact_path: PathBuf,
    pub sha256: String,
    pub used_delta: bool,
    pub size_bytes: usize,
}

/// Platform-independent cryptographically verified desktop auto-updater state machine.
pub struct AppUpdater<T: UpdateTransport, A: PlatformUpdaterAdapter> {
    config: AppUpdaterConfig,
    transport: T,
    adapter: A,
    state: UpdaterState,
    journal: UpdateInstallJournal,
}

impl<T: UpdateTransport, A: PlatformUpdaterAdapter> AppUpdater<T, A> {
    pub fn new(config: AppUpdaterConfig, transport: T, adapter: A) -> Self {
        let journal = UpdateInstallJournal::new(&config.state_dir);
        Self {
            config,
            transport,
            adapter,
            state: UpdaterState::Idle,
            journal,
        }
    }

    pub fn config(&self) -> &AppUpdaterConfig {
        &self.config
    }

    pub fn state(&self) -> &UpdaterState {
        &self.state
    }

    pub fn adapter(&self) -> &A {
        &self.adapter
    }

    pub fn journal(&self) -> &UpdateInstallJournal {
        &self.journal
    }

    /// Checks the configured HTTPS `latest.json` endpoint, verifies its pinned Ed25519 signature,
    /// and transitions the state machine when a newer SemVer release is available.
    pub fn check_for_updates(&mut self) -> Result<UpdateCheckOutcome, UpdaterError> {
        if !self.adapter.supports_self_update() {
            return Ok(UpdateCheckOutcome::DisabledByPolicy {
                reason: self
                    .adapter
                    .disabled_reason()
                    .unwrap_or_else(|| "self-update disabled by platform adapter".to_string()),
            });
        }
        validate_https_url(&self.config.manifest_url)?;

        let signed = self.transport.fetch_manifest(&self.config.manifest_url)?;
        let manifest = UpdateManifest::from_json(&signed.manifest_json)?;
        manifest.validate()?;
        manifest.verify_manifest_signature(
            &self.config.public_key_ed25519,
            &signed.signature_ed25519,
        )?;

        if !manifest.targets.contains_key(&self.config.target_key) {
            return Err(UpdaterError::TargetNotFound {
                target: self.config.target_key.clone(),
            });
        }

        let current_ver = SemVer::parse(&self.config.current_version)?;
        let latest_ver = manifest.parse_semver()?;
        if latest_ver <= current_ver {
            self.state = UpdaterState::UpToDate {
                version: self.config.current_version.clone(),
            };
            return Ok(UpdateCheckOutcome::UpToDate {
                current_version: self.config.current_version.clone(),
            });
        }

        self.state = UpdaterState::UpdateAvailable {
            manifest: manifest.clone(),
            target_key: self.config.target_key.clone(),
        };
        Ok(UpdateCheckOutcome::UpdateAvailable {
            manifest,
            target_key: self.config.target_key.clone(),
        })
    }

    /// Downloads the update into an isolated staging directory and verifies SHA-256 + Ed25519.
    ///
    /// On any transport, delta, digest, or signature failure, the staging directory is deleted
    /// immediately leaving zero temporary residue on disk.
    pub fn download_and_stage(&mut self) -> Result<StagedUpdateReceipt, UpdaterError> {
        if !self.adapter.supports_self_update() {
            return Err(UpdaterError::SelfUpdateDisabled {
                reason: self
                    .adapter
                    .disabled_reason()
                    .unwrap_or_else(|| "self-update disabled by platform adapter".to_string()),
            });
        }

        let (manifest, target_key) = match &self.state {
            UpdaterState::UpdateAvailable {
                manifest,
                target_key,
            } => (manifest.clone(), target_key.clone()),
            other => {
                return Err(UpdaterError::InvalidState {
                    expected: "update_available",
                    actual: other.kind_name().to_string(),
                });
            }
        };

        let artifact = manifest
            .targets
            .get(&target_key)
            .ok_or_else(|| UpdaterError::TargetNotFound {
                target: target_key.clone(),
            })?
            .clone();

        validate_https_url(&artifact.url)?;
        if let Some(delta_url) = &artifact.delta_url {
            validate_https_url(delta_url)?;
        }

        let seq = STAGE_SEQ.fetch_add(1, Ordering::Relaxed);
        let safe_ver: String = manifest
            .version
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let staged_dir = self
            .config
            .staging_root
            .join(format!("stage-{safe_ver}-{seq}"));
        fs::create_dir_all(&staged_dir).map_err(|err| UpdaterError::IoFailed {
            path: staged_dir.clone(),
            reason: err.to_string(),
        })?;

        match self.stage_payload_into(&staged_dir, &manifest, &target_key, &artifact) {
            Ok((artifact_path, used_delta, digest_hex, size_bytes)) => {
                self.state = UpdaterState::Staged {
                    manifest: manifest.clone(),
                    target_key: target_key.clone(),
                    staged_dir: staged_dir.clone(),
                    artifact_path: artifact_path.clone(),
                    used_delta,
                };
                Ok(StagedUpdateReceipt {
                    version: manifest.version,
                    target_key,
                    staged_dir,
                    artifact_path,
                    sha256: digest_hex,
                    used_delta,
                    size_bytes,
                })
            }
            Err(err) => {
                let _ = remove_path_if_exists(&staged_dir);
                Err(err)
            }
        }
    }

    fn stage_payload_into(
        &self,
        staged_dir: &Path,
        manifest: &UpdateManifest,
        target_key: &str,
        artifact: &UpdateTargetArtifact,
    ) -> Result<(PathBuf, bool, String, usize), UpdaterError> {
        let (payload, used_delta) = if self.config.prefer_delta
            && let Some(delta_url) = &artifact.delta_url
            && self.config.install_path.is_file()
        {
            let old_bytes =
                fs::read(&self.config.install_path).map_err(|err| UpdaterError::IoFailed {
                    path: self.config.install_path.clone(),
                    reason: err.to_string(),
                })?;
            let patch_bytes = self.transport.download_artifact(delta_url)?;
            let reconstructed = apply_block_delta(&old_bytes, &patch_bytes)?;
            (reconstructed, true)
        } else {
            let full_bytes = self.transport.download_artifact(&artifact.url)?;
            (full_bytes, false)
        };

        let artifact_path = staged_dir.join("payload.bin");
        fs::write(&artifact_path, &payload).map_err(|err| UpdaterError::IoFailed {
            path: artifact_path.clone(),
            reason: err.to_string(),
        })?;

        manifest.verify_artifact(target_key, &self.config.public_key_ed25519, &payload)?;
        let digest_hex = sha256_hex(&payload);
        Ok((artifact_path, used_delta, digest_hex, payload.len()))
    }

    /// Applies the verified staged update through the configured platform adapter and cleans up
    /// the staging directory.
    pub fn apply_staged_update(&mut self) -> Result<UpdateApplyOutcome, UpdaterError> {
        let (manifest, target_key, staged_dir, artifact_path, used_delta) = match &self.state {
            UpdaterState::Staged {
                manifest,
                target_key,
                staged_dir,
                artifact_path,
                used_delta,
            } => (
                manifest.clone(),
                target_key.clone(),
                staged_dir.clone(),
                artifact_path.clone(),
                *used_delta,
            ),
            other => {
                return Err(UpdaterError::InvalidState {
                    expected: "staged",
                    actual: other.kind_name().to_string(),
                });
            }
        };

        let artifact =
            manifest
                .targets
                .get(&target_key)
                .ok_or_else(|| UpdaterError::TargetNotFound {
                    target: target_key.clone(),
                })?;

        let ctx = StagedUpdateContext {
            current_version: &self.config.current_version,
            manifest: &manifest,
            target_key: &target_key,
            artifact,
            staged_artifact_path: &artifact_path,
            install_path: &self.config.install_path,
            journal: &self.journal,
            used_delta,
        };

        let outcome = self.adapter.apply_staged_update(&ctx);
        let _ = remove_path_if_exists(&staged_dir);

        let outcome = outcome?;
        match &outcome {
            UpdateApplyOutcome::AppliedPendingRestart {
                from_version,
                to_version,
                ..
            } => {
                self.state = UpdaterState::PendingRestart {
                    from_version: from_version.clone(),
                    to_version: to_version.clone(),
                };
            }
            UpdateApplyOutcome::ReadOnlyPackageNotice { .. }
            | UpdateApplyOutcome::DisabledByPolicy { .. } => {
                self.state = UpdaterState::Idle;
            }
        }
        Ok(outcome)
    }

    /// Confirms the newly booted version is healthy and deletes the `.prev` backup.
    pub fn confirm_boot_healthy(&mut self) -> Result<BootRecoveryOutcome, UpdaterError> {
        let outcome = self.journal.confirm_boot_healthy()?;
        if let BootRecoveryOutcome::ConfirmedHealthy { version } = &outcome {
            self.config.current_version = version.clone();
            self.state = UpdaterState::UpToDate {
                version: version.clone(),
            };
        }
        Ok(outcome)
    }

    /// Runs the first-boot health probe or automatically rolls back to `.prev` on probe failure
    /// or after an unconfirmed crash on the previous boot.
    pub fn recover_or_rollback_on_boot<F>(
        &mut self,
        health_probe: F,
    ) -> Result<BootRecoveryOutcome, UpdaterError>
    where
        F: FnOnce(&Path) -> Result<(), String>,
    {
        let outcome = self.journal.recover_or_rollback_on_boot(health_probe)?;
        match &outcome {
            BootRecoveryOutcome::ConfirmedHealthy { version } => {
                self.config.current_version = version.clone();
                self.state = UpdaterState::UpToDate {
                    version: version.clone(),
                };
            }
            BootRecoveryOutcome::RolledBack {
                failed_version,
                restored_version,
                reason,
            } => {
                self.config.current_version = restored_version.clone();
                self.state = UpdaterState::RolledBack {
                    from_version: failed_version.clone(),
                    restored_version: restored_version.clone(),
                    reason: reason.clone(),
                };
            }
            BootRecoveryOutcome::NoPendingUpdate => {}
        }
        Ok(outcome)
    }
}

/// Returns the canonical `latest.json` target key for the current compile target.
pub const fn current_target_key() -> &'static str {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "macos-aarch64"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "macos-x86_64"
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "windows-x86_64"
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        "windows-aarch64"
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "linux-x86_64"
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        "linux-aarch64"
    }
    #[cfg(not(any(
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "aarch64"),
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64"),
    )))]
    {
        "unsupported"
    }
}
