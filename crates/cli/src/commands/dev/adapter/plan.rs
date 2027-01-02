//! Shared packaging plan and child process execution for `SystemToolchainAdapter`.

use std::path::Path;
use std::process::Command;

use crate::cli::args::DevTarget;

use super::{CommandStep, RunningChildProcess};

pub(super) struct SystemChildProcess {
    program: String,
    child: std::process::Child,
}

impl RunningChildProcess for SystemChildProcess {
    fn try_wait(&mut self) -> Result<Option<i32>, String> {
        match self.child.try_wait() {
            Ok(Some(status)) => Ok(Some(status.code().unwrap_or(1))),
            Ok(None) => Ok(None),
            Err(err) => Err(format!("failed to poll `{}`: {err}", self.program)),
        }
    }

    fn kill_and_wait(&mut self) -> Result<(), String> {
        let _ = self.child.kill();
        let _ = self.child.wait();
        Ok(())
    }
}

pub(super) struct ImmediateChildProcess(Option<i32>);

impl ImmediateChildProcess {
    pub(super) fn new(code: i32) -> Self {
        Self(Some(code))
    }
}

impl RunningChildProcess for ImmediateChildProcess {
    fn try_wait(&mut self) -> Result<Option<i32>, String> {
        Ok(self.0.take().or(Some(0)))
    }

    fn kill_and_wait(&mut self) -> Result<(), String> {
        self.0 = Some(0);
        Ok(())
    }
}

pub(super) fn plan_package(
    target: DevTarget,
    _workspace_root: &Path,
) -> Result<Vec<CommandStep>, String> {
    if matches!(target, DevTarget::Esp32 | DevTarget::Embedded) {
        return Ok(crate::commands::hardware::toolchain::plan_embedded_package(
            target,
        ));
    }
    let pkg_target = match target {
        DevTarget::Desktop | DevTarget::Macos => "macos-app",
        DevTarget::Linux => "linux-appdir",
        DevTarget::Windows => "windows-wix",
        DevTarget::Ios => "ios-xcframework",
        DevTarget::Android => "android-aar",
        DevTarget::Harmonyos => "harmonyos-har",
        DevTarget::Esp32 | DevTarget::Embedded => unreachable!(),
    };
    Ok(vec![
        CommandStep {
            label: format!("Package {pkg_target} (target-exclusive native bundle)"),
            program: "cargo".into(),
            args: vec![
                "run".into(),
                "-p".into(),
                "ironside-xtask".into(),
                "--".into(),
                "package".into(),
                pkg_target.into(),
            ],
            env: Vec::new(),
        },
        CommandStep {
            label: format!("Audit {pkg_target} for six-platform slice & zero-Web/Preview residue"),
            program: "cargo".into(),
            args: vec![
                "run".into(),
                "-p".into(),
                "ironside-xtask".into(),
                "--".into(),
                "audit".into(),
            ],
            env: Vec::new(),
        },
    ])
}

pub(super) fn execute_step(step: &CommandStep, workspace_root: &Path) -> Result<i32, String> {
    let mut cmd = Command::new(&step.program);
    cmd.args(&step.args).current_dir(workspace_root);
    for (k, v) in &step.env {
        cmd.env(k, v);
    }
    let status = cmd
        .status()
        .map_err(|e| format!("failed to launch `{}`: {e}", step.program))?;
    Ok(status.code().unwrap_or(1))
}

pub(super) fn spawn_step(
    step: &CommandStep,
    workspace_root: &Path,
) -> Result<Box<dyn RunningChildProcess>, String> {
    let mut cmd = Command::new(&step.program);
    cmd.args(&step.args).current_dir(workspace_root);
    for (k, v) in &step.env {
        cmd.env(k, v);
    }
    let child = cmd
        .spawn()
        .map_err(|e| format!("failed to spawn `{}`: {e}", step.program))?;
    Ok(Box::new(SystemChildProcess {
        program: step.program.clone(),
        child,
    }))
}
