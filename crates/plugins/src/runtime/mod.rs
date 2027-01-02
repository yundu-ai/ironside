mod lazy;
mod lifecycle;
mod state;
mod static_loader;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
#[cfg(feature = "wasm-sandbox")]
use std::sync::OnceLock;

use ironside_core::agent::CapabilityPolicy;
use ironside_core::semantic::SemanticKey;

use crate::api::{
    DEFAULT_MAX_HOST_PAYLOAD_BYTES, PluginId, PluginLifecycle, PluginLogEntry, RegistryHandle,
};
use crate::error::PluginError;
use crate::manifest::{ActivationEvent, HostManifestContext, PluginManifest, RuntimeType};

pub use lazy::{ActivationBatchReport, LazyActivationStats};
pub use state::{PluginInstance, PluginLifecycleState, PluginState, SandboxLimits};

use state::{build_metadata, validate_manifest_and_capabilities};
pub(crate) use static_loader::{PluginBackend, StaticPluginBackend};

/// Plugin host runtime enforcing manifest validation, default-deny `CapabilityPolicy` gating,
/// lifecycle transitions, lazy event-driven activation, and automatic resource reclamation.
pub struct PluginRuntime {
    pub(crate) plugins: Vec<PluginInstance>,
    pub(crate) registry: RegistryHandle,
    pub(crate) policy: CapabilityPolicy,
    pub(crate) host_context: HostManifestContext,
    pub(crate) next_id: u64,
    pub(crate) eager_loaded_count: usize,
    pub(crate) deferred_registered_count: usize,
    pub(crate) activated_on_demand_count: usize,
    pub(crate) wasm_instantiation_count: usize,
    #[cfg(feature = "wasm-sandbox")]
    wasm_engine: OnceLock<crate::wasm::WasmPluginEngine>,
}

impl PluginRuntime {
    /// Creates a runtime initialized with `CapabilityPolicy::default_deny()`.
    pub fn new() -> Self {
        Self::with_policy(CapabilityPolicy::default_deny())
    }

    pub fn with_policy(policy: CapabilityPolicy) -> Self {
        Self {
            plugins: Vec::new(),
            registry: RegistryHandle::new(),
            policy,
            host_context: HostManifestContext::default(),
            next_id: 1,
            eager_loaded_count: 0,
            deferred_registered_count: 0,
            activated_on_demand_count: 0,
            wasm_instantiation_count: 0,
            #[cfg(feature = "wasm-sandbox")]
            wasm_engine: OnceLock::new(),
        }
    }

    pub fn with_host_context(mut self, host_context: HostManifestContext) -> Self {
        self.host_context = host_context;
        self
    }

    pub fn host_context(&self) -> &HostManifestContext {
        &self.host_context
    }

    pub fn policy(&self) -> &CapabilityPolicy {
        &self.policy
    }

    /// Replaces the active `CapabilityPolicy`; subsequent host calls evaluate against the new policy immediately.
    pub fn set_policy(&mut self, policy: CapabilityPolicy) {
        self.policy = policy;
    }

    pub fn registry(&self) -> &RegistryHandle {
        &self.registry
    }

    pub fn registry_mut(&mut self) -> &mut RegistryHandle {
        &mut self.registry
    }

    pub fn plugins(&self) -> &[PluginInstance] {
        &self.plugins
    }

    pub fn get_plugin(&self, plugin_id: PluginId) -> Option<&PluginInstance> {
        self.plugins.iter().find(|p| p.id == plugin_id)
    }

    pub fn get_plugin_state(&self, plugin_id: PluginId) -> Option<PluginState> {
        self.get_plugin(plugin_id).map(|p| p.state.clone())
    }

    pub fn get_plugin_logs(&self, plugin_id: PluginId) -> Option<&[PluginLogEntry]> {
        self.get_plugin(plugin_id)
            .map(|p| p.diagnostic_logs.as_slice())
    }

    pub fn declared_islands_for_plugin(
        &self,
        plugin_id: PluginId,
    ) -> Option<&BTreeSet<SemanticKey>> {
        self.get_plugin(plugin_id).map(|p| &p.declared_islands)
    }

    /// Returns `true` once the shared Wasmtime engine has been lazily initialized.
    #[cfg(feature = "wasm-sandbox")]
    pub fn is_wasm_engine_initialized(&self) -> bool {
        self.wasm_engine.get().is_some()
    }

    /// Advances the shared Wasmtime engine epoch counter if the engine has been initialized.
    #[cfg(feature = "wasm-sandbox")]
    pub fn increment_wasm_epoch(&self) {
        if let Some(engine) = self.wasm_engine.get() {
            engine.increment_epoch();
        }
    }

    /// Returns a thread-safe handle to advance the engine epoch during blocking WASM calls.
    #[cfg(feature = "wasm-sandbox")]
    pub fn wasm_epoch_ticker(&self) -> crate::wasm::EpochTicker {
        self.wasm_engine()
            .expect("default wasmtime sandbox engine configuration must succeed")
            .epoch_ticker()
    }

    #[cfg(feature = "wasm-sandbox")]
    pub(crate) fn wasm_engine(&self) -> Result<&crate::wasm::WasmPluginEngine, PluginError> {
        if let Some(engine) = self.wasm_engine.get() {
            return Ok(engine);
        }
        let created = crate::wasm::WasmPluginEngine::new()?;
        Ok(self.wasm_engine.get_or_init(|| created))
    }

    /// Loads a manifest-only plugin after validating the manifest and load-time capability grants.
    pub fn load_plugin(&mut self, manifest: PluginManifest) -> Result<PluginId, PluginError> {
        self.register_loaded_plugin_with_events(
            manifest,
            Vec::new(),
            None,
            DEFAULT_MAX_HOST_PAYLOAD_BYTES,
        )
    }

    /// Loads a static plugin after checking `runtime == RuntimeType::Static`, manifest validity, and capability grants.
    pub fn load_static_plugin(
        &mut self,
        manifest: PluginManifest,
        plugin: Box<dyn PluginLifecycle>,
    ) -> Result<PluginId, PluginError> {
        if manifest.plugin.runtime != RuntimeType::Static {
            return Err(PluginError::RuntimeMismatch {
                expected: "static".to_string(),
                actual: format!("{:?}", manifest.plugin.runtime).to_lowercase(),
            });
        }
        self.register_loaded_plugin_with_events(
            manifest,
            Vec::new(),
            Some(Box::new(StaticPluginBackend::new(plugin))),
            DEFAULT_MAX_HOST_PAYLOAD_BYTES,
        )
    }

    /// Loads a WASM component plugin, validating the manifest and capability grants before compiling
    /// or instantiating `component_bytes`.
    #[cfg(feature = "wasm-sandbox")]
    pub fn load_wasm_plugin(
        &mut self,
        manifest: PluginManifest,
        component_bytes: &[u8],
        limits: SandboxLimits,
    ) -> Result<PluginId, PluginError> {
        self.load_wasm_plugin_with_events(manifest, Vec::new(), component_bytes, limits)
    }

    #[cfg(feature = "wasm-sandbox")]
    pub(crate) fn load_wasm_plugin_with_events(
        &mut self,
        manifest: PluginManifest,
        activation_events: Vec<ActivationEvent>,
        component_bytes: &[u8],
        limits: SandboxLimits,
    ) -> Result<PluginId, PluginError> {
        if manifest.plugin.runtime != RuntimeType::Wasm {
            return Err(PluginError::RuntimeMismatch {
                expected: "wasm".to_string(),
                actual: format!("{:?}", manifest.plugin.runtime).to_lowercase(),
            });
        }
        let validated = validate_manifest_and_capabilities(
            &self.plugins,
            &self.policy,
            &self.host_context,
            &manifest,
        )?;
        let id = PluginId::new(self.next_id);
        let max_payload = limits.max_host_payload_bytes;
        let instance =
            self.wasm_engine()?
                .instantiate(id, &manifest.plugin.id, component_bytes, limits)?;
        self.next_id += 1;
        self.eager_loaded_count += 1;
        self.wasm_instantiation_count += 1;
        let metadata = build_metadata(id, &manifest, validated.version);
        let granted_capabilities = manifest.capabilities.clone();
        self.plugins.push(PluginInstance {
            id,
            state: PluginState::Loaded,
            metadata,
            manifest,
            activation_events,
            granted_capabilities,
            declared_islands: BTreeSet::new(),
            diagnostic_logs: Vec::new(),
            max_host_payload_bytes: max_payload,
            backend: Some(Box::new(instance)),
            deferred_loader: None,
        });
        Ok(id)
    }

    pub(crate) fn register_loaded_plugin_with_events(
        &mut self,
        manifest: PluginManifest,
        activation_events: Vec<ActivationEvent>,
        backend: Option<Box<dyn PluginBackend>>,
        max_host_payload_bytes: usize,
    ) -> Result<PluginId, PluginError> {
        let validated = validate_manifest_and_capabilities(
            &self.plugins,
            &self.policy,
            &self.host_context,
            &manifest,
        )?;
        let id = PluginId::new(self.next_id);
        self.next_id += 1;
        self.eager_loaded_count += 1;
        let metadata = build_metadata(id, &manifest, validated.version);
        let granted_capabilities = manifest.capabilities.clone();
        self.plugins.push(PluginInstance {
            id,
            state: PluginState::Loaded,
            metadata,
            manifest,
            activation_events,
            granted_capabilities,
            declared_islands: BTreeSet::new(),
            diagnostic_logs: Vec::new(),
            max_host_payload_bytes,
            backend,
            deferred_loader: None,
        });
        Ok(id)
    }

    pub(crate) fn find_plugin_index(&self, plugin_id: PluginId) -> Result<usize, PluginError> {
        self.plugins
            .iter()
            .position(|p| p.id == plugin_id)
            .ok_or(PluginError::PluginNotFound(plugin_id))
    }
}

impl Default for PluginRuntime {
    fn default() -> Self {
        Self::new()
    }
}
