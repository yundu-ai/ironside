//! Long-lived LAN `RenderScene` preview relay (`is dev --qr`) and custom native bridge
//! fallback detection (Tickets 02 & 07 / ADR-0042).

mod helpers;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use ironside_core::scene::ImageId;
#[cfg(test)]
use ironside_core::scene::RenderScene;
use ironside_devtools::attach::{DebugModeConfig, DebugModeGuard};
#[cfg(test)]
use ironside_devtools::preview::PreviewErrorCode;
#[cfg(test)]
use ironside_devtools::preview::PreviewNativeControlItem;
use ironside_devtools::preview::{
    AppToRelayMsg, PreviewClientEvent, PreviewIpcHost, PreviewServer, PreviewServerConfig,
    PreviewUri, RelayToAppMsg, ViewportMetrics, env_allow_experimental_platforms,
};

use super::qr::QrCode;
use helpers::decode_base64_simple;
pub use helpers::{
    detect_custom_native_bridges, detect_lan_ip, format_custom_bridge_fallback_notice,
    format_usb_forwarding_hints,
};

/// Configuration for starting [`PreviewRelayHandle`].
#[derive(Debug, Clone, Default)]
pub struct PreviewRelayConfig {
    pub host: Option<String>,
    pub port: u16,
    pub usb: bool,
    pub allow_wildcard_bind: bool,
    pub token: Option<String>,
    /// Optional discovery directory enabling the stable aggregated `DebugModeGuard` + MCP endpoint.
    pub discovery_dir: Option<PathBuf>,
    /// Optional application name advertised in `DiscoveryRegistry`.
    pub app_name: Option<String>,
}

/// Long-lived preview relay wrapping [`PreviewServer`], loopback [`PreviewIpcHost`], and a
/// stable [`DebugModeGuard`] so mobile shells and Inspector/MCP stay connected across rebuilds.
pub struct PreviewRelayHandle {
    server: PreviewServer,
    ipc: PreviewIpcHost,
    debug_guard: Option<DebugModeGuard>,
    uri: PreviewUri,
    qr: QrCode,
    qr_terminal: String,
    usb: bool,
    active_sessions: BTreeMap<u64, ViewportMetrics>,
    synced_attach_generation: Option<u64>,
}

impl PreviewRelayHandle {
    /// Starts the preview relay server, loopback IPC host, optional stable Discovery endpoint,
    /// generates the `ironside-dev://` URI, and encodes its QR.
    ///
    /// Experimental mobile platforms (`android`, `harmonyos`) stay gated unless
    /// `IRONSIDE_PREVIEW_ALLOW_EXPERIMENTAL_PLATFORMS=1` is set (ADR-0053).
    pub fn start(config: PreviewRelayConfig) -> Result<Self, String> {
        Self::start_with_policy(config, env_allow_experimental_platforms())
    }

    /// Starts the preview relay with an explicit experimental-platform policy override.
    pub fn start_with_policy(
        config: PreviewRelayConfig,
        allow_experimental_platforms: bool,
    ) -> Result<Self, String> {
        let advertise_host = if config.usb {
            "127.0.0.1".to_string()
        } else {
            config
                .host
                .filter(|h| !h.trim().is_empty())
                .unwrap_or_else(detect_lan_ip)
        };

        let bind_host = if config.usb {
            "127.0.0.1".to_string()
        } else if config.allow_wildcard_bind {
            "0.0.0.0".to_string()
        } else if advertise_host == "localhost" {
            "127.0.0.1".to_string()
        } else {
            advertise_host.clone()
        };
        let bind_addr = format!("{bind_host}:{}", config.port);

        let ipc = PreviewIpcHost::start()?;
        let mut debug_guard = None;
        let server_cfg = PreviewServerConfig {
            bind_addr,
            advertise_host,
            token: config.token,
            usb_only: config.usb,
            allow_wildcard_bind: config.allow_wildcard_bind,
            allow_experimental_platforms,
            ..PreviewServerConfig::default()
        };
        let server = if config.discovery_dir.is_some() || config.app_name.is_some() {
            let mut dbg_cfg = DebugModeConfig::new(
                config
                    .app_name
                    .unwrap_or_else(|| "ironside-live-preview".to_string()),
            );
            dbg_cfg.discovery_dir = config.discovery_dir;
            dbg_cfg.pretty_stderr = false;
            dbg_cfg.kernel_forwarder = Some(ipc.kernel_rpc_forwarder(Duration::from_secs(3)));
            let guard = DebugModeGuard::start(dbg_cfg)?;
            let srv = PreviewServer::start_with_trace_sink(server_cfg, guard.live_buffer())?;
            debug_guard = Some(guard);
            srv
        } else {
            PreviewServer::start(server_cfg)?
        };

        let uri = server.connection_uri();
        let qr = QrCode::encode(uri.to_uri_string().as_bytes())?;
        let qr_terminal = qr.render_terminal();

        Ok(Self {
            server,
            ipc,
            debug_guard,
            uri,
            qr,
            qr_terminal,
            usb: config.usb,
            active_sessions: BTreeMap::new(),
            synced_attach_generation: None,
        })
    }

    pub fn uri_string(&self) -> String {
        self.uri.to_uri_string()
    }

    pub fn local_port(&self) -> u16 {
        self.server.local_addr().port()
    }

    /// Environment variables injecting the loopback IPC address and secret into the child app.
    pub fn child_ipc_env(&self) -> Vec<(String, String)> {
        self.ipc.child_env()
    }

    /// Stable local `DiscoveryRegistry` endpoint aggregating Inspector + Agent Kernel MCP.
    pub fn discovery_endpoint(&self) -> Option<&str> {
        self.debug_guard.as_ref().map(DebugModeGuard::endpoint)
    }

    /// Sends a Level 1 asset/theme-token hot-reload notification to the attached child process.
    pub fn notify_asset_reload(&self, paths: Vec<String>) -> bool {
        self.ipc
            .send_to_app(&RelayToAppMsg::ReloadAssets { paths })
            .is_ok()
    }

    /// Requests the currently attached child app process to flush state and exit before restart.
    pub fn notify_shutdown(&self) -> bool {
        self.ipc.send_to_app(&RelayToAppMsg::Shutdown).is_ok()
    }

    /// Pumps one relay cycle: maintains active mobile session state across child restarts,
    /// replays `SessionConnected` whenever a new child attaches (initial delayed startup or
    /// watch-triggered rebuild/hotpatch), forwards mobile events, and streams frames back.
    pub fn pump_once(&mut self) -> usize {
        let mut forwarded = 0usize;
        let drained_events = self.server.drain_events();
        for ev in &drained_events {
            match ev {
                PreviewClientEvent::Connected {
                    session_id,
                    viewport,
                }
                | PreviewClientEvent::ViewportChanged {
                    session_id,
                    viewport,
                } => {
                    self.active_sessions.insert(*session_id, viewport.clone());
                }
                PreviewClientEvent::Disconnected { session_id } => {
                    self.active_sessions.remove(session_id);
                }
                PreviewClientEvent::InputBatch { .. }
                | PreviewClientEvent::ResetRequested { .. } => {}
            }
        }

        let active_gen = self.ipc.active_attach_generation();
        let mut replayed_sessions = false;
        match active_gen {
            None => {
                self.synced_attach_generation = None;
            }
            Some(attach_gen) if self.synced_attach_generation != Some(attach_gen) => {
                let mut all_ok = true;
                for (&session_id, viewport) in &self.active_sessions {
                    let msg = RelayToAppMsg::SessionConnected {
                        session_id,
                        viewport: viewport.clone(),
                    };
                    if self.ipc.send_to_app(&msg).is_ok() {
                        forwarded += 1;
                    } else {
                        all_ok = false;
                        break;
                    }
                }
                if all_ok {
                    self.synced_attach_generation = Some(attach_gen);
                    replayed_sessions = true;
                }
            }
            Some(_) => {}
        }

        if active_gen.is_some() && self.synced_attach_generation == active_gen {
            for ev in drained_events {
                if replayed_sessions
                    && matches!(
                        ev,
                        PreviewClientEvent::Connected { .. }
                            | PreviewClientEvent::ViewportChanged { .. }
                            | PreviewClientEvent::Disconnected { .. }
                    )
                {
                    continue;
                }
                let ipc_msg = RelayToAppMsg::from_client_event(ev);
                if self.ipc.send_to_app(&ipc_msg).is_ok() {
                    forwarded += 1;
                } else {
                    self.synced_attach_generation = None;
                    break;
                }
            }
        }

        for msg in self.ipc.drain_inbound() {
            match msg {
                AppToRelayMsg::RegisterImage {
                    id,
                    width,
                    height,
                    rgba_base64,
                } => {
                    if let Ok(rgba) = decode_base64_simple(&rgba_base64) {
                        self.server
                            .register_image(ImageId::new(id), width, height, &rgba);
                    }
                    forwarded += 1;
                }
                AppToRelayMsg::SessionFrame {
                    session_id,
                    kernel_revision,
                    scene,
                    native_controls,
                } => {
                    let _ = self.server.send_frame_to_session(
                        session_id,
                        kernel_revision,
                        &scene,
                        &native_controls,
                    );
                    forwarded += 1;
                }
                AppToRelayMsg::Auth { .. } | AppToRelayMsg::KernelRpcResponse { .. } => {}
            }
        }
        forwarded
    }

    /// Stops the preview relay server, IPC host, and discovery guard.
    pub fn stop(&mut self) {
        self.server.stop();
        self.ipc.stop();
        self.debug_guard = None;
    }

    #[cfg(test)]
    pub fn allow_experimental_platforms(&self) -> bool {
        self.server.allow_experimental_platforms()
    }

    #[cfg(test)]
    pub fn rejected_handshake_count(&self) -> u64 {
        self.server.rejected_handshake_count()
    }

    #[cfg(test)]
    pub fn last_rejection(&self) -> Option<(PreviewErrorCode, String)> {
        self.server.last_rejection()
    }

    #[cfg(test)]
    pub fn connected_client_count(&self) -> usize {
        self.server.connected_client_count()
    }

    pub fn qr_code(&self) -> &QrCode {
        &self.qr
    }

    /// Broadcasts `Rebuilding` to all connected clients while keeping TCP sockets alive
    /// across incremental Rust rebuilds.
    pub fn notify_rebuilding(&self, reason: impl Into<String>) -> usize {
        self.server.broadcast_rebuilding(reason)
    }

    /// Broadcasts a fresh `RenderScene` frame after rebuild completes.
    #[cfg(test)]
    pub fn publish_frame(
        &self,
        kernel_revision: u64,
        scene: &RenderScene,
        native_controls: &[PreviewNativeControlItem],
    ) -> (u64, usize) {
        self.server
            .broadcast_frame(kernel_revision, scene, native_controls)
    }

    /// Formats the human-readable startup banner containing the URI, QR code, and optional USB hints.
    pub fn format_banner(&self) -> String {
        let mut out = String::new();
        out.push_str("Ironside Live Preview Relay (ADR-0042 / ADR-0053 Fail-Loud)\n");
        out.push_str(&format!("  URI:  {}\n", self.uri_string()));
        out.push_str(&format!("  Port: {}\n", self.local_port()));
        if !self.server.allow_experimental_platforms() {
            out.push_str(
                "  Gate: iOS Phase 1 (Android/HarmonyOS gated as experimental; real preview-client renderer required)\n",
            );
        }
        out.push_str(&self.qr_terminal);
        if self.usb {
            out.push_str(&format_usb_forwarding_hints(self.local_port()));
        }
        out
    }
}
