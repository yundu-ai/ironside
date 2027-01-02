//! Android toolchain diagnostics (single source of truth aligned with
//! `platform-shells/scripts/build-android.sh`) and physical ARM64 / emulator run planning
//! (ADR-0049 / ADR-0054).

mod doctor;
mod plan;
mod probe;

use std::path::PathBuf;

#[cfg(test)]
pub(crate) use doctor::doctor_report_from_probe;
pub(crate) use doctor::{doctor_checks_from_probe, probe_android_doctor};
pub(crate) use plan::plan_android_run;
#[cfg(test)]
pub(crate) use plan::plan_android_run_from_probe;
pub(crate) use probe::detect_android_probe;
#[cfg(test)]
pub(crate) use probe::{detect_android_ndk, parse_adb_devices};

pub(crate) const BUILD_SCRIPT: &str = "platform-shells/scripts/build-android.sh";
pub(crate) const APP_ID: &str = "ai.yundu.ironside.demo";
pub(crate) const MAIN_ACTIVITY: &str = "ai.yundu.ironside.IronsideActivity";
pub(crate) const DEBUG_APK: &str =
    "platform-shells/android/app/build/outputs/apk/debug/app-debug.apk";
pub(crate) const RELEASE_APK: &str =
    "platform-shells/android/app/build/outputs/apk/release/app-release.apk";
pub(crate) const RUST_TARGET_ARM64: &str = "aarch64-linux-android";
pub(crate) const RUST_TARGET_X86_64: &str = "x86_64-linux-android";

/// Single target entry parsed from `adb devices -l`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AdbDevice {
    pub serial: String,
    pub state: String,
    pub model: Option<String>,
    pub product: Option<String>,
    pub abi: Option<String>,
    pub is_emulator: bool,
    pub is_usb: bool,
}

impl AdbDevice {
    pub(crate) fn is_online(&self) -> bool {
        self.state == "device"
    }

    pub(crate) fn effective_abi(&self) -> &str {
        if let Some(abi) = self.abi.as_deref() {
            return abi;
        }
        if let Some(inferred) =
            probe::infer_abi_from_metadata(self.product.as_deref(), self.model.as_deref())
        {
            return inferred;
        }
        if self.is_emulator {
            "x86_64"
        } else {
            "arm64-v8a"
        }
    }

    pub(crate) fn label(&self) -> String {
        let kind = if self.is_emulator {
            "emulator"
        } else {
            "physical"
        };
        let abi = self.effective_abi();
        match &self.model {
            Some(model) => format!("{} ({kind}, {model}, {abi})", self.serial),
            None => format!("{} ({kind}, {abi})", self.serial),
        }
    }
}

/// Result of querying Android devices/emulators via `adb`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AndroidDeviceProbe {
    pub devices: Vec<AdbDevice>,
    pub error: Option<String>,
}

/// Complete Android toolchain snapshot (injectable for deterministic offline tests).
#[derive(Debug, Clone)]
pub(crate) struct AndroidProbe {
    pub cargo_ok: bool,
    pub rust_target_arm64_installed: bool,
    pub rust_target_x86_64_installed: bool,
    pub ndk_home: Option<PathBuf>,
    pub cargo_ndk: Option<PathBuf>,
    pub sdk_home: Option<PathBuf>,
    pub gradle: Option<PathBuf>,
    pub adb: Option<PathBuf>,
    pub release_signing_configured: bool,
    pub devices: AndroidDeviceProbe,
}
