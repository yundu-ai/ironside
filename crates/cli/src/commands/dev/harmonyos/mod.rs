//! HarmonyOS DevEco SDK/NDK/signing/device diagnostics and unified
//! build → sign → install → launch planning (ADR-0048 decision 3).

mod doctor;
mod plan;
mod probe;
#[cfg(test)]
mod tests;

pub(crate) use doctor::{doctor_checks_from_probe, probe_harmonyos_doctor};
pub(crate) use plan::plan_harmonyos_run;
#[cfg(test)]
pub(crate) use plan::{plan_harmonyos_run_from_probe, resolve_harmonyos_run_device};
pub(crate) use probe::detect_probe;
#[cfg(test)]
pub(crate) use probe::{detect_signing, parse_hdc_targets_verbose};

use std::path::PathBuf;

use crate::commands::dev::adapter::DoctorCheck;

pub(crate) const BUILD_SCRIPT: &str = "platform-shells/scripts/build-harmonyos.sh";
pub(crate) const ENTRY_HAP: &str =
    "platform-shells/harmonyos/entry/build/default/outputs/default/entry-default-signed.hap";
pub(crate) const PROFILE_PATH: &str = "platform-shells/harmonyos/build-profile.json5";
pub(crate) const APP_PATH: &str = "platform-shells/harmonyos/AppScope/app.json5";
pub(crate) const ENTRY_MODULE_PATH: &str = "platform-shells/harmonyos/entry/src/main/module.json5";
pub(crate) const RUST_TARGET: &str = "aarch64-unknown-linux-ohos";
pub(crate) const DEFAULT_BUNDLE: &str = "com.yonjay.ironside";
pub(crate) const DEFAULT_ABILITY: &str = "EntryAbility";
pub(crate) const SDK_FIX_HINT: &str = "Install DevEco Studio (API 12+) or export DEVECO_SDK_HOME=/Applications/DevEco-Studio.app/Contents/sdk";
pub(crate) const NDK_FIX_HINT: &str = "Install HarmonyOS SDK NDK (API 12+) or export OHOS_NDK_HOME=/Applications/DevEco-Studio.app/Contents/sdk/default/openharmony/native";
pub(crate) const HDC_FIX_HINT: &str =
    "Install DevEco Studio (HarmonyOS SDK toolchains) or add `hdc` to PATH.";

/// Result of probing the HarmonyOS signing configuration and its material files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SigningProbe {
    pub ok: bool,
    pub detail: String,
    pub fix_hint: Option<String>,
}

/// Single target reported by `hdc list targets` / `hdc list targets -v`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HdcTarget {
    pub serial: String,
    pub transport: Option<String>,
    pub status: Option<String>,
}

impl HdcTarget {
    pub(crate) fn is_usb(&self) -> bool {
        self.transport
            .as_deref()
            .is_some_and(|t| t.eq_ignore_ascii_case("usb"))
    }

    pub(crate) fn is_online(&self) -> bool {
        match self.status.as_deref() {
            None => true,
            Some(status) => {
                status.eq_ignore_ascii_case("connected") || status.eq_ignore_ascii_case("online")
            }
        }
    }

    pub(crate) fn label(&self) -> String {
        match &self.transport {
            Some(transport) => format!("{} ({transport})", self.serial),
            None => self.serial.clone(),
        }
    }
}

/// Result of querying connected HarmonyOS targets through `hdc`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DeviceProbe {
    pub targets: Vec<HdcTarget>,
    pub error: Option<String>,
}

/// Complete HarmonyOS toolchain probe snapshot (injectable for offline tests).
#[derive(Debug, Clone)]
pub(crate) struct HarmonyosProbe {
    pub deveco_sdk_home: Option<PathBuf>,
    pub ohos_ndk_home: Option<PathBuf>,
    pub hvigorw: Option<PathBuf>,
    pub hdc: Option<PathBuf>,
    pub rust_target_installed: bool,
    pub signing: SigningProbe,
    pub devices: DeviceProbe,
}

/// HarmonyOS checks and detected devices to merge into `TargetDoctorReport`.
pub(crate) struct HarmonyosDoctorProbe {
    pub checks: Vec<DoctorCheck>,
    pub detected_devices: Vec<String>,
}
