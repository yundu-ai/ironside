//! Structured three-state target readiness model (`buildable` / `packageable` / `device_ready`)
//! shared by all five native targets (ADR-0049 / ADR-0054).

use serde::ser::SerializeStruct;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::cli::args::DevTarget;

/// Lifecycle stage gated by a single doctor check.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReadinessStage {
    Build,
    Package,
    Device,
}

/// Structured three-state target readiness model (ADR-0049 / ADR-0054).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TargetReadiness {
    pub buildable: bool,
    pub packageable: bool,
    pub device_ready: bool,
    pub missing_for_build: Vec<String>,
    pub missing_for_package: Vec<String>,
    pub missing_for_device: Vec<String>,
}

/// Single diagnostic check entry reported by `is doctor --target`.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct DoctorCheck {
    pub name: String,
    pub ok: bool,
    pub detail: String,
    #[serde(default)]
    pub fix_hint: Option<String>,
}

impl Serialize for DoctorCheck {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let stage = check_stage(&self.name);
        let field_count = 3 + usize::from(stage.is_some()) + usize::from(self.fix_hint.is_some());
        let mut st = serializer.serialize_struct("DoctorCheck", field_count)?;
        st.serialize_field("name", &self.name)?;
        if let Some(stage) = stage {
            st.serialize_field("stage", &stage)?;
        }
        st.serialize_field("ok", &self.ok)?;
        st.serialize_field("detail", &self.detail)?;
        if let Some(hint) = &self.fix_hint {
            st.serialize_field("fix_hint", hint)?;
        }
        st.end()
    }
}

/// Complete platform readiness report produced by [`super::TargetToolchainAdapter::probe_doctor`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetDoctorReport {
    pub target: String,
    pub ready: bool,
    pub checks: Vec<DoctorCheck>,
    pub detected_devices: Vec<String>,
}

impl TargetDoctorReport {
    /// Derives the three-state readiness breakdown (`buildable` / `packageable` / `device_ready`)
    /// from the check list using the single-source stage classification table.
    pub fn readiness(&self) -> TargetReadiness {
        compute_readiness(&self.checks)
    }

    pub(crate) fn from_checks(
        target: DevTarget,
        checks: Vec<DoctorCheck>,
        detected_devices: Vec<String>,
    ) -> Self {
        Self::from_checks_with_ready(target, checks, detected_devices, None)
    }

    pub(crate) fn from_checks_with_ready(
        target: DevTarget,
        mut checks: Vec<DoctorCheck>,
        detected_devices: Vec<String>,
        ready_override: Option<bool>,
    ) -> Self {
        let readiness = compute_readiness(&checks);
        let ready = ready_override.unwrap_or_else(|| checks.iter().all(|c| c.ok));
        checks.push(DoctorCheck {
            name: "readiness_summary".into(),
            ok: ready,
            detail: format_readiness_summary(&readiness),
            fix_hint: None,
        });
        Self {
            target: target.as_str().into(),
            ready,
            checks,
            detected_devices,
        }
    }
}

impl Serialize for TargetDoctorReport {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let readiness = self.readiness();
        let mut st = serializer.serialize_struct("TargetDoctorReport", 5)?;
        st.serialize_field("target", &self.target)?;
        st.serialize_field("ready", &self.ready)?;
        st.serialize_field("readiness", &readiness)?;
        st.serialize_field("checks", &self.checks)?;
        st.serialize_field("detected_devices", &self.detected_devices)?;
        st.end()
    }
}

impl<'de> Deserialize<'de> for TargetDoctorReport {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct RawReport {
            target: String,
            ready: bool,
            checks: Vec<DoctorCheck>,
            detected_devices: Vec<String>,
        }
        let raw = RawReport::deserialize(deserializer)?;
        Ok(Self {
            target: raw.target,
            ready: raw.ready,
            checks: raw.checks,
            detected_devices: raw.detected_devices,
        })
    }
}

/// Maps a check name to its readiness stage (`None` for non-gating summary entries).
pub fn check_stage(name: &str) -> Option<ReadinessStage> {
    match name {
        "readiness_summary" => None,
        "desktop_package_toolchain"
        | "ios_local_signing_xcconfig"
        | "android_sdk"
        | "android_gradle"
        | "android_release_signing"
        | "deveco_sdk_home"
        | "harmonyos_hvigorw"
        | "harmonyos_signing"
        | "esp32_standalone_manifest"
        | "embedded_standalone_manifest"
        | "espflash_cli"
        | "flasher_cli"
        | "espflash_cli_optional"
        | "flasher_cli_optional" => Some(ReadinessStage::Package),
        "desktop_host_runtime"
        | "ios_device"
        | "android_adb"
        | "android_device"
        | "harmonyos_hdc"
        | "harmonyos_device"
        | "esp32_physical_device"
        | "embedded_physical_device" => Some(ReadinessStage::Device),
        _ => Some(ReadinessStage::Build),
    }
}

pub(crate) fn compute_readiness(checks: &[DoctorCheck]) -> TargetReadiness {
    let mut missing_for_build = Vec::new();
    let mut missing_for_package = Vec::new();
    let mut missing_for_device = Vec::new();

    for check in checks {
        if check.ok {
            continue;
        }
        match check_stage(&check.name) {
            Some(ReadinessStage::Build) => missing_for_build.push(check.name.clone()),
            Some(ReadinessStage::Package) => missing_for_package.push(check.name.clone()),
            Some(ReadinessStage::Device) => missing_for_device.push(check.name.clone()),
            None => {}
        }
    }

    let buildable = missing_for_build.is_empty();
    let packageable = buildable && missing_for_package.is_empty();
    let device_ready = missing_for_device.is_empty();
    TargetReadiness {
        buildable,
        packageable,
        device_ready,
        missing_for_build,
        missing_for_package,
        missing_for_device,
    }
}

pub(crate) fn format_readiness_summary(readiness: &TargetReadiness) -> String {
    fn fmt_stage(label: &str, ok: bool, missing: &[String], blocked_by_build: bool) -> String {
        if ok {
            format!("{label}=true")
        } else if !missing.is_empty() {
            format!("{label}=false (missing: {})", missing.join(", "))
        } else if blocked_by_build {
            format!("{label}=false (blocked by build)")
        } else {
            format!("{label}=false")
        }
    }
    format!(
        "{} | {} | {}",
        fmt_stage(
            "buildable",
            readiness.buildable,
            &readiness.missing_for_build,
            false
        ),
        fmt_stage(
            "packageable",
            readiness.packageable,
            &readiness.missing_for_package,
            !readiness.buildable,
        ),
        fmt_stage(
            "device_ready",
            readiness.device_ready,
            &readiness.missing_for_device,
            false
        ),
    )
}
