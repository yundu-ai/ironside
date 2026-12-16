mod state;
mod static_loader;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use ironside_core::agent::{Actor, CapabilityPolicy};
use ironside_core::semantic::SemanticKey;

use crate::api::{
    CapabilityHandle, DEFAULT_MAX_HOST_PAYLOAD_BYTES, ExtensionPointId, HostServices,
    NoopHostBridge, PluginContext, PluginHostBridge, PluginId, PluginLifecycle, PluginLogEntry,
    RegistryHandle,
};
use crate::error::PluginError;
use crate::manifest::{HostManifestContext, PluginManifest, RuntimeType};

pub use state::{PluginInstance, PluginState, SandboxLimits};

use state::{build_metadata, cleanup_plugin_resources, validate_manifest_and_capabilities};
pub(crate) use static_loader::{PluginBackend, StaticPluginBackend};

/// Plugin host runtime enforcing manifest validation, default-deny `CapabilityPolicy` gating,
/// lifecycle transitions, and automatic resource reclamation.
pub struct PluginRuntime {
    plugins: Vec<PluginInstance>,
    registry: RegistryHandle,
    policy: CapabilityPolicy,
    host_context: HostManifestContext,
    next_id: u64,
    #[cfg(feature = "wasm-sandbox")]
    wasm_engine: crate::wasm::WasmPluginEngine,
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
            #[cfg(feature = "wasm-sandbox")]
            wasm_engine: crate::wasm::WasmPluginEngine::new()
                .expect("default wasmtime sandbox engine configuration must succeed"),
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

    /// Advances the shared Wasmtime engine epoch counter to trigger deadline interrupts.
    #[cfg(feature = "wasm-sandbox")]
    pub fn increment_wasm_epoch(&self) {
        self.wasm_engine.increment_epoch();
    }

    /// Returns a thread-safe handle to advance the engine epoch during blocking WASM calls.
    #[cfg(feature = "wasm-sandbox")]
    pub fn wasm_epoch_ticker(&self) -> crate::wasm::EpochTicker {
        self.wasm_engine.epoch_ticker()
    }

    /// Loads a manifest-only plugin after validating the manifest and load-time capability grants.
    pub fn load_plugin(&mut self, manifest: PluginManifest) -> Result<PluginId, PluginError> {
        self.register_loaded_plugin(manifest, None, DEFAULT_MAX_HOST_PAYLOAD_BYTES)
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
        self.register_loaded_plugin(
            manifest,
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
            self.wasm_engine
                .instantiate(id, &manifest.plugin.id, component_bytes, limits)?;
        self.next_id += 1;
        let metadata = build_metadata(id, &manifest, validated.version);
        let granted_capabilities = manifest.capabilities.clone();
        self.plugins.push(PluginInstance {
            id,
            state: PluginState::Loaded,
            metadata,
            manifest,
            granted_capabilities,
            declared_islands: BTreeSet::new(),
            diagnostic_logs: Vec::new(),
            max_host_payload_bytes: max_payload,
            backend: Some(Box::new(instance)),
        });
        Ok(id)
    }

    pub fn init_plugin(&mut self, plugin_id: PluginId) -> Result<(), PluginError> {
        let mut bridge = NoopHostBridge;
        self.init_plugin_with_bridge(plugin_id, &mut bridge)
    }

    /// Transitions a plugin from `Loaded` to `Initialized`, isolating it into `Failed` and reclaiming resources on error.
    pub fn init_plugin_with_bridge(
        &mut self,
        plugin_id: PluginId,
        bridge: &mut dyn PluginHostBridge,
    ) -> Result<(), PluginError> {
        let idx = self.find_plugin_index(plugin_id)?;
        if self.plugins[idx].state != PluginState::Loaded {
            return Err(PluginError::InvalidStateTransition {
                plugin_id,
                from: format!("{:?}", self.plugins[idx].state),
                to: "Initialized".to_string(),
            });
        }

        let caps = self.build_capability_handle(idx);
        let plugin_key = self.plugins[idx].metadata.plugin_key.clone();
        let context = PluginContext {
            plugin_id,
            plugin_key: plugin_key.clone(),
            host_api_version: self.host_context.host_api_version.to_string(),
            actor: Actor::plugin(plugin_key),
            capabilities: caps.clone(),
        };

        let result = self.invoke_backend(idx, &caps, bridge, |backend, host| {
            backend.on_init(&context, host)
        });
        match result {
            Ok(()) => {
                self.plugins[idx].state = PluginState::Initialized;
                Ok(())
            }
            Err(err) => {
                self.isolate_failed_plugin(idx, err.to_string(), bridge);
                Err(err)
            }
        }
    }

    pub fn activate_plugin(&mut self, plugin_id: PluginId) -> Result<(), PluginError> {
        let mut bridge = NoopHostBridge;
        self.activate_plugin_with_bridge(plugin_id, &mut bridge)
    }

    /// Activates a plugin from `Initialized` or `Deactivated` into `Running`, registering manifest
    /// contributions and atomically rolling back all contributions and islands into `Failed` on error.
    pub fn activate_plugin_with_bridge(
        &mut self,
        plugin_id: PluginId,
        bridge: &mut dyn PluginHostBridge,
    ) -> Result<(), PluginError> {
        let idx = self.find_plugin_index(plugin_id)?;
        if !matches!(
            self.plugins[idx].state,
            PluginState::Initialized | PluginState::Deactivated
        ) {
            return Err(PluginError::InvalidStateTransition {
                plugin_id,
                from: format!("{:?}", self.plugins[idx].state),
                to: "Running".to_string(),
            });
        }

        let caps = self.build_capability_handle(idx);
        let contributes = self.plugins[idx].manifest.contributes.clone();
        for contribution in contributes {
            let point_id = match ExtensionPointId::from_owned(contribution.extension_point) {
                Ok(id) => id,
                Err(err) => {
                    self.isolate_failed_plugin(idx, err.to_string(), bridge);
                    return Err(err.into());
                }
            };
            if let Err(err) =
                self.registry
                    .register_contribution(plugin_id, &caps, point_id, contribution.data)
            {
                self.isolate_failed_plugin(idx, err.to_string(), bridge);
                return Err(err.into());
            }
        }

        self.plugins[idx].state = PluginState::Activated;
        let result = self.invoke_backend(idx, &caps, bridge, |backend, host| {
            backend.on_activate(host)
        });
        match result {
            Ok(()) => {
                self.plugins[idx].state = PluginState::Running;
                Ok(())
            }
            Err(err) => {
                self.isolate_failed_plugin(idx, err.to_string(), bridge);
                Err(err)
            }
        }
    }

    pub fn deactivate_plugin(&mut self, plugin_id: PluginId) -> Result<(), PluginError> {
        let mut bridge = NoopHostBridge;
        self.deactivate_plugin_with_bridge(plugin_id, &mut bridge)
    }

    /// Deactivates a `Running` plugin and idempotently reclaims all registered contributions and
    /// declared native islands, even if `on_deactivate` fails.
    pub fn deactivate_plugin_with_bridge(
        &mut self,
        plugin_id: PluginId,
        bridge: &mut dyn PluginHostBridge,
    ) -> Result<(), PluginError> {
        let idx = self.find_plugin_index(plugin_id)?;
        if self.plugins[idx].state != PluginState::Running {
            return Err(PluginError::InvalidStateTransition {
                plugin_id,
                from: format!("{:?}", self.plugins[idx].state),
                to: "Deactivated".to_string(),
            });
        }

        self.plugins[idx].state = PluginState::Deactivating;
        let caps = self.build_capability_handle(idx);
        let result = self.invoke_backend(idx, &caps, bridge, |backend, host| {
            backend.on_deactivate(host)
        });

        cleanup_plugin_resources(&mut self.plugins[idx], &mut self.registry, bridge);
        match result {
            Ok(()) => {
                self.plugins[idx].state = PluginState::Deactivated;
                Ok(())
            }
            Err(err) => {
                self.plugins[idx].backend = None;
                self.plugins[idx].state = PluginState::Failed(err.to_string());
                Err(err)
            }
        }
    }

    pub fn unload_plugin(&mut self, plugin_id: PluginId) -> Result<(), PluginError> {
        let mut bridge = NoopHostBridge;
        self.unload_plugin_with_bridge(plugin_id, &mut bridge)
    }

    /// Unloads a plugin by running best-effort `on_unload`, dropping its backend instance, and
    /// idempotently reclaiming all contributions and native islands.
    pub fn unload_plugin_with_bridge(
        &mut self,
        plugin_id: PluginId,
        bridge: &mut dyn PluginHostBridge,
    ) -> Result<(), PluginError> {
        let idx = self.find_plugin_index(plugin_id)?;
        if self.plugins[idx].state == PluginState::Unloaded {
            return Err(PluginError::InvalidStateTransition {
                plugin_id,
                from: "Unloaded".to_string(),
                to: "Unloaded".to_string(),
            });
        }

        let caps = self.build_capability_handle(idx);
        let _ = self.invoke_backend(idx, &caps, bridge, |backend, host| {
            backend.on_unload(host);
            Ok(())
        });

        self.plugins[idx].backend = None;
        cleanup_plugin_resources(&mut self.plugins[idx], &mut self.registry, bridge);
        self.plugins[idx].state = PluginState::Unloaded;
        Ok(())
    }

    pub fn mark_plugin_failed(
        &mut self,
        plugin_id: PluginId,
        reason: impl Into<String>,
    ) -> Result<(), PluginError> {
        let mut bridge = NoopHostBridge;
        self.mark_plugin_failed_with_bridge(plugin_id, reason, &mut bridge)
    }

    /// Transitions a plugin into `PluginState::Failed`, dropping its backend and reclaiming all
    /// contributions and declared native islands.
    pub fn mark_plugin_failed_with_bridge(
        &mut self,
        plugin_id: PluginId,
        reason: impl Into<String>,
        bridge: &mut dyn PluginHostBridge,
    ) -> Result<(), PluginError> {
        let idx = self.find_plugin_index(plugin_id)?;
        self.isolate_failed_plugin(idx, reason.into(), bridge);
        Ok(())
    }

    fn register_loaded_plugin(
        &mut self,
        manifest: PluginManifest,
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
        let metadata = build_metadata(id, &manifest, validated.version);
        let granted_capabilities = manifest.capabilities.clone();
        self.plugins.push(PluginInstance {
            id,
            state: PluginState::Loaded,
            metadata,
            manifest,
            granted_capabilities,
            declared_islands: BTreeSet::new(),
            diagnostic_logs: Vec::new(),
            max_host_payload_bytes,
            backend,
        });
        Ok(id)
    }

    fn build_capability_handle(&self, idx: usize) -> CapabilityHandle {
        let entry = &self.plugins[idx];
        CapabilityHandle::for_plugin_with_grants(
            entry.metadata.plugin_key.clone(),
            self.policy.clone(),
            entry.granted_capabilities.iter().cloned(),
        )
    }

    fn invoke_backend<F>(
        &mut self,
        idx: usize,
        caps: &CapabilityHandle,
        bridge: &mut dyn PluginHostBridge,
        call: F,
    ) -> Result<(), PluginError>
    where
        F: FnOnce(&mut dyn PluginBackend, &mut HostServices<'_>) -> Result<(), PluginError>,
    {
        let entry = &mut self.plugins[idx];
        let Some(backend) = entry.backend.as_deref_mut() else {
            return Ok(());
        };
        let mut host = HostServices::new(
            entry.id,
            &entry.metadata.plugin_key,
            caps,
            &mut self.registry,
            bridge,
            &mut entry.declared_islands,
            &mut entry.diagnostic_logs,
            entry.max_host_payload_bytes,
        );
        call(backend, &mut host)
    }

    fn find_plugin_index(&self, plugin_id: PluginId) -> Result<usize, PluginError> {
        self.plugins
            .iter()
            .position(|p| p.id == plugin_id)
            .ok_or(PluginError::PluginNotFound(plugin_id))
    }

    fn isolate_failed_plugin(
        &mut self,
        idx: usize,
        reason: String,
        bridge: &mut dyn PluginHostBridge,
    ) {
        self.plugins[idx].backend = None;
        cleanup_plugin_resources(&mut self.plugins[idx], &mut self.registry, bridge);
        self.plugins[idx].state = PluginState::Failed(reason);
    }
}

impl Default for PluginRuntime {
    fn default() -> Self {
        Self::new()
    }
}
