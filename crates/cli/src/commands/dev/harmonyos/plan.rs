use std::path::Path;

use serde_json::Value;

use crate::commands::dev::adapter::{CommandStep, DoctorCheck, RunPlanOptions};

use super::{
    APP_PATH, BUILD_SCRIPT, DEFAULT_ABILITY, DEFAULT_BUNDLE, ENTRY_HAP, ENTRY_MODULE_PATH,
    HDC_FIX_HINT, HarmonyosProbe, detect_probe, doctor_checks_from_probe,
};

fn read_json_relative(workspace_root: &Path, relative: &str) -> Option<Value> {
    std::fs::read_to_string(workspace_root.join(relative))
        .ok()
        .and_then(|content| serde_json::from_str(&content).ok())
}

fn harmonyos_bundle_name(workspace_root: &Path) -> String {
    read_json_relative(workspace_root, APP_PATH)
        .and_then(|value| {
            value
                .pointer("/app/bundleName")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .filter(|bundle| !bundle.is_empty())
        .unwrap_or_else(|| DEFAULT_BUNDLE.into())
}

fn harmonyos_ability_name(workspace_root: &Path) -> String {
    read_json_relative(workspace_root, ENTRY_MODULE_PATH)
        .and_then(|value| {
            value
                .pointer("/module/mainElement")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .filter(|ability| !ability.is_empty())
        .unwrap_or_else(|| DEFAULT_ABILITY.into())
}

pub(crate) fn resolve_harmonyos_run_device(
    requested: Option<&str>,
    probe: &HarmonyosProbe,
) -> Result<String, String> {
    if let Some(err) = &probe.devices.error {
        return Err(format!(
            "HarmonyOS app is buildable, but device discovery failed: {err}\nFix: Verify `hdc list targets` works (install DevEco SDK toolchains / authorize USB debugging), or pass `--device <serial>`."
        ));
    }
    let online: Vec<&super::HdcTarget> = probe
        .devices
        .targets
        .iter()
        .filter(|target| target.is_online())
        .collect();
    if let Some(requested) = requested.map(str::trim).filter(|serial| !serial.is_empty()) {
        if let Some(target) = probe
            .devices
            .targets
            .iter()
            .find(|target| target.serial == requested)
        {
            if target.is_online() {
                return Ok(target.serial.clone());
            }
            return Err(format!(
                "HarmonyOS device `{requested}` is not reachable (status: {}).\nFix: Unlock the device, re-enable USB debugging, authorize this host, then verify `hdc -t {requested} shell echo ok`.",
                target.status.as_deref().unwrap_or("unknown")
            ));
        }
        let available = if online.is_empty() {
            "none detected".to_string()
        } else {
            online
                .iter()
                .map(|target| target.serial.clone())
                .collect::<Vec<_>>()
                .join(", ")
        };
        return Err(format!(
            "HarmonyOS device `{requested}` is not listed by `hdc list targets`.\nFix: Connect/unlock the device (Developer Mode + USB debugging), verify with `hdc list targets`, or choose one of: {available}."
        ));
    }
    if online.is_empty() {
        let unreachable: Vec<String> = probe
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
        let reason = if unreachable.is_empty() {
            "no connected HarmonyOS device detected by `hdc list targets`".to_string()
        } else {
            format!(
                "HarmonyOS device(s) are unreachable: {}",
                unreachable.join(", ")
            )
        };
        return Err(format!(
            "HarmonyOS app is buildable (SDK, NDK, hvigorw, signing and Rust target are ready), but {reason}.\nFix: Connect a USB device (Developer Mode + USB debugging enabled, host authorized, screen unlocked) and verify with `hdc list targets`.\nThen re-run `is run --target harmonyos`, or pass `--device <serial>` explicitly. Build-only verification: `is package --target harmonyos`."
        ));
    }
    if online.len() == 1 {
        return Ok(online[0].serial.clone());
    }
    let usb: Vec<&super::HdcTarget> = online
        .iter()
        .copied()
        .filter(|target| target.is_usb())
        .collect();
    if usb.len() == 1 {
        return Ok(usb[0].serial.clone());
    }
    Err(format!(
        "Multiple HarmonyOS devices detected ({}); pass `--device <serial>` to choose one.\nFix: `is run --target harmonyos --device <serial>`.",
        online
            .iter()
            .map(|target| target.serial.clone())
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

fn format_toolchain_failures(header: &str, failures: &[&DoctorCheck]) -> String {
    let mut message = format!("{header}:\n");
    for check in failures {
        message.push_str(&format!("- [{}] {}\n", check.name, check.detail));
        if let Some(hint) = &check.fix_hint {
            message.push_str(&format!("  Fix: {hint}\n"));
        }
    }
    message.push_str("Run `is doctor --target harmonyos` for full diagnostics.");
    message
}

pub(crate) fn build_harmonyos_run_steps(
    opts: &RunPlanOptions,
    workspace_root: &Path,
    device: &str,
    hdc_program: &str,
    env: Vec<(String, String)>,
) -> Vec<CommandStep> {
    let mut build_args = vec![
        BUILD_SCRIPT.to_string(),
        "--hap".into(),
        "--device".into(),
        "--flagship".into(),
    ];
    if opts.release {
        build_args.push("--release".into());
    } else {
        build_args.push("--debug".into());
    }
    let bundle = harmonyos_bundle_name(workspace_root);
    let ability = harmonyos_ability_name(workspace_root);
    vec![
        CommandStep {
            label:
                "Cross-compile & sign pure-native HarmonyOS entry HAP (zero winit / zero Web DOM)"
                    .into(),
            program: "bash".into(),
            args: build_args,
            env,
        },
        CommandStep {
            label: format!("Install signed HarmonyOS HAP onto `{device}` via hdc"),
            program: hdc_program.into(),
            args: vec![
                "-t".into(),
                device.into(),
                "install".into(),
                "-r".into(),
                ENTRY_HAP.into(),
            ],
            env: Vec::new(),
        },
        CommandStep {
            label: format!("Launch `{bundle}` / {ability} on `{device}` via hdc aa start"),
            program: hdc_program.into(),
            args: vec![
                "-t".into(),
                device.into(),
                "shell".into(),
                "aa".into(),
                "start".into(),
                "-a".into(),
                ability,
                "-b".into(),
                bundle,
            ],
            env: Vec::new(),
        },
    ]
}

pub(crate) fn plan_harmonyos_run_from_probe(
    opts: &RunPlanOptions,
    workspace_root: &Path,
    probe: &HarmonyosProbe,
) -> Result<Vec<CommandStep>, String> {
    let checks = doctor_checks_from_probe(probe);
    let build_failures: Vec<&DoctorCheck> = checks
        .iter()
        .filter(|check| {
            !check.ok && !matches!(check.name.as_str(), "harmonyos_hdc" | "harmonyos_device")
        })
        .collect();
    if !build_failures.is_empty() {
        return Err(format_toolchain_failures(
            "HarmonyOS build toolchain is not ready",
            &build_failures,
        ));
    }
    if probe.hdc.is_none() {
        return Err(format!(
            "HarmonyOS app is buildable, but `hdc` is unavailable for install/launch.\nFix: {HDC_FIX_HINT}\nRun `is doctor --target harmonyos` for full diagnostics."
        ));
    }
    let device = resolve_harmonyos_run_device(opts.device.as_deref(), probe)?;
    let hdc_program = probe
        .hdc
        .as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "hdc".into());
    let mut env = Vec::new();
    if let Some(ndk) = &probe.ohos_ndk_home {
        env.push(("OHOS_NDK_HOME".into(), ndk.display().to_string()));
    }
    if let Some(sdk) = &probe.deveco_sdk_home {
        env.push(("DEVECO_SDK_HOME".into(), sdk.display().to_string()));
    }
    Ok(build_harmonyos_run_steps(
        opts,
        workspace_root,
        &device,
        &hdc_program,
        env,
    ))
}

pub(crate) fn plan_harmonyos_run(
    opts: &RunPlanOptions,
    workspace_root: &Path,
) -> Result<Vec<CommandStep>, String> {
    let probe = detect_probe(workspace_root);
    plan_harmonyos_run_from_probe(opts, workspace_root, &probe)
}
