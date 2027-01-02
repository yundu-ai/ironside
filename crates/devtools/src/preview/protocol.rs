//! Versioned length-prefixed wire protocol for Remote `RenderScene` live preview (ADR-0042).

use std::fmt;
use std::io::{Read, Write};

use ironside_core::geometry::Point;
use ironside_core::hardware::HardwareInputEvent;
use ironside_core::native_control::{NativeControlEventEnvelope, NativeControlSnapshot};
use ironside_core::scene::RenderScene;
use serde::{Deserialize, Serialize};

use super::asset_cache::{AssetPayload, PreviewAssetKey};

/// Two-byte magic prefix (`"IP"` for Ironside Preview).
pub const PREVIEW_FRAME_MAGIC: [u8; 2] = *b"IP";

/// Wire protocol version.
pub const PREVIEW_PROTOCOL_VERSION: u8 = 1;

/// Safety cap for a single preview frame payload (16 MiB).
pub const MAX_FRAME_PAYLOAD_BYTES: usize = 16 * 1024 * 1024;

/// Negotiated payload encoding format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewEncoding {
    #[default]
    Json = 1,
    /// Compact binary dirty-tile pixel stream (`ironside-render-embedded` COBS + CRC-32, ADR-0044).
    BinaryV1 = 2,
    /// Reserved forward-compatible compact binary `RenderScene` command stream (ADR-0044).
    SceneBinaryV1 = 3,
}

impl PreviewEncoding {
    pub const fn to_byte(self) -> u8 {
        match self {
            Self::Json => 1,
            Self::BinaryV1 => 2,
            Self::SceneBinaryV1 => 3,
        }
    }

    pub const fn from_byte(byte: u8) -> Option<Self> {
        match byte {
            1 => Some(Self::Json),
            2 => Some(Self::BinaryV1),
            3 => Some(Self::SceneBinaryV1),
            _ => None,
        }
    }
}

/// Structured protocol error codes returned before closing a rejected or invalid session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewErrorCode {
    Unauthorized,
    UnsupportedVersion,
    UnsupportedEncoding,
    MalformedFrame,
    AssetNotFound,
    /// Client did not declare a real `preview-client` remote `RenderScene` renderer (ADR-0053).
    RendererCapabilityMissing,
    /// Client platform (Android / HarmonyOS) is gated as experimental before iOS Phase 1 sign-off.
    ExperimentalPlatformDisabled,
}

impl PreviewErrorCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unauthorized => "unauthorized",
            Self::UnsupportedVersion => "unsupported_version",
            Self::UnsupportedEncoding => "unsupported_encoding",
            Self::MalformedFrame => "malformed_frame",
            Self::AssetNotFound => "asset_not_found",
            Self::RendererCapabilityMissing => "renderer_capability_missing",
            Self::ExperimentalPlatformDisabled => "experimental_platform_disabled",
        }
    }
}

impl fmt::Display for PreviewErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Explicit rendering and platform capability declaration sent in [`PreviewClientMsg::Hello`]
/// (ADR-0042 / ADR-0053 Fail-Loud handshake contract).
///
/// Defaults to all `false` on deserialization so legacy or stub clients compiled without a real
/// `preview-client` remote `RenderScene` seam are rejected loudly at handshake time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PreviewClientCapabilities {
    #[serde(default)]
    pub remote_scene_renderer: bool,
    #[serde(default)]
    pub experimental_opt_in: bool,
}

impl PreviewClientCapabilities {
    pub const fn remote_scene_enabled() -> Self {
        Self {
            remote_scene_renderer: true,
            experimental_opt_in: false,
        }
    }

    pub const fn unsupported() -> Self {
        Self {
            remote_scene_renderer: false,
            experimental_opt_in: false,
        }
    }

    pub const fn with_experimental_opt_in(mut self, enabled: bool) -> Self {
        self.experimental_opt_in = enabled;
        self
    }
}

/// Device viewport and OS visual preference metrics reported by the mobile Preview Client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ViewportMetrics {
    pub logical_width: f32,
    pub logical_height: f32,
    pub scale_factor: f32,
    /// Safe area insets in logical pixels: `[top, right, bottom, left]`.
    pub safe_area: [f32; 4],
    pub platform: String,
    pub dark_mode: bool,
    pub font_scale: f32,
    pub reduce_motion: bool,
}

impl Default for ViewportMetrics {
    fn default() -> Self {
        Self {
            logical_width: 393.0,
            logical_height: 852.0,
            scale_factor: 3.0,
            safe_area: [59.0, 0.0, 34.0, 0.0],
            platform: "ios".to_string(),
            dark_mode: false,
            font_scale: 1.0,
            reduce_motion: false,
        }
    }
}

/// Unified synchronized `.native()` control snapshot shared by local mobile hosts and
/// remote `Live Preview` frames (ADR-0041 / ADR-0042).
pub type PreviewNativeControlItem = NativeControlSnapshot;

/// Pointer phase for remote touch/mouse interaction events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewPointerKind {
    Down,
    Move,
    Up,
    Cancel,
}

/// Input and OS-native control events sent from the mobile preview shell to the host.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PreviewInputEvent {
    Pointer {
        pointer_id: u64,
        kind: PreviewPointerKind,
        position: Point<f32>,
    },
    Scroll {
        position: Point<f32>,
        delta_x: f32,
        delta_y: f32,
    },
    ImePreedit {
        text: String,
        cursor: Option<usize>,
    },
    ImeCommit {
        text: String,
    },
    KeyboardHeight {
        height: f32,
    },
    NativeControl {
        event: NativeControlEventEnvelope,
    },
    /// Physical hardware panel or peripheral event from a **Hardware Preview Bridge** (ADR-0044).
    Hardware {
        event: HardwareInputEvent,
    },
}

/// Client-side GPU/frame diagnostics forwarded to the host Inspector & MCP surface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreviewClientDebugEvent {
    pub timestamp_micros: u64,
    pub frame_seq: u64,
    pub gpu_frame_us: u64,
    pub dropped_frames: u32,
    pub rtt_us: u64,
    pub message: String,
}

/// Messages sent from the host (`PreviewServer` / `is dev --qr`) to a preview client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PreviewHostMsg {
    HelloAck {
        protocol_version: u8,
        encoding: PreviewEncoding,
        session_id: u64,
    },
    Error {
        code: PreviewErrorCode,
        message: String,
    },
    Frame {
        frame_seq: u64,
        kernel_revision: u64,
        scene: Box<RenderScene>,
        native_controls: Vec<PreviewNativeControlItem>,
        required_assets: Vec<PreviewAssetKey>,
        /// `(draw_call_index, content_hash)` references for stripped `DrawCall::VectorGraphic`
        /// entries that the client hydrates from its local LRU asset cache before rendering.
        #[serde(default)]
        vector_refs: Vec<(usize, u64)>,
    },
    AssetData {
        key: PreviewAssetKey,
        payload: AssetPayload,
    },
    Rebuilding {
        reason: String,
    },
    Ping {
        nonce: u64,
    },
    Pong {
        nonce: u64,
    },
}

/// Messages sent from a mobile preview client to the host.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PreviewClientMsg {
    Hello {
        protocol_version: u8,
        supported_encodings: Vec<PreviewEncoding>,
        token: String,
        viewport: ViewportMetrics,
        /// Top-level Fail-Loud declaration that this client embeds a real `preview-client`
        /// remote `RenderScene` renderer (ADR-0053). Defaults to `false`.
        #[serde(default)]
        supports_remote_scene: bool,
        /// Structured capability flags for forward-compatible handshake negotiation.
        #[serde(default)]
        capabilities: PreviewClientCapabilities,
    },
    ViewportChanged {
        viewport: ViewportMetrics,
    },
    InputBatch {
        events: Vec<PreviewInputEvent>,
    },
    RequestAsset {
        key: PreviewAssetKey,
    },
    DebugEvents {
        events: Vec<PreviewClientDebugEvent>,
    },
    Ping {
        nonce: u64,
    },
    Pong {
        nonce: u64,
    },
    /// Requests a cold state reset (clearing Action Log replay state) from the client overlay menu.
    ResetState,
}

/// Parsed `ironside-dev://<host>:<port>?token=<token>&v=<version>` QR connection URI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewUri {
    pub host: String,
    pub port: u16,
    pub token: String,
    pub version: u8,
}

impl PreviewUri {
    pub fn new(host: impl Into<String>, port: u16, token: impl Into<String>) -> Self {
        Self {
            host: host.into(),
            port,
            token: token.into(),
            version: PREVIEW_PROTOCOL_VERSION,
        }
    }

    pub fn to_uri_string(&self) -> String {
        format!(
            "ironside-dev://{}:{}?token={}&v={}",
            self.host, self.port, self.token, self.version
        )
    }

    pub fn parse(input: &str) -> Result<Self, String> {
        let rest = input
            .trim()
            .strip_prefix("ironside-dev://")
            .ok_or_else(|| "URI must start with ironside-dev://".to_string())?;
        let (authority, query) = rest
            .split_once('?')
            .ok_or_else(|| "URI missing query parameters".to_string())?;
        let (host, port_str) = authority
            .rsplit_once(':')
            .ok_or_else(|| "URI authority must be host:port".to_string())?;
        if host.is_empty() {
            return Err("URI host cannot be empty".to_string());
        }
        let port: u16 = port_str
            .parse()
            .map_err(|_| format!("invalid port: {port_str}"))?;

        let mut token = None;
        let mut version = PREVIEW_PROTOCOL_VERSION;
        for pair in query.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                match k {
                    "token" if !v.is_empty() => token = Some(v.to_string()),
                    "v" => {
                        version = v
                            .parse()
                            .map_err(|_| format!("invalid protocol version: {v}"))?;
                    }
                    _ => {}
                }
            }
        }
        let token = token.ok_or_else(|| "URI missing non-empty token parameter".to_string())?;
        Ok(Self {
            host: host.to_string(),
            port,
            token,
            version,
        })
    }
}

/// Encodes any serializable preview message into a length-prefixed wire frame.
pub fn encode_frame<T: Serialize>(msg: &T, encoding: PreviewEncoding) -> Result<Vec<u8>, String> {
    let payload = match encoding {
        PreviewEncoding::Json => serde_json::to_vec(msg)
            .map_err(|e| format!("failed to serialize preview frame: {e}"))?,
        PreviewEncoding::BinaryV1 | PreviewEncoding::SceneBinaryV1 => {
            return Err(format!(
                "encoding `{encoding:?}` uses the dedicated `ironside-render-embedded` binary wire codec"
            ));
        }
    };
    if payload.len() > MAX_FRAME_PAYLOAD_BYTES {
        return Err(format!(
            "preview frame payload {} exceeds limit {}",
            payload.len(),
            MAX_FRAME_PAYLOAD_BYTES
        ));
    }
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&PREVIEW_FRAME_MAGIC);
    out.push(PREVIEW_PROTOCOL_VERSION);
    out.push(encoding.to_byte());
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(&payload);
    Ok(out)
}

/// Decodes a single length-prefixed wire frame from a complete byte buffer.
pub fn decode_frame<T: for<'de> Deserialize<'de>>(
    bytes: &[u8],
) -> Result<(T, PreviewEncoding), String> {
    if bytes.len() < 8 {
        return Err("preview frame shorter than 8-byte header".to_string());
    }
    if bytes[0..2] != PREVIEW_FRAME_MAGIC {
        return Err("invalid preview frame magic".to_string());
    }
    if bytes[2] != PREVIEW_PROTOCOL_VERSION {
        return Err(format!("unsupported preview wire version {}", bytes[2]));
    }
    let encoding = PreviewEncoding::from_byte(bytes[3])
        .ok_or_else(|| format!("unsupported preview encoding {}", bytes[3]))?;
    let len = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    if len > MAX_FRAME_PAYLOAD_BYTES {
        return Err(format!("preview frame payload {len} exceeds maximum"));
    }
    if bytes.len() < 8 + len {
        return Err("truncated preview frame payload".to_string());
    }
    let msg = match encoding {
        PreviewEncoding::Json => serde_json::from_slice(&bytes[8..8 + len])
            .map_err(|e| format!("invalid preview JSON payload: {e}"))?,
        PreviewEncoding::BinaryV1 | PreviewEncoding::SceneBinaryV1 => {
            return Err(format!(
                "encoding `{encoding:?}` must be decoded via `ironside-render-embedded::wire`"
            ));
        }
    };
    Ok((msg, encoding))
}

/// Writes one length-prefixed preview frame to a stream and flushes it.
pub fn write_frame<W: Write, T: Serialize>(
    writer: &mut W,
    msg: &T,
    encoding: PreviewEncoding,
) -> Result<usize, String> {
    let bytes = encode_frame(msg, encoding)?;
    writer
        .write_all(&bytes)
        .map_err(|e| format!("failed to write preview frame: {e}"))?;
    writer
        .flush()
        .map_err(|e| format!("failed to flush preview frame: {e}"))?;
    Ok(bytes.len())
}

/// Reads one length-prefixed preview frame from a stream.
pub fn read_frame<R: Read, T: for<'de> Deserialize<'de>>(
    reader: &mut R,
) -> Result<(T, PreviewEncoding), std::io::Error> {
    let mut header = [0u8; 8];
    reader.read_exact(&mut header)?;
    if header[0..2] != PREVIEW_FRAME_MAGIC {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid preview frame magic",
        ));
    }
    if header[2] != PREVIEW_PROTOCOL_VERSION {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("unsupported preview wire version {}", header[2]),
        ));
    }
    let encoding = PreviewEncoding::from_byte(header[3]).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("unsupported preview encoding {}", header[3]),
        )
    })?;
    let len = u32::from_be_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if len > MAX_FRAME_PAYLOAD_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("preview frame payload {len} exceeds maximum"),
        ));
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload)?;
    let msg = match encoding {
        PreviewEncoding::Json => serde_json::from_slice(&payload).map_err(|e| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("invalid preview JSON payload: {e}"),
            )
        })?,
        PreviewEncoding::BinaryV1 | PreviewEncoding::SceneBinaryV1 => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                format!(
                    "encoding `{encoding:?}` must be read via `ironside-render-embedded::wire`"
                ),
            ));
        }
    };
    Ok((msg, encoding))
}
