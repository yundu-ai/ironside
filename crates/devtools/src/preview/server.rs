//! Multi-client LAN TCP `PreviewServer` with ephemeral Token authentication,
//! asset serving, reload status broadcast, and Inspector debug event ingestion (ADR-0042).

use std::collections::{HashMap, VecDeque};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ironside_core::scene::{ImageId, RenderScene};
#[cfg(debug_assertions)]
use ironside_debug::{DebugEventKind, DebugLayer};
use ironside_debug::{debug_counter, debug_span};

use super::asset_cache::PreviewAssetRegistry;
use super::protocol::{
    PreviewEncoding, PreviewErrorCode, PreviewHostMsg, PreviewInputEvent, PreviewNativeControlItem,
    PreviewUri, ViewportMetrics, write_frame,
};
use super::session::{SharedServerState, handle_client_connection};
use super::{generate_session_token, validate_session_token};
use crate::trace::TraceRecord;

/// Default handshake timeout before rejecting an unauthenticated socket.
pub const DEFAULT_HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// Default periodic heartbeat ping interval.
pub const DEFAULT_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(5);
/// Default idle read timeout before evicting a half-open connection.
pub const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(15);

/// Configuration for [`PreviewServer`].
#[derive(Debug, Clone)]
pub struct PreviewServerConfig {
    pub bind_addr: String,
    pub advertise_host: String,
    pub token: Option<String>,
    /// When true, enforces loopback-only binding (`127.0.0.1` / `::1`) for USB forwarding.
    pub usb_only: bool,
    /// Explicitly permits wildcard binding (`0.0.0.0` / `::`). Disabled by default.
    pub allow_wildcard_bind: bool,
    /// Explicitly permits experimental platforms (`android`, `harmonyos`) that also declare
    /// `supports_remote_scene = true` (ADR-0053). Disabled by default.
    pub allow_experimental_platforms: bool,
    pub hello_timeout: Duration,
    pub heartbeat_interval: Duration,
    pub idle_timeout: Duration,
}

impl Default for PreviewServerConfig {
    fn default() -> Self {
        Self {
            bind_addr: "127.0.0.1:0".to_string(),
            advertise_host: "127.0.0.1".to_string(),
            token: None,
            usb_only: false,
            allow_wildcard_bind: false,
            allow_experimental_platforms: false,
            hello_timeout: DEFAULT_HELLO_TIMEOUT,
            heartbeat_interval: DEFAULT_HEARTBEAT_INTERVAL,
            idle_timeout: DEFAULT_IDLE_TIMEOUT,
        }
    }
}

/// Events emitted by connected preview clients toward the host application.
#[derive(Debug, Clone, PartialEq)]
pub enum PreviewClientEvent {
    Connected {
        session_id: u64,
        viewport: ViewportMetrics,
    },
    ViewportChanged {
        session_id: u64,
        viewport: ViewportMetrics,
    },
    InputBatch {
        session_id: u64,
        events: Vec<PreviewInputEvent>,
    },
    ResetRequested {
        session_id: u64,
    },
    Disconnected {
        session_id: u64,
    },
}

/// Long-lived multi-client TCP server streaming `RenderScene` frames to mobile preview shells.
pub struct PreviewServer {
    local_addr: SocketAddr,
    advertise_host: String,
    state: Arc<SharedServerState>,
    accept_thread: Option<JoinHandle<()>>,
}

impl PreviewServer {
    /// Starts a new preview server with its own internal Inspector trace buffer.
    pub fn start(config: PreviewServerConfig) -> Result<Self, String> {
        Self::start_with_trace_sink(config, Arc::new(Mutex::new(VecDeque::new())))
    }

    /// Starts a new preview server attached to a shared `Inspector` trace buffer so client
    /// diagnostics are immediately visible via Inspector/MCP queries.
    pub fn start_with_trace_sink(
        config: PreviewServerConfig,
        inspector_trace: Arc<Mutex<VecDeque<TraceRecord>>>,
    ) -> Result<Self, String> {
        let parsed_bind: SocketAddr = config
            .bind_addr
            .parse()
            .map_err(|e| format!("invalid preview bind address {}: {e}", config.bind_addr))?;
        if config.usb_only && !parsed_bind.ip().is_loopback() {
            return Err(format!(
                "--usb mode requires loopback bind address, got {}",
                parsed_bind.ip()
            ));
        }
        if parsed_bind.ip().is_unspecified() && !config.allow_wildcard_bind {
            return Err(format!(
                "wildcard bind address {} is disabled by default; bind a specific LAN interface IP or enable allow_wildcard_bind",
                parsed_bind.ip()
            ));
        }

        let token = config.token.unwrap_or_else(generate_session_token);
        validate_session_token(&token)?;

        let listener = TcpListener::bind(parsed_bind)
            .map_err(|e| format!("failed to bind preview server on {parsed_bind}: {e}"))?;
        let local_addr = listener
            .local_addr()
            .map_err(|e| format!("failed to read preview server addr: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("failed to configure nonblocking listener: {e}"))?;

        let state = Arc::new(SharedServerState {
            token,
            allow_experimental_platforms: config.allow_experimental_platforms,
            next_session_id: AtomicU64::new(1),
            next_frame_seq: AtomicU64::new(1),
            rejected_handshakes: AtomicU64::new(0),
            last_rejection: Mutex::new(None),
            clients: Mutex::new(HashMap::new()),
            events: Mutex::new(VecDeque::new()),
            assets: Mutex::new(PreviewAssetRegistry::new()),
            inspector_trace,
            hello_timeout: config.hello_timeout,
            heartbeat_interval: config.heartbeat_interval,
            idle_timeout: config.idle_timeout,
            last_tx_instant: Mutex::new(None),
            stop: AtomicBool::new(false),
        });

        let accept_state = Arc::clone(&state);
        let accept_thread = std::thread::spawn(move || {
            while !accept_state.stop.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _peer)) => {
                        let worker_state = Arc::clone(&accept_state);
                        std::thread::spawn(move || handle_client_connection(stream, worker_state));
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            local_addr,
            advertise_host: config.advertise_host,
            state,
            accept_thread: Some(accept_thread),
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn token(&self) -> &str {
        &self.state.token
    }

    pub fn connection_uri(&self) -> PreviewUri {
        PreviewUri::new(
            self.advertise_host.clone(),
            self.local_addr.port(),
            self.state.token.clone(),
        )
    }

    pub fn connected_client_count(&self) -> usize {
        self.state.clients.lock().map(|c| c.len()).unwrap_or(0)
    }

    /// Returns how many incoming connections were rejected at handshake time.
    pub fn rejected_handshake_count(&self) -> u64 {
        self.state.rejected_handshakes.load(Ordering::SeqCst)
    }

    /// Returns the most recent handshake rejection `(code, message)`, if any.
    pub fn last_rejection(&self) -> Option<(PreviewErrorCode, String)> {
        self.state
            .last_rejection
            .lock()
            .ok()
            .and_then(|g| g.clone())
    }

    /// Returns whether experimental platforms (`android`, `harmonyos`) are permitted on this server.
    pub fn allow_experimental_platforms(&self) -> bool {
        self.state.allow_experimental_platforms
    }

    /// Returns the most recently reported viewport of any connected client.
    pub fn primary_viewport(&self) -> Option<ViewportMetrics> {
        self.state
            .clients
            .lock()
            .ok()
            .and_then(|c| c.values().next().map(|h| h.viewport.clone()))
    }

    /// Registers an image asset for deduplicated on-demand delivery.
    pub fn register_image(&self, id: ImageId, width: u32, height: u32, rgba: &[u8]) {
        if let Ok(mut reg) = self.state.assets.lock() {
            let _ = reg.register_image(id, width, height, rgba);
        }
    }

    /// Broadcasts a rendered scene frame and `.native()` control snapshot to all connected clients.
    /// Inline `VectorGraphic` primitives are stripped to content-hash references before encoding.
    /// Returns `(frame_seq, delivered_client_count)`.
    pub fn broadcast_frame(
        &self,
        kernel_revision: u64,
        scene: &RenderScene,
        native_controls: &[PreviewNativeControlItem],
    ) -> (u64, usize) {
        let _span = debug_span!(
            DebugLayer::Platform,
            DebugEventKind::Span,
            "preview.broadcast_frame",
            "broadcasting preview RenderScene"
        );
        let started = Instant::now();
        let (frame_seq, msg) = self.build_stripped_frame(kernel_revision, scene, native_controls);
        let (delivered, bytes) = self.broadcast_msg(&msg);
        self.record_tx_telemetry(started, bytes);
        (frame_seq, delivered)
    }

    /// Sends a tailored scene frame to a single connected preview client session (for multi-viewport
    /// heterogeneous sessions sharing one `AgentKernel`). Returns `Some((frame_seq, bytes))` on delivery.
    pub fn send_frame_to_session(
        &self,
        session_id: u64,
        kernel_revision: u64,
        scene: &RenderScene,
        native_controls: &[PreviewNativeControlItem],
    ) -> Option<(u64, usize)> {
        let _span = debug_span!(
            DebugLayer::Platform,
            DebugEventKind::Span,
            "preview.send_frame",
            "sending per-session preview RenderScene"
        );
        let started = Instant::now();
        let target = self.state.clients.lock().ok().and_then(|clients| {
            clients
                .get(&session_id)
                .map(|h| (Arc::clone(&h.writer), h.encoding))
        })?;
        let (frame_seq, msg) = self.build_stripped_frame(kernel_revision, scene, native_controls);
        let written = target
            .0
            .lock()
            .ok()
            .and_then(|mut stream| write_frame(&mut *stream, &msg, target.1).ok());
        match written {
            Some(bytes) => {
                self.record_tx_telemetry(started, bytes);
                Some((frame_seq, bytes))
            }
            None => {
                if let Ok(mut clients) = self.state.clients.lock() {
                    clients.remove(&session_id);
                }
                None
            }
        }
    }

    fn build_stripped_frame(
        &self,
        kernel_revision: u64,
        scene: &RenderScene,
        native_controls: &[PreviewNativeControlItem],
    ) -> (u64, PreviewHostMsg) {
        let frame_seq = self.state.next_frame_seq.fetch_add(1, Ordering::SeqCst);
        let (stripped_scene, required_assets, vector_refs) = self
            .state
            .assets
            .lock()
            .map(|mut reg| reg.strip_scene_assets(scene))
            .unwrap_or_else(|_| (scene.clone(), Vec::new(), Vec::new()));

        let msg = PreviewHostMsg::Frame {
            frame_seq,
            kernel_revision,
            scene: Box::new(stripped_scene),
            native_controls: native_controls.to_vec(),
            required_assets,
            vector_refs,
        };
        (frame_seq, msg)
    }

    fn record_tx_telemetry(&self, started: Instant, bytes: usize) {
        let _ = (started, bytes);
        #[cfg(debug_assertions)]
        {
            let elapsed_us = started.elapsed().as_micros() as f64;
            debug_counter!(DebugLayer::Platform, "preview.serialize_us", elapsed_us);
            debug_counter!(DebugLayer::Platform, "preview.frame_bytes", bytes as f64);
        }
        if let Ok(mut last) = self.state.last_tx_instant.lock() {
            let now = Instant::now();
            if let Some(prev) = *last {
                let dt = now.saturating_duration_since(prev).as_secs_f64();
                if dt > 1e-6 {
                    debug_counter!(DebugLayer::Platform, "preview.tx_fps", 1.0 / dt);
                }
            }
            *last = Some(now);
        }
    }

    /// Notifies all connected clients that the host app is rebuilding while keeping TCP alive.
    pub fn broadcast_rebuilding(&self, reason: impl Into<String>) -> usize {
        let msg = PreviewHostMsg::Rebuilding {
            reason: reason.into(),
        };
        self.broadcast_msg(&msg).0
    }

    /// Drains pending client lifecycle and input events.
    pub fn drain_events(&self) -> Vec<PreviewClientEvent> {
        self.state
            .events
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default()
    }

    /// Returns a snapshot of client-forwarded debug trace records ingested into the Inspector sink.
    pub fn inspector_records(&self) -> Vec<TraceRecord> {
        self.state
            .inspector_trace
            .lock()
            .map(|q| q.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Stops the server and closes all active sessions.
    pub fn stop(&mut self) {
        self.state.stop.store(true, Ordering::SeqCst);
        if let Ok(mut clients) = self.state.clients.lock() {
            for (_, client) in clients.drain() {
                if let Ok(stream) = client.writer.lock() {
                    let _ = stream.shutdown(std::net::Shutdown::Both);
                }
            }
        }
        if let Some(handle) = self.accept_thread.take() {
            let _ = handle.join();
        }
    }

    fn broadcast_msg(&self, msg: &PreviewHostMsg) -> (usize, usize) {
        let snapshot: Vec<(u64, Arc<Mutex<TcpStream>>, PreviewEncoding)> = self
            .state
            .clients
            .lock()
            .map(|clients| {
                clients
                    .iter()
                    .map(|(&id, h)| (id, Arc::clone(&h.writer), h.encoding))
                    .collect()
            })
            .unwrap_or_default();

        let mut delivered = 0usize;
        let mut last_bytes = 0usize;
        let mut dead = Vec::new();
        for (id, writer, encoding) in snapshot {
            let ok = writer
                .lock()
                .ok()
                .and_then(|mut stream| write_frame(&mut *stream, msg, encoding).ok());
            match ok {
                Some(n) => {
                    delivered += 1;
                    last_bytes = n;
                }
                None => dead.push(id),
            }
        }
        if !dead.is_empty()
            && let Ok(mut clients) = self.state.clients.lock()
        {
            for id in dead {
                clients.remove(&id);
            }
        }
        (delivered, last_bytes)
    }
}

impl Drop for PreviewServer {
    fn drop(&mut self) {
        self.stop();
    }
}
