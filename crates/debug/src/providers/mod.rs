//! Zero-dependency observability providers and probe registries for DevTools panels:
//! - Reactivity graph & recomputation hotspots (`Signal` / `Memo` / `Effect`)
//! - Engine cache metrics (`GlyphAtlas`, `LazyAsset`, `PipelineCache`, `DirtyDiff`)
//! - Storage inspection (`StorageInspectorProvider` trait)
//! - Network / SSE / WebSocket tracing (`NetworkTraceSink` trait)
//!
//! All provider traits remain zero-dependency and strictly isolated from business SDKs
//! (HTTP clients, ORMs, SQLite). Recording functions compile to lightweight no-ops when the
//! `debug` feature is disabled.

mod cache;
mod network;
mod reactivity;
mod storage;
#[cfg(test)]
mod tests;

pub use cache::{
    CacheMetric, CacheMetricsProvider, clear_cache_metrics, clear_cache_providers,
    record_cache_metric, register_cache_provider, snapshot_cache_metrics,
};
pub use network::{
    DEFAULT_NETWORK_TRACE_CAPACITY, NetworkProtocol, NetworkTraceEntry, NetworkTraceSink,
    clear_network_sinks, clear_network_traces, record_network_trace, register_network_sink,
    snapshot_network_traces,
};
pub use reactivity::{
    ReactivityEdge, ReactivityGraphSnapshot, ReactivityNodeKind, ReactivityNodeMetric,
    clear_reactivity_graph, record_reactivity_recompute, record_reactivity_write,
    snapshot_reactivity_graph,
};
pub use storage::{
    StorageEntry, StorageInspectorProvider, StorageScope, clear_storage_providers,
    register_storage_provider, snapshot_storage_entries,
};
