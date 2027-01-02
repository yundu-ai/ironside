use std::collections::BTreeSet;

use ironside_core::agent::{ActionRisk, Actor, CapabilityPolicy};
use ironside_core::semantic::SemanticKey;

use crate::api::{
    CAPABILITY_EXTENSION_REGISTER, CAPABILITY_ISLAND_DECLARE, CAPABILITY_SEMANTIC_READ,
    DEFAULT_MAX_HOST_PAYLOAD_BYTES, PluginHostBridge, PluginId, PluginLifecycle, PluginLogEntry,
    PluginMetadata, PluginVersion, RegistryHandle,
};
use crate::error::PluginError;
use crate::manifest::{
    ActivationEvent, HostManifestContext, LazyPluginManifest, PluginManifest, ValidatedManifest,
    validate_activation_events, validate_manifest,
};

use super::PluginBackend;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxLimits {
    /// Maximum Wasmtime fuel units allocated per host-to-guest call.
    pub max_fuel_per_call: u64,
    /// Maximum epoch ticks per call; `None` disables epoch interruption.
    pub epoch_deadline_ticks: Option<u64>,
    /// Maximum linear memory per plugin instance, in bytes.
    pub max_memory_bytes: usize,
    pub max_table_elements: usize,
    pub max_instances: usize,
    pub max_host_payload_bytes: usize,
}

impl Default for SandboxLimits {
    fn default() -> Self {
        Self {
            max_fuel_per_call: 1_000_000,
            epoch_deadline_ticks: Some(100),
            max_memory_bytes: 16 * 1024 * 1024,
            max_table_elements: 10_000,
            max_instances: 10,
            max_host_payload_bytes: DEFAULT_MAX_HOST_PAYLOAD_BYTES,
        }
    }
}

impl SandboxLimits {
    pub fn with_max_fuel_per_call(mut self, fuel: u64) -> Self {
        self.max_fuel_per_call = fuel;
        self
    }

    pub fn with_epoch_deadline_ticks(mut self, ticks: Option<u64>) -> Self {
        self.epoch_deadline_ticks = ticks;
        self
    }

    pub fn with_max_memory_bytes(mut self, bytes: usize) -> Self {
        self.max_memory_bytes = bytes;
        self
    }

    pub fn with_max_host_payload_bytes(mut self, bytes: usize) -> Self {
        self.max_host_payload_bytes = bytes;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginState {
    Discovered,
    ManifestValidated,
    DependenciesResolved,
    PermissionGranted,
    /// Manifest and capabilities validated at cold startup, but backend instantiation is deferred
    /// until a matching [`ActivationEvent`] fires (ADR-0043 §3.3).
    RegisteredLazy,
    Loaded,
    Initialized,
    Activated,
    Running,
    Deactivating,
    Deactivated,
    Unloaded,
    Failed(String),
    Rejected(String),
}

/// Alias emphasizing lifecycle state semantics alongside [`PluginState`].
pub type PluginLifecycleState = PluginState;

pub(crate) enum DeferredPluginLoader {
    ManifestOnly,
    Static(Box<dyn FnOnce() -> Box<dyn PluginLifecycle> + Send>),
    #[cfg(feature = "wasm-sandbox")]
    Wasm {
        component_bytes: Vec<u8>,
        limits: SandboxLimits,
    },
}

pub struct PluginInstance {
    pub id: PluginId,
    pub state: PluginState,
    pub metadata: PluginMetadata,
    pub(crate) manifest: PluginManifest,
    pub(crate) activation_events: Vec<ActivationEvent>,
    pub(crate) granted_capabilities: Vec<String>,
    pub(crate) declared_islands: BTreeSet<SemanticKey>,
    pub(crate) diagnostic_logs: Vec<PluginLogEntry>,
    pub(crate) max_host_payload_bytes: usize,
    pub(crate) backend: Option<Box<dyn PluginBackend>>,
    pub(crate) deferred_loader: Option<DeferredPluginLoader>,
}

impl PluginInstance {
    pub fn plugin_key(&self) -> &str {
        &self.metadata.plugin_key
    }

    pub fn activation_events(&self) -> &[ActivationEvent] {
        &self.activation_events
    }

    pub fn granted_capabilities(&self) -> &[String] {
        &self.granted_capabilities
    }

    pub fn declared_islands(&self) -> &BTreeSet<SemanticKey> {
        &self.declared_islands
    }

    pub fn diagnostic_logs(&self) -> &[PluginLogEntry] {
        &self.diagnostic_logs
    }
}

pub(crate) fn build_metadata(
    id: PluginId,
    manifest: &PluginManifest,
    version: PluginVersion,
) -> PluginMetadata {
    PluginMetadata {
        id,
        plugin_key: manifest.plugin.id.clone(),
        name: manifest.plugin.name.clone(),
        version,
        api_version: manifest.plugin.api.clone(),
        license: manifest.plugin.license.clone(),
        description: manifest.plugin.description.clone(),
        author: manifest.plugin.author.clone(),
    }
}

pub(crate) fn is_capability_load_permitted(
    policy: &CapabilityPolicy,
    actor: &Actor,
    capability: &str,
) -> bool {
    if capability == CAPABILITY_SEMANTIC_READ {
        return policy.may_invoke_action(actor, capability, ActionRisk::Read);
    }
    if capability == CAPABILITY_EXTENSION_REGISTER
        || capability.starts_with("extension.register.")
        || capability == CAPABILITY_ISLAND_DECLARE
    {
        return policy.may_invoke_action(actor, capability, ActionRisk::Write);
    }
    [
        ActionRisk::Read,
        ActionRisk::Write,
        ActionRisk::Destructive,
        ActionRisk::External,
    ]
    .into_iter()
    .any(|risk| policy.may_invoke_action(actor, capability, risk))
}

pub(crate) fn validate_manifest_and_capabilities(
    plugins: &[PluginInstance],
    policy: &CapabilityPolicy,
    host_context: &HostManifestContext,
    manifest: &PluginManifest,
) -> Result<ValidatedManifest, PluginError> {
    let validated = validate_manifest(manifest, host_context)?;
    let duplicate_active = plugins.iter().any(|existing| {
        existing.metadata.plugin_key == manifest.plugin.id
            && !matches!(
                existing.state,
                PluginState::Unloaded | PluginState::Failed(_) | PluginState::Rejected(_)
            )
    });
    if duplicate_active {
        return Err(PluginError::DuplicatePluginId(manifest.plugin.id.clone()));
    }

    let actor = Actor::plugin(manifest.plugin.id.clone());
    for cap in &manifest.capabilities {
        if !is_capability_load_permitted(policy, &actor, cap) {
            return Err(PluginError::CapabilityDenied {
                plugin_id: manifest.plugin.id.clone(),
                capability: cap.clone(),
            });
        }
    }
    Ok(validated)
}

pub(crate) fn validate_lazy_manifest_and_capabilities(
    plugins: &[PluginInstance],
    policy: &CapabilityPolicy,
    host_context: &HostManifestContext,
    manifest: &LazyPluginManifest,
) -> Result<ValidatedManifest, PluginError> {
    validate_activation_events(&manifest.activation_events)?;
    validate_manifest_and_capabilities(plugins, policy, host_context, &manifest.manifest)
}

pub(crate) fn cleanup_plugin_resources(
    instance: &mut PluginInstance,
    registry: &mut RegistryHandle,
    bridge: &mut dyn PluginHostBridge,
) {
    let plugin_id = instance.id;
    let plugin_key = instance.metadata.plugin_key.clone();
    registry.revoke_all_for_plugin(plugin_id);
    let islands: Vec<SemanticKey> = std::mem::take(&mut instance.declared_islands)
        .into_iter()
        .collect();
    for key in islands {
        let _ = bridge.revoke_native_island(&plugin_key, &key);
    }
}
