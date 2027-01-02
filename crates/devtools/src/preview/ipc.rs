//! Full-duplex loopback TCP IPC between the long-lived `Preview Relay` (`is dev --qr`)
//! and the active child app process (ADR-0042 / Ticket 03).
//!
//! Reuses the versioned length-prefixed frame codec from [`super::protocol`] so macOS,
//! Linux, and Windows share identical bidirectional async framing without platform-specific
//! named-pipe quirks.

use std::collections::{HashMap, VecDeque};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ironside_core::scene::RenderScene;
use serde::{Deserialize, Serialize};

use super::generate_session_token;
use super::protocol::{
    PreviewEncoding, PreviewInputEvent, PreviewNativeControlItem, ViewportMetrics, read_frame,
    write_frame,
};
use super::server::PreviewClientEvent;

/// Environment variable injected into the child app carrying the loopback IPC address.
pub const ENV_PREVIEW_IPC_ADDR: &str = "IRONSIDE_PREVIEW_IPC_ADDR";
/// Environment variable injected into the child app carrying the ephemeral 128-bit IPC secret.
pub const ENV_PREVIEW_IPC_SECRET: &str = "IRONSIDE_PREVIEW_IPC_SECRET";

/// Messages sent from the long-lived `Preview Relay` to the active child app process.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RelayToAppMsg {
    AuthAck,
    SessionConnected {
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
    SessionDisconnected {
        session_id: u64,
    },
    /// Triggers Level 1 sub-50ms asset/theme-token hot reload without restarting the child app.
    ReloadAssets {
        paths: Vec<String>,
    },
    /// Triggers a cold state reset (clearing Action Log replay snapshot and rebuilding frame).
    ResetState,
    /// Forwards an Agent Kernel MCP / JSON-RPC request from the stable `DiscoveryRegistry` endpoint.
    KernelRpcRequest {
        request_id: u64,
        request_json: String,
    },
    Shutdown,
}

impl RelayToAppMsg {
    /// Converts a [`PreviewClientEvent`] emitted by [`super::PreviewServer`] into its
    /// corresponding loopback IPC message for the child business app process.
    pub fn from_client_event(event: PreviewClientEvent) -> Self {
        match event {
            PreviewClientEvent::Connected {
                session_id,
                viewport,
            } => Self::SessionConnected {
                session_id,
                viewport,
            },
            PreviewClientEvent::ViewportChanged {
                session_id,
                viewport,
            } => Self::ViewportChanged {
                session_id,
                viewport,
            },
            PreviewClientEvent::InputBatch { session_id, events } => {
                Self::InputBatch { session_id, events }
            }
            PreviewClientEvent::ResetRequested { .. } => Self::ResetState,
            PreviewClientEvent::Disconnected { session_id } => {
                Self::SessionDisconnected { session_id }
            }
        }
    }
}

/// Messages sent from the active child app process to the long-lived `Preview Relay`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AppToRelayMsg {
    Auth {
        secret: String,
    },
    RegisterImage {
        id: u64,
        width: u32,
        height: u32,
        rgba_base64: String,
    },
    SessionFrame {
        session_id: u64,
        kernel_revision: u64,
        scene: Box<RenderScene>,
        native_controls: Vec<PreviewNativeControlItem>,
    },
    KernelRpcResponse {
        request_id: u64,
        response_json: String,
    },
}

struct PendingRpc {
    response: Mutex<Option<String>>,
    cvar: Condvar,
}

struct SharedIpcState {
    secret: String,
    active_writer: Mutex<Option<Arc<Mutex<TcpStream>>>>,
    attach_generation: AtomicU64,
    inbound: Mutex<VecDeque<AppToRelayMsg>>,
    pending_rpcs: Mutex<HashMap<u64, Arc<PendingRpc>>>,
    next_rpc_id: AtomicU64,
    stop: AtomicBool,
}

/// Long-lived loopback TCP IPC host owned by `Preview Relay`.
///
/// Survives child app rebuilds and restarts while seamlessly re-attaching each new child process.
pub struct PreviewIpcHost {
    local_addr: SocketAddr,
    state: Arc<SharedIpcState>,
    accept_thread: Option<JoinHandle<()>>,
}

impl PreviewIpcHost {
    /// Binds an ephemeral loopback TCP listener (`127.0.0.1:0`) with a fresh 128-bit secret.
    pub fn start() -> Result<Self, String> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("failed to bind preview IPC host: {e}"))?;
        let local_addr = listener
            .local_addr()
            .map_err(|e| format!("failed to read preview IPC local addr: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("failed to set preview IPC nonblocking: {e}"))?;

        let state = Arc::new(SharedIpcState {
            secret: generate_session_token(),
            active_writer: Mutex::new(None),
            attach_generation: AtomicU64::new(0),
            inbound: Mutex::new(VecDeque::new()),
            pending_rpcs: Mutex::new(HashMap::new()),
            next_rpc_id: AtomicU64::new(1),
            stop: AtomicBool::new(false),
        });

        let accept_state = Arc::clone(&state);
        let accept_thread = std::thread::spawn(move || {
            while !accept_state.stop.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let conn_state = Arc::clone(&accept_state);
                        std::thread::spawn(move || handle_app_connection(stream, conn_state));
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
            state,
            accept_thread: Some(accept_thread),
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn secret(&self) -> &str {
        &self.state.secret
    }

    /// Returns environment variables to inject into the spawned child business process.
    pub fn child_env(&self) -> Vec<(String, String)> {
        vec![
            (
                ENV_PREVIEW_IPC_ADDR.to_string(),
                self.local_addr.to_string(),
            ),
            (
                ENV_PREVIEW_IPC_SECRET.to_string(),
                self.state.secret.clone(),
            ),
        ]
    }

    /// Returns `true` when a child app process is currently authenticated and attached.
    pub fn has_active_app(&self) -> bool {
        self.active_attach_generation().is_some()
    }

    /// Returns the monotonic generation counter of the currently authenticated child app process,
    /// or `None` when no child app is attached. Increments on every child attach/re-attach so
    /// relays can replay active mobile sessions to newly started child processes.
    pub fn active_attach_generation(&self) -> Option<u64> {
        let active = self.state.active_writer.lock().ok()?;
        if active.is_some() {
            let attach_gen = self.state.attach_generation.load(Ordering::SeqCst);
            (attach_gen > 0).then_some(attach_gen)
        } else {
            None
        }
    }

    /// Sends a message to the currently attached child app process.
    pub fn send_to_app(&self, msg: &RelayToAppMsg) -> Result<(), String> {
        let writer = self
            .state
            .active_writer
            .lock()
            .ok()
            .and_then(|w| w.as_ref().map(Arc::clone))
            .ok_or_else(|| "no active preview child app connected".to_string())?;
        let mut stream = writer
            .lock()
            .map_err(|_| "preview IPC writer lock poisoned".to_string())?;
        write_frame(&mut *stream, msg, PreviewEncoding::Json)?;
        Ok(())
    }

    /// Drains frames and asset registrations sent by the child app process.
    pub fn drain_inbound(&self) -> Vec<AppToRelayMsg> {
        self.state
            .inbound
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default()
    }

    /// Creates a [`crate::attach::KernelRpcForwarder`] backed by this IPC host so the stable
    /// `DiscoveryRegistry` endpoint transparently forwards Agent Kernel MCP / JSON-RPC requests
    /// to whichever child app process is currently active.
    pub fn kernel_rpc_forwarder(&self, timeout: Duration) -> crate::attach::KernelRpcForwarder {
        let state = Arc::clone(&self.state);
        Arc::new(move |request_json: &str| forward_kernel_rpc_inner(&state, request_json, timeout))
    }

    pub fn stop(&mut self) {
        self.state.stop.store(true, Ordering::SeqCst);
        if let Ok(mut w) = self.state.active_writer.lock()
            && let Some(stream_arc) = w.take()
            && let Ok(stream) = stream_arc.lock()
        {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
        if let Some(handle) = self.accept_thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for PreviewIpcHost {
    fn drop(&mut self) {
        self.stop();
    }
}

fn forward_kernel_rpc_inner(
    state: &Arc<SharedIpcState>,
    request_json: &str,
    timeout: Duration,
) -> Option<String> {
    let writer = state
        .active_writer
        .lock()
        .ok()
        .and_then(|w| w.as_ref().map(Arc::clone))?;
    let request_id = state.next_rpc_id.fetch_add(1, Ordering::SeqCst);
    let slot = Arc::new(PendingRpc {
        response: Mutex::new(None),
        cvar: Condvar::new(),
    });
    if let Ok(mut map) = state.pending_rpcs.lock() {
        map.insert(request_id, Arc::clone(&slot));
    }
    let send_ok = writer
        .lock()
        .ok()
        .and_then(|mut s| {
            write_frame(
                &mut *s,
                &RelayToAppMsg::KernelRpcRequest {
                    request_id,
                    request_json: request_json.to_string(),
                },
                PreviewEncoding::Json,
            )
            .ok()
        })
        .is_some();
    if !send_ok {
        if let Ok(mut map) = state.pending_rpcs.lock() {
            map.remove(&request_id);
        }
        return None;
    }

    let deadline = Instant::now() + timeout;
    let mut guard = slot.response.lock().ok()?;
    while guard.is_none() {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let (next_guard, _) = slot.cvar.wait_timeout(guard, deadline - now).ok()?;
        guard = next_guard;
    }
    let result = guard.take();
    if let Ok(mut map) = state.pending_rpcs.lock() {
        map.remove(&request_id);
    }
    result
}

fn handle_app_connection(mut stream: TcpStream, state: Arc<SharedIpcState>) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    let _ = stream.set_nodelay(true);
    let Ok(writer_stream) = stream.try_clone() else {
        return;
    };
    let writer = Arc::new(Mutex::new(writer_stream));

    let deadline = Instant::now() + Duration::from_secs(3);
    let mut authed = false;
    while Instant::now() < deadline && !state.stop.load(Ordering::SeqCst) {
        match read_frame::<_, AppToRelayMsg>(&mut stream) {
            Ok((AppToRelayMsg::Auth { secret }, _)) => {
                if secret == state.secret {
                    authed = true;
                }
                break;
            }
            Ok(_) => break,
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(_) => break,
        }
    }
    if !authed {
        return;
    }
    if let Ok(mut w) = writer.lock()
        && write_frame(&mut *w, &RelayToAppMsg::AuthAck, PreviewEncoding::Json).is_err()
    {
        return;
    }

    if let Ok(mut active) = state.active_writer.lock() {
        *active = Some(Arc::clone(&writer));
        state.attach_generation.fetch_add(1, Ordering::SeqCst);
    }

    while !state.stop.load(Ordering::SeqCst) {
        match read_frame::<_, AppToRelayMsg>(&mut stream) {
            Ok((
                AppToRelayMsg::KernelRpcResponse {
                    request_id,
                    response_json,
                },
                _,
            )) => {
                let slot = state
                    .pending_rpcs
                    .lock()
                    .ok()
                    .and_then(|mut map| map.remove(&request_id));
                if let Some(slot) = slot
                    && let Ok(mut resp) = slot.response.lock()
                {
                    *resp = Some(response_json);
                    slot.cvar.notify_all();
                }
            }
            Ok((msg, _)) => {
                if let Ok(mut q) = state.inbound.lock() {
                    q.push_back(msg);
                }
            }
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(_) => break,
        }
    }

    if let Ok(mut active) = state.active_writer.lock()
        && active.as_ref().is_some_and(|w| Arc::ptr_eq(w, &writer))
    {
        *active = None;
    }
}

/// Child-process side loopback TCP IPC client connecting to [`PreviewIpcHost`].
pub struct PreviewIpcClient {
    stream: TcpStream,
}

impl PreviewIpcClient {
    /// Connects to `addr` and authenticates with `secret`.
    pub fn connect(addr: &str, secret: &str) -> Result<Self, String> {
        let mut stream = TcpStream::connect(addr)
            .map_err(|e| format!("failed to connect to preview IPC host {addr}: {e}"))?;
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        write_frame(
            &mut stream,
            &AppToRelayMsg::Auth {
                secret: secret.to_string(),
            },
            PreviewEncoding::Json,
        )?;
        let (reply, _) = read_frame::<_, RelayToAppMsg>(&mut stream)
            .map_err(|e| format!("failed to read IPC AuthAck: {e}"))?;
        match reply {
            RelayToAppMsg::AuthAck => Ok(Self { stream }),
            other => Err(format!("unexpected IPC auth reply: {other:?}")),
        }
    }

    /// Connects automatically when `IRONSIDE_PREVIEW_IPC_ADDR` and `IRONSIDE_PREVIEW_IPC_SECRET`
    /// are present in the child process environment.
    pub fn from_env() -> Result<Option<Self>, String> {
        let Ok(addr) = std::env::var(ENV_PREVIEW_IPC_ADDR) else {
            return Ok(None);
        };
        let secret = std::env::var(ENV_PREVIEW_IPC_SECRET).map_err(|_| {
            format!("{ENV_PREVIEW_IPC_SECRET} missing when {ENV_PREVIEW_IPC_ADDR} is set")
        })?;
        Self::connect(&addr, &secret).map(Some)
    }

    pub fn send(&mut self, msg: &AppToRelayMsg) -> Result<(), String> {
        write_frame(&mut self.stream, msg, PreviewEncoding::Json)?;
        Ok(())
    }

    pub fn recv_timeout(&mut self, timeout: Duration) -> Result<Option<RelayToAppMsg>, String> {
        let _ = self.stream.set_read_timeout(Some(timeout));
        match read_frame::<_, RelayToAppMsg>(&mut self.stream) {
            Ok((msg, _)) => Ok(Some(msg)),
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                Ok(None)
            }
            Err(err) => Err(format!("preview IPC recv error: {err}")),
        }
    }
}
