//! Linux System D-Bus `net.reactivated.Fprint` + Polkit (`org.freedesktop.PolicyKit1.Authority`)
//! biometric/credential verification fallback (zero subprocesses).

#[cfg(target_os = "linux")]
use std::io::{BufRead, BufReader, Read, Write};
#[cfg(target_os = "linux")]
use std::os::unix::net::UnixStream;
#[cfg(target_os = "linux")]
use std::time::Duration;

#[cfg(target_os = "linux")]
use ironside_core::os_capabilities::{
    BiometricAuthRequest, BiometricAuthResult, BiometricAvailability, BiometricKind,
    OsCapabilityError, OsCapabilityResult,
};

use crate::desktop_services::dbus::DbusBodyEncoder;
#[cfg(target_os = "linux")]
use crate::desktop_services::dbus::{
    DbusSocketAddress, encode_method_call, extract_reply_serial, parse_dbus_session_address,
};

#[cfg(target_os = "linux")]
use super::map_polkit_check_result;

#[cfg(target_os = "linux")]
const POLKIT_BUS: &str = "org.freedesktop.PolicyKit1";
#[cfg(target_os = "linux")]
const POLKIT_PATH: &str = "/org/freedesktop/PolicyKit1/Authority";
#[cfg(target_os = "linux")]
const POLKIT_IFACE: &str = "org.freedesktop.PolicyKit1.Authority";
#[cfg(target_os = "linux")]
const FPRINT_BUS: &str = "net.reactivated.Fprint";
#[cfg(target_os = "linux")]
const DEFAULT_POLKIT_ACTION: &str = "org.freedesktop.policykit.exec";

/// Encodes `org.freedesktop.DBus.NameHasOwner(name)` (`s`).
pub fn encode_name_has_owner_body(bus_name: &str) -> Vec<u8> {
    let mut enc = DbusBodyEncoder::new();
    enc.push_string(bus_name);
    enc.into_bytes()
}

/// Decodes a D-Bus boolean (`b`, wire-encoded as 4-byte `u32`).
pub fn decode_dbus_bool(body: &[u8]) -> Option<bool> {
    let raw = u32::from_le_bytes(body.get(0..4)?.try_into().ok()?);
    Some(raw != 0)
}

/// Encodes `org.freedesktop.PolicyKit1.Authority.CheckAuthorization` (`(sa{sv})sa{ss}us`).
pub fn encode_polkit_check_authorization_body(
    pid: u32,
    start_time: u64,
    uid: i32,
    action_id: &str,
    message: &str,
    allow_interaction: bool,
) -> Vec<u8> {
    let mut buf = Vec::new();

    // 1. Subject struct `(sa{sv})` starts on 8-byte boundary (offset 0).
    write_string(&mut buf, "unix-process");

    // Subject details dictionary `a{sv}`.
    align_vec(&mut buf, 4);
    let subj_len_pos = buf.len();
    buf.extend_from_slice(&0u32.to_le_bytes());
    align_vec(&mut buf, 8);
    let subj_start = buf.len();

    align_vec(&mut buf, 8);
    write_string(&mut buf, "pid");
    write_sig(&mut buf, "u");
    write_u32(&mut buf, pid);

    align_vec(&mut buf, 8);
    write_string(&mut buf, "start-time");
    write_sig(&mut buf, "t");
    write_u64(&mut buf, start_time);

    align_vec(&mut buf, 8);
    write_string(&mut buf, "uid");
    write_sig(&mut buf, "i");
    write_u32(&mut buf, uid as u32);

    let subj_byte_len = (buf.len() - subj_start) as u32;
    buf[subj_len_pos..subj_len_pos + 4].copy_from_slice(&subj_byte_len.to_le_bytes());

    // 2. action_id: `s`
    write_string(&mut buf, action_id);

    // 3. details: `a{ss}`
    write_dict_ss(&mut buf, &[("polkit.message", message)]);

    // 4. flags: `u` (`1` = AllowUserInteraction)
    write_u32(&mut buf, u32::from(allow_interaction));

    // 5. cancellation_id: `s`
    write_string(&mut buf, "");

    buf
}

/// Decodes a `CheckAuthorization` reply `(bba{ss})` into `(is_authorized, is_challenge, dismissed)`.
pub fn decode_polkit_check_authorization_reply(body: &[u8]) -> Option<(bool, bool, bool)> {
    let is_authorized = u32::from_le_bytes(body.get(0..4)?.try_into().ok()?) != 0;
    let is_challenge = u32::from_le_bytes(body.get(4..8)?.try_into().ok()?) != 0;
    let dict_len = u32::from_le_bytes(body.get(8..12)?.try_into().ok()?) as usize;
    let dict_start = 16usize; // 8-byte aligned `{ss}` entries after 12-byte header
    let dict_end = dict_start.checked_add(dict_len)?;
    if dict_end > body.len() {
        return None;
    }

    let mut pos = dict_start;
    let mut dismissed = false;
    while pos < dict_end {
        pos = (pos + 7) & !7;
        if pos >= dict_end {
            break;
        }
        let (k, after_k) = read_dbus_string(body, pos)?;
        let (v, after_v) = read_dbus_string(body, after_k)?;
        if k == "polkit.dismissed" && v.eq_ignore_ascii_case("true") {
            dismissed = true;
        }
        pos = after_v;
    }
    Some((is_authorized, is_challenge, dismissed))
}

fn align_vec(buf: &mut Vec<u8>, boundary: usize) {
    let rem = buf.len() % boundary;
    if rem != 0 {
        buf.resize(buf.len() + (boundary - rem), 0);
    }
}

fn write_u32(buf: &mut Vec<u8>, v: u32) {
    align_vec(buf, 4);
    buf.extend_from_slice(&v.to_le_bytes());
}

fn write_u64(buf: &mut Vec<u8>, v: u64) {
    align_vec(buf, 8);
    buf.extend_from_slice(&v.to_le_bytes());
}

fn write_string(buf: &mut Vec<u8>, s: &str) {
    write_u32(buf, s.len() as u32);
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
}

fn write_sig(buf: &mut Vec<u8>, sig: &str) {
    buf.push(sig.len() as u8);
    buf.extend_from_slice(sig.as_bytes());
    buf.push(0);
}

fn write_dict_ss(buf: &mut Vec<u8>, pairs: &[(&str, &str)]) {
    align_vec(buf, 4);
    let len_pos = buf.len();
    buf.extend_from_slice(&0u32.to_le_bytes());
    align_vec(buf, 8);
    let start = buf.len();
    for &(k, v) in pairs {
        align_vec(buf, 8);
        write_string(buf, k);
        write_string(buf, v);
    }
    let byte_len = (buf.len() - start) as u32;
    buf[len_pos..len_pos + 4].copy_from_slice(&byte_len.to_le_bytes());
}

fn read_dbus_string(buf: &[u8], offset: usize) -> Option<(String, usize)> {
    let pos = (offset + 3) & !3;
    let len = u32::from_le_bytes(buf.get(pos..pos + 4)?.try_into().ok()?) as usize;
    let start = pos.checked_add(4)?;
    let end = start.checked_add(len)?;
    let s = std::str::from_utf8(buf.get(start..end)?).ok()?.to_string();
    Some((s, end.checked_add(1)?))
}

#[cfg(target_os = "linux")]
struct SystemDbusConnection {
    stream: UnixStream,
    next_serial: u32,
}

#[cfg(target_os = "linux")]
impl SystemDbusConnection {
    fn connect(timeout: Duration) -> Result<Self, String> {
        let stream = if let Ok(raw) = std::env::var("DBUS_SYSTEM_BUS_ADDRESS")
            && let Some(addr) = parse_dbus_session_address(&raw)
        {
            match addr {
                DbusSocketAddress::Path(path) => UnixStream::connect(&path)
                    .map_err(|e| format!("failed to connect system D-Bus `{path}`: {e}"))?,
                DbusSocketAddress::Abstract(name) => {
                    use std::os::linux::net::SocketAddrExt;
                    use std::os::unix::net::SocketAddr;
                    let sa = SocketAddr::from_abstract_name(name.as_bytes())
                        .map_err(|e| format!("invalid abstract system D-Bus `{name}`: {e}"))?;
                    UnixStream::connect_addr(&sa)
                        .map_err(|e| format!("failed to connect abstract system D-Bus: {e}"))?
                }
            }
        } else {
            UnixStream::connect("/run/dbus/system_bus_socket")
                .or_else(|_| UnixStream::connect("/var/run/dbus/system_bus_socket"))
                .map_err(|e| format!("failed to connect Linux system D-Bus: {e}"))?
        };
        let _ = stream.set_read_timeout(Some(timeout));
        let _ = stream.set_write_timeout(Some(timeout));

        let mut conn = Self {
            stream,
            next_serial: 1,
        };
        conn.authenticate_external()?;
        let _ = conn.call(
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "Hello",
            "",
            &[],
        )?;
        Ok(conn)
    }

    fn authenticate_external(&mut self) -> Result<(), String> {
        let uid = read_effective_uid().unwrap_or(1000).to_string();
        let hex_uid: String = uid.bytes().map(|b| format!("{b:02x}")).collect();
        self.stream
            .write_all(format!("\0AUTH EXTERNAL {hex_uid}\r\n").as_bytes())
            .map_err(|e| format!("system D-Bus AUTH write failed: {e}"))?;
        let mut reader = BufReader::new(
            self.stream
                .try_clone()
                .map_err(|e| format!("system D-Bus clone failed: {e}"))?,
        );
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|e| format!("system D-Bus AUTH read failed: {e}"))?;
        if !line.starts_with("OK ") {
            return Err(format!("system D-Bus AUTH rejected: {}", line.trim()));
        }
        self.stream
            .write_all(b"BEGIN\r\n")
            .map_err(|e| format!("system D-Bus BEGIN failed: {e}"))
    }

    fn call(
        &mut self,
        destination: &str,
        path: &str,
        interface: &str,
        member: &str,
        signature: &str,
        body: &[u8],
    ) -> Result<Vec<u8>, String> {
        let serial = self.next_serial;
        self.next_serial = self.next_serial.wrapping_add(1).max(1);
        let frame = encode_method_call(
            serial,
            destination,
            path,
            interface,
            member,
            signature,
            body,
        );
        self.stream
            .write_all(&frame)
            .map_err(|e| format!("system D-Bus write failed: {e}"))?;

        for _ in 0..32 {
            let (msg_type, reply_serial, resp_body) = self.read_message()?;
            if reply_serial == Some(serial) {
                return match msg_type {
                    2 => Ok(resp_body),
                    3 => Err(format!("D-Bus `{interface}.{member}` returned error")),
                    _ => Err(format!("unexpected D-Bus message type {msg_type}")),
                };
            }
        }
        Err(format!("timed out waiting for D-Bus reply to `{member}`"))
    }

    fn read_message(&mut self) -> Result<(u8, Option<u32>, Vec<u8>), String> {
        let mut fixed = [0u8; 16];
        self.stream
            .read_exact(&mut fixed)
            .map_err(|e| format!("system D-Bus header read failed: {e}"))?;
        let le = fixed[0] == b'l';
        let msg_type = fixed[1];
        let read_u32 = |slice: &[u8]| -> u32 {
            let arr: [u8; 4] = slice.try_into().unwrap_or([0; 4]);
            if le {
                u32::from_le_bytes(arr)
            } else {
                u32::from_be_bytes(arr)
            }
        };
        let body_len = read_u32(&fixed[4..8]) as usize;
        let fields_len = read_u32(&fixed[12..16]) as usize;
        if body_len > 1_048_576 || fields_len > 65_536 {
            return Err("system D-Bus message exceeds safe size cap".to_string());
        }
        let pad = (8 - (fields_len % 8)) % 8;
        let mut fields_buf = vec![0u8; fields_len + pad];
        self.stream
            .read_exact(&mut fields_buf)
            .map_err(|e| format!("system D-Bus fields read failed: {e}"))?;
        let mut body = vec![0u8; body_len];
        if body_len > 0 {
            self.stream
                .read_exact(&mut body)
                .map_err(|e| format!("system D-Bus body read failed: {e}"))?;
        }
        let reply_serial = extract_reply_serial(&fields_buf[..fields_len], le);
        Ok((msg_type, reply_serial, body))
    }

    fn name_has_owner(&mut self, bus_name: &str) -> bool {
        let payload = encode_name_has_owner_body(bus_name);
        self.call(
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "NameHasOwner",
            "s",
            &payload,
        )
        .ok()
        .and_then(|reply| decode_dbus_bool(&reply))
        .unwrap_or(false)
    }
}

#[cfg(target_os = "linux")]
fn read_effective_uid() -> Option<u32> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            return rest.split_whitespace().nth(1)?.parse().ok();
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn read_proc_start_time() -> u64 {
    let Ok(stat) = std::fs::read_to_string("/proc/self/stat") else {
        return 0;
    };
    // Field 2 is `(<comm>)` which may contain spaces; skip past the last ')'.
    let Some(after_comm) = stat.rfind(')').and_then(|idx| stat.get(idx + 2..)) else {
        return 0;
    };
    // Field 22 (1-indexed) is index 19 after field 2.
    after_comm
        .split_whitespace()
        .nth(19)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

#[cfg(target_os = "linux")]
pub fn availability() -> OsCapabilityResult<BiometricAvailability> {
    let Ok(mut conn) = SystemDbusConnection::connect(Duration::from_millis(800)) else {
        return Ok(BiometricAvailability::unavailable(
            "Linux system D-Bus unavailable",
        ));
    };
    let has_fprint = conn.name_has_owner(FPRINT_BUS);
    let has_polkit = conn.name_has_owner(POLKIT_BUS);
    if has_fprint {
        Ok(BiometricAvailability {
            available: true,
            enrolled: true,
            kind: BiometricKind::Fingerprint,
            fallback_available: has_polkit,
            reason: None,
        })
    } else if has_polkit {
        Ok(BiometricAvailability {
            available: false,
            enrolled: false,
            kind: BiometricKind::DeviceCredential,
            fallback_available: true,
            reason: Some(
                "fprintd daemon unavailable; Polkit credential fallback available".to_string(),
            ),
        })
    } else {
        Ok(BiometricAvailability::unavailable(
            "neither fprintd nor Polkit authority is active on Linux system D-Bus",
        ))
    }
}

#[cfg(target_os = "linux")]
pub fn authenticate(request: &BiometricAuthRequest) -> OsCapabilityResult<BiometricAuthResult> {
    let avail = availability()?;
    if !avail.available && !(request.allow_device_credential_fallback && avail.fallback_available) {
        return Err(OsCapabilityError::Unavailable);
    }

    let mut conn = SystemDbusConnection::connect(Duration::from_secs(60))
        .map_err(|_| OsCapabilityError::Unavailable)?;
    let pid = std::process::id();
    let start_time = read_proc_start_time();
    let uid = i32::try_from(read_effective_uid().unwrap_or(1000)).unwrap_or(1000);
    let body = encode_polkit_check_authorization_body(
        pid,
        start_time,
        uid,
        DEFAULT_POLKIT_ACTION,
        &request.reason,
        true,
    );
    let reply = conn
        .call(
            POLKIT_BUS,
            POLKIT_PATH,
            POLKIT_IFACE,
            "CheckAuthorization",
            "(sa{sv})sa{ss}us",
            &body,
        )
        .map_err(|_| OsCapabilityError::Unavailable)?;
    let (is_authorized, is_challenge, dismissed) = decode_polkit_check_authorization_reply(&reply)
        .ok_or_else(|| {
            OsCapabilityError::Internal(
                "malformed Polkit CheckAuthorization D-Bus reply".to_string(),
            )
        })?;
    let used_kind = if avail.available {
        avail.kind
    } else {
        BiometricKind::DeviceCredential
    };
    map_polkit_check_result(is_authorized, is_challenge, dismissed, used_kind)
}
