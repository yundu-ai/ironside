//! Engine-level cache observability (`GlyphAtlas`, `LazyAsset`, `PipelineCache`, `DirtyDiff`).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Point-in-time metrics for a single engine cache subsystem.
#[derive(Debug, Clone, PartialEq)]
pub struct CacheMetric {
    pub name: String,
    pub category: String,
    pub entries: usize,
    pub used_bytes: u64,
    pub capacity_bytes: u64,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
}

impl CacheMetric {
    /// Returns the hit ratio in `[0.0, 1.0]`, or `0.0` when there have been no lookups.
    pub fn hit_rate(&self) -> f64 {
        let total = self.hits.saturating_add(self.misses);
        if total == 0 {
            0.0
        } else {
            self.hits as f64 / total as f64
        }
    }
}

/// Provider trait for subsystems that compute live cache telemetry on demand.
pub trait CacheMetricsProvider: Send + Sync {
    fn provider_name(&self) -> &str;
    fn collect_metrics(&self) -> Vec<CacheMetric>;
}

#[derive(Default)]
struct CacheRegistry {
    pushed: BTreeMap<String, CacheMetric>,
    providers: Vec<Arc<dyn CacheMetricsProvider>>,
}

fn registry() -> &'static Mutex<CacheRegistry> {
    static REGISTRY: OnceLock<Mutex<CacheRegistry>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(CacheRegistry::default()))
}

/// Records or updates a named cache metric snapshot directly.
pub fn record_cache_metric(metric: CacheMetric) {
    #[cfg(not(feature = "debug"))]
    {
        let _ = metric;
    }
    #[cfg(feature = "debug")]
    {
        if let Ok(mut guard) = registry().lock() {
            guard.pushed.insert(metric.name.clone(), metric);
        }
    }
}

/// Registers a pull-based [`CacheMetricsProvider`].
pub fn register_cache_provider(provider: Arc<dyn CacheMetricsProvider>) {
    if let Ok(mut guard) = registry().lock() {
        guard.providers.push(provider);
    }
}

/// Removes all registered [`CacheMetricsProvider`] instances.
pub fn clear_cache_providers() {
    if let Ok(mut guard) = registry().lock() {
        guard.providers.clear();
    }
}

/// Clears all pushed cache metrics.
pub fn clear_cache_metrics() {
    if let Ok(mut guard) = registry().lock() {
        guard.pushed.clear();
    }
}

/// Collects all pushed and provider-backed cache metrics, sorted by name.
pub fn snapshot_cache_metrics() -> Vec<CacheMetric> {
    let (mut by_name, providers) = {
        let Ok(guard) = registry().lock() else {
            return Vec::new();
        };
        (guard.pushed.clone(), guard.providers.clone())
    };
    for provider in providers {
        for metric in provider.collect_metrics() {
            by_name.insert(metric.name.clone(), metric);
        }
    }
    by_name.into_values().collect()
}
