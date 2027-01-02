//! User-facing Debug Mode session assembler (`DebugModeGuard`), live UI snapshot & highlight hooks,
//! and read-only local MCP `2026-07-28` + JSON-RPC 2.0 attach server (ADR-0019 §§4, 5, 6, 8).

use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use ironside_debug::{DebugEvent, DebugSink, LayerMask, parse_filter};
use serde_json::{Value, json};

#[cfg(any(unix, windows))]
use crate::attach::transport::AttachServerContext;
pub use crate::attach::transport::KernelRpcForwarder;
use crate::attach::transport::LocalAttachSession;
#[cfg(unix)]
use crate::attach::transport::spawn_unix_server;
#[cfg(windows)]
use crate::attach::transport::spawn_windows_pipe_server;
use crate::discovery::{DiscoveryEntry, DiscoveryRegistry};
use crate::doctor::UiDebugSnapshot;
use crate::sink::TerminalPrettySink;
use crate::trace::TraceRecord;

const LIVE_BUFFER_CAP: usize = 4_096;

static LIVE_UI_SNAPSHOT: OnceLock<Arc<Mutex<Option<UiDebugSnapshot>>>> = OnceLock::new();
static HIGHLIGHTED_WIDGET: OnceLock<Arc<Mutex<Option<u64>>>> = OnceLock::new();
static ACTIVE_ATTACH_CLIENTS: OnceLock<Arc<AtomicUsize>> = OnceLock::new();

fn shared_snapshot_slot() -> Arc<Mutex<Option<UiDebugSnapshot>>> {
    Arc::clone(LIVE_UI_SNAPSHOT.get_or_init(|| Arc::new(Mutex::new(None))))
}

fn shared_highlight_slot() -> Arc<Mutex<Option<u64>>> {
    Arc::clone(HIGHLIGHTED_WIDGET.get_or_init(|| Arc::new(Mutex::new(None))))
}

fn shared_active_clients() -> Arc<AtomicUsize> {
    Arc::clone(ACTIVE_ATTACH_CLIENTS.get_or_init(|| Arc::new(AtomicUsize::new(0))))
}

/// Returns the number of currently connected local Inspector attach clients.
pub fn active_inspector_count() -> usize {
    shared_active_clients().load(Ordering::SeqCst)
}

/// Returns `true` when at least one local Inspector client is actively attached.
pub fn has_active_inspector() -> bool {
    active_inspector_count() > 0
}

/// Clears any previously published [`UiDebugSnapshot`].
pub fn clear_ui_snapshot() {
    if let Ok(mut guard) = shared_snapshot_slot().lock() {
        *guard = None;
    }
}

/// Publishes the latest per-frame [`UiDebugSnapshot`] for live local & MCP inspector queries.
pub fn publish_ui_snapshot(snapshot: UiDebugSnapshot) {
    if let Ok(mut guard) = shared_snapshot_slot().lock() {
        *guard = Some(snapshot);
    }
}

/// Returns the most recently published [`UiDebugSnapshot`], if any.
pub fn latest_ui_snapshot() -> Option<UiDebugSnapshot> {
    shared_snapshot_slot()
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
}

/// Returns the widget ID currently highlighted by `ironside-inspector` or an MCP AI Agent.
pub fn highlighted_widget() -> Option<u64> {
    shared_highlight_slot().lock().ok().and_then(|guard| *guard)
}

/// Sets or clears the process-wide debug highlight overlay target without mutating app state.
pub fn set_highlighted_widget(widget_id: Option<u64>) {
    if let Ok(mut guard) = shared_highlight_slot().lock() {
        *guard = widget_id;
    }
}

/// Configuration for [`DebugModeGuard::start`].
#[derive(Clone)]
pub struct DebugModeConfig {
    pub app_name: String,
    pub filter: Option<String>,
    pub trace_output: Option<PathBuf>,
    pub discovery_dir: Option<PathBuf>,
    pub pretty_stderr: bool,
    pub enable_local_socket: bool,
    /// Optional forwarder routing Agent Kernel semantic MCP/JSON-RPC calls to a live child app.
    pub kernel_forwarder: Option<KernelRpcForwarder>,
}

impl std::fmt::Debug for DebugModeConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DebugModeConfig")
            .field("app_name", &self.app_name)
            .field("filter", &self.filter)
            .field("trace_output", &self.trace_output)
            .field("discovery_dir", &self.discovery_dir)
            .field("pretty_stderr", &self.pretty_stderr)
            .field("enable_local_socket", &self.enable_local_socket)
            .field("has_kernel_forwarder", &self.kernel_forwarder.is_some())
            .finish()
    }
}

impl DebugModeConfig {
    pub fn new(app_name: impl Into<String>) -> Self {
        Self {
            app_name: app_name.into(),
            filter: None,
            trace_output: None,
            discovery_dir: None,
            pretty_stderr: true,
            enable_local_socket: true,
            kernel_forwarder: None,
        }
    }
}

struct SharedLiveSink {
    buffer: Arc<Mutex<VecDeque<TraceRecord>>>,
    trace_file: Option<Arc<Mutex<File>>>,
}

impl DebugSink for SharedLiveSink {
    fn on_events(&mut self, events: &[DebugEvent]) {
        if let Ok(mut buf) = self.buffer.lock() {
            for ev in events {
                let rec = TraceRecord::from(ev);
                if let Some(file) = &self.trace_file
                    && let Ok(mut f) = file.lock()
                    && let Ok(line) = serde_json::to_string(&rec)
                {
                    let _ = writeln!(f, "{line}");
                }
                if buf.len() >= LIVE_BUFFER_CAP {
                    buf.pop_front();
                }
                buf.push_back(rec);
            }
        }
    }
}

/// Active Debug Mode guard managing `DebugSink` registration, `.ironside-trace` recording,
/// discovery advertisement, and the optional read-only local MCP + JSON-RPC attach endpoint.
///
/// Automatically cleans up the discovery file, local socket, and thread on `Drop`.
pub struct DebugModeGuard {
    registry: DiscoveryRegistry,
    pid: u32,
    endpoint: String,
    live_buffer: Arc<Mutex<VecDeque<TraceRecord>>>,
    stop_flag: Arc<AtomicBool>,
    #[cfg(unix)]
    socket_path: Option<PathBuf>,
    #[cfg(any(unix, windows))]
    listener_thread: Option<std::thread::JoinHandle<()>>,
}

impl DebugModeGuard {
    /// Activates Debug Mode when `IRONSIDE_DEBUG` is set to a truthy filter (`1`, `all`, or
    /// comma-separated layer names like `layout,render`). Optionally records `.ironside-trace`
    /// NDJSON when `IRONSIDE_TRACE=<path>` is also set.
    pub fn from_env(app_name: impl Into<String>) -> Option<Self> {
        let raw = std::env::var("IRONSIDE_DEBUG").ok()?;
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed == "0"
            || trimmed.eq_ignore_ascii_case("false")
            || trimmed.eq_ignore_ascii_case("off")
        {
            return None;
        }
        let mut cfg = DebugModeConfig::new(app_name);
        cfg.filter = Some(trimmed.to_string());
        cfg.trace_output = std::env::var("IRONSIDE_TRACE")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from);
        Self::start(cfg).ok()
    }

    /// Starts Debug Mode unconditionally with explicit [`DebugModeConfig`].
    pub fn start(config: DebugModeConfig) -> Result<Self, String> {
        let mask = match &config.filter {
            Some(spec) => parse_filter(spec),
            None => LayerMask::ALL,
        };
        ironside_debug::set_layer_mask(mask);

        if config.pretty_stderr {
            ironside_debug::register_sink(TerminalPrettySink::stderr());
        }

        let live_buffer = Arc::new(Mutex::new(VecDeque::with_capacity(256)));
        let trace_file = match &config.trace_output {
            Some(path) => {
                if let Some(parent) = path.parent()
                    && !parent.as_os_str().is_empty()
                {
                    let _ = fs::create_dir_all(parent);
                }
                let file = File::create(path)
                    .map_err(|e| format!("failed to create trace file {}: {e}", path.display()))?;
                Some(Arc::new(Mutex::new(file)))
            }
            None => None,
        };

        ironside_debug::register_sink(SharedLiveSink {
            buffer: Arc::clone(&live_buffer),
            trace_file,
        });

        let registry = match config.discovery_dir {
            Some(dir) => DiscoveryRegistry::new(dir),
            None => DiscoveryRegistry::default(),
        };
        let pid = std::process::id();
        let entry = DiscoveryEntry::for_current_process(&config.app_name, registry.dir());
        let endpoint = entry.endpoint.clone();
        let stop_flag = Arc::new(AtomicBool::new(false));

        #[cfg(any(unix, windows))]
        let server_ctx = AttachServerContext {
            live_buffer: Arc::clone(&live_buffer),
            snapshot_slot: shared_snapshot_slot(),
            highlight_slot: shared_highlight_slot(),
            kernel_forwarder: config.kernel_forwarder.clone(),
            stop_flag: Arc::clone(&stop_flag),
            active_clients: shared_active_clients(),
        };

        #[cfg(unix)]
        let (socket_path, listener_thread) = if config.enable_local_socket {
            spawn_unix_server(&endpoint, server_ctx)
        } else {
            (None, None)
        };
        #[cfg(windows)]
        let listener_thread = if config.enable_local_socket {
            spawn_windows_pipe_server(&endpoint, server_ctx)
        } else {
            None
        };

        let _ = registry.register(&entry);

        Ok(Self {
            registry,
            pid,
            endpoint,
            live_buffer,
            stop_flag,
            #[cfg(unix)]
            socket_path,
            #[cfg(any(unix, windows))]
            listener_thread,
        })
    }

    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// Returns a shared handle to the live event ring buffer so external debug producers
    /// (such as `PreviewServer` ingesting mobile client diagnostics) can feed live `Inspector`
    /// queries without extra copies.
    pub fn live_buffer(&self) -> Arc<Mutex<VecDeque<TraceRecord>>> {
        Arc::clone(&self.live_buffer)
    }

    /// Snapshots all events currently retained in the live ring buffer.
    pub fn snapshot_records(&self) -> Vec<TraceRecord> {
        self.live_buffer
            .lock()
            .map(|buf| buf.iter().cloned().collect())
            .unwrap_or_default()
    }
}

impl Drop for DebugModeGuard {
    fn drop(&mut self) {
        let _ = ironside_debug::flush_to_sinks();
        self.stop_flag.store(true, Ordering::SeqCst);
        #[cfg(unix)]
        {
            if let Some(path) = self.socket_path.take() {
                // Wake accept cleanly, then remove socket file.
                let _ = std::os::unix::net::UnixStream::connect(&path);
                let _ = fs::remove_file(&path);
            }
            if let Some(handle) = self.listener_thread.take() {
                let _ = handle.join();
            }
        }
        #[cfg(windows)]
        {
            // The Win32 named-pipe listener polls with `PIPE_NOWAIT` every 5ms and observes
            // `stop_flag` directly, avoiding racy self-connect probes that can wake sibling
            // instances sharing the per-PID pipe name in parallel tests.
            if let Some(handle) = self.listener_thread.take() {
                let _ = handle.join();
            }
        }
        let _ = self.registry.unregister(self.pid);
    }
}

/// Drains the thread-local `ironside-debug` ring buffer into all registered `DebugSink`s.
///
/// Hosts call this once per rendered frame when the `debug` feature is enabled.
pub fn flush_frame() -> usize {
    ironside_debug::flush_to_sinks()
}

/// Sends a raw JSON-RPC 2.0 / MCP `2026-07-28` request line to a live local Debug Mode endpoint
/// and returns the full JSON-RPC response object.
pub fn send_raw_jsonrpc_to_endpoint(endpoint: &str, request_line: &str) -> Result<Value, String> {
    let mut session = LocalAttachSession::connect(endpoint)?;
    session.send_raw(request_line)
}

/// Queries a live read-only local Debug Mode endpoint with explicit JSON-RPC `params`.
pub fn query_live_endpoint_with_params(
    endpoint: &str,
    method: &str,
    params: Value,
) -> Result<Value, String> {
    let mut session = LocalAttachSession::connect(endpoint)?;
    session.query(method, params)
}

/// Queries a live read-only local Debug Mode endpoint with empty JSON-RPC parameters.
pub fn query_live_endpoint(endpoint: &str, method: &str) -> Result<Value, String> {
    query_live_endpoint_with_params(endpoint, method, json!({}))
}
