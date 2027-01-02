//! Multi-format log & Ironside Action Log NDJSON parser, Live Tail incremental reader, JSON field
//! tree builder, and Markdown incident report generator for `log-studio`.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::Path;

use ironside_core::style::Color;
use ironside_widget::{TableRowData, TreeNode};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const MAX_LOADED_LINES: usize = 50_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

impl LogLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Warn => "WARN",
            Self::Info => "INFO",
            Self::Debug => "DEBUG",
            Self::Trace => "TRACE",
        }
    }

    pub fn color(self) -> Color {
        match self {
            Self::Error => Color::rgb(244, 63, 94),
            Self::Warn => Color::rgb(245, 158, 11),
            Self::Info => Color::rgb(56, 189, 248),
            Self::Debug => Color::rgb(167, 139, 250),
            Self::Trace => Color::rgb(148, 163, 184),
        }
    }

    pub fn parse_hint(raw: &str) -> Self {
        let up = raw.trim().to_ascii_uppercase();
        if up.contains("ERR") || up.contains("FATAL") || up.contains("CRIT") || up.contains("DENY")
        {
            Self::Error
        } else if up.contains("WARN") || up.contains("PENDING") || up.contains("TIMEOUT") {
            Self::Warn
        } else if up.contains("DEBUG") {
            Self::Debug
        } else if up.contains("TRACE") {
            Self::Trace
        } else {
            Self::Info
        }
    }
}

/// Extracted metadata when a log line matches Ironside's `ActionLogEntry` NDJSON format.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionAuditMeta {
    pub seq: u64,
    pub revision_before: u64,
    pub revision_after: u64,
    pub actor: String,
    pub action: String,
    pub outcome: String,
}

/// Single parsed log line stored in memory for virtualized browsing and forensic inspection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedEntry {
    pub line_no: usize,
    pub timestamp: String,
    pub level: LogLevel,
    pub source: String,
    pub message: String,
    pub raw: String,
    pub json_fields: Option<Value>,
    pub action_meta: Option<ActionAuditMeta>,
}

impl ParsedEntry {
    pub fn to_table_row(&self, bookmarked: bool) -> TableRowData {
        let mark = if bookmarked { "★" } else { "" };
        TableRowData::new(
            self.line_no.to_string(),
            vec![
                format!("{:>6}", self.line_no),
                mark.to_string(),
                self.timestamp.clone(),
                self.level.as_str().to_string(),
                self.source.clone(),
                truncate_chars(&self.message, 120),
            ],
        )
    }
}

/// Parses a single raw log line (Ironside Action Log NDJSON, structured JSON, or plain text).
pub fn parse_log_line(line_no: usize, raw: &str) -> ParsedEntry {
    let trimmed = raw.trim();
    if trimmed.starts_with('{')
        && trimmed.ends_with('}')
        && let Ok(val) = serde_json::from_str::<Value>(trimmed)
    {
        return parse_json_entry(line_no, raw, val);
    }
    parse_text_entry(line_no, raw)
}

fn parse_json_entry(line_no: usize, raw: &str, val: Value) -> ParsedEntry {
    // Check for Ironside ActionLogEntry NDJSON shape first.
    if let (Some(seq), Some(action), Some(rev_before), Some(rev_after)) = (
        val.get("seq").and_then(Value::as_u64),
        val.get("action").and_then(Value::as_str),
        val.get("revision_before").and_then(Value::as_u64),
        val.get("revision_after").and_then(Value::as_u64),
    ) {
        let actor_id = val
            .get("actor")
            .and_then(|a| a.get("id"))
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        let actor_kind = val
            .get("actor")
            .and_then(|a| a.get("kind"))
            .and_then(Value::as_str)
            .unwrap_or("actor");
        let outcome = val
            .get("outcome")
            .map(|o| {
                o.get("status")
                    .or_else(|| o.get("kind"))
                    .and_then(Value::as_str)
                    .map(ToString::to_string)
                    .unwrap_or_else(|| compact_value(o))
            })
            .unwrap_or_else(|| "unknown".to_string());
        let level = LogLevel::parse_hint(&outcome);
        let tick = val.get("tick").and_then(Value::as_u64).unwrap_or(seq);
        let actor = format!("{actor_kind}:{actor_id}");
        let action_name = action.to_string();
        let message =
            format!("action={action_name} rev {rev_before}->{rev_after} outcome={outcome}");
        return ParsedEntry {
            line_no,
            timestamp: format!("tick:{tick}"),
            level,
            source: actor.clone(),
            message,
            raw: raw.to_string(),
            json_fields: Some(val),
            action_meta: Some(ActionAuditMeta {
                seq,
                revision_before: rev_before,
                revision_after: rev_after,
                actor,
                action: action_name,
                outcome,
            }),
        };
    }

    let timestamp = first_str(&val, &["timestamp", "ts", "time", "@timestamp"])
        .unwrap_or_else(|| "-".to_string());
    let level_raw = first_str(&val, &["level", "severity", "lvl"]).unwrap_or_else(|| "INFO".into());
    let source = first_str(
        &val,
        &["target", "module", "service", "logger", "component"],
    )
    .unwrap_or_else(|| "json".to_string());
    let message = first_str(&val, &["message", "msg", "event", "error"])
        .unwrap_or_else(|| compact_value(&val));

    ParsedEntry {
        line_no,
        timestamp,
        level: LogLevel::parse_hint(&level_raw),
        source,
        message,
        raw: raw.to_string(),
        json_fields: Some(val),
        action_meta: None,
    }
}

fn parse_text_entry(line_no: usize, raw: &str) -> ParsedEntry {
    let trimmed = raw.trim();
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    let mut timestamp = "-".to_string();
    let mut level = LogLevel::Info;
    let mut source = "plain".to_string();
    let mut msg_start = 0usize;

    if let Some(first) = tokens.first()
        && (first.contains(':') || first.contains('-'))
        && first.chars().next().is_some_and(|c| c.is_ascii_digit())
    {
        timestamp = (*first).trim_matches(['[', ']']).to_string();
        msg_start = 1;
    }

    for (idx, tok) in tokens.iter().enumerate().skip(msg_start).take(3) {
        let clean = tok.trim_matches(['[', ']', ':', ',', '(', ')']);
        if matches!(
            clean.to_ascii_uppercase().as_str(),
            "ERROR" | "ERR" | "FATAL" | "WARN" | "WARNING" | "INFO" | "DEBUG" | "TRACE"
        ) {
            level = LogLevel::parse_hint(clean);
            msg_start = idx + 1;
            if let Some(next_tok) = tokens.get(msg_start)
                && (next_tok.ends_with(':') || next_tok.starts_with('['))
            {
                source = next_tok.trim_matches(['[', ']', ':']).to_string();
                msg_start += 1;
            }
            break;
        }
    }

    let message = if msg_start < tokens.len() {
        tokens[msg_start..].join(" ")
    } else {
        trimmed.to_string()
    };

    ParsedEntry {
        line_no,
        timestamp,
        level,
        source,
        message,
        raw: raw.to_string(),
        json_fields: None,
        action_meta: None,
    }
}

/// Incremental Live Tail cursor that tracks byte offset and resets cleanly on file rotation/truncation.
#[derive(Debug, Clone, Default)]
pub struct TailCursor {
    pub byte_offset: u64,
    pub next_line_no: usize,
}

impl TailCursor {
    pub fn read_initial(&mut self, path: &Path) -> Result<Vec<ParsedEntry>, String> {
        self.byte_offset = 0;
        self.next_line_no = 1;
        self.read_delta(path)
    }

    pub fn read_delta(&mut self, path: &Path) -> Result<Vec<ParsedEntry>, String> {
        let meta = fs::metadata(path).map_err(|e| format!("stat {}: {e}", path.display()))?;
        if meta.len() < self.byte_offset {
            self.byte_offset = 0;
            self.next_line_no = 1;
        }
        if meta.len() == self.byte_offset {
            return Ok(Vec::new());
        }
        let mut file = File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
        file.seek(SeekFrom::Start(self.byte_offset))
            .map_err(|e| format!("seek {}: {e}", path.display()))?;
        let mut reader = BufReader::new(file);
        let mut out = Vec::new();
        let mut buf = String::new();
        loop {
            buf.clear();
            let n = reader
                .read_line(&mut buf)
                .map_err(|e| format!("read {}: {e}", path.display()))?;
            if n == 0 {
                break;
            }
            self.byte_offset += n as u64;
            let trimmed = buf.trim_end_matches(['\r', '\n']);
            if !trimmed.is_empty() {
                out.push(parse_log_line(self.next_line_no, trimmed));
                self.next_line_no += 1;
                if out.len() >= MAX_LOADED_LINES {
                    break;
                }
            }
        }
        Ok(out)
    }
}

/// Converts a JSON value into hierarchical [`TreeNode`] items for interactive `TreeView` inspection.
pub fn json_to_tree_nodes(value: &Value) -> Vec<TreeNode> {
    match value {
        Value::Object(map) => map
            .iter()
            .map(|(k, v)| value_node(k.clone(), k, v))
            .collect(),
        Value::Array(arr) => arr
            .iter()
            .enumerate()
            .map(|(i, v)| value_node(format!("[{i}]"), &format!("[{i}]"), v))
            .collect(),
        other => vec![TreeNode::leaf("value", compact_value(other))],
    }
}

fn value_node(id: String, key: &str, value: &Value) -> TreeNode {
    match value {
        Value::Object(map) if !map.is_empty() => {
            let children = map
                .iter()
                .map(|(k, v)| value_node(format!("{id}.{k}"), k, v))
                .collect();
            TreeNode::branch(id, format!("{key} {{{}}}", map.len()), children)
        }
        Value::Array(arr) if !arr.is_empty() => {
            let children = arr
                .iter()
                .enumerate()
                .map(|(i, v)| value_node(format!("{id}[{i}]"), &format!("[{i}]"), v))
                .collect();
            TreeNode::branch(id, format!("{key} [{}]", arr.len()), children)
        }
        leaf => TreeNode::leaf(id, format!("{key}: {}", compact_value(leaf))),
    }
}

/// Aggregated statistics for a loaded log file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LogStats {
    pub total: usize,
    pub errors: usize,
    pub warns: usize,
    pub infos: usize,
    pub debugs: usize,
    pub traces: usize,
    pub action_entries: usize,
    pub top_sources: Vec<(String, usize)>,
}

pub fn compute_stats(entries: &[ParsedEntry]) -> LogStats {
    let mut stats = LogStats {
        total: entries.len(),
        ..LogStats::default()
    };
    let mut src_counts: HashMap<String, usize> = HashMap::new();
    for e in entries {
        match e.level {
            LogLevel::Error => stats.errors += 1,
            LogLevel::Warn => stats.warns += 1,
            LogLevel::Info => stats.infos += 1,
            LogLevel::Debug => stats.debugs += 1,
            LogLevel::Trace => stats.traces += 1,
        }
        if e.action_meta.is_some() {
            stats.action_entries += 1;
        }
        *src_counts.entry(e.source.clone()).or_insert(0) += 1;
    }
    let mut top: Vec<(String, usize)> = src_counts.into_iter().collect();
    top.sort_by_key(|a| Reverse(a.1));
    top.truncate(8);
    stats.top_sources = top;
    stats
}

/// Builds a Markdown incident postmortem report from log stats and bookmarked forensic notes.
pub fn export_incident_markdown(
    file_label: &str,
    entries: &[ParsedEntry],
    bookmarks: &BTreeMap<usize, String>,
) -> String {
    let stats = compute_stats(entries);
    let mut md = String::new();
    md.push_str("# Log Studio 故障取证与审计复盘报告\n\n");
    md.push_str(&format!("- 日志源：`{file_label}`\n"));
    md.push_str(&format!(
        "- 总行数：{}（ERROR: {} / WARN: {} / INFO: {} / DEBUG: {} / ActionLog: {}）\n\n",
        stats.total, stats.errors, stats.warns, stats.infos, stats.debugs, stats.action_entries
    ));

    md.push_str("## 高频日志来源 Top\n\n| 来源 | 行数 |\n|---|---:|\n");
    for (src, cnt) in &stats.top_sources {
        md.push_str(&format!("| `{src}` | {cnt} |\n"));
    }

    md.push_str("\n## 取证书签与批注\n\n");
    if bookmarks.is_empty() {
        md.push_str("暂无书签。请在日志表中右键或点击「加入书签」标注关键事件。\n");
    } else {
        for (&line_no, note) in bookmarks {
            if let Some(entry) = entries.iter().find(|e| e.line_no == line_no) {
                md.push_str(&format!(
                    "### 第 {} 行 · `[{}]` `{}` ({})\n",
                    entry.line_no,
                    entry.level.as_str(),
                    entry.source,
                    entry.timestamp
                ));
                if !note.trim().is_empty() {
                    md.push_str(&format!("- 批注：{}\n", note.trim()));
                }
                md.push_str(&format!("```text\n{}\n```\n\n", entry.raw));
            }
        }
    }
    md
}

/// Writes a realistic mixed JSON/ActionLog/plain-text sample log file on disk for instant testing
/// and Live Tail demonstrations when no `--file` argument is supplied.
pub fn ensure_live_sample_log(path: &Path) -> Result<(), String> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let lines = [
        r#"{"timestamp":"2026-12-20T09:00:01Z","level":"INFO","target":"ironside.kernel","message":"AgentKernel mounted with persistent SQLite store","revision":1}"#,
        r#"{"seq":1,"revision_before":0,"revision_after":1,"tick":1,"actor":{"kind":"human","id":"ops-lead"},"action":"deploy.prepare","params":{"env":"staging"},"outcome":{"status":"applied"}}"#,
        r#"2026-12-20T09:00:04Z WARN [render.gpu] Surface lost during monitor hotplug, rebuilding swapchain"#,
        r#"{"timestamp":"2026-12-20T09:00:05Z","level":"INFO","target":"render.gpu","message":"Swapchain recreated at 2560x1440 scale=2.0","frame_ms":4.2}"#,
        r#"{"seq":2,"revision_before":1,"revision_after":1,"tick":2,"actor":{"kind":"agent","id":"release-bot"},"action":"deploy.promote","params":{"env":"prod","force":true},"outcome":{"status":"pending_approval"}}"#,
        r#"{"timestamp":"2026-12-20T09:00:09Z","level":"ERROR","target":"protocol.http","message":"SSE client disconnected with broken pipe","client":"agent-07","retry_ms":1500}"#,
        r#"2026-12-20T09:00:11Z DEBUG [engine.layout] Incremental Taffy sync touched 14/1024 dirty nodes in 0.31ms"#,
        r#"{"seq":3,"revision_before":1,"revision_after":2,"tick":3,"actor":{"kind":"human","id":"ops-lead"},"action":"deploy.promote","params":{"env":"prod"},"outcome":{"status":"applied"}}"#,
        r#"{"timestamp":"2026-12-20T09:00:14Z","level":"ERROR","target":"plugin.wasm","message":"Capability denied for plugin `ext.net-probe` requesting net.connect","risk":"write"}"#,
        r#"2026-12-20T09:00:16Z INFO [cli.gateway] Exported 3 audited Action Log records to NDJSON"#,
    ];
    fs::write(path, format!("{}\n", lines.join("\n")))
        .map_err(|e| format!("write sample log {}: {e}", path.display()))
}

fn first_str(val: &Value, keys: &[&str]) -> Option<String> {
    for &k in keys {
        if let Some(s) = val.get(k).and_then(Value::as_str)
            && !s.trim().is_empty()
        {
            return Some(s.to_string());
        }
    }
    None
}

fn compact_value(val: &Value) -> String {
    match val {
        Value::String(s) => s.clone(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

fn truncate_chars(s: &str, max: usize) -> String {
    let mut out: String = s.chars().take(max).collect();
    if s.chars().count() > max {
        out.push('…');
    }
    out
}
