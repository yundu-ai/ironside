use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WidgetId(pub u64);

impl WidgetId {
    pub fn new(id: u64) -> Self {
        Self(id)
    }

    pub fn as_u64(&self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ComponentId(pub u64);

impl ComponentId {
    pub fn new(id: u64) -> Self {
        Self(id)
    }

    pub fn as_u64(&self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    WidgetError(String),
    LayoutError(String),
    RenderError(String),
    PlatformError(String),
    PluginError(String),
    TypeError(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::WidgetError(msg) => write!(f, "Widget error: {}", msg),
            Error::LayoutError(msg) => write!(f, "Layout error: {}", msg),
            Error::RenderError(msg) => write!(f, "Render error: {}", msg),
            Error::PlatformError(msg) => write!(f, "Platform error: {}", msg),
            Error::PluginError(msg) => write!(f, "Plugin error: {}", msg),
            Error::TypeError(msg) => write!(f, "Type error: {}", msg),
        }
    }
}

impl std::error::Error for Error {}

/// Thread-safe ID generator whose clones share the same underlying atomic counters.
#[derive(Debug, Default)]
pub struct IdGenerator {
    widget_counter: Arc<AtomicU64>,
    component_counter: Arc<AtomicU64>,
}

impl Clone for IdGenerator {
    fn clone(&self) -> Self {
        Self {
            widget_counter: Arc::clone(&self.widget_counter),
            component_counter: Arc::clone(&self.component_counter),
        }
    }
}

impl IdGenerator {
    pub fn new() -> Self {
        Self {
            widget_counter: Arc::new(AtomicU64::new(1)),
            component_counter: Arc::new(AtomicU64::new(1)),
        }
    }

    pub fn next_widget_id(&self) -> WidgetId {
        WidgetId(self.widget_counter.fetch_add(1, Ordering::SeqCst))
    }

    pub fn next_component_id(&self) -> ComponentId {
        ComponentId(self.component_counter.fetch_add(1, Ordering::SeqCst))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_widget_id_uniqueness() {
        let generator = IdGenerator::new();
        let id1 = generator.next_widget_id();
        let id2 = generator.next_widget_id();
        assert_ne!(id1, id2);
    }

    #[test]
    fn test_component_id_uniqueness() {
        let generator = IdGenerator::new();
        let id1 = generator.next_component_id();
        let id2 = generator.next_component_id();
        assert_ne!(id1, id2);
    }

    #[test]
    fn test_error_display() {
        let err = Error::WidgetError("test".to_string());
        assert_eq!(format!("{}", err), "Widget error: test");
    }
}
