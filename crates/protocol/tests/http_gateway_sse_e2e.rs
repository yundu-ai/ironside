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

#[tokio::test]
async fn sse_live_patches_approval_update_last_event_id_catch_up_resync_heartbeat_and_shutdown() {
    let loopback = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    let kernel =
        AgentKernel::mount_with_config(CounterBoardApp::sample(), sse_kernel_config(16)).unwrap();
    let handle = KernelHandle::spawn(kernel);

    let server = HttpServerHandle::bind(
        loopback,
        handle.clone(),
        HttpGatewayConfig::new()
            .with_authenticator(test_auth())
            .with_sse_keep_alive_interval(Duration::from_millis(60))
            .with_sse_retry_ms(2500),
    )
    .await
    .expect("bind loopback SSE server");
    let addr = server.local_addr();

    // Baseline SemanticTree from HTTP before connecting SSE
    let (st, tree_val) = http_json(addr, "GET", "/v1/semantic/tree", AGENT_TOKEN, None).await;
    assert_eq!(st, 200);
    let mut local_tree: SemanticTree =
        serde_json::from_value(tree_val).expect("parse baseline tree");

    // 1. Connect SSE stream & check WHATWG headers + initial connected frame
    let mut client = AsyncSseClient::connect(addr, "/v1/events", AGENT_TOKEN, &[]).await;
    assert_eq!(
        client.headers.get("content-type").map(String::as_str),
        Some("text/event-stream; charset=utf-8")
    );
    assert_eq!(
        client.headers.get("cache-control").map(String::as_str),
        Some("no-cache, no-transform")
    );
    assert_eq!(
        client.headers.get("x-accel-buffering").map(String::as_str),
        Some("no")
    );

    let connected = client.next_event_frame().await.expect("connected frame");
    assert_eq!(connected.event.as_deref(), Some("connected"));
    assert_eq!(connected.id.as_deref(), Some("0"));
    assert_eq!(connected.retry, Some(2500));

    // 2. Dispatch 2 mutations and verify RFC 6902 patch application equals kernel snapshot byte-for-byte
    let patch_schema = export_core_schema(CoreSchemaName::RevisionPatch);
    for (idx, title) in [(1_u64, "First SSE Task"), (2_u64, "Second SSE Task")] {
        let body = json!({ "params": { "title": title } }).to_string();
        let (st, _) = http_json(
            addr,
            "POST",
            "/v1/actions/item.add",
            AGENT_TOKEN,
            Some(&body),
        )
        .await;
        assert_eq!(st, 200);

        let frame = client.next_event_frame().await.expect("patch frame");
        assert_eq!(frame.event.as_deref(), Some("patch"));
        assert_eq!(frame.id.as_deref(), Some(idx.to_string().as_str()));
        let patch_json = frame.data_json();
        validate_instance(&patch_schema, &patch_json).expect("RevisionPatch valid Draft 2020-12");
        let patch: RevisionPatch = serde_json::from_value(patch_json).unwrap();
        local_tree = apply_rfc6902_patch(&local_tree, &patch).expect("apply RFC 6902 patch");
        assert_eq!(local_tree, handle.snapshot().await.semantic_tree);
    }

    // 3. Destructive action triggers approval_update WITHOUT `id:` line (preserves Last-Event-ID = 2)
    let (st, _) = http_json(
        addr,
        "POST",
        "/v1/actions/item.delete",
        AGENT_TOKEN,
        Some(r#"{"params":{"id":1}}"#),
    )
    .await;
    assert_eq!(st, 202);
    let app_frame = client
        .next_event_frame()
        .await
        .expect("approval_update frame");
    assert_eq!(app_frame.event.as_deref(), Some("approval_update"));
    assert!(
        app_frame.id.is_none(),
        "approval_update must omit `id:` line to keep Last-Event-ID anchored to last patch revision"
    );
    assert_eq!(app_frame.data_json()["pending_approvals"], json!(1));

    // 4. Verify `: keep-alive` heartbeat comment arrives within short interval
    let mut saw_keep_alive = false;
    for _ in 0..5 {
        if let Some(frame) = client.next_frame().await
            && frame.comments.iter().any(|c| c.contains("keep-alive"))
        {
            saw_keep_alive = true;
            break;
        }
    }
    assert!(saw_keep_alive, "expected `: keep-alive` SSE comment frame");

    // 5. Disconnect, perform 2 more mutations offline, reconnect with `Last-Event-ID: 2`
    drop(client);
    for title in ["Offline Task 3", "Offline Task 4"] {
        let body = json!({ "params": { "title": title } }).to_string();
        let (st, _) = http_json(
            addr,
            "POST",
            "/v1/actions/item.add",
            AGENT_TOKEN,
            Some(&body),
        )
        .await;
        assert_eq!(st, 200);
    }

    let mut reconnected =
        AsyncSseClient::connect(addr, "/v1/events", AGENT_TOKEN, &[("Last-Event-ID", "2")]).await;
    for expected_rev in [3_u64, 4_u64] {
        let frame = reconnected
            .next_event_frame()
            .await
            .expect("catch-up patch");
        assert_eq!(frame.event.as_deref(), Some("patch"));
        assert_eq!(frame.id.as_deref(), Some(expected_rev.to_string().as_str()));
        let patch: RevisionPatch = serde_json::from_value(frame.data_json()).unwrap();
        local_tree = apply_rfc6902_patch(&local_tree, &patch).expect("apply catch-up patch");
    }
    assert_eq!(local_tree, handle.snapshot().await.semantic_tree);
    drop(reconnected);

    // 6. Reconnect via `?last_revision=3` fallback query parameter
    let mut query_client =
        AsyncSseClient::connect(addr, "/v1/events?last_revision=3", AGENT_TOKEN, &[]).await;
    let catchup4 = query_client
        .next_event_frame()
        .await
        .expect("query catch-up patch 4");
    assert_eq!(catchup4.event.as_deref(), Some("patch"));
    assert_eq!(catchup4.id.as_deref(), Some("4"));

    // 7. Graceful shutdown terminates active SSE stream promptly without hanging
    let shutdown_res = tokio::time::timeout(Duration::from_secs(3), server.shutdown_async())
        .await
        .expect("server shutdown completed promptly");
    shutdown_res.expect("clean server shutdown");
    assert!(
        query_client.next_event_frame().await.is_none(),
        "SSE stream closed on graceful shutdown"
    );
}

#[tokio::test]
async fn sse_window_overflow_emits_resync_then_resumes_live_patches() {
    let loopback = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    // Tiny action_log_capacity = 2 to force window eviction
    let kernel =
        AgentKernel::mount_with_config(CounterBoardApp::sample(), sse_kernel_config(2)).unwrap();
    let handle = KernelHandle::spawn(kernel);

    let server = HttpServerHandle::bind(
        loopback,
        handle.clone(),
        HttpGatewayConfig::new()
            .with_authenticator(test_auth())
            .with_sse_keep_alive_interval(Duration::from_secs(10)),
    )
    .await
    .expect("bind small-window server");
    let addr = server.local_addr();

    // Advance 4 revisions -> window holds only revisions 3..=4, evicting 1..=2
    for i in 1..=4 {
        let body = json!({ "params": { "title": format!("Overflow {i}") } }).to_string();
        let (st, _) = http_json(
            addr,
            "POST",
            "/v1/actions/item.add",
            AGENT_TOKEN,
            Some(&body),
        )
        .await;
        assert_eq!(st, 200);
    }

    let mut client =
        AsyncSseClient::connect(addr, "/v1/events", AGENT_TOKEN, &[("Last-Event-ID", "0")]).await;
    let resync = client.next_event_frame().await.expect("resync frame");
    assert_eq!(resync.event.as_deref(), Some("resync"));
    assert_eq!(resync.id.as_deref(), Some("4"));
    let resync_data = resync.data_json();
    assert_eq!(resync_data["reason"], json!("window_exceeded"));
    assert_eq!(resync_data["current_revision"], json!(4));
    validate_instance(
        &export_core_schema(CoreSchemaName::SemanticSummary),
        &resync_data["summary"],
    )
    .expect("resync summary matches Draft 2020-12");

    // Fetch fresh baseline tree at rev 4, then verify live rev 5 patch applies seamlessly
    let (_, tree_val) = http_json(addr, "GET", "/v1/semantic/tree", AGENT_TOKEN, None).await;
    let mut tree: SemanticTree = serde_json::from_value(tree_val).unwrap();
    assert_eq!(handle.snapshot().await.revision, Revision::new(4));

    let (st, _) = http_json(
        addr,
        "POST",
        "/v1/actions/item.add",
        AGENT_TOKEN,
        Some(r#"{"params":{"title":"After Resync"}}"#),
    )
    .await;
    assert_eq!(st, 200);

    let patch5_frame = client.next_event_frame().await.expect("live patch 5");
    assert_eq!(patch5_frame.event.as_deref(), Some("patch"));
    assert_eq!(patch5_frame.id.as_deref(), Some("5"));
    let patch5: RevisionPatch = serde_json::from_value(patch5_frame.data_json()).unwrap();
    tree = apply_rfc6902_patch(&tree, &patch5).expect("apply patch after resync");
    assert_eq!(tree, handle.snapshot().await.semantic_tree);

    drop(client);
    server.shutdown_async().await.expect("clean shutdown");
}

#[cfg(feature = "otel")]
#[tokio::test]
async fn sse_otel_bridge_records_connected_and_disconnected_events() {
    use ironside_protocol::otel::semconv::{EVENT_HTTP_SSE_CONNECTED, EVENT_HTTP_SSE_DISCONNECTED};
    use ironside_protocol::otel::{OtelResourceConfig, OtelTelemetryBundle};

    let harness = OtelTelemetryBundle::in_memory(OtelResourceConfig::new("sse-otel-test"));
    let loopback = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    let kernel =
        AgentKernel::mount_with_config(CounterBoardApp::sample(), sse_kernel_config(8)).unwrap();
    let handle = KernelHandle::spawn(kernel);

    let server = HttpServerHandle::bind(
        loopback,
        handle,
        HttpGatewayConfig::new()
            .with_authenticator(test_auth())
            .with_otel_bridge(harness.http_bridge()),
    )
    .await
    .expect("bind otel SSE server");
    let addr = server.local_addr();

    let mut client = AsyncSseClient::connect(addr, "/v1/events", AGENT_TOKEN, &[]).await;
    let connected = client.next_event_frame().await.expect("connected");
    assert_eq!(connected.event.as_deref(), Some("connected"));
    drop(client);

    server.shutdown_async().await.expect("shutdown");
    harness.flush().expect("flush");
    let spans = harness.finished_spans();
    let sse_span = spans
        .iter()
        .find(|s| s.name == "GET /v1/events")
        .expect("GET /v1/events span recorded");
    assert!(
        sse_span
            .events
            .iter()
            .any(|e| e.name == EVENT_HTTP_SSE_CONNECTED)
    );
    assert!(
        sse_span
            .events
            .iter()
            .any(|e| e.name == EVENT_HTTP_SSE_DISCONNECTED)
    );
    harness.shutdown().expect("shutdown otel");
}
