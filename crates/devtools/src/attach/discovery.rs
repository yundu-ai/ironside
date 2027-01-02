//! Local process discovery registry for Debug Mode Ironside applications (ADR-0019 §6).
//!
//! Each debug-enabled desktop app writes a per-PID JSON descriptor into a configurable
//! directory (defaulting to `$TMPDIR/ironside-devtools/`) advertising its local attachment
//! endpoint (Unix domain socket on Unix, `\\.\pipe\ironside-<pid>` on Windows).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use ironside_protocol::mcp::MCP_PROTOCOL_VERSION;
use serde::{Deserialize, Serialize};

fn default_protocol_version() -> String {
    MCP_PROTOCOL_VERSION.to_string()
}

/// Per-PID discovery record describing an attachable Debug Mode application.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveryEntry {
    pub pid: u32,
    pub app_name: String,
    pub endpoint: String,
    #[serde(default = "default_protocol_version")]
    pub protocol_version: String,
    #[serde(default)]
    pub started_at_unix_s: u64,
}

impl DiscoveryEntry {
    /// Creates a discovery entry with an explicit endpoint.
    pub fn new(pid: u32, app_name: impl Into<String>, endpoint: impl Into<String>) -> Self {
        let started_at_unix_s = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Self {
            pid,
            app_name: app_name.into(),
            endpoint: endpoint.into(),
            protocol_version: default_protocol_version(),
            started_at_unix_s,
        }
    }

    /// Computes the platform-default local IPC endpoint for `pid` inside `dir`.
    ///
    /// - Unix: `<dir>/ironside-<pid>.sock`
    /// - Windows: `\\.\pipe\ironside-<pid>`
    pub fn default_endpoint(dir: &Path, pid: u32) -> String {
        #[cfg(windows)]
        {
            let _ = dir;
            format!(r"\\.\pipe\ironside-{pid}")
        }
        #[cfg(not(windows))]
        {
            let candidate = dir.join(format!("ironside-{pid}.sock"));
            let rendered = candidate.to_string_lossy().into_owned();
            // macOS `sockaddr_un.sun_path` caps Unix domain socket paths at 104 bytes (`SUN_LEN`).
            if rendered.len() >= 100 {
                format!("/tmp/ironside-{pid}.sock")
            } else {
                rendered
            }
        }
    }

    /// Creates a discovery entry for the current process using the platform-default endpoint.
    pub fn for_current_process(app_name: impl Into<String>, dir: &Path) -> Self {
        let pid = std::process::id();
        let endpoint = Self::default_endpoint(dir, pid);
        Self::new(pid, app_name, endpoint)
    }
}

/// Directory-backed registry managing per-PID discovery JSON files.
#[derive(Debug, Clone)]
pub struct DiscoveryRegistry {
    dir: PathBuf,
}

impl DiscoveryRegistry {
    /// Returns the default discovery directory (`$TMPDIR/ironside-devtools/`).
    pub fn default_dir() -> PathBuf {
        std::env::temp_dir().join("ironside-devtools")
    }

    /// Creates a registry storing discovery files inside `dir`.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Returns the registry directory path.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Returns the JSON file path for a given PID.
    pub fn entry_path(&self, pid: u32) -> PathBuf {
        self.dir.join(format!("app-{pid}.json"))
    }

    /// Writes (or overwrites) the discovery JSON file for `entry.pid`.
    pub fn register(&self, entry: &DiscoveryEntry) -> io::Result<PathBuf> {
        fs::create_dir_all(&self.dir)?;
        let path = self.entry_path(entry.pid);
        let payload = serde_json::to_string_pretty(entry)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        let tmp_path = self.dir.join(format!(".app-{}.json.tmp", entry.pid));
        fs::write(&tmp_path, payload)?;
        fs::rename(&tmp_path, &path)?;
        Ok(path)
    }

    /// Removes the discovery file for `pid`, returning `true` if a file existed.
    pub fn unregister(&self, pid: u32) -> io::Result<bool> {
        let path = self.entry_path(pid);
        match fs::remove_file(&path) {
            Ok(()) => Ok(true),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(err) => Err(err),
        }
    }

    /// Reads the discovery entry for `pid` if present.
    pub fn read(&self, pid: u32) -> io::Result<Option<DiscoveryEntry>> {
        let path = self.entry_path(pid);
        match fs::read_to_string(&path) {
            Ok(raw) => {
                let entry = serde_json::from_str(&raw)
                    .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
                Ok(Some(entry))
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// Lists all valid discovery entries currently stored in the registry, sorted by PID.
    pub fn list(&self) -> io::Result<Vec<DiscoveryEntry>> {
        if !self.dir.exists() {
            return Ok(Vec::new());
        }
        let mut entries = Vec::new();
        for item in fs::read_dir(&self.dir)? {
            let item = item?;
            let path = item.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&path) else {
                continue;
            };
            if let Ok(entry) = serde_json::from_str::<DiscoveryEntry>(&raw) {
                entries.push(entry);
            }
        }
        entries.sort_by_key(|e| e.pid);
        Ok(entries)
    }

    /// Removes discovery files whose PID is no longer alive on the host OS.
    pub fn prune_stale(&self) -> io::Result<Vec<u32>> {
        self.prune_stale_with(is_process_alive)
    }

    /// Removes discovery files for which `is_alive(pid)` returns `false`, returning pruned PIDs.
    pub fn prune_stale_with<F: Fn(u32) -> bool>(&self, is_alive: F) -> io::Result<Vec<u32>> {
        let entries = self.list()?;
        let mut removed = Vec::new();
        for entry in entries {
            if !is_alive(entry.pid) && self.unregister(entry.pid)? {
                removed.push(entry.pid);
            }
        }
        Ok(removed)
    }
}

impl Default for DiscoveryRegistry {
    fn default() -> Self {
        Self::new(Self::default_dir())
    }
}

/// Checks whether a local OS process with `pid` is alive without requiring `unsafe` FFI.
pub fn is_process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    if pid == std::process::id() {
        return true;
    }

    #[cfg(target_os = "linux")]
    {
        Path::new("/proc").join(pid.to_string()).exists()
    }

    #[cfg(all(unix, not(target_os = "linux")))]
    {
        use std::process::{Command, Stdio};
        Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    #[cfg(windows)]
    {
        use std::process::{Command, Stdio};
        let filter = format!("PID eq {pid}");
        Command::new("tasklist")
            .args(["/FI", &filter, "/FO", "CSV", "/NH"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .is_ok_and(|out| {
                out.status.success()
                    && String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\""))
            })
    }

    #[cfg(not(any(unix, windows)))]
    {
        false
    }
}
