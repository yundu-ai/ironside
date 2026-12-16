#![cfg(feature = "http")]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

use ironside_core::agent::{
    ActionRisk, Actor, ActorKind, ActorSelector, CapabilityRule, Revision, RevisionPatch,
};
use ironside_core::semantic::{SemanticKey, SemanticTree};
use ironside_kernel::{
    AgentKernel, KernelConfig, KernelHandle, apply_rfc6902_patch, replay_action_log_ndjson,
};
use ironside_protocol::http::{
    CAP_ACTION_LOG_EXPORT, CAP_APPROVAL_READ, CAP_SEMANTIC_OBSERVE, CAP_SEMANTIC_SUBSCRIBE,
    HEADER_TRACEPARENT, HttpGatewayConfig, HttpServerHandle, StaticTokenAuthenticator,
};
use ironside_protocol::schema::{CoreSchemaName, export_core_schema, validate_instance};
use ironside_ui::todo_app::{TodoKernelApp, todo_default_kernel_config, todo_view_overrides};
use ironside_ui::{
    CellBuffer, KernelSurface, PointerButton, SemanticRenderMetrics, TerminalApp,
    TerminalColorMode, TerminalInput,
};
use serde_json::{Value, json};

const AGENT_TOKEN: &str = "todo-e2e-agent-token";
const TRACEPARENT: &str = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";

fn todo_http_kernel_config() -> KernelConfig {
    let mut cfg = todo_default_kernel_config();
    let agent = ActorSelector::Kind {
        kind: ActorKind::Agent,
    };
    for cap in [
        CAP_SEMANTIC_OBSERVE,
        CAP_SEMANTIC_SUBSCRIBE,
        CAP_APPROVAL_READ,
        CAP_ACTION_LOG_EXPORT,
    ] {
        cfg.policy.add_rule(
            CapabilityRule::allow(agent.clone())
                .with_action_pattern(cap)
                .with_max_risk(ActionRisk::Read),
        );
    }
    cfg
}

fn find_text_cell(buffer: &CellBuffer, needle: &str) -> Option<(u16, u16)> {
    let needle_chars: Vec<char> = needle.chars().collect();
    if needle_chars.is_empty() {
        return None;
    }
    for row in 0..buffer.height() {
        let mut cells: Vec<(usize, char)> = Vec::new();
        for col in 0..buffer.width() {
            let cell = buffer.get(col, row)?;
            if !cell.continuation {
                cells.push((col, cell.ch));
            }
        }
        for window in cells.windows(needle_chars.len()) {
            if window
                .iter()
                .zip(needle_chars.iter())
                .all(|((_, ch), expected)| ch == expected)
            {
                return Some((window[0].0 as u16, row as u16));
            }
        }
    }
    None
}

fn sync_http_request(
    addr: SocketAddr,
    method: &str,
    path: &str,
    token: Option<&str>,
    extra_headers: &[(&str, &str)],
    body: Option<&str>,
) -> (u16, HashMap<String, String>, String) {
    let mut stream = TcpStream::connect(addr).expect("connect loopback HTTP");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .unwrap();

    let body_bytes = body.unwrap_or("").as_bytes();
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
    if let Some(tok) = token {
        req.push_str(&format!("Authorization: Bearer {tok}\r\n"));
    }
    for &(k, v) in extra_headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    if body.is_some() {
        req.push_str("Content-Type: application/json\r\n");
        req.push_str(&format!("Content-Length: {}\r\n", body_bytes.len()));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).unwrap();
    if !body_bytes.is_empty() {
        stream.write_all(body_bytes).unwrap();
    }
    stream.flush().unwrap();

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let text = String::from_utf8(raw).expect("valid HTTP UTF-8");
    let (head, raw_body) = text.split_once("\r\n\r\n").expect("HTTP separator");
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
    let decoded_body = if headers
        .get("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
    {
        decode_chunked(raw_body)
    } else {
        raw_body.to_string()
    };
    (status, headers, decoded_body)
}

fn decode_chunked(mut input: &str) -> String {
    let mut out = String::new();
    while let Some((hex, rest)) = input.split_once("\r\n") {
        let len = usize::from_str_radix(hex.trim(), 16).unwrap_or(0);
        if len == 0 {
            break;
        }
        out.push_str(&rest[..len]);
        input = &rest[len + 2..];
    }
    out
}

struct SyncSseReader {
    reader: BufReader<TcpStream>,
    chunked: bool,
    buf: String,
}

impl SyncSseReader {
    fn connect(addr: SocketAddr, path: &str, token: &str) -> Self {
        let mut stream = TcpStream::connect(addr).expect("connect SSE");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {token}\r\nAccept: text/event-stream\r\n\r\n"
        );
        stream.write_all(req.as_bytes()).unwrap();
        stream.flush().unwrap();

        let mut reader = BufReader::new(stream);
        let mut status = String::new();
        reader.read_line(&mut status).unwrap();
        assert!(status.starts_with("HTTP/1.1 200"), "got `{status}`");

        let mut chunked = false;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let t = line.trim();
            if t.is_empty() {
                break;
            }
            if t.to_ascii_lowercase().starts_with("transfer-encoding:")
                && t.to_ascii_lowercase().contains("chunked")
            {
                chunked = true;
            }
        }
        Self {
            reader,
            chunked,
            buf: String::new(),
        }
    }

    fn read_chunk(&mut self) -> bool {
        if self.chunked {
            let mut size_line = String::new();
            if self.reader.read_line(&mut size_line).unwrap_or(0) == 0 {
                return false;
            }
            let size = usize::from_str_radix(size_line.trim(), 16).unwrap_or(0);
            if size == 0 {
                return false;
            }
            let mut chunk = vec![0u8; size];
            if self.reader.read_exact(&mut chunk).is_err() {
                return false;
            }
            let mut crlf = [0u8; 2];
            let _ = self.reader.read_exact(&mut crlf);
            self.buf.push_str(&String::from_utf8_lossy(&chunk));
            true
        } else {
            let mut tmp = [0u8; 1024];
            let n = self.reader.read(&mut tmp).unwrap_or(0);
            if n == 0 {
                return false;
            }
            self.buf.push_str(&String::from_utf8_lossy(&tmp[..n]));
            true
        }
    }

    /// Reads the next non-comment SSE event as `(event_name, id, data_json)`.
    fn next_event(&mut self) -> (String, Option<String>, Value) {
        loop {
            if let Some(pos) = self.buf.find("\n\n") {
                let block = self.buf[..pos].to_string();
                self.buf.drain(..pos + 2);
                let mut ev_name = None;
                let mut id = None;
                let mut data = Vec::new();
                for raw in block.lines() {
                    let line = raw.trim_end_matches('\r');
                    if line.starts_with(':') {
                        continue;
                    }
                    if let Some((k, v)) = line.split_once(':') {
                        let v = v.strip_prefix(' ').unwrap_or(v);
                        match k {
                            "event" => ev_name = Some(v.to_string()),
                            "id" => id = Some(v.to_string()),
                            "data" => data.push(v.to_string()),
                            _ => {}
                        }
                    }
                }
                if let Some(name) = ev_name {
                    let json_val: Value =
                        serde_json::from_str(&data.join("\n")).expect("valid SSE JSON");
                    return (name, id, json_val);
                }
                continue;
            }
            assert!(
                self.read_chunk(),
                "unexpected EOF while waiting for SSE event"
            );
        }
    }
}

#[test]
fn cross_surface_http_agent_and_terminal_approval_sse_and_ndjson_replay_e2e() {
    let kernel = AgentKernel::mount_with_config(
        TodoKernelApp::with_sample_items(),
        todo_http_kernel_config(),
    )
    .expect("mount TodoKernelApp");
    let handle = KernelHandle::spawn(kernel);

    // Attach offline Terminal surface sharing the exact same KernelHandle
    let (term_surface, term_sync) = KernelSurface::attach(
        handle.clone(),
        Actor::human("alice").with_session("terminal-e2e"),
        SemanticRenderMetrics::terminal(),
        todo_view_overrides(),
    );
    let term_wakes = Arc::new(AtomicUsize::new(0));
    let wakes_ref = Arc::clone(&term_wakes);
    let _term_sub = term_sync.bind_wakeup(move |_| {
        wakes_ref.fetch_add(1, Ordering::SeqCst);
    });
    let mut term = TerminalApp::new(term_surface, 92, 26, TerminalColorMode::TrueColor);

    // Spawn real loopback HTTP/SSE gateway on 127.0.0.1:0 (zero Tokio in ironside-ui!)
    let auth = StaticTokenAuthenticator::new().with_token(
        AGENT_TOKEN,
        Actor::agent("remote-http-agent").with_session("http-1"),
    );
    let server = HttpServerHandle::spawn_background(
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        handle.clone(),
        HttpGatewayConfig::new().with_authenticator(auth),
    )
    .expect("spawn background HTTP gateway");
    let addr = server.local_addr();

    // 1. Remote Agent fetches /openapi.json & /v1/semantic/summary + baseline /v1/semantic/tree
    let (st, _, openapi_raw) = sync_http_request(addr, "GET", "/openapi.json", None, &[], None);
    assert_eq!(st, 200);
    let openapi: Value = serde_json::from_str(&openapi_raw).unwrap();
    assert_eq!(openapi["openapi"], json!("3.1.0"));

    let (st, _, summary_raw) = sync_http_request(
        addr,
        "GET",
        "/v1/semantic/summary",
        Some(AGENT_TOKEN),
        &[],
        None,
    );
    assert_eq!(st, 200);
    validate_instance(
        &export_core_schema(CoreSchemaName::SemanticSummary),
        &serde_json::from_str(&summary_raw).unwrap(),
    )
    .expect("summary valid Draft 2020-12");

    let (st, _, tree_raw) = sync_http_request(
        addr,
        "GET",
        "/v1/semantic/tree",
        Some(AGENT_TOKEN),
        &[],
        None,
    );
    assert_eq!(st, 200);
    let mut client_tree: SemanticTree = serde_json::from_str(&tree_raw).unwrap();

    // 2. Establish /v1/events SSE stream
    let mut sse = SyncSseReader::connect(addr, "/v1/events", AGENT_TOKEN);
    let (ev, id, _) = sse.next_event();
    assert_eq!(ev, "connected");
    assert_eq!(id.as_deref(), Some("0"));

    // 3. Human focuses terminal input -> acquires EditLease on `todo/input` -> blocks HTTP todo.add (409)
    term.focus_next();
    let (st, hdrs, conflict_raw) = sync_http_request(
        addr,
        "POST",
        "/v1/actions/todo.add",
        Some(AGENT_TOKEN),
        &[],
        Some(r#"{"params":{"title":"Blocked by Terminal Lease"},"target":"todo/input"}"#),
    );
    assert_eq!(st, 409);
    assert_eq!(
        hdrs.get("content-type").map(String::as_str),
        Some("application/problem+json")
    );
    let conflict_json: Value = serde_json::from_str(&conflict_raw).unwrap();
    assert_eq!(conflict_json["code"], json!("lease_conflict"));

    // 4. Terminal moves focus away from `todo/input` releasing its EditLease
    term.focus_next();

    // 5. Remote HTTP Agent adds a todo item with W3C `traceparent` -> 200 OK + SSE patch #1
    let (st, hdrs, _) = sync_http_request(
        addr,
        "POST",
        "/v1/actions/todo.add",
        Some(AGENT_TOKEN),
        &[(HEADER_TRACEPARENT, TRACEPARENT)],
        Some(r#"{"params":{"title":"远端 HTTP 协同任务"}}"#),
    );
    assert_eq!(st, 200);
    assert_eq!(
        hdrs.get(HEADER_TRACEPARENT).map(String::as_str),
        Some(TRACEPARENT)
    );

    let (ev, id, patch1_val) = sse.next_event();
    assert_eq!(ev, "patch");
    assert_eq!(id.as_deref(), Some("1"));
    let patch1: RevisionPatch = serde_json::from_value(patch1_val).unwrap();
    client_tree = apply_rfc6902_patch(&client_tree, &patch1).expect("apply patch 1");
    assert_eq!(client_tree, handle.snapshot().wait().semantic_tree);

    // 6. Remote HTTP Agent submits destructive `todo.delete` -> 202 Accepted + Location + SSE approval_update
    let (st, hdrs, pending_raw) = sync_http_request(
        addr,
        "POST",
        "/v1/actions/todo.delete",
        Some(AGENT_TOKEN),
        &[(HEADER_TRACEPARENT, TRACEPARENT)],
        Some(r#"{"params":{"id":1},"target":"todo/list/item:1"}"#),
    );
    assert_eq!(st, 202);
    let location = hdrs
        .get("location")
        .expect("Location header on 202")
        .clone();
    assert_eq!(location, "/v1/approvals/1");
    let pending_json: Value = serde_json::from_str(&pending_raw).unwrap();
    assert_eq!(pending_json["state"], json!("pending_approval"));

    let (ev, id, app_update) = sse.next_event();
    assert_eq!(ev, "approval_update");
    assert!(id.is_none());
    assert_eq!(app_update["pending_approvals"], json!(1));

    // 7. Terminal surface wakes up, renders native approval panel, and human clicks `[批准]`
    assert!(term_wakes.load(Ordering::SeqCst) >= 1);
    assert!(term_sync.sync_if_dirty());
    assert!(term.flush_frame());
    let plain_pending = term.renderer().buffer().to_plain_text();
    assert!(plain_pending.contains("待人工审批"));
    assert!(plain_pending.contains("[批准]"));

    let (approve_col, approve_row) =
        find_text_cell(term.renderer().buffer(), "[批准]").expect("locate terminal approve button");
    term.handle_input(TerminalInput::Click {
        col: approve_col + 1,
        row: approve_row,
        button: PointerButton::Left,
    });

    // 8. HTTP SSE receives RFC 6902 patch #2 and all three views converge on Revision 2
    let (ev, id, patch2_val) = sse.next_event();
    assert_eq!(ev, "patch");
    assert_eq!(id.as_deref(), Some("2"));
    let patch2: RevisionPatch = serde_json::from_value(patch2_val).unwrap();
    client_tree = apply_rfc6902_patch(&client_tree, &patch2).expect("apply patch 2");

    let snap = handle.snapshot().wait();
    assert_eq!(snap.revision, Revision::new(2));
    assert_eq!(client_tree, snap.semantic_tree);
    assert!(
        client_tree
            .get_by_key(&SemanticKey::new("todo/list/item:1").unwrap())
            .is_none()
    );
    assert!(
        client_tree
            .get_by_key(&SemanticKey::new("todo/list/item:3").unwrap())
            .is_some()
    );

    let _ = term_sync.sync_if_dirty();
    let _ = term.flush_frame();
    let final_term = term.renderer().buffer().to_plain_text();
    assert!(!final_term.contains("体验 Ironside Agent Kernel"));
    assert!(!final_term.contains("待人工审批"));
    assert!(final_term.contains("远端 HTTP 协同任务"));

    // 9. Export NDJSON Action Log over HTTP, verify traceparent & deterministic offline replay
    let (st, hdrs, ndjson) =
        sync_http_request(addr, "GET", "/v1/action-log", Some(AGENT_TOKEN), &[], None);
    assert_eq!(st, 200);
    assert_eq!(
        hdrs.get("content-type").map(String::as_str),
        Some("application/x-ndjson; charset=utf-8")
    );
    assert!(ndjson.contains(TRACEPARENT));

    let replayed = replay_action_log_ndjson(
        TodoKernelApp::with_sample_items(),
        todo_http_kernel_config().with_human_attached(true),
        &ndjson,
    )
    .expect("offline deterministic replay matches");
    assert_eq!(replayed.revision(), snap.revision);
    assert_eq!(replayed.semantic_tree(), &snap.semantic_tree);

    drop(sse);
    server.shutdown().expect("graceful HTTP gateway shutdown");
}
