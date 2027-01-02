//! Desktop platform updater adapters (macOS Sparkle, Windows Velopack/WiX, Linux AppImage/deb).

use std::fs;
use std::path::{Path, PathBuf};

use super::journal::UpdateInstallJournal;
use super::manifest::{UpdateManifest, UpdateTargetArtifact};
use super::state::UpdaterError;

/// Outcome of applying a verified staged update through a desktop platform adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateApplyOutcome {
    /// New version atomically swapped into place with `.prev` backup and `pending-health-check`.
    AppliedPendingRestart {
        from_version: String,
        to_version: String,
        install_path: PathBuf,
        backup_path: PathBuf,
        relaunch_command: Option<String>,
        used_delta: bool,
    },
    /// Read-only system package installation (e.g. `.deb`, `/usr`, `/opt`): notify user only.
    ReadOnlyPackageNotice {
        current_version: String,
        available_version: String,
        install_path: PathBuf,
        package_manager_hint: String,
        download_url: String,
    },
    /// In-app self-update disabled by store/sandbox policy (e.g. Mac App Store App Sandbox).
    DisabledByPolicy { reason: String },
}

/// Verified staged update context passed to [`PlatformUpdaterAdapter::apply_staged_update`].
pub struct StagedUpdateContext<'a> {
    pub current_version: &'a str,
    pub manifest: &'a UpdateManifest,
    pub target_key: &'a str,
    pub artifact: &'a UpdateTargetArtifact,
    pub staged_artifact_path: &'a Path,
    pub install_path: &'a Path,
    pub journal: &'a UpdateInstallJournal,
    pub used_delta: bool,
}

/// Platform-specific installer/swap contract for desktop auto-updating.
pub trait PlatformUpdaterAdapter {
    fn target_platform_name(&self) -> &'static str;

    fn supports_self_update(&self) -> bool {
        true
    }

    fn disabled_reason(&self) -> Option<String> {
        None
    }

    fn apply_staged_update(
        &self,
        ctx: &StagedUpdateContext<'_>,
    ) -> Result<UpdateApplyOutcome, UpdaterError>;
}

/// macOS Sparkle-style `.app` / `.dmg` atomic updater adapter.
///
/// Set `app_sandbox_disabled = true` for Mac App Store App Sandbox builds to cleanly disable
/// in-app self-updates and comply with App Store Review Guidelines.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MacOsUpdaterAdapter {
    /// When `true`, self-update is disabled due to Mac App Store App Sandbox policy.
    pub app_sandbox_disabled: bool,
}

impl MacOsUpdaterAdapter {
    pub const fn new(app_sandbox_disabled: bool) -> Self {
        Self {
            app_sandbox_disabled,
        }
    }

    /// Direct-distribution adapter (notarized `.app` / `.dmg` with Sparkle-style replacement).
    pub const fn direct_distribution() -> Self {
        Self {
            app_sandbox_disabled: false,
        }
    }

    /// Mac App Store App Sandbox adapter that refuses in-app self-modification.
    pub const fn app_store_sandboxed() -> Self {
        Self {
            app_sandbox_disabled: true,
        }
    }
}

impl PlatformUpdaterAdapter for MacOsUpdaterAdapter {
    fn target_platform_name(&self) -> &'static str {
        "macos"
    }

    fn supports_self_update(&self) -> bool {
        !self.app_sandbox_disabled
    }

    fn disabled_reason(&self) -> Option<String> {
        self.app_sandbox_disabled.then(|| {
            "in-app self-update is disabled for macOS App Sandbox / Mac App Store builds"
                .to_string()
        })
    }

    fn apply_staged_update(
        &self,
        ctx: &StagedUpdateContext<'_>,
    ) -> Result<UpdateApplyOutcome, UpdaterError> {
        if self.app_sandbox_disabled {
            return Ok(UpdateApplyOutcome::DisabledByPolicy {
                reason: self.disabled_reason().unwrap_or_default(),
            });
        }
        let fmt_lower = ctx.artifact.format.to_ascii_lowercase();
        if !matches!(
            fmt_lower.as_str(),
            "macos-app" | "macos-dmg" | "macos-zip" | "app" | "dmg"
        ) {
            return Err(UpdaterError::InvalidManifest {
                reason: format!(
                    "unsupported macOS artifact format `{}` for target `{}`",
                    ctx.artifact.format, ctx.target_key
                ),
            });
        }

        let record = ctx.journal.commit_atomic_swap(
            ctx.install_path,
            ctx.staged_artifact_path,
            ctx.current_version,
            &ctx.manifest.version,
        )?;
        Ok(UpdateApplyOutcome::AppliedPendingRestart {
            from_version: ctx.current_version.to_string(),
            to_version: ctx.manifest.version.clone(),
            install_path: record.install_path.clone(),
            backup_path: record.backup_path,
            relaunch_command: Some(format!("open -n \"{}\"", record.install_path.display())),
            used_delta: ctx.used_delta,
        })
    }
}

/// Windows Velopack / WiX signed delta or silent installer adapter with rollback journal support.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsUpdaterAdapter {
    pub silent_installer_args: Vec<String>,
    pub allow_delta_patch: bool,
}

impl Default for WindowsUpdaterAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowsUpdaterAdapter {
    pub fn new() -> Self {
        Self {
            silent_installer_args: vec!["/qn".to_string(), "/norestart".to_string()],
            allow_delta_patch: true,
        }
    }

    pub fn with_silent_args(mut self, args: Vec<String>) -> Self {
        self.silent_installer_args = args;
        self
    }

    pub fn with_delta_patch(mut self, allow: bool) -> Self {
        self.allow_delta_patch = allow;
        self
    }
}

impl PlatformUpdaterAdapter for WindowsUpdaterAdapter {
    fn target_platform_name(&self) -> &'static str {
        "windows"
    }

    fn apply_staged_update(
        &self,
        ctx: &StagedUpdateContext<'_>,
    ) -> Result<UpdateApplyOutcome, UpdaterError> {
        let fmt_lower = ctx.artifact.format.to_ascii_lowercase();
        let is_msi = matches!(fmt_lower.as_str(), "windows-msi" | "msi");
        let is_velopack = matches!(
            fmt_lower.as_str(),
            "windows-velopack" | "windows-delta" | "windows-exe" | "windows-zip" | "exe"
        );
        if !is_msi && !is_velopack {
            return Err(UpdaterError::InvalidManifest {
                reason: format!(
                    "unsupported Windows artifact format `{}` for target `{}`",
                    ctx.artifact.format, ctx.target_key
                ),
            });
        }
        if ctx.used_delta && !self.allow_delta_patch {
            return Err(UpdaterError::DeltaPatchFailed {
                reason: "delta patch disabled by WindowsUpdaterAdapter policy".to_string(),
            });
        }

        let record = ctx.journal.commit_atomic_swap(
            ctx.install_path,
            ctx.staged_artifact_path,
            ctx.current_version,
            &ctx.manifest.version,
        )?;
        let relaunch_command = if is_msi {
            let args = self.silent_installer_args.join(" ");
            Some(format!(
                "msiexec /i \"{}\" {}",
                record.install_path.display(),
                args
            ))
        } else {
            Some(format!("\"{}\"", record.install_path.display()))
        };
        Ok(UpdateApplyOutcome::AppliedPendingRestart {
            from_version: ctx.current_version.to_string(),
            to_version: ctx.manifest.version.clone(),
            install_path: record.install_path,
            backup_path: record.backup_path,
            relaunch_command,
            used_delta: ctx.used_delta,
        })
    }
}

/// Linux `.AppImage` block-delta atomic updater and `.deb`/system package read-only detector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinuxUpdaterAdapter {
    pub read_only_prefixes: Vec<PathBuf>,
}

impl Default for LinuxUpdaterAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl LinuxUpdaterAdapter {
    pub fn new() -> Self {
        Self {
            read_only_prefixes: vec![
                PathBuf::from("/usr"),
                PathBuf::from("/opt"),
                PathBuf::from("/bin"),
                PathBuf::from("/sbin"),
                PathBuf::from("/lib"),
                PathBuf::from("/snap"),
                PathBuf::from("/var/lib/flatpak"),
            ],
        }
    }

    pub fn with_read_only_prefixes(mut self, prefixes: Vec<PathBuf>) -> Self {
        self.read_only_prefixes = prefixes;
        self
    }

    /// Returns `true` when `install_path` or `format` indicates a system-managed read-only package.
    pub fn is_read_only_system_install(&self, install_path: &Path, format: &str) -> bool {
        let fmt_lower = format.to_ascii_lowercase();
        if matches!(
            fmt_lower.as_str(),
            "linux-deb" | "linux-rpm" | "deb" | "rpm" | "linux-system"
        ) {
            return true;
        }
        if self
            .read_only_prefixes
            .iter()
            .any(|prefix| install_path.starts_with(prefix))
        {
            return true;
        }
        if let Some(parent) = install_path.parent()
            && let Ok(meta) = fs::metadata(parent)
            && meta.permissions().readonly()
        {
            return true;
        }
        false
    }
}

impl PlatformUpdaterAdapter for LinuxUpdaterAdapter {
    fn target_platform_name(&self) -> &'static str {
        "linux"
    }

    fn apply_staged_update(
        &self,
        ctx: &StagedUpdateContext<'_>,
    ) -> Result<UpdateApplyOutcome, UpdaterError> {
        if self.is_read_only_system_install(ctx.install_path, &ctx.artifact.format) {
            let hint = if ctx.artifact.format.to_ascii_lowercase().contains("deb") {
                "Upgrade via your distribution package manager (e.g. `sudo apt update && sudo apt upgrade`)."
            } else {
                "Installation resides in a read-only system directory; upgrade via your system package manager."
            };
            return Ok(UpdateApplyOutcome::ReadOnlyPackageNotice {
                current_version: ctx.current_version.to_string(),
                available_version: ctx.manifest.version.clone(),
                install_path: ctx.install_path.to_path_buf(),
                package_manager_hint: hint.to_string(),
                download_url: ctx.artifact.url.clone(),
            });
        }

        let fmt_lower = ctx.artifact.format.to_ascii_lowercase();
        if !matches!(
            fmt_lower.as_str(),
            "linux-appimage" | "linux-appimage-delta" | "appimage"
        ) {
            return Err(UpdaterError::InvalidManifest {
                reason: format!(
                    "unsupported Linux artifact format `{}` for target `{}`",
                    ctx.artifact.format, ctx.target_key
                ),
            });
        }

        let record = ctx.journal.commit_atomic_swap(
            ctx.install_path,
            ctx.staged_artifact_path,
            ctx.current_version,
            &ctx.manifest.version,
        )?;
        #[cfg(unix)]
        if record.install_path.is_file() {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&record.install_path, fs::Permissions::from_mode(0o755));
        }

        Ok(UpdateApplyOutcome::AppliedPendingRestart {
            from_version: ctx.current_version.to_string(),
            to_version: ctx.manifest.version.clone(),
            install_path: record.install_path.clone(),
            backup_path: record.backup_path,
            relaunch_command: Some(format!("\"{}\"", record.install_path.display())),
            used_delta: ctx.used_delta,
        })
    }
}
