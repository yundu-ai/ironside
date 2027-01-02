//! Plugin lifecycle transitions (`init`, `activate`, `deactivate`, `unload`, `fail`) and
//! automatic resource isolation for [`PluginRuntime`].

use ironside_core::agent::Actor;

use crate::api::{
    CapabilityHandle, ExtensionPointId, HostServices, NoopHostBridge, PluginContext,
    PluginHostBridge, PluginId,
};
use crate::error::PluginError;

use super::state::{PluginState, cleanup_plugin_resources};
use super::{PluginBackend, PluginRuntime};

impl PluginRuntime {
    pub fn init_plugin(&mut self, plugin_id: PluginId) -> Result<(), PluginError> {
        let mut bridge = NoopHostBridge;
        self.init_plugin_with_bridge(plugin_id, &mut bridge)
    }

    /// Transitions a plugin from `Loaded` to `Initialized`, isolating it into `Failed` and
    /// reclaiming resources on error.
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
                self.plugins[idx].deferred_loader = None;
                self.plugins[idx].state = PluginState::Failed(err.to_string());
                Err(err)
            }
        }
    }

    pub fn unload_plugin(&mut self, plugin_id: PluginId) -> Result<(), PluginError> {
        let mut bridge = NoopHostBridge;
        self.unload_plugin_with_bridge(plugin_id, &mut bridge)
    }

    /// Unloads a plugin by running best-effort `on_unload`, dropping its backend or deferred loader,
    /// and idempotently reclaiming all contributions and native islands.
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
        self.plugins[idx].deferred_loader = None;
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

    pub(crate) fn isolate_failed_plugin(
        &mut self,
        idx: usize,
        reason: String,
        bridge: &mut dyn PluginHostBridge,
    ) {
        self.plugins[idx].backend = None;
        self.plugins[idx].deferred_loader = None;
        cleanup_plugin_resources(&mut self.plugins[idx], &mut self.registry, bridge);
        self.plugins[idx].state = PluginState::Failed(reason);
    }
}
