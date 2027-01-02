//! Localhost HTTP + WebSocket DevTools web server for `is dev --devtools`.
//!
//! Serves an embedded 7-panel Inspector web UI (`Elements`, `Performance`, `Console & ActionLog`,
//! `Reactivity`, `Cache`, `Storage`, `Network`) with live WebSocket hot-reload updates.
//! Runs strictly inside host-side developer tooling (Layer 5) with zero Web dependencies in any
//! target application runtime.

mod http;
mod snapshot;
#[cfg(test)]
mod tests;
mod ui_html;
mod ws;

use std::net::{SocketAddr, TcpListener};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::doctor::UiDebugSnapshot;
use crate::trace::TraceRecord;

pub use snapshot::{
    ActionLogItemDto, CachePanelMetricDto, ConsoleLogDto, ConsolePanelDto, DEVTOOLS_PANELS,
    DevToolsSnapshot, ElementsPanelDto, NetworkPanelEntryDto, PerformancePanelDto,
    ReactivityEdgeDto, ReactivityNodeDto, ReactivityPanelDto, StoragePanelEntryDto,
    collect_live_devtools_snapshot,
};

/// Configuration for [`DevToolsWebServer`].
#[derive(Debug, Clone)]
pub struct DevToolsWebConfig {
    /// Loopback bind address (defaults to `127.0.0.1:0` for auto-assigned local port).
    pub bind_addr: String,
    /// Optional `ironside-dev://` preview URI shown in the DevTools header banner.
    pub preview_uri: Option<String>,
}

impl Default for DevToolsWebConfig {
    fn default() -> Self {
        Self {
            bind_addr: "127.0.0.1:0".to_string(),
            preview_uri: None,
        }
    }
}

pub(super) const MAX_WS_CONNECTIONS: usize = 32;

pub(super) struct DevToolsSharedState {
    pub(super) snapshot: Mutex<DevToolsSnapshot>,
    pub(super) trace_buffer: Mutex<Vec<TraceRecord>>,
    pub(super) revision: AtomicU64,
    pub(super) connected_clients: AtomicUsize,
    pub(super) shutdown: AtomicBool,
}

impl DevToolsSharedState {
    fn new(preview_uri: Option<String>) -> Self {
        let mut initial = collect_live_devtools_snapshot(&[], None);
        initial.preview_uri = preview_uri;
        Self {
            snapshot: Mutex::new(initial),
            trace_buffer: Mutex::new(Vec::new()),
            revision: AtomicU64::new(1),
            connected_clients: AtomicUsize::new(0),
            shutdown: AtomicBool::new(false),
        }
    }

    pub(super) fn try_acquire_ws_slot(&self) -> bool {
        let mut current = self.connected_clients.load(Ordering::Acquire);
        loop {
            if current >= MAX_WS_CONNECTIONS {
                return false;
            }
            match self.connected_clients.compare_exchange_weak(
                current,
                current + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return true,
                Err(observed) => current = observed,
            }
        }
    }

    pub(super) fn release_ws_slot(&self) {
        self.connected_clients.fetch_sub(1, Ordering::AcqRel);
        self.bump_revision();
    }

    pub(super) fn bump_revision(&self) -> u64 {
        self.revision.fetch_add(1, Ordering::AcqRel) + 1
    }

    pub(super) fn snapshot_json(&self) -> String {
        let rev = self.revision.load(Ordering::Acquire);
        let clients = self.connected_clients.load(Ordering::Relaxed);
        let Ok(mut guard) = self.snapshot.lock() else {
            return "{}".to_string();
        };
        guard.server_revision = rev;
        guard.connected_clients = clients;
        serde_json::to_string(&*guard).unwrap_or_else(|_| "{}".to_string())
    }

    pub(super) fn refresh_from_live_probes(&self) {
        let traces = self
            .trace_buffer
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let (prev_state, prev_msg, prev_uri, prev_tree) = self
            .snapshot
            .lock()
            .map(|g| {
                (
                    g.reload_state.clone(),
                    g.reload_message.clone(),
                    g.preview_uri.clone(),
                    g.elements.ui_tree.clone(),
                )
            })
            .unwrap_or_else(|_| ("ready".to_string(), String::new(), None, None));

        let mut next = collect_live_devtools_snapshot(&traces, prev_tree);
        next.reload_state = prev_state;
        next.reload_message = prev_msg;
        next.preview_uri = prev_uri;
        if let Ok(mut guard) = self.snapshot.lock() {
            *guard = next;
        }
        self.bump_revision();
    }
}

/// Long-lived localhost HTTP + WebSocket DevTools server.
pub struct DevToolsWebServer {
    local_addr: SocketAddr,
    state: Arc<DevToolsSharedState>,
    accept_thread: Option<JoinHandle<()>>,
}

impl DevToolsWebServer {
    /// Starts the local DevTools server on a loopback address.
    pub fn start(config: DevToolsWebConfig) -> Result<Self, String> {
        let parsed: SocketAddr = config
            .bind_addr
            .parse()
            .map_err(|e| format!("invalid devtools bind address `{}`: {e}", config.bind_addr))?;
        if !parsed.ip().is_loopback() {
            return Err(format!(
                "DevTools web server must bind to a loopback address, got `{}`",
                parsed.ip()
            ));
        }

        let listener = TcpListener::bind(parsed)
            .map_err(|e| format!("failed to bind DevTools web server on `{parsed}`: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("failed to set DevTools listener nonblocking: {e}"))?;
        let local_addr = listener
            .local_addr()
            .map_err(|e| format!("failed to read DevTools local address: {e}"))?;

        let state = Arc::new(DevToolsSharedState::new(config.preview_uri));
        let thread_state = Arc::clone(&state);
        let accept_thread = std::thread::Builder::new()
            .name("ironside-devtools-web".to_string())
            .spawn(move || {
                while !thread_state.shutdown.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _peer)) => {
                            let conn_state = Arc::clone(&thread_state);
                            let _ = std::thread::Builder::new()
                                .name("ironside-devtools-conn".to_string())
                                .spawn(move || http::handle_connection(stream, conn_state));
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(15));
                        }
                        Err(_) => {
                            std::thread::sleep(Duration::from_millis(25));
                        }
                    }
                }
            })
            .map_err(|e| format!("failed to spawn DevTools accept thread: {e}"))?;

        Ok(Self {
            local_addr,
            state,
            accept_thread: Some(accept_thread),
        })
    }

    /// Returns the local HTTP URL to open in a browser (e.g. `http://127.0.0.1:9229`).
    pub fn url(&self) -> String {
        format!("http://{}:{}", self.local_addr.ip(), self.local_addr.port())
    }

    /// Returns the bound local TCP port.
    pub fn local_port(&self) -> u16 {
        self.local_addr.port()
    }

    /// Returns the number of currently connected WebSocket browser sessions.
    pub fn connected_clients(&self) -> usize {
        self.state.connected_clients.load(Ordering::Relaxed)
    }

    /// Updates the full 7-panel snapshot and broadcasts it to connected WebSocket clients.
    pub fn publish_snapshot(&self, snapshot: DevToolsSnapshot) {
        if let Ok(mut guard) = self.state.snapshot.lock() {
            *guard = snapshot;
        }
        self.state.bump_revision();
    }

    /// Refreshes the 7-panel snapshot from live in-process probes plus optional trace & UI data.
    pub fn sync_live_telemetry(
        &self,
        traces: &[TraceRecord],
        ui_snapshot: Option<UiDebugSnapshot>,
    ) {
        if let Ok(mut buf) = self.state.trace_buffer.lock() {
            *buf = traces.to_vec();
        }
        let (prev_state, prev_msg, prev_uri) = self
            .state
            .snapshot
            .lock()
            .map(|g| {
                (
                    g.reload_state.clone(),
                    g.reload_message.clone(),
                    g.preview_uri.clone(),
                )
            })
            .unwrap_or_else(|_| ("ready".to_string(), String::new(), None));
        let mut next = collect_live_devtools_snapshot(traces, ui_snapshot);
        next.reload_state = prev_state;
        next.reload_message = prev_msg;
        next.preview_uri = prev_uri;
        self.publish_snapshot(next);
    }

    /// Broadcasts a hot-reload lifecycle status transition (`ready`, `rebuilding`, `reloaded`).
    pub fn notify_reload_status(&self, state_label: impl Into<String>, message: impl Into<String>) {
        if let Ok(mut guard) = self.state.snapshot.lock() {
            guard.reload_state = state_label.into();
            guard.reload_message = message.into();
            guard.timestamp_ms = snapshot::now_epoch_ms();
        }
        self.state.bump_revision();
    }

    /// Updates the advertised `ironside-dev://` QR preview URI displayed in the Web UI header.
    pub fn set_preview_uri(&self, uri: Option<String>) {
        if let Ok(mut guard) = self.state.snapshot.lock() {
            guard.preview_uri = uri;
        }
        self.state.bump_revision();
    }

    /// Stops the server and joins its accept thread.
    pub fn stop(&mut self) {
        self.state.shutdown.store(true, Ordering::SeqCst);
        if let Some(handle) = self.accept_thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for DevToolsWebServer {
    fn drop(&mut self) {
        self.stop();
    }
}
