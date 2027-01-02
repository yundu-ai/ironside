#[cfg(all(feature = "http", feature = "mcp"))]
use super::*;

#[cfg(all(feature = "http", feature = "mcp"))]
mod cache_and_ttl;
#[cfg(all(feature = "http", feature = "mcp"))]
mod session_sse;

#[cfg(all(feature = "http", feature = "mcp"))]
use std::collections::HashMap;
#[cfg(all(feature = "http", feature = "mcp"))]
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

#[cfg(all(feature = "http", feature = "mcp"))]
use ironside_protocol::http::{
    HEADER_MCP_SESSION_ID, HttpGatewayConfig, HttpServerHandle, StaticTokenAuthenticator,
};
#[cfg(all(feature = "http", feature = "mcp"))]
use tokio::net::TcpStream;

#[cfg(all(feature = "http", feature = "mcp"))]
const TOKEN_AGENT_A: &str = "tok-mcp-agent-a";
#[cfg(all(feature = "http", feature = "mcp"))]
const TOKEN_AGENT_B: &str = "tok-mcp-agent-b";

#[cfg(all(feature = "http", feature = "mcp"))]
fn mcp_auth() -> StaticTokenAuthenticator {
    StaticTokenAuthenticator::new()
        .with_token(TOKEN_AGENT_A, Actor::agent("mcp-agent-a"))
        .with_token(TOKEN_AGENT_B, Actor::agent("mcp-agent-b"))
}

#[cfg(all(feature = "http", feature = "mcp"))]
async fn write_all_async(stream: &TcpStream, mut data: &[u8]) {
    while !data.is_empty() {
        stream.writable().await.expect("socket writable");
        match stream.try_write(data) {
            Ok(n) => data = &data[n..],
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => continue,
            Err(e) => panic!("tcp write error: {e}"),
        }
    }
}

#[cfg(all(feature = "http", feature = "mcp"))]
async fn read_some_async(stream: &TcpStream, timeout: Duration) -> Option<Vec<u8>> {
    let mut buf = [0u8; 4096];
    loop {
        tokio::time::timeout(timeout, stream.readable())
            .await
            .ok()?
            .ok()?;
        match stream.try_read(&mut buf) {
            Ok(0) => return None,
            Ok(n) => return Some(buf[..n].to_vec()),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => continue,
            Err(_) => return None,
        }
    }
}

#[cfg(all(feature = "http", feature = "mcp"))]
fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(all(feature = "http", feature = "mcp"))]
fn decode_chunked(mut input: &str) -> String {
    let mut out = String::new();
    while let Some((size_hex, rest)) = input.split_once("\r\n") {
        let size = usize::from_str_radix(size_hex.trim(), 16).unwrap_or(0);
        if size == 0 {
            break;
        }
        out.push_str(&rest[..size]);
        input = &rest[size + 2..];
    }
    out
}

#[cfg(all(feature = "http", feature = "mcp"))]
async fn raw_http(
    addr: SocketAddr,
    method: &str,
    path: &str,
    token: &str,
    extra_headers: &[(&str, &str)],
    body: Option<&str>,
) -> (u16, HashMap<String, String>, String) {
    let stream = TcpStream::connect(addr).await.expect("connect loopback");
    let body_bytes = body.unwrap_or("").as_bytes();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n"
    );
    for &(k, v) in extra_headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    if body.is_some() {
        req.push_str("Content-Type: application/json\r\n");
        req.push_str(&format!("Content-Length: {}\r\n", body_bytes.len()));
    }
    req.push_str("\r\n");
    write_all_async(&stream, req.as_bytes()).await;
    if !body_bytes.is_empty() {
        write_all_async(&stream, body_bytes).await;
    }

    let mut raw = Vec::new();
    while let Some(chunk) = read_some_async(&stream, Duration::from_secs(5)).await {
        raw.extend_from_slice(&chunk);
    }
    let text = String::from_utf8(raw).expect("valid utf-8 HTTP response");
    let (head, body_part) = text.split_once("\r\n\r\n").expect("HTTP head/body");
    let mut lines = head.lines();
    let status: u16 = lines
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let decoded = if headers
        .get("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
    {
        decode_chunked(body_part)
    } else {
        body_part.to_string()
    };
    (status, headers, decoded)
}

#[cfg(all(feature = "http", feature = "mcp"))]
struct McpSseClient {
    stream: TcpStream,
    raw_buf: Vec<u8>,
    chunked: bool,
    pending_buf: String,
    eof: bool,
    status: u16,
    headers: HashMap<String, String>,
}

#[cfg(all(feature = "http", feature = "mcp"))]
impl McpSseClient {
    async fn connect(
        addr: SocketAddr,
        path: &str,
        token: &str,
        extra_headers: &[(&str, &str)],
    ) -> Self {
        let stream = TcpStream::connect(addr).await.expect("connect loopback");
        let mut req = format!(
            "GET {path} HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {token}\r\nAccept: text/event-stream\r\n"
        );
        for &(k, v) in extra_headers {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        write_all_async(&stream, req.as_bytes()).await;

        let mut raw_buf = Vec::new();
        let header_end = loop {
            if let Some(pos) = find_bytes(&raw_buf, b"\r\n\r\n") {
                break pos;
            }
            let chunk = read_some_async(&stream, Duration::from_secs(5))
                .await
                .expect("EOF before SSE response headers");
            raw_buf.extend_from_slice(&chunk);
        };

        let head = String::from_utf8(raw_buf[..header_end].to_vec()).unwrap();
        raw_buf.drain(..header_end + 4);
        let mut lines = head.lines();
        let status: u16 = lines
            .next()
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        let mut headers = HashMap::new();
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
            }
        }
        let chunked = headers
            .get("transfer-encoding")
            .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));
        let mut client = Self {
            stream,
            raw_buf,
            chunked,
            pending_buf: String::new(),
            eof: false,
            status,
            headers,
        };
        client.drain_raw();
        client
    }

    fn drain_raw(&mut self) -> bool {
        let mut progressed = false;
        if self.chunked {
            while let Some(line_end) = find_bytes(&self.raw_buf, b"\r\n") {
                let size_str = std::str::from_utf8(&self.raw_buf[..line_end])
                    .unwrap()
                    .trim()
                    .split(';')
                    .next()
                    .unwrap_or("0");
                let size = usize::from_str_radix(size_str, 16).unwrap();
                if size == 0 {
                    if self.raw_buf.len() >= line_end + 4 {
                        self.raw_buf.drain(..line_end + 4);
                        self.eof = true;
                    }
                    break;
                }
                let needed = line_end + 2 + size + 2;
                if self.raw_buf.len() < needed {
                    break;
                }
                let payload = &self.raw_buf[line_end + 2..line_end + 2 + size];
                self.pending_buf.push_str(&String::from_utf8_lossy(payload));
                self.raw_buf.drain(..needed);
                progressed = true;
            }
        } else if !self.raw_buf.is_empty() {
            self.pending_buf
                .push_str(&String::from_utf8_lossy(&self.raw_buf));
            self.raw_buf.clear();
            progressed = true;
        }
        progressed
    }

    async fn next_json_message(&mut self, timeout: Duration) -> Option<Value> {
        let deadline = Instant::now() + timeout;
        loop {
            while let Some((end, consume)) = find_double_newline(&self.pending_buf) {
                let block = self.pending_buf[..end].to_string();
                self.pending_buf.drain(..consume);
                let mut data_lines = Vec::new();
                for raw_line in block.lines() {
                    let line = raw_line.trim_end_matches('\r');
                    if let Some(rest) = line.strip_prefix("data:") {
                        data_lines.push(rest.strip_prefix(' ').unwrap_or(rest).to_string());
                    }
                }
                if !data_lines.is_empty() {
                    let joined = data_lines.join("\n");
                    return Some(serde_json::from_str(&joined).expect("valid JSON-RPC SSE data"));
                }
            }
            if self.eof {
                return None;
            }
            let now = Instant::now();
            if now >= deadline {
                return None;
            }
            match read_some_async(&self.stream, deadline - now).await {
                Some(bytes) => {
                    self.raw_buf.extend_from_slice(&bytes);
                    self.drain_raw();
                }
                None => {
                    self.eof = true;
                    return None;
                }
            }
        }
    }
}

#[cfg(all(feature = "http", feature = "mcp"))]
fn find_double_newline(s: &str) -> Option<(usize, usize)> {
    let lf = s.find("\n\n").map(|i| (i, i + 2));
    let crlf = s.find("\r\n\r\n").map(|i| (i, i + 4));
    match (lf, crlf) {
        (Some(a), Some(b)) => Some(if a.0 <= b.0 { a } else { b }),
        (a, b) => a.or(b),
    }
}
