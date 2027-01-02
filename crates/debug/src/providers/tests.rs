use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{
    CacheMetric, CacheMetricsProvider, NetworkProtocol, NetworkTraceEntry, NetworkTraceSink,
    ReactivityNodeKind, StorageEntry, StorageInspectorProvider, StorageScope, clear_cache_metrics,
    clear_cache_providers, clear_network_sinks, clear_network_traces, clear_reactivity_graph,
    clear_storage_providers, record_cache_metric, record_network_trace,
    record_reactivity_recompute, record_reactivity_write, register_cache_provider,
    register_network_sink, register_storage_provider, snapshot_cache_metrics,
    snapshot_network_traces, snapshot_reactivity_graph, snapshot_storage_entries,
};

struct DemoStorageProvider;

impl StorageInspectorProvider for DemoStorageProvider {
    fn provider_name(&self) -> &str {
        "demo-kv"
    }

    fn list_entries(&self) -> Vec<StorageEntry> {
        vec![
            StorageEntry {
                provider: "demo-kv".to_string(),
                scope: StorageScope::Preferences,
                key: "theme.mode".to_string(),
                value_preview: "dark".to_string(),
                size_bytes: 4,
                redacted: false,
            },
            StorageEntry {
                provider: "demo-kv".to_string(),
                scope: StorageScope::SecureStorage,
                key: "auth.token".to_string(),
                value_preview: "<redacted>".to_string(),
                size_bytes: 64,
                redacted: true,
            },
        ]
    }
}

struct DemoCacheProvider;

impl CacheMetricsProvider for DemoCacheProvider {
    fn provider_name(&self) -> &str {
        "glyph-atlas"
    }

    fn collect_metrics(&self) -> Vec<CacheMetric> {
        vec![CacheMetric {
            name: "GlyphAtlas".to_string(),
            category: "gpu".to_string(),
            entries: 312,
            used_bytes: 2 * 1024 * 1024,
            capacity_bytes: 8 * 1024 * 1024,
            hits: 980,
            misses: 20,
            evictions: 0,
        }]
    }
}

struct CountingNetworkSink(Arc<AtomicUsize>);

impl NetworkTraceSink for CountingNetworkSink {
    fn on_trace(&self, _entry: &NetworkTraceEntry) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn storage_provider_lists_redacted_and_plain_entries() {
    clear_storage_providers();
    register_storage_provider(Arc::new(DemoStorageProvider));

    let entries = snapshot_storage_entries();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].scope, StorageScope::Preferences);
    assert!(!entries[0].redacted);
    assert_eq!(entries[1].scope, StorageScope::SecureStorage);
    assert!(entries[1].redacted);
    clear_storage_providers();
}

#[test]
fn cache_provider_merges_with_hit_rate_calculation() {
    clear_cache_providers();
    clear_cache_metrics();
    register_cache_provider(Arc::new(DemoCacheProvider));
    record_cache_metric(CacheMetric {
        name: "LazyAsset".to_string(),
        category: "engine".to_string(),
        entries: 16,
        used_bytes: 512 * 1024,
        capacity_bytes: 4 * 1024 * 1024,
        hits: 40,
        misses: 10,
        evictions: 2,
    });

    let metrics = snapshot_cache_metrics();
    let atlas = metrics.iter().find(|m| m.name == "GlyphAtlas").unwrap();
    assert!((atlas.hit_rate() - 0.98).abs() < 1e-6);
    #[cfg(feature = "debug")]
    assert!(metrics.iter().any(|m| m.name == "LazyAsset"));

    clear_cache_providers();
    clear_cache_metrics();
}

#[test]
fn reactivity_and_network_probes_record_when_debug_enabled() {
    clear_reactivity_graph();
    clear_network_traces();
    clear_network_sinks();

    let hits = Arc::new(AtomicUsize::new(0));
    register_network_sink(Arc::new(CountingNetworkSink(Arc::clone(&hits))));

    record_reactivity_write(7, 2);
    record_reactivity_recompute(ReactivityNodeKind::Memo, 11, &[7]);
    record_reactivity_recompute(ReactivityNodeKind::Effect, 13, &[7, 11]);

    record_network_trace(NetworkTraceEntry {
        id: "req-1".to_string(),
        method: "POST".to_string(),
        url: "https://api.example.com/v1/chat/stream".to_string(),
        protocol: NetworkProtocol::Sse,
        status: Some(200),
        duration_ms: 420.5,
        request_bytes: 256,
        response_bytes: 4096,
        streaming_chunks: 18,
        error: None,
        timestamp_us: 1000,
    });

    let graph = snapshot_reactivity_graph();
    let traces = snapshot_network_traces();
    #[cfg(feature = "debug")]
    {
        assert!(graph.total_writes >= 1);
        assert!(graph.total_recomputes >= 2);
        assert!(
            graph
                .edges
                .iter()
                .any(|e| e.source_id == "signal:7" && e.target_id == "memo:11")
        );
        assert_eq!(traces.len(), 1);
        assert_eq!(traces[0].protocol, NetworkProtocol::Sse);
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }
    #[cfg(not(feature = "debug"))]
    {
        assert_eq!(graph.total_writes, 0);
        assert!(traces.is_empty());
        assert_eq!(hits.load(Ordering::SeqCst), 0);
    }

    clear_reactivity_graph();
    clear_network_traces();
    clear_network_sinks();
}
