//! Remote `RenderScene` live preview protocol, multi-client LAN server,
//! asset deduplication cache, and reference TCP client (ADR-0042).

pub mod asset_cache;
pub mod client;
pub mod hardware;
pub mod ipc;
pub mod protocol;
pub mod server;
mod session;

#[cfg(test)]
mod tests;

pub use asset_cache::{AssetPayload, PreviewAssetKey, PreviewAssetLru, PreviewAssetRegistry};
pub use client::{
    NativeControlSyncGuard, PreviewClient, PreviewClientConfig, PreviewHandshakeError,
};
pub use hardware::{
    DEFAULT_HARDWARE_BAUD, HardwarePreviewRelay, HardwarePreviewTransport, SerialPortInfo,
    SerialPortTransport, SimulatedHardwareBridge, TcpHardwareTransport, discover_serial_ports,
    lookup_usb_vendor,
};
pub use ipc::{
    AppToRelayMsg, ENV_PREVIEW_IPC_ADDR, ENV_PREVIEW_IPC_SECRET, PreviewIpcClient, PreviewIpcHost,
    RelayToAppMsg,
};
pub use protocol::{
    MAX_FRAME_PAYLOAD_BYTES, PREVIEW_FRAME_MAGIC, PREVIEW_PROTOCOL_VERSION,
    PreviewClientCapabilities, PreviewClientDebugEvent, PreviewClientMsg, PreviewEncoding,
    PreviewErrorCode, PreviewHostMsg, PreviewInputEvent, PreviewNativeControlItem,
    PreviewPointerKind, PreviewUri, ViewportMetrics, decode_frame, encode_frame, read_frame,
    write_frame,
};
pub use server::{PreviewClientEvent, PreviewServer, PreviewServerConfig};

/// Environment variable allowing experimental preview platforms (`android`, `harmonyos`) on the
/// host relay prior to iOS Phase 1 sign-off (ADR-0053). Disabled by default.
pub const ENV_PREVIEW_ALLOW_EXPERIMENTAL_PLATFORMS: &str =
    "IRONSIDE_PREVIEW_ALLOW_EXPERIMENTAL_PLATFORMS";

/// Returns `true` when `ENV_PREVIEW_ALLOW_EXPERIMENTAL_PLATFORMS` explicitly opts into
/// experimental Android / HarmonyOS preview sessions.
pub fn env_allow_experimental_platforms() -> bool {
    std::env::var(ENV_PREVIEW_ALLOW_EXPERIMENTAL_PLATFORMS)
        .is_ok_and(|v| matches!(v.trim(), "1" | "true" | "TRUE" | "yes" | "YES"))
}

/// Returns `true` when `platform` is gated as an experimental preview target under ADR-0053.
pub fn is_experimental_preview_platform(platform: &str) -> bool {
    matches!(
        platform.trim().to_ascii_lowercase().as_str(),
        "android" | "harmonyos" | "ohos" | "openharmony"
    )
}

/// Minimum length (in hex characters) required for a 128-bit ephemeral session token.
pub const MIN_SESSION_TOKEN_LEN: usize = 32;

/// Validates that a preview session token is non-empty and carries at least 128 bits of entropy.
pub fn validate_session_token(token: &str) -> Result<(), String> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err("preview session token cannot be empty".to_string());
    }
    if trimmed.len() < MIN_SESSION_TOKEN_LEN {
        return Err(format!(
            "preview session token must be at least {MIN_SESSION_TOKEN_LEN} characters (128-bit entropy), got {}",
            trimmed.len()
        ));
    }
    let first = trimmed.as_bytes()[0];
    if trimmed.as_bytes().iter().all(|&b| b == first) {
        return Err("preview session token has insufficient entropy (repeated byte)".to_string());
    }
    Ok(())
}

/// Generates a 128-bit cryptographically strong ephemeral session token encoded as 32 hex chars.
pub fn generate_session_token() -> String {
    let mut bytes = [0u8; 16];
    if !fill_os_random(&mut bytes) {
        fill_fallback_entropy(&mut bytes);
    }
    let mut out = String::with_capacity(32);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[cfg(unix)]
fn fill_os_random(buf: &mut [u8]) -> bool {
    use std::fs::File;
    use std::io::Read;

    let Ok(mut file) = File::open("/dev/urandom") else {
        return false;
    };
    file.read_exact(buf).is_ok()
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn fill_os_random(buf: &mut [u8]) -> bool {
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(
            h_algorithm: *mut core::ffi::c_void,
            pb_buffer: *mut u8,
            cb_buffer: u32,
            dw_flags: u32,
        ) -> i32;
    }
    if buf.is_empty() {
        return true;
    }
    // SAFETY: `buf` is a valid mutable byte slice of length `buf.len()` and
    // `BCRYPT_USE_SYSTEM_PREFERRED_RNG` allows a null algorithm handle.
    let status = unsafe {
        BCryptGenRandom(
            core::ptr::null_mut(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    status == 0
}

#[cfg(not(any(unix, windows)))]
fn fill_os_random(_buf: &mut [u8]) -> bool {
    false
}

fn fill_fallback_entropy(buf: &mut [u8]) {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::time::{SystemTime, UNIX_EPOCH};

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u64;

    let mut h1 = RandomState::new().build_hasher();
    h1.write_u128(nanos);
    h1.write_u64(pid);
    h1.write_usize(buf.as_ptr() as usize);
    let part1 = h1.finish().to_le_bytes();

    let mut h2 = RandomState::new().build_hasher();
    h2.write_u64(u64::from_le_bytes(part1));
    h2.write_u128(nanos.rotate_left(17));
    let part2 = h2.finish().to_le_bytes();

    buf[..8].copy_from_slice(&part1);
    buf[8..16].copy_from_slice(&part2);
}
