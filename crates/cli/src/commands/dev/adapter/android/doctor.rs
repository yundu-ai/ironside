use std::path::Path;

use crate::cli::args::DevTarget;

use super::super::{DoctorCheck, TargetDoctorReport};
use super::{AdbDevice, AndroidProbe, RUST_TARGET_ARM64, RUST_TARGET_X86_64, detect_android_probe};

fn device_check(probe: &AndroidProbe) -> DoctorCheck {
    let name = "android_device";
    if probe.adb.is_none() {
        return DoctorCheck {
            name: name.into(),
            ok: false,
            detail: "adb unavailable; Android device/emulator connectivity cannot be verified (build/package checks reported independently)".into(),
            fix_hint: Some(
                "Install Android Platform Tools (`adb`) via Android Studio SDK Manager or add `adb` to PATH.".into(),
            ),
        };
    }
    if let Some(err) = &probe.devices.error {
        return DoctorCheck {
            name: name.into(),
            ok: false,
            detail: format!(
                "adb device probe failed: {err} (build/package checks reported independently)"
            ),
            fix_hint: Some(
                "Verify `adb devices` works (restart adb server or authorize USB debugging), then re-run doctor.".into(),
            ),
        };
    }
    let online: Vec<&AdbDevice> = probe
        .devices
        .devices
        .iter()
        .filter(|d| d.is_online())
        .collect();
    if online.is_empty() {
        let unreachable: Vec<String> = probe
            .devices
            .devices
            .iter()
            .map(|d| format!("{} (state: {})", d.serial, d.state))
            .collect();
        let detail = if unreachable.is_empty() {
            "no connected Android device or running emulator detected by `adb devices`".into()
        } else {
            format!(
                "Android device(s) detected but not online: {}",
                unreachable.join(", ")
            )
        };
        return DoctorCheck {
            name: name.into(),
            ok: false,
            detail,
            fix_hint: Some(
                "Connect an ARM64 Android phone (Developer Options + USB debugging, authorize host) or start an Android Emulator, then verify `adb devices`.".into(),
            ),
        };
    }
    DoctorCheck {
        name: name.into(),
        ok: true,
        detail: format!(
            "{} Android target(s) online: {}",
            online.len(),
            online
                .iter()
                .map(|d| d.label())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        fix_hint: None,
    }
}

pub(crate) fn doctor_checks_from_probe(probe: &AndroidProbe) -> Vec<DoctorCheck> {
    let target_detail = match (
        probe.rust_target_arm64_installed,
        probe.rust_target_x86_64_installed,
    ) {
        (true, true) => format!("{RUST_TARGET_ARM64} and {RUST_TARGET_X86_64} installed"),
        (true, false) => format!(
            "{RUST_TARGET_ARM64} installed (optional x86_64 emulator target {RUST_TARGET_X86_64} missing)"
        ),
        (false, _) => format!("{RUST_TARGET_ARM64} missing"),
    };

    vec![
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
            name: "rust_target_aarch64_linux_android".into(),
            ok: probe.rust_target_arm64_installed,
            detail: target_detail,
            fix_hint: (!probe.rust_target_arm64_installed).then(|| {
                format!("rustup target add {RUST_TARGET_ARM64} {RUST_TARGET_X86_64}")
            }),
        },
        DoctorCheck {
            name: "android_ndk".into(),
            ok: probe.ndk_home.is_some(),
            detail: match &probe.ndk_home {
                Some(path) => format!(
                    "Android NDK detected at {} (toolchains/llvm/prebuilt present)",
                    path.display()
                ),
                None => {
                    "ANDROID_NDK_HOME / ANDROID_NDK_ROOT with toolchains/llvm/prebuilt not detected"
                        .into()
                }
            },
            fix_hint: probe.ndk_home.is_none().then(|| {
                "Install Android NDK (r26+) via Android Studio SDK Manager and export ANDROID_NDK_HOME=/path/to/ndk/<version>.".into()
            }),
        },
        DoctorCheck {
            name: "android_cargo_ndk".into(),
            ok: probe.cargo_ndk.is_some(),
            detail: match &probe.cargo_ndk {
                Some(path) => format!("cargo-ndk detected at {}", path.display()),
                None => "cargo-ndk not found on PATH (required by build-android.sh)".into(),
            },
            fix_hint: probe
                .cargo_ndk
                .is_none()
                .then(|| "cargo install cargo-ndk --locked".into()),
        },
        DoctorCheck {
            name: "android_sdk".into(),
            ok: probe.sdk_home.is_some(),
            detail: match &probe.sdk_home {
                Some(path) => format!("Android SDK detected at {}", path.display()),
                None => "ANDROID_HOME / ANDROID_SDK_ROOT not detected".into(),
            },
            fix_hint: probe.sdk_home.is_none().then(|| {
                "Install Android SDK (compileSdk 35, platform-tools, build-tools) and export ANDROID_HOME=/path/to/Android/Sdk.".into()
            }),
        },
        DoctorCheck {
            name: "android_gradle".into(),
            ok: probe.gradle.is_some(),
            detail: match &probe.gradle {
                Some(path) => format!("Gradle detected at {}", path.display()),
                None => "Neither platform-shells/android/gradlew nor `gradle` on PATH found".into(),
            },
            fix_hint: probe.gradle.is_none().then(|| {
                "Generate platform-shells/android/gradlew (`gradle wrapper` in platform-shells/android) or install Gradle on PATH.".into()
            }),
        },
        DoctorCheck {
            name: "android_adb".into(),
            ok: probe.adb.is_some(),
            detail: match &probe.adb {
                Some(path) => format!("adb detected at {}", path.display()),
                None => "adb not found on PATH or $ANDROID_HOME/platform-tools".into(),
            },
            fix_hint: probe.adb.is_none().then(|| {
                "Install Android SDK Platform-Tools and add platform-tools/adb to PATH.".into()
            }),
        },
        device_check(probe),
    ]
}

pub(crate) fn doctor_report_from_probe(probe: &AndroidProbe) -> TargetDoctorReport {
    let checks = doctor_checks_from_probe(probe);
    let detected_devices = probe
        .devices
        .devices
        .iter()
        .filter(|d| d.is_online())
        .map(AdbDevice::label)
        .collect();
    TargetDoctorReport::from_checks(DevTarget::Android, checks, detected_devices)
}

pub(crate) fn probe_android_doctor(workspace_root: &Path) -> TargetDoctorReport {
    let probe = detect_android_probe(workspace_root);
    doctor_report_from_probe(&probe)
}
