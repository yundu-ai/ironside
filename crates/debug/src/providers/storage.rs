//! Storage inspection provider trait (`Preferences`, `SecureStorage`, `ActionLog`, and
//! application-registered SQLite/KV stores).

use std::sync::{Arc, Mutex, OnceLock};

/// Logical category of an inspected storage entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StorageScope {
    Preferences,
    SecureStorage,
    ActionLog,
    AppCustom,
}

impl StorageScope {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Preferences => "preferences",
            Self::SecureStorage => "secure_storage",
            Self::ActionLog => "action_log",
            Self::AppCustom => "app_custom",
        }
    }
}

/// Single key-value entry surfaced in the DevTools Storage panel.
///
/// Sensitive values (e.g. Keychain / Keystore secrets) should set `redacted = true` and pass a
/// masked preview string so secrets never leak over local debug transports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageEntry {
    pub provider: String,
    pub scope: StorageScope,
    pub key: String,
    pub value_preview: String,
    pub size_bytes: usize,
    pub redacted: bool,
}

/// Pull-based provider trait implemented by OS storage bridges or application SQLite/KV layers.
pub trait StorageInspectorProvider: Send + Sync {
    fn provider_name(&self) -> &str;
    fn list_entries(&self) -> Vec<StorageEntry>;
}

fn registry() -> &'static Mutex<Vec<Arc<dyn StorageInspectorProvider>>> {
    static REGISTRY: OnceLock<Mutex<Vec<Arc<dyn StorageInspectorProvider>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(Vec::new()))
}

/// Registers a [`StorageInspectorProvider`] for DevTools inspection.
pub fn register_storage_provider(provider: Arc<dyn StorageInspectorProvider>) {
    if let Ok(mut guard) = registry().lock() {
        guard.push(provider);
    }
}

/// Removes all registered [`StorageInspectorProvider`] instances.
pub fn clear_storage_providers() {
    if let Ok(mut guard) = registry().lock() {
        guard.clear();
    }
}

/// Collects entries from all registered storage providers.
pub fn snapshot_storage_entries() -> Vec<StorageEntry> {
    let providers = {
        let Ok(guard) = registry().lock() else {
            return Vec::new();
        };
        guard.clone()
    };
    let mut entries = Vec::new();
    for provider in providers {
        entries.extend(provider.list_entries());
    }
    entries
}
