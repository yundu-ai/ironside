//! Controlled read-only frame pixel capture store and Base64 encoder for MCP `debug.capture_frame`.

use std::sync::{Arc, Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Read-only RGBA8 frame snapshot captured for visual inspection by an AI Agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapturedFrameSnapshot {
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub byte_len: usize,
    pub data_base64: String,
}

static LATEST_CAPTURED_FRAME: OnceLock<Arc<Mutex<Option<CapturedFrameSnapshot>>>> = OnceLock::new();

pub(crate) fn shared_frame_slot() -> Arc<Mutex<Option<CapturedFrameSnapshot>>> {
    Arc::clone(LATEST_CAPTURED_FRAME.get_or_init(|| Arc::new(Mutex::new(None))))
}

/// Publishes the latest rendered RGBA8 frame for read-only MCP `debug.capture_frame` queries.
pub fn publish_captured_frame(width: u32, height: u32, rgba: &[u8]) {
    let snap = CapturedFrameSnapshot {
        width,
        height,
        format: "rgba8".to_string(),
        byte_len: rgba.len(),
        data_base64: encode_base64(rgba),
    };
    if let Ok(mut guard) = shared_frame_slot().lock() {
        *guard = Some(snap);
    }
}

/// Clears any previously published captured frame.
pub fn clear_captured_frame() {
    if let Ok(mut guard) = shared_frame_slot().lock() {
        *guard = None;
    }
}

/// Returns the most recently published [`CapturedFrameSnapshot`], if any.
pub fn latest_captured_frame() -> Option<CapturedFrameSnapshot> {
    shared_frame_slot()
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
}

pub(crate) fn capture_frame_payload() -> Value {
    match latest_captured_frame() {
        Some(frame) => json!({
            "available": true,
            "width": frame.width,
            "height": frame.height,
            "format": frame.format,
            "byte_len": frame.byte_len,
            "data_base64": frame.data_base64,
            "read_only": true,
        }),
        None => json!({
            "available": false,
            "width": 0,
            "height": 0,
            "format": "rgba8",
            "byte_len": 0,
            "data_base64": "",
            "read_only": true,
        }),
    }
}

pub(crate) fn capture_frame_tool_schema(annotations: Value) -> Value {
    json!({
        "name": "debug.capture_frame",
        "title": "Capture Frame RGBA Snapshot",
        "description": "Return the latest read-only RGBA8 frame pixel buffer encoded as Base64 for visual inspection without mutating state or advancing Revision",
        "inputSchema": { "type": "object", "properties": {} },
        "annotations": annotations
    })
}

/// Minimal zero-dependency RFC 4648 standard Base64 encoder.
pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}
