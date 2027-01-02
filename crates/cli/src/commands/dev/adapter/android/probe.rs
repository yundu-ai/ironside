use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::super::{
    SystemToolchainAdapter, find_in_path, has_binary, home_dir, is_executable_file,
};
use super::{AdbDevice, AndroidDeviceProbe, AndroidProbe, RUST_TARGET_ARM64, RUST_TARGET_X86_64};

pub(super) fn infer_abi_from_metadata(
    product: Option<&str>,
    model: Option<&str>,
) -> Option<&'static str> {
    for raw in [product, model].into_iter().flatten() {
        let lower = raw.to_ascii_lowercase();
        if lower.contains("arm64") || lower.contains("aarch64") {
            return Some("arm64-v8a");
        }
        if lower.contains("x86_64") {
            return Some("x86_64");
        }
    }
    None
}

fn valid_android_sdk(path: &Path) -> bool {
    path.is_dir()
        && (path.join("platforms").is_dir()
            || path.join("platform-tools").is_dir()
            || path.join("build-tools").is_dir())
}

fn valid_android_ndk(path: &Path) -> bool {
    path.is_dir() && path.join("toolchains/llvm/prebuilt").is_dir()
}

fn compare_version_segments(a: &str, b: &str) -> Ordering {
    let mut a_parts = a.split(['.', '-', '_']);
    let mut b_parts = b.split(['.', '-', '_']);
    loop {
        match (a_parts.next(), b_parts.next()) {
            (Some(ap), Some(bp)) => {
                let ord = match (ap.parse::<u64>(), bp.parse::<u64>()) {
                    (Ok(an), Ok(bn)) => an.cmp(&bn),
                    _ => ap.cmp(bp),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (None, None) => return Ordering::Equal,
        }
    }
}

pub(crate) fn detect_android_sdk() -> Option<PathBuf> {
    for var in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Some(val) = std::env::var_os(var)
            && !val.is_empty()
        {
            let path = PathBuf::from(val);
            if valid_android_sdk(&path) {
                return Some(path);
            }
        }
    }
    let home = home_dir()?;
    for rel in ["Library/Android/sdk", "Android/Sdk"] {
        let candidate = home.join(rel);
        if valid_android_sdk(&candidate) {
            return Some(candidate);
        }
    }
    None
}

pub(crate) fn detect_android_ndk(sdk_home: Option<&Path>) -> Option<PathBuf> {
    for var in ["ANDROID_NDK_HOME", "ANDROID_NDK_ROOT"] {
        if let Some(val) = std::env::var_os(var)
            && !val.is_empty()
        {
            let path = PathBuf::from(val);
            if valid_android_ndk(&path) {
                return Some(path);
            }
        }
    }
    let sdk = sdk_home?;
    let ndk_root = sdk.join("ndk");
    let entries = std::fs::read_dir(ndk_root).ok()?;
    let mut candidates: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| valid_android_ndk(path))
        .collect();
    candidates.sort_by(|a, b| {
        let an = a.file_name().and_then(|s| s.to_str()).unwrap_or("");
        let bn = b.file_name().and_then(|s| s.to_str()).unwrap_or("");
        compare_version_segments(an, bn)
    });
    candidates.pop()
}

fn detect_android_gradle(workspace_root: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    let wrapper = workspace_root.join("platform-shells/android/gradlew.bat");
    #[cfg(not(windows))]
    let wrapper = workspace_root.join("platform-shells/android/gradlew");

    if is_executable_file(&wrapper) {
        return Some(wrapper);
    }
    find_in_path("gradle")
}

fn detect_android_adb(sdk_home: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = find_in_path("adb") {
        return Some(path);
    }
    let sdk = sdk_home?;
    #[cfg(windows)]
    let sdk_adb = sdk.join("platform-tools/adb.exe");
    #[cfg(not(windows))]
    let sdk_adb = sdk.join("platform-tools/adb");
    is_executable_file(&sdk_adb).then_some(sdk_adb)
}

fn detect_android_release_signing(workspace_root: &Path) -> bool {
    if let Some(path) = std::env::var_os("ANDROID_KEYSTORE_PATH")
        && !path.is_empty()
        && Path::new(&path).is_file()
    {
        return true;
    }
    if workspace_root
        .join("platform-shells/android/keystore.properties")
        .is_file()
    {
        return true;
    }
    std::fs::read_to_string(workspace_root.join("platform-shells/android/app/build.gradle.kts"))
        .ok()
        .is_some_and(|content| content.contains("signingConfigs"))
}

/// Parses `adb devices -l` stdout into structured device entries.
pub(crate) fn parse_adb_devices(stdout: &str) -> Vec<AdbDevice> {
    let mut devices = Vec::new();
    for raw in stdout.lines() {
        let line = raw.trim();
        if line.is_empty()
            || line.starts_with('*')
            || line.to_ascii_lowercase().starts_with("list of devices")
        {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(serial) = parts.next() else {
            continue;
        };
        let Some(state) = parts.next() else {
            continue;
        };
        let mut model = None;
        let mut product = None;
        let mut has_usb_token = false;
        for token in parts {
            if let Some(val) = token.strip_prefix("model:") {
                model = Some(val.to_string());
            } else if let Some(val) = token.strip_prefix("product:") {
                product = Some(val.to_string());
            } else if token.starts_with("usb:") {
                has_usb_token = true;
            }
        }
        let is_emulator = serial.starts_with("emulator-")
            || [product.as_deref(), model.as_deref()]
                .into_iter()
                .flatten()
                .any(|v| {
                    let lower = v.to_ascii_lowercase();
                    lower.contains("sdk_gphone")
                        || lower.contains("emulator")
                        || lower.contains("generic_")
                });
        let is_usb = has_usb_token || (!is_emulator && !serial.contains(':'));
        let abi = infer_abi_from_metadata(product.as_deref(), model.as_deref()).map(str::to_string);
        if !devices.iter().any(|d: &AdbDevice| d.serial == serial) {
            devices.push(AdbDevice {
                serial: serial.to_string(),
                state: state.to_string(),
                model,
                product,
                abi,
                is_emulator,
                is_usb,
            });
        }
    }
    devices
}

fn query_adb_device_abi(adb: &Path, serial: &str) -> Option<String> {
    let out = Command::new(adb)
        .args(["-s", serial, "shell", "getprop", "ro.product.cpu.abi"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let abi = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!abi.is_empty()).then_some(abi)
}

fn detect_android_devices(adb: Option<&Path>) -> AndroidDeviceProbe {
    let Some(adb) = adb else {
        return AndroidDeviceProbe {
            devices: Vec::new(),
            error: Some("adb not found".into()),
        };
    };
    match Command::new(adb).args(["devices", "-l"]).output() {
        Ok(out) if out.status.success() => {
            let mut devices = parse_adb_devices(&String::from_utf8_lossy(&out.stdout));
            for dev in &mut devices {
                if dev.is_online()
                    && dev.abi.is_none()
                    && let Some(abi) = query_adb_device_abi(adb, &dev.serial)
                {
                    dev.abi = Some(abi);
                }
            }
            AndroidDeviceProbe {
                devices,
                error: None,
            }
        }
        Ok(out) => AndroidDeviceProbe {
            devices: Vec::new(),
            error: Some(format!("adb devices exited with status {}", out.status)),
        },
        Err(err) => AndroidDeviceProbe {
            devices: Vec::new(),
            error: Some(format!("failed to execute adb devices: {err}")),
        },
    }
}

pub(crate) fn detect_android_probe(workspace_root: &Path) -> AndroidProbe {
    let sdk_home = detect_android_sdk();
    let ndk_home = detect_android_ndk(sdk_home.as_deref());
    let adb = detect_android_adb(sdk_home.as_deref());
    let devices = detect_android_devices(adb.as_deref());
    AndroidProbe {
        cargo_ok: has_binary("cargo"),
        rust_target_arm64_installed: SystemToolchainAdapter::has_rust_target(RUST_TARGET_ARM64),
        rust_target_x86_64_installed: SystemToolchainAdapter::has_rust_target(RUST_TARGET_X86_64),
        ndk_home,
        cargo_ndk: find_in_path("cargo-ndk"),
        sdk_home,
        gradle: detect_android_gradle(workspace_root),
        adb,
        release_signing_configured: detect_android_release_signing(workspace_root),
        devices,
    }
}
