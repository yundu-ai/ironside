//! JSON-RPC 2.0 message types, error codes, and newline-delimited frame codec.

use std::io::{BufRead, Write};

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const JSONRPC_VERSION: &str = "2.0";

/// Maximum permitted byte length of a single newline-delimited JSON-RPC frame (4 MiB).
pub const MAX_JSON_RPC_LINE_BYTES: usize = 4 * 1024 * 1024;

/// JSON-RPC 2.0 specification reserved error codes (`-32700`, `-32600 ..= -32603`).
pub const ERR_PARSE_ERROR: i64 = -32700;
pub const ERR_INVALID_REQUEST: i64 = -32600;
pub const ERR_METHOD_NOT_FOUND: i64 = -32601;
pub const ERR_INVALID_PARAMS: i64 = -32602;
pub const ERR_INTERNAL_ERROR: i64 = -32603;

/// Ironside deterministic application error codes in the JSON-RPC 2.0 server error range (`-32000 ..= -32099`).
pub const ERR_PERMISSION_DENIED: i64 = -32001;
pub const ERR_REVISION_CONFLICT: i64 = -32002;
pub const ERR_LEASE_CONFLICT: i64 = -32003;
pub const ERR_TARGET_NOT_FOUND: i64 = -32004;
pub const ERR_APPROVAL_ERROR: i64 = -32005;
pub const ERR_SCHEMA_VALIDATION: i64 = -32006;

/// JSON-RPC 2.0 request or notification (`id: None` denotes a notification).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Value>,
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcNotification {
    pub jsonrpc: String,
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

impl JsonRpcNotification {
    pub fn new(method: impl Into<String>, params: Option<Value>) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_string(),
            method: method.into(),
            params,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcError {
    pub code: i64,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

impl JsonRpcResponse {
    pub fn ok(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: Value, code: i64, message: impl Into<String>, data: Option<Value>) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id,
            result: None,
            error: Some(JsonRpcError {
                code,
                message: message.into(),
                data,
            }),
        }
    }
}

/// Reads the next non-empty line-delimited frame bounded to at most `max_bytes` payload bytes
/// (excluding the trailing `\n`), skipping blank lines and returning `Ok(None)` at EOF.
///
/// Uses `fill_buf` / `consume` so a corrupted or malicious stream without `\n` cannot trigger
/// unbounded allocation; returns `io::ErrorKind::InvalidData` immediately once `max_bytes` is
/// exceeded.
pub fn read_json_line_bounded(
    reader: &mut impl BufRead,
    max_bytes: usize,
) -> std::io::Result<Option<String>> {
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let mut eof = false;
        loop {
            let available = match reader.fill_buf() {
                Ok(slice) => slice,
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(err) => return Err(err),
            };
            if available.is_empty() {
                eof = true;
                break;
            }
            if let Some(nl_pos) = available.iter().position(|&b| b == b'\n') {
                if buf.len().saturating_add(nl_pos) > max_bytes {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        format!("JSON-RPC line exceeds maximum allowed size of {max_bytes} bytes"),
                    ));
                }
                buf.extend_from_slice(&available[..nl_pos]);
                reader.consume(nl_pos + 1);
                break;
            }
            if buf.len().saturating_add(available.len()) > max_bytes {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("JSON-RPC line exceeds maximum allowed size of {max_bytes} bytes"),
                ));
            }
            let consumed = available.len();
            buf.extend_from_slice(available);
            reader.consume(consumed);
        }

        if eof && buf.is_empty() {
            return Ok(None);
        }

        let line = String::from_utf8(std::mem::take(&mut buf))
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            return Ok(Some(trimmed.to_string()));
        }
        if eof {
            return Ok(None);
        }
    }
}

/// Reads the next non-empty line-delimited frame bounded to [`MAX_JSON_RPC_LINE_BYTES`], skipping
/// blank lines and returning `Ok(None)` at EOF.
pub fn read_json_line(reader: &mut impl BufRead) -> std::io::Result<Option<String>> {
    read_json_line_bounded(reader, MAX_JSON_RPC_LINE_BYTES)
}

/// Serializes `message` as a single NDJSON line and flushes `writer` immediately.
pub fn write_json_line<T: Serialize>(writer: &mut impl Write, message: &T) -> std::io::Result<()> {
    let encoded = serde_json::to_string(message)
        .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
    writer.write_all(encoded.as_bytes())?;
    writer.write_all(b"\n")?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use std::io::{self, BufReader, Cursor, Read};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    struct CountingRepeatReader {
        byte: u8,
        bytes_read: Arc<AtomicUsize>,
    }

    impl Read for CountingRepeatReader {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            buf.fill(self.byte);
            self.bytes_read.fetch_add(buf.len(), Ordering::Relaxed);
            Ok(buf.len())
        }
    }

    #[test]
    fn read_json_line_bounded_reads_normal_lines_and_eof_without_newline() {
        let input = "\n   \r\n{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\r\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"eof\"}";
        let mut reader = BufReader::with_capacity(8, Cursor::new(input.as_bytes()));

        let first = read_json_line_bounded(&mut reader, 64).expect("first line");
        assert_eq!(
            first.as_deref(),
            Some("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}")
        );

        let second = read_json_line_bounded(&mut reader, 64).expect("second line without newline");
        assert_eq!(
            second.as_deref(),
            Some("{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"eof\"}")
        );

        let third = read_json_line_bounded(&mut reader, 64).expect("eof");
        assert_eq!(third, None);
    }

    #[test]
    fn read_json_line_bounded_accepts_exact_limit_and_rejects_one_over() {
        let exact_with_nl = "1234567890\n";
        let mut r1 = BufReader::with_capacity(4, Cursor::new(exact_with_nl.as_bytes()));
        assert_eq!(
            read_json_line_bounded(&mut r1, 10).unwrap().as_deref(),
            Some("1234567890")
        );

        let exact_eof = "1234567890";
        let mut r2 = BufReader::with_capacity(4, Cursor::new(exact_eof.as_bytes()));
        assert_eq!(
            read_json_line_bounded(&mut r2, 10).unwrap().as_deref(),
            Some("1234567890")
        );

        let one_over = "12345678901\n";
        let mut r3 = BufReader::with_capacity(4, Cursor::new(one_over.as_bytes()));
        let err = read_json_line_bounded(&mut r3, 10).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn read_json_line_bounded_rejects_unbounded_stream_without_draining_it() {
        let bytes_read = Arc::new(AtomicUsize::new(0));
        let infinite = CountingRepeatReader {
            byte: b'x',
            bytes_read: Arc::clone(&bytes_read),
        };
        let mut reader = BufReader::with_capacity(32, infinite);

        let err = read_json_line_bounded(&mut reader, 64).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        // Should stop as soon as buffer exceeds 64 bytes (at most 3 chunks of 32 bytes = 96 bytes).
        assert!(
            bytes_read.load(Ordering::Relaxed) <= 96,
            "reader consumed too many bytes from unbounded stream: {}",
            bytes_read.load(Ordering::Relaxed)
        );
    }

    #[test]
    fn read_json_line_bounded_rejects_oversized_whitespace_and_invalid_utf8() {
        let spaces = vec![b' '; 128];
        let mut r_ws = BufReader::with_capacity(16, Cursor::new(spaces));
        let err = read_json_line_bounded(&mut r_ws, 32).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);

        let bad_utf8 = vec![0xff, 0xfe, b'\n'];
        let mut r_utf8 = BufReader::new(Cursor::new(bad_utf8));
        let err = read_json_line_bounded(&mut r_utf8, 32).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }
}
