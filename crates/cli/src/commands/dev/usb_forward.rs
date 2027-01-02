//! Managed wired USB port forwarding (`iproxy` for iOS, `adb reverse` for Android,
//! `hdc rport` for HarmonyOS) for `is dev --qr --usb` with automatic cleanup on exit
//! and graceful fallback hints when host tools are absent (ADR-0042 / Ticket 04).

use std::process::{Child, Command, Stdio};

/// Summary of an active or degraded USB forwarding attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsbForwardStatus {
    pub ios_active: bool,
    pub android_active: bool,
    pub harmony_active: bool,
    pub harmony_targets: Vec<String>,
    pub messages: Vec<String>,
}

/// Pluggable backend for spawning/cleaning up USB port-forwarding tools (mockable in tests).
pub trait UsbForwardBackend {
    fn has_tool(&self, program: &str) -> bool;
    fn spawn_iproxy(&self, port: u16) -> Result<Box<dyn ManagedTunnel>, String>;
    fn start_adb_reverse(&self, port: u16) -> Result<(), String>;
    fn stop_adb_reverse(&self, port: u16);
    fn list_hdc_targets(&self) -> Result<Vec<String>, String>;
    fn start_hdc_rport(&self, target: &str, port: u16) -> Result<(), String>;
    fn stop_hdc_rport(&self, target: &str, port: u16);
}

/// Handle to a managed background forwarding child process that terminates on drop.
pub trait ManagedTunnel: Send {
    fn terminate(&mut self);
}

struct ChildTunnel(Child);

impl ManagedTunnel for ChildTunnel {
    fn terminate(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Parses `hdc list targets` stdout into deduplicated online HarmonyOS target keys.
///
/// Filters empty lines, `[Empty]` placeholders, bracketed status banners, and offline/unauthorized
/// device entries while extracting the first whitespace-delimited token as the target key.
pub fn parse_hdc_targets(stdout: &str) -> Vec<String> {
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
        let Some(first) = parts.next() else {
            continue;
        };
        if let Some(status) = parts.next() {
            let status_lower = status.to_ascii_lowercase();
            if matches!(
                status_lower.as_str(),
                "offline" | "unauthorized" | "disconnected"
            ) {
                continue;
            }
        }
        let target = first.to_string();
        if !targets.contains(&target) {
            targets.push(target);
        }
    }
    targets
}

/// Builds `hdc` CLI arguments to establish a reverse TCP port mapping for `target` and `port`.
///
/// When `target` is empty, omits `-t <target>` so `hdc` operates on the single default device.
pub fn build_hdc_rport_add_args(target: &str, port: u16) -> Vec<String> {
    let spec = format!("tcp:{port}");
    let trimmed = target.trim();
    if trimmed.is_empty() {
        vec!["rport".to_string(), spec.clone(), spec]
    } else {
        vec![
            "-t".to_string(),
            trimmed.to_string(),
            "rport".to_string(),
            spec.clone(),
            spec,
        ]
    }
}

/// Builds `hdc` CLI arguments to remove a reverse TCP port mapping for `target` and `port`.
pub fn build_hdc_rport_remove_args(target: &str, port: u16) -> Vec<String> {
    let spec = format!("tcp:{port}");
    let trimmed = target.trim();
    if trimmed.is_empty() {
        vec![
            "rport".to_string(),
            "--remove".to_string(),
            spec.clone(),
            spec,
        ]
    } else {
        vec![
            "-t".to_string(),
            trimmed.to_string(),
            "rport".to_string(),
            "--remove".to_string(),
            spec.clone(),
            spec,
        ]
    }
}

/// Production host backend invoking real `iproxy`, `adb`, and `hdc` binaries on `PATH`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemUsbForwardBackend;

impl UsbForwardBackend for SystemUsbForwardBackend {
    fn has_tool(&self, program: &str) -> bool {
        Command::new(program)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok()
            || Command::new("which")
                .arg(program)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
    }

    fn spawn_iproxy(&self, port: u16) -> Result<Box<dyn ManagedTunnel>, String> {
        let p = port.to_string();
        let child = Command::new("iproxy")
            .args([&p, &p])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to launch iproxy: {e}"))?;
        Ok(Box::new(ChildTunnel(child)))
    }

    fn start_adb_reverse(&self, port: u16) -> Result<(), String> {
        let spec = format!("tcp:{port}");
        let status = Command::new("adb")
            .args(["reverse", &spec, &spec])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("failed to execute adb reverse: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("adb reverse exited with status {status}"))
        }
    }

    fn stop_adb_reverse(&self, port: u16) {
        let spec = format!("tcp:{port}");
        let _ = Command::new("adb")
            .args(["reverse", "--remove", &spec])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    fn list_hdc_targets(&self) -> Result<Vec<String>, String> {
        let output = Command::new("hdc")
            .args(["list", "targets"])
            .output()
            .map_err(|e| format!("failed to execute hdc list targets: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "hdc list targets exited with status {} ({})",
                output.status,
                stderr.trim()
            ));
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        Ok(parse_hdc_targets(&stdout))
    }

    fn start_hdc_rport(&self, target: &str, port: u16) -> Result<(), String> {
        let args = build_hdc_rport_add_args(target, port);
        let status = Command::new("hdc")
            .args(&args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("failed to execute hdc rport: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("hdc rport exited with status {status}"))
        }
    }

    fn stop_hdc_rport(&self, target: &str, port: u16) {
        let args = build_hdc_rport_remove_args(target, port);
        let _ = Command::new("hdc")
            .args(&args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// RAII guard owning managed USB forwarding tunnels and cleaning them up on `Drop`.
pub struct UsbForwardGuard<'a> {
    port: u16,
    backend: &'a dyn UsbForwardBackend,
    iproxy: Option<Box<dyn ManagedTunnel>>,
    android_active: bool,
    harmony_targets: Vec<String>,
    status: UsbForwardStatus,
}

impl<'a> UsbForwardGuard<'a> {
    /// Probes `iproxy`, `adb`, and `hdc`, starts any available tunnels, and collects graceful
    /// fallback instructions for any missing tool or unavailable target.
    pub fn start(port: u16, backend: &'a dyn UsbForwardBackend) -> Self {
        let mut messages = Vec::new();
        let mut iproxy = None;
        let mut ios_active = false;
        if backend.has_tool("iproxy") {
            match backend.spawn_iproxy(port) {
                Ok(tunnel) => {
                    iproxy = Some(tunnel);
                    ios_active = true;
                    messages.push(format!("USB iOS tunnel active: iproxy {port} {port}"));
                }
                Err(err) => {
                    messages.push(format!(
                        "USB iOS tunnel unavailable ({err}); run manually: iproxy {port} {port}"
                    ));
                }
            }
        } else {
            messages.push(format!(
                "USB iOS tool `iproxy` not found (install libimobiledevice/usbmuxd); manual fallback: iproxy {port} {port}"
            ));
        }

        let mut android_active = false;
        if backend.has_tool("adb") {
            match backend.start_adb_reverse(port) {
                Ok(()) => {
                    android_active = true;
                    messages.push(format!(
                        "USB Android tunnel active: adb reverse tcp:{port} tcp:{port}"
                    ));
                }
                Err(err) => {
                    messages.push(format!(
                        "USB Android tunnel unavailable ({err}); run manually: adb reverse tcp:{port} tcp:{port}"
                    ));
                }
            }
        } else {
            messages.push(format!(
                "USB Android tool `adb` not found (install Android Platform Tools); manual fallback: adb reverse tcp:{port} tcp:{port}"
            ));
        }

        let mut harmony_targets = Vec::new();
        if backend.has_tool("hdc") {
            match backend.list_hdc_targets() {
                Ok(targets) if targets.is_empty() => {
                    messages.push(format!(
                        "USB HarmonyOS: no connected hdc targets detected; manual fallback: hdc rport tcp:{port} tcp:{port}"
                    ));
                }
                Ok(targets) => {
                    for target in targets {
                        match backend.start_hdc_rport(&target, port) {
                            Ok(()) => {
                                messages.push(format!(
                                    "USB HarmonyOS tunnel active ({target}): hdc -t {target} rport tcp:{port} tcp:{port}"
                                ));
                                harmony_targets.push(target);
                            }
                            Err(err) => {
                                messages.push(format!(
                                    "USB HarmonyOS tunnel unavailable for {target} ({err}); run manually: hdc -t {target} rport tcp:{port} tcp:{port}"
                                ));
                            }
                        }
                    }
                }
                Err(err) => {
                    messages.push(format!(
                        "USB HarmonyOS target discovery failed ({err}); run manually: hdc rport tcp:{port} tcp:{port}"
                    ));
                }
            }
        } else {
            messages.push(format!(
                "USB HarmonyOS tool `hdc` not found (install HarmonyOS SDK / DevEco command-line tools); manual fallback: hdc rport tcp:{port} tcp:{port}"
            ));
        }

        let harmony_active = !harmony_targets.is_empty();
        Self {
            port,
            backend,
            iproxy,
            android_active,
            harmony_targets: harmony_targets.clone(),
            status: UsbForwardStatus {
                ios_active,
                android_active,
                harmony_active,
                harmony_targets,
                messages,
            },
        }
    }

    pub fn status(&self) -> &UsbForwardStatus {
        &self.status
    }
}

impl Drop for UsbForwardGuard<'_> {
    fn drop(&mut self) {
        if let Some(mut tunnel) = self.iproxy.take() {
            tunnel.terminate();
        }
        if self.android_active {
            self.backend.stop_adb_reverse(self.port);
            self.android_active = false;
        }
        for target in std::mem::take(&mut self.harmony_targets) {
            self.backend.stop_hdc_rport(&target, self.port);
        }
    }
}
