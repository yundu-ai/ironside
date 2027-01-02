//! LAN IP probing, USB port-forwarding hints, minimal Base64 decoding, and custom native bridge
//! fallback detection for `is dev --qr` (ADR-0042).

use std::fs;
use std::net::{IpAddr, UdpSocket};
use std::path::{Path, PathBuf};

use serde::Serialize;

const IGNORED_SCAN_DIRS: &[&str] = &[
    "target",
    "node_modules",
    "build",
    "DerivedData",
    "Pods",
    "dist",
    "crates",
    "platform-shells",
    "docs",
    "skills",
    "preview-host",
    "ironside-preview",
];

const MAX_BRIDGE_SCAN_DEPTH: usize = 6;

pub(super) fn decode_base64_simple(input: &str) -> Result<Vec<u8>, String> {
    let bytes: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if bytes.len() % 4 != 0 {
        return Err("invalid base64 length".into());
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks_exact(4) {
        let vals: [u8; 4] = [
            b64_val(chunk[0])?,
            b64_val(chunk[1])?,
            if chunk[2] == b'=' {
                0
            } else {
                b64_val(chunk[2])?
            },
            if chunk[3] == b'=' {
                0
            } else {
                b64_val(chunk[3])?
            },
        ];
        out.push((vals[0] << 2) | (vals[1] >> 4));
        if chunk[2] != b'=' {
            out.push((vals[1] << 4) | (vals[2] >> 2));
        }
        if chunk[3] != b'=' {
            out.push((vals[2] << 6) | vals[3]);
        }
    }
    Ok(out)
}

fn b64_val(b: u8) -> Result<u8, String> {
    match b {
        b'A'..=b'Z' => Ok(b - b'A'),
        b'a'..=b'z' => Ok(b - b'a' + 26),
        b'0'..=b'9' => Ok(b - b'0' + 52),
        b'+' => Ok(62),
        b'/' => Ok(63),
        _ => Err(format!("invalid base64 byte: {b}")),
    }
}

/// Probes the active LAN IPv4 address via UDP default-route lookup (`8.8.8.8:80`),
/// falling back to `127.0.0.1` when offline or sandboxed.
pub fn detect_lan_ip() -> String {
    let Ok(socket) = UdpSocket::bind("0.0.0.0:0") else {
        return "127.0.0.1".to_string();
    };
    if socket.connect("8.8.8.8:80").is_err() {
        return "127.0.0.1".to_string();
    }
    match socket.local_addr().map(|addr| addr.ip()) {
        Ok(IpAddr::V4(ip)) if !ip.is_loopback() && !ip.is_unspecified() => ip.to_string(),
        _ => "127.0.0.1".to_string(),
    }
}

/// Formats wired USB port-forwarding hints for iOS (`iproxy`), Android (`adb reverse`), and
/// HarmonyOS (`hdc rport`).
pub fn format_usb_forwarding_hints(port: u16) -> String {
    format!(
        "USB Wired Forwarding:\n  iOS:       iproxy {port} {port}\n  Android:   adb reverse tcp:{port} tcp:{port}\n  HarmonyOS: hdc rport tcp:{port} tcp:{port}\n"
    )
}

/// Summary of user-authored custom native bridge files detected in the project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CustomNativeBridgeReport {
    pub files: Vec<PathBuf>,
    pub targets: Vec<String>,
}

impl CustomNativeBridgeReport {
    pub fn has_custom_bridges(&self) -> bool {
        !self.files.is_empty()
    }
}

/// Scans `project_root` for user-authored custom native bridge source files
/// (`.swift`, `.kt`, `.ets`) outside framework-owned and build directories.
pub fn detect_custom_native_bridges(project_root: &Path) -> CustomNativeBridgeReport {
    let mut files = Vec::new();
    let mut has_ios = false;
    let mut has_android = false;
    let mut has_harmonyos = false;

    scan_bridge_dir(
        project_root,
        project_root,
        0,
        &mut files,
        &mut has_ios,
        &mut has_android,
        &mut has_harmonyos,
    );

    files.sort();
    let mut targets = Vec::new();
    if has_ios {
        targets.push("ios".to_string());
    }
    if has_android {
        targets.push("android".to_string());
    }
    if has_harmonyos {
        targets.push("harmonyos".to_string());
    }
    CustomNativeBridgeReport { files, targets }
}

fn scan_bridge_dir(
    root: &Path,
    dir: &Path,
    depth: usize,
    files: &mut Vec<PathBuf>,
    has_ios: &mut bool,
    has_android: &mut bool,
    has_harmonyos: &mut bool,
) {
    if depth > MAX_BRIDGE_SCAN_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            if IGNORED_SCAN_DIRS.contains(&name_str.as_ref()) {
                continue;
            }
            scan_bridge_dir(
                root,
                &path,
                depth + 1,
                files,
                has_ios,
                has_android,
                has_harmonyos,
            );
        } else if file_type.is_file() {
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            match ext {
                "swift" => *has_ios = true,
                "kt" => *has_android = true,
                "ets" => *has_harmonyos = true,
                _ => continue,
            }
            let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
            files.push(rel);
        }
    }
}

/// Formats a clear boundary warning and `is run --target <...>` fallback commands
/// when user-authored custom native bridge files are detected under `is dev --qr`.
pub fn format_custom_bridge_fallback_notice(report: &CustomNativeBridgeReport) -> Option<String> {
    if !report.has_custom_bridges() {
        return None;
    }
    let mut out = String::from(
        "Notice: Custom native bridge sources detected. The generic Preview Host only bundles built-in Ironside controls and cannot compile/load custom native bridges.\n",
    );
    out.push_str("  Detected files:\n");
    for file in report.files.iter().take(5) {
        out.push_str(&format!("    - {}\n", file.display()));
    }
    if report.files.len() > 5 {
        out.push_str(&format!("    - ... ({} more)\n", report.files.len() - 5));
    }
    out.push_str("  Fallback to a full native build:\n");
    for target in &report.targets {
        out.push_str(&format!("    is run --target {target}\n"));
    }
    Some(out)
}
