//! Minimal HTTP/1.1 router and WebSocket upgrade handler for the local DevTools web server.

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, TcpStream};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use ironside_debug::{clear_network_traces, clear_reactivity_graph};
use serde_json::{Value, json};

use crate::attach::set_highlighted_widget;

use super::DevToolsSharedState;
use super::ui_html::DEVTOOLS_HTML;
use super::ws::{
    WsFrame, WsMessageAssembler, compute_accept_key, is_valid_ws_key, write_ws_close_frame,
    write_ws_pong_frame, write_ws_text_frame,
};

const MAX_HTTP_BODY_BYTES: usize = 64 * 1024;
const MAX_HTTP_HEADERS: usize = 64;
const MAX_HTTP_HEADER_BYTES: usize = 16 * 1024;
const WS_POLL_INTERVAL: Duration = Duration::from_millis(40);

struct HttpRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

enum HttpReadError {
    Io,
    BadRequest,
    HeadersTooLarge,
}

enum WsHandshakeError {
    Forbidden(&'static str),
    UpgradeRequired,
    BadRequest(&'static str),
}

struct WsConnectionGuard {
    state: Arc<DevToolsSharedState>,
}

impl Drop for WsConnectionGuard {
    fn drop(&mut self) {
        self.state.release_ws_slot();
    }
}

/// Handles a single incoming TCP client (either HTTP REST/HTML or upgraded WebSocket session).
pub(super) fn handle_connection(mut stream: TcpStream, state: Arc<DevToolsSharedState>) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let req = match read_http_request(&mut stream) {
        Ok(Some(req)) => req,
        Ok(None) | Err(HttpReadError::Io) => return,
        Err(HttpReadError::BadRequest) => {
            let _ = write_http_response(
                &mut stream,
                400,
                "Bad Request",
                "text/plain; charset=utf-8",
                b"Malformed HTTP request",
            );
            return;
        }
        Err(HttpReadError::HeadersTooLarge) => {
            let _ = write_http_response(
                &mut stream,
                431,
                "Request Header Fields Too Large",
                "text/plain; charset=utf-8",
                b"Request headers exceed allowed limit",
            );
            return;
        }
    };

    let path_only = req.path.split('?').next().unwrap_or("/");
    if req.method == "GET" && path_only == "/ws" {
        handle_ws_upgrade(stream, &req.headers, state);
        return;
    }

    match (req.method.as_str(), path_only) {
        ("GET", "/") | ("GET", "/index.html") => {
            let _ = write_http_response(
                &mut stream,
                200,
                "OK",
                "text/html; charset=utf-8",
                DEVTOOLS_HTML.as_bytes(),
            );
        }
        ("GET", "/api/snapshot") => {
            let body = state.snapshot_json();
            let _ = write_http_response(
                &mut stream,
                200,
                "OK",
                "application/json; charset=utf-8",
                body.as_bytes(),
            );
        }
        ("POST", "/api/action") => {
            let result = apply_client_action(&req.body, &state);
            let payload = serde_json::to_string(&result).unwrap_or_else(|_| "{}".to_string());
            let _ = write_http_response(
                &mut stream,
                200,
                "OK",
                "application/json; charset=utf-8",
                payload.as_bytes(),
            );
        }
        _ => {
            let _ = write_http_response(
                &mut stream,
                404,
                "Not Found",
                "text/plain; charset=utf-8",
                b"Not Found",
            );
        }
    }
}

fn handle_ws_upgrade(
    mut stream: TcpStream,
    headers: &HashMap<String, String>,
    state: Arc<DevToolsSharedState>,
) {
    let ws_key = match validate_ws_handshake(headers) {
        Ok(key) => key,
        Err(WsHandshakeError::Forbidden(msg)) => {
            let _ = write_http_response(
                &mut stream,
                403,
                "Forbidden",
                "text/plain; charset=utf-8",
                msg.as_bytes(),
            );
            return;
        }
        Err(WsHandshakeError::UpgradeRequired) => {
            let _ = write_http_response_with_headers(
                &mut stream,
                426,
                "Upgrade Required",
                "text/plain; charset=utf-8",
                &[("Sec-WebSocket-Version", "13")],
                b"Unsupported or missing Sec-WebSocket-Version (expected 13)",
            );
            return;
        }
        Err(WsHandshakeError::BadRequest(msg)) => {
            let _ = write_http_response(
                &mut stream,
                400,
                "Bad Request",
                "text/plain; charset=utf-8",
                msg.as_bytes(),
            );
            return;
        }
    };

    if !state.try_acquire_ws_slot() {
        let _ = write_http_response(
            &mut stream,
            503,
            "Service Unavailable",
            "text/plain; charset=utf-8",
            b"Maximum concurrent WebSocket connections reached",
        );
        return;
    }

    let guard = WsConnectionGuard {
        state: Arc::clone(&state),
    };
    let accept = compute_accept_key(ws_key);
    let upgrade = format!(
        "HTTP/1.1 101 Switching Protocols\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    if stream.write_all(upgrade.as_bytes()).is_ok() && stream.flush().is_ok() {
        run_websocket_session(stream, state, guard);
    }
}

fn validate_ws_handshake(headers: &HashMap<String, String>) -> Result<&str, WsHandshakeError> {
    if let Some(origin) = headers.get("origin")
        && !is_loopback_origin(origin)
    {
        return Err(WsHandshakeError::Forbidden(
            "Non-loopback Origin is not allowed",
        ));
    }

    let has_ws_upgrade = headers.get("upgrade").is_some_and(|v| {
        v.split(',')
            .any(|t| t.trim().eq_ignore_ascii_case("websocket"))
    });
    if !has_ws_upgrade {
        return Err(WsHandshakeError::BadRequest(
            "Missing or invalid Upgrade header",
        ));
    }

    let has_conn_upgrade = headers.get("connection").is_some_and(|v| {
        v.split(',')
            .any(|t| t.trim().eq_ignore_ascii_case("upgrade"))
    });
    if !has_conn_upgrade {
        return Err(WsHandshakeError::BadRequest(
            "Missing or invalid Connection header",
        ));
    }

    let valid_version = headers
        .get("sec-websocket-version")
        .is_some_and(|v| v.trim() == "13");
    if !valid_version {
        return Err(WsHandshakeError::UpgradeRequired);
    }

    let Some(ws_key) = headers.get("sec-websocket-key") else {
        return Err(WsHandshakeError::BadRequest(
            "Missing Sec-WebSocket-Key header",
        ));
    };
    if !is_valid_ws_key(ws_key) {
        return Err(WsHandshakeError::BadRequest(
            "Invalid Sec-WebSocket-Key header",
        ));
    }

    Ok(ws_key.as_str())
}

/// Validates that an HTTP `Origin` header is an `http://` or `https://` loopback origin.
pub(super) fn is_loopback_origin(origin: &str) -> bool {
    let trimmed = origin.trim();
    let Some((scheme, authority)) = trimmed.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    if authority.is_empty()
        || authority
            .bytes()
            .any(|b| matches!(b, b'/' | b'?' | b'#' | b'@' | b' ' | b'\t'))
    {
        return false;
    }

    if let Some(rest) = authority.strip_prefix('[') {
        let Some((host, tail)) = rest.split_once(']') else {
            return false;
        };
        if !host.parse::<Ipv6Addr>().is_ok_and(|ip| ip.is_loopback()) {
            return false;
        }
        return tail.is_empty()
            || tail
                .strip_prefix(':')
                .is_some_and(|port| !port.is_empty() && port.parse::<u16>().is_ok());
    }

    let (host, port) = match authority.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    if let Some(p) = port
        && (p.is_empty() || p.parse::<u16>().is_err())
    {
        return false;
    }

    host.eq_ignore_ascii_case("localhost")
        || host.parse::<Ipv4Addr>().is_ok_and(|ip| ip.is_loopback())
}

fn run_websocket_session(
    mut stream: TcpStream,
    state: Arc<DevToolsSharedState>,
    _guard: WsConnectionGuard,
) {
    state.bump_revision();
    let _ = stream.set_read_timeout(Some(WS_POLL_INTERVAL));

    let mut assembler = WsMessageAssembler::default();
    let mut last_sent_rev = u64::MAX;
    let mut close_sent = false;

    while !state.shutdown.load(Ordering::Relaxed) {
        let current_rev = state.revision.load(Ordering::Acquire);
        if current_rev != last_sent_rev {
            let payload = state.snapshot_json();
            if write_ws_text_frame(&mut stream, &payload).is_err() {
                close_sent = true;
                break;
            }
            last_sent_rev = current_rev;
        }

        match assembler.read_message(&mut stream) {
            Ok(Some(WsFrame::Text(text))) => {
                let _ = apply_client_action(text.as_bytes(), &state);
            }
            Ok(Some(WsFrame::Ping(data))) => {
                if write_ws_pong_frame(&mut stream, &data).is_err() {
                    close_sent = true;
                    break;
                }
            }
            Ok(Some(WsFrame::Close { code, .. })) => {
                let _ = write_ws_close_frame(&mut stream, code.unwrap_or(1000), "");
                close_sent = true;
                break;
            }
            Ok(Some(WsFrame::Pong(_))) | Ok(None) => {}
            Err(err) => {
                if let Some(code) = err.close_code() {
                    let _ = write_ws_close_frame(&mut stream, code, err.reason());
                }
                close_sent = true;
                break;
            }
        }
    }

    if !close_sent && state.shutdown.load(Ordering::Relaxed) {
        let _ = write_ws_close_frame(&mut stream, 1001, "server shutting down");
    }
}

fn apply_client_action(body: &[u8], state: &DevToolsSharedState) -> Value {
    let parsed: Value = serde_json::from_slice(body).unwrap_or_else(|_| json!({}));
    let action = parsed.get("action").and_then(Value::as_str).unwrap_or("");
    match action {
        "clear_network" => {
            clear_network_traces();
            state.refresh_from_live_probes();
            json!({ "ok": true, "action": "clear_network" })
        }
        "clear_reactivity" => {
            clear_reactivity_graph();
            state.refresh_from_live_probes();
            json!({ "ok": true, "action": "clear_reactivity" })
        }
        "highlight" => {
            let widget_id = parsed.get("widget_id").and_then(Value::as_u64);
            set_highlighted_widget(widget_id);
            state.refresh_from_live_probes();
            json!({ "ok": true, "action": "highlight", "widget_id": widget_id })
        }
        "refresh" => {
            state.refresh_from_live_probes();
            json!({ "ok": true, "action": "refresh" })
        }
        other => json!({ "ok": false, "error": format!("unknown action `{other}`") }),
    }
}

fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    max_bytes: usize,
) -> Result<Option<String>, HttpReadError> {
    let mut buf = Vec::new();
    let n = reader
        .by_ref()
        .take((max_bytes + 1) as u64)
        .read_until(b'\n', &mut buf)
        .map_err(|_| HttpReadError::Io)?;
    if n == 0 {
        return Ok(None);
    }
    if buf.len() > max_bytes {
        return Err(HttpReadError::HeadersTooLarge);
    }
    String::from_utf8(buf)
        .map(Some)
        .map_err(|_| HttpReadError::BadRequest)
}

fn read_http_request(stream: &mut TcpStream) -> Result<Option<HttpRequest>, HttpReadError> {
    let mut reader = BufReader::new(stream);
    let Some(request_line) = read_bounded_line(&mut reader, MAX_HTTP_HEADER_BYTES)? else {
        return Ok(None);
    };
    let mut total_header_bytes = request_line.len();
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        return Err(HttpReadError::BadRequest);
    }
    let method = parts[0].to_string();
    let path = parts[1].to_string();

    let mut headers = HashMap::new();
    let mut header_count = 0usize;
    loop {
        let remaining = MAX_HTTP_HEADER_BYTES.saturating_sub(total_header_bytes);
        if remaining == 0 {
            return Err(HttpReadError::HeadersTooLarge);
        }
        let Some(line) = read_bounded_line(&mut reader, remaining)? else {
            break;
        };
        total_header_bytes += line.len();
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        header_count += 1;
        if header_count > MAX_HTTP_HEADERS {
            return Err(HttpReadError::HeadersTooLarge);
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            headers
                .entry(name.trim().to_ascii_lowercase())
                .and_modify(|existing: &mut String| {
                    existing.push_str(", ");
                    existing.push_str(value.trim());
                })
                .or_insert_with(|| value.trim().to_string());
        }
    }

    let content_len = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0)
        .min(MAX_HTTP_BODY_BYTES);
    let mut body = vec![0u8; content_len];
    if content_len > 0 {
        reader
            .read_exact(&mut body)
            .map_err(|_| HttpReadError::Io)?;
    }

    Ok(Some(HttpRequest {
        method,
        path,
        headers,
        body,
    }))
}

fn write_http_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    content_type: &str,
    body: &[u8],
) -> io::Result<()> {
    write_http_response_with_headers(stream, status, reason, content_type, &[], body)
}

fn write_http_response_with_headers(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    content_type: &str,
    extra_headers: &[(&str, &str)],
    body: &[u8],
) -> io::Result<()> {
    let mut header = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store\r\n\
         Connection: close\r\n",
        body.len()
    );
    for (name, value) in extra_headers {
        header.push_str(name);
        header.push_str(": ");
        header.push_str(value);
        header.push_str("\r\n");
    }
    header.push_str("\r\n");
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}
