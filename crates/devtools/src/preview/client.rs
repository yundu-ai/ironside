//! Reference TCP `PreviewClient` with 1-slot frame coalescing, out-of-order drop,
//! high-frequency input coalescing, `.native()` cursor echo suppression, and LRU asset caching.

use std::collections::HashMap;
use std::fmt;
use std::net::TcpStream;
use std::time::Duration;

use ironside_core::scene::RenderScene;

use super::asset_cache::{AssetPayload, PreviewAssetKey, PreviewAssetLru};
use super::protocol::{
    PREVIEW_PROTOCOL_VERSION, PreviewClientCapabilities, PreviewClientDebugEvent, PreviewClientMsg,
    PreviewEncoding, PreviewErrorCode, PreviewHostMsg, PreviewInputEvent, PreviewNativeControlItem,
    PreviewPointerKind, ViewportMetrics, read_frame, write_frame,
};

/// Connection options for [`PreviewClient`].
#[derive(Debug, Clone)]
pub struct PreviewClientConfig {
    pub addr: String,
    pub token: String,
    pub viewport: ViewportMetrics,
    pub asset_cache_capacity: usize,
}

/// Structured Fail-Loud handshake error carrying protocol error code and UI-ready diagnostic text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewHandshakeError {
    pub code: Option<PreviewErrorCode>,
    pub message: String,
}

impl PreviewHandshakeError {
    pub const fn code(&self) -> Option<PreviewErrorCode> {
        self.code
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    /// Formats a clear diagnostic banner suitable for rendering in mobile/desktop error UI.
    pub fn user_facing_message(&self) -> String {
        match self.code {
            Some(PreviewErrorCode::RendererCapabilityMissing) => format!(
                "Live Preview unavailable ({}): {} — rebuild client with `preview-client` renderer enabled.",
                PreviewErrorCode::RendererCapabilityMissing,
                self.message
            ),
            Some(PreviewErrorCode::ExperimentalPlatformDisabled) => format!(
                "Live Preview gated ({}): {}",
                PreviewErrorCode::ExperimentalPlatformDisabled,
                self.message
            ),
            Some(code) => format!("Live Preview handshake rejected ({code}): {}", self.message),
            None => format!("Live Preview connection failed: {}", self.message),
        }
    }
}

impl fmt::Display for PreviewHandshakeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.code {
            Some(code) => write!(f, "preview handshake rejected ({code:?}): {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for PreviewHandshakeError {}

/// Latest coalesced scene frame ready for rendering on the mobile client.
#[derive(Debug, Clone, PartialEq)]
pub struct CoalescedPreviewFrame {
    pub frame_seq: u64,
    pub kernel_revision: u64,
    pub scene: RenderScene,
    pub native_controls: Vec<PreviewNativeControlItem>,
    pub required_assets: Vec<PreviewAssetKey>,
    pub vector_refs: Vec<(usize, u64)>,
}

/// Echo-suppression guard preventing RTT-induced cursor jumps during local `.native()` edits.
#[derive(Debug, Default)]
pub struct NativeControlSyncGuard {
    local_edit_revisions: HashMap<u64, u64>,
    applied_revisions: HashMap<u64, u64>,
}

impl NativeControlSyncGuard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records that the user locally edited `widget_id` while at host revision `base_revision`.
    pub fn record_local_edit(&mut self, widget_id: u64, base_revision: u64) {
        let entry = self.local_edit_revisions.entry(widget_id).or_insert(0);
        if base_revision >= *entry {
            *entry = base_revision;
        }
    }

    /// Returns `true` if `item` should be applied to the OS native control, or `false` if it
    /// is a stale echo of an in-flight local edit.
    pub fn should_apply(&mut self, item: &PreviewNativeControlItem) -> bool {
        let rev = item.sync_revision();
        if let Some(&local_rev) = self.local_edit_revisions.get(&item.id)
            && rev <= local_rev
        {
            return false;
        }
        if let Some(&applied) = self.applied_revisions.get(&item.id)
            && rev < applied
        {
            return false;
        }
        self.applied_revisions.insert(item.id, rev);
        true
    }

    /// Clears local editing lock once focus leaves `widget_id`.
    pub fn clear_local_edit(&mut self, widget_id: u64) {
        self.local_edit_revisions.remove(&widget_id);
    }
}

/// Coalesces high-frequency continuous input events (pointer moves, scroll deltas, keyboard height)
/// into a compact per-frame batch before transmission.
pub fn coalesce_input_events(events: &[PreviewInputEvent]) -> Vec<PreviewInputEvent> {
    let mut out: Vec<PreviewInputEvent> = Vec::with_capacity(events.len());
    for ev in events {
        match ev {
            PreviewInputEvent::Pointer {
                pointer_id,
                kind: PreviewPointerKind::Move,
                position,
            } => {
                if let Some(PreviewInputEvent::Pointer {
                    pointer_id: prev_id,
                    kind: PreviewPointerKind::Move,
                    position: prev_pos,
                }) = out.last_mut()
                    && prev_id == pointer_id
                {
                    *prev_pos = *position;
                    continue;
                }
                out.push(ev.clone());
            }
            PreviewInputEvent::Scroll {
                position,
                delta_x,
                delta_y,
            } => {
                if let Some(PreviewInputEvent::Scroll {
                    position: prev_pos,
                    delta_x: prev_dx,
                    delta_y: prev_dy,
                }) = out.last_mut()
                {
                    *prev_pos = *position;
                    *prev_dx += *delta_x;
                    *prev_dy += *delta_y;
                    continue;
                }
                out.push(ev.clone());
            }
            PreviewInputEvent::KeyboardHeight { height } => {
                if let Some(PreviewInputEvent::KeyboardHeight {
                    height: prev_height,
                }) = out.last_mut()
                {
                    *prev_height = *height;
                    continue;
                }
                out.push(ev.clone());
            }
            _ => out.push(ev.clone()),
        }
    }
    out
}

/// Reference preview client speaking the ADR-0042 wire protocol over TCP.
pub struct PreviewClient {
    stream: TcpStream,
    encoding: PreviewEncoding,
    session_id: u64,
    last_frame_seq: u64,
    latest_frame: Option<CoalescedPreviewFrame>,
    rebuilding_reason: Option<String>,
    asset_cache: PreviewAssetLru,
    asset_fetch_count: usize,
    sync_guard: NativeControlSyncGuard,
}

impl PreviewClient {
    /// Connects to a `PreviewServer` declaring a verified `preview-client` remote `RenderScene`
    /// renderer and performs the versioned Token + capability handshake.
    pub fn connect(config: PreviewClientConfig) -> Result<Self, String> {
        Self::connect_with_capabilities(config, PreviewClientCapabilities::remote_scene_enabled())
            .map_err(|err| err.to_string())
    }

    /// Connects to a `PreviewServer` with explicit [`PreviewClientCapabilities`], returning a
    /// structured [`PreviewHandshakeError`] suitable for client error banners on rejection.
    pub fn connect_with_capabilities(
        config: PreviewClientConfig,
        capabilities: PreviewClientCapabilities,
    ) -> Result<Self, PreviewHandshakeError> {
        let mut stream = TcpStream::connect(&config.addr).map_err(|e| PreviewHandshakeError {
            code: None,
            message: format!("failed to connect to preview relay {}: {e}", config.addr),
        })?;
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));

        let hello = PreviewClientMsg::Hello {
            protocol_version: PREVIEW_PROTOCOL_VERSION,
            supported_encodings: vec![PreviewEncoding::Json],
            token: config.token,
            viewport: config.viewport,
            supports_remote_scene: capabilities.remote_scene_renderer,
            capabilities,
        };
        write_frame(&mut stream, &hello, PreviewEncoding::Json).map_err(|message| {
            PreviewHandshakeError {
                code: None,
                message,
            }
        })?;

        let (reply, _) =
            read_frame::<_, PreviewHostMsg>(&mut stream).map_err(|e| PreviewHandshakeError {
                code: None,
                message: format!("failed to read HelloAck: {e}"),
            })?;
        match reply {
            PreviewHostMsg::HelloAck {
                protocol_version,
                encoding,
                session_id,
            } if protocol_version == PREVIEW_PROTOCOL_VERSION => Ok(Self {
                stream,
                encoding,
                session_id,
                last_frame_seq: 0,
                latest_frame: None,
                rebuilding_reason: None,
                asset_cache: PreviewAssetLru::new(config.asset_cache_capacity.max(16)),
                asset_fetch_count: 0,
                sync_guard: NativeControlSyncGuard::new(),
            }),
            PreviewHostMsg::Error { code, message } => Err(PreviewHandshakeError {
                code: Some(code),
                message,
            }),
            other => Err(PreviewHandshakeError {
                code: None,
                message: format!("unexpected handshake reply: {other:?}"),
            }),
        }
    }

    pub fn session_id(&self) -> u64 {
        self.session_id
    }

    pub fn encoding(&self) -> PreviewEncoding {
        self.encoding
    }

    pub fn rebuilding_reason(&self) -> Option<&str> {
        self.rebuilding_reason.as_deref()
    }

    pub fn asset_fetch_count(&self) -> usize {
        self.asset_fetch_count
    }

    pub fn asset_cache(&self) -> &PreviewAssetLru {
        &self.asset_cache
    }

    pub fn sync_guard_mut(&mut self) -> &mut NativeControlSyncGuard {
        &mut self.sync_guard
    }

    /// Sends updated device viewport metrics to the host.
    pub fn send_viewport(&mut self, viewport: ViewportMetrics) -> Result<(), String> {
        write_frame(
            &mut self.stream,
            &PreviewClientMsg::ViewportChanged { viewport },
            self.encoding,
        )?;
        Ok(())
    }

    /// Coalesces and sends an input event batch to the host.
    pub fn send_inputs(&mut self, events: &[PreviewInputEvent]) -> Result<usize, String> {
        let coalesced = coalesce_input_events(events);
        let count = coalesced.len();
        write_frame(
            &mut self.stream,
            &PreviewClientMsg::InputBatch { events: coalesced },
            self.encoding,
        )?;
        Ok(count)
    }

    /// Sends a heartbeat ping to the host.
    pub fn send_ping(&mut self, nonce: u64) -> Result<(), String> {
        write_frame(
            &mut self.stream,
            &PreviewClientMsg::Ping { nonce },
            self.encoding,
        )?;
        Ok(())
    }

    /// Requests a cold state reset on the host (clears Action Log replay snapshot).
    pub fn send_reset_state(&mut self) -> Result<(), String> {
        write_frame(
            &mut self.stream,
            &PreviewClientMsg::ResetState,
            self.encoding,
        )?;
        Ok(())
    }

    /// Sends client-side GPU/frame debug diagnostics to the host Inspector sink.
    pub fn send_debug_events(
        &mut self,
        events: Vec<PreviewClientDebugEvent>,
    ) -> Result<(), String> {
        write_frame(
            &mut self.stream,
            &PreviewClientMsg::DebugEvents { events },
            self.encoding,
        )?;
        Ok(())
    }

    /// Reads one host message and updates internal 1-slot frame/asset/rebuilding state.
    pub fn recv_next(&mut self) -> Result<PreviewHostMsg, String> {
        let (msg, _) = read_frame::<_, PreviewHostMsg>(&mut self.stream)
            .map_err(|e| format!("failed to read host message: {e}"))?;
        self.apply_host_msg(&msg)?;
        Ok(msg)
    }

    /// Drains all currently buffered host messages (non-blocking) and returns the latest
    /// coalesced 1-slot frame if any new frame arrived.
    pub fn drain_latest_frame(&mut self) -> Result<Option<CoalescedPreviewFrame>, String> {
        let prev_timeout = self.stream.read_timeout().ok().flatten();
        let _ = self
            .stream
            .set_read_timeout(Some(Duration::from_millis(20)));
        loop {
            match read_frame::<_, PreviewHostMsg>(&mut self.stream) {
                Ok((msg, _)) => self.apply_host_msg(&msg)?,
                Err(err)
                    if matches!(
                        err.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    break;
                }
                Err(err) => {
                    let _ = self.stream.set_read_timeout(prev_timeout);
                    return Err(format!("preview stream error: {err}"));
                }
            }
        }
        let _ = self.stream.set_read_timeout(prev_timeout);
        Ok(self.latest_frame.take())
    }

    /// Applies an incoming host message (exposed for deterministic out-of-order/1-slot tests).
    pub fn apply_host_msg(&mut self, msg: &PreviewHostMsg) -> Result<(), String> {
        match msg {
            PreviewHostMsg::Frame {
                frame_seq,
                kernel_revision,
                scene,
                native_controls,
                required_assets,
                vector_refs,
            } => {
                if *frame_seq <= self.last_frame_seq {
                    return Ok(());
                }
                self.last_frame_seq = *frame_seq;
                self.rebuilding_reason = None;
                let filtered_controls: Vec<PreviewNativeControlItem> = native_controls
                    .iter()
                    .filter(|item| self.sync_guard.should_apply(item))
                    .cloned()
                    .collect();
                let missing: Vec<PreviewAssetKey> = required_assets
                    .iter()
                    .copied()
                    .filter(|k| !self.asset_cache.contains(k))
                    .collect();
                for key in missing {
                    self.asset_fetch_count += 1;
                    write_frame(
                        &mut self.stream,
                        &PreviewClientMsg::RequestAsset { key },
                        self.encoding,
                    )?;
                }
                let mut hydrated_scene = (**scene).clone();
                let _ = self
                    .asset_cache
                    .hydrate_scene_vectors(&mut hydrated_scene, vector_refs);
                self.latest_frame = Some(CoalescedPreviewFrame {
                    frame_seq: *frame_seq,
                    kernel_revision: *kernel_revision,
                    scene: hydrated_scene,
                    native_controls: filtered_controls,
                    required_assets: required_assets.clone(),
                    vector_refs: vector_refs.clone(),
                });
            }
            PreviewHostMsg::AssetData { key, payload } => {
                self.asset_cache.insert(*key, payload.clone());
                if let Some(frame) = self.latest_frame.as_mut()
                    && !frame.vector_refs.is_empty()
                {
                    let _ = self
                        .asset_cache
                        .hydrate_scene_vectors(&mut frame.scene, &frame.vector_refs);
                }
            }
            PreviewHostMsg::Rebuilding { reason } => {
                self.rebuilding_reason = Some(reason.clone());
            }
            PreviewHostMsg::Ping { nonce } => {
                write_frame(
                    &mut self.stream,
                    &PreviewClientMsg::Pong { nonce: *nonce },
                    self.encoding,
                )?;
            }
            PreviewHostMsg::Error {
                code: PreviewErrorCode::AssetNotFound,
                ..
            }
            | PreviewHostMsg::HelloAck { .. }
            | PreviewHostMsg::Pong { .. } => {}
            PreviewHostMsg::Error { code, message } => {
                return Err(format!("preview host error ({code:?}): {message}"));
            }
        }
        Ok(())
    }

    pub fn take_latest_frame(&mut self) -> Option<CoalescedPreviewFrame> {
        self.latest_frame.take()
    }

    pub fn cached_asset(&mut self, key: &PreviewAssetKey) -> Option<&AssetPayload> {
        self.asset_cache.get(key)
    }
}
