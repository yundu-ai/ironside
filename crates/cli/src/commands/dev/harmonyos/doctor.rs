use crate::commands::dev::adapter::DoctorCheck;

use super::{
    HDC_FIX_HINT, HarmonyosDoctorProbe, HarmonyosProbe, HdcTarget, NDK_FIX_HINT, RUST_TARGET,
    SDK_FIX_HINT,
};

fn device_check(probe: &HarmonyosProbe) -> DoctorCheck {
    let name = "harmonyos_device";
    if probe.hdc.is_none() {
        return DoctorCheck {
            name: name.into(),
            ok: false,
            detail:
                "hdc unavailable; HarmonyOS device connectivity cannot be verified (SDK/signing checks reported independently)"
                    .into(),
            fix_hint: Some(HDC_FIX_HINT.into()),
        };
    }
    if let Some(err) = &probe.devices.error {
        return DoctorCheck {
            name: name.into(),
            ok: false,
            detail: format!(
                "hdc device probe failed: {err} (SDK/signing checks reported independently)"
            ),
            fix_hint: Some(
                "Verify `hdc list targets` works (authorize USB debugging / restart hdc), then re-run doctor."
                    .into(),
            ),
        };
    }
    let online: Vec<&HdcTarget> = probe
        .devices
        .targets
        .iter()
        .filter(|target| target.is_online())
        .collect();
    if online.is_empty() {
        let offline: Vec<String> = probe
            .devices
            .targets
            .iter()
            .map(|target| {
                format!(
                    "{} (status: {})",
                    target.serial,
                    target.status.as_deref().unwrap_or("unknown")
                )
            })
            .collect();
        let detail = if offline.is_empty() {
            "app is buildable (SDK/NDK/hvigorw/signing checks above), but no connected HarmonyOS device detected by hdc"
                .into()
        } else {
            format!(
                "app is buildable (SDK/NDK/hvigorw/signing checks above), but HarmonyOS device(s) are unreachable: {}",
                offline.join(", ")
            )
        };
        return DoctorCheck {
            name: name.into(),
            ok: false,
            detail,
            fix_hint: Some(
                "Connect a HarmonyOS device via USB (Developer Mode + USB debugging, authorize this host, unlock screen), verify `hdc list targets`, or pass `--device <serial>` to `is run --target harmonyos`."
                    .into(),
            ),
        };
    }
    DoctorCheck {
        name: name.into(),
        ok: true,
        detail: format!(
            "{} HarmonyOS device(s) connected: {}",
            online.len(),
            online
                .iter()
                .map(|target| target.label())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        fix_hint: None,
    }
}

pub(crate) fn doctor_checks_from_probe(probe: &HarmonyosProbe) -> Vec<DoctorCheck> {
    vec![
        DoctorCheck {
            name: "deveco_sdk_home".into(),
            ok: probe.deveco_sdk_home.is_some(),
            detail: match &probe.deveco_sdk_home {
                Some(path) => format!("DevEco SDK detected at {}", path.display()),
                None => "DEVECO_SDK_HOME / DevEco Studio SDK not detected".into(),
            },
            fix_hint: probe.deveco_sdk_home.is_none().then(|| SDK_FIX_HINT.into()),
        },
        DoctorCheck {
            name: "ohos_ndk_home".into(),
            ok: probe.ohos_ndk_home.is_some(),
            detail: match &probe.ohos_ndk_home {
                Some(path) => format!("OpenHarmony NDK detected at {}", path.display()),
                None => "OHOS_NDK_HOME / OpenHarmony native NDK not detected".into(),
            },
            fix_hint: probe.ohos_ndk_home.is_none().then(|| NDK_FIX_HINT.into()),
        },
        DoctorCheck {
            name: "harmonyos_hvigorw".into(),
            ok: probe.hvigorw.is_some(),
            detail: match &probe.hvigorw {
                Some(path) => format!("hvigorw detected at {}", path.display()),
                None => "hvigorw not found (DevEco Studio / PATH)".into(),
            },
            fix_hint: probe.hvigorw.is_none().then(|| {
                "Install DevEco Studio (bundled hvigorw) or add `hvigorw` to PATH.".into()
            }),
        },
        DoctorCheck {
            name: "harmonyos_hdc".into(),
            ok: probe.hdc.is_some(),
            detail: match &probe.hdc {
                Some(path) => format!("hdc detected at {}", path.display()),
                None => "hdc not found (DevEco SDK toolchains / PATH)".into(),
            },
            fix_hint: probe.hdc.is_none().then(|| HDC_FIX_HINT.into()),
        },
        DoctorCheck {
            name: "rust_target_aarch64_unknown_linux_ohos".into(),
            ok: probe.rust_target_installed,
            detail: if probe.rust_target_installed {
                format!("{RUST_TARGET} installed")
            } else {
                format!("{RUST_TARGET} missing")
            },
            fix_hint: (!probe.rust_target_installed)
                .then(|| format!("rustup target add {RUST_TARGET}")),
        },
        DoctorCheck {
            name: "harmonyos_signing".into(),
            ok: probe.signing.ok,
            detail: probe.signing.detail.clone(),
            fix_hint: probe.signing.fix_hint.clone(),
        },
        device_check(probe),
    ]
}

pub(crate) fn probe_harmonyos_doctor(workspace_root: &std::path::Path) -> HarmonyosDoctorProbe {
    let probe = super::detect_probe(workspace_root);
    let checks = doctor_checks_from_probe(&probe);
    let detected_devices = probe
        .devices
        .targets
        .iter()
        .filter(|target| target.is_online())
        .map(HdcTarget::label)
        .collect();
    HarmonyosDoctorProbe {
        checks,
        detected_devices,
    }
}
