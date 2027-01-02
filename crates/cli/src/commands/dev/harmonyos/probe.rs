use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::commands::dev::adapter::SystemToolchainAdapter;
use crate::commands::dev::usb_forward::parse_hdc_targets;

use super::{DeviceProbe, HarmonyosProbe, HdcTarget, PROFILE_PATH, RUST_TARGET, SigningProbe};

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn valid_sdk_home(path: &Path) -> bool {
    path.is_dir()
        && (path.join("openharmony").is_dir() || path.join("default/openharmony").is_dir())
}

fn valid_ndk_home(path: &Path) -> bool {
    path.is_dir() && (path.join("llvm/bin").is_dir() || path.join("sysroot").is_dir())
}

fn deveco_default_search_disabled() -> bool {
    std::env::var_os("DEVECO_SDK_HOME").is_some_and(|v| v.is_empty())
}

fn detect_deveco_sdk_home() -> Option<PathBuf> {
    if let Some(env) = std::env::var_os("DEVECO_SDK_HOME") {
        if env.is_empty() {
            return None;
        }
        let path = PathBuf::from(env);
        if valid_sdk_home(&path) {
            return Some(path);
        }
    }
    let mut candidates = vec![PathBuf::from(
        "/Applications/DevEco-Studio.app/Contents/sdk",
    )];
    if let Some(home) = home_dir() {
        candidates.push(home.join("Applications/DevEco-Studio.app/Contents/sdk"));
        candidates.push(home.join("Library/Huawei/Sdk"));
    }
    candidates.into_iter().find(|p| valid_sdk_home(p))
}

fn detect_ohos_ndk_home() -> Option<PathBuf> {
    if let Some(env) = std::env::var_os("OHOS_NDK_HOME") {
        if env.is_empty() {
            return None;
        }
        let path = PathBuf::from(env);
        if valid_ndk_home(&path) {
            return Some(path);
        }
    }
    let mut candidates = vec![PathBuf::from(
        "/Applications/DevEco-Studio.app/Contents/sdk/default/openharmony/native",
    )];
    if let Some(home) = home_dir() {
        candidates.push(
            home.join("Applications/DevEco-Studio.app/Contents/sdk/default/openharmony/native"),
        );
        for base in [
            home.join("Library/OpenHarmony/Sdk"),
            home.join("Library/Huawei/Sdk/openharmony"),
        ] {
            if let Ok(entries) = std::fs::read_dir(&base) {
                for entry in entries.flatten() {
                    candidates.push(entry.path().join("native"));
                }
            }
        }
    }
    candidates.into_iter().find(|p| valid_ndk_home(p))
}

fn find_in_path(program: &str) -> Option<PathBuf> {
    let path_env = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_env) {
        let candidate = dir.join(program);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let candidate = dir.join(format!("{program}.exe"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn detect_hvigorw(workspace_root: &Path) -> Option<PathBuf> {
    let local = workspace_root.join("platform-shells/harmonyos/hvigorw");
    if local.is_file() {
        return Some(local);
    }
    if let Some(path) = find_in_path("hvigorw") {
        return Some(path);
    }
    if deveco_default_search_disabled() {
        return None;
    }
    let deveco = PathBuf::from("/Applications/DevEco-Studio.app/Contents/tools/hvigor/bin/hvigorw");
    if deveco.is_file() {
        return Some(deveco);
    }
    let home = home_dir()?;
    let candidate = home.join("Applications/DevEco-Studio.app/Contents/tools/hvigor/bin/hvigorw");
    candidate.is_file().then_some(candidate)
}

fn detect_hdc() -> Option<PathBuf> {
    if let Some(path) = find_in_path("hdc") {
        return Some(path);
    }
    if deveco_default_search_disabled() {
        return None;
    }
    let deveco = PathBuf::from(
        "/Applications/DevEco-Studio.app/Contents/sdk/default/openharmony/toolchains/hdc",
    );
    if deveco.is_file() {
        return Some(deveco);
    }
    let home = home_dir()?;
    let candidate =
        home.join("Applications/DevEco-Studio.app/Contents/sdk/default/openharmony/toolchains/hdc");
    candidate.is_file().then_some(candidate)
}

fn expand_home(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/")
        && let Some(home) = home_dir()
    {
        return home.join(rest);
    }
    PathBuf::from(raw)
}

fn local_signing_material_count() -> usize {
    let Some(home) = home_dir() else {
        return 0;
    };
    let dir = home.join(".ohos/config");
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| {
                    entry
                        .path()
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| matches!(ext, "p12" | "p7b" | "cer"))
                })
                .count()
        })
        .unwrap_or(0)
}

pub(crate) fn detect_signing(workspace_root: &Path) -> SigningProbe {
    let profile_path = workspace_root.join(PROFILE_PATH);
    let content = match std::fs::read_to_string(&profile_path) {
        Ok(content) => content,
        Err(err) => {
            return SigningProbe {
                ok: false,
                detail: format!("cannot read {}: {err}", profile_path.display()),
                fix_hint: Some(
                    "Ensure platform-shells/harmonyos/build-profile.json5 exists and configure Signing Configs in DevEco Studio."
                        .into(),
                ),
            };
        }
    };
    let value: Value = match serde_json::from_str(&content) {
        Ok(value) => value,
        Err(err) => {
            return SigningProbe {
                ok: false,
                detail: format!("invalid JSON in {PROFILE_PATH}: {err}"),
                fix_hint: Some(
                    "Fix build-profile.json5 JSON5 syntax or re-generate it from DevEco Studio."
                        .into(),
                ),
            };
        }
    };
    let configs = value
        .pointer("/app/signingConfigs")
        .and_then(Value::as_array);
    let Some(configs) = configs.filter(|configs| !configs.is_empty()) else {
        let local_count = local_signing_material_count();
        let detail = if local_count > 0 {
            format!(
                "no signingConfigs in {PROFILE_PATH} (found {local_count} local material file(s) under ~/.ohos/config)"
            )
        } else {
            format!("no signingConfigs in {PROFILE_PATH}")
        };
        return SigningProbe {
            ok: false,
            detail,
            fix_hint: Some(
                "Open platform-shells/harmonyos in DevEco Studio > Project Structure > Signing Configs and enable automatic signing (or run `devecocli signature generate`)."
                    .into(),
            ),
        };
    };

    let selected_name = value
        .pointer("/app/products")
        .and_then(Value::as_array)
        .and_then(|products| {
            products
                .iter()
                .find_map(|product| product.get("signingConfig").and_then(Value::as_str))
        })
        .unwrap_or("default");
    let config = configs
        .iter()
        .find(|config| config.get("name").and_then(Value::as_str) == Some(selected_name))
        .unwrap_or(&configs[0]);
    let config_name = config
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(selected_name);
    let material = config.get("material");

    let mut missing_fields = Vec::new();
    let mut missing_files = Vec::new();
    for field in ["storeFile", "profile", "certpath"] {
        let Some(raw) = material
            .and_then(|material| material.get(field))
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
        else {
            missing_fields.push(field);
            continue;
        };
        if !expand_home(raw).is_file() {
            missing_files.push(field);
        }
    }

    if !missing_fields.is_empty() || !missing_files.is_empty() {
        let mut parts = Vec::new();
        if !missing_fields.is_empty() {
            parts.push(format!("missing fields: {}", missing_fields.join(", ")));
        }
        if !missing_files.is_empty() {
            parts.push(format!("missing files for: {}", missing_files.join(", ")));
        }
        return SigningProbe {
            ok: false,
            detail: format!(
                "signingConfig `{config_name}` incomplete ({})",
                parts.join("; ")
            ),
            fix_hint: Some(
                "Re-generate local debug signing in DevEco Studio (Project Structure > Signing Configs) or update signingConfigs material paths in build-profile.json5."
                    .into(),
            ),
        };
    }

    SigningProbe {
        ok: true,
        detail: format!(
            "signingConfig `{config_name}` ready (storeFile, profile, certpath present)"
        ),
        fix_hint: None,
    }
}

/// Parses verbose `hdc list targets -v` output while keeping transport and connection status.
pub(crate) fn parse_hdc_targets_verbose(stdout: &str) -> Vec<HdcTarget> {
    let mut targets = Vec::new();
    for raw_line in stdout.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower == "[empty]"
            || lower == "empty"
            || (line.starts_with('[') && line.ends_with(']'))
            || lower.starts_with("list targets")
            || lower.starts_with("target ")
        {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(serial) = parts.next() else {
            continue;
        };
        let mut transport = None;
        let mut status = None;
        for token in parts {
            let token_lower = token.to_ascii_lowercase();
            if transport.is_none()
                && matches!(token_lower.as_str(), "usb" | "tcp" | "wifi" | "bluetooth")
            {
                transport = Some(token.to_string());
            } else if status.is_none()
                && matches!(
                    token_lower.as_str(),
                    "connected" | "online" | "offline" | "unauthorized" | "disconnected"
                )
            {
                status = Some(token.to_string());
            }
        }
        if !targets
            .iter()
            .any(|target: &HdcTarget| target.serial == serial)
        {
            targets.push(HdcTarget {
                serial: serial.to_string(),
                transport,
                status,
            });
        }
    }
    targets
}

fn detect_device_probe(hdc: Option<&Path>) -> DeviceProbe {
    let Some(hdc) = hdc else {
        return DeviceProbe {
            targets: Vec::new(),
            error: Some("hdc not found".into()),
        };
    };
    if let Ok(output) = Command::new(hdc).args(["list", "targets", "-v"]).output()
        && output.status.success()
    {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let targets = parse_hdc_targets_verbose(&stdout);
        if !targets.is_empty() {
            return DeviceProbe {
                targets,
                error: None,
            };
        }
        let trimmed = stdout.trim();
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("[empty]")
            || trimmed.eq_ignore_ascii_case("empty")
        {
            return DeviceProbe {
                targets,
                error: None,
            };
        }
    }
    match Command::new(hdc).args(["list", "targets"]).output() {
        Ok(output) if output.status.success() => {
            let serials = parse_hdc_targets(&String::from_utf8_lossy(&output.stdout));
            DeviceProbe {
                targets: serials
                    .into_iter()
                    .map(|serial| HdcTarget {
                        serial,
                        transport: None,
                        status: None,
                    })
                    .collect(),
                error: None,
            }
        }
        Ok(output) => DeviceProbe {
            targets: Vec::new(),
            error: Some(format!(
                "hdc list targets exited with status {}",
                output.status
            )),
        },
        Err(err) => DeviceProbe {
            targets: Vec::new(),
            error: Some(format!("failed to execute hdc list targets: {err}")),
        },
    }
}

pub(crate) fn detect_probe(workspace_root: &Path) -> HarmonyosProbe {
    let hdc = detect_hdc();
    let devices = detect_device_probe(hdc.as_deref());
    HarmonyosProbe {
        deveco_sdk_home: detect_deveco_sdk_home(),
        ohos_ndk_home: detect_ohos_ndk_home(),
        hvigorw: detect_hvigorw(workspace_root),
        hdc,
        rust_target_installed: SystemToolchainAdapter::has_rust_target(RUST_TARGET),
        signing: detect_signing(workspace_root),
        devices,
    }
}
