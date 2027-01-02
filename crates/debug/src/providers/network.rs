//! Application-level network / SSE / WebSocket trace sink trait (zero HTTP/client deps in core).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock};

/// Transport protocol of an application-reported network trace entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NetworkProtocol {
    Http,
    Sse,
    WebSocket,
    Custom,
}

impl NetworkProtocol {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Sse => "sse",
            Self::WebSocket => "websocket",
            Self::Custom => "custom",
        }
    }
}

/// Single network request or streaming session reported to the DevTools Network panel.
#[derive(Debug, Clone, PartialEq)]
pub struct NetworkTraceEntry {
    pub id: String,
    pub method: String,
    pub url: String,
    pub protocol: NetworkProtocol,
    pub status: Option<u16>,
    pub duration_ms: f64,
    pub request_bytes: u64,
    pub response_bytes: u64,
    pub streaming_chunks: u64,
    pub error: Option<String>,
    pub timestamp_us: u64,
}

/// Observer sink trait for forwarding network traces to custom DevTools / telemetry backends.
pub trait NetworkTraceSink: Send + Sync {
    fn on_trace(&self, entry: &NetworkTraceEntry);
}

/// Default bounded ring capacity for recorded network traces.
pub const DEFAULT_NETWORK_TRACE_CAPACITY: usize = 512;

struct NetworkStore {
    entries: VecDeque<NetworkTraceEntry>,
    sinks: Vec<Arc<dyn NetworkTraceSink>>,
}

impl Default for NetworkStore {
    fn default() -> Self {
        Self {
            entries: VecDeque::with_capacity(DEFAULT_NETWORK_TRACE_CAPACITY),
            sinks: Vec::new(),
        }
    }
}

fn store() -> &'static Mutex<NetworkStore> {
    static STORE: OnceLock<Mutex<NetworkStore>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(NetworkStore::default()))
}

/// Records an application-reported network trace entry and forwards it to registered sinks.
pub fn record_network_trace(entry: NetworkTraceEntry) {
    #[cfg(not(feature = "debug"))]
    {
        let _ = entry;
    }
    #[cfg(feature = "debug")]
    {
        let sinks = {
            let Ok(mut guard) = store().lock() else {
                return;
            };
            if guard.entries.len() >= DEFAULT_NETWORK_TRACE_CAPACITY {
                guard.entries.pop_front();
            }
            guard.entries.push_back(entry.clone());
            guard.sinks.clone()
        };
        for sink in sinks {
            sink.on_trace(&entry);
        }
    }
}

/// Registers a [`NetworkTraceSink`] callback.
pub fn register_network_sink(sink: Arc<dyn NetworkTraceSink>) {
    if let Ok(mut guard) = store().lock() {
        guard.sinks.push(sink);
    }
}

/// Removes all registered [`NetworkTraceSink`] instances.
pub fn clear_network_sinks() {
    if let Ok(mut guard) = store().lock() {
        guard.sinks.clear();
    }
}

/// Returns all buffered network trace entries in chronological order.
pub fn snapshot_network_traces() -> Vec<NetworkTraceEntry> {
    let Ok(guard) = store().lock() else {
        return Vec::new();
    };
    guard.entries.iter().cloned().collect()
}

/// Clears the buffered network trace history.
pub fn clear_network_traces() {
    if let Ok(mut guard) = store().lock() {
        guard.entries.clear();
    }
}
