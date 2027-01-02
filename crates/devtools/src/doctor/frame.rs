//! Per-frame performance profiling (`FrameAnalyzer`) and causal chain explanation (`explain_frame`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::trace::TraceRecord;

const BUDGET_60FPS_US: u64 = 16_667;
const BUDGET_120FPS_US: u64 = 8_333;
const SIGNAL_STORM_THRESHOLD: usize = 32;

/// Aggregated per-frame timing, reactive activity, and jank diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameReport {
    pub frame_id: u64,
    pub event_count: usize,
    pub reactivity_us: u64,
    pub engine_us: u64,
    pub layout_us: u64,
    pub scene_us: u64,
    pub render_us: u64,
    pub kernel_us: u64,
    pub other_us: u64,
    pub total_us: u64,
    pub signal_writes: usize,
    pub rebuilds: usize,
    pub draw_calls: u64,
    pub jank_60fps: bool,
    pub jank_120fps: bool,
    pub signal_storm: bool,
}

/// Single step inside a reconstructed per-frame causal tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CausalStep {
    pub seq: u64,
    pub depth: usize,
    pub timestamp_us: u64,
    pub layer: String,
    pub kind: String,
    pub severity: String,
    pub target: String,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_us: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_span_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace_id: Option<String>,
}

/// Human- and AI-readable causal narrative and structured span tree for a single frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameCausalChain {
    pub frame_id: u64,
    pub summary: String,
    pub narrative: String,
    pub steps: Vec<CausalStep>,
    pub anomalies: Vec<String>,
}

/// Groups trace records by `frame_id` and computes per-stage timings and performance flags.
pub struct FrameAnalyzer;

fn extract_draw_calls(rec: &TraceRecord) -> Option<u64> {
    if rec.kind.eq_ignore_ascii_case("counter")
        && rec.target.to_ascii_lowercase().contains("draw_calls")
    {
        return rec
            .counter_value()
            .filter(|v| v.is_finite() && *v >= 0.0)
            .map(|v| v.round() as u64);
    }
    rec.field("draw_calls").and_then(|val| {
        val.as_u64()
            .or_else(|| val.as_i64().filter(|i| *i >= 0).map(|i| i as u64))
            .or_else(|| {
                val.as_f64()
                    .filter(|f| f.is_finite() && *f >= 0.0)
                    .map(|f| f.round() as u64)
            })
    })
}

fn summarize_frame_group(frame_id: u64, group: &[&TraceRecord]) -> FrameReport {
    let (mut reactivity_us, mut engine_us, mut layout_us) = (0u64, 0u64, 0u64);
    let (mut scene_us, mut render_us, mut kernel_us, mut other_us) = (0u64, 0u64, 0u64, 0u64);
    let (mut signal_writes, mut rebuilds, mut draw_calls) = (0usize, 0usize, 0u64);

    for rec in group {
        if let Some(dur) = rec.duration_us {
            match rec.layer.to_ascii_lowercase().as_str() {
                "reactivity" => reactivity_us = reactivity_us.saturating_add(dur),
                "engine" => engine_us = engine_us.saturating_add(dur),
                "layout" => layout_us = layout_us.saturating_add(dur),
                "scene" => scene_us = scene_us.saturating_add(dur),
                "render" => render_us = render_us.saturating_add(dur),
                "kernel" => kernel_us = kernel_us.saturating_add(dur),
                _ => other_us = other_us.saturating_add(dur),
            }
        }
        match rec.kind.to_ascii_lowercase().as_str() {
            "signal_write" => signal_writes += 1,
            "widget_rebuild" => rebuilds += 1,
            _ => {}
        }
        if let Some(calls) = extract_draw_calls(rec) {
            draw_calls = draw_calls.max(calls);
        }
    }

    let total_us = reactivity_us
        .saturating_add(engine_us)
        .saturating_add(layout_us)
        .saturating_add(scene_us)
        .saturating_add(render_us)
        .saturating_add(kernel_us)
        .saturating_add(other_us);

    FrameReport {
        frame_id,
        event_count: group.len(),
        reactivity_us,
        engine_us,
        layout_us,
        scene_us,
        render_us,
        kernel_us,
        other_us,
        total_us,
        signal_writes,
        rebuilds,
        draw_calls,
        jank_60fps: total_us > BUDGET_60FPS_US,
        jank_120fps: total_us > BUDGET_120FPS_US,
        signal_storm: signal_writes > SIGNAL_STORM_THRESHOLD,
    }
}

impl FrameAnalyzer {
    /// Analyzes `records` grouped by `frame_id` in ascending frame order.
    pub fn analyze(records: &[TraceRecord]) -> Vec<FrameReport> {
        if records.is_empty() {
            return Vec::new();
        }
        let has_nonzero_frame = records.iter().any(|rec| rec.frame_id != 0);
        let mut by_frame: BTreeMap<u64, Vec<&TraceRecord>> = BTreeMap::new();
        for rec in records {
            if has_nonzero_frame && rec.frame_id == 0 {
                continue;
            }
            by_frame.entry(rec.frame_id).or_default().push(rec);
        }
        by_frame
            .into_iter()
            .map(|(frame_id, group)| summarize_frame_group(frame_id, &group))
            .collect()
    }
}

fn emit_causal_subtree(
    idx: usize,
    depth: usize,
    group: &[&TraceRecord],
    children_map: &HashMap<u64, Vec<usize>>,
    visited: &mut HashSet<usize>,
    steps: &mut Vec<CausalStep>,
) {
    if !visited.insert(idx) {
        return;
    }
    let rec = group[idx];
    steps.push(CausalStep {
        seq: rec.seq,
        depth,
        timestamp_us: rec.timestamp_us,
        layer: rec.layer.clone(),
        kind: rec.kind.clone(),
        severity: rec.severity.clone(),
        target: rec.target.clone(),
        detail: rec.detail.clone(),
        duration_us: rec.duration_us,
        span_id: rec.span_id,
        parent_span_id: rec.parent_span_id,
        trace_id: rec.trace_id.clone(),
    });
    if let Some(span_id) = rec.span_id
        && let Some(children) = children_map.get(&span_id)
    {
        for &child_idx in children {
            emit_causal_subtree(child_idx, depth + 1, group, children_map, visited, steps);
        }
    }
}

fn collect_anomalies(report: &FrameReport, group: &[&TraceRecord]) -> Vec<String> {
    let mut anomalies = Vec::new();
    if report.jank_60fps {
        anomalies.push(format!(
            "60fps frame budget exceeded: {}us > {BUDGET_60FPS_US}us (layout={}us, scene={}us, render={}us)",
            report.total_us, report.layout_us, report.scene_us, report.render_us
        ));
    } else if report.jank_120fps {
        anomalies.push(format!(
            "120fps frame budget exceeded: {}us > {BUDGET_120FPS_US}us",
            report.total_us
        ));
    }
    if report.signal_storm {
        anomalies.push(format!(
            "Signal storm detected: {} signal writes in one frame (> {SIGNAL_STORM_THRESHOLD})",
            report.signal_writes
        ));
    }
    for rec in group {
        let sev = rec.severity.to_ascii_lowercase();
        if matches!(sev.as_str(), "warn" | "error") || rec.kind.eq_ignore_ascii_case("anomaly") {
            anomalies.push(format!(
                "[{}] [{}] {}: {}",
                rec.severity, rec.layer, rec.target, rec.detail
            ));
        }
    }
    anomalies
}

/// Builds a causal narrative and parent/child indented span tree for all events in `frame_id`.
pub fn explain_frame(records: &[TraceRecord], frame_id: u64) -> FrameCausalChain {
    let mut group: Vec<&TraceRecord> = records.iter().filter(|r| r.frame_id == frame_id).collect();
    if group.is_empty() {
        return FrameCausalChain {
            frame_id,
            summary: format!("Frame #{frame_id}: no recorded events"),
            narrative: String::new(),
            steps: Vec::new(),
            anomalies: Vec::new(),
        };
    }

    group.sort_by_key(|rec| (rec.timestamp_us, rec.seq));
    let report = summarize_frame_group(frame_id, &group);

    let span_ids: HashSet<u64> = group.iter().filter_map(|rec| rec.span_id).collect();
    let mut children_map: HashMap<u64, Vec<usize>> = HashMap::new();
    let mut roots = Vec::new();
    for (idx, rec) in group.iter().enumerate() {
        if let Some(parent) = rec.parent_span_id
            && rec.span_id != Some(parent)
            && span_ids.contains(&parent)
        {
            children_map.entry(parent).or_default().push(idx);
        } else {
            roots.push(idx);
        }
    }

    let mut visited = HashSet::with_capacity(group.len());
    let mut steps = Vec::with_capacity(group.len());
    for idx in roots.into_iter().chain(0..group.len()) {
        if !visited.contains(&idx) {
            emit_causal_subtree(idx, 0, &group, &children_map, &mut visited, &mut steps);
        }
    }

    let anomalies = collect_anomalies(&report, &group);
    let mut flags = Vec::new();
    if report.jank_60fps {
        flags.push("jank_60fps");
    } else if report.jank_120fps {
        flags.push("jank_120fps");
    }
    if report.signal_storm {
        flags.push("signal_storm");
    }
    let flag_suffix = if flags.is_empty() {
        String::new()
    } else {
        format!(" [{}]", flags.join(", "))
    };

    let summary = format!(
        "Frame #{frame_id}: {} events, total {}us{flag_suffix} (reactivity={}us, engine={}us, layout={}us, scene={}us, render={}us, kernel={}us), {} signal write(s), {} rebuild(s), {} draw call(s)",
        report.event_count,
        report.total_us,
        report.reactivity_us,
        report.engine_us,
        report.layout_us,
        report.scene_us,
        report.render_us,
        report.kernel_us,
        report.signal_writes,
        report.rebuilds,
        report.draw_calls,
    );

    let mut narrative = String::new();
    let _ = writeln!(narrative, "{summary}");
    for step in &steps {
        let indent = "  ".repeat(step.depth);
        let dur = step
            .duration_us
            .map(|d| format!(" ({d}us)"))
            .unwrap_or_default();
        let detail = if step.detail.is_empty() {
            String::new()
        } else {
            format!(" — {}", step.detail)
        };
        let _ = writeln!(
            narrative,
            "{indent}[{}] {}: {}{dur}{detail}",
            step.layer, step.kind, step.target
        );
    }

    FrameCausalChain {
        frame_id,
        summary,
        narrative,
        steps,
        anomalies,
    }
}
