//! Reactivity graph probe registry (`Signal` / `Memo` / `Effect` nodes, dependency edges, and
//! write/recomputation hotspots).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, OnceLock};

#[cfg(feature = "debug")]
use crate::pipeline::monotonic_micros;

/// Kind of reactive graph node tracked by the DevTools Reactivity panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReactivityNodeKind {
    Signal,
    Memo,
    Effect,
}

impl ReactivityNodeKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Signal => "signal",
            Self::Memo => "memo",
            Self::Effect => "effect",
        }
    }
}

/// Aggregated runtime metrics for a single reactive node (`Signal`, `Memo`, or `Effect`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReactivityNodeMetric {
    pub id: String,
    pub kind: ReactivityNodeKind,
    pub label: String,
    pub write_count: u64,
    pub recompute_count: u64,
    pub subscriber_count: usize,
    pub last_updated_us: u64,
}

/// Directed dependency edge (`source_id` -> `target_id`) in the reactive graph.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ReactivityEdge {
    pub source_id: String,
    pub target_id: String,
}

/// Point-in-time snapshot of the tracked reactive dependency graph.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReactivityGraphSnapshot {
    pub nodes: Vec<ReactivityNodeMetric>,
    pub edges: Vec<ReactivityEdge>,
    pub total_writes: u64,
    pub total_recomputes: u64,
}

#[derive(Default)]
struct ReactivityProbeStore {
    nodes: BTreeMap<String, ReactivityNodeMetric>,
    edges: BTreeSet<ReactivityEdge>,
    total_writes: u64,
    total_recomputes: u64,
}

fn store() -> &'static Mutex<ReactivityProbeStore> {
    static STORE: OnceLock<Mutex<ReactivityProbeStore>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(ReactivityProbeStore::default()))
}

/// Records a `Signal` write event and updates its live subscriber count.
pub fn record_reactivity_write(signal_id: u64, subscriber_count: usize) {
    #[cfg(not(feature = "debug"))]
    {
        let _ = (signal_id, subscriber_count);
    }
    #[cfg(feature = "debug")]
    {
        let id = format!("signal:{signal_id}");
        let now = monotonic_micros();
        if let Ok(mut guard) = store().lock() {
            guard.total_writes = guard.total_writes.saturating_add(1);
            let entry = guard
                .nodes
                .entry(id.clone())
                .or_insert_with(|| ReactivityNodeMetric {
                    id: id.clone(),
                    kind: ReactivityNodeKind::Signal,
                    label: id,
                    write_count: 0,
                    recompute_count: 0,
                    subscriber_count,
                    last_updated_us: now,
                });
            entry.write_count = entry.write_count.saturating_add(1);
            entry.subscriber_count = subscriber_count;
            entry.last_updated_us = now;
        }
    }
}

/// Records a `Memo` or `Effect` execution along with the upstream source IDs it read.
pub fn record_reactivity_recompute(
    kind: ReactivityNodeKind,
    node_num_id: u64,
    upstream_source_ids: &[u64],
) {
    #[cfg(not(feature = "debug"))]
    {
        let _ = (kind, node_num_id, upstream_source_ids);
    }
    #[cfg(feature = "debug")]
    {
        let id = format!("{}:{node_num_id}", kind.as_str());
        let now = monotonic_micros();
        if let Ok(mut guard) = store().lock() {
            guard.total_recomputes = guard.total_recomputes.saturating_add(1);
            let entry = guard
                .nodes
                .entry(id.clone())
                .or_insert_with(|| ReactivityNodeMetric {
                    id: id.clone(),
                    kind,
                    label: id.clone(),
                    write_count: 0,
                    recompute_count: 0,
                    subscriber_count: 0,
                    last_updated_us: now,
                });
            entry.recompute_count = entry.recompute_count.saturating_add(1);
            entry.last_updated_us = now;

            // Replace previous incoming edges for this node so dynamic branches stay accurate.
            guard.edges.retain(|edge| edge.target_id != id);
            for &src in upstream_source_ids {
                let src_id = format!("signal:{src}");
                guard
                    .nodes
                    .entry(src_id.clone())
                    .or_insert_with(|| ReactivityNodeMetric {
                        id: src_id.clone(),
                        kind: ReactivityNodeKind::Signal,
                        label: src_id.clone(),
                        write_count: 0,
                        recompute_count: 0,
                        subscriber_count: 0,
                        last_updated_us: now,
                    });
                guard.edges.insert(ReactivityEdge {
                    source_id: src_id,
                    target_id: id.clone(),
                });
            }
        }
    }
}

/// Returns a point-in-time snapshot of tracked reactive nodes (sorted by hotspot activity)
/// and dependency edges.
pub fn snapshot_reactivity_graph() -> ReactivityGraphSnapshot {
    let Ok(guard) = store().lock() else {
        return ReactivityGraphSnapshot::default();
    };
    let mut nodes: Vec<ReactivityNodeMetric> = guard.nodes.values().cloned().collect();
    nodes.sort_by(|a, b| {
        let a_hot = a.write_count.saturating_add(a.recompute_count);
        let b_hot = b.write_count.saturating_add(b.recompute_count);
        b_hot.cmp(&a_hot).then_with(|| a.id.cmp(&b.id))
    });
    ReactivityGraphSnapshot {
        nodes,
        edges: guard.edges.iter().cloned().collect(),
        total_writes: guard.total_writes,
        total_recomputes: guard.total_recomputes,
    }
}

/// Clears all recorded reactivity probe nodes and edges.
pub fn clear_reactivity_graph() {
    if let Ok(mut guard) = store().lock() {
        guard.nodes.clear();
        guard.edges.clear();
        guard.total_writes = 0;
        guard.total_recomputes = 0;
    }
}
