//! Aggregated 7-panel DevTools snapshot DTOs and live probe collector.

use std::time::{SystemTime, UNIX_EPOCH};

use ironside_debug::{
    DebugEventKind, snapshot_cache_metrics, snapshot_network_traces, snapshot_reactivity_graph,
    snapshot_storage_entries,
};
use serde::{Deserialize, Serialize};

use crate::attach::{highlighted_widget, latest_ui_snapshot};
use crate::doctor::{
    DoctorFinding, FrameAnalyzer, FrameReport, TreeDoctor, UiDebugSnapshot, WcagViolation,
};
use crate::trace::TraceRecord;

/// Canonical names of the 7 first-class DevTools panels.
pub const DEVTOOLS_PANELS: [&str; 7] = [
    "elements",
    "performance",
    "console",
    "reactivity",
    "cache",
    "storage",
    "network",
];

/// Complete 7-panel snapshot streamed over WebSocket and served via `GET /api/snapshot`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DevToolsSnapshot {
    pub server_revision: u64,
    pub timestamp_ms: u64,
    pub reload_state: String,
    pub reload_message: String,
    pub preview_uri: Option<String>,
    pub connected_clients: usize,
    pub elements: ElementsPanelDto,
    pub performance: PerformancePanelDto,
    pub console: ConsolePanelDto,
    pub reactivity: ReactivityPanelDto,
    pub cache: Vec<CachePanelMetricDto>,
    pub storage: Vec<StoragePanelEntryDto>,
    pub network: Vec<NetworkPanelEntryDto>,
}

impl Default for DevToolsSnapshot {
    fn default() -> Self {
        Self {
            server_revision: 0,
            timestamp_ms: now_epoch_ms(),
            reload_state: "ready".to_string(),
            reload_message: "DevTools connected".to_string(),
            preview_uri: None,
            connected_clients: 0,
            elements: ElementsPanelDto::default(),
            performance: PerformancePanelDto::default(),
            console: ConsolePanelDto::default(),
            reactivity: ReactivityPanelDto::default(),
            cache: Vec::new(),
            storage: Vec::new(),
            network: Vec::new(),
        }
    }
}

/// Panel 1: Elements / LayoutTree / SemanticTree + WCAG findings.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ElementsPanelDto {
    pub ui_tree: Option<UiDebugSnapshot>,
    pub highlighted_widget_id: Option<u64>,
    pub doctor_findings: Vec<DoctorFinding>,
    pub wcag_violations: Vec<WcagViolation>,
}

/// Panel 2: Performance frame timing report and recent frame timeline.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PerformancePanelDto {
    pub frame_count: usize,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub hitch_count: usize,
    pub latest_frame: Option<FrameReport>,
    pub frame_history_ms: Vec<f64>,
    pub total_events: usize,
}

/// Panel 3: Dual-track Console logs and Kernel ActionLog / event stream.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ConsolePanelDto {
    pub logs: Vec<ConsoleLogDto>,
    pub actions: Vec<ActionLogItemDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsoleLogDto {
    pub seq: u64,
    pub timestamp_us: u64,
    pub severity: String,
    pub layer: String,
    pub target: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionLogItemDto {
    pub seq: u64,
    pub timestamp_us: u64,
    pub kind: String,
    pub target: String,
    pub detail: String,
    pub duration_us: Option<u64>,
}

/// Panel 4: Reactivity graph nodes, dependency edges, and recomputation hotspots.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReactivityPanelDto {
    pub nodes: Vec<ReactivityNodeDto>,
    pub edges: Vec<ReactivityEdgeDto>,
    pub total_writes: u64,
    pub total_recomputes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReactivityNodeDto {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub write_count: u64,
    pub recompute_count: u64,
    pub subscriber_count: usize,
    pub last_updated_us: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReactivityEdgeDto {
    pub source_id: String,
    pub target_id: String,
}

/// Panel 5: Engine-level cache metrics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachePanelMetricDto {
    pub name: String,
    pub category: String,
    pub entries: usize,
    pub used_bytes: u64,
    pub capacity_bytes: u64,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
    pub hit_rate: f64,
}

/// Panel 6: Storage inspection entries.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoragePanelEntryDto {
    pub provider: String,
    pub scope: String,
    pub key: String,
    pub value_preview: String,
    pub size_bytes: usize,
    pub redacted: bool,
}

/// Panel 7: Network / SSE / WebSocket trace waterfall entries.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkPanelEntryDto {
    pub id: String,
    pub method: String,
    pub url: String,
    pub protocol: String,
    pub status: Option<u16>,
    pub duration_ms: f64,
    pub request_bytes: u64,
    pub response_bytes: u64,
    pub streaming_chunks: u64,
    pub error: Option<String>,
    pub timestamp_us: u64,
}

/// Collects a live 7-panel snapshot from in-process debug registries and supplied trace records.
pub fn collect_live_devtools_snapshot(
    trace_records: &[TraceRecord],
    ui_snapshot_override: Option<UiDebugSnapshot>,
) -> DevToolsSnapshot {
    let ui_tree = ui_snapshot_override.or_else(latest_ui_snapshot);
    let doctor_findings = ui_tree
        .as_ref()
        .map(TreeDoctor::diagnose)
        .unwrap_or_default();
    let wcag_violations = Vec::new();

    let frame_reports = FrameAnalyzer::analyze(trace_records);
    let latest_frame = frame_reports.last().cloned();
    let hitch_count = frame_reports.iter().filter(|f| f.jank_60fps).count();

    let mut frame_history_ms: Vec<f64> = frame_reports
        .iter()
        .map(|f| f.total_us as f64 / 1000.0)
        .collect();
    let mut logs = Vec::new();
    let mut actions = Vec::new();

    for rec in trace_records.iter().rev().take(250).rev() {
        if frame_reports.is_empty()
            && rec.kind == DebugEventKind::FrameTiming.as_str()
            && let Some(dur_us) = rec.duration_us
        {
            frame_history_ms.push(dur_us as f64 / 1000.0);
        }

        if rec.kind == DebugEventKind::KernelAction.as_str()
            || rec.kind == DebugEventKind::SignalWrite.as_str()
            || rec.kind == DebugEventKind::EffectRun.as_str()
        {
            actions.push(ActionLogItemDto {
                seq: rec.seq,
                timestamp_us: rec.timestamp_us,
                kind: rec.kind.clone(),
                target: rec.target.clone(),
                detail: rec.detail.clone(),
                duration_us: rec.duration_us,
            });
        }

        logs.push(ConsoleLogDto {
            seq: rec.seq,
            timestamp_us: rec.timestamp_us,
            severity: rec.severity.clone(),
            layer: rec.layer.clone(),
            target: rec.target.clone(),
            message: rec.detail.clone(),
        });
    }

    let (p50_ms, p95_ms, p99_ms) = frame_percentiles(&frame_history_ms);

    let reactivity_raw = snapshot_reactivity_graph();
    let reactivity = ReactivityPanelDto {
        nodes: reactivity_raw
            .nodes
            .into_iter()
            .map(|n| ReactivityNodeDto {
                id: n.id,
                kind: n.kind.as_str().to_string(),
                label: n.label,
                write_count: n.write_count,
                recompute_count: n.recompute_count,
                subscriber_count: n.subscriber_count,
                last_updated_us: n.last_updated_us,
            })
            .collect(),
        edges: reactivity_raw
            .edges
            .into_iter()
            .map(|e| ReactivityEdgeDto {
                source_id: e.source_id,
                target_id: e.target_id,
            })
            .collect(),
        total_writes: reactivity_raw.total_writes,
        total_recomputes: reactivity_raw.total_recomputes,
    };

    let cache = snapshot_cache_metrics()
        .into_iter()
        .map(|m| {
            let hit_rate = m.hit_rate();
            CachePanelMetricDto {
                name: m.name,
                category: m.category,
                entries: m.entries,
                used_bytes: m.used_bytes,
                capacity_bytes: m.capacity_bytes,
                hits: m.hits,
                misses: m.misses,
                evictions: m.evictions,
                hit_rate,
            }
        })
        .collect();

    let storage = snapshot_storage_entries()
        .into_iter()
        .map(|s| StoragePanelEntryDto {
            provider: s.provider,
            scope: s.scope.as_str().to_string(),
            key: s.key,
            value_preview: s.value_preview,
            size_bytes: s.size_bytes,
            redacted: s.redacted,
        })
        .collect();

    let network = snapshot_network_traces()
        .into_iter()
        .map(|n| NetworkPanelEntryDto {
            id: n.id,
            method: n.method,
            url: n.url,
            protocol: n.protocol.as_str().to_string(),
            status: n.status,
            duration_ms: n.duration_ms,
            request_bytes: n.request_bytes,
            response_bytes: n.response_bytes,
            streaming_chunks: n.streaming_chunks,
            error: n.error,
            timestamp_us: n.timestamp_us,
        })
        .collect();

    DevToolsSnapshot {
        server_revision: 0,
        timestamp_ms: now_epoch_ms(),
        reload_state: "ready".to_string(),
        reload_message: "Live telemetry active".to_string(),
        preview_uri: None,
        connected_clients: 0,
        elements: ElementsPanelDto {
            ui_tree,
            highlighted_widget_id: highlighted_widget(),
            doctor_findings,
            wcag_violations,
        },
        performance: PerformancePanelDto {
            frame_count: frame_history_ms.len(),
            p50_ms,
            p95_ms,
            p99_ms,
            hitch_count,
            latest_frame,
            frame_history_ms,
            total_events: trace_records.len(),
        },
        console: ConsolePanelDto { logs, actions },
        reactivity,
        cache,
        storage,
        network,
    }
}

fn frame_percentiles(samples: &[f64]) -> (f64, f64, f64) {
    if samples.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let at = |p: f64| -> f64 {
        let idx = ((sorted.len() - 1) as f64 * p).round() as usize;
        sorted[idx.min(sorted.len() - 1)]
    };
    (at(0.50), at(0.95), at(0.99))
}

pub(super) fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
