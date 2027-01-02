//! iOS toolchain probing (aligned with `platform-shells/scripts/build-ios.sh`) and run planning.

use std::path::Path;
use std::process::Command;

use crate::cli::args::DevTarget;

use super::{
    CommandStep, DoctorCheck, RunPlanOptions, SystemToolchainAdapter, TargetDoctorReport,
    find_in_path, has_binary, is_executable_file,
};

#[derive(Debug, Clone)]
pub(crate) struct IosProbe {
    pub cargo_ok: bool,
    pub xcode_dev_dir: Option<String>,
    pub rust_target_device_installed: bool,
    pub rust_target_sim_installed: bool,
    pub local_signing_ok: bool,
    pub detected_devices: Vec<String>,
}

/// Resolves `DEVELOPER_DIR` with explicit empty-env override support for isolated testing.
pub(crate) fn detect_xcode_dev_dir() -> Option<String> {
    if let Some(env_val) = std::env::var_os("DEVELOPER_DIR") {
        if env_val.is_empty() {
            return None;
        }
        let path = Path::new(&env_val);
        let has_xcodebuild = is_executable_file(&path.join("usr/bin/xcodebuild"))
            || find_in_path("xcodebuild").is_some();
        return (path.is_dir() && has_xcodebuild).then(|| path.display().to_string());
    }
    let xcode_app = Path::new("/Applications/Xcode.app/Contents/Developer");
    if xcode_app.is_dir() && is_executable_file(&xcode_app.join("usr/bin/xcodebuild")) {
        return Some(xcode_app.display().to_string());
    }
    None
}

fn local_signing_present(workspace_root: &Path) -> bool {
    let path = workspace_root.join("platform-shells/ios/LocalSigning.xcconfig");
    std::fs::read_to_string(path)
        .ok()
        .is_some_and(|s| s.contains("DEVELOPMENT_TEAM"))
}

fn xcrun_program(dev_dir: &str) -> String {
    let bundled = Path::new(dev_dir).join("usr/bin/xcrun");
    if is_executable_file(&bundled) {
        return bundled.display().to_string();
    }
    "xcrun".into()
}

fn detect_ios_devices(dev_dir: &str) -> Vec<String> {
    let mut devices = Vec::new();
    let xcrun = xcrun_program(dev_dir);

    if let Ok(out) = Command::new(&xcrun)
        .env("DEVELOPER_DIR", dev_dir)
        .args(["devicectl", "list", "devices"])
        .output()
        && out.status.success()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if line.contains("iPhone") || line.contains("iPad") {
                devices.push(line.trim().to_string());
            }
        }
    }

    if let Ok(out) = Command::new(&xcrun)
        .env("DEVELOPER_DIR", dev_dir)
        .args(["simctl", "list", "devices", "booted"])
        .output()
        && out.status.success()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if line.contains("(Booted)") {
                devices.push(format!("simulator: {}", line.trim()));
            }
        }
    }

    devices
}

pub(crate) fn detect_ios_probe(workspace_root: &Path) -> IosProbe {
    let xcode_dev_dir = detect_xcode_dev_dir();
    let detected_devices = xcode_dev_dir
        .as_deref()
        .map(detect_ios_devices)
        .unwrap_or_default();
    IosProbe {
        cargo_ok: has_binary("cargo"),
        xcode_dev_dir,
        rust_target_device_installed: SystemToolchainAdapter::has_rust_target("aarch64-apple-ios"),
        rust_target_sim_installed: SystemToolchainAdapter::has_rust_target("aarch64-apple-ios-sim"),
        local_signing_ok: local_signing_present(workspace_root),
        detected_devices,
    }
}

pub(crate) fn doctor_report_from_probe(probe: &IosProbe) -> TargetDoctorReport {
    let build_ready =
        probe.cargo_ok && probe.xcode_dev_dir.is_some() && probe.rust_target_device_installed;
    let device_ok = probe.xcode_dev_dir.is_some() && !probe.detected_devices.is_empty();

    let target_detail = match (
        probe.rust_target_device_installed,
        probe.rust_target_sim_installed,
    ) {
        (true, true) => "aarch64-apple-ios and aarch64-apple-ios-sim installed".into(),
        (true, false) => {
            "aarch64-apple-ios installed (optional simulator target aarch64-apple-ios-sim missing)"
                .into()
        }
        (false, _) => "aarch64-apple-ios missing".into(),
    };

    let device_detail = if probe.xcode_dev_dir.is_none() {
        "Xcode unavailable; iOS device/simulator connectivity cannot be verified (build/package checks reported independently)".into()
    } else if probe.detected_devices.is_empty() {
        if build_ready {
            "app is buildable (Xcode and Rust iOS target ready), but no connected iOS device or booted simulator detected".into()
        } else {
            "no connected iOS device or booted simulator detected".into()
        }
    } else {
        format!(
            "{} iOS device(s)/simulator(s) ready: {}",
            probe.detected_devices.len(),
            probe.detected_devices.join(", ")
        )
    };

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
            name: "xcode_developer_dir".into(),
            ok: probe.xcode_dev_dir.is_some(),
            detail: probe
                .xcode_dev_dir
                .clone()
                .unwrap_or_else(|| "Full Xcode.app / xcodebuild not detected".into()),
            fix_hint: probe.xcode_dev_dir.is_none().then(|| {
                "Install Xcode.app and run xcode-select --switch /Applications/Xcode.app/Contents/Developer".into()
            }),
        },
        DoctorCheck {
            name: "rust_target_aarch64_apple_ios".into(),
            ok: probe.rust_target_device_installed,
            detail: target_detail,
            fix_hint: (!probe.rust_target_device_installed)
                .then(|| "rustup target add aarch64-apple-ios aarch64-apple-ios-sim".into()),
        },
        DoctorCheck {
            name: "ios_local_signing_xcconfig".into(),
            ok: probe.local_signing_ok,
            detail: if probe.local_signing_ok {
                "Untracked platform-shells/ios/LocalSigning.xcconfig configured".into()
            } else {
                "LocalSigning.xcconfig missing DEVELOPMENT_TEAM".into()
            },
            fix_hint: (!probe.local_signing_ok).then(|| {
                "Create untracked platform-shells/ios/LocalSigning.xcconfig with `DEVELOPMENT_TEAM = <YOUR_TEAM_ID>`".into()
            }),
        },
        DoctorCheck {
            name: "ios_device".into(),
            ok: device_ok,
            detail: device_detail,
            fix_hint: (!device_ok).then(|| {
                "Connect an iPhone/iPad (trust this host, Developer Mode enabled) or boot an iOS Simulator, then re-run `is doctor --target ios`.".into()
            }),
        },
    ];

    TargetDoctorReport::from_checks(DevTarget::Ios, checks, probe.detected_devices.clone())
}

pub(crate) fn probe_ios_doctor(workspace_root: &Path) -> TargetDoctorReport {
    let probe = detect_ios_probe(workspace_root);
    doctor_report_from_probe(&probe)
}

pub(crate) fn plan_ios_run(opts: &RunPlanOptions) -> Vec<CommandStep> {
    let mut steps = Vec::new();
    let dev_dir = detect_xcode_dev_dir()
        .unwrap_or_else(|| "/Applications/Xcode.app/Contents/Developer".into());
    if !opts.swift_only_fast_path {
        let mut build_args = vec![
            "platform-shells/scripts/build-ios.sh".into(),
            "--device".into(),
        ];
        if opts.release {
            build_args.push("--release".into());
        } else {
            build_args.push("--debug".into());
        }
        steps.push(CommandStep {
            label: "Cross-compile zero-winit/zero-Web-DOM Rust core & XCFramework".into(),
            program: "bash".into(),
            args: build_args,
            env: vec![("DEVELOPER_DIR".into(), dev_dir.clone())],
        });
    }

    let config = if opts.release { "Release" } else { "Debug" };
    let dest = opts
        .device
        .as_deref()
        .map(|id| format!("id={id}"))
        .unwrap_or_else(|| "generic/platform=iOS".into());
    let derived = "/tmp/ironside-device-dd";
    steps.push(CommandStep {
        label: format!("Build & sign IronsideDemoApp ({config}) via LocalSigning.xcconfig"),
        program: "xcodebuild".into(),
        args: vec![
            "-project".into(),
            "platform-shells/ios/IronsideDemoApp.xcodeproj".into(),
            "-scheme".into(),
            "IronsideDemoApp".into(),
            "-configuration".into(),
            config.into(),
            "-destination".into(),
            dest,
            "-derivedDataPath".into(),
            derived.into(),
            "-allowProvisioningUpdates".into(),
            "build".into(),
        ],
        env: vec![("DEVELOPER_DIR".into(), dev_dir.clone())],
    });

    if let Some(device_id) = &opts.device {
        let app_path = format!("{derived}/Build/Products/{config}-iphoneos/IronsideDemoApp.app");
        steps.push(CommandStep {
            label: "Install signed .app onto physical iOS device".into(),
            program: "xcrun".into(),
            args: vec![
                "devicectl".into(),
                "device".into(),
                "install".into(),
                "app".into(),
                "--device".into(),
                device_id.clone(),
                app_path,
            ],
            env: vec![("DEVELOPER_DIR".into(), dev_dir.clone())],
        });
        steps.push(CommandStep {
            label: "Launch app on physical iOS device".into(),
            program: "xcrun".into(),
            args: vec![
                "devicectl".into(),
                "device".into(),
                "process".into(),
                "launch".into(),
                "--device".into(),
                device_id.clone(),
                "--terminate-existing".into(),
                "ai.yundu.ironside.demo".into(),
            ],
            env: vec![("DEVELOPER_DIR".into(), dev_dir)],
        });
    }
    steps
}
