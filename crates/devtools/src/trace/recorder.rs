//! `.ironside-trace` NDJSON recording/reading, per-layer summaries, and Perfetto / Chrome Trace export.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;

use ironside_debug::{DebugEvent, DebugLayer, DebugSink, DebugValue};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value, json};

fn default_severity() -> String {
    "debug".to_string()
}

/// Converts a typed [`DebugValue`] into a [`serde_json::Value`].
pub fn debug_value_to_json(value: &DebugValue) -> Value {
    match value {
        DebugValue::Bool(b) => Value::Bool(*b),
        DebugValue::Int(i) => json!(i),
        DebugValue::Float(f) => Number::from_f64(*f)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        DebugValue::Text(s) => Value::String(s.clone()),
    }
}

/// Serde-serializable mirror of [`DebugEvent`] stored one JSON object per line in `.ironside-trace`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceRecord {
    pub seq: u64,
    pub timestamp_us: u64,
    pub layer: String,
    pub kind: String,
    #[serde(default = "default_severity")]
    pub severity: String,
    #[serde(default)]
    pub frame_id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_span_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace_id: Option<String>,
    pub target: String,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_us: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<(String, Value)>,
}

impl TraceRecord {
    /// Looks up the first structured field with key `name`.
    pub fn field(&self, name: &str) -> Option<&Value> {
        self.fields
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value)
    }

    /// Extracts the numeric sample value for counter records (`kind == "counter"`).
    pub fn counter_value(&self) -> Option<f64> {
        if let Some(val) = self.field("value") {
            if let Some(f) = val.as_f64() {
                return Some(f);
            }
            if let Some(i) = val.as_i64() {
                return Some(i as f64);
            }
            if let Some(u) = val.as_u64() {
                return Some(u as f64);
            }
        }
        self.detail.trim().parse::<f64>().ok()
    }
}

impl From<&DebugEvent> for TraceRecord {
    fn from(event: &DebugEvent) -> Self {
        let fields = event
            .fields
            .iter()
            .map(|(k, v)| (k.clone(), debug_value_to_json(v)))
            .collect();
        Self {
            seq: event.seq,
            timestamp_us: event.timestamp_us,
            layer: event.layer.as_str().to_string(),
            kind: event.kind.as_str().to_string(),
            severity: event.severity.as_str().to_string(),
            frame_id: event.frame_id,
            span_id: event.span_id,
            parent_span_id: event.parent_span_id,
            trace_id: event.trace_id.clone(),
            target: event.target.clone(),
            detail: event.detail.clone(),
            duration_us: event.duration_us,
            fields,
        }
    }
}

impl From<DebugEvent> for TraceRecord {
    fn from(event: DebugEvent) -> Self {
        Self::from(&event)
    }
}

/// Streaming NDJSON recorder implementing [`DebugSink`] for `.ironside-trace` files.
pub struct TraceRecorder<W: Write> {
    writer: W,
    written: usize,
}

impl TraceRecorder<BufWriter<File>> {
    /// Creates or truncates an `.ironside-trace` file at `path`.
    pub fn to_file(path: impl AsRef<Path>) -> io::Result<Self> {
        let file = File::create(path)?;
        Ok(Self::new(BufWriter::new(file)))
    }
}

impl<W: Write> TraceRecorder<W> {
    /// Wraps any [`Write`] target as an NDJSON trace recorder.
    pub fn new(writer: W) -> Self {
        Self { writer, written: 0 }
    }

    /// Writes a single [`TraceRecord`] as one NDJSON line.
    pub fn record(&mut self, record: &TraceRecord) -> io::Result<()> {
        let line = serde_json::to_string(record)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        writeln!(self.writer, "{line}")?;
        self.written += 1;
        Ok(())
    }

    /// Flushes the underlying writer.
    pub fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }

    /// Returns the number of records successfully written.
    pub fn written_count(&self) -> usize {
        self.written
    }

    pub fn into_inner(self) -> W {
        self.writer
    }
}

impl<W: Write> DebugSink for TraceRecorder<W> {
    fn on_events(&mut self, events: &[DebugEvent]) {
        for event in events {
            let record = TraceRecord::from(event);
            let _ = self.record(&record);
        }
        let _ = self.flush();
    }
}

/// Serializes a slice of [`TraceRecord`] entries to `.ironside-trace` NDJSON text.
pub fn write_trace_ndjson(records: &[TraceRecord]) -> Result<String, serde_json::Error> {
    let mut out = String::new();
    for record in records {
        let line = serde_json::to_string(record)?;
        out.push_str(&line);
        out.push('\n');
    }
    Ok(out)
}

/// Parses `.ironside-trace` NDJSON content into [`TraceRecord`] entries.
pub fn read_trace_ndjson(input: &str) -> Result<Vec<TraceRecord>, String> {
    let mut records = Vec::new();
    for (idx, line) in input.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let record: TraceRecord = serde_json::from_str(trimmed)
            .map_err(|err| format!("invalid trace NDJSON at line {}: {err}", idx + 1))?;
        records.push(record);
    }
    Ok(records)
}

/// Reads and parses an `.ironside-trace` file from disk.
pub fn read_trace_ndjson_file(path: impl AsRef<Path>) -> Result<Vec<TraceRecord>, String> {
    let raw = fs::read_to_string(path.as_ref())
        .map_err(|err| format!("failed to read `{}`: {err}", path.as_ref().display()))?;
    read_trace_ndjson(&raw)
}

/// Maps a canonical [`DebugLayer`] name to its stable Perfetto thread lane ID (`tid`).
pub fn layer_tid(layer: &str) -> u32 {
    match layer.to_ascii_lowercase().as_str() {
        "reactivity" => 1,
        "core" => 2,
        "kernel" => 3,
        "engine" => 4,
        "layout" => 5,
        "scene" => 6,
        "render" => 7,
        "platform" => 8,
        "widget" => 9,
        "protocol" => 10,
        "plugin" => 11,
        _ => 99,
    }
}

fn build_event_args(rec: &TraceRecord) -> Value {
    let mut args = Map::new();
    args.insert("seq".into(), json!(rec.seq));
    args.insert("layer".into(), json!(rec.layer));
    args.insert("kind".into(), json!(rec.kind));
    args.insert("severity".into(), json!(rec.severity));
    args.insert("frame_id".into(), json!(rec.frame_id));
    args.insert("target".into(), json!(rec.target));
    args.insert("detail".into(), json!(rec.detail));
    if let Some(span_id) = rec.span_id {
        args.insert("span_id".into(), json!(span_id));
    }
    if let Some(parent_span_id) = rec.parent_span_id {
        args.insert("parent_span_id".into(), json!(parent_span_id));
    }
    if let Some(trace_id) = &rec.trace_id {
        args.insert("trace_id".into(), json!(trace_id));
    }
    for (key, value) in &rec.fields {
        if !args.contains_key(key) {
            args.insert(key.clone(), value.clone());
        } else {
            args.insert(format!("field.{key}"), value.clone());
        }
    }
    Value::Object(args)
}

fn emit_thread_metadata(trace_events: &mut Vec<Value>, records: &[TraceRecord]) {
    trace_events.push(json!({
        "name": "process_name",
        "ph": "M",
        "pid": 1,
        "args": { "name": "ironside" },
    }));
    for layer in DebugLayer::ALL {
        let name = layer.as_str();
        trace_events.push(json!({
            "name": "thread_name",
            "ph": "M",
            "pid": 1,
            "tid": layer_tid(name),
            "args": { "name": format!("ironside.{name}") },
        }));
    }
    if records.iter().any(|rec| layer_tid(&rec.layer) == 99) {
        trace_events.push(json!({
            "name": "thread_name",
            "ph": "M",
            "pid": 1,
            "tid": 99,
            "args": { "name": "ironside.custom" },
        }));
    }
}

fn emit_causal_flow_arrows(trace_events: &mut Vec<Value>, records: &[TraceRecord]) {
    let mut by_frame: BTreeMap<u64, Vec<&TraceRecord>> = BTreeMap::new();
    for rec in records {
        if rec.frame_id != 0 && !rec.kind.eq_ignore_ascii_case("counter") {
            by_frame.entry(rec.frame_id).or_default().push(rec);
        }
    }

    for (frame_id, mut group) in by_frame {
        if group.len() < 2 {
            continue;
        }
        group.sort_by_key(|rec| (rec.timestamp_us, rec.seq));
        let flow_name = format!("frame#{frame_id}");
        for pair in group.windows(2) {
            let prev = pair[0];
            let next = pair[1];
            let start_ts = prev.timestamp_us;
            let end_ts = next.timestamp_us.max(start_ts);
            trace_events.push(json!({
                "name": flow_name,
                "cat": "frame.flow",
                "ph": "s",
                "id": frame_id,
                "ts": start_ts,
                "pid": 1,
                "tid": layer_tid(&prev.layer),
            }));
            trace_events.push(json!({
                "name": flow_name,
                "cat": "frame.flow",
                "ph": "f",
                "bp": "e",
                "id": frame_id,
                "ts": end_ts,
                "pid": 1,
                "tid": layer_tid(&next.layer),
            }));
        }
    }
}

/// Exports [`TraceRecord`] entries as Chrome Trace Event Format JSON (`{"traceEvents": [...]}`)
/// directly openable in Perfetto (`ui.perfetto.dev`) and `chrome://tracing`.
///
/// Emits:
/// - Thread & process metadata (`ph: "M"`, `name: "thread_name"`) mapping each [`DebugLayer`]
///   to a dedicated Perfetto lane
/// - Counter tracks (`ph: "C"`) for `counter` events
/// - Complete spans (`ph: "X"`) for timed events with full structured fields & span/trace metadata
/// - Thread-scoped instant events (`ph: "i"`, `s: "t"`) for untimed events
/// - Causal flow arrows (`ph: "s"` -> `"f"`, `cat: "frame.flow"`) connecting sequential events
///   within the same non-zero `frame_id`
pub fn export_chrome_trace_json(records: &[TraceRecord]) -> String {
    let mut trace_events: Vec<Value> = Vec::with_capacity(records.len() * 2 + 16);
    emit_thread_metadata(&mut trace_events, records);

    for rec in records {
        let tid = layer_tid(&rec.layer);

        if rec.kind.eq_ignore_ascii_case("counter") {
            let value = rec.counter_value().unwrap_or(0.0);
            let mut counter_args = Map::new();
            let numeric = Number::from_f64(value)
                .map(Value::Number)
                .unwrap_or_else(|| json!(0.0));
            counter_args.insert(rec.target.clone(), numeric);
            trace_events.push(json!({
                "name": rec.target,
                "cat": rec.layer,
                "ph": "C",
                "ts": rec.timestamp_us,
                "pid": 1,
                "tid": tid,
                "args": Value::Object(counter_args),
            }));
            continue;
        }

        let name = format!("{}:{}", rec.kind, rec.target);
        let args = build_event_args(rec);

        let ev = match rec.duration_us {
            Some(dur) => json!({
                "name": name,
                "cat": rec.layer,
                "ph": "X",
                "ts": rec.timestamp_us,
                "dur": dur,
                "pid": 1,
                "tid": tid,
                "args": args,
            }),
            None => json!({
                "name": name,
                "cat": rec.layer,
                "ph": "i",
                "s": "t",
                "ts": rec.timestamp_us,
                "pid": 1,
                "tid": tid,
                "args": args,
            }),
        };
        trace_events.push(ev);
    }

    emit_causal_flow_arrows(&mut trace_events, records);

    let doc = json!({
        "displayTimeUnit": "ms",
        "traceEvents": trace_events,
    });
    serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{\"traceEvents\":[]}".to_string())
}

/// Aggregated per-layer statistics over a sequence of [`TraceRecord`] entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerSummary {
    pub layer: String,
    pub event_count: usize,
    pub timed_count: usize,
    pub total_duration_us: u64,
    pub max_duration_us: u64,
}

/// Computes per-layer counts and duration totals sorted alphabetically by layer name.
pub fn summarize_trace(records: &[TraceRecord]) -> Vec<LayerSummary> {
    let mut by_layer: BTreeMap<String, LayerSummary> = BTreeMap::new();

    for rec in records {
        let entry = by_layer
            .entry(rec.layer.clone())
            .or_insert_with(|| LayerSummary {
                layer: rec.layer.clone(),
                event_count: 0,
                timed_count: 0,
                total_duration_us: 0,
                max_duration_us: 0,
            });
        entry.event_count += 1;
        if let Some(dur) = rec.duration_us {
            entry.timed_count += 1;
            entry.total_duration_us = entry.total_duration_us.saturating_add(dur);
            entry.max_duration_us = entry.max_duration_us.max(dur);
        }
    }

    by_layer.into_values().collect()
}
