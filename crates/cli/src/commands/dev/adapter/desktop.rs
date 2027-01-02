//! Desktop (`desktop`, `macos`, `linux`, `windows`) toolchain probing and run planning.

use std::path::{Path, PathBuf};

use crate::cli::args::DevTarget;

use super::{
    CommandStep, DoctorCheck, RunPlanOptions, TargetDoctorReport, find_in_path, has_binary,
};

#[derive(Debug, Clone)]
pub(crate) struct DesktopProbe {
    pub cargo_ok: bool,
    pub linker: Option<PathBuf>,
    pub host_os: &'static str,
    pub host_arch: &'static str,
}

fn detect_native_linker() -> Option<PathBuf> {
    #[cfg(windows)]
    let candidates = ["link", "cl", "clang", "gcc", "cc"];
    #[cfg(not(windows))]
    let candidates = ["cc", "clang", "gcc"];

    candidates.into_iter().find_map(find_in_path)
}

pub(crate) fn detect_desktop_probe() -> DesktopProbe {
    DesktopProbe {
        cargo_ok: has_binary("cargo"),
        linker: detect_native_linker(),
        host_os: std::env::consts::OS,
        host_arch: std::env::consts::ARCH,
    }
}

fn host_matches_target(target: DevTarget, host_os: &str) -> bool {
    match target {
        DevTarget::Desktop => true,
        DevTarget::Macos => host_os == "macos",
        DevTarget::Linux => host_os == "linux",
        DevTarget::Windows => host_os == "windows",
        _ => false,
    }
}

pub(crate) fn doctor_report_from_probe(
    target: DevTarget,
    probe: &DesktopProbe,
) -> TargetDoctorReport {
    let host_ok = host_matches_target(target, probe.host_os);
    let linker_ok = probe.linker.is_some();
    let package_ok = probe.cargo_ok && linker_ok && host_ok;

    let checks = vec![
        DoctorCheck {
            name: "rust_cargo".into(),
            ok: probe.cargo_ok,
            detail: if probe.cargo_ok {
                "cargo toolchain available".into()
            } else {
                "cargo not found on PATH".into()
            },
            fix_hint: (!probe.cargo_ok)
                .then(|| "Install Rust toolchain via https://rustup.rs".into()),
        },
        DoctorCheck {
            name: "desktop_native_linker".into(),
            ok: linker_ok,
            detail: match &probe.linker {
                Some(path) => format!("native C/system linker detected at {}", path.display()),
                None => "native C/system linker (cc/clang/gcc) not found on PATH".into(),
            },
            fix_hint: (!linker_ok).then(|| {
                "Install platform C build tools (Xcode CLT on macOS, build-essential on Linux, MSVC Build Tools on Windows).".into()
            }),
        },
        DoctorCheck {
            name: "desktop_package_toolchain".into(),
            ok: package_ok,
            detail: if package_ok {
                format!(
                    "native {} packaging toolchain ready via cargo + ironside-xtask",
                    target.as_str()
                )
            } else if !host_ok {
                format!(
                    "cannot package `{}` natively on `{}` host",
                    target.as_str(),
                    probe.host_os
                )
            } else {
                "desktop packaging blocked until cargo and native linker are available".into()
            },
            fix_hint: (!package_ok).then(|| {
                if !host_ok {
                    format!("Run `is package --target {}` on a `{}` host.", target.as_str(), target.as_str())
                } else {
                    "Install Rust (`cargo`) and a system C linker, then re-run `is doctor --target desktop`.".into()
                }
            }),
        },
        DoctorCheck {
            name: "desktop_host_runtime".into(),
            ok: host_ok,
            detail: if host_ok {
                format!(
                    "local desktop host ready ({}/{})",
                    probe.host_os, probe.host_arch
                )
            } else {
                format!(
                    "host OS `{}` cannot directly execute `{}` desktop binaries",
                    probe.host_os,
                    target.as_str()
                )
            },
            fix_hint: (!host_ok).then(|| {
                format!(
                    "Switch to `--target desktop` (or `--target {}`) on this host, or run on a `{}` machine.",
                    probe.host_os,
                    target.as_str()
                )
            }),
        },
    ];

    let detected_devices = if host_ok {
        vec![format!(
            "local-host ({}/{})",
            probe.host_os, probe.host_arch
        )]
    } else {
        Vec::new()
    };

    TargetDoctorReport::from_checks(target, checks, detected_devices)
}

pub(crate) fn probe_desktop_doctor(
    target: DevTarget,
    _workspace_root: &Path,
) -> TargetDoctorReport {
    let probe = detect_desktop_probe();
    doctor_report_from_probe(target, &probe)
}

pub(crate) fn plan_desktop_run(opts: &RunPlanOptions) -> Vec<CommandStep> {
    let mut args = vec!["run".into()];
    let pkg = opts.package.as_deref().unwrap_or("ironside-ui");
    args.extend(["-p".into(), pkg.into()]);
    if let Some(bin) = &opts.bin {
        args.extend(["--bin".into(), bin.clone()]);
    } else {
        let example = opts.example.as_deref().unwrap_or("daypulse");
        args.extend(["--example".into(), example.into()]);
    }
    if opts.release {
        args.push("--release".into());
    } else {
        args.extend(["--features".into(), "debug".into()]);
    }
    let mut env = Vec::new();
    if let Some(state_path) = &opts.dev_reload_state
        && !opts.release
    {
        env.push((
            "IRONSIDE_DEV_RELOAD_STATE".into(),
            state_path.display().to_string(),
        ));
    }
    vec![CommandStep {
        label: "Build & run native desktop app (zero Web DOM)".into(),
        program: "cargo".into(),
        args,
        env,
    }]
}
