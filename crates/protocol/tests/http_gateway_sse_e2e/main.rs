#![cfg(feature = "http")]

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    CapabilityPolicy, CapabilityRule, Revision, RevisionPatch,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{
    AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, KernelHandle, apply_rfc6902_patch,
};
use ironside_protocol::http::{
    CAP_APPROVAL_READ, CAP_SEMANTIC_OBSERVE, CAP_SEMANTIC_SUBSCRIBE, HttpGatewayConfig,
    HttpServerHandle, StaticTokenAuthenticator,
};
use ironside_protocol::schema::{CoreSchemaName, export_core_schema, validate_instance};
use serde_json::{Value, json};
use tokio::net::TcpStream;

mod part_1;

async fn write_all_async(stream: &TcpStream, mut data: &[u8]) {
    while !data.is_empty() {
        stream.writable().await.expect("socket writable");
        match stream.try_write(data) {
            Ok(n) => data = &data[n..],
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
            Err(e) => panic!("tcp write error: {e}"),
        }
    }
}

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
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
            Err(_) => return None,
        }
    }
}

const AGENT_TOKEN: &str = "sse-agent-token";
const HUMAN_TOKEN: &str = "sse-human-token";

struct CounterBoardApp {
    items: Vec<(u64, String)>,
    next_id: u64,
}

impl CounterBoardApp {
    fn sample() -> Self {
        Self {
            items: vec![(1, "Initial Item".into())],
            next_id: 2,
        }
    }
}

impl KernelApp for CounterBoardApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("ironside.sse.test", "SSE Board", "0.4.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "item.add",
                "Add Item",
                "Add an item",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": { "title": { "type": "string", "minLength": 1 } },
                    "required": ["title"],
                    "additionalProperties": false
                }),
            ),
            ActionDescriptor::new(
                "item.delete",
                "Delete Item",
                "Delete an item (requires approval)",
                ActionRisk::Destructive,
                json!({
                    "type": "object",
                    "properties": { "id": { "type": "integer", "minimum": 1 } },
                    "required": ["id"],
                    "additionalProperties": false
                }),
            ),
        ]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "item.add" => {
                let title = request.params["title"].as_str().unwrap().to_string();
                let id = self.next_id;
                self.next_id += 1;
                self.items.push((id, title.clone()));
                Ok(json!({ "id": id, "title": title }))
            }
            "item.delete" => {
                let id = request.params["id"].as_u64().unwrap();
                self.items.retain(|(k, _)| *k != id);
                Ok(json!({ "deleted": id }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("board")?, SemanticRole::Document)
                .with_label("SSE Board"),
        )?;
        let list = b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("board/list")?, SemanticRole::List),
        )?;
        for (id, title) in &self.items {
            b.add_child(
                list,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("board/list/item:{id}"))?,
                    SemanticRole::ListItem,
                )
                .with_label(title.clone()),
            )?;
        }
        b.build()
    }
}

fn sse_kernel_config(log_capacity: usize) -> KernelConfig {
    let agent = ActorSelector::Kind {
        kind: ActorKind::Agent,
    };
    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(agent.clone())
                .with_action_pattern("item.*")
                .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(agent.clone())
                .with_action_pattern("item.*")
                .with_min_risk(ActionRisk::Destructive),
        )
        .with_rule(
            CapabilityRule::allow(agent.clone())
                .with_action_pattern(CAP_SEMANTIC_OBSERVE)
                .with_max_risk(ActionRisk::Read),
        )
        .with_rule(
            CapabilityRule::allow(agent.clone())
                .with_action_pattern(CAP_SEMANTIC_SUBSCRIBE)
                .with_max_risk(ActionRisk::Read),
        )
        .with_rule(
            CapabilityRule::allow(agent)
                .with_action_pattern(CAP_APPROVAL_READ)
                .with_max_risk(ActionRisk::Read),
        );
    KernelConfig::default()
        .with_policy(policy)
        .with_human_attached(true)
        .with_action_log_capacity(log_capacity)
}

fn test_auth() -> StaticTokenAuthenticator {
    StaticTokenAuthenticator::new()
        .with_token(AGENT_TOKEN, Actor::agent("sse-agent"))
        .with_token(HUMAN_TOKEN, Actor::human("alice"))
}

#[derive(Debug, Clone)]
struct SseFrame {
    event: Option<String>,
    id: Option<String>,
    retry: Option<u64>,
    data: Vec<String>,
    comments: Vec<String>,
}

impl SseFrame {
    fn data_json(&self) -> Value {
        serde_json::from_str(&self.data.join("\n")).expect("valid JSON in SSE data")
    }
}

struct AsyncSseClient {
    stream: TcpStream,
    raw_buf: Vec<u8>,
    chunked: bool,
    pending_buf: String,
    eof: bool,
    headers: HashMap<String, String>,
}

impl AsyncSseClient {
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
                .expect("EOF before HTTP response headers");
            raw_buf.extend_from_slice(&chunk);
        };

        let head = String::from_utf8(raw_buf[..header_end].to_vec()).expect("valid HTTP head");
        raw_buf.drain(..header_end + 4);

        let mut lines = head.lines();
        let status_line = lines.next().expect("HTTP status line");
        assert!(
            status_line.starts_with("HTTP/1.1 200"),
            "expected 200 SSE, got `{status_line}`"
        );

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
            headers,
        };
        client.drain_raw_into_pending();
        client
    }

    fn drain_raw_into_pending(&mut self) -> bool {
        let mut progressed = false;
        if self.chunked {
            while let Some(line_end) = find_bytes(&self.raw_buf, b"\r\n") {
                let size_str = std::str::from_utf8(&self.raw_buf[..line_end])
                    .expect("chunk size utf8")
                    .trim()
                    .split(';')
                    .next()
                    .unwrap_or("0");
                let size = usize::from_str_radix(size_str, 16).expect("valid chunk hex");
                if size == 0 {
                    if self.raw_buf.len() >= line_end + 4 {
                        self.raw_buf.drain(..line_end + 4);
                        self.eof = true;
                    }
                    break;
                }
                let total_needed = line_end + 2 + size + 2;
                if self.raw_buf.len() < total_needed {
                    break;
                }
                let payload = &self.raw_buf[line_end + 2..line_end + 2 + size];
                self.pending_buf.push_str(&String::from_utf8_lossy(payload));
                self.raw_buf.drain(..total_needed);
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

    async fn read_next_chunk(&mut self) -> bool {
        if self.eof {
            return false;
        }
        loop {
            if self.drain_raw_into_pending() {
                return true;
            }
            if self.eof {
                return false;
            }
            match read_some_async(&self.stream, Duration::from_secs(5)).await {
                Some(bytes) => {
                    self.raw_buf.extend_from_slice(&bytes);
                }
                None => {
                    self.eof = true;
                    return false;
                }
            }
        }
    }

    async fn next_frame(&mut self) -> Option<SseFrame> {
        loop {
            if let Some(pos) = find_double_newline(&self.pending_buf) {
                let raw_block = self.pending_buf[..pos.0].to_string();
                self.pending_buf.drain(..pos.1);
                let frame = parse_sse_block(&raw_block);
                if frame.event.is_some()
                    || !frame.data.is_empty()
                    || !frame.comments.is_empty()
                    || frame.id.is_some()
                {
                    return Some(frame);
                }
                continue;
            }
            if !self.read_next_chunk().await {
                return None;
            }
        }
    }

    async fn next_event_frame(&mut self) -> Option<SseFrame> {
        while let Some(frame) = self.next_frame().await {
            if frame.event.is_some() || !frame.data.is_empty() {
                return Some(frame);
            }
        }
        None
    }
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn find_double_newline(s: &str) -> Option<(usize, usize)> {
    let lf = s.find("\n\n").map(|i| (i, i + 2));
    let crlf = s.find("\r\n\r\n").map(|i| (i, i + 4));
    match (lf, crlf) {
        (Some(a), Some(b)) => Some(if a.0 <= b.0 { a } else { b }),
        (a, b) => a.or(b),
    }
}

fn parse_sse_block(block: &str) -> SseFrame {
    let mut frame = SseFrame {
        event: None,
        id: None,
        retry: None,
        data: Vec::new(),
        comments: Vec::new(),
    };
    for raw_line in block.lines() {
        let line = raw_line.trim_end_matches('\r');
        if let Some(comment) = line.strip_prefix(':') {
            frame.comments.push(comment.trim().to_string());
        } else if let Some((field, value)) = line.split_once(':') {
            let val = value.strip_prefix(' ').unwrap_or(value);
            match field {
                "event" => frame.event = Some(val.to_string()),
                "id" => frame.id = Some(val.to_string()),
                "retry" => frame.retry = val.parse::<u64>().ok(),
                "data" => frame.data.push(val.to_string()),
                _ => {}
            }
        }
    }
    frame
}

async fn http_json(
    addr: SocketAddr,
    method: &str,
    path: &str,
    token: &str,
    body: Option<&str>,
) -> (u16, Value) {
    let stream = TcpStream::connect(addr).await.expect("connect loopback");
    let body_bytes = body.unwrap_or("").as_bytes();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n"
    );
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
    let text = String::from_utf8(raw).expect("valid HTTP UTF-8");
    let (head, body_part) = text.split_once("\r\n\r\n").expect("HTTP head/body");
    let status: u16 = head
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let is_chunked = head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked");
    let decoded = if is_chunked {
        decode_chunked_str(body_part)
    } else {
        body_part.to_string()
    };
    let val = serde_json::from_str(&decoded)
        .unwrap_or_else(|e| panic!("invalid JSON ({status}): {e} body={decoded}"));
    (status, val)
}

fn decode_chunked_str(mut input: &str) -> String {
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
