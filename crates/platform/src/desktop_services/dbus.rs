//! Pure-Rust zero-dependency D-Bus Wire Protocol client over Unix domain sockets for Linux
//! desktop integrations (`org.freedesktop.Notifications`, `org.freedesktop.portal.Settings`,
//! and `org.kde.StatusNotifierWatcher` / DBusMenu).

#[cfg(target_os = "linux")]
use std::io::{BufRead, BufReader, Read, Write};
#[cfg(target_os = "linux")]
use std::os::unix::net::UnixStream;
#[cfg(target_os = "linux")]
use std::time::Duration;

/// Parsed Linux D-Bus session socket endpoint from `DBUS_SESSION_BUS_ADDRESS`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DbusSocketAddress {
    Path(String),
    Abstract(String),
}

/// Parses the first usable `unix:path=` or `unix:abstract=` entry from `DBUS_SESSION_BUS_ADDRESS`.
pub fn parse_dbus_session_address(raw: &str) -> Option<DbusSocketAddress> {
    for entry in raw.split(';') {
        let Some(rest) = entry.trim().strip_prefix("unix:") else {
            continue;
        };
        for pair in rest.split(',') {
            if let Some(val) = pair.trim().strip_prefix("path=")
                && !val.is_empty()
            {
                return Some(DbusSocketAddress::Path(percent_decode(val)));
            }
            if let Some(val) = pair.trim().strip_prefix("abstract=")
                && !val.is_empty()
            {
                return Some(DbusSocketAddress::Abstract(percent_decode(val)));
            }
        }
    }
    None
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_string())
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Low-level Little-Endian D-Bus message body encoder.
#[derive(Debug, Default)]
pub struct DbusBodyEncoder {
    buf: Vec<u8>,
}

impl DbusBodyEncoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn align(&mut self, boundary: usize) {
        let rem = self.buf.len() % boundary;
        if rem != 0 {
            self.buf.resize(self.buf.len() + (boundary - rem), 0);
        }
    }

    pub fn push_u32(&mut self, v: u32) {
        self.align(4);
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn push_i32(&mut self, v: i32) {
        self.align(4);
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn push_string(&mut self, s: &str) {
        self.push_u32(s.len() as u32);
        self.buf.extend_from_slice(s.as_bytes());
        self.buf.push(0);
    }

    pub fn push_object_path(&mut self, path: &str) {
        self.push_string(path);
    }

    pub fn push_signature(&mut self, sig: &str) {
        self.buf.push(sig.len() as u8);
        self.buf.extend_from_slice(sig.as_bytes());
        self.buf.push(0);
    }

    pub fn push_string_array(&mut self, items: &[&str]) {
        self.align(4);
        let len_pos = self.buf.len();
        self.buf.extend_from_slice(&0u32.to_le_bytes());
        let start = self.buf.len();
        for item in items {
            self.push_string(item);
        }
        let byte_len = (self.buf.len() - start) as u32;
        self.buf[len_pos..len_pos + 4].copy_from_slice(&byte_len.to_le_bytes());
    }

    pub fn push_empty_dict_sv(&mut self) {
        self.align(4);
        self.buf.extend_from_slice(&0u32.to_le_bytes());
        self.align(8);
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }
}

/// Encodes a Little-Endian D-Bus `METHOD_CALL` wire frame.
pub fn encode_method_call(
    serial: u32,
    destination: &str,
    path: &str,
    interface: &str,
    member: &str,
    signature: &str,
    body: &[u8],
) -> Vec<u8> {
    let mut fields = DbusBodyEncoder::new();
    push_header_field(&mut fields, 1, "o", |e| e.push_object_path(path));
    push_header_field(&mut fields, 2, "s", |e| e.push_string(interface));
    push_header_field(&mut fields, 3, "s", |e| e.push_string(member));
    push_header_field(&mut fields, 6, "s", |e| e.push_string(destination));
    if !signature.is_empty() {
        push_header_field(&mut fields, 8, "g", |e| e.push_signature(signature));
    }
    let fields_bytes = fields.into_bytes();

    let mut msg = Vec::with_capacity(16 + fields_bytes.len() + 8 + body.len());
    msg.push(b'l'); // Little-endian
    msg.push(1); // METHOD_CALL
    msg.push(0); // flags
    msg.push(1); // protocol version
    msg.extend_from_slice(&(body.len() as u32).to_le_bytes());
    msg.extend_from_slice(&serial.to_le_bytes());
    msg.extend_from_slice(&(fields_bytes.len() as u32).to_le_bytes());
    msg.extend_from_slice(&fields_bytes);
    let rem = msg.len() % 8;
    if rem != 0 {
        msg.resize(msg.len() + (8 - rem), 0);
    }
    msg.extend_from_slice(body);
    msg
}

fn push_header_field(
    enc: &mut DbusBodyEncoder,
    code: u8,
    variant_sig: &str,
    write_val: impl FnOnce(&mut DbusBodyEncoder),
) {
    enc.align(8);
    enc.buf.push(code);
    enc.push_signature(variant_sig);
    write_val(enc);
}

/// Encodes `org.freedesktop.Notifications.Notify` payload (`susssasa{sv}i`).
pub fn encode_freedesktop_notify_body(
    app_name: &str,
    replaces_id: u32,
    app_icon: &str,
    summary: &str,
    body: &str,
    actions: &[&str],
    expire_timeout_ms: i32,
) -> Vec<u8> {
    let mut enc = DbusBodyEncoder::new();
    enc.push_string(app_name);
    enc.push_u32(replaces_id);
    enc.push_string(app_icon);
    enc.push_string(summary);
    enc.push_string(body);
    enc.push_string_array(actions);
    enc.push_empty_dict_sv();
    enc.push_i32(expire_timeout_ms);
    enc.into_bytes()
}

/// Encodes `org.freedesktop.portal.Settings.Read` payload (`ss`).
pub fn encode_portal_settings_read_body(namespace: &str, key: &str) -> Vec<u8> {
    let mut enc = DbusBodyEncoder::new();
    enc.push_string(namespace);
    enc.push_string(key);
    enc.into_bytes()
}

/// Extracts a leading `u32` value from a D-Bus `METHOD_RETURN` variant (`v` -> `u`) body.
pub fn decode_variant_u32(body: &[u8]) -> Option<u32> {
    // Portal `Read` returns nested variant `v(v(u))` or `v(u)`.
    let mut idx = 0usize;
    for _ in 0..3 {
        let sig_len = usize::from(*body.get(idx)?);
        let sig_start = idx.checked_add(1)?;
        let sig_end = sig_start.checked_add(sig_len)?;
        let next = sig_end.checked_add(1)?;
        if next > body.len() {
            return None;
        }
        let sig = std::str::from_utf8(body.get(sig_start..sig_end)?).ok()?;
        idx = next; // skip NUL terminator
        if sig == "u" {
            let aligned = idx.checked_add(3)? & !3;
            let end = aligned.checked_add(4)?;
            let bytes: [u8; 4] = body.get(aligned..end)?.try_into().ok()?;
            return Some(u32::from_le_bytes(bytes));
        }
        if sig != "v" {
            return None;
        }
    }
    None
}

/// Extracts a leading `u32` from a plain D-Bus `METHOD_RETURN` body (e.g. notification id).
pub fn decode_plain_u32(body: &[u8]) -> Option<u32> {
    let bytes: [u8; 4] = body.get(0..4)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

#[cfg(target_os = "linux")]
#[derive(Debug)]
pub struct SessionDbusConnection {
    stream: UnixStream,
    next_serial: u32,
}

#[cfg(target_os = "linux")]
impl SessionDbusConnection {
    pub fn connect() -> Result<Self, String> {
        let addr_raw = std::env::var("DBUS_SESSION_BUS_ADDRESS")
            .map_err(|_| "DBUS_SESSION_BUS_ADDRESS is not set".to_string())?;
        let addr = parse_dbus_session_address(&addr_raw)
            .ok_or_else(|| format!("unsupported DBUS_SESSION_BUS_ADDRESS: {addr_raw}"))?;

        let stream = match addr {
            DbusSocketAddress::Path(path) => UnixStream::connect(&path)
                .map_err(|e| format!("failed to connect session D-Bus at `{path}`: {e}"))?,
            DbusSocketAddress::Abstract(name) => {
                use std::os::linux::net::SocketAddrExt;
                use std::os::unix::net::SocketAddr;
                let sa = SocketAddr::from_abstract_name(name.as_bytes())
                    .map_err(|e| format!("invalid abstract D-Bus socket `{name}`: {e}"))?;
                UnixStream::connect_addr(&sa)
                    .map_err(|e| format!("failed to connect abstract session D-Bus: {e}"))?
            }
        };
        let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));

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
            .map_err(|e| format!("D-Bus AUTH write failed: {e}"))?;
        let mut reader = BufReader::new(
            self.stream
                .try_clone()
                .map_err(|e| format!("D-Bus socket clone failed: {e}"))?,
        );
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|e| format!("D-Bus AUTH read failed: {e}"))?;
        if !line.starts_with("OK ") {
            return Err(format!("D-Bus AUTH rejected: {}", line.trim()));
        }
        self.stream
            .write_all(b"BEGIN\r\n")
            .map_err(|e| format!("D-Bus BEGIN failed: {e}"))
    }

    pub fn call(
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
            .map_err(|e| format!("D-Bus write failed: {e}"))?;

        for _ in 0..16 {
            let (msg_type, reply_serial, resp_body) = self.read_message()?;
            if reply_serial == Some(serial) {
                return match msg_type {
                    2 => Ok(resp_body),
                    3 => Err(format!(
                        "D-Bus method `{interface}.{member}` returned error"
                    )),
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
            .map_err(|e| format!("D-Bus header read failed: {e}"))?;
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
            return Err("D-Bus message exceeds safe size cap".to_string());
        }
        let pad = (8 - (fields_len % 8)) % 8;
        let mut fields_buf = vec![0u8; fields_len + pad];
        self.stream
            .read_exact(&mut fields_buf)
            .map_err(|e| format!("D-Bus fields read failed: {e}"))?;
        let mut body = vec![0u8; body_len];
        if body_len > 0 {
            self.stream
                .read_exact(&mut body)
                .map_err(|e| format!("D-Bus body read failed: {e}"))?;
        }
        let reply_serial = extract_reply_serial(&fields_buf[..fields_len], le);
        Ok((msg_type, reply_serial, body))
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

#[cfg(any(target_os = "linux", test))]
pub(crate) fn extract_reply_serial(fields: &[u8], le: bool) -> Option<u32> {
    let read_u32 = |slice: &[u8]| -> Option<u32> {
        let arr: [u8; 4] = slice.try_into().ok()?;
        Some(if le {
            u32::from_le_bytes(arr)
        } else {
            u32::from_be_bytes(arr)
        })
    };
    let mut i = 0usize;
    while i < fields.len() {
        i = i.checked_add(7)? & !7;
        let sig_start = i.checked_add(2)?;
        if sig_start > fields.len() {
            break;
        }
        let code = *fields.get(i)?;
        let sig_len = usize::from(*fields.get(i.checked_add(1)?)?);
        let sig_end = sig_start.checked_add(sig_len)?;
        let next = sig_end.checked_add(1)?;
        if next > fields.len() {
            break;
        }
        let sig = std::str::from_utf8(fields.get(sig_start..sig_end)?).ok()?;
        i = next;
        match sig {
            "u" => {
                i = i.checked_add(3)? & !3;
                let end = i.checked_add(4)?;
                let val = read_u32(fields.get(i..end)?)?;
                i = end;
                if code == 5 {
                    return Some(val);
                }
            }
            "s" | "o" => {
                i = i.checked_add(3)? & !3;
                let len_end = i.checked_add(4)?;
                let slen = usize::try_from(read_u32(fields.get(i..len_end)?)?).ok()?;
                i = len_end.checked_add(slen)?.checked_add(1)?;
            }
            "g" => {
                let slen = usize::from(*fields.get(i)?);
                i = i.checked_add(1)?.checked_add(slen)?.checked_add(1)?;
            }
            _ => break,
        }
    }
    None
}
