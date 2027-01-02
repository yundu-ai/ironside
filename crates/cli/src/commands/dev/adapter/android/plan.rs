use std::path::Path;

use super::super::{CommandStep, RunPlanOptions, compute_readiness};
use super::{
    APP_ID, AdbDevice, AndroidProbe, BUILD_SCRIPT, DEBUG_APK, MAIN_ACTIVITY, RELEASE_APK,
    detect_android_probe, doctor_checks_from_probe,
};

fn affected_stage_notes(
    probe: &AndroidProbe,
    release: bool,
    include_device_note: Option<&str>,
) -> String {
    let readiness = compute_readiness(&doctor_checks_from_probe(probe));
    let mut notes = Vec::new();
    if !readiness.missing_for_build.is_empty() {
        notes.push(format!(
            "build: missing {}",
            readiness.missing_for_build.join(", ")
        ));
    }
    if !readiness.missing_for_package.is_empty() {
        notes.push(format!(
            "package: missing {}",
            readiness.missing_for_package.join(", ")
        ));
    }
    if release && !probe.release_signing_configured {
        notes.push("signing: release signingConfigs/keystore not configured".into());
    }
    if let Some(dev_note) = include_device_note {
        notes.push(format!("device: {dev_note}"));
    }
    if notes.is_empty() {
        String::new()
    } else {
        format!(" [affected stages: {}]", notes.join("; "))
    }
}

fn build_env(probe: &AndroidProbe) -> Vec<(String, String)> {
    let mut env = Vec::new();
    if let Some(ndk) = &probe.ndk_home {
        env.push(("ANDROID_NDK_HOME".into(), ndk.display().to_string()));
    }
    if let Some(sdk) = &probe.sdk_home {
        env.push(("ANDROID_HOME".into(), sdk.display().to_string()));
    }
    env
}

fn mode_flag_for_abi(abi: &str) -> &'static str {
    if abi == "arm64-v8a" {
        "--device"
    } else {
        "--sim"
    }
}

fn build_install_launch_steps(
    opts: &RunPlanOptions,
    probe: &AndroidProbe,
    serial: &str,
    mode_flag: &str,
    role_desc: &str,
) -> Vec<CommandStep> {
    let profile_flag = if opts.release { "--release" } else { "--debug" };
    let apk_path = if opts.release { RELEASE_APK } else { DEBUG_APK };
    let adb_program = probe
        .adb
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "adb".into());
    let device_note = probe.adb.is_none().then_some("adb not found on PATH");
    let build_notes = affected_stage_notes(probe, opts.release, device_note);
    let install_note = if opts.release && !probe.release_signing_configured {
        " [affected stage: signing — release APK requires signingConfigs/keystore before adb install]"
    } else if probe.adb.is_none() {
        " [affected stage: device — adb not found]"
    } else {
        ""
    };

    vec![
        CommandStep {
            label: format!(
                "Cross-compile pure-native Android Slice & APK for {role_desc} ({mode_flag}){build_notes}"
            ),
            program: "bash".into(),
            args: vec![BUILD_SCRIPT.into(), mode_flag.into(), profile_flag.into()],
            env: build_env(probe),
        },
        CommandStep {
            label: format!("Install Android APK onto `{serial}` via adb{install_note}"),
            program: adb_program.clone(),
            args: vec![
                "-s".into(),
                serial.into(),
                "install".into(),
                "-r".into(),
                apk_path.into(),
            ],
            env: Vec::new(),
        },
        CommandStep {
            label: format!("Launch `{APP_ID}/{MAIN_ACTIVITY}` on `{serial}` via adb am start"),
            program: adb_program,
            args: vec![
                "-s".into(),
                serial.into(),
                "shell".into(),
                "am".into(),
                "start".into(),
                "-n".into(),
                format!("{APP_ID}/{MAIN_ACTIVITY}"),
            ],
            env: Vec::new(),
        },
    ]
}

fn simulator_build_only_step(
    opts: &RunPlanOptions,
    probe: &AndroidProbe,
    device_reason: &str,
) -> Vec<CommandStep> {
    let profile_flag = if opts.release { "--release" } else { "--debug" };
    let notes = affected_stage_notes(probe, opts.release, Some(device_reason));
    vec![CommandStep {
        label: format!("Cross-compile pure-native Android emulator APK (--sim, x86_64){notes}"),
        program: "bash".into(),
        args: vec![BUILD_SCRIPT.into(), "--sim".into(), profile_flag.into()],
        env: build_env(probe),
    }]
}

/// Plans `is run --target android` from an injectable [`AndroidProbe`].
///
/// Chooses physical ARM64 (`--device`) vs emulator ABI (`--device` for ARM64 emulators, `--sim`
/// for x86_64 emulators), appends `adb -s <id> install -r` + `am start` whenever a concrete
/// device serial is requested or discovered, and annotates affected stages when prerequisites
/// are missing.
pub(crate) fn plan_android_run_from_probe(
    opts: &RunPlanOptions,
    probe: &AndroidProbe,
) -> Result<Vec<CommandStep>, String> {
    let online: Vec<&AdbDevice> = probe
        .devices
        .devices
        .iter()
        .filter(|d| d.is_online())
        .collect();

    if let Some(raw_requested) = opts
        .device
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return plan_explicit_device(opts, probe, &online, raw_requested);
    }

    let physical: Vec<&AdbDevice> = online.iter().copied().filter(|d| !d.is_emulator).collect();
    if physical.len() == 1 {
        let dev = physical[0];
        return Ok(build_install_launch_steps(
            opts,
            probe,
            &dev.serial,
            "--device",
            &format!("physical Android ARM64 device ({})", dev.effective_abi()),
        ));
    }
    if physical.len() > 1 {
        let usb_physical: Vec<&AdbDevice> = physical.iter().copied().filter(|d| d.is_usb).collect();
        if usb_physical.len() == 1 {
            let dev = usb_physical[0];
            return Ok(build_install_launch_steps(
                opts,
                probe,
                &dev.serial,
                "--device",
                &format!("physical Android ARM64 device ({})", dev.effective_abi()),
            ));
        }
        let serials = physical
            .iter()
            .map(|d| d.serial.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        return Err(format!(
            "[affected stage: device] Multiple physical Android devices detected ({serials}); pass `--device <serial>` to choose one."
        ));
    }

    if online.len() == 1 {
        let emu = online[0];
        let abi = emu.effective_abi();
        return Ok(build_install_launch_steps(
            opts,
            probe,
            &emu.serial,
            mode_flag_for_abi(abi),
            &format!("Android emulator ({abi})"),
        ));
    }
    if online.len() > 1 {
        let serials = online
            .iter()
            .map(|d| d.serial.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        return Err(format!(
            "[affected stage: device] Multiple Android emulators detected ({serials}); pass `--device <serial>` to choose one."
        ));
    }

    let unreachable: Vec<String> = probe
        .devices
        .devices
        .iter()
        .map(|d| format!("{} ({})", d.serial, d.state))
        .collect();
    let reason = if !unreachable.is_empty() {
        format!(
            "only unreachable Android device(s) detected ({}); install/launch skipped (pass `--device <serial>` after authorizing USB debugging)",
            unreachable.join(", ")
        )
    } else {
        "no connected Android device or emulator detected; install/launch skipped (pass `--device <serial>` for physical ARM64 install/launch)".into()
    };
    Ok(simulator_build_only_step(opts, probe, &reason))
}

fn plan_explicit_device(
    opts: &RunPlanOptions,
    probe: &AndroidProbe,
    online: &[&AdbDevice],
    requested: &str,
) -> Result<Vec<CommandStep>, String> {
    let lower = requested.to_ascii_lowercase();
    if matches!(lower.as_str(), "sim" | "simulator" | "emulator") {
        let emulators: Vec<&AdbDevice> = online.iter().copied().filter(|d| d.is_emulator).collect();
        if emulators.len() == 1 {
            let emu = emulators[0];
            let abi = emu.effective_abi();
            return Ok(build_install_launch_steps(
                opts,
                probe,
                &emu.serial,
                mode_flag_for_abi(abi),
                &format!("Android emulator ({abi})"),
            ));
        }
        return Ok(simulator_build_only_step(
            opts,
            probe,
            "explicit emulator mode requested with no single booted emulator; install/launch skipped",
        ));
    }

    if let Some(found) = probe.devices.devices.iter().find(|d| d.serial == requested) {
        if !found.is_online() {
            return Err(format!(
                "[affected stage: device] Android device `{requested}` is not online (state: {}).\nFix: Unlock the device, accept the USB debugging prompt, and verify `adb devices`.",
                found.state
            ));
        }
        let abi = found.effective_abi();
        let role = if found.is_emulator {
            format!("Android emulator ({abi})")
        } else {
            format!("physical Android ARM64 device ({abi})")
        };
        return Ok(build_install_launch_steps(
            opts,
            probe,
            &found.serial,
            mode_flag_for_abi(abi),
            &role,
        ));
    }

    let (mode_flag, role) = if requested.starts_with("emulator-") {
        ("--sim", "Android emulator (x86_64)")
    } else {
        ("--device", "physical Android ARM64 device (arm64-v8a)")
    };
    Ok(build_install_launch_steps(
        opts, probe, requested, mode_flag, role,
    ))
}

pub(crate) fn plan_android_run(
    opts: &RunPlanOptions,
    workspace_root: &Path,
) -> Result<Vec<CommandStep>, String> {
    let probe = detect_android_probe(workspace_root);
    plan_android_run_from_probe(opts, &probe)
}
