//! MCP `2026-07-28` + JSON-RPC 2.0 read-only Inspector protocol dispatcher (ADR-0019 §5).
//!
//! Serves both human CLI/TUI tools (`ironside-inspector attach`) and headless AI Agents
//! (`ironside-inspector mcp-stdio`) using stateless MCP `2026-07-28` (`server/discover`, `_meta`
//! protocol version validation, `resultType`, `ToolAnnotations`, `structuredContent`) with legacy
//! `initialize` compatibility, without mutating business state or advancing `Revision`.

use std::sync::{Arc, Mutex};

use ironside_protocol::mcp::{
    ERR_UNSUPPORTED_PROTOCOL_VERSION, MCP_PROTOCOL_VERSION, MCP_SUPPORTED_VERSIONS,
    META_SERVER_INFO, validate_mcp_protocol_version,
};
use serde::Serialize;
use serde_json::{Value, json};

use crate::doctor::{FrameAnalyzer, TreeDoctor, UiDebugSnapshot, explain_frame};
use crate::inspector::frame_capture::{capture_frame_payload, capture_frame_tool_schema};
use crate::trace::{TraceRecord, export_chrome_trace_json, summarize_trace};

pub const URI_DEBUG_SUMMARY: &str = "ironside://debug/summary";
pub const URI_DEBUG_TREE: &str = "ironside://debug/tree";
pub const URI_DEBUG_DOCTOR: &str = "ironside://debug/doctor";
pub const URI_DEBUG_FRAMES: &str = "ironside://debug/frames";
pub const URI_DEBUG_EVENTS: &str = "ironside://debug/events";

/// Shared read-only inspection state backing [`handle_inspector_jsonrpc`].
#[derive(Debug, Clone, Default)]
pub struct InspectorRpcState {
    records: Arc<Mutex<Vec<TraceRecord>>>,
    snapshot: Arc<Mutex<Option<UiDebugSnapshot>>>,
    highlighted_widget: Arc<Mutex<Option<u64>>>,
}

impl InspectorRpcState {
    /// Creates an in-memory inspector state from captured trace records and an optional UI snapshot.
    pub fn new(records: Vec<TraceRecord>, snapshot: Option<UiDebugSnapshot>) -> Self {
        Self {
            records: Arc::new(Mutex::new(records)),
            snapshot: Arc::new(Mutex::new(snapshot)),
            highlighted_widget: Arc::new(Mutex::new(None)),
        }
    }

    /// Creates an inspector state sharing live snapshot and highlight slots with a running host.
    pub fn with_shared_slots(
        records: Vec<TraceRecord>,
        snapshot: Arc<Mutex<Option<UiDebugSnapshot>>>,
        highlighted_widget: Arc<Mutex<Option<u64>>>,
    ) -> Self {
        Self {
            records: Arc::new(Mutex::new(records)),
            snapshot,
            highlighted_widget,
        }
    }

    pub fn records(&self) -> Vec<TraceRecord> {
        self.records.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn snapshot(&self) -> Option<UiDebugSnapshot> {
        self.snapshot.lock().ok().and_then(|g| g.clone())
    }

    pub fn highlighted_widget(&self) -> Option<u64> {
        self.highlighted_widget.lock().ok().and_then(|g| *g)
    }

    /// Updates the visual debug highlight overlay target without mutating business state.
    pub fn set_highlighted_widget(&self, widget_id: Option<u64>) {
        if let Ok(mut guard) = self.highlighted_widget.lock() {
            *guard = widget_id;
        }
    }
}

fn err_response(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message.into() } })
}

fn summary_payload(state: &InspectorRpcState) -> Value {
    let records = state.records();
    json!({
        "total_events": records.len(),
        "dropped": ironside_debug::dropped_count(),
        "has_snapshot": state.snapshot().is_some(),
        "highlighted_widget": state.highlighted_widget(),
        "layers": summarize_trace(&records),
    })
}

fn tree_payload(state: &InspectorRpcState) -> Value {
    let snap = state.snapshot();
    json!({
        "available": snap.is_some(),
        "highlighted_widget": state.highlighted_widget(),
        "snapshot": snap,
    })
}

fn doctor_payload(
    state: &InspectorRpcState,
    override_snap: Option<&Value>,
) -> Result<Value, String> {
    let snapshot = match override_snap {
        Some(raw) => Some(
            serde_json::from_value::<UiDebugSnapshot>(raw.clone())
                .map_err(|err| format!("invalid `snapshot` argument: {err}"))?,
        ),
        None => state.snapshot(),
    };
    Ok(match snapshot {
        Some(snap) => {
            let findings = TreeDoctor::diagnose(&snap);
            json!({
                "snapshot_available": true,
                "widget_count": snap.widget_count,
                "finding_count": findings.len(),
                "findings": findings,
            })
        }
        None => json!({
            "snapshot_available": false,
            "widget_count": 0,
            "finding_count": 0,
            "findings": [],
        }),
    })
}

fn filter_records(records: &[TraceRecord], params: &Value) -> Vec<TraceRecord> {
    let layer = params.get("layer").and_then(Value::as_str);
    let kind = params.get("kind").and_then(Value::as_str);
    let severity = params.get("severity").and_then(Value::as_str);
    let frame_id = params.get("frame_id").and_then(Value::as_u64);
    let needle = params
        .get("target_contains")
        .and_then(Value::as_str)
        .map(str::to_ascii_lowercase);
    let limit = params
        .get("limit")
        .and_then(Value::as_u64)
        .map(|n| n as usize);

    let iter = records.iter().filter(|rec| {
        layer.is_none_or(|e| rec.layer.eq_ignore_ascii_case(e))
            && kind.is_none_or(|e| rec.kind.eq_ignore_ascii_case(e))
            && severity.is_none_or(|e| rec.severity.eq_ignore_ascii_case(e))
            && frame_id.is_none_or(|e| rec.frame_id == e)
            && needle
                .as_deref()
                .is_none_or(|n| rec.target.to_ascii_lowercase().contains(n))
    });
    match limit {
        Some(n) => iter.take(n).cloned().collect(),
        None => iter.cloned().collect(),
    }
}

fn resolve_frame_id(records: &[TraceRecord], params: &Value) -> u64 {
    params
        .get("frame_id")
        .and_then(Value::as_u64)
        .unwrap_or_else(|| records.iter().map(|r| r.frame_id).max().unwrap_or(0))
}

fn parse_widget_id_param(params: &Value) -> Result<Option<u64>, &'static str> {
    match params.get("widget_id") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .map(Some)
            .ok_or("`widget_id` must be an unsigned integer or null"),
    }
}

fn server_info_json() -> Value {
    json!({ "name": "ironside-inspector", "version": env!("CARGO_PKG_VERSION") })
}

fn ok_response(id: Value, mut result: Value) -> Value {
    if let Some(obj) = result.as_object_mut() {
        obj.entry("resultType".to_string())
            .or_insert_with(|| json!("complete"));
        let meta = obj.entry("_meta".to_string()).or_insert_with(|| json!({}));
        if let Some(meta_obj) = meta.as_object_mut() {
            meta_obj
                .entry(META_SERVER_INFO.to_string())
                .or_insert_with(server_info_json);
        }
    }
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn err_response_with_data(id: Value, code: i64, message: impl Into<String>, data: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message.into(), "data": data } })
}

fn handle_discover(id: Value) -> Value {
    ok_response(
        id,
        json!({
            "supportedVersions": MCP_SUPPORTED_VERSIONS,
            "capabilities": { "resources": {}, "tools": {} },
            "instructions": "Read-only Ironside UI Debug Inspector (MCP 2026-07-28). Read ironside://debug/* resources or invoke debug.* tools to diagnose layout, focus, accessibility, and frame performance."
        }),
    )
}

fn handle_initialize(id: Value) -> Value {
    ok_response(
        id,
        json!({
            "protocolVersion": MCP_PROTOCOL_VERSION,
            "supportedVersions": MCP_SUPPORTED_VERSIONS,
            "serverInfo": server_info_json(),
            "capabilities": { "resources": {}, "tools": {} },
        }),
    )
}

fn handle_resources_list(id: Value) -> Value {
    let entries = [
        (
            URI_DEBUG_SUMMARY,
            "Debug Summary",
            "Per-layer event counts, durations, and active inspector metadata",
        ),
        (
            URI_DEBUG_TREE,
            "UI Debug Tree Snapshot",
            "Latest headless UiDebugSnapshot capturing widget geometry, focus, hover, and semantics",
        ),
        (
            URI_DEBUG_DOCTOR,
            "UI Tree Doctor Report",
            "Automated layout, focus, and accessibility findings produced by TreeDoctor",
        ),
        (
            URI_DEBUG_FRAMES,
            "Frame Performance Reports",
            "Per-frame stage timings, draw calls, jank flags, and signal storm detection",
        ),
        (
            URI_DEBUG_EVENTS,
            "Captured Debug Events",
            "Structured TraceRecord stream from the active Debug Mode ring buffer",
        ),
    ];
    let resources: Vec<Value> = entries
        .into_iter()
        .map(|(uri, name, description)| {
            json!({ "uri": uri, "name": name, "description": description, "mimeType": "application/json" })
        })
        .collect();
    ok_response(id, json!({ "resources": resources }))
}

fn handle_resources_read(state: &InspectorRpcState, id: Value, params: &Value) -> Value {
    let Some(uri) = params.get("uri").and_then(Value::as_str) else {
        return err_response(id, -32602, "resources/read requires string `uri`");
    };
    let payload = match uri {
        URI_DEBUG_SUMMARY => summary_payload(state),
        URI_DEBUG_TREE => tree_payload(state),
        URI_DEBUG_DOCTOR => match doctor_payload(state, None) {
            Ok(val) => val,
            Err(err) => return err_response(id, -32603, err),
        },
        URI_DEBUG_FRAMES => json!({ "frames": FrameAnalyzer::analyze(&state.records()) }),
        URI_DEBUG_EVENTS => json!({ "events": state.records() }),
        other => return err_response(id, -32002, format!("unknown debug resource URI `{other}`")),
    };
    let text = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
    ok_response(
        id,
        json!({ "contents": [{ "uri": uri, "mimeType": "application/json", "text": text }] }),
    )
}

fn read_only_annotations(title: &str) -> Value {
    json!({
        "title": title,
        "readOnlyHint": true,
        "destructiveHint": false,
        "idempotentHint": true,
        "openWorldHint": false
    })
}

fn handle_tools_list(id: Value) -> Value {
    let tools = json!([
        {
            "name": "debug.diagnose_tree",
            "title": "Diagnose UI Tree",
            "description": "Run TreeDoctor layout, focus, and accessibility diagnostics on the latest UiDebugSnapshot (read-only)",
            "inputSchema": { "type": "object", "properties": { "snapshot": { "type": "object" } } },
            "annotations": read_only_annotations("Diagnose UI Tree")
        },
        {
            "name": "debug.query_events",
            "title": "Query Debug Events",
            "description": "Filter captured TraceRecords by layer, kind, severity, frame_id, target_contains, or limit (read-only)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "layer": { "type": "string" },
                    "kind": { "type": "string" },
                    "severity": { "type": "string" },
                    "frame_id": { "type": "integer", "minimum": 0 },
                    "target_contains": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1 }
                }
            },
            "annotations": read_only_annotations("Query Debug Events")
        },
        {
            "name": "debug.explain_frame",
            "title": "Explain Frame Causal Chain",
            "description": "Build a causal span tree, narrative, and anomaly list for a specific frame_id (read-only)",
            "inputSchema": { "type": "object", "properties": { "frame_id": { "type": "integer", "minimum": 0 } } },
            "annotations": read_only_annotations("Explain Frame Causal Chain")
        },
        {
            "name": "debug.export_perfetto",
            "title": "Export Perfetto Trace",
            "description": "Export captured trace records as Perfetto / Chrome Trace Event Format JSON (read-only)",
            "inputSchema": { "type": "object", "properties": { "frame_id": { "type": "integer", "minimum": 0 } } },
            "annotations": read_only_annotations("Export Perfetto Trace")
        },
        {
            "name": "debug.highlight_widget",
            "title": "Highlight Widget Overlay",
            "description": "Highlight or clear a widget ID in the debug overlay without mutating business state or advancing Revision",
            "inputSchema": { "type": "object", "properties": { "widget_id": { "type": ["integer", "null"], "minimum": 0 } } },
            "annotations": read_only_annotations("Highlight Widget Overlay")
        },
        capture_frame_tool_schema(read_only_annotations("Capture Frame RGBA Snapshot"))
    ]);
    ok_response(id, json!({ "tools": tools }))
}

fn tool_text_result(id: Value, text: String) -> Value {
    ok_response(
        id,
        json!({ "content": [{ "type": "text", "text": text }], "isError": false }),
    )
}

fn tool_json_result<T: Serialize>(id: Value, value: &T) -> Value {
    let text = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".to_string());
    let structured = serde_json::to_value(value).unwrap_or(Value::Null);
    ok_response(
        id,
        json!({
            "content": [{ "type": "text", "text": text }],
            "structuredContent": structured,
            "isError": false
        }),
    )
}

fn apply_highlight(state: &InspectorRpcState, params: &Value) -> Result<Value, &'static str> {
    let widget_id = parse_widget_id_param(params)?;
    state.set_highlighted_widget(widget_id);
    Ok(json!({ "highlighted_widget": widget_id, "read_only": true }))
}

fn handle_tools_call(state: &InspectorRpcState, id: Value, params: &Value) -> Value {
    let Some(name) = params.get("name").and_then(Value::as_str) else {
        return err_response(id, -32602, "tools/call requires string `name`");
    };
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    match name {
        "debug.diagnose_tree" => match doctor_payload(state, args.get("snapshot")) {
            Ok(payload) => tool_json_result(id, &payload),
            Err(err) => err_response(id, -32602, err),
        },
        "debug.query_events" => {
            let filtered = filter_records(&state.records(), &args);
            tool_json_result(id, &json!({ "count": filtered.len(), "events": filtered }))
        }
        "debug.explain_frame" => {
            let records = state.records();
            let frame_id = resolve_frame_id(&records, &args);
            tool_json_result(id, &explain_frame(&records, frame_id))
        }
        "debug.export_perfetto" => {
            let filtered = filter_records(&state.records(), &args);
            tool_text_result(id, export_chrome_trace_json(&filtered))
        }
        "debug.highlight_widget" => match apply_highlight(state, &args) {
            Ok(payload) => tool_json_result(id, &payload),
            Err(err) => err_response(id, -32602, err),
        },
        "debug.capture_frame" => tool_json_result(id, &capture_frame_payload()),
        other => err_response(
            id,
            -32601,
            format!("unknown read-only debug tool `{other}`"),
        ),
    }
}

/// Dispatches a single MCP `2026-07-28` or direct JSON-RPC 2.0 read-only Inspector request.
pub fn handle_inspector_jsonrpc(state: &InspectorRpcState, request_line: &str) -> Value {
    let req: Value = match serde_json::from_str(request_line) {
        Ok(val) => val,
        Err(err) => return err_response(Value::Null, -32700, format!("parse error: {err}")),
    };
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let Some(method) = req.get("method").and_then(Value::as_str) else {
        return err_response(
            id,
            -32600,
            "invalid JSON-RPC request: missing string `method`",
        );
    };
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    if let Err(requested) = validate_mcp_protocol_version(&params) {
        return err_response_with_data(
            id,
            ERR_UNSUPPORTED_PROTOCOL_VERSION,
            format!("unsupported MCP protocol version `{requested}`"),
            json!({
                "supported": MCP_SUPPORTED_VERSIONS,
                "requested": requested,
            }),
        );
    }

    match method {
        // MCP 2026-07-28 stateless discovery + standard surface (with legacy `initialize` compat)
        "server/discover" => handle_discover(id),
        "initialize" => handle_initialize(id),
        "notifications/initialized" => ok_response(id, json!({})),
        "resources/list" => handle_resources_list(id),
        "resources/read" => handle_resources_read(state, id, &params),
        "tools/list" => handle_tools_list(id),
        "tools/call" => handle_tools_call(state, id, &params),

        // Direct JSON-RPC 2.0 shorthand surface
        "ping" => ok_response(
            id,
            json!({
                "ok": true,
                "event_count": state.records().len(),
                "has_snapshot": state.snapshot().is_some(),
                "highlighted_widget": state.highlighted_widget(),
            }),
        ),
        "debug/summary" => ok_response(id, summary_payload(state)),
        "debug/events" => ok_response(
            id,
            json!({ "events": filter_records(&state.records(), &params) }),
        ),
        "debug/frames" => ok_response(
            id,
            json!({ "frames": FrameAnalyzer::analyze(&state.records()) }),
        ),
        "debug/doctor" => match doctor_payload(state, params.get("snapshot")) {
            Ok(payload) => ok_response(id, payload),
            Err(err) => err_response(id, -32602, err),
        },
        "debug/tree" => ok_response(id, tree_payload(state)),
        "debug/explain_frame" => {
            let records = state.records();
            let frame_id = resolve_frame_id(&records, &params);
            ok_response(id, json!(explain_frame(&records, frame_id)))
        }
        "debug/perfetto" => {
            let filtered = filter_records(&state.records(), &params);
            ok_response(
                id,
                json!({ "event_count": filtered.len(), "perfetto_json": export_chrome_trace_json(&filtered) }),
            )
        }
        "debug/highlight" => match apply_highlight(state, &params) {
            Ok(payload) => ok_response(id, payload),
            Err(err) => err_response(id, -32602, err),
        },
        "debug/capture_frame" => ok_response(id, capture_frame_payload()),
        other => err_response(id, -32601, format!("unknown read-only method: {other}")),
    }
}
