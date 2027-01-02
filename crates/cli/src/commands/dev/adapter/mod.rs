//! Mockable platform toolchain adapter for `is doctor`, `is run`, `is dev`, and `is package`
//! across Desktop, iOS, Android, HarmonyOS, and ESP32/Embedded (ADR-0034 / ADR-0049 / ADR-0054).

pub(crate) mod android;
pub(crate) mod desktop;
pub(crate) mod ios;
mod plan;
mod readiness;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::cli::args::DevTarget;

use super::harmonyos;

pub(crate) use readiness::compute_readiness;
pub use readiness::{DoctorCheck, TargetDoctorReport};

/// Concrete command step executed by `is run`, `is dev`, or `is package`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommandStep {
    pub label: String,
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// Options governing build/run/package command plan generation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunPlanOptions {
    pub target: DevTarget,
    pub device: Option<String>,
    pub release: bool,
    pub dev_reload_state: Option<PathBuf>,
    pub swift_only_fast_path: bool,
    pub package: Option<String>,
    pub bin: Option<String>,
    pub example: Option<String>,
}

/// Handle to a non-blocking spawned child process managed by the live dev loop.
pub trait RunningChildProcess {
    /// Returns `Ok(Some(exit_code))` once the process has exited, or `Ok(None)` while still running.
    fn try_wait(&mut self) -> Result<Option<i32>, String>;
    /// Terminates the running process cleanly and reaps its exit status.
    fn kill_and_wait(&mut self) -> Result<(), String>;
}

/// Pluggable toolchain boundary allowing full offline unit testing without physical devices.
pub trait TargetToolchainAdapter {
    fn probe_doctor(&self, target: DevTarget, workspace_root: &Path) -> TargetDoctorReport;
    fn plan_run(
        &self,
        opts: &RunPlanOptions,
        workspace_root: &Path,
    ) -> Result<Vec<CommandStep>, String>;
    fn plan_package(
        &self,
        target: DevTarget,
        workspace_root: &Path,
    ) -> Result<Vec<CommandStep>, String>;
    fn execute_step(&self, step: &CommandStep, workspace_root: &Path) -> Result<i32, String>;

    /// Launches a step without blocking so `is dev --qr` can pump Live Preview IPC and file
    /// watching concurrently while the child app process is alive.
    fn spawn_step(
        &self,
        step: &CommandStep,
        workspace_root: &Path,
    ) -> Result<Box<dyn RunningChildProcess>, String> {
        let code = self.execute_step(step, workspace_root)?;
        Ok(Box::new(plan::ImmediateChildProcess::new(code)))
    }
}

/// Production host adapter targeting local Cargo, Xcode/devicectl, Android NDK/adb, DevEco/hdc,
/// and `ironside-xtask`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemToolchainAdapter;

impl SystemToolchainAdapter {
    pub(crate) fn has_rust_target(triple: &str) -> bool {
        Command::new("rustup")
            .args(["target", "list", "--installed"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .any(|line| line.trim() == triple)
            })
            .unwrap_or(false)
    }
}

pub(crate) fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

pub(crate) fn is_executable_file(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.is_file()
            && std::fs::metadata(path)
                .map(|m| m.permissions().mode() & 0o111 != 0)
                .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

pub(crate) fn find_in_path(program: &str) -> Option<PathBuf> {
    let path_env = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_env) {
        let candidate = dir.join(program);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
        #[cfg(windows)]
        for ext in ["exe", "cmd", "bat"] {
            let candidate = dir.join(format!("{program}.{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

pub(crate) fn has_binary(program: &str) -> bool {
    Command::new(program)
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

pub(crate) fn check_rust_cargo() -> DoctorCheck {
    let cargo_ok = has_binary("cargo");
    DoctorCheck {
        name: "rust_cargo".into(),
        ok: cargo_ok,
        detail: if cargo_ok {
            "cargo toolchain available".into()
        } else {
            "cargo not found on PATH".into()
        },
        fix_hint: (!cargo_ok).then(|| "Install Rust toolchain via https://rustup.rs".into()),
    }
}

/// Resolves the Ironside workspace root if `start` is a crate subdirectory (e.g. `crates/cli`),
/// while preserving isolated temporary directories passed in tests.
pub(crate) fn resolve_workspace_root(start: &Path) -> PathBuf {
    if start.join("platform-shells").is_dir() {
        return start.to_path_buf();
    }
    let mut cur = start.to_path_buf();
    for _ in 0..3 {
        if !cur.pop() {
            break;
        }
        if cur.join("platform-shells").is_dir() && cur.join("crates").is_dir() {
            return cur;
        }
    }
    start.to_path_buf()
}

impl TargetToolchainAdapter for SystemToolchainAdapter {
    fn probe_doctor(&self, target: DevTarget, workspace_root: &Path) -> TargetDoctorReport {
        let root = resolve_workspace_root(workspace_root);
        match target {
            DevTarget::Desktop | DevTarget::Macos | DevTarget::Linux | DevTarget::Windows => {
                desktop::probe_desktop_doctor(target, &root)
            }
            DevTarget::Ios => ios::probe_ios_doctor(&root),
            DevTarget::Android => android::probe_android_doctor(&root),
            DevTarget::Harmonyos => {
                let mut checks = vec![check_rust_cargo()];
                let harmony = harmonyos::probe_harmonyos_doctor(&root);
                checks.extend(harmony.checks);
                TargetDoctorReport::from_checks(target, checks, harmony.detected_devices)
            }
            DevTarget::Esp32 | DevTarget::Embedded => {
                crate::commands::hardware::toolchain::probe_embedded_doctor(target, &root)
            }
        }
    }

    fn plan_run(
        &self,
        opts: &RunPlanOptions,
        workspace_root: &Path,
    ) -> Result<Vec<CommandStep>, String> {
        let root = resolve_workspace_root(workspace_root);
        match opts.target {
            DevTarget::Desktop | DevTarget::Macos | DevTarget::Linux | DevTarget::Windows => {
                Ok(desktop::plan_desktop_run(opts))
            }
            DevTarget::Ios => Ok(ios::plan_ios_run(opts)),
            DevTarget::Android => android::plan_android_run(opts, &root),
            DevTarget::Harmonyos => harmonyos::plan_harmonyos_run(opts, &root),
            DevTarget::Esp32 | DevTarget::Embedded => Ok(
                crate::commands::hardware::toolchain::plan_embedded_run(opts),
            ),
        }
    }

    fn plan_package(
        &self,
        target: DevTarget,
        workspace_root: &Path,
    ) -> Result<Vec<CommandStep>, String> {
        plan::plan_package(target, workspace_root)
    }

    fn execute_step(&self, step: &CommandStep, workspace_root: &Path) -> Result<i32, String> {
        plan::execute_step(step, workspace_root)
    }

    fn spawn_step(
        &self,
        step: &CommandStep,
        workspace_root: &Path,
    ) -> Result<Box<dyn RunningChildProcess>, String> {
        plan::spawn_step(step, workspace_root)
    }
}
