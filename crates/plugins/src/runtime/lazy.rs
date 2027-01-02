//! Lazy plugin registration, event-driven activation, and cold-start savings metrics
//! (ADR-0043 §3.3).

use std::collections::BTreeSet;

use crate::api::{
    DEFAULT_MAX_HOST_PAYLOAD_BYTES, NoopHostBridge, PluginHostBridge, PluginId, PluginLifecycle,
};
use crate::error::PluginError;
use crate::manifest::{ActivationEvent, LazyPluginManifest, RuntimeType};

use super::state::{
    DeferredPluginLoader, PluginInstance, PluginState, build_metadata,
    validate_lazy_manifest_and_capabilities,
};
use super::{PluginBackend, PluginRuntime, StaticPluginBackend};

#[cfg(feature = "wasm-sandbox")]
use super::SandboxLimits;

/// Cold-start savings and on-demand activation counters tracked by [`PluginRuntime`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LazyActivationStats {
    pub total_registered: usize,
    pub eager_loaded: usize,
    pub deferred_registered: usize,
    pub currently_deferred: usize,
    pub activated_on_demand: usize,
    pub skipped_cold_start_instantiations: usize,
    pub wasm_instantiations: usize,
}

/// Outcome of dispatching an [`ActivationEvent`] to [`PluginRuntime::activate_matching`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivationBatchReport {
    pub event: ActivationEvent,
    pub activated: Vec<PluginId>,
    pub failed: Vec<(PluginId, String)>,
    pub stats: LazyActivationStats,
}

impl PluginRuntime {
    /// Explicitly registers a manifest-only plugin in [`PluginState::RegisteredLazy`] without
    /// instantiating or running lifecycle hooks until an activation event fires.
    pub fn register_lazy(
        &mut self,
        manifest: impl Into<LazyPluginManifest>,
    ) -> Result<PluginId, PluginError> {
        let lazy = manifest.into();
        self.push_deferred_plugin(
            lazy,
            DeferredPluginLoader::ManifestOnly,
            DEFAULT_MAX_HOST_PAYLOAD_BYTES,
        )
    }

    /// Explicitly registers a static plugin factory in [`PluginState::RegisteredLazy`].
    ///
    /// `factory` is **not** invoked during registration; it runs only when a matching
    /// [`ActivationEvent`] triggers activation.
    pub fn register_lazy_static_plugin(
        &mut self,
        manifest: impl Into<LazyPluginManifest>,
        factory: impl FnOnce() -> Box<dyn PluginLifecycle> + Send + 'static,
    ) -> Result<PluginId, PluginError> {
        let lazy = manifest.into();
        if lazy.manifest.plugin.runtime != RuntimeType::Static {
            return Err(PluginError::RuntimeMismatch {
                expected: "static".to_string(),
                actual: format!("{:?}", lazy.manifest.plugin.runtime).to_lowercase(),
            });
        }
        self.push_deferred_plugin(
            lazy,
            DeferredPluginLoader::Static(Box::new(factory)),
            DEFAULT_MAX_HOST_PAYLOAD_BYTES,
        )
    }

    /// Explicitly registers a WASM component plugin in [`PluginState::RegisteredLazy`].
    ///
    /// Validates the manifest and capability grants at cold startup without initializing Wasmtime,
    /// compiling `component_bytes`, or instantiating a sandbox.
    #[cfg(feature = "wasm-sandbox")]
    pub fn register_lazy_wasm_plugin(
        &mut self,
        manifest: impl Into<LazyPluginManifest>,
        component_bytes: Vec<u8>,
        limits: SandboxLimits,
    ) -> Result<PluginId, PluginError> {
        let lazy = manifest.into();
        if lazy.manifest.plugin.runtime != RuntimeType::Wasm {
            return Err(PluginError::RuntimeMismatch {
                expected: "wasm".to_string(),
                actual: format!("{:?}", lazy.manifest.plugin.runtime).to_lowercase(),
            });
        }
        let max_payload = limits.max_host_payload_bytes;
        self.push_deferred_plugin(
            lazy,
            DeferredPluginLoader::Wasm {
                component_bytes,
                limits,
            },
            max_payload,
        )
    }

    /// Registers a manifest-only plugin honoring its `activation_events`:
    /// empty or containing [`ActivationEvent::OnStartup`] loads eagerly into `Loaded`;
    /// otherwise registers lazily into [`PluginState::RegisteredLazy`].
    pub fn register_manifest_plugin(
        &mut self,
        manifest: impl Into<LazyPluginManifest>,
    ) -> Result<PluginId, PluginError> {
        let lazy = manifest.into();
        if lazy.should_activate_eagerly() {
            crate::manifest::validate_activation_events(&lazy.activation_events)?;
            self.register_loaded_plugin_with_events(
                lazy.manifest,
                lazy.activation_events,
                None,
                DEFAULT_MAX_HOST_PAYLOAD_BYTES,
            )
        } else {
            self.register_lazy(lazy)
        }
    }

    /// Registers a static plugin honoring its `activation_events`:
    /// empty or containing [`ActivationEvent::OnStartup`] invokes `factory` eagerly into `Loaded`;
    /// non-startup events defer `factory` into [`PluginState::RegisteredLazy`].
    pub fn register_static_plugin(
        &mut self,
        manifest: impl Into<LazyPluginManifest>,
        factory: impl FnOnce() -> Box<dyn PluginLifecycle> + Send + 'static,
    ) -> Result<PluginId, PluginError> {
        let lazy = manifest.into();
        if lazy.manifest.plugin.runtime != RuntimeType::Static {
            return Err(PluginError::RuntimeMismatch {
                expected: "static".to_string(),
                actual: format!("{:?}", lazy.manifest.plugin.runtime).to_lowercase(),
            });
        }
        if lazy.should_activate_eagerly() {
            crate::manifest::validate_activation_events(&lazy.activation_events)?;
            let plugin = factory();
            self.register_loaded_plugin_with_events(
                lazy.manifest,
                lazy.activation_events,
                Some(Box::new(StaticPluginBackend::new(plugin))),
                DEFAULT_MAX_HOST_PAYLOAD_BYTES,
            )
        } else {
            self.register_lazy_static_plugin(lazy, factory)
        }
    }

    /// Registers a WASM plugin honoring its `activation_events`:
    /// empty or containing [`ActivationEvent::OnStartup`] compiles and instantiates eagerly;
    /// non-startup events validate metadata only and defer Wasmtime instantiation until matched.
    #[cfg(feature = "wasm-sandbox")]
    pub fn register_wasm_plugin(
        &mut self,
        manifest: impl Into<LazyPluginManifest>,
        component_bytes: Vec<u8>,
        limits: SandboxLimits,
    ) -> Result<PluginId, PluginError> {
        let lazy = manifest.into();
        if lazy.manifest.plugin.runtime != RuntimeType::Wasm {
            return Err(PluginError::RuntimeMismatch {
                expected: "wasm".to_string(),
                actual: format!("{:?}", lazy.manifest.plugin.runtime).to_lowercase(),
            });
        }
        if lazy.should_activate_eagerly() {
            crate::manifest::validate_activation_events(&lazy.activation_events)?;
            self.load_wasm_plugin_with_events(
                lazy.manifest,
                lazy.activation_events,
                &component_bytes,
                limits,
            )
        } else {
            self.register_lazy_wasm_plugin(lazy, component_bytes, limits)
        }
    }

    /// Notifies the runtime that extension point `name` is being rendered or queried, activating
    /// any matching lazily registered plugins using [`NoopHostBridge`].
    pub fn notify_extension_point(&mut self, name: &str) -> ActivationBatchReport {
        let mut bridge = NoopHostBridge;
        self.notify_extension_point_with_bridge(name, &mut bridge)
    }

    /// Notifies the runtime that extension point `name` is active, using `bridge` for host calls.
    pub fn notify_extension_point_with_bridge(
        &mut self,
        name: &str,
        bridge: &mut dyn PluginHostBridge,
    ) -> ActivationBatchReport {
        self.activate_matching_with_bridge(
            &ActivationEvent::OnExtensionPoint(name.to_string()),
            bridge,
        )
    }

    /// Notifies the runtime that semantic action `action_name` is being dispatched.
    pub fn notify_action(&mut self, action_name: &str) -> ActivationBatchReport {
        let mut bridge = NoopHostBridge;
        self.notify_action_with_bridge(action_name, &mut bridge)
    }

    /// Notifies the runtime that semantic action `action_name` is being dispatched using `bridge`.
    pub fn notify_action_with_bridge(
        &mut self,
        action_name: &str,
        bridge: &mut dyn PluginHostBridge,
    ) -> ActivationBatchReport {
        self.activate_matching_with_bridge(
            &ActivationEvent::OnAction(action_name.to_string()),
            bridge,
        )
    }

    /// Notifies the runtime that command `command_name` has been triggered.
    pub fn notify_command(&mut self, command_name: &str) -> ActivationBatchReport {
        let mut bridge = NoopHostBridge;
        self.notify_command_with_bridge(command_name, &mut bridge)
    }

    /// Notifies the runtime that command `command_name` has been triggered using `bridge`.
    pub fn notify_command_with_bridge(
        &mut self,
        command_name: &str,
        bridge: &mut dyn PluginHostBridge,
    ) -> ActivationBatchReport {
        self.activate_matching_with_bridge(
            &ActivationEvent::OnCommand(command_name.to_string()),
            bridge,
        )
    }

    /// Instantiates, initializes, and activates every plugin currently in
    /// [`PluginState::RegisteredLazy`] whose declared `activation_events` match `event`.
    pub fn activate_matching(&mut self, event: &ActivationEvent) -> ActivationBatchReport {
        let mut bridge = NoopHostBridge;
        self.activate_matching_with_bridge(event, &mut bridge)
    }

    /// Instantiates, initializes, and activates every matching [`PluginState::RegisteredLazy`]
    /// plugin using `bridge`, isolating individual failures without halting other plugins.
    pub fn activate_matching_with_bridge(
        &mut self,
        event: &ActivationEvent,
        bridge: &mut dyn PluginHostBridge,
    ) -> ActivationBatchReport {
        let matching_ids: Vec<PluginId> = self
            .plugins
            .iter()
            .filter(|instance| {
                instance.state == PluginState::RegisteredLazy
                    && instance.activation_events.iter().any(|ev| ev == event)
            })
            .map(|instance| instance.id)
            .collect();

        let mut activated = Vec::new();
        let mut failed = Vec::new();

        for plugin_id in matching_ids {
            match self.materialize_and_activate(plugin_id, bridge) {
                Ok(()) => {
                    self.activated_on_demand_count += 1;
                    activated.push(plugin_id);
                }
                Err(err) => {
                    failed.push((plugin_id, err.to_string()));
                }
            }
        }

        ActivationBatchReport {
            event: event.clone(),
            activated,
            failed,
            stats: self.lazy_activation_stats(),
        }
    }

    /// Returns a snapshot of cold-start savings and on-demand plugin activation statistics.
    pub fn lazy_activation_stats(&self) -> LazyActivationStats {
        let currently_deferred = self
            .plugins
            .iter()
            .filter(|p| p.state == PluginState::RegisteredLazy)
            .count();
        LazyActivationStats {
            total_registered: self.plugins.len(),
            eager_loaded: self.eager_loaded_count,
            deferred_registered: self.deferred_registered_count,
            currently_deferred,
            activated_on_demand: self.activated_on_demand_count,
            skipped_cold_start_instantiations: self.deferred_registered_count,
            wasm_instantiations: self.wasm_instantiation_count,
        }
    }

    fn push_deferred_plugin(
        &mut self,
        lazy: LazyPluginManifest,
        loader: DeferredPluginLoader,
        max_host_payload_bytes: usize,
    ) -> Result<PluginId, PluginError> {
        let validated = validate_lazy_manifest_and_capabilities(
            &self.plugins,
            &self.policy,
            &self.host_context,
            &lazy,
        )?;
        let id = PluginId::new(self.next_id);
        self.next_id += 1;
        let metadata = build_metadata(id, &lazy.manifest, validated.version);
        let granted_capabilities = lazy.manifest.capabilities.clone();
        self.plugins.push(PluginInstance {
            id,
            state: PluginState::RegisteredLazy,
            metadata,
            manifest: lazy.manifest,
            activation_events: lazy.activation_events,
            granted_capabilities,
            declared_islands: BTreeSet::new(),
            diagnostic_logs: Vec::new(),
            max_host_payload_bytes,
            backend: None,
            deferred_loader: Some(loader),
        });
        self.deferred_registered_count += 1;
        Ok(id)
    }

    fn materialize_and_activate(
        &mut self,
        plugin_id: PluginId,
        bridge: &mut dyn PluginHostBridge,
    ) -> Result<(), PluginError> {
        let idx = self.find_plugin_index(plugin_id)?;
        #[cfg(feature = "wasm-sandbox")]
        let plugin_key = self.plugins[idx].metadata.plugin_key.clone();
        let loader = self.plugins[idx].deferred_loader.take();

        let backend: Option<Box<dyn PluginBackend>> = match loader {
            Some(DeferredPluginLoader::ManifestOnly) | None => None,
            Some(DeferredPluginLoader::Static(factory)) => {
                Some(Box::new(StaticPluginBackend::new(factory())))
            }
            #[cfg(feature = "wasm-sandbox")]
            Some(DeferredPluginLoader::Wasm {
                component_bytes,
                limits,
            }) => {
                let engine = match self.wasm_engine() {
                    Ok(engine) => engine,
                    Err(err) => {
                        self.isolate_failed_plugin(idx, err.to_string(), bridge);
                        return Err(err);
                    }
                };
                match engine.instantiate(plugin_id, &plugin_key, &component_bytes, limits) {
                    Ok(instance) => {
                        self.wasm_instantiation_count += 1;
                        Some(Box::new(instance))
                    }
                    Err(err) => {
                        self.isolate_failed_plugin(idx, err.to_string(), bridge);
                        return Err(err);
                    }
                }
            }
        };

        self.plugins[idx].backend = backend;
        self.plugins[idx].state = PluginState::Loaded;
        self.init_plugin_with_bridge(plugin_id, bridge)?;
        self.activate_plugin_with_bridge(plugin_id, bridge)
    }
}
