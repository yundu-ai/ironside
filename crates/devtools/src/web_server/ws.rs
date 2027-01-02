//! Minimal zero-dependency RFC 6455 WebSocket handshake (SHA-1 + Base64) and frame codec.

use std::io::{self, Read, Write};

use crate::inspector::encode_base64;

const WS_MAGIC_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const MAX_WS_MESSAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_CONTROL_PAYLOAD_BYTES: usize = 125;

/// Decoded WebSocket frame/message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum WsFrame {
    Text(String),
    Ping(Vec<u8>),
    Pong(Vec<u8>),
    Close { code: Option<u16>, reason: String },
}

/// WebSocket framing or transport error with RFC 6455 close status mapping.
#[derive(Debug)]
pub(super) enum WsError {
    Io,
    Protocol(&'static str),
    InvalidUtf8,
    MessageTooBig,
}

impl WsError {
    pub(super) fn close_code(&self) -> Option<u16> {
        match self {
            Self::Io => None,
            Self::Protocol(_) => Some(1002),
            Self::InvalidUtf8 => Some(1007),
            Self::MessageTooBig => Some(1009),
        }
    }

    pub(super) fn reason(&self) -> &'static str {
        match self {
            Self::Io => "io error",
            Self::Protocol(msg) => msg,
            Self::InvalidUtf8 => "invalid utf-8 payload",
            Self::MessageTooBig => "message exceeds 2 MiB limit",
        }
    }
}

impl From<io::Error> for WsError {
    fn from(_err: io::Error) -> Self {
        Self::Io
    }
}

/// Validates that `Sec-WebSocket-Key` is canonical standard Base64 decoding to 16 bytes (RFC 6455 §4.2.1).
pub(super) fn is_valid_ws_key(key: &str) -> bool {
    let bytes = key.trim().as_bytes();
    if bytes.len() != 24 || bytes[22] != b'=' || bytes[23] != b'=' {
        return false;
    }
    let mut last_val = 0u8;
    for &b in &bytes[..22] {
        let Some(val) = decode_base64_char(b) else {
            return false;
        };
        last_val = val;
    }
    // 16 bytes = 128 bits = 21*6 + 2 bits; the lower 4 bits of the 22nd sextet must be zero.
    (last_val & 0x0F) == 0
}

fn decode_base64_char(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Computes the RFC 6455 `Sec-WebSocket-Accept` response header value for `client_key`.
pub(super) fn compute_accept_key(client_key: &str) -> String {
    let mut input = Vec::with_capacity(client_key.len() + WS_MAGIC_GUID.len());
    input.extend_from_slice(client_key.trim().as_bytes());
    input.extend_from_slice(WS_MAGIC_GUID.as_bytes());
    let digest = sha1_digest(&input);
    encode_base64(&digest)
}

/// Writes an unmasked server-to-client WebSocket text frame (opcode `0x1`).
pub(super) fn write_ws_text_frame<W: Write>(writer: &mut W, payload: &str) -> io::Result<()> {
    write_ws_frame(writer, 0x81, payload.as_bytes())
}

/// Writes an unmasked server-to-client WebSocket Pong frame (opcode `0xA`).
pub(super) fn write_ws_pong_frame<W: Write>(writer: &mut W, payload: &[u8]) -> io::Result<()> {
    let capped = &payload[..payload.len().min(MAX_CONTROL_PAYLOAD_BYTES)];
    write_ws_frame(writer, 0x8A, capped)
}

/// Writes an unmasked server-to-client WebSocket Close frame (opcode `0x8`) with status code and reason.
pub(super) fn write_ws_close_frame<W: Write>(
    writer: &mut W,
    code: u16,
    reason: &str,
) -> io::Result<()> {
    let max_reason_bytes = MAX_CONTROL_PAYLOAD_BYTES - 2;
    let mut end = reason.len().min(max_reason_bytes);
    while end > 0 && !reason.is_char_boundary(end) {
        end -= 1;
    }
    let mut payload = Vec::with_capacity(2 + end);
    payload.extend_from_slice(&code.to_be_bytes());
    payload.extend_from_slice(&reason.as_bytes()[..end]);
    write_ws_frame(writer, 0x88, &payload)
}

fn write_ws_frame<W: Write>(writer: &mut W, first_byte: u8, payload: &[u8]) -> io::Result<()> {
    let len = payload.len();
    let mut header = Vec::with_capacity(10);
    header.push(first_byte);
    if len <= 125 {
        header.push(len as u8);
    } else if len <= u16::MAX as usize {
        header.push(126);
        header.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        header.push(127);
        header.extend_from_slice(&(len as u64).to_be_bytes());
    }
    writer.write_all(&header)?;
    writer.write_all(payload)?;
    writer.flush()
}

struct RawWsFrame {
    fin: bool,
    opcode: u8,
    data: Vec<u8>,
}

fn read_raw_frame<R: Read>(
    reader: &mut R,
    require_mask: bool,
) -> Result<Option<RawWsFrame>, WsError> {
    let mut head = [0u8; 2];
    match reader.read_exact(&mut head) {
        Ok(()) => {}
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            ) =>
        {
            return Ok(None);
        }
        Err(_) => return Err(WsError::Io),
    }

    if (head[0] & 0x70) != 0 {
        return Err(WsError::Protocol("non-zero RSV bits"));
    }

    let fin = (head[0] & 0x80) != 0;
    let opcode = head[0] & 0x0F;
    let masked = (head[1] & 0x80) != 0;
    let len7 = head[1] & 0x7F;

    if require_mask && !masked {
        return Err(WsError::Protocol("client frame must be masked"));
    }
    if !require_mask && masked {
        return Err(WsError::Protocol("server frame must be unmasked"));
    }

    let is_control = opcode >= 0x8;
    if is_control {
        if !fin {
            return Err(WsError::Protocol("control frame must not be fragmented"));
        }
        if len7 > MAX_CONTROL_PAYLOAD_BYTES as u8 {
            return Err(WsError::Protocol("control frame payload exceeds 125 bytes"));
        }
    }

    let payload_len = match len7 {
        0..=125 => u64::from(len7),
        126 => {
            let mut ext = [0u8; 2];
            reader.read_exact(&mut ext)?;
            u64::from(u16::from_be_bytes(ext))
        }
        _ => {
            let mut ext = [0u8; 8];
            reader.read_exact(&mut ext)?;
            let len = u64::from_be_bytes(ext);
            if (len & (1u64 << 63)) != 0 {
                return Err(WsError::Protocol("64-bit payload length has MSB set"));
            }
            len
        }
    };

    if payload_len > MAX_WS_MESSAGE_BYTES as u64 {
        return Err(WsError::MessageTooBig);
    }

    let mask = if masked {
        let mut m = [0u8; 4];
        reader.read_exact(&mut m)?;
        Some(m)
    } else {
        None
    };

    let mut data = vec![0u8; payload_len as usize];
    reader.read_exact(&mut data)?;
    if let Some(mask_bytes) = mask {
        for (i, byte) in data.iter_mut().enumerate() {
            *byte ^= mask_bytes[i % 4];
        }
    }

    Ok(Some(RawWsFrame { fin, opcode, data }))
}

/// Stateful RFC 6455 message decoder supporting fragmented text messages and interleaved control frames.
#[derive(Debug, Default)]
pub(super) struct WsMessageAssembler {
    fragment_buf: Option<Vec<u8>>,
}

impl WsMessageAssembler {
    /// Reads the next complete client-to-server WebSocket message or control frame.
    /// Returns `Ok(None)` on non-blocking `WouldBlock`/`TimedOut`.
    pub(super) fn read_message<R: Read>(
        &mut self,
        reader: &mut R,
    ) -> Result<Option<WsFrame>, WsError> {
        self.read_message_with_mask(reader, true)
    }

    fn read_message_with_mask<R: Read>(
        &mut self,
        reader: &mut R,
        require_mask: bool,
    ) -> Result<Option<WsFrame>, WsError> {
        loop {
            let Some(frame) = read_raw_frame(reader, require_mask)? else {
                return Ok(None);
            };

            match frame.opcode {
                0x8 => {
                    if frame.data.len() == 1 {
                        return Err(WsError::Protocol("invalid 1-byte close frame payload"));
                    }
                    let (code, reason) = if frame.data.is_empty() {
                        (None, String::new())
                    } else {
                        let code = u16::from_be_bytes([frame.data[0], frame.data[1]]);
                        let reason = String::from_utf8(frame.data[2..].to_vec())
                            .map_err(|_| WsError::InvalidUtf8)?;
                        (Some(code), reason)
                    };
                    return Ok(Some(WsFrame::Close { code, reason }));
                }
                0x9 => return Ok(Some(WsFrame::Ping(frame.data))),
                0xA => return Ok(Some(WsFrame::Pong(frame.data))),
                0x1 => {
                    if self.fragment_buf.is_some() {
                        return Err(WsError::Protocol(
                            "unexpected data frame during fragmented message",
                        ));
                    }
                    if frame.fin {
                        let text =
                            String::from_utf8(frame.data).map_err(|_| WsError::InvalidUtf8)?;
                        return Ok(Some(WsFrame::Text(text)));
                    }
                    self.fragment_buf = Some(frame.data);
                }
                0x0 => {
                    let Some(buf) = self.fragment_buf.as_mut() else {
                        return Err(WsError::Protocol("unexpected continuation frame"));
                    };
                    if buf.len().saturating_add(frame.data.len()) > MAX_WS_MESSAGE_BYTES {
                        self.fragment_buf = None;
                        return Err(WsError::MessageTooBig);
                    }
                    buf.extend_from_slice(&frame.data);
                    if frame.fin {
                        let assembled = self.fragment_buf.take().unwrap_or_default();
                        let text =
                            String::from_utf8(assembled).map_err(|_| WsError::InvalidUtf8)?;
                        return Ok(Some(WsFrame::Text(text)));
                    }
                }
                _ => return Err(WsError::Protocol("unknown or unsupported opcode")),
            }
        }
    }
}

/// Attempts to read a single client-to-server WebSocket message (including fragmented text).
#[cfg(test)]
pub(super) fn read_ws_frame<R: Read>(reader: &mut R) -> Result<Option<WsFrame>, WsError> {
    WsMessageAssembler::default().read_message(reader)
}

/// Attempts to read a single unmasked server-to-client WebSocket message (used in tests).
#[cfg(test)]
pub(super) fn read_ws_server_frame<R: Read>(reader: &mut R) -> Result<Option<WsFrame>, WsError> {
    WsMessageAssembler::default().read_message_with_mask(reader, false)
}

/// Pure-Rust FIPS 180-4 SHA-1 used exclusively for RFC 6455 `Sec-WebSocket-Accept` handshake.
pub(super) fn sha1_digest(data: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 80];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = [0u8; 20];
    out[0..4].copy_from_slice(&h0.to_be_bytes());
    out[4..8].copy_from_slice(&h1.to_be_bytes());
    out[8..12].copy_from_slice(&h2.to_be_bytes());
    out[12..16].copy_from_slice(&h3.to_be_bytes());
    out[16..20].copy_from_slice(&h4.to_be_bytes());
    out
}
